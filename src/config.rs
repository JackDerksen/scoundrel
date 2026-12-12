//! `config.toml`: optional settings and theme.
//!
//! Looked up at `$XDG_CONFIG_HOME/scoundrel/config.toml`, falling back to
//! `~/.config/scoundrel/config.toml`, or wherever `--config` points.

use std::path::{Path, PathBuf};

use crate::theme::{CardBack, Suits, Theme};

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub reduced_motion: bool,
    /// `None` means detect from the terminal.
    pub suits: Option<Suits>,
    /// `None` means a random design each run.
    pub card_back: Option<CardBack>,
    pub theme: Theme,
}

pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("scoundrel").join("config.toml"))
}

/// Loads the config at `explicit`, or at the default path if there is one.
/// A missing default file is not an error; a missing explicit one is.
pub fn load(explicit: Option<&Path>) -> Result<Config, String> {
    let path = match explicit {
        Some(p) => p.to_path_buf(),
        None => match default_path() {
            Some(p) if p.exists() => p,
            _ => return Ok(resolve(Config::default())),
        },
    };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text)
        .map(resolve)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Settles anything that depends on the environment, such as `suits = "auto"`.
fn resolve(mut config: Config) -> Config {
    config.theme.suits = config.suits.unwrap_or_else(Suits::detect);
    config
}

pub fn parse(text: &str) -> Result<Config, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| e.to_string().trim_end().to_string())?;
    let mut config = Config::default();
    for (key, value) in &table {
        match key.as_str() {
            "reduced_motion" => {
                config.reduced_motion = value
                    .as_bool()
                    .ok_or("reduced_motion: expected true or false")?;
            }
            "suits" => {
                config.suits = value
                    .as_str()
                    .and_then(Suits::parse)
                    .ok_or("suits: expected \"auto\", \"nerd\" or \"unicode\"")?;
            }
            "card_back" => {
                config.card_back = value.as_str().and_then(CardBack::parse).ok_or_else(|| {
                    let names: Vec<&str> = CardBack::ALL.iter().map(|b| b.name()).collect();
                    format!(
                        "card_back: expected \"random\" or one of {}",
                        names.join(", ")
                    )
                })?;
            }
            "theme" => {
                let theme = value.as_table().ok_or("theme: expected a table")?;
                config.theme = Theme::from_toml(theme)?;
            }
            _ => {
                return Err(format!(
                    "{key}: unknown setting (expected reduced_motion, suits, card_back or [theme])"
                ));
            }
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Rgb;

    #[test]
    fn empty_config_is_default() {
        let c = parse("").unwrap();
        assert!(!c.reduced_motion);
        assert_eq!(c.theme, Theme::default());
    }

    #[test]
    fn reads_settings_and_theme() {
        let c = parse("reduced_motion = true\n[theme]\nbackground = \"#000000\"").unwrap();
        assert!(c.reduced_motion);
        assert_eq!(c.theme.canvas, Rgb(0, 0, 0));
    }

    #[test]
    fn rejects_unknown_and_malformed() {
        assert!(
            parse("colour = 1")
                .unwrap_err()
                .starts_with("colour: unknown setting")
        );
        assert!(parse("reduced_motion = \"yes\"").is_err());
        assert!(parse("[theme").is_err());
    }

    #[test]
    fn printed_config_parses_when_uncommented() {
        let uncommented: String = crate::theme::default_config_toml()
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|l| l.contains(" = "))
                    .unwrap_or(l)
            })
            .map(|l| l.split("   #").next().unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        let config = parse(&uncommented).unwrap();
        assert!(!config.reduced_motion);
        assert_eq!(config.suits, None);
        assert_eq!(config.card_back, None);
        assert_eq!(config.theme, Theme::default());
    }

    #[test]
    fn card_back_setting() {
        assert_eq!(
            parse("card_back = \"waves\"").unwrap().card_back,
            Some(CardBack::Waves)
        );
        assert_eq!(parse("card_back = \"random\"").unwrap().card_back, None);
        let err = parse("card_back = \"plaid\"").err().unwrap();
        assert!(err.contains("lattice") && err.contains("stripes"), "{err}");
        for b in CardBack::ALL {
            assert_ne!(CardBack::random(Some(b)), b);
        }
    }

    #[test]
    fn suits_setting() {
        assert_eq!(parse("suits = \"nerd\"").unwrap().suits, Some(Suits::Nerd));
        assert_eq!(parse("suits = \"auto\"").unwrap().suits, None);
        assert!(parse("suits = \"emoji\"").is_err());
        // Order in the file doesn't matter: [theme] doesn't reset the suits choice.
        let c = resolve(parse("suits = \"nerd\"\n[theme]\nred = \"#FF0000\"").unwrap());
        assert_eq!(c.theme.suits, Suits::Nerd);
        assert_eq!(
            c.theme
                .card(crate::card::Card::new(crate::card::Suit::Hearts, 7)),
            "7\u{F08D0}"
        );
    }

    #[test]
    fn missing_explicit_file_is_an_error() {
        assert!(load(Some(Path::new("/definitely/not/here.toml"))).is_err());
    }
}
