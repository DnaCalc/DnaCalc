//! Where a key leads on a worksheet: one cell on, past hidden rows and columns and merged cells, along a selection
//! that grows or shrinks, and from cell to cell inside one. No drawing and no workbook: every view of a worksheet,
//! in a page or in a terminal, moves by these rules.

use calc_skin::grid::{Area, Direction, Key};
use calc_skin::metrics::GridMetrics;
use calc_skin::{Selection, SourceRef, WorksheetGeometry};

pub const LAST_ROW: u32 = 1_048_576;
pub const LAST_COLUMN: u32 = 16_384;

/// One coordinate step from `at`, staying on the sheet.
pub fn step(at: Key, rows: i64, columns: i64) -> Key {
    let Key(sheet, generation, row, column) = at;
    let row = (i64::from(row) + rows).clamp(1, i64::from(LAST_ROW)) as u32;
    let column = (i64::from(column) + columns).clamp(1, i64::from(LAST_COLUMN)) as u32;
    Key(sheet, generation, row, column)
}

/// One step along a visible worksheet axis, retaining the cell at the sheet edge.
pub fn visible_step(at: Key, direction: Direction, layout: &GridMetrics) -> Key {
    let Key(sheet, generation, row, column) = at;
    let vertical = matches!(direction, Direction::Up | Direction::Down);
    let forward = matches!(direction, Direction::Down | Direction::Right);
    let (index, limit) = if vertical { (row, LAST_ROW) } else { (column, LAST_COLUMN) };
    let start = if forward { index.saturating_add(1) } else { index.saturating_sub(1) };
    if !(1..=limit).contains(&start) {
        return at;
    }
    let (next, visible) = if vertical {
        let next = layout.visible_row(start, forward, limit);
        (next, layout.height(next) > 0.0)
    } else {
        let next = layout.visible_col(start, forward, limit);
        (next, layout.width(next) > 0.0)
    };
    let in_direction = if forward { next >= start } else { next <= start };
    if !visible || !in_direction {
        return at;
    }
    if vertical { Key(sheet, generation, next, column) } else { Key(sheet, generation, row, next) }
}

pub fn merge_at(merges: &[Area], at: Key) -> Option<Area> {
    let cell = at.cell()?;
    merges.iter().copied().find(|area| area.area().is_some_and(|area| area.contains(cell)))
}

pub fn next_cell(at: Key, direction: Direction, layout: &GridMetrics, merges: &[Area]) -> Key {
    let mut edge = at;
    if let Some(Area(first, last)) = merge_at(merges, at) {
        match direction {
            Direction::Up => edge.2 = first.2,
            Direction::Down => edge.2 = last.2,
            Direction::Left => edge.3 = first.3,
            Direction::Right => edge.3 = last.3,
        }
    }
    let next = visible_step(edge, direction, layout);
    if next == edge { at } else { next }
}

// A shrinking side can cut a merge anywhere along its length, even when
// the moving corner itself is unmerged. Walk inward past every such cut.
// Each step advances toward the anchor, which must stay selected in full.
pub fn shift_corner(selected: Area, anchor: Key, direction: Direction, layout: &GridMetrics, merges: &[Area]) -> Key {
    let from = selected.opposite(anchor);
    let vertical = matches!(direction, Direction::Up | Direction::Down);
    let forward = matches!(direction, Direction::Down | Direction::Right);
    let axis = |k: Key| if vertical { k.2 } else { k.3 };
    let aligned = |mut k: Key| {
        if vertical { k.3 = from.3 } else { k.2 = from.2 }
        k
    };
    let fixed = merge_at(merges, anchor).unwrap_or(Area(anchor, anchor));
    let shrinking = if forward { axis(from) < axis(fixed.0) } else { axis(from) > axis(fixed.1) };
    if !shrinking {
        return next_cell(from, direction, layout, merges);
    }
    let mut edge = from;
    loop {
        let next = visible_step(edge, direction, layout);
        if next == edge {
            return from;
        }
        let cut = axis(next);
        if (forward && cut >= axis(fixed.0)) || (!forward && cut <= axis(fixed.1)) {
            // Hidden rows or columns can take a visible step beyond the anchor.
            return aligned(anchor);
        }
        let Some(&Area(first, last)) = merges.iter().find(|&&Area(first, last)| {
            if first.2 < selected.0.2 || last.2 > selected.1.2 || first.3 < selected.0.3 || last.3 > selected.1.3 {
                return false;
            }
            if forward {
                axis(first) < cut && cut <= axis(last)
            } else {
                axis(first) <= cut && cut < axis(last)
            }
        }) else {
            return next;
        };
        edge = aligned(if forward { last } else { first });
    }
}

