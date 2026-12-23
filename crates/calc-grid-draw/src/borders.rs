//! Cell borders, by the rules of `dna-grid`'s borders.rs: a line lies on the grid line between two cells, which is the
//! last pixel of the upper or left one. A medium line also takes the pixel before it, a thick or double one the pixel
//! after it as well. Here a line is drawn whole, not each cell's share of it.

use crate::list::{Color, Item, Rect};
use calc_skin::{BorderLine as L, CellBorder};

/// The line and colour of one stored border.
fn line(border: CellBorder) -> (L, Option<Color>) {
    match border {
        CellBorder::Automatic => (L::Thin, None),
        CellBorder::Rgb(rgb) => (L::Thin, Some(rgb)),
        CellBorder::Thick { rgb } => (L::Thick, rgb),
        CellBorder::Double { rgb } => (L::Double, rgb),
        CellBorder::Line { line, rgb } => (line, rgb),
    }
}

fn width(line: L) -> f64 {
    match line {
        L::None => 0.,
        L::Hair | L::Dotted | L::DashDotDot | L::DashDot | L::Dashed | L::Thin => 1.,
        L::MediumDashDotDot | L::SlantDashDot | L::MediumDashDot | L::MediumDashed | L::Medium => 2.,
        L::Thick | L::Double => 3.,
    }
}

/// Drawn and blank pixels in turn. Empty for an unbroken line.
fn dashes(line: L) -> &'static [f32] {
    match line {
        L::Hair => &[1., 1.],
        L::Dotted => &[2., 2.],
        L::Dashed => &[3., 1.],
        L::MediumDashed => &[9., 3.],
        L::DashDot | L::MediumDashDot => &[9., 3., 3., 3.],
        L::DashDotDot | L::MediumDashDotDot => &[9., 3., 3., 3., 3., 3.],
        L::SlantDashDot => &[11., 1., 5., 1.],
        L::None | L::Thin | L::Medium | L::Thick | L::Double => &[],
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

/// The strokes as items, the heavier over the lighter. `pixel` is the size of one of Excel's screen pixels, `color`
/// what a stored colour prints as.
pub(crate) fn paint(mut strokes: Vec<Stroke>, pixel: f64, color: &dyn Fn(Color) -> Color, out: &mut Vec<Item>) {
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
    for stroke in joined {
        let (style, rgb) = line(stroke.border);
        let ink = color(rgb.unwrap_or_default());
        let one = pixel.round().max(1.);
        let wide = width(style);
        let (medium, thick) = (f64::from(u8::from(wide > 1.)), f64::from(u8::from(wide > 2.)));
        let first = stroke.at - one * (1. + medium);
        let pattern = dashes(style);
        // The end of an unbroken heavy line fills the corner with the line it meets.
        let (from, to) = if pattern.is_empty() { (stroke.from - one * (1. + medium), stroke.to + one * thick) } else { (stroke.from, stroke.to) };
        let rect = |offset: f64, wide: f64, from: f64, to: f64| if stroke.down {
            Rect::between(first + offset * one, from, first + (offset + wide) * one, to)
        } else {
            Rect::between(from, first + offset * one, to, first + (offset + wide) * one)
        };
        let mut push = |rank: u8, rect: Rect, pattern: &[f32], shift: f32, color: Color| {
            let pattern: Vec<_> = pattern.iter().map(|dash| (dash * pixel as f32).max(1.)).collect();
            let period: f32 = pattern.iter().sum();
            ranked.push((rank, if pattern.is_empty() { Item::Fill { rect, color } } else {
                let phase = (if stroke.down { rect.y } else { rect.x } + shift).rem_euclid(period);
                Item::Dashes { rect, down: stroke.down, dashes: pattern, phase, color }
            }));
        };
        match style {
            L::Double => {
                push(3, rect(0., 1., from, to), &[], 0., ink);
                push(3, rect(2., 1., from, to), &[], 0., ink);
                // The blank middle goes over the lines it crosses, so two double lines join as one.
                push(4, rect(1., 1., from + one, to - one), &[], 0., stroke.paper);
            }
            L::SlantDashDot => {
                push(2, rect(0., 1., from, to), pattern, 0., ink);
                push(2, rect(1., 1., from, to), &[10., 2., 4., 2.], 0., ink);
            }
            // Excel's dashed line is a slanting pattern: it starts a pixel later on each next pixel across.
            L::Dashed => push(1, rect(0., wide, from, to), pattern, first as f32, ink),
            _ => push(wide as u8, rect(0., wide, from, to), pattern, 0., ink),
        }
    }
    ranked.sort_by_key(|&(rank, _)| rank);
    out.extend(ranked.into_iter().map(|(_, item)| item));
}
