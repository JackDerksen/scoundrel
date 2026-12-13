//! Drawing for every screen. Everything here reads state and paints the canvas; nothing in
//! this file changes the game.

use std::f32::consts::PI;

use crate::card::{Card, Kind, Suit};
use crate::game::{MAX_HEALTH, Phase, Preview};

use super::anim::{
    Anchor, Motion, Sprite, clamp01, ease_in_out_cubic, ease_out_cubic, flight_y, lerp,
};
use super::art::{self, CardLook, CardSize};
use super::canvas::Rect;
use super::layout::{LOG_LINES, Layout, MAX_FANNED};
use super::{Action, App, DEAL_TIME, Screen};
use crate::theme::Rgb;

type Spans = Vec<(String, Rgb)>;

/// Resulting health shown on the bar while a card is focused.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HealthPreview {
    Heal(i32),
    /// Health after a fight: with the weapon (when it can be used) and bare-handed.
    Fight {
        weapon: Option<i32>,
        bare: i32,
    },
}

fn span(text: impl Into<String>, color: Rgb) -> (String, Rgb) {
    (text.into(), color)
}

fn spans_width(spans: &[(String, Rgb)]) -> i32 {
    spans.iter().map(|(s, _)| s.chars().count() as i32).sum()
}

/// A key badge followed by a label, e.g. `[ q ] quit`.
struct Button {
    key: &'static str,
    label: String,
    action: Action,
    enabled: bool,
    color: Option<Rgb>,
}

impl Button {
    fn new(key: &'static str, label: impl Into<String>, action: Action) -> Self {
        Self {
            key,
            label: label.into(),
            action,
            enabled: true,
            color: None,
        }
    }

    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn color(mut self, color: Option<Rgb>) -> Self {
        self.color = color;
        self
    }

    fn width(&self) -> i32 {
        self.key.chars().count() as i32 + 2 + 1 + self.label.chars().count() as i32
    }
}

impl App {
    pub(super) fn draw_frame(&mut self) {
        let (w, h) = (self.canvas.width(), self.canvas.height());
        match self.screen {
            Screen::Title => self.draw_title_screen(),
            Screen::Play => match Layout::compute(w as u16, h as u16) {
                Some(layout) => self.draw_table(&layout),
                None => self.draw_too_small(),
            },
        }

        let flash = self.flash.2.strength(self.now) * self.flash.1;
        if flash > 0.0 {
            let full = self.canvas.full();
            self.canvas.tint_bg(full, self.flash.0, flash);
        }
        if self.result_start.is_some() {
            self.draw_result();
        }
        if self.show_rules {
            self.draw_rules();
        }
    }

    // ---- Shared widgets ----

    fn draw_spans(&mut self, x: i32, y: i32, spans: &[(String, Rgb)], max_x: i32) -> i32 {
        let mut cx = x;
        for (text, color) in spans {
            for ch in text.chars() {
                if cx >= max_x {
                    return cx - x;
                }
                self.canvas.put(cx, y, ch, *color);
                cx += 1;
            }
        }
        cx - x
    }

    fn draw_centered(&mut self, cx: i32, y: i32, spans: &[(String, Rgb)]) {
        let x = cx - spans_width(spans) / 2;
        self.draw_spans(x, y, spans, i32::MAX);
    }

    /// Draws a button and registers it as a click target. Returns its width.
    fn draw_button(&mut self, x: i32, y: i32, b: &Button) -> i32 {
        let th = self.theme;
        let width = b.width();
        let rect = Rect::new(x, y, width, 1);
        let hovered = b.enabled && rect.contains(self.mouse.0, self.mouse.1);
        let (badge_bg, badge_fg, text) = match (b.enabled, hovered) {
            (false, _) => (th.dark_gray, th.light_gray, th.light_gray),
            (true, true) => (th.light_gray, th.text, th.text),
            (true, false) => (th.mid_gray, th.text, th.text_muted),
        };
        let badge = format!(" {} ", b.key);
        for (i, ch) in badge.chars().enumerate() {
            let bx = x + i as i32;
            self.canvas.set_bg(bx, y, badge_bg);
            self.canvas.put_bold(bx, y, ch, badge_fg);
        }
        let lx = x + badge.chars().count() as i32 + 1;
        self.canvas.text(lx, y, &b.label, b.color.unwrap_or(text));
        if b.enabled {
            self.hits.push((rect, b.action));
        }
        width
    }

    /// Draws buttons in a row centred on `cx`.
    fn draw_button_row(&mut self, cx: i32, y: i32, buttons: &[Button]) {
        let gap = 3;
        let total = buttons.iter().map(Button::width).sum::<i32>()
            + gap * (buttons.len() as i32 - 1).max(0);
        let mut x = cx - total / 2;
        for b in buttons {
            x += self.draw_button(x, y, b) + gap;
        }
    }

    fn draw_rule(&mut self, x: i32, y: i32, w: i32) {
        let th = self.theme;
        for xx in x..x + w {
            self.canvas.put(xx, y, '─', th.rule);
        }
    }

