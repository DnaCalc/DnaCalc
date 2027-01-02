//! What a window shows from its first moment until its page has something to show: the program's mark and name on
//! the page's own ground, with a bar below (`.dna-loading` in the page's `workbook.css` draws the same picture at the
//! same place, and its bar moves). The window paints it itself, before there is a browser.
//!
//! The colors are those the page had last time ([`StartLook::remember`]); before that they follow the system.

use std::path::Path;

pub type Rgb = [u8; 3];

/// Where the page's last colors are kept, in the folder of the browser's profile.
const FILE: &str = "dna-start-look";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartLook {
    pub name: String,
    pub ground: Rgb,
    pub ink: Rgb,
    pub accent: Rgb,
    /// The title bar, where the page draws it, and the text in it.
    pub bar: Rgb,
    pub bar_ink: Rgb,
}

/// The picture's measures in the page's pixels, down from the middle of the window. The style of the page and the
/// window's own painting both follow them.
pub(crate) mod place {
    pub const MARK: i32 = 72;
    pub const MARK_TOP: i32 = -98;
    pub const NAME_TOP: i32 = -10;
    pub const NAME_LINE: i32 = 38;
    pub const NAME_SIZE: i32 = 28;
    pub const BAR_TOP: i32 = 42;
    pub const BAR_WIDTH: i32 = 220;
    pub const BAR_HEIGHT: i32 = 4;
    /// The filled part, at the left, as the page's animation starts: 40 of 100 wide, 10 of 100 of that out of sight.
    pub const BAR_FILLED: i32 = BAR_WIDTH * 36 / 100;
}

impl StartLook {
    /// The page's colors before anyone chose others (dna-strand: cockpit-light and cockpit-dark).
    pub fn first(name: &str, dark: bool) -> Self {
        let (ground, ink, accent, bar) = match dark {
            false => ([0xFF, 0xFF, 0xFF], [0x17, 0x28, 0x2E], [0x31, 0x89, 0x95], [0x19, 0x3F, 0x49]),
            true => ([0x1A, 0x26, 0x2B], [0xE2, 0xEC, 0xEF], [0x3D, 0xB6, 0xCF], [0x0F, 0x22, 0x29]),
        };
        Self { name: name.to_owned(), ground, ink, accent, bar, bar_ink: [0xDF, 0xEE, 0xF2] }
    }

    /// The look of the last start with this browser profile, else the first one.
    pub fn of(name: &str, profile: &Path, dark: bool) -> Self {
        let first = Self::first(name, dark);
        let Ok(text) = std::fs::read_to_string(profile.join(FILE)) else { return first };
        match read(&text) {
            // The system went from light to dark or back since: the page follows it, unless the person chose a theme.
            Some((colors, system)) if system.is_none_or(|was| was == dark) => {
                let [ground, ink, accent, bar, bar_ink] = colors;
                Self { name: first.name, ground, ink, accent, bar, bar_ink }
            }
            _ => first,
        }
    }

    /// Keeps the colors that the page says it has: ground, ink, accent, and the title bar's ground and ink, then `dark` or `light` where it only
    /// follows the system. Text of any other form is not kept.
    pub fn remember(profile: &Path, text: &str) -> std::io::Result<()> {
        let file = profile.join(FILE);
        if read(text).is_none() || std::fs::read_to_string(&file).is_ok_and(|kept| kept == text) {
            return Ok(());
        }
        std::fs::write(file, text)
    }

    /// The same picture as a page, except that its bar is filled at the right: `startup_paint.rs` knows by that whether
    /// the screen has the browser's picture or the window's own.
    pub(crate) fn page(&self) -> String {
        use place::*;
        let css = |[r, g, b]: Rgb| format!("rgb({r},{g},{b})");
        let (ground, ink, accent, track) = (css(self.ground), css(self.ink), css(self.accent), css(self.track()));
        let name = self.name.replace('&', "&amp;").replace('<', "&lt;");
        let empty = BAR_WIDTH - BAR_FILLED;
        format!(
            r##"<!doctype html>
<meta charset="utf-8">
<style>
html {{ forced-color-adjust: none; background: {ground}; color: {ink}; overflow: hidden; }}
body > * {{ position: fixed; left: 50%; margin: 0; transform: translateX(-50%); }}
svg {{ top: calc(50% + {MARK_TOP}px); }}
p {{ top: calc(50% + {NAME_TOP}px); white-space: nowrap; font: 600 {NAME_SIZE}px/{NAME_LINE}px "Segoe UI", sans-serif; }}
div {{ top: calc(50% + {BAR_TOP}px); width: {BAR_WIDTH}px; height: {BAR_HEIGHT}px; border-radius: 2px;
  background: linear-gradient(to right, {track} {empty}px, {accent} {empty}px); }}
</style>
<body><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="{MARK}" height="{MARK}">
<rect width="256" height="256" rx="24" fill="#193F49"/><rect x="32" y="32" width="64" height="32" rx="12" fill="#FFB301"/>
<rect x="112" y="80" width="112" height="64" rx="12" fill="#318995"/><rect x="32" y="160" width="64" height="64" rx="12" fill="#3DB6CF"/>
<rect x="112" y="160" width="112" height="64" rx="12" fill="#3DB6CF"/></svg><p>{name}</p><div></div>
"##
        )
    }

