//! Everything between the terminal and the rules: input, animation timeline and drawing.
//!
//! The game state in [`Game`] always changes instantly. The UI keeps a separate *visual* state
//! (dealing cards, cards in flight, the displayed health and weapon) that catches up over a
//! few hundred milliseconds. Any action key fast-forwards the visuals first, so animations
//! never slow down a player who knows what they want.

mod anim;
mod art;
mod canvas;
mod draw;
mod layout;

use std::time::Instant;

use minui::{Event, KeyKind, UpdateAction, Window};

use crate::card::Card;
use crate::game::{
    Attack, Event as GameEvent, Game, MAX_HEALTH, Phase, PlayError, ROOM_SIZE, SkipError,
};

use crate::config::Config;
use crate::theme::{CardBack, Rgb, Theme};
use anim::{Anchor, Cue, Floater, Motion, Pulse, Sprite, approach};
use canvas::{Canvas, Rect};
use layout::MAX_FANNED;

/// Seconds a dealt card takes to travel from the deck to its slot.
const DEAL_TIME: f32 = 0.38;
/// Seconds a "press again to confirm" prompt stays armed.
const CONFIRM_WINDOW: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Title,
    Play,
}

/// Everything the player can ask for, from keys or clicks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play(usize),
    UseWeapon,
    BareHands,
    Cancel,
    Skip,
    FocusPrev,
    FocusNext,
    Confirm,
    NewGame,
    Replay,
    ToggleRules,
    Quit,
}

#[derive(Clone, Debug)]
struct LogLine {
    spans: Vec<(String, Rgb)>,
    at: f32,
}

pub struct App {
    config: Config,
    theme: Theme,
    clock: Instant,
    now: f32,
    last_tick: f32,
    was_animating: bool,
    quit: bool,

    screen: Screen,
    title_start: f32,
    show_rules: bool,
    game: Game,
    // Keep the opening state, including deal events, for exact replays.
    opening: Game,

    // Visual state that trails the game state.
    deal_start: [f32; ROOM_SIZE],
    sprites: Vec<Sprite>,
    floaters: Vec<Floater>,
    cues: Vec<(f32, Cue)>,
    hp_target: i32,
    hp_shown: f32,
    hp_ghost: f32,
    ghost_hold_until: f32,
    heal_glow: Pulse,
    flash: (Rgb, f32, Pulse),
    shake: (f32, Pulse),
    shown_weapon: Option<Card>,
    shown_slain: Vec<Card>,
    result_start: Option<f32>,

    // Interaction
    lift: [f32; ROOM_SIZE],
    focus: Option<usize>,
    focus_from_mouse: bool,
    /// The clickable action under the mouse, from the last frame's hit areas.
    hover: Option<Action>,
    pending_fight: Option<usize>,
    confirm: Option<(Action, f32)>,
    mouse: (i32, i32),
    hits: Vec<(Rect, Action)>,
    log: Vec<LogLine>,

    canvas: Canvas,
}

impl App {
    pub fn new(config: Config) -> Self {
        let game = Game::shuffled();
        Self::with_game(config, game)
    }

    fn with_game(config: Config, game: Game) -> Self {
        let clock = Instant::now();
        let mut theme = config.theme;
        theme.back = config.card_back.unwrap_or_else(|| CardBack::random(None));
        let reduced_motion = config.reduced_motion;
        let mut app = Self {
            config,
            theme,
            clock,
            now: 0.0,
            last_tick: 0.0,
            was_animating: true,
            quit: false,
            screen: Screen::Title,
            title_start: if reduced_motion { -100.0 } else { 0.0 },
            show_rules: false,
            opening: game.clone(),
            game,
            deal_start: [f32::NEG_INFINITY; ROOM_SIZE],
            sprites: Vec::new(),
            floaters: Vec::new(),
            cues: Vec::new(),
            hp_target: MAX_HEALTH,
            hp_shown: MAX_HEALTH as f32,
            hp_ghost: MAX_HEALTH as f32,
            ghost_hold_until: 0.0,
            heal_glow: Pulse::IDLE,
            flash: (theme.damage, 0.0, Pulse::IDLE),
            shake: (0.0, Pulse::IDLE),
            shown_weapon: None,
            shown_slain: Vec::new(),
            result_start: None,
            lift: [0.0; ROOM_SIZE],
            focus: None,
            focus_from_mouse: false,
            hover: None,
            pending_fight: None,
            confirm: None,
            mouse: (-1, -1),
            hits: Vec::new(),
            log: Vec::new(),
            canvas: Canvas::new(),
        };
        app.game.drain_events();
        app
    }