    /// A row of squares in the header, stretched or squeezed to fill the gap between the title
    /// (`left` cells) and the counters (`right` cells, the widest they get, so the row keeps its
    /// size as they grow). The squares fill from left to right, revealing a gradient that spans
    /// the whole row, and the square being filled fades in so every card counts.
    fn draw_progress(&mut self, l: &Layout, bar: Progress) {
        const GAP: i32 = 4;
        let th = self.theme;
        let c = l.content;
        let y = l.header_y;
        let caption = format!("{} {:2}/{}", bar.label, bar.done, bar.total);
        let x = c.x + bar.left + GAP;
        let width = c.right() - bar.right - GAP - x - caption.len() as i32 - 2;
        if width >= 4 {
            let filled = bar.done.min(bar.total) as f32 / bar.total.max(1) as f32 * width as f32;
            for i in 0..width {
                let along = i as f32 / (width - 1) as f32;
                let full = th.progress_start.mix(th.progress_end, along);
                let colour = th.progress_empty.mix(full, clamp01(filled - i as f32));
                self.canvas.put(x + i, y, '■', colour);
            }
            self.canvas.text(x + width + 2, y, &caption, th.text_muted);
        }
        self.draw_rule(c.x, y + 1, c.w);
    }

    fn draw_too_small(&mut self) {
        let th = self.theme;
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let cy = h / 2 - 1;
        self.draw_centered(
            w / 2,
            cy,
            &[span("The table needs a bigger terminal.", th.text)],
        );
        let (min_w, min_h) = Layout::min_size();
        self.draw_centered(
            w / 2,
            cy + 1,
            &[span(
                format!("At least {min_w} × {min_h}, currently {w} × {h}."),
                th.text_muted,
            )],
        );
        self.draw_centered(w / 2, cy + 3, &[span("Q quits", th.text_subtle)]);
    }

    // ---- Title ----

    fn draw_title_screen(&mut self) {
        let th = self.theme;
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let t = self.now - self.title_start;
        // The title's hand uses the biggest card size the height comfortably allows.
        let size = match h {
            40.. if w >= 90 => CardSize::Huge,
            32.. if w >= 80 => CardSize::Large,
            26.. => CardSize::Small,
            _ => CardSize::Compact,
        };
        let hand_h = size.h() + 3;
        let mut block_h = art::TITLE_HEIGHT + 1 + 2 + 2 + hand_h + 1;
        // Short terminals get the title and menu without the hand of cards.
        let show_hand = block_h <= h;
        if !show_hand {
            block_h -= hand_h;
        }
        let y0 = ((h - block_h) / 2).max(0);
        let cx = w / 2;

        // Banner: letters fade in left to right, then a single highlight sweeps across.
        let tw = art::title_width();
        if w >= tw + 4 {
            let x = cx - tw / 2;
            art::draw_title(&mut self.canvas, &th, x, y0, |i, col| {
                let alpha = clamp01((t - 0.06 * i as f32) / 0.35);
                let band = (t - 0.95) * 70.0;
                let dist = (col as f32 - band).abs();
                let glow = if dist < 6.0 {
                    (1.0 - dist / 6.0) * 0.9
                } else {
                    0.0
                };
                (th.text.mix(th.highlight, glow), alpha)
            });
        } else {
            self.draw_centered(cx, y0 + 2, &[span("S C O U N D R E L", th.text)]);
        }

        let sub_y = y0 + art::TITLE_HEIGHT + 2;
        self.draw_centered(
            cx,
            sub_y,
            &[span("a solo dungeon crawl through 44 cards", th.text_muted)],
        );
        self.fade_in(Rect::new(0, sub_y, w, 1), clamp01((t - 0.5) / 0.4));

        // A hand of one card of each kind, dealt in and flipped.
        let hand = [
            Card::new(Suit::Spades, 14),
            Card::new(Suit::Diamonds, 10),
            Card::new(Suit::Hearts, 7),
            Card::new(Suit::Clubs, 13),
        ];
        let gap = 2;
        let hand_w = size.w() * 4 + gap * 3;
        let hand_y = sub_y + 3;
        for (k, card) in hand.into_iter().enumerate().filter(|_| show_hand) {
            let p = clamp01((t - 0.55 - 0.1 * k as f32) / 0.5);
            if p <= 0.0 {
                continue;
            }
            let arc = if k == 0 || k == 3 { 1 } else { 0 };
            let x = cx - hand_w / 2 + k as i32 * (size.w() + gap);
            let y = hand_y + arc + lerp(4.0, 0.0, ease_out_cubic(p)).round() as i32;
            let mut look = flip_look(p, 0.5);
            look.alpha = clamp01(p * 2.5);
            art::draw_card(&mut self.canvas, &th, x, y, size, card, look);
        }

        let menu_y = if show_hand {
            hand_y + hand_h
        } else {
            sub_y + 3
        };
        self.draw_button_row(
            cx,
            menu_y,
            &[
                Button::new("enter", "new game", Action::NewGame),
                Button::new("?", "how to play", Action::ToggleRules),
                Button::new("q", "quit", Action::Quit),
            ],
        );
        self.fade_in(Rect::new(0, menu_y, w, 1), clamp01((t - 1.1) / 0.4));
    }

    fn fade_in(&mut self, r: Rect, alpha: f32) {
        let th = self.theme;
        if alpha < 1.0 {
            self.canvas.tint(r, th.canvas, 1.0 - alpha);
        }
    }

