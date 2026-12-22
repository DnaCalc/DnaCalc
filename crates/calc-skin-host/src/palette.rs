//! The colors a person chooses from: the workbook theme's palette, and a sheet tab's color (dc-e0v7r.2).
use calc_doc_model::StyleColor;
use calc_host::HostState;
use calc_skin::{ColorPalette, PaletteColor, Refusal, TabColor, ThemeSwatch};

/// The palette's columns, left to right, by the theme index a file uses.
const COLUMNS: [&str; 10] = [
    "Background 1", "Text 1", "Background 2", "Text 2", "Accent 1", "Accent 2", "Accent 3", "Accent 4", "Accent 5",
    "Accent 6",
];

/// The whole-percent tints under a theme color, by how light it is.
fn tints(rgb: u32) -> [i32; 5] {
    let [_, red, green, blue] = rgb.to_be_bytes();
    // Twice the HLS lightness, 0 to 510.
    match u32::from(red.max(green).max(blue)) + u32::from(red.min(green).min(blue)) {
        510 => [-5, -15, -25, -35, -50],
        0 => [50, 35, 25, 15, 5],
        light if light > 408 => [-10, -25, -50, -75, -90],
        light if light < 102 => [90, 75, 50, 25, 10],
        _ => [80, 60, 40, -25, -50],
    }
}

fn digits(rgb: &str) -> Option<String> {
    let text = rgb.trim_start_matches('#');
    let text = text.get(text.len().checked_sub(6)?..)?;
    text.bytes().all(|byte| byte.is_ascii_hexdigit()).then(|| text.to_ascii_uppercase())
}

/// The color as a file states it.
pub(crate) fn style_color(color: &PaletteColor) -> Result<StyleColor, Refusal> {
    let invalid = |reason: &str| Refusal::Invalid { reason: reason.into() };
    match color {
        PaletteColor::Theme { index, tint } => {
            if *index > 11 {
                return Err(invalid("The theme has no such color."));
            }
            Ok(StyleColor {
                theme: Some(index.to_string()),
                tint: (*tint != 0).then(|| (f64::from((*tint).max(-i16::MAX)) / f64::from(i16::MAX)).to_string()),
                ..StyleColor::default()
            })
        }
        PaletteColor::Rgb(text) => {
            let rgb = digits(text).filter(|digits| digits.eq_ignore_ascii_case(text))
                .ok_or_else(|| invalid("Give the color as six hexadecimal digits."))?;
            Ok(StyleColor { rgb: Some(format!("FF{rgb}")), ..StyleColor::default() })
        }
    }
}

fn resolved(host: &HostState, color: &StyleColor) -> Option<String> {
    digits(&host.resolved_palette_color(color)?)
}

/// What a page shows of a tab color. A palette index or an automatic color shows as the color it draws.
pub(crate) fn tab_color(host: &HostState, color: &StyleColor) -> Option<TabColor> {
    let rgb = resolved(host, color)?;
    let theme = color.theme.as_deref().filter(|_| color.rgb.is_none()).and_then(|index| index.trim().parse().ok());
    let color = match theme {
        Some(index) => {
            let tint = color.tint.as_deref().and_then(|tint| tint.trim().parse::<f64>().ok()).unwrap_or(0.0);
            PaletteColor::Theme { index, tint: (tint * f64::from(i16::MAX)).round() as i16 }
        }
        None => PaletteColor::Rgb(rgb.clone()),
    };
    Some(TabColor { color, rgb })
}

pub(crate) fn palette(host: &HostState) -> ColorPalette {
    let swatch = |index: usize, percent: i32| {
        // Excel cuts a tint to a whole part of 32767, so 40 % is 13106 of them.
        let color = PaletteColor::Theme { index: index as u8, tint: (percent * i32::from(i16::MAX) / 100) as i16 };
        let rgb = resolved(host, &style_color(&color).ok()?)?;
        let name = match percent {
            0 => COLUMNS[index].to_owned(),
            1.. => format!("{}, Lighter {percent}%", COLUMNS[index]),
            _ => format!("{}, Darker {}%", COLUMNS[index], -percent),
        };
        Some(ThemeSwatch { color, name, rgb })
    };
    let Some(base) = (0..COLUMNS.len()).map(|index| swatch(index, 0)).collect::<Option<Vec<_>>>() else {
        return ColorPalette::default();
    };
    let tints: Vec<_> = base.iter().map(|swatch| tints(u32::from_str_radix(&swatch.rgb, 16).unwrap_or(0))).collect();
    let mut rows = vec![base];
    rows.extend((0..5).filter_map(|row| (0..COLUMNS.len()).map(|index| swatch(index, tints[index][row])).collect()));
    ColorPalette { rows }
}
