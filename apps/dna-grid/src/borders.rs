//! Cell borders and fills, painted where Excel paints them.
//!
//! A border lies on the grid line between two cells, which is the last pixel of the upper or left one. A medium
//! line also takes the pixel before it, and thick and double lines the pixel after it as well. So a cell paints
//! its share of every line that touches it, the lines that only meet at one of its corners included. Its text
//! does not move. Measured in Excel's pictures at 75, 100 and 150%: widths and dashes do not scale with the zoom.
use calc_skin::grid::{Area, Key};
use calc_skin::{BorderLine, CellBorder, CellFace, FillArt, GradientShape, WorkbookCell};
use crate::cell_icons;
use std::collections::BTreeMap;

/// The line and colour of one stored border.
pub(crate) fn line(border: CellBorder) -> (BorderLine, Option<[u8; 3]>) {
    match border {
        CellBorder::Automatic => (BorderLine::Thin, None),
        CellBorder::Rgb(rgb) => (BorderLine::Thin, Some(rgb)),
        CellBorder::Thick { rgb } => (BorderLine::Thick, rgb),
        CellBorder::Double { rgb } => (BorderLine::Double, rgb),
        CellBorder::Line { line, rgb } => (line, rgb),
    }
}

/// How many pixels the line takes across.
pub(crate) fn width(line: BorderLine) -> u8 {
    use BorderLine as L;
    match line {
        L::None => 0,
        L::Hair | L::Dotted | L::DashDotDot | L::DashDot | L::Dashed | L::Thin => 1,
        L::MediumDashDotDot | L::SlantDashDot | L::MediumDashDot | L::MediumDashed | L::Medium => 2,
        L::Thick | L::Double => 3,
    }
}

/// Drawn and blank pixels in turn, along the line. Empty for an unbroken line.
fn dashes(line: BorderLine) -> &'static [u8] {
    use BorderLine as L;
    match line {
        L::Hair => &[1, 1],
        L::Dotted => &[2, 2],
        L::Dashed => &[3, 1],
        L::MediumDashed => &[9, 3],
        L::DashDot | L::MediumDashDot => &[9, 3, 3, 3],
        L::DashDotDot | L::MediumDashDotDot => &[9, 3, 3, 3, 3, 3],
        L::SlantDashDot => &[11, 1, 5, 1],
        L::None | L::Thin | L::Medium | L::Thick | L::Double => &[],
    }
}

/// The border drawn between two cells that each have one there: the heavier, whichever cell stores it, else the lower
/// or right cell's. Excel draws thin over dashed and hair, dashed over dotted, medium over thin and double over medium.
fn stronger(before: Option<CellBorder>, after: Option<CellBorder>) -> Option<CellBorder> {
    use BorderLine as L;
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
        L::Thick => 12,
        L::Double => 12,
    });
    if weight(before) > weight(after) { before } else { after.or(before) }
}

/// The drawn sheet around one cell.
pub(crate) struct Sheet<'a> {
    pub cells: &'a BTreeMap<Key, &'a WorkbookCell>,
    /// Whether both cells lie in one merged area, whose inside edges are not drawn.
    pub joined: &'a dyn Fn(Key, Key) -> bool,
    /// The width of a column and the height of a row, in screen pixels. Zero for a hidden one.
    pub column: &'a dyn Fn(u32) -> f64,
    pub row: &'a dyn Fn(u32) -> f64,
    /// Where a column and a row start, so dashes and patterns run on from cell to cell. Excel counts them from the
    /// corner of its window, so the headings are part of it.
    pub at: &'a dyn Fn(u32, u32) -> (f64, f64),
    /// Whether the cell is drawn next to the one that asks.
    pub shown: &'a dyn Fn(Key) -> bool,
    pub color: &'a dyn Fn([u8; 3]) -> String,
    /// The zoom, which icons follow.
    pub scale: f64,
    /// The workbook's Normal face, which a cell without its own is drawn in.
    pub normal: Option<&'a CellFace>,
}

/// What a drawn cell paints for borders and fills, as CSS declarations.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Paint {
    /// The cell's own one-pixel edges, which carry the grid line, a thin border, or a fill over the grid line.
    pub end: Option<String>,
    pub bottom: Option<String>,
    /// `background-*` declarations for everything else.
    pub layers: Option<String>,
}

