//! The cells of one printed region: fills, grid lines, borders, marks and text.
//!
//! Everything is measured in Excel's own printed sizes. `bands` holds the rows and columns in 600ths of an inch at the
//! sheet's print scale, as Excel's PDFs have them (calc-host's printing/mod.rs); the insets and the baseline are read
//! from the text positions of dc_6yw/cf-excel.pdf (16.0.20625, Aptos Narrow 11).

use crate::borders::{self, Stroke};
use crate::fonts::{Line, Style};
use crate::list::{Color, Face, Item, Matrix, Rect};
use crate::marks;
use crate::page::Paper;
use crate::text::{self, Look, Place};
use calc_skin::grid::{Area, Key};
use calc_skin::metrics::GridMetrics;
use calc_skin::print::PrintRegion;
use calc_skin::{CellAlignment, CellFace, HorizontalAlignment as H, RawValue, VerticalAlignment as V, WorkbookCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const MAX_COLUMNS: u32 = 16_384;
const MAX_ROWS: u32 = 1_048_576;
const PAPER: Color = [255; 3];
/// Excel takes an italic line for wider than its letters by this much of an em, for the lean of the last one: 12, 17,
/// 21 and 30 of 600 dots to an inch for fonts 59, 85, 107 and 153 of them high, bold or not.
const LEAN: f64 = 0.197;
/// Excel's step of indent in screen pixels.
const INDENT: f64 = 9.;

/// What every part of a region is drawn with.
pub(crate) struct Region<'a> {
    pub paper: &'a Paper<'a>,
    pub cells: &'a BTreeMap<Key, &'a WorkbookCell>,
    /// The sheet in screen pixels, in which the plan and the objects count.
    pub layout: &'a GridMetrics,
    pub region: &'a PrintRegion,
    /// The region's upper left corner on the page, in 600ths of an inch.
    pub origin: (f64, f64),
}

/// A merged area as this region shows it.
#[derive(Clone, Copy)]
struct Merge {
    area: Area,
    first: (u32, u32),
    last: (u32, u32),
}

/// A box in device pixels: left, top, right, bottom.
#[derive(Clone, Copy)]
struct Space {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Space {
    fn rect(self) -> Rect {
        Rect::between(self.x0, self.y0, self.x1, self.y1)
    }
}

/// Where a cell's text goes.
struct Room {
    /// The cell, or the whole merged area.
    cell: Space,
    /// What of it this region shows.
    shown: Space,
    merged: bool,
}

pub(crate) fn horizontal(cell: &WorkbookCell) -> H {
    match (cell.alignment.horizontal, &cell.shown.value) {
        (H::General, RawValue::Number { .. }) => H::Right,
        (H::General, RawValue::Logical(_) | RawValue::Error(_)) => H::Center,
        (H::General, _) => H::Left,
        (format, _) => format,
    }
}

fn empty(cell: &WorkbookCell) -> bool {
    cell.input.is_empty() && matches!(cell.shown.value, RawValue::Blank)
}

impl Region<'_> {
    fn unit(&self) -> f64 {
        self.paper.dpi / crate::PRINTER_DPI
    }

    /// The left edge of a column and the top of a row on the page. They may lie outside the region.
    pub fn x(&self, column: u32) -> f64 {
        let bands = self.paper.bands;
        ((self.origin.0 + bands.col_start(column) - bands.col_start(self.region.area.0.3)) * self.unit()).round()
    }

    pub fn y(&self, row: u32) -> f64 {
        let bands = self.paper.bands;
        ((self.origin.1 + bands.row_start(row) - bands.row_start(self.region.area.0.2)) * self.unit()).round()
    }

    /// A place on the sheet in screen pixels, on the page.
    pub fn point(&self, x: f64, y: f64) -> (f64, f64) {
        // As far into its printed row or column as into the one on the screen.
        let along = |into: f64, size: f64, from: f64, to: f64| if size > 0. { from + (to - from) * into / size } else { from };
        let column = self.layout.col_at(x.max(0.), MAX_COLUMNS);
        let row = self.layout.row_at(y.max(0.), MAX_ROWS);
        (
            along(x - self.layout.col_start(column), self.layout.width(column), self.x(column), self.x(column + 1)),
            along(y - self.layout.row_start(row), self.layout.height(row), self.y(row), self.y(row + 1)),
        )
    }

    pub fn whole(&self) -> Rect {
        let Area(first, last) = self.region.area;
        Rect::between(self.x(first.3), self.y(first.2), self.x(last.3 + 1), self.y(last.2 + 1))
    }

