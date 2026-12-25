//! The icons and data bars conditional formats draw in a cell.
//!
//! Sizes, places and colours are measured in Excel 16.0.20625's window at 100% (dc-971p.74): an icon grows with the
//! cell's font and stands at the left, at the height the cell's vertical alignment gives; a data bar leaves one pixel
//! at the left and the top, and fades to its colour lightened by 85%. The drawings are our own.
use calc_skin::{CellIcon, DataBar, HorizontalAlignment, VerticalAlignment};

/// The side of an icon at 100%, its distance from the cell's left edge and from the grid line under it, by the
/// font's size in points.
const SIZES: [(f64, [f64; 3]); 6] = [
    (8., [12., 1., 2.]),
    (11., [16., 1., 1.]),
    (14., [20., 1., 1.]),
    (18., [22., 2., 2.]),
    (24., [28., 4., 3.]),
    (36., [42., 7., 4.]),
];

fn measures(points: f64) -> [f64; 3] {
    let at = SIZES
        .iter()
        .position(|(size, _)| points <= *size)
        .unwrap_or(SIZES.len());
    if at == 0 || at == SIZES.len() {
        let (size, values) = SIZES[at.min(SIZES.len() - 1)];
        return values.map(|value| value * points / size);
    }
    let ((low, from), (high, to)) = (SIZES[at - 1], SIZES[at]);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * (points - low) / (high - low))
}

/// The room an icon takes from left-aligned text in a font of `points`.
pub(crate) fn room(points: f64, scale: f64) -> f64 {
    (measures(points)[0] * scale).round()
}

const GREEN: (&str, &str) = ("68a490", "44806c");
const YELLOW: (&str, &str) = ("eac282", "a4802b");
const RED: (&str, &str) = ("d65532", "9e381c");
const GRAY: (&str, &str) = ("808080", "646262");
const BLACK: (&str, &str) = ("505050", "303030");
const PINK: (&str, &str) = ("edb2a3", "d09b8d");
const BLUE: (&str, &str) = ("4a7db1", "335f8c");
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
        "TrafficLights2" => format!(
            "{}{}",
            shape(
                "M3 1H13A2 2 0 0 1 15 3V13A2 2 0 0 1 13 15H3A2 2 0 0 1 1 13V3A2 2 0 0 1 3 1z",
                BLACK
            ),
            shape("M8 3.2a4.8 4.8 0 1 0 .01 0z", color)
        ),
        "RedToBlack" => shape(
            DISC,
            [BLACK, ("b1b1b1", "787878"), PINK, ("d86344", "9e381c")][index],
        ),
        "Signs" => shape([DIAMOND, WARNING, DISC][index], color),
        name @ ("Symbols" | "Symbols2") => {
            let path = ["M5.2 5.2L10.8 10.8M10.8 5.2L5.2 10.8", "M8 4V8.6M8 11.6V11.7", "M4.8 8.4L7.2 10.8L11.4 5.4"][index];
            if name == "Symbols" {
                format!("{}{}", shape(DISC, color), mark(path, "ffffff", 2.))
            } else {
                let path = [
                    "M3 3L13 13M13 3L3 13",
                    "M8 2.4V9.4M8 13.4V13.5",
                    "M2.4 9.4L6 13L13.6 3.6",
                ][index];
                format!("{}{}", mark(path, color.1, 3.6), mark(path, color.0, 1.8))
            }
        }
        "Flags" => format!(
            "{}{}",
            shape("M4 1.8L13.5 5.4L4 9z", color),
            mark("M3.4 1.5V14.8", "727272", 1.2)
        ),
        "Stars" => {
            const STAR: &str = "M8 1.2L10.1 5.7L15 6.3L11.4 9.6L12.3 14.5L8 12.1L3.7 14.5L4.6 9.6L1 6.3L5.9 5.7z";
            match index {
                0 => shape(STAR, WHITE),
                1 => format!("{}<path d='M8 1.2V12.1L3.7 14.5L4.6 9.6L1 6.3L5.9 5.7z' fill='#{}'/>{}", shape(STAR, WHITE), GOLD.0,
                    format_args!("<path d='{STAR}' fill='none' stroke='#{}'/>", GOLD.1)),
                _ => shape(STAR, GOLD),
            }
        }
        "Triangles" => shape(
            ["M2 5H14L8 12z", "M2 6.5H14V9.5H2z", "M2 11H14L8 4z"][index],
            color,
        ),
        "Rating" => (0..count)
            .map(|bar| {
                let (wide, tall) = (
                    13. / count as f64,
                    3. + 11. * (bar as f64 + 1.) / count as f64,
                );
                let (x, y) = (1.5 + wide * bar as f64, 15. - tall);
                // The lowest of four fills one bar, the lowest of five none.
                let filled = if bar + usize::from(count == 5) <= index {
                    BLUE
                } else {
                    ("b3b3b3", "727272")
                };
                shape(
                    &format!("M{x:.1} {y:.1}H{:.1}V15H{x:.1}z", x + wide - 0.8),
                    filled,
                )
            })
            .collect(),
        "Quarters" => {
            let part = match index {
                0 => "",
                1 => "M8 8V1.5A6.5 6.5 0 0 1 14.5 8z",
                2 => "M8 14.5V1.5A6.5 6.5 0 0 1 8 14.5z",
                3 => "M8 8H1.5A6.5 6.5 0 1 0 8 1.5z",
                _ => DISC,
            };
            let part = if index == 3 {
                "M8 8V1.5A6.5 6.5 0 1 1 1.5 8z"
            } else {
                part
            };
            format!("{}<path d='{part}' fill='#505050'/>", shape(DISC, WHITE))
        }
        "Boxes" => [(1.5, 8.5), (8.5, 8.5), (8.5, 1.5), (1.5, 1.5)]
            .iter()
            .enumerate()
            .map(|(at, (x, y))| {
                let filled = if at < index || last {
                    BLUE
                } else {
                    ("b3b3b3", "727272")
                };
                shape(&format!("M{x} {y}h6v6h-6z"), filled)
            })
            .collect(),
        _ => return None,
    })
}

