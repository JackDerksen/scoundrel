//! Card rendering and block-letter fonts.

use crate::card::{Card, Suit};

use super::canvas::{Canvas, Rect};
use crate::theme::{CardBack, Rgb, Theme};

// ---- Fonts ----

/// Three-row glyphs built from half blocks, for big card ranks and scores.
fn small_glyph(ch: char) -> &'static [&'static str; 3] {
    match ch {
        '0' => &["█▀█", "█ █", "▀▀▀"],
        '1' => &["▄█", " █", " ▀"],
        '2' => &["▀▀█", "█▀▀", "▀▀▀"],
        '3' => &["▀▀█", " ▀█", "▀▀▀"],
        '4' => &["█ █", "▀▀█", "  ▀"],
        '5' => &["█▀▀", "▀▀█", "▀▀▀"],
        '6' => &["█▀▀", "█▀█", "▀▀▀"],
        '7' => &["▀▀█", "  █", "  ▀"],
        '8' => &["█▀█", "█▀█", "▀▀▀"],
        '9' => &["█▀█", "▀▀█", "▀▀▀"],
        'J' => &["  █", "▄ █", "▀▀▀"],
        'Q' => &["█▀▀█", "█  █", "▀▀█▄"],
        'K' => &["█▄▀", "█▀▄", "▀ ▀"],
        'A' => &["▄▀▄", "█▀█", "▀ ▀"],
        '-' => &["   ", "▀▀▀", "   "],
        _ => &["   ", "   ", "   "],
    }
}

pub fn small_text_width(s: &str) -> i32 {
    let glyphs: i32 = s
        .chars()
        .map(|c| small_glyph(c)[0].chars().count() as i32)
        .sum();
    glyphs + (s.chars().count() as i32 - 1).max(0)
}

pub fn draw_small_text(canvas: &mut Canvas, x: i32, y: i32, s: &str, fg: Rgb) {
    let mut cx = x;
    for ch in s.chars() {
        let g = small_glyph(ch);
        for (row, line) in g.iter().enumerate() {
            for (i, gch) in line.chars().enumerate() {
                if gch != ' ' {
                    canvas.put(cx + i as i32, y + row as i32, gch, fg);
                }
            }
        }
        cx += g[0].chars().count() as i32 + 1;
    }
}

/// Five-row title letters.
fn title_glyph(ch: char) -> &'static [&'static str; 5] {
    match ch {
        'S' => &[" ████", "██   ", " ███ ", "   ██", "████ "],
        'C' => &[" ████", "██   ", "██   ", "██   ", " ████"],
        'O' => &[" ███ ", "██ ██", "██ ██", "██ ██", " ███ "],
        'U' => &["██ ██", "██ ██", "██ ██", "██ ██", " ███ "],
        'N' => &["██  ██", "███ ██", "██████", "██ ███", "██  ██"],
        'D' => &["████ ", "██ ██", "██ ██", "██ ██", "████ "],
        'R' => &["████ ", "██ ██", "████ ", "██ ██", "██ ██"],
        'E' => &["█████", "██   ", "████ ", "██   ", "█████"],
        'L' => &["██   ", "██   ", "██   ", "██   ", "█████"],
        _ => &["     ", "     ", "     ", "     ", "     "],
    }
}

pub const TITLE: &str = "SCOUNDREL";
pub const TITLE_HEIGHT: i32 = 5;

pub fn title_width() -> i32 {
    TITLE
        .chars()
        .map(|c| title_glyph(c)[0].chars().count() as i32 + 1)
        .sum::<i32>()
        - 1
}

/// Draws the title banner. `style(letter_index, column)` returns each cell's colour and
/// opacity, which is how the reveal and the shimmer are animated.
pub fn draw_title(
    canvas: &mut Canvas,
    th: &Theme,
    x: i32,
    y: i32,
    style: impl Fn(usize, i32) -> (Rgb, f32),
) {
    let mut cx = x;
    for (i, ch) in TITLE.chars().enumerate() {
        let g = title_glyph(ch);
        for (row, line) in g.iter().enumerate() {
            for (col, gch) in line.chars().enumerate() {
                if gch != ' ' {
                    let px = cx + col as i32;
                    let (color, alpha) = style(i, px - x);
                    // A one-cell drop shadow gives the letters some depth.
                    let shadow = th.canvas.mix(th.mid_gray, alpha);
                    canvas.put(px + 1, y + row as i32 + 1, '█', shadow);
                    canvas.put(px, y + row as i32, gch, th.canvas.mix(color, alpha));
                }
            }
        }
        cx += g[0].chars().count() as i32 + 1;
    }
}

// ---- Cards ----

/// Card sizes, smallest first. The layout picks the largest that fits the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardSize {
    /// 9×5: corner label and kind only. Used when space is tight.
    Compact,
    /// 11×7: the pip gets a blank row above and below.
    Small,
    /// 13×9: a big block-letter rank.
    Large,
    /// 15×11: the big rank with extra room around it.
    Huge,
}

impl CardSize {
    pub const ALL: [CardSize; 4] = [
        CardSize::Huge,
        CardSize::Large,
        CardSize::Small,
        CardSize::Compact,
    ];

