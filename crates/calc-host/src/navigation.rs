//! Data-edge navigation over the host's authored and calculated occupied areas.

use crate::HostState;
use calc_session_types::SheetBoundary;
use calc_session_types::grid::Direction;
use calc_value::{CellKey, GridArea, MAX_COLUMNS, MAX_ROWS};

/// Find a worksheet boundary for the active cell without changing the workbook.
pub fn sheet_boundary(host: &HostState, at: CellKey, boundary: SheetBoundary) -> Option<CellKey> {
    let sheet = at.sheet();
    let next = match boundary {
        SheetBoundary::RowStart | SheetBoundary::SheetStart => {
            let panes = host.model().definitions().frozen_panes(sheet);
            let (first_row, first_column) =
                panes.map_or((1, 1), |panes| (panes.rows() + 1, panes.columns() + 1));
            // Hidden rows and columns are passed over: with column A hidden Ctrl+Home goes to B1 (Excel 16.0.20729).
            let first = host.on_to_visible(CellKey::new(sheet, first_row, first_column).ok()?)?;
            (if boundary == SheetBoundary::RowStart { at.row() } else { first.row() }, first.column())
        }
        SheetBoundary::UsedEnd => {
            return host
                .used_end(sheet)
                .or_else(|| CellKey::new(sheet, 1, 1).ok());
        }
        SheetBoundary::RowEnd => {
            let row = at.row();
            let column = host
                .occupied_areas(sheet)
                .iter()
                .filter(|area| area.first().row() <= row && row <= area.last().row())
                .map(|area| area.last().column())
                .max()
                .unwrap_or(at.column());
            (row, column)
        }
    };
    CellKey::new(sheet, next.0, next.1).ok()
}

/// Find the end of the current occupied run, the next cell across a gap, or the sheet edge.
pub fn data_edge(host: &HostState, start: CellKey, direction: Direction) -> CellKey {
    let vertical = matches!(direction, Direction::Up | Direction::Down);
    let forward = matches!(direction, Direction::Down | Direction::Right);
    let (at, limit) = if vertical {
        (start.row(), MAX_ROWS)
    } else {
        (start.column(), MAX_COLUMNS)
    };
    let sheet = start.sheet();
    let to = end_of_line(occupied_line(host, start, vertical), at, forward, limit);
    let (row, column) = if vertical {
        (to, start.column())
    } else {
        (start.row(), to)
    };
    CellKey::new(sheet, row, column).expect("data-edge coordinates are on the source worksheet")
}

/// The occupied vertical runs that meet the active cell or immediately adjoin it.
pub fn adjacent_column_area(host: &HostState, at: CellKey) -> GridArea {
    let row = at.row();
    let (top, bottom) = merge_runs(occupied_line(host, at, true))
        .into_iter()
        .filter(|(first, last)| *first <= row + 1 && last.saturating_add(1) >= row)
        .fold((row, row), |(top, bottom), (first, last)| {
            (top.min(first), bottom.max(last))
        });
    let key =
        |row| CellKey::new(at.sheet(), row, at.column()).expect("coordinates are on the worksheet");
    GridArea::new(key(top), key(bottom)).expect("the extent is in one column")
}

fn occupied_line(host: &HostState, start: CellKey, vertical: bool) -> Vec<(u32, u32)> {
    host.occupied_areas(start.sheet())
        .into_iter()
        .filter_map(|area| {
            let first = area.first();
            let last = area.last();
            if vertical {
                (first.column() <= start.column() && start.column() <= last.column())
                    .then_some((first.row(), last.row()))
            } else {
                (first.row() <= start.row() && start.row() <= last.row())
                    .then_some((first.column(), last.column()))
            }
        })
        .collect()
}

fn merge_runs(mut runs: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    runs.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (start, end) in runs {
        match merged.last_mut() {
            Some(last) if start <= last.1.saturating_add(1) => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Where Ctrl+arrow lands along one line: `runs` are the occupied spans (start, end), `at` the start position,
/// `forward` the direction, `limit` the last position (or 1 going backwards).
fn end_of_line(runs: Vec<(u32, u32)>, at: u32, forward: bool, limit: u32) -> u32 {
    let merged = merge_runs(runs);
    let occupied = |position: u32| {
        merged
            .iter()
            .find(|(s, e)| *s <= position && position <= *e)
            .copied()
    };
    let next = if forward {
        at.checked_add(1).filter(|n| *n <= limit)
    } else {
        at.checked_sub(1).filter(|n| *n >= 1)
    };
    if let (Some(run), Some(next)) = (occupied(at), next) {
        if occupied(next).is_some() {
            return if forward { run.1 } else { run.0 };
        }
    }
    if forward {
        merged
            .iter()
            .find(|(s, _)| *s > at)
            .map_or(limit, |(s, _)| *s)
    } else {
        merged
            .iter()
            .rev()
            .find(|(_, e)| *e < at)
            .map_or(1, |(_, e)| *e)
    }
}
