//! Cell borders as Excel prints them, measured in its own PDFs at 600 dots to an inch (100% and 70%, all 13 styles).
//! A line has the grid line between two cells in its middle, and an odd width has its last dot after it. One width is
//! eight dots, 0.96 points; a medium line has two of them, a thick one three, and a double one two of one with one
//! between. Dashes are counted in widths too, from the paper's edge. Here a line is drawn whole, not each cell's share.

use crate::list::{Color, Item, Rect};
use calc_skin::{BorderLine as L, CellBorder};

/// The line and colour of one stored border.
pub(crate) fn line(border: CellBorder) -> (L, Option<Color>) {
    match border {
        CellBorder::Automatic => (L::Thin, None),
        CellBorder::Rgb(rgb) => (L::Thin, Some(rgb)),
        CellBorder::Thick { rgb } => (L::Thick, rgb),
        CellBorder::Double { rgb } => (L::Double, rgb),
        CellBorder::Line { line, rgb } => (line, rgb),
    }
}

/// One width at 100% in dots of 600 to an inch.
const WIDTH: f64 = 8.;

/// In widths; a hair line is one dot.
pub(crate) fn width(line: L) -> f64 {
    match line {
        L::None | L::Hair => 0.,
        L::Dotted | L::DashDotDot | L::DashDot | L::Dashed | L::Thin => 1.,
        L::MediumDashDotDot | L::SlantDashDot | L::MediumDashDot | L::MediumDashed | L::Medium => 2.,
        L::Thick | L::Double => 3.,
    }
}

/// Drawn and blank widths in turn. Empty for an unbroken line.
fn dashes(line: L) -> &'static [f64] {
    match line {
        L::Dotted => &[1., 1.],
        L::Dashed => &[3., 1.],
        L::MediumDashed => &[9., 3.],
        L::DashDot | L::MediumDashDot | L::SlantDashDot => &[9., 3., 3., 3.],
        L::DashDotDot | L::MediumDashDotDot => &[9., 3., 3., 3., 3., 3.],
        L::None | L::Hair | L::Thin | L::Medium | L::Thick | L::Double => &[],
    }
}

/// The border drawn between two cells that each have one there: the heavier, else the lower or right cell's.
pub(crate) fn stronger(before: Option<CellBorder>, after: Option<CellBorder>) -> Option<CellBorder> {
    let weight = |border: Option<CellBorder>| border.map_or(0, |border| match line(border).0 {
        L::None => 0,
        L::Hair => 1,
        L::Dotted => 2,
        L::DashDotDot => 3,
        L::DashDot => 4,
        L::Dashed => 5,
        L::Thin => 6,
        L::MediumDashDotDot => 7,
        L::SlantDashDot => 8,
        L::MediumDashDot => 9,
        L::MediumDashed => 10,
        L::Medium => 11,
        L::Thick | L::Double => 12,
    });
    if weight(before) > weight(after) { before } else { after.or(before) }.filter(|&border| line(border).0 != L::None)
}

/// One border along the grid line at `at`, from `from` to `to`, all in device pixels.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Stroke {
    pub border: CellBorder,
    pub down: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
    /// What shows between the two lines of a double border.
    pub paper: Color,
}