    /// Scales an animation duration; zero when reduced motion is on.
    fn d(&self, seconds: f32) -> f32 {
        if self.config.reduced_motion {
            0.0
        } else {
            seconds
        }
    }

    fn tick_clock(&mut self) {
        self.now = self.clock.elapsed().as_secs_f32();
    }

    // ---- Run loop hooks ----

    pub fn update(&mut self, event: Event) -> UpdateAction {
        self.tick_clock();
        let action = match event {
            Event::Frame => return self.on_frame(),
            Event::KeyWithModifiers(k) => {
                if k.mods.ctrl && matches!(k.key, KeyKind::Char('c' | 'q')) {
                    return UpdateAction::Exit;
                }
                self.key_action(k.key)
            }
            Event::Character(c) => self.key_action(KeyKind::Char(c)),
            Event::Enter => self.key_action(KeyKind::Enter),
            Event::Escape => self.key_action(KeyKind::Escape),
            Event::KeyLeft => self.key_action(KeyKind::Left),
            Event::KeyRight => self.key_action(KeyKind::Right),
            Event::Backspace => self.key_action(KeyKind::Backspace),
            Event::MouseMove { x, y } => {
                self.on_mouse_move(x as i32, y as i32);
                return UpdateAction::Redraw;
            }
            Event::MouseClick { x, y, .. } => {
                self.on_mouse_move(x as i32, y as i32);
                self.click_action(x as i32, y as i32)
            }
            Event::Resize { .. } => return UpdateAction::Redraw,
            _ => None,
        };
        if let Some(action) = action {
            self.act(action);
        }
        if self.quit {
            UpdateAction::Exit
        } else {
            UpdateAction::Redraw
        }
    }

    pub fn draw(&mut self, window: &mut dyn Window) -> minui::Result<()> {
        let th = self.theme;
        self.tick_clock();
        let (w, h) = window.get_size();
        self.canvas.reset(w, h, th.canvas);
        self.hits.clear();
        self.draw_frame();
        let shake = self.shake_offset();
        self.canvas.blit(window, shake)?;
        window.end_frame()
    }

    fn on_frame(&mut self) -> UpdateAction {
        let dt = (self.now - self.last_tick).clamp(0.0, 0.1);
        self.last_tick = self.now;

        self.run_due_cues();
        let now = self.now;
        self.sprites.retain(|s| s.end() > now);
        self.floaters.retain(|f| f.start + f.dur > now);

        approach(&mut self.hp_shown, self.hp_target as f32, 9.0, dt);
        if self.now >= self.ghost_hold_until {
            approach(&mut self.hp_ghost, self.hp_shown, 5.0, dt);
        }
        self.hp_ghost = self.hp_ghost.max(self.hp_shown);

        let rate = if self.config.reduced_motion {
            1000.0
        } else {
            20.0
        };
        for slot in 0..ROOM_SIZE {
            let target = self.lift_target(slot);
            approach(&mut self.lift[slot], target, rate, dt);
        }

        if let Some((_, deadline)) = self.confirm
            && self.now > deadline
        {
            self.confirm = None;
            return UpdateAction::Redraw;
        }

        // Keep drawing while anything moves, plus one frame to show where it settled.
        let animating = self.is_animating();
        let redraw = animating || self.was_animating;
        self.was_animating = animating;
        if redraw {
            UpdateAction::Redraw
        } else {
            UpdateAction::SkipRedraw
        }
    }