    /// One of Excel's screen pixels at the print scale, in device pixels.
    pub fn pixel(&self) -> f64 {
        self.paper.print.plan.scale * self.paper.dpi / 96.
    }

    fn face<'a>(&'a self, cell: &'a WorkbookCell) -> &'a CellFace {
        cell.face.as_deref().unwrap_or(self.paper.normal())
    }

    fn style<'a>(&'a self, cell: &'a WorkbookCell) -> Style<'a> {
        let face = self.face(cell);
        Style { face, size: self.paper.em(face.size, true), bold: cell.font_effects.bold, italic: cell.font_effects.italic }
    }

    pub fn draw(&self, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
        let print = self.paper.print;
        let Area(first, last) = self.region.area;
        let key = |row, column| Key(first.0, first.1, row, column);
        let rows: Vec<_> = (first.2..=last.2).filter(|&row| self.y(row + 1) > self.y(row)).collect();
        let columns: Vec<_> = (first.3..=last.3).filter(|&column| self.x(column + 1) > self.x(column)).collect();
        let mut merges: BTreeMap<(u32, u32), Merge> = BTreeMap::new();
        for &area in print.geometry.merges.iter().filter(|area| area.0.2 <= last.2 && area.1.2 >= first.2 && area.0.3 <= last.3 && area.1.3 >= first.3) {
            let inside = |shown: &[u32], from: u32, to: u32| shown.iter().copied().filter(|at| (from..=to).contains(at)).collect::<Vec<_>>();
            let (down, across) = (inside(&rows, area.0.2, area.1.2), inside(&columns, area.0.3, area.1.3));
            let (Some(&top), Some(&bottom), Some(&start), Some(&end)) = (down.first(), down.last(), across.first(), across.last()) else { continue };
            for &row in &down {
                for &column in &across {
                    merges.insert((row, column), Merge { area, first: (top, start), last: (bottom, end) });
                }
            }
        }
        let joined = |a: (u32, u32), b: (u32, u32)| merges.get(&a).zip(merges.get(&b)).is_some_and(|(a, b)| a.area == b.area);
        let cell = |at: (u32, u32)| self.cells.get(&key(at.0, at.1)).copied();
        // A merged area is drawn as its upper left cell, except for its borders, which stay on their own cells.
        let shown = |at: (u32, u32)| match merges.get(&at) {
            Some(merge) => self.cells.get(&merge.area.0).copied(),
            None => cell(at),
        };
        let color = |rgb| self.paper.color(rgb);
        let pixel = self.pixel();
        let unit = self.unit();

        // The fills. Excel's reach one device pixel over the next cell, which closes the seam between two of them.
        let seam = unit.round();
        let filled = |at: (u32, u32)| shown(at).is_some_and(|cell| cell.display_fill().is_some() || cell.fill_art.is_some());
        let mut strips: Vec<(Rect, Color)> = Vec::new();
        for &row in &rows {
            for &column in &columns {
                let Some(cell) = shown((row, column)) else { continue };
                let rect = Rect::between(self.x(column), self.y(row), self.x(column + 1) + seam, self.y(row + 1) + seam);
                if let Some(art) = cell.fill_art.as_deref().filter(|_| cell.conditional_fill.is_none()) {
                    let rect = match merges.get(&(row, column)) {
                        Some(merge) if merge.first == (row, column) =>
                            Rect::between(self.x(merge.first.1), self.y(merge.first.0), self.x(merge.last.1 + 1) + seam, self.y(merge.last.0 + 1) + seam),
                        Some(_) => continue,
                        None => rect,
                    };
                    out.push(marks::fill(art, rect, pixel, &color));
                } else if let Some(rgb) = cell.display_fill() {
                    let rgb = color(rgb);
                    match strips.last_mut() {
                        Some((strip, last)) if *last == rgb && strip.y == rect.y && strip.right() == rect.x + seam as f32 => strip.w = rect.right() - strip.x,
                        _ => strips.push((rect, rgb)),
                    }
                }
            }
        }
        out.extend(strips.into_iter().map(|(rect, color)| Item::Fill { rect, color }));

        // The text comes first, because no grid line shows under text that runs over the next cells.
        let mut texts = Vec::new();
        let mut crossed: BTreeSet<(u32, u32)> = BTreeSet::new();
        for &row in &rows {
            self.from_before(row, &columns, &merges, faces, &mut texts, &mut crossed);
            for (index, &column) in columns.iter().enumerate() {
                let at = (row, column);
                match merges.get(&at) {
                    Some(merge) if merge.first == at => self.merged(merge, faces, &mut texts),
                    Some(_) => {}
                    None => {
                        let Some(cell) = cell(at) else { continue };
                        let space = Space { x0: self.x(column), y0: self.y(row), x1: self.x(column + 1), y1: self.y(row + 1) };
                        let room = Room { cell: space, shown: space, merged: false };
                        let free = |beside: &mut dyn Iterator<Item = u32>| beside
                            .take_while(|&next| !merges.contains_key(&(row, next)) && self.cells.get(&key(row, next)).is_none_or(|cell| empty(cell)))
                            .collect::<Vec<_>>();
                        let right = free(&mut columns[index + 1..].iter().copied());
                        let left = free(&mut columns[..index].iter().rev().copied());
                        self.text(cell, &room, (&left, &right), faces, &mut texts, &mut crossed);
                    }
                }
            }
        }

        if print.settings.print_gridlines() {
            self.grid(&rows, &columns, &joined, &filled, &crossed, out);
        }

        // The borders of the cells on both sides of each grid line, the region's own edges included.
        let mut strokes = Vec::new();
        let borders = |at: Option<(u32, u32)>| at.and_then(cell).map(|cell| cell.borders);
        let paper_at = |at: (u32, u32)| shown(at).and_then(WorkbookCell::display_fill).map_or(PAPER, color);
        let next = |from: u32, limit: u32, size: &dyn Fn(u32) -> f64| (from + 1..=from.saturating_add(64).min(limit)).find(|&at| size(at) > 0.);
        for down in [false, true] {
            let (along, across) = if down { (&rows, &columns) } else { (&columns, &rows) };
            let cell_at = |across: u32, along: u32| if down { (along, across) } else { (across, along) };
            let beyond = across.last().and_then(|&end| if down {
                next(end, MAX_COLUMNS, &|at| self.layout.width(at))
            } else {
                next(end, MAX_ROWS, &|at| self.layout.height(at))
            });
            for index in 0..=across.len() {
                let before = index.checked_sub(1).map(|index| across[index]);
                let after = across.get(index).copied().or(beyond);
                for &part in along {
                    let (one, two) = (before.map(|at| cell_at(at, part)), after.map(|at| cell_at(at, part)));
                    if one.zip(two).is_some_and(|(one, two)| joined(one, two)) {
                        continue;
                    }
                    let (one_own, two_own) = (borders(one), borders(two));
                    let border = if down {
                        borders::stronger(one_own.and_then(|b| b.right), two_own.and_then(|b| b.left))
                    } else {
                        borders::stronger(one_own.and_then(|b| b.bottom), two_own.and_then(|b| b.top))
                    };
                    let Some(border) = border else { continue };
                    let at = match (before, after) {
                        (Some(before), _) if down => self.x(before + 1),
                        (Some(before), _) => self.y(before + 1),
                        (None, Some(after)) if down => self.x(after),
                        (None, Some(after)) => self.y(after),
                        (None, None) => continue,
                    };
                    let (from, to) = if down { (self.y(part), self.y(part + 1)) } else { (self.x(part), self.x(part + 1)) };
                    strokes.push(Stroke { border, down, at, from, to, paper: one.or(two).map_or(PAPER, paper_at) });
                }
            }
        }
        borders::paint(strokes, unit, self.paper.print.plan.scale, &color, out);

        for &row in &rows {
            for &column in &columns {
                let merge = merges.get(&(row, column));
                if merge.is_some_and(|merge| merge.first != (row, column)) {
                    continue;
                }
                let Some((cell, mark)) = shown((row, column)).and_then(|cell| Some((cell, cell.mark.as_deref()?))) else { continue };
                let (row_end, column_end) = merge.map_or((row, column), |merge| merge.last);
                let spot = marks::Spot {
                    cell: Rect::between(self.x(column), self.y(row), self.x(column_end + 1), self.y(row_end + 1)),
                    points: self.face(cell).size, horizontal: horizontal(cell), ink: cell.font_color.unwrap_or_default(),
                    vertical: cell.alignment.vertical, pixel,
                };
                marks::paint(mark, &spot, self.paper.fonts, &color, out);
            }
        }
        out.append(&mut texts);
    }

