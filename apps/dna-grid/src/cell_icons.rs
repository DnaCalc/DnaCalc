//! The icons and data bars conditional formats draw in a cell.
//!
//! Sizes and the arrow colours are measured in Excel's print of `conditional-formats.xlsx` (calc-host's
//! `fixtures/dc_6yw/cf-excel.pdf`): an icon takes 16 by 16 pixels at the lower left of the cell, and a data bar
//! begins 2 pixels inside the cell and fades to its colour lightened by 85%. The other drawings are our own, after
//! what each set's name says.
use calc_skin::{CellIcon, DataBar, HorizontalAlignment, VerticalAlignment};

/// The side of an icon at 100%.
pub(crate) const SIZE: f64 = 16.;

const GREEN: (&str, &str) = ("68a490", "44806c");
const YELLOW: (&str, &str) = ("eac282", "ab8436");
const RED: (&str, &str) = ("d65532", "a13519");
const GRAY: (&str, &str) = ("9a9a9a", "6b6b6b");
const BLACK: (&str, &str) = ("404040", "202020");
const PINK: (&str, &str) = ("eba89a", "b5705f");
const WHITE: (&str, &str) = ("ffffff", "6b6b6b");
const GOLD: (&str, &str) = ("f2c14e", "ab8436");

/// The colour of each step of a set that runs from bad to good.
fn step(index: usize, count: usize) -> (&'static str, &'static str) {
    match index {
        0 => RED,
        i if i + 1 >= count => GREEN,
        _ => YELLOW,
    }
}

fn shape(path: &str, (fill, line): (&str, &str)) -> String {
    format!("<path d='{path}' fill='#{fill}' stroke='#{line}' stroke-linejoin='round'/>")
}

fn mark(path: &str, color: &str, width: f64) -> String {
    format!("<path d='{path}' fill='none' stroke='#{color}' stroke-width='{width}' stroke-linecap='round' stroke-linejoin='round'/>")
}

const DISC: &str = "M8 1.5a6.5 6.5 0 1 0 .01 0z";
const DIAMOND: &str = "M8 1.2L14.8 8L8 14.8L1.2 8z";
const WARNING: &str = "M8 1.5L15 14H1z";

/// The drawing of one icon in a box of 16 by 16, or nothing for a set we do not know.
fn drawing(set: &str, index: usize) -> Option<String> {
    let count = set.chars().next()?.to_digit(10)? as usize;
    if index >= count {
        return None;
    }
    let (color, last) = (step(index, count), index + 1 == count);
    Some(match set.get(1..)? {
        name @ ("Arrows" | "ArrowsGray") => {
            // Down, then the turns between, to up.
            let turn = match count {
                3 => [180, 90, 0][index],
                4 => [180, 135, 45, 0][index],
                _ => [180, 135, 90, 45, 0][index],
            };
            let color = if name == "Arrows" { color } else { GRAY };
            format!("<g transform='rotate({turn} 8 8)'>{}</g>",
                shape("M8 .8L14.2 7V11.8L10.2 8.4V15.2H5.8V8.4L1.8 11.8V7z", color))
        }
        "TrafficLights1" => shape(DISC, color),
        "TrafficLights" => shape(DISC, [BLACK, RED, YELLOW, GREEN][index]),
        "TrafficLights2" => format!("{}{}", shape("M1.5 1.5H14.5V14.5H1.5z", BLACK), shape("M8 3.2a4.8 4.8 0 1 0 .01 0z", color)),
        "RedToBlack" => shape(DISC, [BLACK, GRAY, PINK, RED][index]),
        "Signs" => shape([DIAMOND, WARNING, DISC][index], color),
        name @ ("Symbols" | "Symbols2") => {
            let path = ["M5.2 5.2L10.8 10.8M10.8 5.2L5.2 10.8", "M8 4V8.6M8 11.6V11.7", "M4.8 8.4L7.2 10.8L11.4 5.4"][index];
            if name == "Symbols" {
                format!("{}{}", shape(DISC, color), mark(path, "ffffff", 2.))
            } else {
                mark(path, color.1, 2.6)
            }
        }
        "Flags" => format!("{}{}", shape("M4 1.8L13.5 5.4L4 9z", color), mark("M3.4 1.5V14.8", "6b6b6b", 1.2)),
        "Stars" => {
            const STAR: &str = "M8 1.2L10.1 5.7L15 6.3L11.4 9.6L12.3 14.5L8 12.1L3.7 14.5L4.6 9.6L1 6.3L5.9 5.7z";
            match index {
                0 => shape(STAR, WHITE),
                1 => format!("{}<path d='M8 1.2V12.1L3.7 14.5L4.6 9.6L1 6.3L5.9 5.7z' fill='#{}'/>{}", shape(STAR, WHITE), GOLD.0,
                    format_args!("<path d='{STAR}' fill='none' stroke='#{}'/>", GOLD.1)),
                _ => shape(STAR, GOLD),
            }
        }
        "Triangles" => shape(["M2 5H14L8 12z", "M2 6.5H14V9.5H2z", "M2 11H14L8 4z"][index], color),
        "Rating" => (0..count).map(|bar| {
            let (wide, tall) = (13. / count as f64, 3. + 11. * (bar as f64 + 1.) / count as f64);
            let (x, y) = (1.5 + wide * bar as f64, 15. - tall);
            let filled = if bar <= index { ("5b9bd5", "3a6ea5") } else { ("d9d9d9", "a6a6a6") };
            shape(&format!("M{x:.1} {y:.1}H{:.1}V15H{x:.1}z", x + wide - 0.8), filled)
        }).collect(),
        "Quarters" => {
            let part = match index {
                0 => "",
                1 => "M8 8V1.5A6.5 6.5 0 0 1 14.5 8z",
                2 => "M8 14.5V1.5A6.5 6.5 0 0 1 8 14.5z",
                3 => "M8 8H1.5A6.5 6.5 0 1 0 8 1.5z",
                _ => DISC,
            };
            let part = if index == 3 { "M8 8V1.5A6.5 6.5 0 1 1 1.5 8z" } else { part };
            format!("{}<path d='{part}' fill='#404040'/>", shape(DISC, WHITE))
        }
        "Boxes" => [(1.5, 8.5), (8.5, 8.5), (8.5, 1.5), (1.5, 1.5)].iter().enumerate().map(|(at, (x, y))| {
            let filled = if at < index || last { ("5b9bd5", "3a6ea5") } else { ("ffffff", "a6a6a6") };
            shape(&format!("M{x} {y}h6v6h-6z"), filled)
        }).collect(),
        _ => return None,
    })
}

