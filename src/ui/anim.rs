//! Easing curves and the small amount of animation state shared by the screens.

use crate::card::Card;

use crate::theme::Rgb;

pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Lift longer throws higher, with zero lift at either endpoint.
pub fn flight_y(from: f32, to: f32, dx: f32, t: f32) -> f32 {
    let lift = (dx.abs() / 14.0).min(3.0);
    lerp(from, to, t) - lift * 4.0 * t * (1.0 - t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - clamp01(t)).powi(3)
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Frame-rate independent exponential approach of `value` towards `target`.
pub fn approach(value: &mut f32, target: f32, rate: f32, dt: f32) {
    *value += (target - *value) * (1.0 - (-rate * dt).exp());
    if (target - *value).abs() < 0.001 {
        *value = target;
    }
}

/// A place on the table, resolved against the current layout each frame so that animations
/// survive terminal resizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Slot(usize),
    Deck,
    Fan(usize),
    /// A point near the health bar, used for potions and heal numbers.
    Health,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Lift and shake at the origin, then fly to the destination.
    Strike,
    /// Fly to the destination face up.
    Fly,
    /// Flip face down while flying (cards returning to the deck).
    FlyFaceDown,
    /// Shake, then fade out where it stands.
    Shatter,
    /// Float upwards while fading out.
    Rise,
    /// Grey out and fade where it stands.
    Fizzle,
}

/// A card moving across the table after it has left the game state.
#[derive(Clone, Debug)]
pub struct Sprite {
    pub card: Card,
    pub from: Anchor,
    pub to: Anchor,
    pub start: f32,
    pub hold: f32,
    pub dur: f32,
    pub motion: Motion,
}

impl Sprite {
    pub fn end(&self) -> f32 {
        self.start + self.hold + self.dur
    }
}

/// Rising text such as "−7" or "+5".
#[derive(Clone, Debug)]
pub struct Floater {
    pub text: String,
    pub color: Rgb,
    pub at: Anchor,
    pub start: f32,
    pub dur: f32,
}

/// Something that should happen at a scheduled moment, usually when a sprite lands.
#[derive(Clone, Debug)]
pub enum Cue {
    SetHealth(i32),
    HealGlow,
    Float(Floater),
    Flash { color: Rgb, strength: f32 },
    Shake { amp: f32 },
    SetWeapon(Option<Card>),
    PushSlain(Card),
    ShowResult,
}

#[derive(Clone, Copy, Debug)]
pub struct Pulse {
    pub start: f32,
    pub dur: f32,
}

impl Pulse {
    pub const IDLE: Pulse = Pulse {
        start: f32::NEG_INFINITY,
        dur: 0.0,
    };

    pub fn new(start: f32, dur: f32) -> Self {
        Self { start, dur }
    }

    /// 1 at the start, decaying to 0 at the end.
    pub fn strength(&self, now: f32) -> f32 {
        if self.dur <= 0.0 {
            return 0.0;
        }
        let t = (now - self.start) / self.dur;
        if (0.0..1.0).contains(&t) {
            (1.0 - t).powi(2)
        } else {
            0.0
        }
    }
}