    fn is_animating(&self) -> bool {
        let now = self.now;
        let settled_lifts = (0..ROOM_SIZE).all(|s| self.lift[s] == self.lift_target(s));
        self.is_busy()
            || !self.floaters.is_empty()
            || !settled_lifts
            || self.hp_shown != self.hp_target as f32
            || self.hp_ghost != self.hp_shown
            || self.heal_glow.strength(now) > 0.0
            || self.flash.2.strength(now) > 0.0
            || self.shake.1.strength(now) > 0.0
            || (self.screen == Screen::Title && now - self.title_start < 2.5)
            || self.result_start.is_some_and(|t| now - t < 1.5)
            || self.log.last().is_some_and(|l| now - l.at < 0.4)
    }

    /// True while the visuals still lag behind the game state.
    fn is_busy(&self) -> bool {
        !self.cues.is_empty()
            || !self.sprites.is_empty()
            || self
                .deal_start
                .iter()
                .any(|&t| self.now < t + self.d(DEAL_TIME))
    }

    fn lift_target(&self, slot: usize) -> f32 {
        if self.game.room()[slot].is_none() || self.screen != Screen::Play {
            0.0
        } else if self.pending_fight == Some(slot)
            || (self.focus == Some(slot) && self.pending_fight.is_none() && self.accepting_play())
        {
            1.0
        } else {
            0.0
        }
    }

    fn accepting_play(&self) -> bool {
        self.game.phase() == Phase::Playing && !self.show_rules
    }

    fn shake_offset(&self) -> i32 {
        let s = self.shake.1.strength(self.now);
        if s <= 0.0 {
            return 0;
        }
        let amp = (self.shake.0 * s).round() as i32;
        if ((self.now * 32.0) as i32) % 2 == 0 {
            amp
        } else {
            -amp
        }
    }

    // ---- Input ----

    fn key_action(&mut self, key: KeyKind) -> Option<Action> {
        let key = match key {
            KeyKind::Char(c) => KeyKind::Char(c.to_ascii_lowercase()),
            other => other,
        };
        if self.show_rules {
            return Some(Action::ToggleRules);
        }
        if self.result_start.is_some() {
            return match key {
                KeyKind::Char('p') => Some(Action::Replay),
                KeyKind::Enter | KeyKind::Char(' ' | 'n' | 'r') => Some(Action::NewGame),
                KeyKind::Char('q') => Some(Action::Quit),
                KeyKind::Char('?') => Some(Action::ToggleRules),
                _ => None,
            };
        }
        match self.screen {
            Screen::Title => match key {
                KeyKind::Enter | KeyKind::Char(' ' | 'n') => Some(Action::NewGame),
                KeyKind::Char('?') => Some(Action::ToggleRules),
                KeyKind::Char('q') | KeyKind::Escape => Some(Action::Quit),
                _ => {
                    // Any other key just finishes the intro.
                    self.title_start = self.title_start.min(self.now - 10.0);
                    None
                }
            },
            Screen::Play if self.pending_fight.is_some() => match key {
                KeyKind::Enter | KeyKind::Char('w' | 'y') => Some(Action::UseWeapon),
                KeyKind::Char('b' | 'n') => Some(Action::BareHands),
                KeyKind::Escape | KeyKind::Backspace => Some(Action::Cancel),
                KeyKind::Char(c @ '1'..='4') => Some(Action::Play(c as usize - '1' as usize)),
                KeyKind::Char('?') => Some(Action::ToggleRules),
                _ => None,
            },
            Screen::Play => match key {
                KeyKind::Char(c @ '1'..='4') => Some(Action::Play(c as usize - '1' as usize)),
                KeyKind::Char('s') => Some(Action::Skip),
                KeyKind::Left | KeyKind::Char('h') => Some(Action::FocusPrev),
                KeyKind::Right | KeyKind::Char('l') | KeyKind::Tab => Some(Action::FocusNext),
                KeyKind::Enter | KeyKind::Char(' ') => Some(Action::Confirm),
                KeyKind::Escape => Some(Action::Cancel),
                KeyKind::Char('p') => Some(Action::Replay),
                KeyKind::Char('r') => Some(Action::NewGame),
                KeyKind::Char('q') => Some(Action::Quit),
                KeyKind::Char('?') => Some(Action::ToggleRules),
                _ => None,
            },
        }
    }

