//! What a conditional format and a sparkline draw in a cell, and the fills that are not one colour.

use crate::fonts::Fonts;
use crate::list::{Color, Item, Rect};
use crate::objects::art;
pub use calc_skin::GradientShape;
use calc_skin::{CellMark, DataBar, FillArt, FillPattern as P, HorizontalAlignment, VerticalAlignment};

// The icons and sparklines are SVG already. The grid's own files draw them, so that paper and screen cannot part.
#[path = "../../../apps/dna-grid/src/cell_icons.rs"]
#[allow(dead_code, reason = "the grid also asks for its data bars, as CSS")]
pub(crate) mod cell_icons;
#[path = "../../../apps/dna-grid/src/sparkline.rs"]
mod sparkline;

/// The drawing in a CSS `url("data:image/svg+xml,…")`, in which only `#`, `<` and `>` are escaped.
fn svg(url: &str) -> Option<String> {
    let text = url.strip_prefix("url(\"data:image/svg+xml,")?.strip_suffix("\")")?;
    Some(text.replace("%23", "#").replace("%3C", "<").replace("%3E", ">"))
}

fn css([red, green, blue]: Color) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// The place of a mark's cell: the cell on the page, the font's size in points, how its text stands, and the size of
/// one of Excel's screen pixels.
pub(crate) struct Spot {
    pub cell: Rect,
    pub points: f64,
    pub horizontal: HorizontalAlignment,
    /// The color of the cell's text.
    pub ink: Color,
    pub vertical: VerticalAlignment,
    pub pixel: f64,
}

/// The bar, icon and sparkline of `mark`, in painting order.
pub(crate) fn paint(mark: &CellMark, spot: &Spot, fonts: &Fonts, color: &dyn Fn(Color) -> Color, out: &mut Vec<Item>) {
    let Spot { cell, points, horizontal, ink, vertical, pixel } = *spot;
    let (width, height) = (f64::from(cell.w), f64::from(cell.h));
    if let Some(line) = &mark.sparkline
        && let Some(svg) = sparkline::image(line, (width, height), pixel, &|rgb| css(color(rgb))).as_deref().and_then(svg)
    {
        out.extend(art(fonts, &svg, cell, None, cell, false));
    }
    if let Some(data) = &mark.bar {
        bar(data, cell, pixel, color, out);
    }
    if let Some(svg) = mark.icon.as_ref().and_then(cell_icons::image).as_deref().and_then(svg) {
        let (x, y, side) = cell_icons::place(points, vertical, height, pixel);
        let place = Rect { x: cell.x + x as f32, y: cell.y + y as f32, w: side as f32, h: side as f32 };
        // Icons keep their colours: black and white is for the ink of the sheet's own cells and drawings.
        out.extend(art(fonts, &svg, place, None, cell, color([255, 0, 0]) != [255, 0, 0]));
    }
    if let Some(svg) = mark.checkbox.map(|ticked| cell_icons::checkbox(ticked, &css(color(ink)))).as_deref().and_then(svg) {
        let (x, y, side) = cell_icons::checkbox_place(points, (horizontal, vertical), (width, height), pixel);
        let place = Rect { x: cell.x + x as f32, y: cell.y + y as f32, w: side as f32, h: side as f32 };
        out.extend(art(fonts, &svg, place, None, cell, false));
    }
}