    /// The grid lines, each as long as nothing covers it: no line shows inside a merged area, beside a filled cell or
    /// under text that runs over the next cells.
    fn grid(
        &self, rows: &[u32], columns: &[u32], joined: &dyn Fn((u32, u32), (u32, u32)) -> bool,
        filled: &dyn Fn((u32, u32)) -> bool, crossed: &BTreeSet<(u32, u32)>, out: &mut Vec<Item>,
    ) {
        // Excel prints them black and one of 600 dots to an inch wide, at every scale. Where a pixel is larger than that,
        // the line takes the share of the ink that it covers.
        let (thick, color) = match self.paper.screen_grid {
            Some(color) => ((self.paper.dpi / 96.).round().max(1.), color),
            None => (self.unit().round().max(1.), [(255. * (1. - self.unit().min(1.))).round() as u8; 3]),
        };
        let mut run = |down: bool, at: f64, parts: &mut dyn Iterator<Item = (f64, f64, bool)>| {
            let mut open: Option<(f64, f64)> = None;
            let mut lines = Vec::new();
            for (from, to, bare) in parts {
                match (&mut open, bare) {
                    (Some(line), true) => line.1 = to,
                    (None, true) => open = Some((from, to)),
                    (_, false) => lines.extend(open.take()),
                }
            }
            lines.extend(open);
            out.extend(lines.into_iter().map(|(from, to)| Item::Fill { color, rect: if down {
                Rect::between(at, from, at + thick, to + thick)
            } else {
                Rect::between(from, at, to + thick, at + thick)
            } }));
        };
        let bare = |a: Option<(u32, u32)>, b: Option<(u32, u32)>| {
            !a.is_some_and(filled) && !b.is_some_and(filled) && !a.zip(b).is_some_and(|(a, b)| joined(a, b))
        };
        for index in 0..=columns.len() {
            let (before, after) = (index.checked_sub(1).map(|index| columns[index]), columns.get(index).copied());
            let Some(at) = before.map(|column| self.x(column + 1)).or(after.map(|column| self.x(column))) else { continue };
            run(true, at, &mut rows.iter().map(|&row| (self.y(row), self.y(row + 1),
                bare(before.map(|column| (row, column)), after.map(|column| (row, column)))
                    && !before.is_some_and(|column| crossed.contains(&(row, column))))));
        }
        for index in 0..=rows.len() {
            let (before, after) = (index.checked_sub(1).map(|index| rows[index]), rows.get(index).copied());
            let Some(at) = before.map(|row| self.y(row + 1)).or(after.map(|row| self.y(row))) else { continue };
            run(false, at, &mut columns.iter().map(|&column| (self.x(column), self.x(column + 1),
                bare(before.map(|row| (row, column)), after.map(|row| (row, column))))));
        }
    }