    // ---- Table ----

    fn draw_table(&mut self, l: &Layout) {
        let th = self.theme;
        let c = l.content;

        // Header
        self.canvas
            .text_bold(c.x, l.header_y, "S C O U N D R E L", th.text_muted);
        let room = self.game.stats().room.to_string();
        let rx = c.right() - room.len() as i32;
        self.canvas.text_bold(rx, l.header_y, &room, th.text);
        self.canvas.text(rx - 5, l.header_y, "room", th.text_subtle);
        let remaining = self.game.deck_len() + self.game.room().iter().flatten().count();
        self.draw_progress(
            l,
            Progress {
                label: "cleared",
                done: 44usize.saturating_sub(remaining),
                total: 44,
                left: "S C O U N D R E L".len() as i32,
                // "room 15"
                right: 7,
            },
        );

        self.draw_health(l);
        // A thin divider between the room and the weapon area, drawn first so cards in
        // motion pass over it.
        if let Some(dx) = l.divider_x() {
            for y in l.room[0].1..l.room[0].1 + l.card.h() {
                self.canvas.put(dx, y, '│', th.rule);
            }
        }
        self.draw_deck(l);
        self.draw_weapon(l);
        self.draw_room(l);

        let sprites = std::mem::take(&mut self.sprites);
        for s in &sprites {
            self.draw_sprite(l, s);
        }
        self.sprites = sprites;

        match self.pending_fight {
            Some(slot) => self.draw_fight_prompt(l, slot),
            None => {
                self.draw_hints(l);
                self.draw_log(l);
            }
        }
        self.draw_footer(l);
        self.draw_floaters(l);
    }

    fn hp_bar(&self, l: &Layout) -> (i32, i32) {
        let x = l.content.x + 10;
        // Leave room on the right for the potion status, with a clear gap before it.
        let w = (l.content.w - 10 - 19).max(10);
        (x, w)
    }

    fn draw_health(&mut self, l: &Layout) {
        let th = self.theme;
        let (x0, y) = (l.content.x, l.hp_y);
        let shown = self.hp_shown.max(0.0);
        let hp = shown.round() as i32;
        let color = th.health(hp);
        self.canvas.text_bold(x0, y, "HP", th.text_muted);
        let value = format!("{hp:>2}");
        self.canvas.text_bold(x0 + 3, y, &value, color);
        self.canvas.text(x0 + 5, y, "/20", th.text_subtle);

        let (bx, bw) = self.hp_bar(l);
        let per = bw as f32 / MAX_HEALTH as f32;
        let filled = shown.min(MAX_HEALTH as f32) * per;
        let ghost = self.hp_ghost.clamp(0.0, MAX_HEALTH as f32) * per;
        let fill_color = color.mix(th.heal, self.heal_glow.strength(self.now) * 0.85);
        let ghost_color = th.damage.mix(th.canvas, 0.25);
        let preview = self.health_preview();
        for i in 0..bw {
            let fi = i as f32;
            // Health this cell stands for, measured at its middle.
            let cell_hp = (fi + 0.5) / per;
            let (ch, fg) = match preview {
                Some(HealthPreview::Heal(to)) if cell_hp > hp as f32 && cell_hp <= to as f32 => {
                    ('━', th.heal.mix(th.canvas, 0.3))
                }
                // Healing: the fill runs solid into the heal segment, without a half cell.
                Some(HealthPreview::Heal(_)) if fi + 0.25 <= filled => ('━', fill_color),
                Some(HealthPreview::Fight { weapon, bare }) if fi + 0.25 <= filled => {
                    // Any cell showing current health, including the half cell at the end of the
                    // fill. Clamping to `hp` gives that half cell the colour of the top segment.
                    let at = cell_hp.min(hp as f32);
                    let kept = weapon.unwrap_or(bare).max(0) as f32;
                    let (ch, fg) = if at <= bare.max(0) as f32 {
                        ('━', fill_color)
                    } else if at <= kept {
                        // Only lost if you fight bare-handed.
                        ('╍', th.damage.mix(th.canvas, 0.5))
                    } else {
                        ('━', ghost_color)
                    };
                    (if fi + 0.75 <= filled { ch } else { '╸' }, fg)
                }
                _ if fi + 0.75 <= filled => ('━', fill_color),
                _ if fi + 0.25 <= filled => ('╸', fill_color),
                _ if fi + 0.5 <= ghost => ('━', ghost_color),
                _ => ('━', th.dark_gray),
            };
            self.canvas.put(bx + i, y, ch, fg);
        }

        let right = l.content.right();
        if let Some(preview) = preview {
            // While a card is focused, the right side shows the health you'd end up with.
            let result = |v: i32| {
                if v <= 0 {
                    span("dead", th.damage)
                } else {
                    span(v.to_string(), th.text)
                }
            };
            let mut line = vec![span("→ ", th.text_subtle)];
            match preview {
                HealthPreview::Heal(to) => line.push(span(to.to_string(), th.heal)),
                HealthPreview::Fight {
                    weapon: Some(w),
                    bare,
                } if w != bare => {
                    line.push(result(w));
                    line.push(span(" or ", th.text_subtle));
                    let mut b = result(bare);
                    if bare > 0 {
                        b.1 = th.text_muted;
                    }
                    line.push(b);
                }
                HealthPreview::Fight { bare, .. } => line.push(result(bare)),
            }
            self.draw_spans(right - spans_width(&line), y, &line, right);
            return;
        }

        // One potion per room: show whether this room's has been used.
        let used = self.game.potion_used();
        let label = if used { "potion used" } else { "potion ready" };
        let lx = right - label.len() as i32;
        self.canvas.put(
            lx - 3,
            y,
            th.suit(Suit::Hearts),
            if used {
                th.light_gray
            } else {
                th.kind(Kind::Potion)
            },
        );
        self.canvas.text(
            lx,
            y,
            label,
            if used { th.text_subtle } else { th.text_muted },
        );
    }

