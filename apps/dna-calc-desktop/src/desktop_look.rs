//! The colors of the desktop's theme for the page, where the desktop has one theme for all programs. Omarchy does: the
//! theme in use is a folder with its colors in `colors.toml`, and a new theme takes the folder's place.
//!
//! The rules for reading the file are those of Omarchy's own reader (`bin/omarchy-theme-color`), older names included.
use dna_strand::{Density, DesktopColors, DesktopLook, Rgb};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// The folder that holds the theme in use: Omarchy 4 keeps it with the state of programs, Omarchy 3 with the settings.
pub fn current_folder(home: &Path) -> Option<PathBuf> {
    [".local/state/omarchy/current", ".config/omarchy/current"]
        .into_iter()
        .map(|folder| home.join(folder))
        .find(|folder| folder.join("theme/colors.toml").is_file())
}

/// A theme and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub look: DesktopLook,
}

impl Theme {
    /// The theme in use, or `None` while its folder is being replaced or when it says too little.
    pub fn read(current: &Path) -> Option<Self> {
        let theme = current.join("theme");
        let colors = colors(&std::fs::read_to_string(theme.join("colors.toml")).ok()?, theme.join("light.mode").exists())?;
        let name = std::fs::read_to_string(current.join("theme.name")).map(|name| name.trim().to_owned()).unwrap_or_default();
        Some(Self { name, look: colors.look() })
    }

    /// What the page wears (`web/desktop-bridge.js`).
    pub fn message(&self) -> serde_json::Value {
        serde_json::json!({ "name": self.name, "base": self.look.base.id(), "style": self.look.inline_style(Density::Working) })
    }
}

fn hex(value: &str) -> Option<Rgb> {
    let digits = value.strip_prefix('#')?;
    let number = (digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(digits, 16).ok())??;
    let [_, r, g, b] = number.to_be_bytes();
    Some(Rgb { r, g, b })
}

/// The members of the file. A value stands in quotes, or bare up to a comment.
fn members(text: &str) -> BTreeMap<&str, &str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| {
            let value = value.trim();
            let quote = value.chars().next().filter(|first| matches!(first, '"' | '\''));
            let value = match quote {
                Some(quote) => value[1..].split(quote).next(),
                None => value.split_whitespace().next(),
            };
            (key.trim().trim_matches(['"', '\'']), value.unwrap_or_default())
        })
        .collect()
}