    /// The text of a merged area. Where the area goes over a page's edge, its text belongs to the page that has the
    /// point its alignment holds it at; without such a page, to the one with the upper left cell.
    fn merged(&self, merge: &Merge, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
        let Some(cell) = self.cells.get(&merge.area.0).copied() else { return };
        let Area(from, to) = merge.area;
        let shown = Space { x0: self.x(merge.first.1), y0: self.y(merge.first.0), x1: self.x(merge.last.1 + 1), y1: self.y(merge.last.0 + 1) };
        let whole = Space { x0: self.x(from.3), y0: self.y(from.2), x1: self.x(to.3 + 1), y1: self.y(to.2 + 1) };
        let mut space = whole;
        if (whole.x0, whole.y0, whole.x1, whole.y1) != (shown.x0, shown.y0, shown.x1, shown.y1) {
            let layout = self.layout;
            let column = match horizontal(cell) {
                H::Right => layout.visible_col(to.3, false, to.3),
                H::Center | H::CenterAcrossSelection => layout.col_at((layout.col_start(from.3) + layout.col_start(to.3 + 1)) / 2., to.3),
                _ => layout.visible_col(from.3, true, to.3),
            };
            let row = match cell.alignment.vertical {
                V::Bottom => layout.visible_row(to.2, false, to.2),
                V::Center | V::Distributed => layout.row_at((layout.row_start(from.2) + layout.row_start(to.2 + 1)) / 2., to.2),
                _ => layout.visible_row(from.2, true, to.2),
            };
            let has = |area: Area| (area.0.2..=area.1.2).contains(&row) && (area.0.3..=area.1.3).contains(&column);
            if self.paper.print.plan.pages.iter().flat_map(|page| &page.regions).any(|region| has(region.area)) {
                if !has(self.region.area) {
                    return;
                }
            } else if merge.first == (from.2, from.3) {
                space = shown;
            } else {
                return;
            }
        }
        self.text(cell, &Room { cell: space, shown, merged: true }, (&[], &[]), faces, out, &mut BTreeSet::new());
    }