/// The icon as a background image: only numbers, letters and the fixed drawings above go into the address.
pub(crate) fn image(icon: &CellIcon) -> Option<String> {
    Some(url(&drawing(&icon.set, usize::from(icon.index))?))
}

/// The icon as an SVG file.
pub(crate) fn file(icon: &CellIcon) -> Option<String> {
    Some(svg(&drawing(&icon.set, usize::from(icon.index))?))
}

pub(crate) fn svg(drawing: &str) -> String {
    format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'>{drawing}</svg>")
}

fn url(drawing: &str) -> String {
    format!("url(\"data:image/svg+xml,{}\")", svg(drawing).replace('#', "%23").replace('<', "%3C").replace('>', "%3E"))
}

/// A cell's checkbox in `ink`, the color of the cell's text: an open box, or a full one with a tick in it.
pub(crate) fn checkbox(ticked: bool, ink: &str) -> String {
    let fill = if ticked { ink } else { "none" };
    let mut drawing = format!("<rect x='1.5' y='1.5' width='13' height='13' rx='2.5' fill='{fill}' stroke='{ink}' stroke-width='1.2'/>");
    if ticked {
        drawing.push_str("<path d='M4.5 8.3L7 10.8L11.6 5.6' fill='none' stroke='#ffffff' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'/>");
    }
    url(&drawing)
}

/// The button before a PivotTable's label: a plus sign when the items under it are hidden, else a minus sign.
pub(crate) fn expander(collapsed: bool) -> String {
    let cross = if collapsed { "M8 4.5v7M4.5 8h7" } else { "M4.5 8h7" };
    url(&format!("<rect x='.9' y='.9' width='14.2' height='14.2' fill='#ffffff' stroke='#8c8c8c' stroke-width='1.7'/>\
        <path d='{cross}' fill='none' stroke='#404040' stroke-width='1.7'/>"))
}

/// Where a checkbox stands in a cell of `width` by `height` with a font of `points`: where the cell's alignment would put
/// its text, and as large as an icon. `horizontal` is the resolved one, not General.
pub(crate) fn checkbox_place(
    points: f64,
    (horizontal, vertical): (HorizontalAlignment, VerticalAlignment),
    (width, height): (f64, f64),
    scale: f64,
) -> (f64, f64, f64) {
    let (left, top, side) = place(points, vertical, height, scale);
    let x = match horizontal {
        HorizontalAlignment::Left | HorizontalAlignment::Fill | HorizontalAlignment::Justify => left + scale,
        HorizontalAlignment::Right => width - 1. - side - left - scale,
        _ => (width - 1. - side) / 2.,
    };
    (x.round(), top, side)
}

/// Where the icon stands in a cell of `height` with a font of `points`: always at the left, also when it stands
/// for the value.
pub(crate) fn place(
    points: f64,
    vertical: VerticalAlignment,
    height: f64,
    scale: f64,
) -> (f64, f64, f64) {
    let [size, left, bottom] = measures(points).map(|value| value * scale);
    let top = match vertical {
        VerticalAlignment::Top => scale.max(1.),
        VerticalAlignment::Center => (height - 1. - size) / 2.,
        _ => height - 1. - size - bottom,
    };
    (left.round().max(1.), top.round(), size.round())
}

/// What fills a rectangle of a data bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Paint {
    Plain([u8; 3]),
    /// From one colour at the left to another at the right.
    Fade([u8; 3], [u8; 3]),
    /// The axis: a dashed line.
    Axis([u8; 3]),
}

/// One rectangle of a data bar (left, top, width, height) and what fills it.
pub(crate) type Piece = ((f64, f64, f64, f64), Paint);