    fn click_action(&mut self, x: i32, y: i32) -> Option<Action> {
        if self.show_rules {
            return Some(Action::ToggleRules);
        }
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|&(_, a)| a)
    }

    fn on_mouse_move(&mut self, x: i32, y: i32) {
        self.mouse = (x, y);
        if self.screen != Screen::Play {
            return;
        }
        let over = self
            .hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|&(_, a)| a);
        self.hover = over;
        match over {
            Some(Action::Play(slot)) => {
                self.focus = Some(slot);
                self.focus_from_mouse = true;
            }
            _ if self.focus_from_mouse => self.focus = None,
            _ => {}
        }
    }

    fn act(&mut self, action: Action) {
        // Actions that change the game first let the visuals catch up.
        if matches!(
            action,
            Action::Play(_)
                | Action::UseWeapon
                | Action::BareHands
                | Action::Skip
                | Action::Confirm
        ) && self.screen == Screen::Play
        {
            self.finish_animations();
        }

        match action {
            Action::ToggleRules => self.show_rules = !self.show_rules,
            Action::Quit => {
                if self.needs_confirm() && !self.confirmed(Action::Quit) {
                    self.arm_confirm(Action::Quit, "Press Q again to quit.");
                } else {
                    self.quit = true;
                }
            }
            Action::Replay => {
                if self.needs_confirm() && !self.confirmed(Action::Replay) {
                    self.arm_confirm(Action::Replay, "Press P again to replay this dungeon.");
                } else {
                    self.start_game(true);
                }
            }
            Action::NewGame => {
                if self.needs_confirm() && !self.confirmed(Action::NewGame) {
                    self.arm_confirm(Action::NewGame, "Press R again to abandon this run.");
                } else {
                    self.start_game(false);
                }
            }
            Action::FocusPrev | Action::FocusNext => self.move_focus(action == Action::FocusNext),
            Action::Confirm => {
                if let Some(slot) = self.focus {
                    self.play(slot);
                }
            }
            Action::Cancel => {
                if self.pending_fight.take().is_none() {
                    self.focus = None;
                }
            }
            Action::Play(slot) => {
                if self.pending_fight == Some(slot) {
                    self.resolve_fight(Attack::Weapon);
                } else {
                    self.pending_fight = None;
                    self.play(slot);
                }
            }
            Action::UseWeapon => self.resolve_fight(Attack::Weapon),
            Action::BareHands => self.resolve_fight(Attack::BareHanded),
            Action::Skip => match self.game.skip() {
                Ok(()) => self.absorb_events(),
                Err(e) => self.warn(skip_error_text(e)),
            },
        }
    }

    fn needs_confirm(&self) -> bool {
        self.screen == Screen::Play && self.game.phase() == Phase::Playing
    }

    fn confirmed(&self, action: Action) -> bool {
        matches!(self.confirm, Some((a, deadline)) if a == action && self.now <= deadline)
    }

    fn arm_confirm(&mut self, action: Action, text: &str) {
        self.confirm = Some((action, self.now + CONFIRM_WINDOW));
        self.warn(text);
    }

    fn move_focus(&mut self, forward: bool) {
        let filled: Vec<usize> = (0..ROOM_SIZE)
            .filter(|&s| self.game.room()[s].is_some())
            .collect();
        if filled.is_empty() || self.pending_fight.is_some() {
            return;
        }
        self.focus_from_mouse = false;
        let pos = self.focus.and_then(|f| filled.iter().position(|&s| s == f));
        let next = match (pos, forward) {
            (None, true) => 0,
            (None, false) => filled.len() - 1,
            (Some(p), true) => (p + 1) % filled.len(),
            (Some(p), false) => (p + filled.len() - 1) % filled.len(),
        };
        self.focus = Some(filled[next]);
    }

    fn play(&mut self, slot: usize) {
        if !self.accepting_play() {
            return;
        }
        let Some(card) = self.game.room()[slot] else {
            self.warn("That spot is empty.");
            return;
        };
        if card.is_monster() && self.game.can_use_weapon_on(card) {
            self.pending_fight = Some(slot);
            return;
        }
        self.commit_play(slot, Attack::BareHanded);
    }

    fn resolve_fight(&mut self, attack: Attack) {
        if let Some(slot) = self.pending_fight.take() {
            self.commit_play(slot, attack);
        }
    }

    fn commit_play(&mut self, slot: usize, attack: Attack) {
        match self.game.play(slot, attack) {
            Ok(()) => self.absorb_events(),
            Err(PlayError::EmptySlot) => self.warn("That spot is empty."),
            Err(PlayError::WeaponUnusable) => {
                self.warn("Your weapon is too worn for that monster.")
            }
            Err(PlayError::GameOver) => {}
        }
        // Keep keyboard focus on a sensible card after the room changes.
        if !self.focus_from_mouse
            && let Some(f) = self.focus
            && self.game.room()[f].is_none()
        {
            self.focus = (0..ROOM_SIZE).find(|&s| self.game.room()[s].is_some());
        }
    }

    fn start_game(&mut self, replay: bool) {
        let th = self.theme;
        let config = self.config.clone();
        let clock = self.clock;
        let last_back = self.theme.back;
        let from_title = self.screen == Screen::Title;
        *self = Self {
            canvas: std::mem::replace(&mut self.canvas, Canvas::new()),
            ..if replay || from_title {
                Self::with_game(config, self.opening.clone())
            } else {
                Self::new(config)
            }
        };
        // The first run keeps the design the title screen showed; each newly shuffled run gets a
        // fresh one, never the one just played with.
        if self.config.card_back.is_none() {
            self.theme.back = if from_title || replay {
                last_back
            } else {
                CardBack::random(Some(last_back))
            };
        }
        self.clock = clock;
        self.tick_clock();
        self.last_tick = self.now;
        self.screen = Screen::Play;
        // Deal the opening room with the same animation as every other room.
        let mut t = self.now + self.d(0.15);
        for slot in 0..ROOM_SIZE {
            self.deal_start[slot] = t;
            t += self.d(0.08);
        }
        let opening = if replay {
            "You descend into the same dungeon again."
        } else {
            "You descend into the dungeon."
        };
        self.log_line(vec![(opening.into(), th.text)]);
    }

    // ---- Game events → animations ----

    fn absorb_events(&mut self) {
        let th = self.theme;
        let events = self.game.drain_events();
        let mut t = self.now;
        let mut hp = self.hp_target;
        let mut slain = self.shown_slain.len();

        for event in events {
            match event {
                GameEvent::Fought {
                    slot,
                    monster,
                    attack,
                    damage,
                } => {
                    hp -= damage;
                    let dmg_text = format!("−{damage}");
                    let dmg_color = if damage > 0 { th.damage } else { th.text_muted };
                    let (hold, dur, motion, to) = match attack {
                        Attack::Weapon => {
                            slain += 1;
                            (
                                0.22,
                                0.30,
                                Motion::Strike,
                                Anchor::Fan(slain.min(MAX_FANNED)),
                            )
                        }
                        Attack::BareHanded => (0.25, 0.25, Motion::Shatter, Anchor::Slot(slot)),
                    };
                    let (hold, dur) = (self.d(hold), self.d(dur));
                    let impact = t + hold.min(self.d(0.12));
                    self.sprites.push(Sprite {
                        card: monster,
                        from: Anchor::Slot(slot),
                        to,
                        start: t,
                        hold,
                        dur,
                        motion,
                    });
                    self.cue(impact, Cue::SetHealth(hp));
                    self.cue(
                        impact,
                        Cue::Float(Floater {
                            text: dmg_text,
                            color: dmg_color,
                            at: Anchor::Slot(slot),
                            start: 0.0,
                            dur: 0.9,
                        }),
                    );
                    if damage > 0 {
                        let strength = (0.04 + damage as f32 * 0.008).min(0.14);
                        self.cue(
                            impact,
                            Cue::Flash {
                                color: th.damage,
                                strength,
                            },
                        );
                    }
                    if damage >= 8 {
                        self.cue(impact, Cue::Shake { amp: 1.0 });
                    }
                    if attack == Attack::Weapon {
                        self.cue(t + hold + dur, Cue::PushSlain(monster));
                    }
                    t += hold + dur;

                    let mut spans = vec![];
                    match (attack, self.game.weapon()) {
                        (Attack::Weapon, Some(w)) => {
                            spans.push(("Slew ".into(), th.text_muted));
                            spans.push(card_span(&th, monster));
                            spans.push((" with ".into(), th.text_muted));
                            spans.push(card_span(&th, w));
                        }
                        _ => {
                            spans.push(("Fought ".into(), th.text_muted));
                            spans.push(card_span(&th, monster));
                            spans.push((" bare-handed".into(), th.text_muted));
                        }
                    }
                    if damage > 0 {
                        spans.push((", took ".into(), th.text_muted));
                        spans.push((damage.to_string(), th.damage));
                        spans.push((".".into(), th.text_muted));
                    } else {
                        spans.push((" unharmed.".into(), th.text_muted));
                    }
                    self.log_line(spans);
                }
                GameEvent::Equipped { slot, weapon } => {
                    let (hold, dur) = (self.d(0.05), self.d(0.35));
                    // The old weapon and its kills fade away as the new one flies in.
                    if let Some(old) = self.shown_weapon {
                        let mut fan = vec![old];
                        fan.extend(self.shown_slain.iter().rev().take(MAX_FANNED).rev());
                        for (i, card) in fan.into_iter().enumerate() {
                            self.sprites.push(Sprite {
                                card,
                                from: Anchor::Fan(i),
                                to: Anchor::Fan(i),
                                start: t,
                                hold: 0.0,
                                dur: self.d(0.3),
                                motion: Motion::Fizzle,
                            });
                        }
                    }
                    self.cue(t, Cue::SetWeapon(None));
                    self.sprites.push(Sprite {
                        card: weapon,
                        from: Anchor::Slot(slot),
                        to: Anchor::Fan(0),
                        start: t,
                        hold,
                        dur,
                        motion: Motion::Fly,
                    });
                    self.cue(t + hold + dur, Cue::SetWeapon(Some(weapon)));
                    t += hold + dur;
                    slain = 0;
                    self.log_line(vec![
                        ("Equipped ".into(), th.text_muted),
                        card_span(&th, weapon),
                        (".".into(), th.text_muted),
                    ]);
                }
                GameEvent::Healed {
                    slot,
                    potion,
                    amount,
                } => {
                    hp += amount;
                    let (hold, dur) = (self.d(0.08), self.d(0.42));
                    self.sprites.push(Sprite {
                        card: potion,
                        from: Anchor::Slot(slot),
                        to: Anchor::Health,
                        start: t,
                        hold,
                        dur,
                        motion: Motion::Rise,
                    });
                    let land = t + hold + dur;
                    self.cue(land, Cue::SetHealth(hp));
                    self.cue(land, Cue::HealGlow);
                    self.cue(
                        land,
                        Cue::Float(Floater {
                            text: format!("+{amount}"),
                            color: th.heal,
                            at: Anchor::Health,
                            start: 0.0,
                            dur: 0.9,
                        }),
                    );
                    t = land;
                    let mut spans = vec![
                        ("Drank ".into(), th.text_muted),
                        card_span(&th, potion),
                        (", healed ".into(), th.text_muted),
                    ];
                    spans.push((amount.to_string(), th.heal));
                    spans.push((
                        if hp >= MAX_HEALTH { " (full)." } else { "." }.into(),
                        th.text_muted,
                    ));
                    self.log_line(spans);
                }
                GameEvent::PotionWasted { slot, potion } => {
                    let (hold, dur) = (self.d(0.1), self.d(0.45));
                    self.sprites.push(Sprite {
                        card: potion,
                        from: Anchor::Slot(slot),
                        to: Anchor::Slot(slot),
                        start: t,
                        hold,
                        dur,
                        motion: Motion::Fizzle,
                    });
                    self.cue(
                        t,
                        Cue::Float(Floater {
                            text: "wasted".into(),
                            color: th.warning,
                            at: Anchor::Slot(slot),
                            start: 0.0,
                            dur: 0.9,
                        }),
                    );
                    t += hold + dur;
                    self.log_line(vec![
                        card_span(&th, potion),
                        (
                            " wasted: only one potion works per room.".into(),
                            th.text_muted,
                        ),
                    ]);
                }
                GameEvent::Skipped { cards } => {
                    let n = cards.len() as f32;
                    for (k, (slot, card)) in cards.into_iter().enumerate() {
                        self.sprites.push(Sprite {
                            card,
                            from: Anchor::Slot(slot),
                            to: Anchor::Deck,
                            start: t + self.d(0.05 * k as f32),
                            hold: 0.0,
                            dur: self.d(0.35),
                            motion: Motion::FlyFaceDown,
                        });
                    }
                    t += self.d(0.05 * n + 0.35);
                    self.log_line(vec![(
                        "Skipped the room. Its cards go to the bottom of the deck.".into(),
                        th.text_muted,
                    )]);
                }
                GameEvent::NewRoom => t += self.d(0.12),
                GameEvent::Dealt { slot, .. } => {
                    self.deal_start[slot] = t;
                    t += self.d(0.08);
                }
                GameEvent::Won => {
                    self.cue(t + self.d(0.5), Cue::ShowResult);
                    self.log_line(vec![("You made it through the dungeon!".into(), th.text)]);
                }
                GameEvent::Died { killer } => {
                    self.cue(
                        t,
                        Cue::Flash {
                            color: th.damage,
                            strength: 0.2,
                        },
                    );
                    self.cue(t, Cue::Shake { amp: 2.0 });
                    self.cue(t + self.d(0.9), Cue::ShowResult);
                    self.log_line(vec![
                        ("Slain by ".into(), th.text_muted),
                        card_span(&th, killer),
                        (".".into(), th.text_muted),
                    ]);
                }
            }
        }
        // With reduced motion everything lands immediately.
        if self.config.reduced_motion {
            self.finish_animations();
        }
    }

    fn cue(&mut self, at: f32, cue: Cue) {
        // Cues are pushed in time order per event; a stable sort keeps same-time cues in order.
        self.cues.push((at, cue));
        self.cues.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    fn run_due_cues(&mut self) {
        let now = self.now;
        let due = self.cues.iter().take_while(|(t, _)| *t <= now).count();
        let cues: Vec<Cue> = self.cues.drain(..due).map(|(_, c)| c).collect();
        for cue in cues {
            self.run_cue(cue);
        }
    }

    fn run_cue(&mut self, cue: Cue) {
        let now = self.now;
        match cue {
            Cue::SetHealth(hp) => {
                if hp < self.hp_target {
                    self.ghost_hold_until = now + self.d(0.35);
                }
                self.hp_target = hp;
            }
            Cue::HealGlow => self.heal_glow = Pulse::new(now, self.d(0.6)),
            Cue::Float(mut f) => {
                if !self.config.reduced_motion {
                    f.start = now;
                    self.floaters.push(f);
                }
            }
            Cue::Flash { color, strength } => {
                self.flash = (color, strength, Pulse::new(now, self.d(0.35)))
            }
            Cue::Shake { amp } => self.shake = (amp, Pulse::new(now, self.d(0.3))),
            Cue::SetWeapon(w) => {
                self.shown_weapon = w;
                self.shown_slain.clear();
            }
            Cue::PushSlain(card) => self.shown_slain.push(card),
            Cue::ShowResult => {
                self.result_start = Some(if self.config.reduced_motion {
                    now - 10.0
                } else {
                    now
                });
                self.pending_fight = None;
            }
        }
    }

    /// Jumps every running animation to its end state.
    fn finish_animations(&mut self) {
        let cues: Vec<Cue> = self.cues.drain(..).map(|(_, c)| c).collect();
        for cue in cues {
            self.run_cue(cue);
        }
        self.sprites.clear();
        self.deal_start = [f32::NEG_INFINITY; ROOM_SIZE];
        self.hp_shown = self.hp_target as f32;
        self.hp_ghost = self.hp_shown;
        if let Some(start) = self.result_start.as_mut() {
            *start = start.min(self.now - 10.0);
        }
    }

    // ---- Log ----

    fn log_line(&mut self, spans: Vec<(String, Rgb)>) {
        self.log.push(LogLine {
            spans,
            at: self.now,
        });
        if self.log.len() > 32 {
            self.log.remove(0);
        }
    }

    fn warn(&mut self, text: &str) {
        let th = self.theme;
        self.log_line(vec![(text.to_string(), th.warning)]);
    }
}