    /// Text that began in a column left of the region goes on over its first empty cells.
    fn from_before(
        &self, row: u32, columns: &[u32], merges: &BTreeMap<(u32, u32), Merge>, faces: &mut Vec<Arc<Face>>,
        out: &mut Vec<Item>, crossed: &mut BTreeSet<(u32, u32)>,
    ) {
        let Some(&first) = columns.first() else { return };
        let at = Key(self.region.area.0.0, self.region.area.0.1, row, first);
        let free: Vec<_> = columns.iter().copied().take_while(|&column| {
            !merges.contains_key(&(row, column)) && self.cells.get(&Key(at.0, at.1, row, column)).is_none_or(|cell| empty(cell))
        }).collect();
        let Some(&end) = free.last() else { return };
        // It goes on over what hidden columns hold.
        let Some((_, source)) = self.cells.range(Key(at.0, at.1, row, 0)..at).rev()
            .find(|(_, cell)| !empty(cell) && self.layout.width(cell.at.3) > 0.) else { return };
        let leaves = matches!(source.shown.value, RawValue::Text(_)) && !source.wrap_text && !source.alignment.shrink
            && source.draws_text() && matches!(horizontal(source), H::Left | H::Center | H::CenterAcrossSelection);
        let turned = source.alignment.rotation != 0;
        let leaves = if turned { matches!(source.shown.value, RawValue::Text(_)) && source.draws_text() && source.alignment.rotation != CellAlignment::STACKED } else { leaves };
        // Columns that are not printed end the text, and so does a merged area on the way.
        let printed = |column: u32| self.layout.width(column) == 0. || self.paper.print.plan.pages.iter().flat_map(|page| &page.regions)
            .any(|region| (region.area.0.2..=region.area.1.2).contains(&row) && (region.area.0.3..=region.area.1.3).contains(&column));
        let hidden = self.paper.print.geometry.merges.iter()
            .any(|area| (area.0.2..=area.1.2).contains(&row) && area.0.3 < first && area.1.3 >= source.at.3);
        if !leaves || hidden || !(source.at.3..first).all(printed) {
            return;
        }
        let column = source.at.3;
        let cell = Space { x0: self.x(column), y0: self.y(row), x1: self.x(column + 1), y1: self.y(row + 1) };
        let shown = Space { x0: self.x(first), x1: self.x(end + 1), ..cell };
        if turned {
            // The clip is all that this page shows of it.
            return self.turned(source, &source.text, &Room { cell, shown, merged: true }, &[], &[], faces, out);
        }
        let mut cell = cell;
        if horizontal(source) == H::CenterAcrossSelection {
            cell.x1 = (column + 1..=MAX_COLUMNS).take_while(|&next| self.across(source, next)).last().map_or(cell.x1, |last| self.x(last + 1));
        }
        let style = self.style(source);
        let line = self.parts(source, (0, source.text.len()), 1.);
        let width = length(&line);
        let x = self.start(source, width, cell, style, 0.);
        if x + width <= shown.x0 {
            return;
        }
        crossed.extend(free.iter().copied().take_while(|&column| self.x(column + 1) < x + width).map(|column| (row, column)));
        self.write(&line, Place { x, baseline: self.baseline(source, style, cell), clip: Some(shown.rect()), turn: None, stretch: 0. }, faces, out);
    }

    /// The cell in `column` of the row of `cell` is empty, and the text of a cell before it is centered over it too.
    fn across(&self, cell: &WorkbookCell, column: u32) -> bool {
        self.cells.get(&Key(cell.at.0, cell.at.1, cell.at.2, column))
            .is_some_and(|next| empty(next) && next.alignment.horizontal == H::CenterAcrossSelection)
    }

