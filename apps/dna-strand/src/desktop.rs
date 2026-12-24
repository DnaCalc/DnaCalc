//! A look made of the colors a desktop gives to all its programs (Omarchy's `colors.toml`).
//!
//! The desktop chooses the hues; Strand keeps its contrast law. A color that would be hard to read on the grounds it
//! stands on moves towards white (a dark desktop) or black (a light one) until it reaches the ratio, and no further.

use crate::contrast::contrast_ratio;
use crate::css;
use crate::palette::Rgb;
use crate::theme::{Density, Theme, ThemeTokens};

/// What a desktop says about its colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopColors {
    pub dark: bool,
    pub background: Rgb,
    pub dark_background: Rgb,
    pub lighter_background: Rgb,
    pub foreground: Rgb,
    pub light_foreground: Rgb,
    pub dark_foreground: Rgb,
    pub accent: Rgb,
    pub red: Rgb,
    pub orange: Rgb,
    pub yellow: Rgb,
    pub green: Rgb,
    pub blue: Rgb,
    pub magenta: Rgb,
}

/// The look of a window on such a desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopLook {
    /// The Strand theme it stands on, for what a stylesheet says of a light or a dark window.
    pub base: Theme,
    tokens: ThemeTokens,
    /// Colors that no theme token names: the attention color, the inks of references in a formula, and the status bar's.
    others: [(&'static str, Rgb); 7],
    /// The rounding of the desktop's own windows, in pixels, where it is known.
    rounding: Option<u32>,
}

/// The least contrast of text, and of a filled control with the text on it.
const TEXT: f64 = 4.5;
/// The least contrast of the text a person reads most.
const READING: f64 = 7.0;

const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };
const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

fn mix(base: Rgb, other: Rgb, share: f64) -> Rgb {
    let part = |base: u8, other: u8| (f64::from(base) + (f64::from(other) - f64::from(base)) * share).round() as u8;
    Rgb { r: part(base.r, other.r), g: part(base.g, other.g), b: part(base.b, other.b) }
}

/// `color`, or the nearest shade of it towards the far end of the scale that reads on every one of `grounds`.
pub fn readable(color: Rgb, grounds: &[Rgb], ratio: f64, dark: bool) -> Rgb {
    let end = if dark { WHITE } else { BLACK };
    (0..=100)
        .map(|step| mix(color, end, f64::from(step) / 100.))
        .find(|shade| grounds.iter().all(|&ground| contrast_ratio(*shade, ground) >= ratio))
        .unwrap_or(end)
}

impl DesktopColors {
    pub fn look(&self) -> DesktopLook {
        let dark = self.dark;
        let paper = self.background;
        let towards_text = |share| mix(paper, self.foreground, share);
        // Some themes have no second ground, or one as heavy as a line. A panel's ground is close to the paper.
        let panel = match contrast_ratio(self.lighter_background, paper) {
            ratio if (1.04..=1.3).contains(&ratio) => self.lighter_background,
            _ => towards_text(0.06),
        };
        let paper_2 = mix(paper, panel, 0.6);
        let grounds = [paper, paper_2, panel];
        let on_ground = |color, ratio| readable(color, &grounds, ratio, dark);
        let ink = on_ground(self.foreground, READING);
        let accent = on_ground(self.accent, TEXT);
        let tint = |hue| {
            // Text stands on a tint too.
            (1..=if dark { 24 } else { 14 }).rev().map(|share| mix(paper, hue, f64::from(share) / 100.))
                .find(|&tint| contrast_ratio(ink, tint) >= TEXT)
                .unwrap_or(paper)
        };
        // The title bar is a step away from the panels, on the desktop's own darker ground.
        let chrome = self.dark_background;
        let chrome_2 = mix(chrome, self.foreground, 0.10);
        let bars = [chrome, chrome_2];
        let tokens = ThemeTokens {
            bg: panel,
            paper,
            paper_2,
            ink,
            ink_2: on_ground(self.light_foreground, TEXT),
            ink_3: on_ground(self.dark_foreground, TEXT),
            line: towards_text(0.22),
            line_soft: towards_text(0.12),
            chrome,
            chrome_2,
            chrome_ink: readable(self.foreground, &bars, READING, dark),
            chrome_ink_2: readable(self.dark_foreground, &bars, TEXT, dark),
            accent,
            accent_soft: tint(accent),
            amber_soft: tint(self.yellow),
            green_soft: tint(self.green),
            signal_soft: tint(self.orange),
            red_soft: tint(self.red),
            accent_ink: accent,
            value_ink: on_ground(self.green, TEXT),
            prov_const: on_ground(self.blue, TEXT),
            prov_ext: on_ground(self.orange, TEXT),
            red_ink: on_ground(self.red, TEXT),
        };
        DesktopLook {
            base: if dark { Theme::CockpitDark } else { Theme::CockpitLight },
            tokens,
            others: [
                ("amber", readable(accent, &bars, 3.0, dark)),
                ("amber-ink", on_ground(self.yellow, TEXT)),
                ("reference-slate", on_ground(self.blue, TEXT)),
                ("reference-plum", on_ground(self.magenta, TEXT)),
                ("strip-ink-2", readable(self.dark_foreground, &bars, TEXT, dark)),
                ("strip-line", mix(chrome, self.foreground, 0.28)),
                ("strip-accent", readable(self.accent, &bars, TEXT, dark)),
            ],
            rounding: None,
        }
    }
}