/// A colour of the drawing, by what decides it.
fn of_line(rgb: Option<[u8; 3]>) -> Colour {
    match rgb {
        None => Colour::Ink,
        Some([0, 0, 0]) => Colour::Black,
        Some(rgb) => Colour::Rgb(rgb),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Colour {
    Rgb([u8; 3]),
    /// A border's black, which a dark worksheet shows in the view's text colour.
    Black,
    /// The view's text colour, which an automatic border has.
    Ink,
    GridLine,
    /// The fill of the cell that paints it, or else the view's paper.
    CellFill,
    /// Something else shows here: a layer, or the cell's own fill.
    Clear,
}

/// A box in the drawn cell, in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// What fills the box of a layer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Filling {
    Plain(Colour),
    /// Drawn and blank pixels in turn, `down` the box or along it, `phase` pixels into the first of them.
    Dashes { colour: Colour, down: bool, dashes: &'static [u8], phase: f64 },
    /// From one colour at the left to another at the right.
    Fade { left: [u8; 3], right: [u8; 3] },
    /// An icon, a sparkline or a checkbox, as a CSS image.
    Image(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer {
    rank: u8,
    pub rect: Rect,
    pub filling: Filling,
}

/// What a drawn cell paints for borders and fills, for whichever painter.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Drawn {
    /// The cell's own one-pixel edges, as in [`Paint`]. `None` is the grid line.
    pub end: Option<Colour>,
    pub bottom: Option<Colour>,
    /// Everything else, topmost first.
    pub layers: Vec<Layer>,
}

const NEXT: u32 = 64;

impl Sheet<'_> {
    fn cell(&self, at: Key) -> Option<&WorkbookCell> {
        self.cells.get(&at).copied()
    }

    /// The next column (or row) that is not hidden, after or before `from`.
    fn next(&self, from: u32, back: bool, size: &dyn Fn(u32) -> f64) -> Option<u32> {
        (1..=NEXT).map_while(|step| if back { from.checked_sub(step).filter(|&at| at > 0) } else { Some(from + step) })
            .find(|&at| size(at) > 0.)
    }

    /// The border right of (or below) `at`, and the next drawn cell there.
    fn edge(&self, at: Key, below: bool) -> Option<CellBorder> {
        let after = if below {
            self.next(at.2, false, self.row).map(|row| Key(at.0, at.1, row, at.3))
        } else {
            self.next(at.3, false, self.column).map(|column| Key(at.0, at.1, at.2, column))
        };
        if after.is_some_and(|after| (self.joined)(at, after)) {
            return None;
        }
        let own = self.cell(at).map(|cell| cell.borders);
        let other = after.and_then(|after| self.cell(after)).map(|cell| cell.borders);
        let border = if below {
            stronger(own.and_then(|b| b.bottom), other.and_then(|b| b.top))
        } else {
            stronger(own.and_then(|b| b.right), other.and_then(|b| b.left))
        };
        border.filter(|&border| line(border).0 != BorderLine::None)
    }

    /// Everything `drawn` paints of borders and fills, except a pattern or gradient. `cell` is the cell it shows.
    pub(crate) fn drawn(&self, drawn: Area, cell: Option<&WorkbookCell>) -> Drawn {
        let Area(first, last) = drawn;
        let key = |row, column| Key(first.0, first.1, row, column);
        let rows: Vec<_> = (first.2..=last.2).filter(|&row| (self.row)(row) > 0.).collect();
        let columns: Vec<_> = (first.3..=last.3).filter(|&column| (self.column)(column) > 0.).collect();
        let width_px: f64 = columns.iter().map(|&column| (self.column)(column)).sum();
        let height_px: f64 = rows.iter().map(|&row| (self.row)(row)).sum();
        let origin = (self.at)(first.2, first.3);
        let above = self.next(first.2, true, self.row).filter(|&row| (self.shown)(key(row, first.3)));
        let before = self.next(first.3, true, self.column).filter(|&column| (self.shown)(key(first.2, column)));
        let below = self.next(last.2, false, self.row);
        let after = self.next(last.3, false, self.column);

        let mut layers = Vec::new();
        let mut inside_line = false;
        // A vertical line at the grid line of pixel `x`, along pixels `top` to `bottom`; and the same turned.
        let mut stroke = |border: CellBorder, down: bool, across: f64, from: f64, to: f64, inside: bool| {
            inside_line |= inside;
            let (style, rgb) = line(border);
            let wide = f64::from(width(style));
            // With no drawn cell before this one the line moves inside, where it can be seen.
            let across = across - f64::from(u8::from(wide > 1.)) + if inside { f64::from(u8::from(wide > 1.)) + 1. } else { 0. };
            let solid = dashes(style).is_empty();
            let (from, to) = if solid {
                (from - f64::from(u8::from(wide > 1.)), to + f64::from(u8::from(wide > 2.)))
            } else { (from + 1., to) };
            let color = of_line(rgb);
            let mut push = |rank, offset: f64, wide: f64, from: f64, to: f64, dashes: &'static [u8], shift: f64, colour: Colour| {
                let length = to - from + 1.;
                let rect = if down { Rect { x: across + offset, y: from, w: wide, h: length } }
                    else { Rect { x: from, y: across + offset, w: length, h: wide } };
                if dashes.is_empty() {
                    if let Some(rect) = clip(rect, width_px, height_px) {
                        layers.push(Layer { rank, rect, filling: Filling::Plain(colour) });
                    }
                    return;
                }
                let Some(rect) = clip(rect, width_px, height_px) else { return };
                let period: f64 = dashes.iter().map(|&dash| f64::from(dash)).sum();
                let along = if down { origin.1 + rect.y } else { origin.0 + rect.x };
                let phase = (along + shift).rem_euclid(period);
                layers.push(Layer { rank, rect, filling: Filling::Dashes { colour, down, dashes, phase } });
            };
            match style {
                BorderLine::Double => {
                    push(3, 0., 1., from, to, &[], 0., color);
                    push(3, 2., 1., from, to, &[], 0., color);
                    // The blank middle goes over the lines it crosses, so two double lines join as one.
                    push(4, 1., 1., from + 1., to - 1., &[], 0., Colour::CellFill);
                }
                BorderLine::SlantDashDot => {
                    push(2, 0., 1., from, to, &[11, 1, 5, 1], 0., color);
                    push(2, 1., 1., from, to, &[10, 2, 4, 2], 0., color);
                }
                // Excel's dashed line is a slanting pattern: it starts a pixel later on each next pixel across.
                BorderLine::Dashed => {
                    let shift = across + if down { origin.0 } else { origin.1 };
                    push(1, 0., wide, from, to, dashes(style), shift, color);
                }
                _ => push(width(style), 0., wide, from, to, dashes(style), 0., color),
            }
        };

        let (right, bottom) = (width_px - 1., height_px - 1.);
        // At the end of what is drawn no later cell paints the third pixel, so the line moves inside whole.
        let lift = |border: CellBorder, next: Option<Key>| {
            f64::from(u8::from(width(line(border).0) == 3 && !next.is_some_and(|next| (self.shown)(next))))
        };
        let (next_column, next_row) = (after.map(|column| key(last.2, column)), below.map(|row| key(row, last.3)));
        let mut ends = Vec::new();
        let mut y = 0.;
        for &row in &rows {
            let height = (self.row)(row);
            let border = columns.last().and_then(|&column| self.edge(key(row, column), false));
            ends.push(border);
            if let Some(border) = border {
                stroke(border, true, right - lift(border, next_column), y - 1., y + height - 1., false);
            }
            let start = match before {
                Some(column) => self.edge(key(row, column), false),
                None => self.cell(key(row, first.3)).and_then(|cell| cell.borders.left),
            };
            if let Some(border) = start.filter(|&border| before.is_none() || width(line(border).0) == 3) {
                stroke(border, true, -1., y - 1., y + height - 1., before.is_none());
            }
            y += height;
        }
        let mut bottoms = Vec::new();
        let mut x = 0.;
        for &column in &columns {
            let width_here = (self.column)(column);
            let border = rows.last().and_then(|&row| self.edge(key(row, column), true));
            bottoms.push(border);
            if let Some(border) = border {
                stroke(border, false, bottom - lift(border, next_row), x - 1., x + width_here - 1., false);
            }
            let start = match above {
                Some(row) => self.edge(key(row, column), true),
                None => self.cell(key(first.2, column)).and_then(|cell| cell.borders.top),
            };
            if let Some(border) = start.filter(|&border| above.is_none() || width(line(border).0) == 3) {
                stroke(border, false, -1., x - 1., x + width_here - 1., above.is_none());
            }
            x += width_here;
        }
        // The lines that end at this cell's corners reach into it by their own width.
        let wide = |border: Option<CellBorder>| border.filter(|&border| width(line(border).0) > 1 && dashes(line(border).0).is_empty());
        let last_row = rows.last().copied();
        let last_column = columns.last().copied();
        for (row, at_top) in [(above, true), (below, false)] {
            let Some(row) = row else { continue };
            let (from, to) = if at_top { (-(self.row)(row) - 1., -1.) } else { (bottom, bottom + (self.row)(row)) };
            for (column, x) in [(before, -1.), (last_column, right)] {
                if let Some(border) = column.and_then(|column| wide(self.edge(key(row, column), false))) {
                    let x = if x < 0. { x } else { x - lift(border, next_column) };
                    stroke(border, true, x, from, to, false);
                }
            }
        }
        for (column, at_start) in [(before, true), (after, false)] {
            let Some(column) = column else { continue };
            let (from, to) = if at_start { (-(self.column)(column) - 1., -1.) } else { (right, right + (self.column)(column)) };
            for (row, y) in [(above, -1.), (last_row, bottom)] {
                if let Some(border) = row.and_then(|row| wide(self.edge(key(row, column), true))) {
                    let y = if y < 0. { y } else { y - lift(border, next_row) };
                    stroke(border, false, y, from, to, false);
                }
            }
        }

        // One thin line along a whole side, with nothing else in the cell, is the cell's own edge.
        let plain = |side: &[Option<CellBorder>]| {
            let one = *side.first()?;
            (side.iter().all(|&border| border == one) && one.is_some_and(|border| line(border).0 == BorderLine::Thin)).then_some(one?)
        };
        let mut paint = Drawn::default();
        let thin = |border: CellBorder| of_line(line(border).1);
        let only_thin = |side: &[Option<CellBorder>]| side.iter().all(Option::is_none) || plain(side).is_some();
        let edges_only = layers.iter().all(|layer| layer.rank == 1) && only_thin(&ends) && only_thin(&bottoms)
            && !inside_line;
        if edges_only {
            layers.clear();
            paint.end = plain(&ends).map(thin);
            paint.bottom = plain(&bottoms).map(thin);
        } else {
            let touches = |vertical: bool| layers.iter().any(|layer| if vertical {
                layer.rect.x + layer.rect.w >= width_px
            } else { layer.rect.y + layer.rect.h >= height_px });
            let (at_end, at_bottom) = (touches(true), touches(false));
            // The grid line goes under the borders that cross it.
            if at_end {
                paint.end = Some(Colour::Clear);
                if ends.iter().any(Option::is_none) {
                    layers.push(Layer { rank: 0, rect: Rect { x: right, y: 0., w: 1., h: height_px },
                        filling: Filling::Plain(Colour::GridLine) });
                }
            }
            if at_bottom {
                paint.bottom = Some(Colour::Clear);
                if bottoms.iter().any(Option::is_none) {
                    layers.push(Layer { rank: 0, rect: Rect { x: 0., y: bottom, w: width_px, h: 1. },
                        filling: Filling::Plain(Colour::GridLine) });
                }
            }
        }
        if let Some(mark) = cell.and_then(|cell| cell.mark.as_deref()) {
            let size = (width_px, height_px);
            let bar = mark
                .bar
                .as_ref()
                .map(|bar| cell_icons::bar(bar, size));
            for ((x, y, w, h), paint) in bar.into_iter().flatten() {
                layers.push(Layer {
                    rank: 0,
                    rect: Rect { x, y, w, h },
                    filling: match paint {
                        cell_icons::Paint::Plain(rgb) => Filling::Plain(Colour::Rgb(rgb)),
                        cell_icons::Paint::Fade(left, right) => Filling::Fade { left, right },
                        cell_icons::Paint::Axis(rgb) => {
                            Filling::Dashes { colour: Colour::Rgb(rgb), down: true, dashes: &[2, 1, 1, 0], phase: 0. }
                        }
                    },
                });
            }
            if let Some(paint) = mark.sparkline.as_deref()
                .and_then(|line| crate::sparkline::image(line, size, self.scale, self.color))
            {
                layers.push(Layer { rank: 0, rect: Rect { x: 0., y: 0., w: width_px, h: height_px }, filling: Filling::Image(paint) });
            }
            if let Some((icon, cell)) = mark.icon.as_ref().and_then(cell_icons::image).zip(cell) {
                let (x, y, side) = cell_icons::place(
                    crate::alignment::points(cell, self.normal),
                    cell.alignment.vertical,
                    height_px,
                    self.scale,
                );
                layers.push(Layer {
                    rank: 1,
                    rect: Rect {
                        x,
                        y,
                        w: side,
                        h: side,
                    },
                    filling: Filling::Image(icon),
                });
            }
        }
        if let Some((cell, ticked)) = cell.and_then(|cell| Some((cell, cell.mark.as_ref()?.checkbox?))) {
            let (x, y, side) = crate::checkboxes::place(cell, (width_px, height_px), self.normal, self.scale);
            let ink = (self.color)(cell.font_color.unwrap_or_default());
            layers.push(Layer { rank: 1, rect: Rect { x, y, w: side, h: side }, filling: Filling::Image(cell_icons::checkbox(ticked, &ink)) });
        }
        if let Some((cell, collapsed)) = cell.and_then(|cell| Some((cell, super::pivot_detail::collapsed(cell)?))) {
            let (x, y, side) = super::pivot_detail::button_place(cell, height_px, self.scale);
            layers.push(Layer { rank: 1, rect: Rect { x, y, w: side, h: side }, filling: Filling::Image(cell_icons::expander(collapsed)) });
        }
        // A fill covers the grid lines on all four sides of its cell.
        let filled = |cell: Option<&WorkbookCell>| cell.and_then(WorkbookCell::display_fill).map(Colour::Rgb);
        let own = art(cell).is_some() || filled(cell).is_some();
        let cover = |edge: &mut Option<Colour>, next: Option<Key>, layers: &mut Vec<Layer>, line: &str| {
            let color = if own { Some(Colour::Clear) } else {
                next.filter(|&next| !(self.joined)(first, next)).and_then(|next| filled(self.cell(next)))
            };
            let Some(color) = color else { return };
            if edge.is_none() {
                *edge = Some(color);
            } else if let Some(layer) = layers.iter_mut().find(|layer| layer.filling == Filling::Plain(Colour::GridLine)
                && if line == "end" { layer.rect.w == 1. } else { layer.rect.h == 1. })
            {
                layer.filling = Filling::Plain(color);
            }
        };
        cover(&mut paint.end, after.map(|column| key(first.2, column)), &mut layers, "end");
        cover(&mut paint.bottom, below.map(|row| key(row, first.3)), &mut layers, "bottom");

        layers.sort_by_key(|layer| std::cmp::Reverse(layer.rank));
        paint.layers = layers;
        paint
    }

    /// [`Self::drawn`] and the cell's pattern or gradient, for the page's stylesheet.
    pub(crate) fn paint(&self, area: Area, cell: Option<&WorkbookCell>) -> Paint {
        let Drawn { end, bottom, layers } = self.drawn(area, cell);
        let Area(first, last) = area;
        let sum = |bands: std::ops::RangeInclusive<u32>, size: &dyn Fn(u32) -> f64| bands.map(size).filter(|size| *size > 0.).sum::<f64>();
        let (width_px, height_px) = (sum(first.3..=last.3, self.column), sum(first.2..=last.2, self.row));
        let color = |colour| match colour {
            Colour::Rgb(rgb) => (self.color)(rgb),
            Colour::Black => crate::ink::BLACK_LINE.to_owned(),
            Colour::Ink => "var(--dna-ink)".to_owned(),
            Colour::GridLine => "var(--dna-grid-line)".to_owned(),
            Colour::CellFill => "var(--dna-sheet-cell-fill,var(--dna-paper))".to_owned(),
            Colour::Clear => "transparent".to_owned(),
        };
        let mut paint = Paint { end: end.map(color), bottom: bottom.map(color), layers: None };
        let mut css = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for layer in &layers {
            css[0].push(image(&layer.filling, &color));
            css[1].push(position(layer.rect, width_px, height_px));
            css[2].push(size(layer.rect, width_px, height_px));
            css[3].push("no-repeat".to_owned());
        }
        if let Some(art) = art(cell) {
            let (image, position, size) = fill(art, (self.at)(first.2, first.3), self.color);
            css[0].push(image);
            css[1].push(position);
            css[2].push(size);
            css[3].push("repeat".to_owned());
        }
        if !css[0].is_empty() {
            paint.layers = Some(format!(
                "background-image:{}!important;background-position:{}!important;background-size:{}!important;\
                 background-repeat:{}!important;background-origin:border-box!important;",
                css[0].join(","), css[1].join(","), css[2].join(","), css[3].join(",")));
        }
        paint
    }
}

/// The pattern or gradient that fills the cell.
pub(crate) fn art(cell: Option<&WorkbookCell>) -> Option<&FillArt> {
    cell.filter(|cell| cell.conditional_fill.is_none())?.fill_art.as_deref()
}

/// A layer's filling as a CSS image.
fn image(filling: &Filling, color: &dyn Fn(Colour) -> String) -> String {
    match filling {
        Filling::Plain(colour) => format!("linear-gradient({} 0 0)", color(*colour)),
        Filling::Dashes { colour, down, dashes, phase } => {
            let mut at = -phase;
            let color = color(*colour);
            let mut stops = Vec::new();
            for (index, &dash) in dashes.iter().enumerate() {
                let ink = if index % 2 == 0 { color.as_str() } else { "transparent" };
                stops.push(format!("{ink} {}px {}px", at, at + f64::from(dash)));
                at += f64::from(dash);
            }
            format!("repeating-linear-gradient({},{})", if *down { "180deg" } else { "90deg" }, stops.join(","))
        }
        Filling::Fade { left, right } => format!("linear-gradient(90deg,{},{})", color(Colour::Rgb(*left)), color(Colour::Rgb(*right))),
        Filling::Image(image) => image.clone(),
    }
}

fn clip(rect: Rect, width: f64, height: f64) -> Option<Rect> {
    let (x, y) = (rect.x.max(0.), rect.y.max(0.));
    let (right, bottom) = ((rect.x + rect.w).min(width), (rect.y + rect.h).min(height));
    (right > x && bottom > y).then_some(Rect { x, y, w: right - x, h: bottom - y })
}

// A line at the far side is placed from that side, so it stays on the grid line where the size is not whole.
fn position(rect: Rect, width: f64, height: f64) -> String {
    let place = |at: f64, size: f64, whole: f64, start: &str, end: &str| {
        if at > 0. && whole - (at + size) < 3. { format!("{end} {}px", round(whole - at - size)) } else { format!("{start} {}px", round(at)) }
    };
    format!("{} {}", place(rect.x, rect.w, width, "left", "right"), place(rect.y, rect.h, height, "top", "bottom"))
}

fn size(rect: Rect, width: f64, height: f64) -> String {
    let side = |size: f64, whole: f64| if size >= whole { "100%".to_owned() } else { format!("{}px", round(size)) };
    format!("{} {}", side(rect.w, width), side(rect.h, height))
}

fn round(px: f64) -> f64 {
    (px * 1000.).round() / 1000.
}

/// A pattern or gradient fill as a background image, its position and its size.
fn fill(art: &FillArt, origin: (f64, f64), color: &dyn Fn([u8; 3]) -> String) -> (String, String, String) {
    match art {
        FillArt::Pattern { pattern, ink, paper } => {
            let tile = tile(*pattern);
            let size = tile.len();
            let mut path = String::new();
            for (y, row) in tile.iter().enumerate() {
                for (x, _) in row.bytes().enumerate().filter(|&(_, dot)| dot == b'#') {
                    path.push_str(&format!("M{x} {y}h1v1h-1z"));
                }
            }
            let ink = ink.map_or_else(|| "rgb(0,0,0)".to_owned(), color);
            let paper = paper.map_or_else(|| "none".to_owned(), color);
            // Only digits, letters and the characters below: no text from the file goes into the address.
            let image = format!(
                "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' \
                 shape-rendering='crispEdges'%3E%3Cpath fill='{paper}' d='M0 0h{size}v{size}h-{size}z'/%3E\
                 %3Cpath fill='{ink}' d='{path}'/%3E%3C/svg%3E\")").replace('#', "%23");
            let back = |at: f64| -(at.rem_euclid(size as f64).round());
            (image, format!("left {}px top {}px", back(origin.0), back(origin.1)), format!("{size}px {size}px"))
        }
        FillArt::Gradient { shape, stops } => {
            let stops = |scale: f64| stops.iter()
                .map(|&(at, rgb)| format!("{} {}%", color(rgb), round(f64::from(at) * scale)))
                .collect::<Vec<_>>().join(",");
            let image = match *shape {
                // The workbook's angle turns clockwise from left-to-right; CSS counts from bottom-to-top.
                GradientShape::Linear { degrees } => format!("linear-gradient({}deg,{})", round(f64::from(degrees) + 90.), stops(100.)),
                // Excel draws rectangles around the focus; an ellipse to the farthest corner is the nearest one image.
                GradientShape::Path { left, top } => format!(
                    "radial-gradient(farthest-corner at {}% {}%,{})", round(f64::from(left) * 100.), round(f64::from(top) * 100.), stops(100.)),
            };
            (image, "left 0px top 0px".into(), "100% 100%".into())
        }
    }
}

/// One repeat of a pattern, a `#` for each pixel of the pattern colour. The light grid is measured from Excel's
/// picture; the others are Excel's patterns as the Fill tab names them and still wait for a picture.
pub(crate) fn tile(pattern: calc_skin::FillPattern) -> &'static [&'static str] {
    use calc_skin::FillPattern as P;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alignment::tests::blank;
    use calc_skin::CellBorders;

    const BLUE: [u8; 3] = [23, 78, 151];

    fn key(row: u32, column: u32) -> Key {
        Key(1, 0, row, column)
    }

    fn boxed(row: u32, column: u32, line: BorderLine) -> WorkbookCell {
        let edge = Some(CellBorder::Line { line, rgb: Some(BLUE) });
        WorkbookCell { borders: CellBorders { top: edge, right: edge, bottom: edge, left: edge }, ..blank(key(row, column)) }
    }

    /// What the cell at `at` paints, on a sheet of 10 by 8 pixel cells with nothing hidden.
    fn paint(cells: &[WorkbookCell], at: Key, joined: &dyn Fn(Key, Key) -> bool, area: Option<Area>) -> Paint {
        let cells: BTreeMap<_, _> = cells.iter().map(|cell| (cell.at, cell)).collect();
        Sheet {
            cells: &cells,
            joined,
            column: &|_| 10.,
            row: &|_| 8.,
            at: &|row, column| (f64::from(column - 1) * 10., f64::from(row - 1) * 8.),
            shown: &|_| true,
            color: &|rgb| format!("{rgb:?}"),
            scale: 1.,
            normal: None,
        }
        .paint(area.unwrap_or(Area(at, at)), cells.get(&at).copied())
    }

    fn apart(_: Key, _: Key) -> bool {
        false
    }

    /// The boxes a paint fills: position and size, topmost first.
    fn boxes(paint: &Paint) -> Vec<String> {
        let css = paint.layers.clone().unwrap_or_default();
        let list = |name: &str| css.split_once(name).map_or("", |(_, rest)| rest.split_once('!').unwrap().0).split(',').map(str::to_owned).collect::<Vec<_>>();
        list("background-position:").into_iter().zip(list("background-size:")).map(|(at, size)| format!("{at} / {size}")).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_thin_border_is_the_one_pixel_edge_of_the_cells_before_and_inside_it() {
        let cells = [boxed(3, 3, BorderLine::Thin)];
        let edge = Some("[23, 78, 151]".to_owned());
        assert_eq!(paint(&cells, key(3, 3), &apart, None), Paint { end: edge.clone(), bottom: edge.clone(), layers: None });
        assert_eq!(paint(&cells, key(2, 3), &apart, None), Paint { bottom: edge.clone(), ..Paint::default() });
        assert_eq!(paint(&cells, key(3, 2), &apart, None), Paint { end: edge, ..Paint::default() });
        assert_eq!(paint(&cells, key(4, 3), &apart, None), Paint::default());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_thick_box_takes_the_pixels_on_both_sides_and_its_square_corners() {
        let cells = [boxed(3, 3, BorderLine::Thick)];
        let inside = boxes(&paint(&cells, key(3, 3), &apart, None));
        for line in ["right 0px top 0px / 2px 100%", "left 0px top 0px / 1px 100%", "left 0px bottom 0px / 100% 2px", "left 0px top 0px / 100% 1px"] {
            assert!(inside.contains(&line.to_owned()), "{line} in {inside:?}");
        }
        // The cells that only meet a corner paint their part of it.
        assert!(boxes(&paint(&cells, key(2, 2), &apart, None)).contains(&"right 0px bottom 0px / 2px 2px".to_owned()));
        assert!(boxes(&paint(&cells, key(4, 4), &apart, None)).contains(&"left 0px top 0px / 1px 1px".to_owned()));
        assert_eq!(paint(&cells, key(3, 5), &apart, None), Paint::default());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_heavier_of_two_borders_is_drawn_whichever_cell_stores_it() {
        let shown = |left, right| stronger(Some(CellBorder::Line { line: left, rgb: None }), Some(CellBorder::Line { line: right, rgb: None }))
            .map(|border| line(border).0);
        assert_eq!(shown(BorderLine::Thick, BorderLine::Dotted), Some(BorderLine::Thick));
        assert_eq!(shown(BorderLine::Medium, BorderLine::Thick), Some(BorderLine::Thick));
        assert_eq!(shown(BorderLine::Hair, BorderLine::DashDot), Some(BorderLine::DashDot));
        assert_eq!(shown(BorderLine::SlantDashDot, BorderLine::Thin), Some(BorderLine::SlantDashDot));
        // The pairs in Excel's picture (16.0.20625, dc-a5pyx).
        for (heavy, light) in [(BorderLine::Thin, BorderLine::Dashed), (BorderLine::Thin, BorderLine::Hair),
            (BorderLine::Dashed, BorderLine::Dotted), (BorderLine::Medium, BorderLine::Thin), (BorderLine::Double, BorderLine::Medium)] {
            assert_eq!((shown(heavy, light), shown(light, heavy)), (Some(heavy), Some(heavy)));
        }
        assert_eq!(stronger(Some(CellBorder::Automatic), None), Some(CellBorder::Automatic));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dashes_run_on_from_cell_to_cell_and_a_merged_area_has_no_inside_lines() {
        let cells = [boxed(3, 3, BorderLine::DashDot)];
        let css = paint(&cells, key(3, 3), &apart, None).layers.unwrap();
        // The line under row 3 starts at pixel 20 of the sheet, two into the second repeat of 18.
        assert!(css.contains("repeating-linear-gradient(90deg,[23, 78, 151] -2px 7px,transparent 7px 10px,[23, 78, 151] 10px 13px,transparent 13px 16px)"), "{css}");

        let merge = Area(key(3, 3), key(4, 4));
        let inside = |a: Key, b: Key| [a, b].iter().all(|at| (3..=4).contains(&at.2) && (3..=4).contains(&at.3));
        let cells = [boxed(3, 3, BorderLine::Thin), boxed(4, 3, BorderLine::Thin), boxed(3, 4, BorderLine::Thin), boxed(4, 4, BorderLine::Thin)];
        let whole = paint(&cells, key(3, 3), &inside, Some(merge));
        assert_eq!((whole.end.is_some(), whole.bottom.is_some(), whole.layers), (true, true, None));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_fill_covers_the_grid_lines_around_it_and_a_pattern_is_drawn_in_pixels() {
        let filled = WorkbookCell { solid_fill: Some(BLUE), ..blank(key(3, 3)) };
        let color = Some("[23, 78, 151]".to_owned());
        let cells = [filled];
        assert_eq!(paint(&cells, key(3, 3), &apart, None).end, Some("transparent".into()));
        assert_eq!(paint(&cells, key(3, 2), &apart, None).end, color);
        assert_eq!(paint(&cells, key(2, 3), &apart, None).bottom, color);
        assert_eq!(paint(&cells, key(2, 2), &apart, None), Paint::default());

        for pattern in calc_skin::FillPattern::ALL {
            let tile = tile(pattern);
            assert!(tile.iter().all(|row| tile.len() == 1 || pattern == calc_skin::FillPattern::None || row.len() == tile.len()), "{pattern:?} is not square");
        }
        let art = Some(Box::new(FillArt::Pattern { pattern: calc_skin::FillPattern::ThinHorizontalCrosshatch, ink: Some(BLUE), paper: None }));
        let css = paint(&[WorkbookCell { fill_art: art, ..blank(key(3, 3)) }], key(3, 3), &apart, None).layers.unwrap();
        assert!(css.contains("d='M0 0h1v1h-1z") && css.contains("background-repeat:repeat!important") && css.contains("background-size:4px 4px"), "{css}");
    }
}
