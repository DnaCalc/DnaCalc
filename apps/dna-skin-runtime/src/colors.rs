//! A color as text, as menus, dialogs and commands pass it: `RRGGBB`, or `theme:INDEX:TINT:RRGGBB`, whose digits are what
//! it draws now.

use calc_skin::{FormatColor, PaletteColor};

/// The text of a color of the palette.
pub fn value(color: &PaletteColor, rgb: &str) -> String {
    match color {
        PaletteColor::Theme { index, tint } => format!("theme:{index}:{tint}:{rgb}"),
        PaletteColor::Rgb(rgb) => rgb.clone(),
    }
}

/// The color of a text that [`value`] gave.
pub fn parse(value: &str) -> Option<PaletteColor> {
    if let Some(theme) = value.strip_prefix("theme:") {
        let mut parts = theme.split(':');
        return Some(PaletteColor::Theme { index: parts.next()?.parse().ok()?, tint: parts.next()?.parse().ok()? });
    }
    (value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())).then(|| PaletteColor::Rgb(value.to_ascii_uppercase()))
}

/// The color of a cell format.
pub fn format_color(value: &str) -> Option<FormatColor> {
    match parse(value)? {
        PaletteColor::Theme { index, tint } => Some(FormatColor::Theme { index, tint }),
        PaletteColor::Rgb(digits) => {
            let [_, red, green, blue] = u32::from_str_radix(&digits, 16).ok()?.to_be_bytes();
            Some(FormatColor::Rgb([red, green, blue]))
        }
    }
}