impl DesktopLook {
    /// The corners of the desktop's windows, for ours.
    pub fn rounded(mut self, pixels: u32) -> Self {
        self.rounding = Some(pixels);
        self
    }

    /// The color of a Strand token, or of one of the inks that only a stylesheet names.
    pub fn color(&self, token: &str) -> Option<Rgb> {
        self.others.iter().find(|(name, _)| *name == token).map(|(_, color)| *color).or_else(|| self.tokens.resolve(token))
    }

    /// The Strand declarations of the look, for the style of the page's root.
    pub fn inline_style(&self, density: Density) -> String {
        let mut style = css::declarations_of(self.base, &self.tokens, density, true);
        for (name, color) in &self.others {
            style.push_str(&format!("  --dna-{name}: {};\n", color.to_hex()));
        }
        if let Some(rounding) = self.rounding {
            for (name, own) in [("chip", crate::RADIUS_CHIP), ("card", crate::RADIUS_CARD), ("panel", crate::RADIUS_PANEL)] {
                style.push_str(&format!("  --dna-radius-{name}: {}px;\n", own.min(rounding)));
            }
        }
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::SANCTIONED_PAIRS;

    fn color(hex: &str) -> Rgb {
        crate::palette::hex_to_rgb(hex)
    }

    fn colors(dark: bool, values: [&str; 13]) -> DesktopColors {
        let [background, dark_background, lighter_background, foreground, light_foreground, dark_foreground, accent, red,
            orange, yellow, green, blue, magenta] = values.map(color);
        DesktopColors {
            dark, background, dark_background, lighter_background, foreground, light_foreground, dark_foreground, accent, red,
            orange, yellow, green, blue, magenta,
        }
    }

    /// Every pair the contrast law names, and the pairs that a desktop's color can spoil besides.
    fn faults(colors: &DesktopColors) -> Vec<String> {
        let look = colors.look();
        let read = |token: &str| look.color(token).unwrap();
        SANCTIONED_PAIRS.iter().filter(|pair| pair.theme == look.base).map(|pair| (pair.fg, pair.bg, pair.min_ratio))
            .chain(["accent-ink", "value-ink", "prov-const", "prov-ext", "red", "amber-ink", "reference-slate", "reference-plum"]
                .into_iter().flat_map(|ink| ["paper", "paper-2", "bg"].map(|ground| (ink, ground, TEXT))))
            .chain(["ink", "ink-2", "ink-3"].map(|ink| (ink, "bg", TEXT)))
            .chain(["accent-soft", "amber-soft", "green-soft", "signal-soft", "red-soft"].map(|ground| ("ink", ground, TEXT)))
            // The text on a chosen button or list line has the paper's color.
            .chain([("paper", "accent", TEXT), ("strip-ink-2", "chrome", TEXT), ("strip-accent", "chrome", TEXT)])
            .map(|(ink, ground, least)| (ink, ground, least, contrast_ratio(read(ink), read(ground))))
            .filter(|(_, _, least, ratio)| ratio < least)
            .map(|(ink, ground, least, ratio)| format!("{ink} on {ground}: {ratio:.2}, needs {least}"))
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_desktops_colors_stay_where_they_read_and_move_where_they_do_not() {
        // Bright text on black, an accent that is too dark for it.
        let dark = colors(true, ["#101010", "#0A0A0A", "#1C1C1C", "#F0F0F0", "#D0D0D0", "#404040", "#303080", "#FF6060",
            "#FFA060", "#F0E060", "#60E060", "#80A0FF", "#FF80FF"]);
        assert_eq!(faults(&dark), Vec::<String>::new());
        let look = dark.look();
        assert_eq!(look.base, Theme::CockpitDark);
        assert_eq!(look.color("paper"), Some(dark.background));
        assert_eq!(look.color("bg"), Some(dark.lighter_background));
        assert_eq!(look.color("ink"), Some(dark.foreground));
        let accent = look.color("accent").unwrap();
        assert_ne!(accent, dark.accent);
        assert!(accent.b > accent.r, "the accent keeps its hue: {accent}");
        // Pale colors on white.
        let light = colors(false, ["#FFFFFF", "#F5F5F5", "#C0C0C0", "#909090", "#A0A0A0", "#C0C0C0", "#FFE000", "#FFB0B0",
            "#FFD0A0", "#FFF0A0", "#A0F0A0", "#A0C0FF", "#FFA0FF"]);
        assert_eq!(faults(&light), Vec::<String>::new());
        assert_eq!(light.look().base, Theme::CockpitLight);
        assert_ne!(light.look().color("bg"), Some(light.lighter_background), "a ground as heavy as a line is not a panel's");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_style_names_each_token_and_follows_the_desktops_corners() {
        let look = colors(true, ["#101010", "#0A0A0A", "#1C1C1C", "#F0F0F0", "#D0D0D0", "#A0A0A0", "#80A0FF", "#FF6060",
            "#FFA060", "#F0E060", "#60E060", "#80A0FF", "#FF80FF"]).look();
        let style = look.inline_style(Density::Working);
        assert!(style.starts_with("  color-scheme: dark;\n  --dna-theme: cockpit-dark;"));
        assert!(style.contains("--dna-paper: #101010;"));
        // The later declaration wins.
        assert!(style.rfind("--dna-amber: #80A0FF;") > style.find("--dna-amber: "));
        assert!(!style.contains("--dna-radius-chip: 0px;"));
        assert!(look.rounded(0).inline_style(Density::Working).contains("--dna-radius-chip: 0px;"));
    }
}