    /// What the focused card (or the one awaiting a weapon choice) would do to your health.
    /// Hidden while anything is animating, so it never disagrees with the bar.
    fn health_preview(&self) -> Option<HealthPreview> {
        if !self.accepting_play()
            || (self.hp_shown - self.hp_target as f32).abs() > 0.01
            || self.sprites.iter().any(|s| self.now < s.end())
        {
            return None;
        }
        let slot = self.pending_fight.or(self.focus)?;
        if self.deal_start[slot] > self.now {
            return None;
        }
        let hp = self.game.health();
        match self.game.preview(slot)? {
            Preview::Heal(n) if n > 0 => Some(HealthPreview::Heal(hp + n)),
            Preview::Fight { weapon, bare } => {
                let weapon = weapon.map(|d| hp - d);
                let bare = hp - bare;
                // In the weapon prompt, hovering a choice narrows the preview to it.
                Some(match (self.pending_fight.is_some(), self.hover) {
                    (true, Some(Action::UseWeapon)) if weapon.is_some() => HealthPreview::Fight {
                        weapon: None,
                        bare: weapon.unwrap(),
                    },
                    (true, Some(Action::BareHands)) => HealthPreview::Fight { weapon: None, bare },
                    _ => HealthPreview::Fight { weapon, bare },
                })
            }
            _ => None,
        }
    }

    fn deck_display_count(&self) -> usize {
        let now = self.now;
        let waiting = self.deal_start.iter().filter(|&&t| now < t).count();
        let incoming = self
            .sprites
            .iter()
            .filter(|s| s.to == Anchor::Deck && now < s.end())
            .count();
        (self.game.deck_len() + waiting).saturating_sub(incoming)
    }

    fn draw_deck(&mut self, l: &Layout) {
        let th = self.theme;
        let (x, y) = l.deck;
        let count = self.deck_display_count();
        let size = l.card;
        if count == 0 {
            art::draw_placeholder(&mut self.canvas, &th, x, y, size, "empty");
        } else {
            let any = Card::new(Suit::Spades, 2);
            if count > 1 {
                art::draw_card(&mut self.canvas, &th, x, y - 1, size, any, CardLook::down());
            }
            art::draw_card(&mut self.canvas, &th, x, y, size, any, CardLook::down());
        }
        let label = [
            span("deck ", th.text_subtle),
            span(count.to_string(), th.text_muted),
        ];
        self.draw_centered(x + size.w() / 2, l.hint_y, &label);
    }

    fn draw_weapon(&mut self, l: &Layout) {
        let th = self.theme;
        let size = l.card;
        let (x, y) = l.fan_pos(0);
        let Some(weapon) = self.shown_weapon else {
            art::draw_placeholder(&mut self.canvas, &th, x, y, size, "unarmed");
            return;
        };
        art::draw_card(
            &mut self.canvas,
            &th,
            x,
            y,
            size,
            weapon,
            CardLook::fanned(),
        );
        let hidden = self.shown_slain.len().saturating_sub(MAX_FANNED);
        let visible: Vec<Card> = self.shown_slain[hidden..].to_vec();
        for (i, monster) in visible.iter().enumerate() {
            let (fx, fy) = l.fan_pos(i + 1);
            art::draw_card(
                &mut self.canvas,
                &th,
                fx,
                fy,
                size,
                *monster,
                CardLook::fanned(),
            );
        }
        if hidden > 0 {
            let (fx, fy) = l.fan_pos(1);
            self.canvas
                .text(fx, fy - 1, &format!("+{hidden}"), th.text_subtle);
        }

        let mut label = vec![span(th.card(weapon), th.kind(weapon.kind()))];
        match self.shown_slain.last() {
            Some(last) => {
                label.push(span(" only below ", th.text_subtle));
                label.push(span(last.rank_label(), th.warning));
            }
            None => label.push(span(" fresh", th.text_subtle)),
        }
        self.draw_spans(x, l.hint_y, &label, l.content.right());
    }

    /// Deal progress for a slot: `None` while the card is still in the deck.
    fn deal_progress(&self, slot: usize) -> Option<f32> {
        let start = self.deal_start[slot];
        if self.now < start {
            return None;
        }
        let dur = self.d(DEAL_TIME);
        Some(if dur <= 0.0 {
            1.0
        } else {
            clamp01((self.now - start) / dur)
        })
    }

