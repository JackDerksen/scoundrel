//! An off-screen cell grid that the whole UI draws into before it reaches the terminal.
//!
//! Drawing into our own grid (instead of straight into MinUI's window) lets later layers read
//! what is underneath them: text keeps the background it is drawn over, shadows darken what
//! they cover, and overlays can dim or tint the frame. That is what makes fades, flying cards
//! and screen effects possible.

use minui::{Color, ColorPair, Style, Window};

use crate::theme::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
}

impl Cell {
    const fn blank(bg: Rgb) -> Self {
        Self {
            ch: ' ',
            fg: bg,
            bg,
            bold: false,
        }
    }
}

pub struct Canvas {
    w: i32,
    h: i32,
    cells: Vec<Cell>,
    bg: Rgb,
    run: String,
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            w: 0,
            h: 0,
            cells: Vec::new(),
            bg: Rgb(0, 0, 0),
            run: String::new(),
        }
    }

    pub fn width(&self) -> i32 {
        self.w
    }

    pub fn height(&self) -> i32 {
        self.h
    }

    /// Resizes if needed and fills everything with `bg`.
    pub fn reset(&mut self, w: u16, h: u16, bg: Rgb) {
        self.w = w as i32;
        self.h = h as i32;
        self.bg = bg;
        self.cells.clear();
        self.cells
            .resize((self.w * self.h) as usize, Cell::blank(bg));
    }

    pub fn cell_mut(&mut self, x: i32, y: i32) -> Option<&mut Cell> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        self.cells.get_mut((y * self.w + x) as usize)
    }

    /// Sets a glyph, keeping the background underneath.
    pub fn put(&mut self, x: i32, y: i32, ch: char, fg: Rgb) {
        if let Some(c) = self.cell_mut(x, y) {
            c.ch = ch;
            c.fg = fg;
            c.bold = false;
        }
    }

    pub fn put_bold(&mut self, x: i32, y: i32, ch: char, fg: Rgb) {
        if let Some(c) = self.cell_mut(x, y) {
            c.ch = ch;
            c.fg = fg;
            c.bold = true;
        }
    }

    pub fn set_bg(&mut self, x: i32, y: i32, bg: Rgb) {
        if let Some(c) = self.cell_mut(x, y) {
            c.bg = bg;
        }
    }

    /// Writes text and returns its width in cells. All glyphs used by the game are one cell wide.
    pub fn text(&mut self, x: i32, y: i32, s: &str, fg: Rgb) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            self.put(cx, y, ch, fg);
            cx += 1;
        }
        cx - x
    }

    pub fn text_bold(&mut self, x: i32, y: i32, s: &str, fg: Rgb) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            self.put_bold(cx, y, ch, fg);
            cx += 1;
        }
        cx - x
    }

    /// Clears a rectangle to blank cells on `bg`.
    pub fn fill(&mut self, r: Rect, bg: Rgb) {
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                if let Some(c) = self.cell_mut(x, y) {
                    *c = Cell::blank(bg);
                }
            }
        }
    }

    /// Blends both colours of every cell in `r` towards `color`.
    pub fn tint(&mut self, r: Rect, color: Rgb, amount: f32) {
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                if let Some(c) = self.cell_mut(x, y) {
                    c.fg = c.fg.mix(color, amount);
                    c.bg = c.bg.mix(color, amount);
                }
            }
        }
    }

    /// Blends only backgrounds in `r` towards `color`.
    pub fn tint_bg(&mut self, r: Rect, color: Rgb, amount: f32) {
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                if let Some(c) = self.cell_mut(x, y) {
                    c.bg = c.bg.mix(color, amount);
                }
            }
        }
    }

    pub fn full(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    /// Copies the grid into the window, shifted `dx` columns (for screen shake).
    pub fn blit(&mut self, window: &mut dyn Window, dx: i32) -> minui::Result<()> {
        let mut run = std::mem::take(&mut self.run);
        for y in 0..self.h {
            let mut x = 0;
            while x < self.w {
                let start = x;
                let first = self.shifted(x, y, dx);
                run.clear();
                while x < self.w {
                    let c = self.shifted(x, y, dx);
                    if c.fg != first.fg || c.bg != first.bg || c.bold != first.bold {
                        break;
                    }
                    run.push(c.ch);
                    x += 1;
                }
                let colors = ColorPair::new(rgb(first.fg), rgb(first.bg));
                let mut style = Style::new().with_colors(colors);
                if first.bold {
                    style = style.bold();
                }
                window.write_str_styled(y as u16, start as u16, &run, style)?;
            }
        }
        self.run = run;
        Ok(())
    }

    fn shifted(&self, x: i32, y: i32, dx: i32) -> Cell {
        let sx = x - dx;
        if sx < 0 || sx >= self.w {
            Cell::blank(self.bg)
        } else {
            self.cells[(y * self.w + sx) as usize]
        }
    }
}

fn rgb(c: Rgb) -> Color {
    Color::rgb(c.0, c.1, c.2)
}