/// The strokes as items, the heavier over the lighter. `dot` is one of 600 to an inch in device pixels, `scale` the
/// print scale, and `color` what a stored colour prints as.
pub(crate) fn paint(mut strokes: Vec<Stroke>, dot: f64, scale: f64, color: &dyn Fn(Color) -> Color, out: &mut Vec<Item>) {
    let widths = |count: f64| (count * WIDTH * scale * dot).round().max(1.);
    // How wide a line is, and how much of it lies before the grid line.
    let across = |border: CellBorder| {
        let style = line(border).0;
        let wide = if style == L::Hair { dot.round().max(1.) } else { widths(width(style)) };
        // A double line stays three lines wide where the device has few pixels.
        let wide = if style == L::Double { wide.max(3. * widths(1.)) } else { wide };
        (wide, (wide / 2.).floor())
    };
    // One line from cell to cell.
    strokes.sort_by(|a, b| (a.down, a.at, a.from).partial_cmp(&(b.down, b.at, b.from)).unwrap_or(std::cmp::Ordering::Equal));
    let mut joined: Vec<Stroke> = Vec::new();
    for stroke in strokes {
        match joined.last_mut() {
            Some(last) if last.to == stroke.from && (Stroke { from: last.from, to: last.to, ..stroke }) == *last => last.to = stroke.to,
            _ => joined.push(stroke),
        }
    }
    let mut ranked: Vec<(u8, Item)> = Vec::new();
    for stroke in &joined {
        let (style, rgb) = line(stroke.border);
        let ink = color(rgb.unwrap_or_default());
        let (wide, before) = across(stroke.border);
        let first = stroke.at - before;
        // The widest line that this one meets at `end`: the corner is filled to its outer side.
        let corner = |end: f64| joined.iter()
            .filter(|other| other.down != stroke.down && other.at == end && other.from <= stroke.at && stroke.at <= other.to)
            .map(|other| across(other.border)).fold(None, |most: Option<(f64, f64)>, next| if most.is_some_and(|most| most.0 >= next.0) { most } else { Some(next) });
        let (start, end) = (corner(stroke.from), corner(stroke.to));
        let from = stroke.from - start.map_or(0., |(_, before)| before);
        let to = stroke.to + end.map_or_else(|| dot.round().max(1.), |(wide, before)| wide - before);
        let rect = |offset: f64, wide: f64, from: f64, to: f64| if stroke.down {
            Rect::between(first + offset, from, first + offset + wide, to)
        } else {
            Rect::between(from, first + offset, to, first + offset + wide)
        };
        let pattern: Vec<_> = dashes(style).iter().map(|&dash| widths(dash) as f32).collect();
        let period: f32 = pattern.iter().sum();
        let dashed = |rect: Rect, shift: f64| Item::Dashes {
            rect, down: stroke.down, dashes: pattern.clone(), color: ink,
            phase: (if stroke.down { rect.y } else { rect.x } - shift as f32).rem_euclid(period),
        };
        match style {
            L::Double => {
                let one = widths(1.);
                ranked.push((3, Item::Fill { rect: rect(0., one, from, to), color: ink }));
                ranked.push((3, Item::Fill { rect: rect(wide - one, one, from, to), color: ink }));
                // The blank middle goes over the lines it crosses, so two double lines join as one.
                let inside = |corner: Option<(f64, f64)>| if corner.is_some() { one } else { 0. };
                ranked.push((4, Item::Fill { rect: rect(one, wide - 2. * one, from + inside(start), to - inside(end)), color: stroke.paper }));
            }
            // Each dash leans by the width of the line.
            L::SlantDashDot => ranked.extend((0..wide as u32).map(f64::from)
                .map(|row| (2, dashed(rect(row, 1., from, to), wide - 1. - row)))),
            _ => ranked.push((width(style) as u8, if pattern.is_empty() {
                Item::Fill { rect: rect(0., wide, from, to), color: ink }
            } else {
                dashed(rect(0., wide, from, to), 0.)
            })),
        }
    }
    ranked.sort_by_key(|&(rank, _)| rank);
    out.extend(ranked.into_iter().map(|(_, item)| item));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(line: L, scale: f64) -> Vec<(f32, f32)> {
        let border = CellBorder::Line { line, rgb: None };
        let stroke = Stroke { border, down: false, at: 1000., from: 1320., to: 1830., paper: [255; 3] };
        let mut out = Vec::new();
        paint(vec![stroke], 1., scale, &|color| color, &mut out);
        out.into_iter().map(|item| match item {
            Item::Fill { rect, .. } | Item::Dashes { rect, .. } => (rect.y - 1000., rect.h),
            _ => unreachable!("a border is lines"),
        }).collect()
    }

    /// Read from Excel's PDFs of one sheet at 100% and at 70%. Excel had fitted its A4 pages to Letter paper, which takes
    /// another 8% off: its rows of 127 dots are 117 there.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lines_are_as_wide_as_excel_prints_them() {
        assert_eq!([L::Hair, L::Thin, L::Medium, L::Thick].map(|line| lines(line, 0.92)[0]), [(0., 1.), (-3., 7.), (-7., 15.), (-11., 22.)]);
        assert_eq!([L::Hair, L::Thin, L::Medium, L::Thick].map(|line| lines(line, 0.644)[0]), [(0., 1.), (-2., 5.), (-5., 10.), (-7., 15.)]);
        assert_eq!(lines(L::Double, 0.92)[..2], [(-11., 7.), (4., 7.)]);
        assert_eq!(lines(L::Double, 0.644)[..2], [(-7., 5.), (3., 5.)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dashes_are_as_long_as_excel_prints_them() {
        let long = |line, scale: f64| dashes(line).iter().map(|dash| (dash * WIDTH * scale).round()).collect::<Vec<_>>();
        assert_eq!(long(L::Dotted, 0.92), [7., 7.]);
        assert_eq!(long(L::Dashed, 0.92), [22., 7.]);
        assert_eq!(long(L::DashDot, 0.92), [66., 22., 22., 22.]);
        assert_eq!(long(L::DashDotDot, 0.644), [46., 15., 15., 15., 15., 15.]);
        assert_eq!(long(L::MediumDashed, 0.644), [46., 15.]);
    }
}