    fn draw_room(&mut self, l: &Layout) {
        let th = self.theme;
        let size = l.card;
        let order: Vec<usize> = {
            let mut o: Vec<usize> = (0..4).collect();
            // Draw the raised card last so its shadow lands on its neighbours.
            if let Some(f) = self.pending_fight.or(self.focus) {
                o.retain(|&s| s != f);
                o.push(f);
            }
            o
        };

        for &slot in &order {
            let (sx, sy) = l.room[slot];
            let card = self.game.room()[slot];
            let progress = card.and_then(|_| self.deal_progress(slot));
            let leaving = self
                .sprites
                .iter()
                .any(|s| s.from == Anchor::Slot(slot) && self.now < s.start);
            if progress.is_none_or(|p| p < 1.0) && !leaving {
                art::draw_placeholder(&mut self.canvas, &th, sx, sy, size, "");
            }
            let (Some(card), Some(p)) = (card, progress) else {
                continue;
            };

            if p < 1.0 {
                // Travelling from the deck, flipping face up on arrival.
                let (dx, dy) = l.deck;
                let m = ease_out_cubic(clamp01(p / 0.65));
                let x = lerp(dx as f32, sx as f32, m).round() as i32;
                let y = flight_y(dy as f32, sy as f32, (sx - dx) as f32, m).round() as i32;
                let y = y.max(l.hp_y + 1);
                art::draw_card(&mut self.canvas, &th, x, y, size, card, flip_look(p, 0.55));
                continue;
            }

            let lift = self.lift[slot];
            let raised = lift > 0.5;
            let mut look = CardLook::up();
            if raised {
                look.border = Some(th.card_focus);
            }
            if self.pending_fight.is_some_and(|f| f != slot) {
                look.alpha = 0.45;
            }
            art::draw_card(
                &mut self.canvas,
                &th,
                sx,
                sy - lift.round() as i32,
                size,
                card,
                look,
            );
            if self.accepting_play() {
                self.hits.push((l.slot_rect(slot), Action::Play(slot)));
            }
        }
    }

    fn anchor_pos(&self, l: &Layout, anchor: Anchor) -> (f32, f32) {
        let (x, y) = match anchor {
            Anchor::Slot(i) => l.room[i],
            Anchor::Deck => l.deck,
            Anchor::Fan(i) => l.fan_pos(i),
            Anchor::Health => {
                let (bx, bw) = self.hp_bar(l);
                let x = bx + (bw as f32 * self.hp_target.max(0) as f32 / MAX_HEALTH as f32) as i32;
                (x - l.card.w() / 2, l.hp_y - l.card.h() / 2)
            }
        };
        (x as f32, y as f32)
    }

    fn draw_sprite(&mut self, l: &Layout, s: &Sprite) {
        let th = self.theme;
        let u = self.now - s.start;
        let (mut fx, mut fy) = self.anchor_pos(l, s.from);
        // Cards leave the room from their raised position.
        if matches!(s.from, Anchor::Slot(_)) && s.motion != Motion::FlyFaceDown {
            fy -= 1.0;
        }
        let (tx, ty) = self.anchor_pos(l, s.to);
        let p = if u < s.hold || s.dur <= 0.0 {
            if u >= s.hold { 1.0 } else { 0.0 }
        } else {
            clamp01((u - s.hold) / s.dur)
        };
        let holding = u >= 0.0 && u < s.hold;
        let jitter = if ((self.now * 36.0) as i32) % 2 == 0 {
            1.0
        } else {
            -1.0
        };
        let mut look = CardLook::up();
        look.in_fan = matches!(s.from, Anchor::Fan(_)) || matches!(s.to, Anchor::Fan(_));
        let (mut x, mut y) = (fx, fy);

        match s.motion {
            Motion::Strike | Motion::Shatter => {
                if holding {
                    fx += jitter;
                    look.border = Some(th.damage);
                    x = fx;
                }
                if s.motion == Motion::Strike {
                    let m = ease_in_out_cubic(p);
                    x = lerp(x, tx, m);
                    y = lerp(fy, ty, m);
                } else if p > 0.0 {
                    look.border = Some(th.damage);
                    look.alpha = 1.0 - p;
                    look.desaturate = p;
                }
            }
            Motion::Fly => {
                let m = ease_in_out_cubic(p);
                x = lerp(fx, tx, m);
                y = flight_y(fy, ty, tx - fx, m).max((l.hp_y + 1) as f32);
            }
            Motion::FlyFaceDown => {
                let m = ease_in_out_cubic(p);
                x = lerp(fx, tx, m);
                y = flight_y(fy, ty, tx - fx, m).max((l.hp_y + 1) as f32);
                look.squash = (PI * p).cos().abs();
                look.face_up = p < 0.5;
            }
            Motion::Rise => {
                let m = ease_in_out_cubic(p);
                x = lerp(fx, tx, m);
                y = lerp(fy, ty, m);
                look.alpha = 1.0 - p * p;
                look.border = Some(th.heal);
            }
            Motion::Fizzle => {
                look.desaturate = if u >= 0.0 {
                    clamp01(u / (s.hold + s.dur).max(0.001))
                } else {
                    0.0
                };
                look.alpha = 1.0 - p;
            }
        }
        art::draw_card(
            &mut self.canvas,
            &th,
            x.round() as i32,
            y.round() as i32,
            l.card,
            s.card,
            look,
        );
    }