/// The icon as a background image: only numbers, letters and the fixed drawings above go into the address.
pub(crate) fn image(icon: &CellIcon) -> Option<String> {
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'>{}</svg>",
        drawing(&icon.set, usize::from(icon.index))?);
    Some(format!("url(\"data:image/svg+xml,{}\")", svg.replace('#', "%23").replace('<', "%3C").replace('>', "%3E")))
}

/// Where the icon stands in a cell of `width` by `height`: at the left with its value beside it, else at the
/// place the cell's alignment gives.
pub(crate) fn place(
    alone: bool, horizontal: HorizontalAlignment, vertical: VerticalAlignment, (width, height): (f64, f64), scale: f64,
) -> (f64, f64, f64) {
    use HorizontalAlignment as H;
    let size = SIZE * scale;
    let gap = scale.max(1.).round();
    let left = match horizontal {
        H::Center | H::CenterAcrossSelection if alone => (width - 1. - size) / 2.,
        H::Right if alone => width - 1. - size - gap,
        _ => gap,
    };
    let top = match vertical {
        VerticalAlignment::Top => gap,
        VerticalAlignment::Center => (height - 1. - size) / 2.,
        _ => height - 1. - size - gap,
    };
    (left.round(), top.round(), size.round())
}

/// The fill of a data bar.
pub(crate) fn bar_paint(bar: &DataBar, color: &dyn Fn([u8; 3]) -> String) -> String {
    let from = color(bar.rgb);
    if !bar.gradient {
        return format!("linear-gradient({from} 0 0)");
    }
    let to = color(bar.rgb.map(|channel| channel + ((255 - channel) as f64 * 0.85).round() as u8));
    format!("linear-gradient(90deg,{from},{to})")
}

/// A data bar's left edge, top, width and height in a cell of `width` by `height`.
pub(crate) fn bar_place(bar: &DataBar, (width, height): (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let long = ((width - 5.).max(0.) * f64::from(bar.fraction)).round();
    (long >= 1. && height > 5.).then_some((2., 1., long, height - 4.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_icon_of_excels_twenty_sets_has_its_own_drawing() {
        for set in [
            "3Arrows", "3ArrowsGray", "3Flags", "3TrafficLights1", "3TrafficLights2", "3Signs", "3Symbols", "3Symbols2",
            "3Stars", "3Triangles", "4Arrows", "4ArrowsGray", "4RedToBlack", "4Rating", "4TrafficLights",
            "5Arrows", "5ArrowsGray", "5Rating", "5Quarters", "5Boxes",
        ] {
            let count = set.as_bytes()[0] - b'0';
            let icons: Vec<_> = (0..count).map(|index| {
                image(&CellIcon { set: set.into(), index }).unwrap_or_else(|| panic!("{set} {index}"))
            }).collect();
            let distinct: std::collections::BTreeSet<_> = icons.iter().collect();
            assert_eq!(distinct.len(), icons.len(), "{set}");
            assert_eq!(image(&CellIcon { set: set.into(), index: count }), None);
        }
        assert_eq!(image(&CellIcon { set: "3Unknown".into(), index: 0 }), None);
        assert_eq!(image(&CellIcon { set: "\u{e9}".into(), index: 0 }), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_data_bar_fills_its_share_of_the_cell_as_excel_prints_it() {
        // Column G of the reference: 64 pixels of cell inside its margins, 8/9 of it for the value 9.
        let bar = |fraction| DataBar { fraction, rgb: [0x63, 0x8E, 0xC6], gradient: true };
        assert_eq!(bar_place(&bar(1.), (69., 20.)), Some((2., 1., 64., 16.)));
        assert_eq!(bar_place(&bar(8. / 9.), (69., 20.)), Some((2., 1., 57., 16.)));
        assert_eq!(bar_place(&bar(0.), (69., 20.)), None);
        let rgb = |[r, g, b]: [u8; 3]| format!("rgb({r},{g},{b})");
        assert_eq!(bar_paint(&bar(1.), &rgb), "linear-gradient(90deg,rgb(99,142,198),rgb(232,238,246))");
    }
}