/// A data bar as Excel prints it: twelve of 600 dots to an inch from the cell's left, top and right, twenty from the
/// bottom (dc_6yw/cf-excel.pdf), which is about two of the screen's pixels.
fn bar(bar: &DataBar, cell: Rect, pixel: f64, color: &dyn Fn(Color) -> Color, out: &mut Vec<Item>) {
    let dot = pixel / 6.25;
    let (inset, below) = ((12. * dot).round().max(1.), (20. * dot).round().max(1.));
    let room = f64::from(cell.w) - 2. * inset;
    let tall = f64::from(cell.h) - inset - below;
    if room < 1. || tall < 1. {
        return;
    }
    let long = (room * f64::from(bar.fraction)).round();
    let axis = bar.axis.map(f64::from);
    let line = axis.filter(|at| *at < 1.).map(|at| (room * at).round());
    let one = pixel.round().max(1.);
    let (from, to) = match (axis, line) {
        (Some(_), line) if bar.negative => {
            let end = line.unwrap_or(room);
            ((end - long).max(0.), end)
        }
        (Some(_), Some(line)) => (line + one, (line + one + long).min(room)),
        _ => (0., long.min(room)),
    };
    let place = |x: f64, w: f64, y: f64, h: f64| {
        let x = if bar.right_to_left { room - x - w } else { x };
        Rect { x: cell.x + (inset + x) as f32, y: cell.y + y as f32, w: w as f32, h: h as f32 }
    };
    if to - from >= 1. {
        let whole = place(from, to - from, inset, tall);
        let mut inner = whole;
        if let Some(border) = bar.border {
            out.push(Item::Fill { rect: whole, color: color(border) });
            let one = one as f32;
            inner = Rect { x: whole.x + one, y: whole.y + one, w: whole.w - 2. * one, h: whole.h - 2. * one };
        }
        if !inner.is_empty() {
            let light = color(bar.rgb.map(|part| part + (f64::from(255 - part) * 0.85).round() as u8));
            out.push(if bar.gradient {
                let degrees = if bar.negative == bar.right_to_left { 0. } else { 180. };
                Item::Blend { rect: inner, shape: GradientShape::Linear { degrees }, stops: vec![(0., color(bar.rgb)), (1., light)] }
            } else {
                Item::Fill { rect: inner, color: color(bar.rgb) }
            });
        }
    }
    if let Some((line, rgb)) = line.zip(bar.axis_rgb) {
        let rect = place(line, one, 0., f64::from(cell.h) - one);
        let phase = rect.y.rem_euclid(4. * pixel as f32);
        out.push(Item::Dashes { rect, down: true, dashes: vec![3. * pixel as f32, pixel as f32], phase, color: color(rgb) });
    }
}

/// A pattern or gradient over `rect`. A pattern runs on from cell to cell, so it counts its dots from the page.
pub(crate) fn fill(art: &FillArt, rect: Rect, pixel: f64, color: &dyn Fn(Color) -> Color) -> Item {
    match art {
        FillArt::Pattern { pattern, ink, paper } => Item::Dots {
            rect, tile: tile(*pattern), dot: pixel.round().max(1.) as f32, origin: (0., 0.),
            ink: color(ink.unwrap_or_default()), paper: paper.map(color),
        },
        FillArt::Gradient { shape, stops } => Item::Blend {
            rect, shape: *shape, stops: stops.iter().map(|&(at, rgb)| (at, color(rgb))).collect(),
        },
    }
}

/// One repeat of a pattern, as `dna-grid`'s borders.rs has them.
fn tile(pattern: P) -> &'static [&'static str] {
    match pattern {
        P::None => &["...."],
        P::Solid => &["#"],
        P::Gray75 => &["###.", ".###", "##.#", "#.##"],
        P::Gray50 => &["#.", ".#"],
        P::Gray25 => &["#...", "..#.", "#...", "..#."],
        P::Gray125 => &["#...", "....", "..#.", "...."],
        P::Gray0625 => &["#.......", "........", "....#...", "........", "#.......", "........", "....#...", "........"],
        P::HorizontalStripe => &["####", "####", "....", "...."],
        P::VerticalStripe => &["##..", "##..", "##..", "##.."],
        P::ReverseDiagonalStripe => &["##..", ".##.", "..##", "#..#"],
        P::DiagonalStripe => &["..##", ".##.", "##..", "#..#"],
        P::DiagonalCrosshatch => &["##..", "##..", "..##", "..##"],
        P::ThickDiagonalCrosshatch => &["####", ".##.", "####", "#..#"],
        P::ThinHorizontalStripe => &["####", "....", "....", "...."],
        P::ThinVerticalStripe => &["..#.", "..#.", "..#.", "..#."],
        P::ThinReverseDiagonalStripe => &["#...", ".#..", "..#.", "...#"],
        P::ThinDiagonalStripe => &["...#", "..#.", ".#..", "#..."],
        P::ThinHorizontalCrosshatch => &["####", "..#.", "..#.", "..#."],
        P::ThinDiagonalCrosshatch => &["#...", ".#.#", "..#.", ".#.#"],
    }
}
