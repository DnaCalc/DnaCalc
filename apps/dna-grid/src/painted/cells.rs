//! Turns rows of cells into a drawing list, with Excel's measures. No part of it knows a browser.
//!
//! A cell that this does not draw yet (turned text, slanted gradients, scripts that need shaping) stays a gap in the list, where the table under the picture shows it.

use super::list::{Bounds, Drawing, Fill, Font, List, Picture, Text};
use crate::{alignment, borders, ink, merged, rows::RowContent};
use calc_glyphs::{Line, draws_alone};
use calc_skin::grid::{Area, Key, Sheet as SheetId};
use calc_skin::metrics::GridMetrics;
use calc_skin::{CellFace, FillArt, GradientShape, HorizontalAlignment as H, Provenance, RawValue, UnderlineStyle, VerticalAlignment as V, WorkbookCell};
use std::collections::BTreeMap;

/// The colours that the view decides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Theme {
    pub paper: [u8; 3],
    pub ink: [u8; 3],
    pub error: [u8; 3],
    /// The line after the frozen rows and columns.
    pub frozen: [u8; 3],
    /// `None` where the sheet shows no grid lines.
    pub grid: Option<[u8; 3]>,
    /// Whether a value that waits for a calculation is struck through.
    pub strikes_stale: bool,
}

/// The widths of the characters known by now. Asking for one that is not known makes it wanted.
pub(crate) trait Widths {
    fn width(&self, font: &Font, character: char) -> Option<i32>;
    /// The font's underline and strikethrough.
    fn lines(&self, font: &Font) -> Option<(Line, Line)>;
}

/// What the blocks of one sheet share.
pub(crate) struct Sheet<'a> {
    pub id: SheetId,
    /// The page's layout, in the page's own pixels.
    pub layout: &'a GridMetrics,
    /// How many screen pixels one of the page's is.
    pub ratio: f64,
    /// The drawn columns with their segments ([`merged::slots`]), and those of this pane, which has at least one.
    pub segments: &'a [(u32, usize)],
    pub columns: &'a [u32],
    /// The column that [`Row::beside`] runs into: the first of the scrolled ones.
    pub band: u32,
    /// The last frozen row and column, where this pane has them.
    pub edges: (Option<u32>, Option<u32>),
    pub merges: &'a [Area],
    pub normal: Option<&'a CellFace>,
    pub digit: f64,
    pub theme: Theme,
    pub widths: &'a dyn Widths,
    /// The cell in edit, whose text gives way to the editor.
    pub editing: Option<Key>,
    /// Cells with a filter's arrow, which the page draws.
    pub arrow: &'a dyn Fn(u32, u32) -> bool,
}

/// One row to draw: its number and content, and the text that comes in from before the first column.
pub(crate) struct Row<'a> {
    pub row: u32,
    pub content: &'a RowContent,
    pub beside: Option<&'a WorkbookCell>,
}

/// Text in one font, measured.
struct Measured<'a> {
    font: Font,
    face: &'a CellFace,
    /// In screen pixels: from the baseline up and down.
    ascent: i32,
    descent: i32,
}

