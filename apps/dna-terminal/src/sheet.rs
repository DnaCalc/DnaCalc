//! Which rows and columns stand where on the screen. A row is one line, whatever its height. A column is as many
//! characters wide as it is digits wide in the workbook's Normal font.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{WorksheetGeometry, worksheet_metrics};
use dna_skin_runtime::movement::{LAST_COLUMN, LAST_ROW};

/// The lines above the cells: the formula bar and the column headings.
pub(crate) const ABOVE: u16 = 2;
/// The lines below the cells: the sheet tabs and the status bar.
pub(crate) const BELOW: u16 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Column {
    pub index: u32,
    pub x: u16,
    /// The characters that are on the screen. The last column can be cut off.
    pub width: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub index: u32,
    pub y: u16,
}

pub(crate) struct Layout {
    pub sheet: Sheet,
    pub metrics: GridMetrics,
    pub merges: Vec<Area>,
    /// How wide the row headings are.
    pub heading: u16,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    /// Where the lines after the frozen columns and rows stand.
    pub frozen_x: Option<u16>,
    pub frozen_y: Option<u16>,
    /// The first scrolling row and column.
    pub first: (u32, u32),
    frozen: (u32, u32),
    digit: f64,
    size: (u16, u16),
}

impl Layout {
    pub fn new(geometry: &WorksheetGeometry, sheet: Sheet, scroll: Option<(u32, u32)>, size: (u16, u16)) -> Self {
        let metrics = worksheet_metrics(geometry);
        let mut layout = Self {
            sheet,
            merges: geometry.merges.clone(),
            heading: 0,
            columns: Vec::new(),
            rows: Vec::new(),
            frozen_x: None,
            frozen_y: None,
            first: (1, 1),
            frozen: (geometry.frozen_rows, geometry.frozen_columns),
            digit: geometry.default_digit_px.max(1.) / if geometry.show_formulas { 2. } else { 1. },
            size,
            metrics,
        };
        let place = scroll.unwrap_or((1, 1));
        layout.first = (
            layout.metrics.visible_row(place.0.clamp(layout.frozen.0 + 1, LAST_ROW), true, LAST_ROW),
            layout.metrics.visible_col(place.1.clamp(layout.frozen.1 + 1, LAST_COLUMN), true, LAST_COLUMN),
        );
        let end = size.1.saturating_sub(BELOW);
        let mut y = ABOVE;
        for index in layout.frozen_bands(true) {
            // A window too low for its frozen rows still shows one row that scrolls.
            if y + 2 >= end {
                break;
            }
            layout.rows.push(Row { index, y });
            y += 1;
        }
        if !layout.rows.is_empty() {
            layout.frozen_y = Some(y);
            y += 1;
        }
        let scrolling: Vec<u32> = layout.bands(true, layout.first.0).take(usize::from(end.saturating_sub(y))).collect();
        for index in scrolling {
            layout.rows.push(Row { index, y });
            y += 1;
        }
        let digits = layout.rows.last().map_or(1, |row| row.index.to_string().len()) as u16;
        layout.heading = digits.max(3) + 1;
        let mut x = layout.heading;
        for index in layout.frozen_bands(false) {
            let width = layout.width(index);
            if x + width + 10 >= size.0 {
                break;
            }
            layout.columns.push(Column { index, x, width });
            x += width;
        }
        if !layout.columns.is_empty() {
            layout.frozen_x = Some(x);
            x += 1;
        }
        let mut columns = Vec::new();
        for index in layout.bands(false, layout.first.1) {
            if x >= size.0 {
                break;
            }
            let width = layout.width(index).min(size.0 - x);
            columns.push(Column { index, x, width });
            x += width;
        }
        layout.columns.extend(columns);
        layout
    }