pub fn rectangle(anchor: Key, to: Key) -> Area {
    Area(
        Key(anchor.0, anchor.1, anchor.2.min(to.2), anchor.3.min(to.3)),
        Key(anchor.0, anchor.1, anchor.2.max(to.2), anchor.3.max(to.3)),
    )
}

pub fn contains_cell(areas: &[Area], at: Key) -> bool {
    at.cell().is_some_and(|cell| {
        areas.iter().filter_map(|area| area.area()).any(|area| area.contains(cell))
    })
}

pub fn containing_table(selected: Area, geometry: &WorksheetGeometry) -> Option<&(Area, Option<Area>)> {
    let selected = selected.area()?;
    geometry.table_bounds.iter().find(|(whole, _)| {
        whole.area().is_some_and(|table| table.contains(selected.first()) && table.contains(selected.last()))
    })
}

/// Shift+Space selects the row within the table, then the complete worksheet row.
pub fn row_selection_columns(selected: Area, geometry: &WorksheetGeometry) -> (u32, u32) {
    let columns = (selected.0.3.min(selected.1.3), selected.0.3.max(selected.1.3));
    containing_table(selected, geometry).map(|(whole, _)| (whole.0.3, whole.1.3))
        .filter(|span| *span != columns)
        .unwrap_or((1, LAST_COLUMN))
}

/// Ctrl+Space grows a table column through the data body and the full table before the sheet.
pub fn column_selection_rows(selected: Area, geometry: &WorksheetGeometry) -> (u32, u32) {
    let sheet_rows = (1, LAST_ROW);
    let Some((whole, data)) = containing_table(selected, geometry) else {
        return sheet_rows;
    };
    let selected = (selected.0.2.min(selected.1.2), selected.0.2.max(selected.1.2));
    let whole = (whole.0.2, whole.1.2);
    if selected == whole {
        return sheet_rows;
    }
    data.map(|Area(first, last)| (first.2, last.2))
        .filter(|rows| *rows != selected)
        .unwrap_or(whole)
}

#[derive(Clone, Copy)]
pub enum Walk {
    Down,
    Up,
    Right,
    Left,
}

impl Walk {
    pub fn step(self, from: Key) -> Key {
        match self {
            Self::Down => step(from, 1, 0),
            Self::Up => step(from, -1, 0),
            Self::Right => step(from, 0, 1),
            Self::Left => step(from, 0, -1),
        }
    }

    pub fn direction(self) -> Direction {
        match self {
            Self::Down => Direction::Down,
            Self::Up => Direction::Up,
            Self::Right => Direction::Right,
            Self::Left => Direction::Left,
        }
    }