impl Sheet<'_> {
    fn scale(&self) -> f64 {
        self.layout.scale * self.ratio
    }

    fn x(&self, column: u32) -> i32 {
        (self.layout.col_start(column) * self.ratio).round() as i32
    }

    fn y(&self, row: u32) -> i32 {
        (self.layout.row_start(row) * self.ratio).round() as i32
    }

    fn width(&self, column: u32) -> i32 {
        self.x(column + 1) - self.x(column)
    }

    fn height(&self, row: u32) -> i32 {
        self.y(row + 1) - self.y(row)
    }

    fn colour(&self, cell: &WorkbookCell) -> [u8; 3] {
        if cell.font_color.is_none() && matches!(cell.shown.value, RawValue::Error(_)) {
            return self.theme.error;
        }
        ink::painted(cell.font_color, cell.display_fill().is_some(), self.theme.paper, self.theme.ink).unwrap_or(self.theme.ink)
    }

    fn measured<'c>(&'c self, cell: &'c WorkbookCell) -> Option<Measured<'c>> {
        let face = cell.face.as_deref().or(self.normal)?;
        let pixels = face.pixels(self.scale());
        let font = Font { family: face.name.clone(), pixels: (pixels <= f64::from(calc_glyphs::Wanted::TALLEST)).then_some(pixels as u16)?,
            bold: cell.font_effects.bold, italic: cell.font_effects.italic };
        Some(Measured { font, face, ascent: (face.ascent_share() * pixels).round() as i32, descent: face.descent(self.scale()) as i32 })
    }

    /// The text's width, or `None` while a character's is not known. All that are missing are asked for.
    fn text_width(&self, font: &Font, text: &str) -> Option<i32> {
        text.chars().map(|c| if draws_alone(c) { self.widths.width(font, c) } else { None })
            .fold(Some(0), |sum, width| Some(sum? + width?))
    }

    /// The baseline of one line in a cell from `top` to `bottom`, whose grid line is the last pixel.
    fn baseline(&self, cell: &WorkbookCell, font: &Measured<'_>, top: i32, bottom: i32) -> i32 {
        let scale = self.scale();
        match cell.alignment.vertical {
            V::Bottom => {
                let descent = |face: Option<&CellFace>| face.map_or(0., |face| face.descent(scale)) as i32;
                let lowest = font.descent.max(descent(cell.row_face.as_deref())).max(descent(self.normal));
                bottom - 1 - (scale.round() - 1.).max(0.) as i32 - lowest
            }
            V::Top | V::Justify => top + 1 + font.ascent,
            V::Center | V::Distributed => {
                // In Excel's pictures at 75 and 100%, over merged rows it stands a pixel higher than in one row as high.
                let merged = i32::from(bottom - top != self.height(cell.at.2));
                top + (bottom - 1 - top - font.ascent - font.descent).div_euclid(2) + font.ascent + 1 - merged
            }
        }
    }

    /// Writes `text` with its pen at `x`, and its underline and strikethrough.
    #[allow(clippy::too_many_arguments)]
    fn write(&self, list: &mut List, cell: &WorkbookCell, font: &Measured<'_>, text: String, x: i32, wide: i32, y: i32, clip: Bounds) -> Option<()> {
        let colour = self.colour(cell);
        let effects = cell.font_effects;
        let strikes = effects.strikethrough || self.theme.strikes_stale && matches!(cell.shown.provenance, Provenance::Stale { .. });
        if effects.underline.is_some() || strikes {
            let (under, strike) = self.widths.lines(&font.font)?;
            let (top, thick) = (i32::from(under.top), i32::from(under.thick));
            // A double underline has its lines on both sides of the single one's place.
            let unders = match effects.underline {
                None | Some(UnderlineStyle::None) => vec![],
                Some(UnderlineStyle::Double) => vec![(top - thick, thick), (top + thick, thick)],
                Some(_) => vec![(top, thick)],
            };
            let strike = strikes.then_some((i32::from(strike.top), i32::from(strike.thick)));
            for (top, thick) in unders.into_iter().chain(strike) {
                let top = y + top;
                if let Some(at) = Bounds(x, top, x + wide, top + thick).within(clip) {
                    list.fills.push(Fill { at, colour: Some(colour) });
                }
            }
        }
        if !text.trim().is_empty() {
            list.texts.push(Text { x, y, clip, colour, font: font.font.clone(), text });
        }
        Some(())
    }

    /// Draws the rows from `top` on, in `height` screen pixels. `above` are cells of earlier rows that reach into them.
    pub fn draw(&self, rows: &[Row<'_>], above: &[Row<'_>]) -> List {
        let columns = self.columns;
        let (Some(&first), Some(&last), Some(top), Some(bottom)) = (columns.first(), columns.last(), rows.first(), rows.last())
            else { return List::default() };
        let (left, top) = (self.x(first), self.y(top.row));
        let mut list = List { width: self.x(last + 1) - left, height: self.y(bottom.row + 1) - top, ..List::default() };
        list.fills.push(Fill { at: Bounds(0, 0, list.width, list.height), colour: Some(self.theme.paper) });
        if let Some(grid) = self.theme.grid {
            for &column in columns {
                let x = self.x(column + 1) - left;
                list.fills.push(Fill { at: Bounds(x - 1, 0, x, list.height), colour: Some(grid) });
            }
            for row in rows {
                let y = self.y(row.row + 1) - top;
                list.fills.push(Fill { at: Bounds(0, y - 1, list.width, y), colour: Some(grid) });
            }
        }
        for (row, partly) in above.iter().map(|row| (row, true)).chain(rows.iter().map(|row| (row, false))) {
            self.row(&mut list, row, columns, (left, top), partly);
        }
        if self.edges.0 == Some(bottom.row) {
            list.fills.push(Fill { at: Bounds(0, list.height - 1, list.width, list.height), colour: Some(self.theme.frozen) });
        }
        if self.edges.1.is_some() {
            list.fills.push(Fill { at: Bounds(list.width - 1, 0, list.width, list.height), colour: Some(self.theme.frozen) });
        }
        list
    }

    fn row(&self, list: &mut List, drawn: &Row<'_>, columns: &[u32], origin: (i32, i32), partly: bool) {
        let &Row { row, content, beside } = drawn;
        let cells: BTreeMap<Key, &WorkbookCell> = content.cells.iter().map(|cell| (cell.at, cell)).collect();
        let key = |column| Key(self.id.0, self.id.1, row, column);
        let shown_row = |at: u32| (row..=self.lowest(content, row)).contains(&at) || content.above == Some(at) || content.below == Some(at);
        let (width_of, height_of) = (|column| f64::from(self.width(column)), |row| f64::from(self.height(row)));
        let lines = borders::Sheet {
            cells: &cells,
            joined: &|a, b| merged::joined(&content.slots, self.merges, a, b),
            column: &width_of,
            row: &height_of,
            at: &|row, column| {
                let start = |at: f64| (at * self.ratio).round();
                (start(self.layout.header_w) + f64::from(self.x(column)), start(self.layout.header_h) + f64::from(self.y(row)))
            },
            shown: &|at| shown_row(at.2) && self.height(at.2) > 0 && columns.binary_search(&at.3).is_ok(),
            color: &|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"),
            scale: self.scale(),
            normal: self.normal,
        };
        for &column in columns {
            let slot = content.slots.get(&(row, column)).copied();
            let piece = match slot {
                Some(merged::Slot::Covered) => continue,
                Some(merged::Slot::Host(piece)) => Some(piece),
                None => None,
            };
            if partly && piece.is_none() {
                continue;
            }
            let area = merged::extent(key(column), slot);
            let cell = match piece {
                Some(piece) => piece.holds_anchor((row, column)).then(|| cells.get(&piece.merge.0).copied()).flatten(),
                None => cells.get(&key(column)).copied(),
            };
            let at = Bounds(self.x(column) - origin.0, self.y(row) - origin.1, self.x(area.1.3 + 1) - origin.0, self.y(area.1.2 + 1) - origin.1);
            let pictures = list.pictures.len();
            if content.decorated || piece.is_some() {
                self.ground(list, &lines, area, cell, at, piece.is_some());
            }
            let landing = alignment::landing(key(column), self.segments, &cells, &content.slots, width_of);
            if let Some(landing) = landing {
                let source = if column == self.band && column > 1 { beside } else { landing.source.as_ref() };
                if let Some(source) = source.filter(|source| self.editing != Some(source.at)) {
                    self.incoming(list, source, &landing, at);
                }
            }
            let Some(cell) = cell.filter(|cell| self.editing != Some(cell.at)) else {
                if (self.arrow)(row, column) {
                    self.button(list, at);
                }
                continue;
            };
            let room = self.room(cell, piece.is_some(), &cells, content, width_of);
            if self.text(list, cell, at, piece.is_some(), room.as_ref()).is_none() {
                let (before, after) = self.turned(cell)
                    .unwrap_or_else(|| room.map_or((0, 0), |room| (room.left as i32, room.right as i32)));
                list.fills.push(Fill { at: Bounds(at.0 - before, at.1, at.2 + after, at.3), colour: None });
                list.pictures.truncate(pictures);
            } else if (self.arrow)(row, column) {
                self.button(list, at);
            }
        }
    }

    /// The filter's arrow on its own paper, over the end of its cell. The stylesheet draws the table's alike.
    fn button(&self, list: &mut List, at: Bounds) {
        const EDGE: [u8; 3] = [0xab; 3];
        const ARROW: [u8; 3] = [0x44; 3];
        let side = (16. * self.scale()).round() as i32;
        let whole = Bounds(at.2 - 2 - side, at.3 - 2 - side.min(at.3 - at.1 - 3), at.2 - 2, at.3 - 2);
        let one = (self.scale().floor() as i32).max(1);
        let boxes = [(whole, EDGE), (Bounds(whole.0 + one, whole.1 + one, whole.2 - one, whole.3 - one), [255; 3])];
        list.buttons.extend(boxes.into_iter().filter_map(|(part, colour)| Some(Fill { at: part.within(at)?, colour: Some(colour) })));
        let reach = side / 4;
        let (middle, top) = ((whole.0 + whole.2 - 1) / 2, (whole.1 + whole.3 - reach) / 2);
        for down in 0..reach {
            let half = reach - 1 - down;
            if let Some(at) = Bounds(middle - half, top + down, middle + half + 1, top + down + 1).within(at) {
                list.buttons.push(Fill { at, colour: Some(ARROW) });
            }
        }
    }

    /// The last row that a merged cell of this row covers.
    fn lowest(&self, content: &RowContent, row: u32) -> u32 {
        content.slots.range((row, 0)..=(row, u32::MAX)).filter_map(|(_, slot)| match slot {
            merged::Slot::Host(piece) => Some(piece.last.0),
            merged::Slot::Covered => None,
        }).max().unwrap_or(row)
    }

    /// The cell's fill, its share of the borders, and the grid lines that a merged area has at its end only.
    fn ground(&self, list: &mut List, lines: &borders::Sheet<'_>, area: Area, cell: Option<&WorkbookCell>, at: Bounds, merged: bool) {
        use borders::{Colour, Filling};
        let drawn = lines.drawn(area, cell);
        let fill = cell.and_then(WorkbookCell::display_fill);
        let art = borders::art(cell);
        if !merged && fill.is_none() && art.is_none() && drawn.layers.is_empty() && drawn.end.is_none() && drawn.bottom.is_none() {
            return;
        }
        let own = fill.unwrap_or(self.theme.paper);
        list.fills.push(Fill { at, colour: Some(own) });
        if let Some(art) = art {
            self.art(list, art, (lines.at)(area.0.2, area.0.3), at);
        }
        let colour = |colour| match colour {
            Colour::Rgb(rgb) => Some(rgb),
            Colour::Black if ink::is_dark(self.theme.paper) => Some(self.theme.ink),
            Colour::Black => Some([0; 3]),
            Colour::Ink => Some(self.theme.ink),
            Colour::GridLine => self.theme.grid,
            Colour::CellFill => Some(own),
            Colour::Clear => None,
        };
        // The bottom edge has the corner, as the lines drawn for the whole block have.
        for (edge, at) in [(drawn.end, Bounds(at.2 - 1, at.1, at.2, at.3)), (drawn.bottom, Bounds(at.0, at.3 - 1, at.2, at.3))] {
            if let Some(line) = colour(edge.unwrap_or(Colour::GridLine)) {
                list.fills.push(Fill { at, colour: Some(line) });
            }
        }
        for layer in drawn.layers.iter().rev() {
            let (x, y) = (at.0 + layer.rect.x as i32, at.1 + layer.rect.y as i32);
            let (right, bottom) = (x + layer.rect.w as i32, y + layer.rect.h as i32);
            match &layer.filling {
                Filling::Plain(line) => list.fills.extend(colour(*line).map(|line| Fill { at: Bounds(x, y, right, bottom), colour: Some(line) })),
                Filling::Dashes { colour: line, down, dashes, phase } => {
                    let Some(line) = colour(*line) else { continue };
                    let whole = Bounds(x, y, right, bottom);
                    let mut from = if *down { y } else { x } - *phase as i32;
                    let end = if *down { bottom } else { right };
                    for (index, &length) in dashes.iter().enumerate().cycle() {
                        if from >= end {
                            break;
                        }
                        let to = from + i32::from(length);
                        let dash = if *down { Bounds(x, from, right, to) } else { Bounds(from, y, to, bottom) };
                        if index % 2 == 0 && let Some(at) = dash.within(whole) {
                            list.fills.push(Fill { at, colour: Some(line) });
                        }
                        from = to;
                    }
                }
                Filling::Fade { left, right: end } => {
                    fade(list, Bounds(x, y, right, bottom), false, &[(0., *left), (1., *end)]);
                }
                Filling::Image(image) => {
                    let source = image.strip_prefix("url(\"").and_then(|image| image.strip_suffix("\")"));
                    if let Some(source) = source.filter(|_| x < right && y < bottom) {
                        list.pictures.push(Picture { at: Bounds(x, y, right, bottom), clip: at,
                            drawing: Drawing { source: source.into(), width: right - x, height: bottom - y } });
                    }
                }
            }
        }
    }

    /// A pattern or a gradient. `origin` is the cell's place on the sheet, which the patterns of all cells count from.
    fn art(&self, list: &mut List, art: &FillArt, origin: (f64, f64), at: Bounds) {
        match art {
            FillArt::Pattern { pattern, ink, paper } => {
                if let Some(paper) = paper {
                    list.fills.push(Fill { at, colour: Some(*paper) });
                }
                let (tile, colour) = (borders::tile(*pattern), Some(ink.unwrap_or_default()));
                let size = tile.len() as i32;
                let start = |at: f64| at.rem_euclid(f64::from(size)).round() as i32;
                let (across, down) = (start(origin.0), start(origin.1));
                for y in at.1..at.3 {
                    let row = tile[((y - at.1 + down) % size) as usize].as_bytes();
                    let mut from = None;
                    for x in at.0..=at.2 {
                        let dot = x < at.2 && row[((x - at.0 + across) % size) as usize] == b'#';
                        match from {
                            None if dot => from = Some(x),
                            Some(start) if !dot => {
                                list.fills.push(Fill { at: Bounds(start, y, x, y + 1), colour });
                                from = None;
                            }
                            _ => {}
                        }
                    }
                }
            }
            FillArt::Gradient { shape, stops } => if let Some((down, back)) = straight(shape) {
                let mut stops: Vec<_> = stops.iter().map(|&(at, rgb)| (if back { 1. - f64::from(at) } else { f64::from(at) }, rgb)).collect();
                if back {
                    stops.reverse();
                }
                fade(list, at, down, &stops);
            }
        }
    }

    /// The space beside a cell that its text may take.
    fn room(&self, cell: &WorkbookCell, merged: bool, cells: &BTreeMap<Key, &WorkbookCell>, content: &RowContent,
        width: impl Fn(u32) -> f64) -> Option<alignment::Overflow>
    {
        let text = matches!(cell.shown.value, RawValue::Text(_)) && !cell.wrap_text && !cell.alignment.shrink && cell.alignment.rotation == 0;
        let face = cell.face.as_deref().or(self.normal);
        text.then(|| alignment::overflow(cell.at, &cell.text, alignment::horizontal(cell.alignment.horizontal, Some(&cell.shown.value)),
            merged, alignment::em(face, self.scale()), 0., self.segments, cells, &content.slots, width)).flatten()
    }

    /// How far turned text may reach past its cell's left and right edges: a rising line to the right, a falling one to the left.
    fn turned(&self, cell: &WorkbookCell) -> Option<(i32, i32)> {
        let rotation = cell.alignment.rotation;
        if rotation == 0 || rotation == calc_skin::CellAlignment::STACKED {
            return None;
        }
        let em = alignment::em(cell.face.as_deref().or(self.normal), self.scale());
        let (sin, cos) = f64::from(rotation.abs()).to_radians().sin_cos();
        let reach = (alignment::widest(&cell.text, em) * cos + 2. * em * sin).ceil() as i32;
        Some(if rotation > 0 { (0, reach) } else { (reach, 0) })
    }

    /// Grid lines give way to text that runs over them, as far as it goes.
    fn paper(&self, list: &mut List, room: &alignment::Overflow, at: Bounds, own: i32, from: i32, to: i32) {
        let lines = room.right_lines.iter().map(|line| at.0 + own - 1 + *line as i32)
            .chain(room.left_lines.iter().map(|line| at.0 - 1 - *line as i32));
        for x in lines.filter(|x| (from..to).contains(x)) {
            list.fills.push(Fill { at: Bounds(x, at.1, x + 1, at.3 - 1), colour: Some(self.theme.paper) });
        }
    }

    /// Text that starts before the first cell of a pane or of the drawn columns.
    fn incoming(&self, list: &mut List, source: &WorkbookCell, landing: &alignment::Landing, at: Bounds) -> Option<()> {
        let font = self.measured(source)?;
        let reach = alignment::reaching(source, landing, self.merges, f64::from(font.font.pixels), 0., &|column| f64::from(self.width(column)))?;
        let wide = self.text_width(&font.font, &source.text)?;
        let own = self.width(source.at.3);
        let start = at.0 - reach.distance as i32;
        let x = self.pen(source, alignment::horizontal(source.alignment.horizontal, Some(&source.shown.value)), &font, start, own, wide);
        let clip = Bounds(at.0, at.1, at.0 + reach.reach as i32, at.3 - 1);
        self.paper(list, &reach.room, Bounds(start, at.1, start + own, at.3), own, x.max(at.0), x + wide);
        self.write(list, source, &font, source.text.clone(), x, wide, self.baseline(source, &font, at.1, at.3), clip)
    }

    fn pad(font: &Measured<'_>) -> i32 {
        (0.15 * f64::from(font.font.pixels)).round().max(1.) as i32
    }

    /// Where text `wide` pixels wide starts in a cell `own` pixels wide at `start`.
    fn pen(&self, cell: &WorkbookCell, align: H, font: &Measured<'_>, start: i32, own: i32, wide: i32) -> i32 {
        let pad = Self::pad(font);
        let icon = if align == H::Left { self.icon(cell) as i32 } else { 0 };
        let indent = (9. * f64::from(cell.alignment.indent) * self.scale()).round() as i32 + icon;
        match align {
            H::Right => start + own - 1 - pad - indent - wide,
            H::Center => start + (own - wide).div_euclid(2),
            _ => start + pad + indent,
        }
    }

    /// What a conditional format's icon takes of the cell's width.
    fn icon(&self, cell: &WorkbookCell) -> f64 {
        alignment::icon_room(Some(cell), self.normal, self.scale())
    }

    /// The width that a cell `own` pixels wide leaves its text.
    fn space(&self, cell: &WorkbookCell, font: &Measured<'_>, own: i32) -> i32 {
        own - 1 - 2 * Self::pad(font) - (9. * f64::from(cell.alignment.indent) * self.scale()).round() as i32
    }

    /// Makes the font smaller until the cell's text fits in its cell.
    fn shrink(&self, cell: &WorkbookCell, font: &mut Measured<'_>, own: i32) -> Option<()> {
        loop {
            let (wide, space) = (self.text_width(&font.font, &cell.text)?, (self.space(cell, font, own) - self.icon(cell) as i32).max(1));
            if wide <= space || font.font.pixels <= 1 {
                return Some(());
            }
            let pixels = f64::from(font.font.pixels);
            let less = (pixels * f64::from(space) / f64::from(wide)).floor().clamp(1., pixels - 1.);
            font.font.pixels = less as u16;
            font.ascent = (font.face.ascent_share() * less).round() as i32;
            font.descent = (font.face.descent_share() * less).round() as i32;
        }
    }

    /// Text on as many lines as its cell's width asks for. A cell too low for them shows those at the edge that the text is
    /// aligned to.
    fn wrapped(&self, list: &mut List, cell: &WorkbookCell, font: &Measured<'_>, align: H, at: Bounds) -> Option<()> {
        if matches!(cell.alignment.vertical, V::Justify | V::Distributed) {
            return None;
        }
        // All of them are asked for at once.
        self.text_width(&font.font, &cell.text.replace(['\n', '\r'], ""))?;
        let width = |c| self.widths.width(&font.font, c).unwrap_or(0);
        let own = at.2 - at.0;
        let icon = if align == H::Left { self.icon(cell) as i32 } else { 0 };
        let lines = lines(&cell.text, self.space(cell, font, own) - icon, &width);
        let step = (font.face.line() * self.scale()).round() as i32;
        let after = lines.len() as i32 - 1;
        let first = self.baseline(cell, font, at.1, at.3) - match cell.alignment.vertical {
            V::Top | V::Justify => 0,
            V::Center | V::Distributed => after * step / 2,
            V::Bottom => after * step,
        };
        let clip = Bounds(at.0, at.1, at.2 - 1, at.3 - 1);
        for (line, y) in lines.into_iter().zip((0..).map(|index| first + index * step)) {
            if y - font.ascent >= at.3 || y + font.descent < at.1 {
                continue;
            }
            let wide = line.chars().map(width).sum();
            let x = self.pen(cell, align, font, at.0, own, wide);
            self.write(list, cell, font, line.into(), x, wide, y, clip)?;
        }
        Some(())
    }

    /// Writes the cell's text. `None` leaves the cell to the page.
    fn text(&self, list: &mut List, cell: &WorkbookCell, at: Bounds, merged: bool, room: Option<&alignment::Overflow>) -> Option<()> {
        if borders::art(Some(cell)).is_some_and(|art| matches!(art, FillArt::Gradient { shape, .. } if straight(shape).is_none()))
            || matches!(cell.shown.provenance, Provenance::Refused { .. })
            || !cell.pieces.is_empty()
        {
            return None;
        }
        if cell.text.is_empty() || !cell.draws_text() {
            return Some(());
        }
        let align = alignment::horizontal(cell.alignment.horizontal, Some(&cell.shown.value));
        let is_text = matches!(cell.shown.value, RawValue::Text(_));
        if cell.alignment.rotation != 0 || !matches!(align, H::Left | H::Center | H::Right)
            || !matches!(cell.font_effects.underline, None | Some(UnderlineStyle::None | UnderlineStyle::Single | UnderlineStyle::Double))
        {
            return None;
        }
        let mut font = self.measured(cell)?;
        let mut text = cell.text.clone();
        let own = at.2 - at.0;
        if cell.wrap_text && is_text {
            return self.wrapped(list, cell, &font, align, at);
        }
        if cell.alignment.shrink && !merged {
            self.shrink(cell, &mut font, own)?;
        }
        let mut wide = self.text_width(&font.font, &text);
        if matches!(cell.shown.value, RawValue::Number { .. }) {
            let fit = alignment::NumberFit { general: cell.general_number, digit: self.digit, zoom: self.scale(),
                slack: font.face.number_slack(), icon: self.icon(cell) };
            let content = (f64::from(self.space(cell, &font, own)) - fit.icon).max(1.);
            let known = wide?;
            if f64::from(known) > content + fit.slack || fit.minimum(&text) > fit.available(content) || text == "#####" {
                // Narrower forms use the same characters, and these.
                self.text_width(&font.font, "0123456789E+-.#")?;
                text = alignment::fit_number(&text, fit, content, &|candidate| {
                    self.text_width(&font.font, candidate).map_or(f64::INFINITY, f64::from)
                });
                wide = self.text_width(&font.font, &text);
            }
        }
        let wide = wide?;
        // Excel centres the marks of a number that has no room.
        let align = if matches!(cell.shown.value, RawValue::Number { .. }) && text.chars().all(|c| c == '#') { H::Center } else { align };
        let x = self.pen(cell, align, &font, at.0, own, wide);
        let (before, after) = room.map_or((0, 0), |room| (room.left as i32, room.right as i32));
        let clip = Bounds(at.0 - before, at.1, at.2 + after - 1, at.3 - 1);
        if let Some(room) = room.filter(|_| !merged) {
            self.paper(list, room, at, own, x, x + wide);
        }
        self.write(list, cell, &font, text, x, wide, self.baseline(cell, &font, at.1, at.3), clip)
    }
}

