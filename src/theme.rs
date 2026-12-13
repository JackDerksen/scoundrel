//! Colours.
//!
//! A theme starts from a *palette* that uses the same role names as Cloak (`background`,
//! `foreground`, `mid_gray`, `purple`, ...). The game's own colours, such as what a monster or
//! a damage number looks like, are *roles* derived from that palette. Both can be overridden in
//! `config.toml`:
//!
//! ```toml
//! [theme]
//! background = "#1F2A24"
//! purple = "#C3A6FF"
//!
//! [theme.roles]
//! weapon = "orange"     # a palette role...
//! damage = "#FF5F5F"    # ...or a colour
//! ```
//!
//! With no configuration the theme is viis.

use std::fmt::Write as _;

use crate::card::{Card, Kind, Suit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Self((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// Linear blend towards `other`; `t = 0` is `self`, `t = 1` is `other`.
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let ch = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(
            ch(self.0, other.0),
            ch(self.1, other.1),
            ch(self.2, other.2),
        )
    }

    /// Parses `#RRGGBB`, `#RGB` (the `#` is optional).
    pub fn parse(s: &str) -> Option<Rgb> {
        let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
        if !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        match h.len() {
            6 => u32::from_str_radix(h, 16).ok().map(Rgb::hex),
            3 => {
                let v = u32::from_str_radix(h, 16).ok()?;
                let (r, g, b) = ((v >> 8) & 0xF, (v >> 4) & 0xF, v & 0xF);
                Some(Rgb((r * 17) as u8, (g * 17) as u8, (b * 17) as u8))
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for Rgb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

const BLACK: Rgb = Rgb(0, 0, 0);

/// Cloak's palette roles with their viis values, in Cloak's order.
const PALETTE: [(&str, Rgb); 21] = [
    ("recessed", Rgb::hex(0x18171A)),
    ("background", Rgb::hex(0x1A191C)),
    ("surface", Rgb::hex(0x222125)),
    ("selection", Rgb::hex(0x222024)),
    ("context", Rgb::hex(0x2D2C2F)),
    ("dark_gray", Rgb::hex(0x333137)),
    ("mid_gray", Rgb::hex(0x413E46)),
    ("light_gray", Rgb::hex(0x68656F)),
    ("foreground", Rgb::hex(0xE2E2E3)),
    ("red", Rgb::hex(0xFC808F)),
    ("green", Rgb::hex(0xBCF092)),
    ("yellow", Rgb::hex(0xFFDA84)),
    ("blue", Rgb::hex(0x9BE3ED)),
    ("purple", Rgb::hex(0xB4BEFE)),
    ("orange", Rgb::hex(0xFFAC72)),
    ("light_red", Rgb::hex(0xFF9DB1)),
    ("light_green", Rgb::hex(0xD0F5B1)),
    ("light_yellow", Rgb::hex(0xFFE6AD)),
    ("light_blue", Rgb::hex(0xBBE8EE)),
    ("light_purple", Rgb::hex(0xD6D9FC)),
    ("light_orange", Rgb::hex(0xFFC79E)),
];

/// Where omitted neutrals sit between `background` (0) and `foreground` (1) when a config
/// changes those two. These ratios reproduce viis.
const NEUTRAL_MIX: [(&str, f32); 7] = [
    ("recessed", -0.01),
    ("surface", 0.04),
    ("selection", 0.03),
    ("context", 0.095),
    ("dark_gray", 0.125),
    ("mid_gray", 0.195),
    ("light_gray", 0.39),
];

/// The game's colour roles, each defaulting to a palette role (or a blend of two).
pub const ROLES: [(&str, &str); 19] = [
    ("text_muted", "foreground 33% towards background"),
    ("text_subtle", "foreground 46% towards background"),
    ("shadow", "background darkened (30% dark themes, 10% light)"),
    ("rule", "dark_gray"),
    ("card_face", "context"),
    ("card_back", "surface"),
    ("card_back_pattern", "mid_gray"),
    ("card_border", "light_gray"),
    ("card_focus", "foreground"),
    ("monster", "foreground"),
    ("weapon", "blue"),
    ("potion", "purple"),
    ("damage", "red"),
    ("heal", "the potion colour"),
    ("warning", "orange"),
    ("highlight", "purple"),
    ("progress_start", "light_gray"),
    ("progress_end", "purple"),
    ("progress_empty", "dark_gray"),
];

/// Which glyphs draw the card suits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Suits {
    /// ♠ ♣ ♦ ♥. Fonts that lack them fall back per glyph, so styles can mix.
    #[default]
    Unicode,
    /// Nerd Font's Material "cards" icons: one consistent set, bundled by some terminals.
    Nerd,
}

impl Suits {
    pub fn parse(s: &str) -> Option<Option<Suits>> {
        match s {
            "auto" => Some(None),
            "unicode" => Some(Some(Suits::Unicode)),
            "nerd" => Some(Some(Suits::Nerd)),
            _ => None,
        }
    }

    /// Nerd Font symbols where the terminal ships them (Ghostty and WezTerm both embed the
    /// Symbols Nerd Font), Unicode everywhere else.
    pub fn detect() -> Suits {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let program = var("TERM_PROGRAM").to_ascii_lowercase();
        if program == "ghostty"
            || program == "wezterm"
            || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
            || std::env::var_os("WEZTERM_EXECUTABLE").is_some()
        {
            Suits::Nerd
        } else {
            Suits::Unicode
        }
    }
}

/// The pattern on the backs of the cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardBack {
    /// Diagonal diamonds.
    #[default]
    Lattice,
    /// Fine graph-paper lines.
    Grid,
    /// Nested rounded frames around a ring.
    Frames,
    /// Rows of rolling waves.
    Waves,
    /// A field of dots.
    Dots,
    /// Widely spaced diagonal stripes.
    Stripes,
}

impl CardBack {
    pub const ALL: [CardBack; 6] = [
        CardBack::Lattice,
        CardBack::Grid,
        CardBack::Frames,
        CardBack::Waves,
        CardBack::Dots,
        CardBack::Stripes,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            CardBack::Lattice => "lattice",
            CardBack::Grid => "grid",
            CardBack::Frames => "frames",
            CardBack::Waves => "waves",
            CardBack::Dots => "dots",
            CardBack::Stripes => "stripes",
        }
    }

    /// `Some(None)` for "random".
    pub fn parse(s: &str) -> Option<Option<CardBack>> {
        if s == "random" {
            return Some(None);
        }
        Self::ALL.into_iter().find(|b| b.name() == s).map(Some)
    }

    /// A random design, never `not` (so two runs in a row look different).
    pub fn random(not: Option<CardBack>) -> CardBack {
        let choices: Vec<CardBack> = Self::ALL.into_iter().filter(|&b| Some(b) != not).collect();
        choices[rand::random_range(0..choices.len())]
    }
}

/// Every colour (and suit glyph) the game draws with, fully resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub suits: Suits,
    pub back: CardBack,
    pub canvas: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
    pub text_subtle: Rgb,
    pub surface: Rgb,
    pub dark_gray: Rgb,
    pub mid_gray: Rgb,
    pub light_gray: Rgb,
    pub shadow: Rgb,
    pub rule: Rgb,
    pub card_face: Rgb,
    pub card_back: Rgb,
    pub card_back_pattern: Rgb,
    pub card_border: Rgb,
    pub card_focus: Rgb,
    pub monster: Rgb,
    pub weapon: Rgb,
    pub potion: Rgb,
    pub damage: Rgb,
    pub heal: Rgb,
    pub warning: Rgb,
    /// The title's one-off shimmer.
    pub highlight: Rgb,
    /// The progress squares in the header fill from one colour to the other.
    pub progress_start: Rgb,
    pub progress_end: Rgb,
    /// The squares still to fill.
    pub progress_empty: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_toml(&toml::Table::new()).expect("the built-in theme is valid")
    }
}