    pub const fn w(self) -> i32 {
        match self {
            CardSize::Compact => 9,
            CardSize::Small => 11,
            CardSize::Large => 13,
            CardSize::Huge => 15,
        }
    }

    pub const fn h(self) -> i32 {
        match self {
            CardSize::Compact => 5,
            CardSize::Small => 7,
            CardSize::Large => 9,
            CardSize::Huge => 11,
        }
    }

    /// Column of the corner label, relative to the card.
    const fn inset(self) -> i32 {
        match self {
            CardSize::Compact => 1,
            _ => 2,
        }
    }

    /// How far each card of the weapon fan is shifted: enough to show a corner like `10♦`.
    pub const fn fan_step(self) -> i32 {
        self.inset() + 3
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CardLook {
    pub face_up: bool,
    /// `None` uses the theme's card border.
    pub border: Option<Rgb>,
    /// 1 = fully visible, 0 = invisible. Fading blends towards the canvas.
    pub alpha: f32,
    /// Horizontal scale for the flip animation, 0..=1.
    pub squash: f32,
    /// Washes the card out towards grey (used for wasted potions).
    pub desaturate: f32,
    pub shadow: bool,
    /// Part of the weapon fan, where only the corners of covered cards show. Small cards keep
    /// the suit in their corner there; elsewhere their centre pip already shows it.
    pub in_fan: bool,
}

impl CardLook {
    pub const fn up() -> Self {
        Self {
            face_up: true,
            border: None,
            alpha: 1.0,
            squash: 1.0,
            desaturate: 0.0,
            shadow: true,
            in_fan: false,
        }
    }

    pub const fn fanned() -> Self {
        Self {
            in_fan: true,
            ..Self::up()
        }
    }

    pub const fn down() -> Self {
        Self {
            face_up: false,
            ..Self::up()
        }
    }
}

pub fn draw_card(
    canvas: &mut Canvas,
    th: &Theme,
    x: i32,
    y: i32,
    size: CardSize,
    card: Card,
    look: CardLook,
) {
    if look.alpha <= 0.01 {
        return;
    }
    let full_w = size.w();
    let h = size.h();
    let w = ((full_w as f32 * look.squash).round() as i32).max(1);
    let x = x + (full_w - w) / 2;

    let fade = |c: Rgb| {
        let c = c.mix(th.light_gray, look.desaturate);
        th.canvas.mix(c, look.alpha)
    };

    if look.shadow && look.alpha > 0.5 {
        let shadow = th.canvas.mix(th.shadow, look.alpha);
        for sy in y + 1..=y + h {
            canvas.set_bg(x + w, sy, shadow);
        }
        for sx in x + 1..x + w {
            canvas.set_bg(sx, y + h, shadow);
        }
    }

    let face_bg = fade(if look.face_up {
        th.card_face
    } else {
        th.card_back
    });
    canvas.fill(Rect::new(x, y, w, h), face_bg);
    let border = fade(look.border.unwrap_or(th.card_border));

    if w < 3 {
        for yy in y..y + h {
            canvas.put(x, yy, '│', border);
        }
        return;
    }

    // Rounded frame
    for xx in x + 1..x + w - 1 {
        canvas.put(xx, y, '─', border);
        canvas.put(xx, y + h - 1, '─', border);
    }
    for yy in y + 1..y + h - 1 {
        canvas.put(x, yy, '│', border);
        canvas.put(x + w - 1, yy, '│', border);
    }
    canvas.put(x, y, '╭', border);
    canvas.put(x + w - 1, y, '╮', border);
    canvas.put(x, y + h - 1, '╰', border);
    canvas.put(x + w - 1, y + h - 1, '╯', border);

    // Mid-flip the card is too narrow for its contents.
    if w < full_w {
        if !look.face_up {
            draw_back_pattern(canvas, th, x, y, w, h, &fade);
        }
        return;
    }

    if !look.face_up {
        draw_back_pattern(canvas, th, x, y, w, h, &fade);
        return;
    }

    let kind = card.kind();
    let accent = fade(th.kind(kind));
    let muted = fade(th.text_subtle);
    // On Small cards the centre pip shows the suit, and a second suit in the corner read like
    // two pips, so the corner shows only the rank.
    let corner = if size == CardSize::Small && !look.in_fan {
        card.rank_label().to_string()
    } else {
        th.card(card)
    };

    canvas.text_bold(x + size.inset(), y + 1, &corner, accent);
    let name = kind.name();
    canvas.text(x + (w - name.len() as i32) / 2, y + h - 2, name, muted);
    match size {
        // Too short for a padded pip; the corner already shows the suit.
        CardSize::Compact => {}
        CardSize::Small => canvas.put_bold(x + w / 2, y + 3, th.suit(card.suit), accent),
        CardSize::Large | CardSize::Huge => {
            let rank = card.rank_label();
            let rw = small_text_width(rank);
            // Centre the 3-row rank between the corner row and the kind row.
            let top = y + 1 + (h - 2 - 3) / 2;
            draw_small_text(canvas, x + (w - rw) / 2, top, rank, accent);
        }
    }
}

fn draw_back_pattern(
    canvas: &mut Canvas,
    th: &Theme,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    fade: &dyn Fn(Rgb) -> Rgb,
) {
    let pattern = fade(th.card_back_pattern);
    // Interior size; every card size has odd dimensions, so patterns can be symmetric.
    let (iw, ih) = (w - 2, h - 2);
    for r in 0..ih {
        for c in 0..iw {
            let ch = back_cell(th.back, c, r, iw, ih);
            if ch != ' ' {
                canvas.put(x + 1 + c, y + 1 + r, ch, pattern);
            }
        }
    }
    let medallion = matches!(
        th.back,
        CardBack::Lattice | CardBack::Frames | CardBack::Dots
    );
    if medallion && w >= 5 {
        let (cx, cy) = (x + w / 2, y + h / 2);
        if th.back == CardBack::Dots {
            // Clear a little room around the suit so it doesn't sit among the dots.
            canvas.put(cx - 1, cy, ' ', pattern);
            canvas.put(cx + 1, cy, ' ', pattern);
        }
        canvas.put(cx, cy, th.suit(Suit::Diamonds), fade(th.light_gray));
    }
}

/// The pattern glyph at column `c`, row `r` of a card back's `iw`×`ih` interior.
fn back_cell(back: CardBack, c: i32, r: i32, iw: i32, ih: i32) -> char {
    match back {
        CardBack::Lattice => {
            if (c + r) % 2 == 0 {
                '╱'
            } else {
                '╲'
            }
        }
        CardBack::Grid => match (r % 2 == 0, c % 2 == 0) {
            (true, true) => '┼',
            (true, false) => '─',
            (false, true) => '│',
            (false, false) => ' ',
        },
        CardBack::Frames => {
            let d = c.min(r).min(iw - 1 - c).min(ih - 1 - r);
            if d % 2 == 1 {
                return ' ';
            }
            let (left, right, top, bottom) = (d, iw - 1 - d, d, ih - 1 - d);
            if top == bottom {
                '─'
            } else if left == right {
                '│'
            } else {
                match (c == left, c == right, r == top, r == bottom) {
                    (true, _, true, _) => '╭',
                    (_, true, true, _) => '╮',
                    (true, _, _, true) => '╰',
                    (_, true, _, true) => '╯',
                    (_, _, true, _) | (_, _, _, true) => '─',
                    _ => '│',
                }
            }
        }
        CardBack::Waves => {
            // Two-row waves with a blank row between them, centred, so none is cut off.
            let waves = (ih + 1) / 3;
            let top = (ih - (3 * waves - 1)) / 2;
            let row = r - top;
            if row < 0 || row >= 3 * waves - 1 || row % 3 == 2 {
                return ' ';
            }
            match (row % 3 == 0, c % 2 == 0) {
                (true, true) => '╭',
                (true, false) => '╮',
                (false, true) => '╯',
                (false, false) => '╰',
            }
        }
        CardBack::Dots => {
            if (c + r) % 2 == 0 {
                '·'
            } else {
                ' '
            }
        }
        CardBack::Stripes => {
            if (c - r).rem_euclid(3) == 0 {
                '╲'
            } else {
                ' '
            }
        }
    }
}

/// A dashed outline marking an empty place on the table.
pub fn draw_placeholder(
    canvas: &mut Canvas,
    th: &Theme,
    x: i32,
    y: i32,
    size: CardSize,
    label: &str,
) {
    let (w, h) = (size.w(), size.h());
    let c = th.mid_gray;
    for xx in x + 1..x + w - 1 {
        canvas.put(xx, y, '╌', c);
        canvas.put(xx, y + h - 1, '╌', c);
    }
    for yy in y + 1..y + h - 1 {
        canvas.put(x, yy, '╎', c);
        canvas.put(x + w - 1, yy, '╎', c);
    }
    canvas.put(x, y, '╭', c);
    canvas.put(x + w - 1, y, '╮', c);
    canvas.put(x, y + h - 1, '╰', c);
    canvas.put(x + w - 1, y + h - 1, '╯', c);
    let lw = label.chars().count() as i32;
    if lw <= w - 2 {
        canvas.text(x + (w - lw) / 2, y + h / 2, label, th.light_gray);
    }
}

/// A rounded panel used by overlays.
pub fn draw_panel(canvas: &mut Canvas, r: Rect, bg: Rgb, border: Rgb) {
    canvas.fill(r, bg);
    for xx in r.x + 1..r.right() - 1 {
        canvas.put(xx, r.y, '─', border);
        canvas.put(xx, r.bottom() - 1, '─', border);
    }
    for yy in r.y + 1..r.bottom() - 1 {
        canvas.put(r.x, yy, '│', border);
        canvas.put(r.right() - 1, yy, '│', border);
    }
    canvas.put(r.x, r.y, '╭', border);
    canvas.put(r.right() - 1, r.y, '╮', border);
    canvas.put(r.x, r.bottom() - 1, '╰', border);
    canvas.put(r.right() - 1, r.bottom() - 1, '╯', border);
}