    fn draw_floaters(&mut self, l: &Layout) {
        let th = self.theme;
        let floaters = std::mem::take(&mut self.floaters);
        for f in &floaters {
            let p = clamp01((self.now - f.start) / f.dur);
            let (cx, y) = match f.at {
                Anchor::Slot(i) => (l.room[i].0 + l.card.w() / 2, l.room[i].1 - 1),
                Anchor::Health => {
                    let (bx, bw) = self.hp_bar(l);
                    (
                        bx + (bw as f32 * self.hp_target.max(0) as f32 / MAX_HEALTH as f32) as i32,
                        l.hp_y - 1,
                    )
                }
                Anchor::Deck => (l.deck.0 + l.card.w() / 2, l.deck.1 - 1),
                Anchor::Fan(i) => (l.fan_pos(i).0 + l.card.w() / 2, l.fan_pos(i).1 - 1),
            };
            // Numbers by the health bar sit just under it; the rest drift upwards.
            let y = if f.at == Anchor::Health {
                l.hp_y + 1
            } else {
                y - (1.5 * ease_out_cubic(p)).round() as i32
            };
            let color = th.canvas.mix(f.color, 1.0 - p * p * p);
            let x = cx - f.text.chars().count() as i32 / 2;
            self.canvas.text_bold(x, y, &f.text, color);
        }
        self.floaters = floaters;
    }

    fn draw_hints(&mut self, l: &Layout) {
        let th = self.theme;
        if !self.accepting_play() {
            return;
        }
        let roomy = l.card.w() >= 13;
        for slot in 0..4 {
            if self.deal_progress(slot).is_none_or(|p| p < 1.0) {
                continue;
            }
            let Some(preview) = self.game.preview(slot) else {
                continue;
            };
            let health = self.game.health();
            let mut outcome: Spans = Vec::new();
            match preview {
                Preview::Fight { weapon, bare } => {
                    let best = weapon.unwrap_or(bare);
                    let lethal = best >= health;
                    let color = match best {
                        _ if lethal => th.damage,
                        0 => th.text_subtle,
                        _ => th.text,
                    };
                    outcome.push(span(
                        format!("−{best}{}", if lethal { "!" } else { "" }),
                        color,
                    ));
                    if roomy && weapon.is_some() {
                        outcome.push(span(format!(" / −{bare}"), th.text_subtle));
                    }
                }
                Preview::Equip => outcome.push(span("equip", th.weapon)),
                Preview::Heal(h) => {
                    let color = if h > 0 { th.heal } else { th.text_subtle };
                    outcome.push(span(format!("+{h}"), color));
                }
                Preview::Wasted => outcome.push(span(
                    if l.card.w() >= 11 { "wasted" } else { "+0" },
                    th.warning,
                )),
            }

            let key = (slot + 1).to_string();
            let w = 3 + 1 + spans_width(&outcome);
            let x = l.room[slot].0 + (l.card.w() - w) / 2;
            let focused = self.focus == Some(slot);
            let (bg, fg) = if focused {
                (th.light_gray, th.text)
            } else {
                (th.mid_gray, th.text)
            };
            for (i, ch) in format!(" {key} ").chars().enumerate() {
                self.canvas.set_bg(x + i as i32, l.hint_y, bg);
                self.canvas.put_bold(x + i as i32, l.hint_y, ch, fg);
            }
            self.draw_spans(x + 4, l.hint_y, &outcome, i32::MAX);
            self.hits
                .push((Rect::new(x, l.hint_y, w, 1), Action::Play(slot)));
        }
    }

    fn draw_log(&mut self, l: &Layout) {
        let th = self.theme;
        let x = l.room[0].0;
        let max_x = l.content.right();
        let lines: Vec<_> = self
            .log
            .iter()
            .rev()
            .take(LOG_LINES as usize)
            .cloned()
            .collect();
        for (k, line) in lines.iter().enumerate() {
            let age_fade = [1.0, 0.55, 0.3][k.min(2)];
            let appear = if self.config.reduced_motion {
                1.0
            } else {
                clamp01((self.now - line.at) / 0.25)
            };
            let alpha = age_fade * appear;
            let spans: Spans = line
                .spans
                .iter()
                .map(|(t, c)| (t.clone(), th.canvas.mix(*c, alpha)))
                .collect();
            let slide = ((1.0 - ease_out_cubic(appear)) * 2.0).round() as i32;
            self.draw_spans(x - slide, l.log_y + k as i32, &spans, max_x);
        }
    }