    /// Moves the active cell to the next cell inside a selection of several, past hidden rows and columns as in Excel.
    /// `false` when the selection is one cell or one merge, so that the key moves the selection itself.
    pub fn in_selection(self, selection: &mut Selection, layout: &GridMetrics, merges: &[Area]) -> bool {
        // A selection whose every cell is hidden has no place to go.
        const MOST: usize = 10_000;
        let began = selection.active;
        for _ in 0..MOST {
            if !self.in_cells(selection, merges) {
                return false;
            }
            let (Some(at), SourceRef::Cells { areas, .. }) = (selection.active, &selection.target) else { return true };
            let Area(from, to) = merge_at(merges, at).unwrap_or(Area(at, at));
            let row = layout.visible_row(from.2, true, to.2);
            let column = layout.visible_col(from.3, true, to.3);
            // With none visible that far these give one before.
            let (row_hidden, column_hidden) = (row < from.2 || layout.height(row) <= 0.0, column < from.3 || layout.width(column) <= 0.0);
            if !row_hidden && !column_hidden {
                return true;
            }
            // On to the last hidden cell of the run, so that the next step leaves it.
            let Some(Area(first, last)) = areas.iter().copied().find(|area| contains_cell(&[*area], at)) else { continue };
            let mut skipped = at;
            match self {
                Self::Down if column_hidden => skipped.2 = last.2,
                Self::Up if column_hidden => skipped.2 = first.2,
                Self::Right if row_hidden => skipped.3 = last.3,
                Self::Left if row_hidden => skipped.3 = first.3,
                Self::Down => skipped.2 = layout.visible_row(at.2, true, last.2).saturating_sub(1).max(at.2),
                Self::Up => skipped.2 = (layout.visible_row(at.2, false, last.2) + 1).clamp(first.2, at.2),
                Self::Right => skipped.3 = layout.visible_col(at.3, true, last.3).saturating_sub(1).max(at.3),
                Self::Left => skipped.3 = (layout.visible_col(at.3, false, last.3) + 1).clamp(first.3, at.3),
            }
            selection.active = Some(skipped);
        }
        selection.active = began;
        true
    }

    fn in_cells(self, selection: &mut Selection, merges: &[Area]) -> bool {
        let (Some(from), SourceRef::Cells { areas, .. }) = (selection.active, &selection.target) else {
            return false;
        };
        if matches!(areas.as_slice(), [area] if area.0 == area.1 || merges.contains(area)) {
            return false;
        }
        let Some(mut index) = areas.iter().position(|area| contains_cell(&[*area], from)) else {
            return false;
        };
        let mut cursor = from;
        // Walk anchor cells in row order for Tab and column order for Enter. A
        // covered run on a later row/column contains no stop, even in reverse.
        loop {
            let Area(first, last) = areas[index];
            let Key(sheet, generation, row, column) = cursor;
            let next = match self {
                Self::Down if row < last.2 => self.step(cursor),
                Self::Down if column < last.3 => Key(sheet, generation, first.2, column + 1),
                Self::Up if row > first.2 => self.step(cursor),
                Self::Up if column > first.3 => Key(sheet, generation, last.2, column - 1),
                Self::Right if column < last.3 => self.step(cursor),
                Self::Right if row < last.2 => Key(sheet, generation, row + 1, first.3),
                Self::Left if column > first.3 => self.step(cursor),
                Self::Left if row > first.2 => Key(sheet, generation, row - 1, last.3),
                Self::Down | Self::Right => {
                    index = (index + 1) % areas.len();
                    areas[index].0
                }
                Self::Up | Self::Left => {
                    index = (index + areas.len() - 1) % areas.len();
                    areas[index].1
                }
            };
            let Some(Area(anchor, end)) = merge_at(merges, next) else {
                selection.active = Some(next);
                return true;
            };
            // A partial selection supplied by another view may omit the anchor.
            if !contains_cell(&[areas[index]], anchor) {
                return false;
            }
            if next == anchor || matches!(self, Self::Left) && next.2 == anchor.2
                || matches!(self, Self::Up) && next.3 == anchor.3
            {
                selection.active = Some(anchor);
                return true;
            }
            cursor = next;
            let Area(start, limit) = areas[index];
            match self {
                Self::Right => cursor.3 = end.3.min(limit.3),
                Self::Left => cursor.3 = anchor.3,
                Self::Down => cursor.2 = end.2.min(limit.2),
                Self::Up => cursor.2 = anchor.2,
            }
            // Skip the other covered bands of a full-width or full-height merge.
            if matches!(self, Self::Right | Self::Left) && anchor.3 == start.3 && end.3 >= limit.3 {
                if matches!(self, Self::Left) {
                    selection.active = Some(anchor);
                    return true;
                }
                cursor.2 = end.2.min(limit.2);
            }
            if matches!(self, Self::Down | Self::Up) && anchor.2 == start.2 && end.2 >= limit.2 {
                if matches!(self, Self::Up) {
                    selection.active = Some(anchor);
                    return true;
                }
                cursor.3 = end.3.min(limit.3);
            }
        }
    }
}