    /// The part of the bar that is not filled: 15 parts of ink in 100.
    pub(crate) fn track(&self) -> Rgb {
        std::array::from_fn(|i| ((u32::from(self.ground[i]) * 85 + u32::from(self.ink[i]) * 15) / 100) as u8)
    }
}

fn read(text: &str) -> Option<([Rgb; 5], Option<bool>)> {
    let mut words = text.split(' ');
    let mut colors = [[0; 3]; 5];
    for color in &mut colors {
        let word = words.next()?.strip_prefix('#').filter(|word| word.len() == 6 && word.is_ascii())?;
        for (at, channel) in color.iter_mut().enumerate() {
            *channel = u8::from_str_radix(&word[at * 2..at * 2 + 2], 16).ok()?;
        }
    }
    let system = match words.next() {
        None => None,
        Some("dark") => Some(true),
        Some("light") => Some(false),
        Some(_) => return None,
    };
    words.next().is_none().then_some((colors, system))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: keeps the look in a file.
    #[test]
    fn a_start_has_the_colors_of_the_last_one() {
        let profile = std::env::temp_dir().join(format!("dnacalc-start-look-{}", std::process::id()));
        std::fs::create_dir_all(&profile).unwrap();
        let of = |dark| StartLook::of("DNA Calc", &profile, dark);
        assert_eq!(of(false), StartLook::first("DNA Calc", false));
        assert_eq!(of(true), StartLook::first("DNA Calc", true));

        // A theme that the person chose holds whatever the system has.
        StartLook::remember(&profile, "#101112 #f0f1f2 #0A0b0C #010203 #fafbfc").unwrap();
        for dark in [false, true] {
            assert_eq!((of(dark).ground, of(dark).ink, of(dark).accent), ([16, 17, 18], [240, 241, 242], [10, 11, 12]));
            assert_eq!((of(dark).bar, of(dark).bar_ink), ([1, 2, 3], [250, 251, 252]));
        }
        // One that follows the system goes when the system changes.
        StartLook::remember(&profile, "#101112 #f0f1f2 #0a0b0c #010203 #fafbfc dark").unwrap();
        assert_eq!(of(true).ground, [16, 17, 18]);
        assert_eq!(of(false), StartLook::first("DNA Calc", false));
        // Anything else leaves what was kept.
        for bad in ["", "#101112", "#101112 #f0f1f2 red", "#101112 #f0f1f2 #0a0b0c #010203 #fafbfc blue", "#101112 #f0f1f2 #0a0b0c #010203 #fafbfc dark x", "#1é112 #f0f1f2 #0a0b0c #010203 #fafbfc", "#101112 #f0f1f2 #0a0b0c"] {
            StartLook::remember(&profile, bad).unwrap();
            assert_eq!(of(true).ground, [16, 17, 18], "{bad:?}");
        }
        std::fs::remove_dir_all(&profile).unwrap();
    }

    /// Native-only: a program's window. The picture stands at the same place in the window's painting, the test page and
    /// the page's own style, so that nothing jumps when one follows the other.
    #[test]
    fn the_page_draws_the_same_picture() {
        use place::*;
        let style = include_str!("../../../apps/dna-calc-preview/web/css/workbook.css");
        for rule in [
            format!(".dna-loading-mark {{ top: calc(50% + {MARK_TOP}px); width: {MARK}px; height: {MARK}px;"),
            format!(".dna-loading-name {{ top: calc(50% + {NAME_TOP}px); font-size: {NAME_SIZE}px; line-height: {NAME_LINE}px;"),
            format!(".dna-loading-bar {{ top: calc(50% + {BAR_TOP}px); width: {BAR_WIDTH}px; height: {BAR_HEIGHT}px;"),
            // Where the bar starts to move: `BAR_FILLED`.
            ".dna-loading-bar::after { content: \"\"; display: block; width: 40%;".to_owned(),
            "@keyframes dna-loading { from { transform: translateX(-10%); }".to_owned(),
        ] {
            assert!(style.contains(&rule), "{rule}");
        }
        assert!(StartLook::first("A & B", false).page().contains("<p>A &amp; B</p>"));
    }
}