    fn draw_fight_prompt(&mut self, l: &Layout, slot: usize) {
        let th = self.theme;
        let (Some(monster), Some(weapon)) = (self.game.room()[slot], self.game.weapon()) else {
            return;
        };
        let room_cx = (l.room[0].0 + l.room[3].0 + l.card.w()) / 2;
        let health = self.game.health();
        let with_weapon = self.game.damage(monster, crate::game::Attack::Weapon);
        let bare = self.game.damage(monster, crate::game::Attack::BareHanded);

        let kc = |c: Card| th.kind(c.kind());
        self.draw_centered(
            room_cx,
            l.hint_y,
            &[
                span("Fight ", th.text_muted),
                span(th.card(monster), kc(monster)),
                span(" with ", th.text_muted),
                span(th.card(weapon), kc(weapon)),
                span(" or bare-handed?", th.text_muted),
            ],
        );
        let lethal = |d: i32| (d >= health).then_some(th.damage);
        self.draw_button_row(
            room_cx,
            l.log_y,
            &[
                Button::new(
                    "w",
                    format!("weapon, take {with_weapon}"),
                    Action::UseWeapon,
                )
                .color(lethal(with_weapon)),
                Button::new("b", format!("bare hands, take {bare}"), Action::BareHands)
                    .color(lethal(bare)),
                Button::new("esc", "back", Action::Cancel),
            ],
        );
        self.draw_centered(
            room_cx,
            l.log_y + 2,
            &[
                span("Afterwards ", th.text_subtle),
                span(th.card(weapon), kc(weapon)),
                span(" only works on monsters below ", th.text_subtle),
                span(monster.rank_label(), th.warning),
                span(".", th.text_subtle),
            ],
        );
    }

    fn draw_footer(&mut self, l: &Layout) {
        let th = self.theme;
        let c = l.content;
        self.draw_rule(c.x, l.footer_y - 1, c.w);
        let playing = self.accepting_play();
        let confirm = self
            .confirm
            .filter(|&(_, deadline)| self.now <= deadline)
            .map(|(a, _)| a);
        let label = |action: Action, normal: &'static str| -> (&'static str, Option<Rgb>) {
            if confirm == Some(action) {
                ("again", Some(th.warning))
            } else {
                (normal, None)
            }
        };
        let (replay, replay_color) = label(Action::Replay, "replay");
        let (restart, restart_color) = label(Action::NewGame, "new run");
        let (quit, quit_color) = label(Action::Quit, "quit");

        let buttons = [
            Button::new("s", "skip room", Action::Skip).enabled(playing && self.game.can_skip()),
            Button::new("?", "rules", Action::ToggleRules),
            Button::new("p", replay, Action::Replay).color(replay_color),
            Button::new("r", restart, Action::NewGame).color(restart_color),
            Button::new("q", quit, Action::Quit).color(quit_color),
        ];
        // Keep spacing stable when a button changes to its confirmation prompt.
        let gap = if c.w >= 76 {
            3
        } else if c.w >= 70 {
            2
        } else {
            1
        };
        let mut x = c.x;
        for b in &buttons {
            x += self.draw_button(x, l.footer_y, b) + gap;
        }
        x -= gap;