    fn look<'a>(&'a self, cell: &'a WorkbookCell, style: Style<'a>) -> Look<'a> {
        Look {
            style, color: self.paper.color(cell.font_color.unwrap_or_default()),
            underline: cell.font_effects.underline, strike: cell.font_effects.strikethrough,
        }
    }

    /// The letters `from..to` of the cell's text on one line, in parts where they look different from one another,
    /// `factor` as large as the cell says.
    fn parts<'a>(&'a self, cell: &'a WorkbookCell, (from, to): (usize, usize), factor: f64) -> Vec<Part<'a>> {
        if cell.pieces.is_empty() {
            let mut style = self.style(cell);
            style.size *= factor;
            return vec![Part { line: self.paper.fonts.line(style, &one_line(&cell.text[from..to])), look: self.look(cell, style), rise: 0. }];
        }
        let mut start = 0;
        cell.pieces.iter().filter_map(|piece| {
            let own = (start, start + piece.text.len());
            start = own.1;
            let (first, last) = (from.max(own.0), to.min(own.1));
            (first < last).then(|| {
                let mut look = self.piece_look(piece);
                look.style.size *= factor;
                let line = self.paper.fonts.line(look.style, &one_line(&piece.text[first - own.0..last - own.0]));
                // The letters above the line stand a third of the font's height up, those under it a seventh down.
                let full = look.style.size * if piece.script.is_some() { 1.5 } else { 1. };
                let rise = match piece.script {
                    Some(calc_skin::TextScript::Superscript) => full / 3.,
                    Some(calc_skin::TextScript::Subscript) => -full / 7.,
                    None => 0.,
                };
                Part { line, look, rise }
            })
        }).collect()
    }

    fn piece_look<'a>(&'a self, piece: &'a calc_skin::TextPiece) -> Look<'a> {
        let face = piece.face.as_deref().unwrap_or(self.paper.normal());
        let size = self.paper.em(face.size, true) * if piece.script.is_some() { 2. / 3. } else { 1. };
        Look {
            style: Style { face, size, bold: piece.effects.bold, italic: piece.effects.italic },
            color: self.paper.color(piece.color.unwrap_or_default()),
            underline: piece.effects.underline, strike: piece.effects.strikethrough,
        }
    }

    fn write(&self, parts: &[Part<'_>], at: Place, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
        let mut x = at.x;
        for Part { line, look, rise } in parts {
            text::place(line, look, Place { x, baseline: at.baseline - rise, ..at }, faces, out);
            x += line.width + at.stretch * spaces(line) as f64;
        }
    }

    /// The space beside the text at both sides of its cell: a quarter of a digit and four of 600 dots to an inch. In
    /// Excel's PDFs it is 12, 15, 16, 18 and 24 of them for fonts 59, 85, 92, 107 and 153 high.
    fn pad(&self, style: Style<'_>) -> f64 {
        let digit = style.face.digit_share().unwrap_or(0.51) * style.size / self.unit();
        (((digit / 4.).ceil() + 4.) * self.unit()).round().max(1.)
    }

    fn indent(&self, cell: &WorkbookCell) -> f64 {
        INDENT * f64::from(cell.alignment.indent) * self.pixel()
    }

    /// Where a line `width` wide starts in `space`. `icon` is the room of an icon at the left.
    fn start(&self, cell: &WorkbookCell, width: f64, space: Space, style: Style<'_>, icon: f64) -> f64 {
        let (pad, indent) = (self.pad(style), self.indent(cell));
        let width = width + if style.italic { (LEAN * style.size).round() } else { 0. };
        match horizontal(cell) {
            H::Right => space.x1 - pad - indent - width,
            H::Center | H::CenterAcrossSelection => (space.x0 + space.x1 - width) / 2.,
            _ => space.x0 + pad + indent + icon,
        }
    }

    /// The baseline of a single line. Excel stands a row's bottom-aligned lines on one, that of the face reaching
    /// lowest: 31 of 600 dots to an inch over the row's end for Aptos Narrow 11, of which the face takes 25.
    fn baseline(&self, cell: &WorkbookCell, style: Style<'_>, space: Space) -> f64 {
        let pixel = self.pixel();
        match cell.alignment.vertical {
            V::Top | V::Justify => space.y0 + pixel + style.ascent(),
            V::Center | V::Distributed => ((space.y0 + space.y1 - pixel + style.ascent() - style.descent()) / 2.).round(),
            V::Bottom => {
                let reach = |face: &CellFace| (face.descent_share() * self.paper.em(face.size, true)).round();
                let row = cell.row_face.as_deref().map_or(0., reach).max(reach(self.paper.normal()));
                space.y1 - (0.96 * pixel).round() - row.max(style.descent())
            }
        }
    }

    fn text(
        &self, cell: &WorkbookCell, room: &Room, (left, right): (&[u32], &[u32]), faces: &mut Vec<Arc<Face>>,
        out: &mut Vec<Item>, crossed: &mut BTreeSet<(u32, u32)>,
    ) {
        if !cell.draws_text() || cell.text.is_empty() {
            return;
        }
        let error = matches!(cell.shown.value, RawValue::Error(_));
        let shown = match self.paper.print.settings.get("pageSetup", "errors") {
            Some("blank") if error => return,
            Some("dash") if error => "--",
            Some("NA") if error => "#N/A",
            _ => cell.text.as_str(),
        };
        let fonts = self.paper.fonts;
        let mut style = self.style(cell);
        let space = room.cell;
        let align = horizontal(cell);
        if cell.alignment.rotation != 0 {
            return self.turned(cell, shown, room, left, right, faces, out);
        }
        let icon = cell.mark.as_ref().filter(|mark| mark.icon.is_some())
            .map_or(0., |_| marks::cell_icons::room(self.face(cell).size, self.pixel()));
        let beside = if align == H::Left { icon } else { 0. };
        let inside = space.x1 - space.x0 - 2. * self.pad(style) - self.indent(cell) - icon;
        let clip = Some(room.shown.rect());
        let bottom = self.baseline(cell, style, space);

        if cell.wrap_text || matches!(align, H::Justify | H::Distributed) {
            // A mark for an error has one look.
            let rich = !cell.pieces.is_empty() && !error;
            let lines: Vec<(Vec<Part>, bool)> = if rich {
                text::breaks(shown, inside.max(1.), &|from, to| length(&self.parts(cell, (from, to), 1.))).into_iter()
                    .map(|(from, to, ends)| (self.parts(cell, (from, to), 1.), ends)).collect()
            } else {
                text::wrap(fonts, style, shown, inside.max(1.)).into_iter()
                    .map(|(line, ends)| (vec![Part { line, look: self.look(cell, style), rise: 0. }], ends)).collect()
            };
            // The step of Excel's wrapped lines, which is the height of a row of one line.
            let rate = if self.layout.row_height > 0. { self.paper.bands.row_height / self.layout.row_height * self.unit() } else { self.pixel() };
            let step = self.face(cell).line() * rate;
            let more = step * (lines.len() - 1) as f64;
            let top = match cell.alignment.vertical {
                V::Bottom => bottom - more,
                V::Center | V::Distributed => bottom - more / 2.,
                V::Top | V::Justify => bottom,
            };
            for (index, (line, ends)) in lines.iter().enumerate() {
                let spaces: usize = line.iter().map(|part| spaces(&part.line)).sum();
                let width = length(line);
                let stretch = if spaces > 0 && (align == H::Justify && !ends || align == H::Distributed) { (inside - width).max(0.) / spaces as f64 } else { 0. };
                let x = self.start(cell, width, space, style, beside);
                self.write(line, Place { x, baseline: top + step * index as f64, clip, turn: None, stretch }, faces, out);
            }
            return;
        }

        let shown = one_line(shown);
        let number = matches!(cell.shown.value, RawValue::Number { .. });
        let mut space = space;
        let mut clip = clip;
        if align == H::CenterAcrossSelection && !room.merged {
            // Over the next cells of the selection, which are empty and aligned the same way.
            // Those on the next page count for its place too.
            let end = (cell.at.3 + 1..=MAX_COLUMNS).take_while(|&column| self.across(cell, column)).last();
            if let Some(end) = end {
                space.x1 = self.x(end + 1);
                crossed.extend(right.iter().take_while(|&&column| column < end).chain([&cell.at.3]).map(|&column| (cell.at.2, column)));
            }
        }
        let inside = space.x1 - space.x0 - 2. * self.pad(style) - self.indent(cell) - icon;
        let line = if !cell.pieces.is_empty() && !error && align != H::Fill {
            let whole = self.parts(cell, (0, cell.text.len()), 1.);
            let wide = length(&whole);
            if cell.alignment.shrink && wide > inside && inside > 0. { self.parts(cell, (0, cell.text.len()), inside / wide) } else { whole }
        } else {
        let line = if cell.alignment.shrink && !(number && shown == "#####") {
            let whole = fonts.line(style, &shown);
            if whole.width > inside && inside > 0. {
                style.size *= inside / whole.width;
                fonts.line(style, &shown)
            } else {
                whole
            }
        } else if number {
            // A pixel more or less must not turn a number into marks. The digits have the widths of the workbook's own
            // face, so one drawn in another needs more only where those are not known.
            let face = self.face(cell);
            let slack = (1. + if face.digit_share().is_some() { 0. } else { face.number_slack() }) * self.pixel();
            text::number(fonts, style, &shown, cell.general_number, inside + slack, inside.max(1.))
        } else if align == H::Fill {
            let one = fonts.width(style, &shown).max(1.);
            fonts.line(style, &shown.repeat((inside / one).floor().clamp(1., (65_536 / shown.len().max(1)).max(1) as f64) as usize))
        } else {
            fonts.line(style, &shown)
        };
        vec![Part { line, look: self.look(cell, style), rise: 0. }]
        };
        let width = length(&line);
        let x = self.start(cell, width, space, style, beside);
        space.x1 = space.x1.min(self.x(self.region.area.1.3 + 1));
        if align == H::CenterAcrossSelection && !room.merged {
            clip = Some(space.rect());
        }
        let runs_over = matches!(cell.shown.value, RawValue::Text(_)) && !cell.alignment.shrink && !room.merged
            && matches!(align, H::Left | H::Center | H::Right | H::CenterAcrossSelection);
        if runs_over {
            // Over the empty cells beside it, as far as the text goes.
            let (from, to) = (x, x + width);
            for &column in right {
                if space.x1 >= to {
                    break;
                }
                crossed.insert((cell.at.2, column - 1));
                space.x1 = self.x(column + 1).max(space.x1);
            }
            for &column in left {
                if space.x0 <= from {
                    break;
                }
                crossed.insert((cell.at.2, column));
                space.x0 = self.x(column);
            }
            clip = Some(space.rect());
        }
        self.write(&line, Place { x, baseline: bottom, clip, turn: None, stretch: 0. }, faces, out);
    }

    /// Text at an angle, or its letters stacked (`dna-grid`'s alignment.rs, `turned_text`): the box around the turned
    /// line is placed as the alignment says, and general alignment starts a rising line at the left and ends a
    /// falling one at the right.
    #[allow(clippy::too_many_arguments)]
    fn turned(&self, cell: &WorkbookCell, shown: &str, room: &Room, left: &[u32], right: &[u32], faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
        let CellAlignment { horizontal, vertical, rotation, .. } = cell.alignment;
        let stacked = rotation == CellAlignment::STACKED;
        let across = match horizontal {
            H::Left | H::Fill | H::Justify => 0.,
            H::Right => 1.,
            H::General if !stacked && (rotation > 0) != (rotation.abs() == 90) => 0.,
            H::General if !stacked => 1.,
            _ => 0.5,
        };
        let up = match vertical { V::Bottom => 0., V::Center | V::Distributed => 0.5, V::Top | V::Justify => 1. };
        let style = self.style(cell);
        let look = self.look(cell, style);
        let space = room.cell;
        let (wide, high) = (space.x1 - space.x0, space.y1 - space.y0);
        let step = self.face(cell).line() * self.pixel();
        // The baseline of a line in its own box, from the box's bottom.
        let rise = ((step - style.ascent() - style.descent()) / 2.).max(0.) + style.descent();
        if stacked {
            let letters: Vec<_> = shown.chars().filter(|c| !c.is_control()).map(|c| self.paper.fonts.line(style, &c.to_string())).collect();
            let widest = letters.iter().map(|line| line.width).fold(0., f64::max);
            let advance = style.size * 16. / 15.;
            let top = space.y0 + (1. - up) * (high - advance * letters.len() as f64);
            for (index, line) in letters.iter().enumerate() {
                let x = space.x0 + across * (wide - widest) + (widest - line.width) / 2.;
                let baseline = top + advance * index as f64 + style.ascent();
                text::place(line, &look, Place { x, baseline, clip: Some(room.shown.rect()), turn: None, stretch: 0. }, faces, out);
            }
            return;
        }
        // It may go on over the empty cells on both sides, never over the next row.
        let mut clip = room.shown;
        if !room.merged {
            if let Some(&end) = right.last() {
                clip.x1 = self.x(end + 1);
            }
            if let Some(&end) = left.last() {
                clip.x0 = self.x(end);
            }
        }
        let line = self.paper.fonts.line(style, &one_line(shown));
        let (sin, cos) = f64::from(rotation.abs()).to_radians().sin_cos();
        // The turned box is `length * cos + line * sin` wide and `length * sin + line * cos` high.
        let (slide, line_x, line_y) = if rotation > 0 { (-up, sin * (1. - across), cos * up) } else { (up - 1., -sin * across, cos * up) };
        let length = line.width;
        let x = space.x0 + across * wide + (-across * cos - slide * cos) * length + line_x * step;
        let y = space.y1 - up * high + line_y * step;
        let (sin, cos) = f64::from(-rotation).to_radians().sin_cos();
        // The line starts at (slide, -rise) before it is turned.
        let turn: Matrix = [cos, sin, -sin, cos, x, y].map(|part| part as f32);
        text::place(&line, &look, Place { x: slide * length, baseline: -rise, clip: Some(clip.rect()), turn: Some(turn), stretch: 0. }, faces, out);
    }
}

/// Letters of a line that look alike.
struct Part<'a> {
    line: Line,
    look: Look<'a>,
    /// How far they stand above the line.
    rise: f64,
}

fn length(parts: &[Part<'_>]) -> f64 {
    parts.iter().map(|part| part.line.width).sum()
}

fn spaces(line: &Line) -> usize {
    line.runs.iter().map(|run| run.text.bytes().filter(|&byte| byte == b' ').count()).sum()
}

/// A cell that does not wrap shows its line breaks as nothing.
fn one_line(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '\n' | '\r')).collect()
}
