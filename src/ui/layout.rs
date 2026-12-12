//! Screen geometry for the table, recomputed every frame from the terminal size.
//!
//! The layout picks the largest card size that fits, then shares out the spare columns and
//! rows: first to the gaps between elements (each up to a cap), and whatever is left becomes
//! an even margin, so the table stays centred and never sprawls on a huge terminal.

use crate::game::ROOM_SIZE;

use super::art::CardSize;
use super::canvas::Rect;

/// Slain monsters drawn on top of the weapon before older ones are collapsed.
pub const MAX_FANNED: usize = 3;
/// Lines of the action log.
pub const LOG_LINES: i32 = 3;

/// A gap that can grow from `min` to `max` cells.
#[derive(Clone, Copy)]
struct Flex {
    min: i32,
    max: i32,
}

/// Horizontal spacing for each card size: between room cards, and between the deck, the room
/// and the weapon.
fn h_gaps(card: CardSize) -> (Flex, Flex) {
    match card {
        CardSize::Compact => (Flex { min: 1, max: 2 }, Flex { min: 3, max: 5 }),
        CardSize::Small => (Flex { min: 2, max: 3 }, Flex { min: 3, max: 6 }),
        CardSize::Large => (Flex { min: 2, max: 3 }, Flex { min: 3, max: 7 }),
        CardSize::Huge => (Flex { min: 3, max: 4 }, Flex { min: 4, max: 8 }),
    }
}

/// Vertical gaps, top to bottom: rule→health, health→cards (includes the row cards lift
/// into), cards→hints, hints→log, log→footer rule. Cards bigger than compact only get picked
/// when there's room for slightly larger gaps too, so a size upgrade never costs breathing room.
fn v_gaps(card: CardSize) -> [Flex; 5] {
    let mins = match card {
        CardSize::Compact => [1, 2, 1, 1, 1],
        _ => [2, 2, 1, 1, 2],
    };
    let maxes = [2, 4, 2, 2, 3];
    std::array::from_fn(|i| Flex {
        min: mins[i],
        max: maxes[i],
    })
}
/// Order in which spare rows are handed out (indices into `v_gaps`).
const V_PRIORITY: [usize; 5] = [1, 0, 4, 2, 3];
/// Narrowest room-to-weapon gap that gets a divider: the card shadow, then a clear column on
/// each side of the line.
const MIN_DIVIDER_GAP: i32 = 5;
/// Columns kept clear on each side.
const MIN_SIDE_MARGIN: i32 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub card: CardSize,
    /// Bounding box of everything on the table.
    pub content: Rect,
    pub header_y: i32,
    pub hp_y: i32,
    pub deck: (i32, i32),
    pub room: [(i32, i32); ROOM_SIZE],
    pub weapon: (i32, i32),
    pub fan_step: i32,
    pub hint_y: i32,
    pub log_y: i32,
    pub footer_y: i32,
}

impl Layout {
    /// `None` when the terminal is too small to play.
    pub fn compute(w: u16, h: u16) -> Option<Self> {
        CardSize::ALL
            .into_iter()
            .find_map(|card| Self::with_card(card, w as i32, h as i32))
    }

    /// The smallest terminal the table fits in.
    pub fn min_size() -> (i32, i32) {
        let card = CardSize::Compact;
        let (gap, side) = h_gaps(card);
        (
            width(card, gap.min, side.min) + 2 * MIN_SIDE_MARGIN,
            height(card, &v_gaps(card).map(|g| g.min)),
        )
    }

    fn with_card(card: CardSize, w: i32, h: i32) -> Option<Self> {
        let (gap_flex, side_flex) = h_gaps(card);
        let v_flex = v_gaps(card);
        let mut v = v_flex.map(|g| g.min);
        let (mut gap, mut side) = (gap_flex.min, side_flex.min);
        if width(card, gap, side) + 2 * MIN_SIDE_MARGIN > w || height(card, &v) > h {
            return None;
        }

        // Spare columns: widen the gaps between room cards first, then the side gaps.
        while gap < gap_flex.max && width(card, gap + 1, side) + 2 * MIN_SIDE_MARGIN <= w {
            gap += 1;
        }
        while side < side_flex.max && width(card, gap, side + 1) + 2 * MIN_SIDE_MARGIN <= w {
            side += 1;
        }
        // Spare rows: one at a time, round-robin in priority order, so every gap grows evenly.
        let mut grew = true;
        while grew {
            grew = false;
            for &i in &V_PRIORITY {
                if v[i] < v_flex[i].max {
                    v[i] += 1;
                    if height(card, &v) <= h {
                        grew = true;
                    } else {
                        v[i] -= 1;
                    }
                }
            }
        }

        let content_w = width(card, gap, side);
        let content_h = height(card, &v);
        let x0 = (w - content_w) / 2;
        let y0 = (h - content_h) / 2;

        let header_y = y0;
        let hp_y = header_y + 2 + v[0];
        let cards_y = hp_y + 1 + v[1];
        let hint_y = cards_y + card.h() + v[2];
        let log_y = hint_y + 1 + v[3];
        let footer_y = log_y + LOG_LINES + v[4] + 1;

        let room_x = x0 + card.w() + side;
        let mut room = [(0, 0); ROOM_SIZE];
        for (i, pos) in room.iter_mut().enumerate() {
            *pos = (room_x + i as i32 * (card.w() + gap), cards_y);
        }
        Some(Layout {
            card,
            content: Rect::new(x0, y0, content_w, content_h),
            header_y,
            hp_y,
            deck: (x0, cards_y),
            room,
            weapon: (room_x + room_width(card, gap) + side, cards_y),
            fan_step: card.fan_step(),
            hint_y,
            log_y,
            footer_y,
        })
    }

