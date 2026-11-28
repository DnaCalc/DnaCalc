//! Data-edge navigation over the host's authored and calculated occupied areas.

use crate::HostState;
use calc_skin::grid::Direction;
use calc_value::{CellKey, MAX_COLUMNS, MAX_ROWS};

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
    let runs = host
        .occupied_areas(sheet)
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
        .collect();
    let to = end_of_line(runs, at, forward, limit);
    let (row, column) = if vertical {
        (to, start.column())
    } else {
        (start.row(), to)
    };
    CellKey::new(sheet, row, column).expect("data-edge coordinates are on the source worksheet")
}

/// Where Ctrl+arrow lands along one line: `runs` are the occupied spans (start, end), `at` the start position,
/// `forward` the direction, `limit` the last position (or 1 going backwards).
fn end_of_line(mut runs: Vec<(u32, u32)>, at: u32, forward: bool, limit: u32) -> u32 {
    runs.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (start, end) in runs {
        match merged.last_mut() {
            Some(last) if start <= last.1.saturating_add(1) => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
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