impl Theme {
    pub fn kind(&self, kind: Kind) -> Rgb {
        match kind {
            Kind::Monster => self.monster,
            Kind::Weapon => self.weapon,
            Kind::Potion => self.potion,
        }
    }

    pub fn suit(&self, suit: Suit) -> char {
        match self.suits {
            Suits::Unicode => suit.symbol(),
            Suits::Nerd => match suit {
                Suit::Spades => '\u{F08D1}',
                Suit::Clubs => '\u{F08CE}',
                Suit::Diamonds => '\u{F08CF}',
                Suit::Hearts => '\u{F08D0}',
            },
        }
    }

    /// A card's short label, such as `10♦`.
    pub fn card(&self, card: Card) -> String {
        format!("{}{}", card.rank_label(), self.suit(card.suit))
    }

    pub fn health(&self, hp: i32) -> Rgb {
        match hp {
            i32::MIN..=5 => self.damage,
            6..=10 => self.warning,
            _ => self.text,
        }
    }

    /// Builds a theme from the `[theme]` table of the config file.
    pub fn from_toml(table: &toml::Table) -> Result<Theme, String> {
        let mut given: Vec<(&'static str, Rgb)> = Vec::new();
        let mut roles = None;
        for (key, value) in table {
            if key == "roles" {
                roles = Some(value.as_table().ok_or("theme.roles: expected a table")?);
                continue;
            }
            let Some(&(name, _)) = PALETTE.iter().find(|(n, _)| n == key) else {
                return Err(format!(
                    "theme.{key}: unknown palette role (expected one of: {})",
                    PALETTE.map(|(n, _)| n).join(", ")
                ));
            };
            given.push((name, parse_color(value, &format!("theme.{key}"))?));
        }

        let palette = resolve_palette(&given);
        let p = |name: &str| {
            palette
                .iter()
                .find(|(n, _)| *n == name)
                .expect("palette role")
                .1
        };
        let (bg, fg) = (p("background"), p("foreground"));

        let mut theme = Theme {
            suits: Suits::default(),
            back: CardBack::default(),
            canvas: bg,
            text: fg,
            text_muted: fg.mix(bg, 0.33),
            text_subtle: fg.mix(bg, 0.46),
            surface: p("surface"),
            dark_gray: p("dark_gray"),
            mid_gray: p("mid_gray"),
            light_gray: p("light_gray"),
            // Shadows need far less depth on a light background to read.
            shadow: bg.mix(
                BLACK,
                if luminance(bg) > luminance(fg) {
                    0.1
                } else {
                    0.3
                },
            ),
            rule: p("dark_gray"),
            card_face: p("context"),
            card_back: p("surface"),
            card_back_pattern: p("mid_gray"),
            card_border: p("light_gray"),
            card_focus: fg,
            monster: fg,
            weapon: p("blue"),
            potion: p("purple"),
            damage: p("red"),
            heal: p("purple"),
            warning: p("orange"),
            highlight: p("purple"),
            progress_start: p("light_gray"),
            progress_end: p("purple"),
            progress_empty: p("dark_gray"),
        };

        let mut heal_set = false;
        for (key, value) in roles.into_iter().flatten() {
            let path = format!("theme.roles.{key}");
            // A role may name a palette role instead of giving a colour.
            let color = match value
                .as_str()
                .and_then(|s| palette.iter().find(|(n, _)| *n == s))
            {
                Some(&(_, c)) => c,
                None => parse_color(value, &path)?,
            };
            let slot = match key.as_str() {
                "text_muted" => &mut theme.text_muted,
                "text_subtle" => &mut theme.text_subtle,
                "shadow" => &mut theme.shadow,
                "rule" => &mut theme.rule,
                "card_face" => &mut theme.card_face,
                "card_back" => &mut theme.card_back,
                "card_back_pattern" => &mut theme.card_back_pattern,
                "card_border" => &mut theme.card_border,
                "card_focus" => &mut theme.card_focus,
                "monster" => &mut theme.monster,
                "weapon" => &mut theme.weapon,
                "potion" => &mut theme.potion,
                "damage" => &mut theme.damage,
                "heal" => {
                    heal_set = true;
                    &mut theme.heal
                }
                "warning" => &mut theme.warning,
                "highlight" => &mut theme.highlight,
                "progress_start" => &mut theme.progress_start,
                "progress_end" => &mut theme.progress_end,
                "progress_empty" => &mut theme.progress_empty,
                _ => {
                    return Err(format!(
                        "{path}: unknown role (expected one of: {})",
                        ROLES.map(|(n, _)| n).join(", ")
                    ));
                }
            };
            *slot = color;
        }
        if !heal_set {
            theme.heal = theme.potion;
        }
        Ok(theme)
    }
}

/// Fills in the palette roles the config left out.
fn resolve_palette(given: &[(&'static str, Rgb)]) -> Vec<(&'static str, Rgb)> {
    let find = |name: &str| given.iter().find(|(n, _)| *n == name).map(|&(_, c)| c);
    let default = |name: &str| {
        PALETTE
            .iter()
            .find(|(n, _)| *n == name)
            .expect("palette role")
            .1
    };
    let bg = find("background").unwrap_or(default("background"));
    let fg = find("foreground").unwrap_or(default("foreground"));
    // A custom background or foreground moves the neutrals it implies along with it;
    // otherwise viis's exact greys are kept.
    let custom_base = find("background").is_some() || find("foreground").is_some();

    PALETTE
        .iter()
        .map(|&(name, viis)| {
            let color = find(name).unwrap_or_else(|| {
                if let Some(&(_, t)) = NEUTRAL_MIX.iter().find(|(n, _)| *n == name)
                    && custom_base
                {
                    if t < 0.0 {
                        bg.mix(BLACK, -t * 8.0)
                    } else {
                        bg.mix(fg, t)
                    }
                } else if let Some(base) = name.strip_prefix("light_")
                    && let Some(accent) = find(base)
                {
                    accent.mix(Rgb(255, 255, 255), 0.35)
                } else {
                    viis
                }
            });
            (name, color)
        })
        .collect()
}

/// Relative luminance, enough to tell a light theme from a dark one.
fn luminance(c: Rgb) -> f32 {
    0.2126 * c.0 as f32 + 0.7152 * c.1 as f32 + 0.0722 * c.2 as f32
}

fn parse_color(value: &toml::Value, path: &str) -> Result<Rgb, String> {
    let parsed = match value {
        toml::Value::String(s) => Rgb::parse(s),
        toml::Value::Integer(n) if (0..=0xFF_FFFF).contains(n) => Some(Rgb::hex(*n as u32)),
        _ => None,
    };
    parsed.ok_or_else(|| {
        format!("{path}: expected a colour like \"#B4BEFE\" or 0xB4BEFE, got {value}")
    })
}

/// A commented config listing every key with its default, for `--print-config`.
pub fn default_config_toml() -> String {
    let theme = Theme::default();
    let mut out = String::new();
    out.push_str(
        "# Scoundrel settings. Every key is optional; anything left out keeps its default.\n\n",
    );
    out.push_str("# reduced_motion = false\n");
    out.push_str(
        "# Suit glyphs: \"auto\" (Nerd Font icons in Ghostty and WezTerm), \"nerd\" or \"unicode\".\n",
    );
    out.push_str("# suits = \"auto\"\n");
    let backs: Vec<String> = CardBack::ALL
        .iter()
        .map(|b| format!("\"{}\"", b.name()))
        .collect();
    let _ = writeln!(
        out,
        "# Card backs: \"random\" (a new one each run) or one of {}.",
        backs.join(", ")
    );
    out.push_str("# card_back = \"random\"\n\n");
    out.push_str("# Colours are \"#RRGGBB\" strings or 0xRRGGBB numbers.\n");
    out.push_str("[theme]\n# Palette, using Cloak's role names.\n");
    for (name, color) in PALETTE {
        let _ = writeln!(out, "# {name} = \"{color}\"");
    }
    out.push_str(
        "\n[theme.roles]\n# What the game uses each colour for. Instead of a colour, a role can\n",
    );
    out.push_str("# also name a palette role, for example \"orange\".\n");
    let values = [
        theme.text_muted,
        theme.text_subtle,
        theme.shadow,
        theme.rule,
        theme.card_face,
        theme.card_back,
        theme.card_back_pattern,
        theme.card_border,
        theme.card_focus,
        theme.monster,
        theme.weapon,
        theme.potion,
        theme.damage,
        theme.heal,
        theme.warning,
        theme.highlight,
        theme.progress_start,
        theme.progress_end,
        theme.progress_empty,
    ];
    for ((name, default), color) in ROLES.iter().zip(values) {
        let entry = format!("{name} = \"{color}\"");
        let _ = writeln!(out, "# {entry:<30}   # default: {default}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(src: &str) -> Result<Theme, String> {
        let table: toml::Table = src.parse().unwrap();
        let empty = toml::Table::new();
        Theme::from_toml(
            table
                .get("theme")
                .and_then(|t| t.as_table())
                .unwrap_or(&empty),
        )
    }

    #[test]
    fn default_is_viis() {
        let t = Theme::default();
        assert_eq!(t.canvas, Rgb::hex(0x1A191C));
        assert_eq!(t.card_face, Rgb::hex(0x2D2C2F));
        assert_eq!(t.weapon, Rgb::hex(0x9BE3ED));
        assert_eq!(t.heal, t.potion);
    }

    #[test]
    fn parses_colour_forms() {
        assert_eq!(Rgb::parse("#B4BEFE"), Some(Rgb(0xB4, 0xBE, 0xFE)));
        assert_eq!(Rgb::parse("b4befe"), Some(Rgb(0xB4, 0xBE, 0xFE)));
        assert_eq!(Rgb::parse("#fff"), Some(Rgb(255, 255, 255)));
        assert_eq!(Rgb::parse("#12345"), None);
        assert_eq!(Rgb::parse("#GGGGGG"), None);
        let t = theme("[theme]\npurple = 0x112233").unwrap();
        assert_eq!(t.potion, Rgb::hex(0x112233));
    }

    #[test]
    fn palette_flows_into_roles() {
        let t =
            theme("[theme]\nbackground = \"#FAF4ED\"\nforeground = \"#575279\"\nred = \"#B4637A\"")
                .unwrap();
        assert_eq!(t.canvas, Rgb::hex(0xFAF4ED));
        assert_eq!(t.damage, Rgb::hex(0xB4637A));
        // Omitted neutrals follow the new background and foreground.
        assert_eq!(
            t.card_face,
            Rgb::hex(0xFAF4ED).mix(Rgb::hex(0x575279), 0.095)
        );
    }

    #[test]
    fn roles_accept_palette_names_and_colours() {
        let t = theme("[theme]\norange = \"#FF8800\"\n[theme.roles]\nweapon = \"orange\"\npotion = \"#00FF00\"").unwrap();
        assert_eq!(t.weapon, Rgb::hex(0xFF8800));
        assert_eq!(t.potion, Rgb::hex(0x00FF00));
        assert_eq!(t.heal, Rgb::hex(0x00FF00), "heal follows potion unless set");
    }

    #[test]
    fn cloak_palette_is_accepted_whole() {
        let keys: String = PALETTE
            .iter()
            .map(|(n, c)| format!("{n} = \"{c}\"\n"))
            .collect();
        assert_eq!(
            theme(&format!("[theme]\n{keys}")).unwrap(),
            Theme::default()
        );
    }

    #[test]
    fn bad_input_names_the_key() {
        let err = theme("[theme]\npurpel = \"#fff\"").unwrap_err();
        assert!(
            err.starts_with("theme.purpel: unknown palette role"),
            "{err}"
        );
        let err = theme("[theme]\nred = \"crimson\"").unwrap_err();
        assert!(err.starts_with("theme.red: expected a colour"), "{err}");
        let err = theme("[theme.roles]\nboss = \"red\"").unwrap_err();
        assert!(err.starts_with("theme.roles.boss: unknown role"), "{err}");
    }

    #[test]
    fn printed_default_config_round_trips() {
        let uncommented: String = default_config_toml()
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|l| l.contains(" = \""))
                    .unwrap_or(l)
            })
            .map(|l| l.split("   #").next().unwrap())
            .filter(|l| !l.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(theme(&uncommented).unwrap(), Theme::default());
    }
}