    /// Column of the divider between the room and the weapon area, centred in the gap.
    /// `None` when the gap is too narrow to fit it without crowding the cards, as in the
    /// compact layout.
    pub fn divider_x(&self) -> Option<i32> {
        let room_right = self.room[ROOM_SIZE - 1].0 + self.card.w();
        let gap = self.weapon.0 - room_right;
        (gap >= MIN_DIVIDER_GAP).then_some(room_right + gap / 2)
    }

    pub fn slot_rect(&self, slot: usize) -> Rect {
        let (x, y) = self.room[slot];
        Rect::new(x, y - 1, self.card.w(), self.card.h() + 1)
    }

    /// Where the `index`-th visible card of the weapon fan sits (0 is the weapon itself).
    pub fn fan_pos(&self, index: usize) -> (i32, i32) {
        (self.weapon.0 + index as i32 * self.fan_step, self.weapon.1)
    }
}

fn room_width(card: CardSize, gap: i32) -> i32 {
    card.w() * ROOM_SIZE as i32 + gap * (ROOM_SIZE as i32 - 1)
}

/// Deck, room and weapon fan side by side.
fn width(card: CardSize, gap: i32, side: i32) -> i32 {
    let fan = card.w() + card.fan_step() * MAX_FANNED as i32;
    card.w() + side + room_width(card, gap) + side + fan
}

/// Header, rule, health, cards, hints, log, footer rule and footer, plus the gaps between.
fn height(card: CardSize, v: &[i32; 5]) -> i32 {
    let fixed = 1 + 1 + 1 + card.h() + 1 + LOG_LINES + 1 + 1;
    fixed + v.iter().sum::<i32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_bigger_cards_on_bigger_terminals() {
        assert_eq!(Layout::compute(80, 24).unwrap().card, CardSize::Compact);
        assert_eq!(Layout::compute(100, 26).unwrap().card, CardSize::Small);
        assert_eq!(Layout::compute(115, 30).unwrap().card, CardSize::Large);
        assert_eq!(Layout::compute(160, 45).unwrap().card, CardSize::Huge);
        // Height limits the size too.
        assert_eq!(Layout::compute(200, 24).unwrap().card, CardSize::Small);
        assert_eq!(Layout::compute(200, 22).unwrap().card, CardSize::Compact);
    }

    #[test]
    fn divider_only_where_it_fits() {
        assert_eq!(Layout::compute(80, 24).unwrap().divider_x(), None);
        assert!(Layout::compute(120, 32).unwrap().divider_x().is_some());
        assert!(Layout::compute(160, 45).unwrap().divider_x().is_some());
    }

    #[test]
    fn minimum_size_is_exact() {
        let (w, h) = Layout::min_size();
        assert!(Layout::compute(w as u16, h as u16).is_some());
        assert!(Layout::compute(w as u16 - 1, h as u16).is_none());
        assert!(Layout::compute(w as u16, h as u16 - 1).is_none());
    }

    #[test]
    fn everything_stays_on_screen() {
        for w in 60..220u16 {
            for h in 15..60u16 {
                let Some(l) = Layout::compute(w, h) else {
                    continue;
                };
                let c = l.content;
                assert!(
                    c.x >= MIN_SIDE_MARGIN && c.right() <= w as i32 - MIN_SIDE_MARGIN,
                    "{w}x{h}"
                );
                assert!(c.y >= 0 && c.bottom() <= h as i32, "{w}x{h}");
                assert_eq!(l.footer_y, c.bottom() - 1, "{w}x{h}");
                // The divider sits clear of the last room card and of the weapon.
                if let Some(d) = l.divider_x() {
                    assert!(d > l.room[ROOM_SIZE - 1].0 + l.card.w() + 1, "{w}x{h}");
                    assert!(d < l.weapon.0 - 1, "{w}x{h}");
                }
                let (fx, _) = l.fan_pos(MAX_FANNED);
                assert!(fx + l.card.w() <= c.right(), "{w}x{h}");
            }
        }
    }
}