fn card_span(th: &Theme, card: Card) -> (String, Rgb) {
    (th.card(card), th.kind(card.kind()))
}

fn skip_error_text(e: SkipError) -> &'static str {
    match e {
        SkipError::GameOver => "The run is over.",
        SkipError::AlreadyPlaying => "You can only skip a room before playing any of its cards.",
        SkipError::SkippedLastRoom => "You skipped the last room. This one must be faced.",
        SkipError::RoomNotFull => "Only a full room can be skipped.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_restores_the_opening_and_draw_order() {
        let mut app = App::new(Config {
            reduced_motion: true,
            ..Config::default()
        });
        app.update(Event::Enter);
        let back = app.theme.back;
        let room = *app.game.room();
        app.update(Event::Character('s'));
        let next = *app.game.room();
        app.update(Event::Character('p'));
        assert_eq!(app.game.stats().skips, 1);
        app.update(Event::Character('p'));
        assert_eq!(*app.game.room(), room);
        assert_eq!(app.game.stats().skips, 0);
        app.update(Event::Character('s'));
        assert_eq!(*app.game.room(), next);
        assert_eq!(app.theme.back, back);
        assert!(app.confirm.is_none());
        assert!(app.sprites.is_empty());
    }

    #[test]
    fn result_only_accepts_panel_clicks_after_resize() {
        let mut app = App::new(Config::default());
        app.update(Event::Enter);
        app.finish_animations();
        app.result_start = Some(app.now);
        for (w, h) in [(80, 24), (120, 40)] {
            app.canvas.reset(w, h, app.theme.canvas);
            app.draw_frame();
            assert_eq!(app.hits.len(), 3);
            let (rect, _) = app
                .hits
                .iter()
                .find(|(_, action)| *action == Action::Replay)
                .unwrap();
            assert_eq!(app.click_action(rect.x, rect.y), Some(Action::Replay));
        }
    }

    #[test]
    fn compact_footer_keeps_replay_and_quit_on_screen() {
        let mut app = App::new(Config::default());
        app.update(Event::Enter);
        app.finish_animations();
        let (w, h) = layout::Layout::min_size();
        let layout = layout::Layout::compute(w as u16, h as u16).unwrap();
        for action in [Action::Replay, Action::NewGame, Action::Quit] {
            app.confirm = Some((action, app.now + 1.0));
            app.canvas.reset(w as u16, h as u16, app.theme.canvas);
            app.hits.clear();
            app.draw_frame();
            for button in [Action::Replay, Action::NewGame, Action::Quit] {
                let (rect, _) = app.hits.iter().find(|(_, a)| *a == button).unwrap();
                assert!(rect.right() <= layout.content.right());
            }
        }
    }
}