/// Whether a gradient runs down its cell and whether it runs backwards. `None` for a slanted one or one around a point.
fn straight(shape: &GradientShape) -> Option<(bool, bool)> {
    let GradientShape::Linear { degrees } = *shape else { return None };
    let turns = f64::from(degrees).rem_euclid(360.) / 90.;
    (turns.fract() == 0.).then_some((turns as i32 % 2 == 1, turns >= 2.))
}

/// Fills the box with colours that go over into each other, `down` it or along it. `stops` say where each of them is, in order.
fn fade(list: &mut List, at: Bounds, down: bool, stops: &[(f64, [u8; 3])]) {
    let (from, to) = if down { (at.1, at.3) } else { (at.0, at.2) };
    let mut last = None;
    for place in from..to {
        let share = (f64::from(place - from) + 0.5) / f64::from(to - from);
        let next = stops.partition_point(|stop| stop.0 <= share);
        let colour = match (next.checked_sub(1).map(|index| stops[index]), stops.get(next)) {
            (Some((start, before)), Some(&(end, after))) => std::array::from_fn(|part| {
                let (before, after) = (f64::from(before[part]), f64::from(after[part]));
                (before + (after - before) * (share - start) / (end - start)).round() as u8
            }),
            (Some((_, only)), None) | (None, Some(&(_, only))) => only,
            (None, None) => return,
        };
        if last == Some(colour) && let Some(fill) = list.fills.last_mut() {
            *(if down { &mut fill.at.3 } else { &mut fill.at.2 }) = place + 1;
        } else {
            list.fills.push(Fill { at: if down { Bounds(at.0, place, at.2, place + 1) } else { Bounds(place, at.1, place + 1, at.3) }, colour: Some(colour) });
            last = Some(colour);
        }
    }
}