        let tip = "←/→ select  enter play";
        let tx = c.right() - tip.chars().count() as i32;
        if playing && tx > x + gap {
            self.canvas.text(tx, l.footer_y, tip, th.text_subtle);
        }
    }

    // ---- Overlays ----

    /// Two staggered pairs of bursts behind the victory panel.
    fn draw_sparks(&mut self, panel: Rect, t: f32) {
        let th = self.theme;
        for burst in 0..4 {
            let p = t - 0.15 * burst as f32;
            if !(0.0..1.0).contains(&p) {
                continue;
            }
            let x = if burst % 2 == 0 {
                panel.x
            } else {
                panel.right() - 1
            };
            let y = panel.y + if burst < 2 { 4 } else { panel.h - 5 };
            for i in 0..18 {
                let angle = std::f32::consts::TAU * i as f32 / 18.0;
                let radius = ease_out_cubic(p) * (5 + i % 4) as f32;
                let dx = 2.0 * radius * angle.cos();
                let dy = radius * angle.sin() + 6.0 * p * p;
                let colour = [th.highlight, th.text, th.card_focus][i % 3];
                let ch = if p < 0.4 { '✦' } else { '·' };
                self.canvas.put(
                    x + dx.round() as i32,
                    y + dy.round() as i32,
                    ch,
                    colour.mix(th.canvas, p * p),
                );
            }
        }
    }

    fn draw_result(&mut self) {
        self.hits.clear();
        let th = self.theme;
        let Some(start) = self.result_start else {
            return;
        };
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let t = self.now - start;
        let a = ease_out_cubic(t / 0.35);
        let full = self.canvas.full();
        self.canvas.tint(full, th.canvas, 0.65 * a);

        let pw = 58.min(w - 2);
        let ph = 18.min(h);
        let px = (w - pw) / 2;
        let py = (h - ph) / 2 + ((1.0 - a) * 2.0).round() as i32;
        let panel = Rect::new(px, py, pw, ph);
        if !self.config.reduced_motion && self.game.phase() == Phase::Won {
            self.draw_sparks(panel, t);
        }
        art::draw_panel(&mut self.canvas, panel, th.surface, th.mid_gray);
        let cx = px + pw / 2;

        let won = self.game.phase() == Phase::Won;
        let stats = self.game.stats();
        if won {
            self.draw_centered(cx, py + 3, &[span("V I C T O R Y", th.text)]);
            self.draw_centered(
                cx,
                py + 5,
                &[span("You made it through the dungeon.", th.text_muted)],
            );
        } else {
            self.draw_centered(cx, py + 3, &[span("D E F E A T E D", th.damage)]);
            let mut sub = vec![span("Slain by ", th.text_muted)];
            if let Some(k) = self.game.killer() {
                sub.push(span(th.card(k), th.text));
            }
            sub.push(span(format!(" in room {}.", stats.room), th.text_muted));
            self.draw_centered(cx, py + 5, &sub);
        }
        for x in px..px + pw {
            if let Some(cell) = self.canvas.cell_mut(x, py + 3)
                && cell.ch != ' '
            {
                cell.bold = true;
            }
        }

        self.draw_centered(cx, py + 7, &[span("score", th.text_subtle)]);
        let score = self.game.score();
        let counted = (score as f32 * ease_out_cubic((t - 0.2) / 0.9)).round() as i32;
        let digits = counted.to_string();
        let dw = art::small_text_width(&digits);
        art::draw_small_text(&mut self.canvas, cx - dw / 2, py + 9, &digits, th.text);

        let stat = |label: &str, value: i32| {
            [
                span(format!("{label} "), th.text_subtle),
                span(value.to_string(), th.text_muted),
            ]
        };
        let mut line: Spans = Vec::new();
        for (i, (label, value)) in [
            ("rooms", stats.room as i32),
            ("slain", stats.monsters_slain as i32),
            ("damage", stats.damage_taken),
            ("healed", stats.healed),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                line.push(span("   ", th.text_subtle));
            }
            line.extend(stat(label, value));
        }
        self.draw_centered(cx, py + 13, &line);

        self.draw_button_row(
            cx,
            py + 15,
            &[
                Button::new("enter", "new run", Action::NewGame),
                Button::new("p", "replay", Action::Replay),
                Button::new("q", "quit", Action::Quit),
            ],
        );
        self.fade_in(panel, a);
    }

    fn draw_rules(&mut self) {
        let th = self.theme;
        let (w, h) = (self.canvas.width(), self.canvas.height());
        let full = self.canvas.full();
        self.canvas.tint(full, th.canvas, 0.75);

        let m = th.text_muted;
        let t = th.text;
        let monster = th.kind(Kind::Monster);
        let weapon = th.kind(Kind::Weapon);
        let potion = th.kind(Kind::Potion);
        let lines: Vec<Spans> = vec![
            vec![span("H O W   T O   P L A Y", t)],
            vec![],
            vec![span(
                "Survive all 44 cards of the dungeon. You start with 20 health.",
                m,
            )],
            vec![],
            vec![span(
                "Each room deals 4 cards. Play 3 of them, one at a time; the last",
                m,
            )],
            vec![span(
                "card stays for the next room. Or skip the room: its cards go to",
                m,
            )],
            vec![span(
                "the bottom of the deck. You can't skip two rooms in a row.",
                m,
            )],
            vec![],
            vec![
                span(
                    format!("{} {}  ", th.suit(Suit::Spades), th.suit(Suit::Clubs)),
                    monster,
                ),
                span("Monsters ", t),
                span("hit for their rank: J 11, Q 12, K 13, A 14.", m),
            ],
            vec![
                span(format!("{}    ", th.suit(Suit::Diamonds)), weapon),
                span("Weapons  ", t),
                span("soften each blow by their rank. Once a weapon", m),
            ],
            vec![span(
                "              slays a monster, it only works on weaker ones.",
                m,
            )],
            vec![
                span(format!("{}    ", th.suit(Suit::Hearts)), potion),
                span("Potions  ", t),
                span("heal their rank, up to 20. One per room counts.", m),
            ],
            vec![],
            vec![
                span("Survive: ", t),
                span("your score is the health you have left, plus the", m),
            ],
            vec![span(
                "         potion if your last card healed you at full health.",
                m,
            )],
            vec![
                span("Die:     ", t),
                span("your final health minus every monster still waiting.", m),
            ],
            vec![],
            vec![
                span("Keys     ", t),
                span("1-4 play   ←/→ select   s skip   p replay   r new run", m),
            ],
        ];
        let pw = 76.min(w - 2);
        let ph = (lines.len() as i32 + 7).min(h);
        let px = (w - pw) / 2;
        let py = (h - ph) / 2;
        art::draw_panel(
            &mut self.canvas,
            Rect::new(px, py, pw, ph),
            th.surface,
            th.mid_gray,
        );
        for (i, line) in lines.iter().enumerate() {
            self.draw_spans(px + 5, py + 3 + i as i32, line, px + pw - 2);
        }
        for x in px + 5..px + pw - 2 {
            if let Some(cell) = self.canvas.cell_mut(x, py + 3) {
                cell.bold = true;
            }
        }
        self.draw_centered(
            px + pw / 2,
            py + ph - 2,
            &[span("press any key to close", th.text_subtle)],
        );
    }
}

/// Look for a card that travels face down and flips face up from `flip_at` onwards.
fn flip_look(p: f32, flip_at: f32) -> CardLook {
    if p < flip_at {
        return CardLook::down();
    }
    let q = clamp01((p - flip_at) / (1.0 - flip_at));
    CardLook {
        face_up: q >= 0.5,
        squash: (PI * q).cos().abs(),
        ..CardLook::up()
    }
}

/// What the header's progress row shows, and the room around it.
struct Progress<'a> {
    label: &'a str,
    done: usize,
    total: usize,
    /// Cells taken by the title on the left and the counters on the right.
    left: i32,
    right: i32,
}