    /// The rows, or columns, that are not hidden, from `first` on.
    fn bands(&self, rows: bool, first: u32) -> impl Iterator<Item = u32> + '_ {
        let limit = if rows { LAST_ROW } else { LAST_COLUMN };
        let visible = move |at: u32| {
            let next = if rows { self.metrics.visible_row(at, true, limit) } else { self.metrics.visible_col(at, true, limit) };
            // At the end of the sheet the nearest visible one lies before.
            (next >= at && self.size_of(rows, next) > 0.).then_some(next)
        };
        std::iter::successors(visible(first), move |at| (*at < limit).then(|| visible(at + 1)).flatten())
    }

    /// The visible frozen rows, or columns, of which no screen has room for more than this.
    fn frozen_bands(&self, rows: bool) -> Vec<u32> {
        let frozen = if rows { self.frozen.0 } else { self.frozen.1 };
        self.bands(rows, 1).take_while(|index| *index <= frozen).take(self.size.0.max(self.size.1).into()).collect()
    }

    fn size_of(&self, rows: bool, index: u32) -> f64 {
        if rows { self.metrics.height(index) } else { self.metrics.width(index) }
    }

    /// The width of a column in characters: the digits that fit its pixels, and at least one.
    pub fn width(&self, column: u32) -> u16 {
        let pixels = self.metrics.width(column);
        if pixels <= 0. { 0 } else { (pixels / self.digit).round().clamp(1., 500.) as u16 }
    }

    /// Whether `after` is the next visible column of the sheet, with or without the frozen line between them.
    pub fn adjoin(&self, before: &Column, after: &Column) -> bool {
        self.bands(false, before.index + 1).next() == Some(after.index)
    }

    /// The cells on the screen, one area for each part between the frozen lines.
    pub fn areas(&self) -> Vec<Area> {
        let spans = |indexes: Vec<u32>, frozen: u32| -> Vec<(u32, u32)> {
            let (still, moving): (Vec<u32>, Vec<u32>) = indexes.into_iter().partition(|index| *index <= frozen);
            [still, moving].iter().filter_map(|part| Some((*part.first()?, *part.last()?))).collect()
        };
        let rows = spans(self.rows.iter().map(|row| row.index).collect(), self.frozen.0);
        let columns = spans(self.columns.iter().map(|column| column.index).collect(), self.frozen.1);
        let at = |row, column| Key(self.sheet.0, self.sheet.1, row, column);
        rows.iter().flat_map(|row| columns.iter().map(|column| Area(at(row.0, column.0), at(row.1, column.1)))).collect()
    }

    /// The first scrolling row and column that show `at` with the least movement.
    pub fn place_for(&self, at: Key) -> (u32, u32) {
        let mut place = self.first;
        let moving = self.rows.iter().filter(|row| row.index > self.frozen.0).count().max(1);
        if at.2 > self.frozen.0 {
            if at.2 < place.0 {
                place.0 = at.2;
            } else if self.rows.last().is_none_or(|row| at.2 > row.index) {
                place.0 = self.back(true, at.2, |taken, _| taken < moving);
            }
        }
        if at.3 > self.frozen.1 {
            let start = self.frozen_x.map_or(self.heading, |x| x + 1);
            let room = self.size.0.saturating_sub(start);
            let whole = |column: &Column| column.width == self.width(column.index);
            if at.3 < place.1 {
                place.1 = at.3;
            } else if !self.columns.iter().any(|column| column.index == at.3 && whole(column)) && at.3 != place.1 {
                let mut used = 0;
                place.1 = self.back(false, at.3, |_, column| {
                    used += self.width(column);
                    used <= room
                });
            }
        }
        place
    }

    /// Goes back from `last` over the visible bands as long as `fits` says so, and gives the first of them.
    fn back(&self, rows: bool, last: u32, mut fits: impl FnMut(usize, u32) -> bool) -> u32 {
        let least = 1 + if rows { self.frozen.0 } else { self.frozen.1 };
        let (mut first, mut at) = (last, last);
        for taken in 0.. {
            if !fits(taken, at) {
                break;
            }
            first = at;
            if at <= least {
                break;
            }
            let before = at - 1;
            at = if rows { self.metrics.visible_row(before, false, LAST_ROW) } else { self.metrics.visible_col(before, false, LAST_COLUMN) };
            if at > before || at < least {
                break;
            }
        }
        first
    }

    /// `rows` full screens on (negative: back) from the first scrolling row, or column.
    pub fn page(&self, rows: bool, forward: bool) -> (u32, usize) {
        let frozen = if rows { self.frozen.0 } else { self.frozen.1 };
        let shown = if rows {
            self.rows.iter().filter(|row| row.index > frozen).count()
        } else {
            self.columns.iter().filter(|column| column.index > frozen && column.width == self.width(column.index)).count()
        }.max(1);
        let first = if rows { self.first.0 } else { self.first.1 };
        (self.along(rows, first, forward, shown), shown)
    }

    /// The visible band `steps` on from `from`, or as far as the sheet goes. It never goes back over the frozen ones.
    pub fn along(&self, rows: bool, from: u32, forward: bool, steps: usize) -> u32 {
        if forward {
            return self.bands(rows, from).take(steps + 1).last().unwrap_or(from);
        }
        self.back(rows, from, |taken, _| taken <= steps)
    }

    /// The cell at a place on the screen.
    pub fn cell_at(&self, x: u16, y: u16) -> Option<Key> {
        let row = self.rows.iter().find(|row| row.y == y)?;
        let column = self.columns.iter().find(|column| (column.x..column.x + column.width).contains(&x))?;
        Some(Key(self.sheet.0, self.sheet.1, row.index, column.index))
    }

    /// Where the cell `at` is drawn, when it is on the screen: its line, its first character and its width.
    pub fn place_of(&self, at: Key) -> Option<(u16, Column)> {
        let row = self.rows.iter().find(|row| row.index == at.2)?;
        let column = self.columns.iter().find(|column| column.index == at.3)?;
        Some((row.y, *column))
    }
}