/// Whether a line may end between two characters: after a space, after a hyphen in a word, and beside an ideograph.
fn breaks(before: char, after: char) -> bool {
    let ideograph = |c| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}');
    let closing = |c| matches!(c, '、' | '。' | '，' | '．' | '」' | '』' | '）' | '】' | '！' | '？' | '：' | '；' | ')' | ',' | '.');
    let opening = |c| matches!(c, '「' | '『' | '（' | '【' | '(');
    after != ' ' && (before == ' ' || before == '-' && after.is_alphabetic()
        || (ideograph(before) || ideograph(after)) && !closing(after) && !opening(before))
}

/// Cuts text into lines at most `space` wide. The spaces at a line's end stand outside it, and a word wider than a line is cut.
fn lines<'t>(text: &'t str, space: i32, width: &dyn Fn(char) -> i32) -> Vec<&'t str> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n').map(|paragraph| paragraph.strip_suffix('\r').unwrap_or(paragraph)) {
        let (mut start, mut wide, mut last) = (0, 0, None);
        let mut before = None;
        for (at, c) in paragraph.char_indices() {
            if before.is_some_and(|before| breaks(before, c)) {
                last = Some((at, wide));
            }
            if c != ' ' && wide + width(c) > space && at > start {
                let (end, used) = last.take().unwrap_or((at, wide));
                lines.push(paragraph[start..end].trim_end_matches(' '));
                (start, wide) = (end, wide - used);
            }
            wide += width(c);
            before = Some(c);
        }
        lines.push(paragraph[start..].trim_end_matches(' '));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alignment::tests::blank;
    use crate::rows::RowContent;
    use calc_skin::{CellBorder, CellBorders};

    /// Characters seven pixels wide, except a full stop's four.
    struct Sevens;

    impl Widths for Sevens {
        fn width(&self, _: &Font, character: char) -> Option<i32> {
            Some(if character == '.' { 4 } else { 7 })
        }

        fn lines(&self, _: &Font) -> Option<(Line, Line)> {
            Some((Line { top: 2, thick: 1 }, Line { top: -4, thick: 1 }))
        }
    }

    const GRID: [u8; 3] = [225; 3];
    const FILL: [u8; 3] = [255, 235, 156];

    fn at(row: u32, column: u32) -> Key {
        Key(1, 1, row, column)
    }

    fn text(row: u32, column: u32, text: &str) -> WorkbookCell {
        WorkbookCell { text: text.into(), input: text.into(), shown: calc_skin::Shown { value: RawValue::Text(text.encode_utf16().collect()),
            provenance: Provenance::Literal }, ..blank(at(row, column)) }
    }

    /// One block of the rows from 1 on: columns of 64 by 20 pixels, in Calibri 11.
    fn draw(rows: &[Vec<WorkbookCell>], merges: &[Area]) -> List {
        let layout = GridMetrics { row_height: 20., col_width: 64., ..GridMetrics::default() };
        let segments = [(1, 0), (2, 0), (3, 0)];
        let numbers: Vec<_> = (1..).zip(rows).map(|(row, _)| (row, 0)).collect();
        let slots = merged::slots(merges, &numbers, &segments);
        let normal = CellFace { name: "Calibri".into(), size: 11. };
        let sheet = Sheet { id: SheetId(1, 1), layout: &layout, ratio: 1., segments: &segments, columns: &[1, 2, 3], band: 1, edges: (None, None), merges, normal: Some(&normal), digit: 7.,
            theme: Theme { paper: [255; 3], ink: [0; 3], error: [200, 0, 0], frozen: [90; 3], grid: Some(GRID), strikes_stale: true }, widths: &Sevens, editing: None, arrow: &|_, _| false };
        let all: Vec<_> = rows.iter().flatten().cloned().collect();
        let contents: Vec<_> = numbers.iter().map(|&(row, _)| RowContent { cells: all.clone(), slots: slots.clone(),
            decorated: true, above: row.checked_sub(1).filter(|&row| row > 0), below: Some(row + 1) }).collect();
        let rows: Vec<_> = numbers.iter().zip(&contents).map(|(&(row, _), content)| Row { row, content, beside: None }).collect();
        sheet.draw(&rows, &[])
    }

    /// The colour of a pixel, as the boxes leave it.
    fn seen(list: &List, x: i32, y: i32) -> Option<[u8; 3]> {
        list.fills.iter().rev().find(|fill| (fill.at.0..fill.at.2).contains(&x) && (fill.at.1..fill.at.3).contains(&y)).and_then(|fill| fill.colour)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_text_stands_where_its_alignment_says_and_runs_over_empty_cells() {
        let right = WorkbookCell { alignment: calc_skin::CellAlignment { horizontal: H::Right, ..Default::default() }, ..text(1, 3, "ab") };
        let list = draw(&[vec![text(1, 1, "a long text"), right]], &[]);
        let [long, right] = &list.texts[..] else { panic!("{list:?}") };
        // Two pixels from the edge, on a baseline five pixels over the row's end, up to the cell that is taken.
        assert_eq!((long.x, long.y, long.clip), (2, 15, Bounds(0, 0, 127, 19)));
        assert_eq!((right.x, right.clip), (192 - 1 - 2 - 14, Bounds(128, 0, 191, 19)));
        // The grid line gives way under the text, and not beyond it.
        assert_eq!([seen(&list, 63, 10), seen(&list, 127, 10), seen(&list, 63, 19)], [Some([255; 3]), Some(GRID), Some(GRID)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_a_number_that_does_not_fit_is_shortened_or_masked() {
        let number = |text: &str, general| WorkbookCell { text: text.into(), general_number: general,
            shown: calc_skin::Shown { value: RawValue::Number { bits: 1_f64.to_bits() }, provenance: Provenance::Literal }, ..blank(at(1, 1)) };
        let shown = |cell| draw(&[vec![cell]], &[]).texts[0].text.clone();
        assert_eq!(shown(number("1.25", true)), "1.25");
        assert_eq!(shown(number("0.123456789", true)), "0.123457");
        assert_eq!(shown(number("1234567890.00", false)), "########");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_wrapped_text_has_as_many_lines_as_it_needs() {
        let cut = |text| lines(text, 35, &|_| 7).join("|");
        assert_eq!(cut("one two three"), "one|two|three");
        assert_eq!(cut("a b c d"), "a b c|d");
        assert_eq!(cut("abcdefg\nh  "), "abcde|fg|h");
        assert_eq!(cut("ab-cdef"), "ab-|cdef");
        assert_eq!(cut("中文字中文。字"), "中文字中|文。字");
        assert_eq!(cut("a\r\n\nb"), "a||b");
        // The last line stands where a single one does, and those over the cell's top are left out.
        let list = draw(&[vec![WorkbookCell { wrap_text: true, ..text(1, 1, "one long wrapped line") }]], &[]);
        assert_eq!(list.texts.iter().map(|line| (line.text.as_str(), line.y)).collect::<Vec<_>>(), [("line", 15)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_centred_text_stands_on_excels_pixel() {
        // Excel 16.0.20625's pictures at 75 and 100% (dc-a5pyx): the grid line is not part of the cell, a half pixel goes to
        // the right, and the marks of a number without room are centred.
        let centre = |text: WorkbookCell| WorkbookCell { alignment: calc_skin::CellAlignment { horizontal: H::Center, ..Default::default() }, ..text };
        let at_x = |cell| draw(&[vec![blank(at(1, 1)), cell]], &[]).texts[0].x - 64;
        assert_eq!((at_x(centre(text(1, 2, "ab"))), at_x(centre(text(1, 2, "eleven char")))), (25, -7));
        let masked = WorkbookCell { shown: calc_skin::Shown { value: RawValue::Number { bits: 1_f64.to_bits() }, provenance: Provenance::Literal },
            ..text(1, 2, "1234567890.00") };
        assert_eq!(at_x(masked), 4);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_fills_borders_and_merged_cells_cover_the_grid_lines() {
        let edge = Some(CellBorder::Line { line: calc_skin::BorderLine::Medium, rgb: Some([9; 3]) });
        let filled = WorkbookCell { solid_fill: Some(FILL), borders: CellBorders { bottom: edge, ..Default::default() }, ..blank(at(1, 1)) };
        let list = draw(&[vec![filled, text(1, 2, "over both")], Vec::new()], &[Area(at(1, 2), at(2, 3))]);
        assert_eq!([(5, 5), (63, 5), (5, 17), (5, 18), (5, 19), (5, 20)].map(|(x, y)| seen(&list, x, y)),
            [Some(FILL), Some(FILL), Some(FILL), Some([9; 3]), Some([9; 3]), Some([255; 3])]);
        // Inside the merged area there is none, and at its end there is.
        assert_eq!([(127, 5), (100, 19), (191, 5), (100, 39)].map(|(x, y)| seen(&list, x, y)),
            [Some([255; 3]), Some([255; 3]), Some(GRID), Some(GRID)]);
        assert_eq!(list.texts[0].y, 35);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_a_value_that_waits_for_a_calculation_is_struck_through() {
        let stale = Provenance::Stale { since: Default::default(), cause: calc_skin::StaleCause::ManualMode };
        let struck = |provenance| {
            let cell = text(1, 1, "ab");
            let cell = WorkbookCell { shown: calc_skin::Shown { provenance, ..cell.shown }, ..cell };
            // The line stands four pixels over the baseline.
            seen(&draw(&[vec![cell]], &[]), 5, 11) == Some([0; 3])
        };
        assert_eq!([struck(stale), struck(Provenance::Literal)], [true, false]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_bars_icons_and_checkboxes_stand_under_the_text() {
        let marked = |row, mark| WorkbookCell { mark: Some(Box::new(mark)), ..text(row, 1, "ab") };
        let bar = calc_skin::DataBar { fraction: 1., rgb: [100, 100, 200], gradient: true, ..Default::default() };
        let icon = calc_skin::CellIcon { set: "3Flags".into(), index: 1 };
        let list = draw(&[
            vec![marked(1, calc_skin::CellMark { bar: Some(bar), ..Default::default() })],
            vec![marked(2, calc_skin::CellMark { icon: Some(icon.clone()), ..Default::default() })],
            vec![marked(3, calc_skin::CellMark { icon: Some(icon), hides_text: true, ..Default::default() })],
        ], &[]);
        let bar = [1, 30, 61].map(|x| seen(&list, x, 8).unwrap()[0]);
        assert!(bar[0] < 105 && (150..190).contains(&bar[1]) && bar[2] > 225, "{bar:?}");
        let art = |art| WorkbookCell { fill_art: Some(Box::new(art)), ..blank(at(1, 1)) };
        let list_of = |cell| draw(&[vec![cell]], &[]);
        let striped = list_of(art(FillArt::Pattern { pattern: calc_skin::FillPattern::HorizontalStripe, ink: Some([9; 3]), paper: Some(FILL) }));
        let origin = GridMetrics::default().header_h.round() as i32;
        let row = |y: i32| (y + origin).rem_euclid(4) < 2;
        assert!((0..20).all(|y| seen(&striped, 30, y) == Some(if row(y) { [9; 3] } else { FILL })));
        let falling = list_of(art(FillArt::Gradient { shape: GradientShape::Linear { degrees: 270. }, stops: vec![(0., [0; 3]), (1., [200; 3])] }));
        assert_eq!([0, 19].map(|y| seen(&falling, 30, y)), [Some([195; 3]), Some([5; 3])]);
        // The text beside an icon starts after it, and there is none where the rule hides it.
        assert_eq!(list.texts.iter().map(|text| (text.x, text.y)).collect::<Vec<_>>(), [(2, 15), (18, 35)]);
        assert_eq!(list.pictures.iter().map(|picture| (picture.at, picture.drawing.width)).collect::<Vec<_>>(),
            [(Bounds(1, 22, 17, 38), 16), (Bounds(1, 42, 17, 58), 16)]);
        assert!(list.pictures[0].drawing.source.starts_with("data:image/svg+xml,"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_what_the_painter_does_not_draw_stays_the_tables() {
        // Text that may run over the empty cells beside it leaves those too.
        for cell in [
            WorkbookCell { alignment: calc_skin::CellAlignment { rotation: 45, ..Default::default() }, ..text(1, 1, "turned") },
            text(1, 1, "ابجد"),
        ] {
            let list = draw(&[vec![cell]], &[]);
            assert!(list.texts.is_empty());
            assert_eq!([seen(&list, 5, 5), seen(&list, 63, 19), seen(&list, 64, 5)], [None; 3]);
        }
    }
}