/// The colors a `colors.toml` gives. A theme needs a background and a foreground; what else it lacks follows from them.
fn colors(text: &str, light_mark: bool) -> Option<DesktopColors> {
    let members = members(text);
    let first = |names: &[&str]| names.iter().find_map(|name| hex(members.get(name)?));
    let background = first(&["background", "bg", "color0"])?;
    let foreground = first(&["foreground", "fg", "color7"])?;
    let mode = members.get("mode").or_else(|| members.get("theme_type")).copied();
    let bright = u32::from(background.r) + u32::from(background.g) + u32::from(background.b) > 382;
    let dark = match mode {
        Some("light") => false,
        Some(_) => true,
        None => !(light_mark || bright),
    };
    let half = |color: Rgb, share: u32| {
        let part = |part: u8| (u32::from(part) * share / 100) as u8;
        Rgb { r: part(color.r), g: part(color.g), b: part(color.b) }
    };
    let blue = first(&["blue", "color4"]);
    let accent = first(&["accent"]).or(blue).unwrap_or(foreground);
    let yellow = first(&["yellow", "color3"]).unwrap_or(accent);
    Some(DesktopColors {
        dark,
        background,
        dark_background: first(&["dark_background", "dark_bg"]).unwrap_or_else(|| half(background, 75)),
        lighter_background: first(&["lighter_background", "lighter_bg"]).unwrap_or(background),
        foreground,
        light_foreground: first(&["light_foreground", "light_fg"]).unwrap_or(foreground),
        dark_foreground: first(&["dark_foreground", "dark_fg", "color8"]).unwrap_or(foreground),
        accent,
        red: first(&["red", "color1"]).unwrap_or(accent),
        orange: first(&["orange"]).unwrap_or(yellow),
        yellow,
        green: first(&["green", "color2"]).unwrap_or(accent),
        blue: blue.unwrap_or(accent),
        magenta: first(&["magenta", "purple", "color5"]).unwrap_or(accent),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dna_strand::{SANCTIONED_PAIRS, contrast_ratio};

    /// The colors of the themes that come with Omarchy 4 (basecamp/omarchy dae8afe, themes/*/colors.toml, MIT), one file
    /// after another under a line with the theme's name.
    const SHIPPED: &str = include_str!("../tests/omarchy-themes.toml");

    fn shipped() -> impl Iterator<Item = (&'static str, &'static str)> {
        SHIPPED.split("\n[").skip(1).filter_map(|theme| theme.split_once("]\n"))
    }

    #[test]
    fn every_theme_that_omarchy_ships_is_readable() {
        let mut faults = Vec::new();
        for (name, text) in shipped() {
            let colors = colors(text, false).unwrap_or_else(|| panic!("{name} has no colors"));
            let look = colors.look();
            assert_eq!(look.color("paper"), Some(colors.background), "{name}");
            let pairs = SANCTIONED_PAIRS.iter().filter(|pair| pair.theme == look.base).map(|pair| (pair.fg, pair.bg, pair.min_ratio));
            let inks = ["ink", "ink-2", "ink-3", "accent-ink", "value-ink", "prov-const", "prov-ext", "red", "amber-ink",
                "reference-slate", "reference-plum"];
            let pairs = pairs
                .chain(inks.into_iter().flat_map(|ink| ["paper", "paper-2", "bg"].map(|ground| (ink, ground, 4.5))))
                .chain(["accent-soft", "amber-soft", "green-soft", "signal-soft", "red-soft"].map(|ground| ("ink", ground, 4.5)))
                .chain([("paper", "accent", 4.5)]);
            for (ink, ground, least) in pairs {
                let ratio = contrast_ratio(look.color(ink).unwrap(), look.color(ground).unwrap());
                if ratio < least {
                    faults.push(format!("{name}: {ink} on {ground} {ratio:.2}, needs {least}"));
                }
            }
        }
        assert_eq!(shipped().count(), 24);
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn older_themes_and_other_ways_of_writing_are_read() {
        let old = colors("color0 = '#fafafa'\ncolor7 = \"#202020\" # ink\ncolor4 = #3264eb\n# accent = \"#ff0000\"\n", false).unwrap();
        assert!(!old.dark, "a bright background is a light theme");
        assert_eq!((old.accent, old.blue), (hex("#3264eb").unwrap(), hex("#3264eb").unwrap()));
        assert!(!colors("mode = \"light\"\nbackground = \"#000000\"\nforeground = \"#ffffff\"", false).unwrap().dark);
        assert!(!colors("background = \"#000000\"\nforeground = \"#ffffff\"", true).unwrap().dark);
        assert_eq!(colors("accent = \"#ffffff\"", false), None);
        assert_eq!(colors("background = \"rgb(0,0,0)\"\nforeground = \"#ffffff\"", false), None);
    }

    #[test]
    fn the_theme_in_use_is_found_where_each_version_keeps_it() {
        let home = std::env::temp_dir().join(format!("dnacalc-omarchy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(current_folder(&home), None);
        let mut last = None;
        for folder in [".config/omarchy/current", ".local/state/omarchy/current"] {
            let current = home.join(folder);
            std::fs::create_dir_all(current.join("theme")).unwrap();
            std::fs::write(current.join("theme/colors.toml"), "background = \"#1a1b26\"\nforeground = \"#a9b1d6\"").unwrap();
            std::fs::write(current.join("theme.name"), "tokyo-night\n").unwrap();
            assert_eq!(current_folder(&home), Some(current.clone()));
            last = Some(current);
        }
        let theme = Theme::read(&last.unwrap()).unwrap();
        assert_eq!(theme.name, "tokyo-night");
        let message = theme.message();
        assert_eq!(message["base"], "cockpit-dark");
        assert!(message["style"].as_str().unwrap().contains("--dna-paper: #1A1B26;"));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