/// A data bar in a cell of `width` by `height`, the uppermost piece first: the axis line, the fill, and the border
/// that shows around it.
pub(crate) fn bar(bar: &DataBar, (width, height): (f64, f64)) -> Vec<Piece> {
    // The bar leaves one pixel at the left and one before the grid line.
    let room = width - 3.;
    let mut pieces = Vec::new();
    if room < 1. || height <= 5. {
        return pieces;
    }
    let long = (room * f64::from(bar.fraction)).round();
    let axis = bar.axis.map(f64::from);
    let line = axis.filter(|at| *at < 1.).map(|at| (room * at).round());
    let (left, right) = match (axis, line) {
        (Some(_), line) if bar.negative => {
            let end = line.unwrap_or(room + 1.);
            ((end - long).max(1.), end)
        }
        (Some(_), Some(line)) => (line + 1., (line + 1. + long).min(room + 1.)),
        _ => (1., (1. + long).min(room + 1.)),
    };
    let mirrored = |x: f64, w: f64| {
        if bar.right_to_left {
            room + 2. - x - w
        } else {
            x
        }
    };
    if let Some((line, rgb)) = line.zip(bar.axis_rgb) {
        pieces.push((
            (mirrored(line, 1.), 0., 1., height - 1.),
            Paint::Axis(rgb),
        ));
    }
    let wide = right - left;
    if wide < 1. {
        return pieces;
    }
    let (x, tall) = (mirrored(left, wide), height - 4.);
    let paint = if bar.gradient {
        let light = bar.rgb.map(|channel| channel + (f64::from(255 - channel) * 0.85).round() as u8);
        if bar.negative == bar.right_to_left {
            Paint::Fade(bar.rgb, light)
        } else {
            Paint::Fade(light, bar.rgb)
        }
    } else {
        Paint::Plain(bar.rgb)
    };
    if let Some(border) = bar.border {
        if wide > 2. {
            pieces.push(((x + 1., 2., wide - 2., tall - 2.), paint));
        }
        pieces.push((
            (x, 1., wide, tall),
            Paint::Plain(border),
        ));
    } else {
        pieces.push(((x, 1., wide, tall), paint));
    }
    pieces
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
    fn data_bars_stand_where_excel_draws_them() {
        // Excel's window, a column of 96 pixels: values from -50 to 100.
        let blue = [0x63, 0x7B, 0xC6];
        let place = |value: f32, axis: Option<f32>, back: bool| {
            let whole = if axis == Some(0.5) { 200. } else { 150. };
            let fraction = if axis.is_some() {
                value.abs()
            } else {
                value + 50.
            } / whole;
            let look = DataBar {
                fraction,
                rgb: blue,
                axis,
                axis_rgb: Some([0; 3]),
                negative: axis.is_some() && value < 0.,
                right_to_left: back,
                ..DataBar::default()
            };
            let pieces = bar(&look, (96., 32.));
            let line = pieces
                .iter()
                .find(|(_, paint)| matches!(paint, Paint::Axis(_)))
                .map(|(at, _)| at.0);
            let fill = pieces
                .iter()
                .find(|(_, paint)| !matches!(paint, Paint::Axis(_)))
                .map(|(at, _)| (at.0, at.2));
            (line, fill)
        };
        let third = Some(1. / 3.);
        assert_eq!(place(-50., third, false), (Some(31.), Some((1., 30.))));
        assert_eq!(place(-30., third, false), (Some(31.), Some((12., 19.))));
        assert_eq!(place(0., third, false), (Some(31.), None));
        assert_eq!(place(10., third, false), (Some(31.), Some((32., 6.))));
        assert_eq!(place(100., third, false), (Some(31.), Some((32., 62.))));
        assert_eq!(place(-50., Some(0.5), false), (Some(47.), Some((24., 23.))));
        assert_eq!(place(-30., Some(0.5), false), (Some(47.), Some((33., 14.))));
        assert_eq!(place(100., Some(0.5), false), (Some(47.), Some((48., 46.))));
        assert_eq!(place(-50., third, true), (Some(63.), Some((64., 30.))));
        assert_eq!(place(100., third, true), (Some(63.), Some((1., 62.))));
        assert_eq!(place(-50., None, false), (None, None));
        assert_eq!(place(-30., None, false), (None, Some((1., 12.))));
        assert_eq!(place(100., None, false), (None, Some((1., 93.))));

        let lined = DataBar {
            fraction: 1.,
            rgb: blue,
            gradient: true,
            border: Some([0; 3]),
            ..DataBar::default()
        };
        assert_eq!(
            bar(&lined, (96., 32.)),
            [
                (
                    (2., 2., 91., 26.),
                    Paint::Fade(blue, [232, 235, 246])
                ),
                (
                    (1., 1., 93., 28.),
                    Paint::Plain([0; 3])
                ),
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_icon_follows_the_font_and_the_vertical_alignment_not_the_row() {
        assert_eq!(
            [8., 11., 14., 18., 24., 36.].map(|points| room(points, 1.)),
            [12., 16., 20., 22., 28., 42.]
        );
        assert_eq!(place(11., VerticalAlignment::Top, 39., 1.), (1., 1., 16.));
        assert_eq!(
            place(11., VerticalAlignment::Center, 39., 1.),
            (1., 11., 16.)
        );
        assert_eq!(
            place(11., VerticalAlignment::Bottom, 39., 1.),
            (1., 21., 16.)
        );
        assert_eq!(
            place(36., VerticalAlignment::Bottom, 63., 1.),
            (7., 16., 42.)
        );
    }
}
