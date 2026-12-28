//! What a person calls the cells of a block that has no name: the text beside or above them on the worksheet.

use super::*;
use crate::model::{Item, Role};
use calc_skin::{RawValue, WorkbookCell};
use std::collections::BTreeMap;

/// How far from the cells their text can stand.
const REACH: u32 = 12;

fn cells(area: Area, rows: std::ops::RangeInclusive<u32>, columns: std::ops::RangeInclusive<u32>) -> Option<Area> {
    let at = |row: u32, column: u32| Key(area.0.0, area.0.1, row, column);
    (rows.start() <= rows.end() && columns.start() <= columns.end()).then(|| Area(at(*rows.start(), *columns.start()), at(*rows.end(), *columns.end())))
}

/// The cells to look in, the likely place first: to the left of cells in one row, above cells in one column, and
/// at the top left corner of the rest.
pub(super) fn places(item: &Item) -> Vec<Area> {
    let Area(Key(_, _, top, left), Key(_, _, bottom, right)) = item.area;
    let beside = || (left > 1).then(|| cells(item.area, top..=top, left.saturating_sub(REACH).max(1)..=left - 1)).flatten();
    let above = || (top > 1).then(|| cells(item.area, top.saturating_sub(REACH).max(1)..=top - 1, left..=left)).flatten();
    let corner = || cells(item.area, top.saturating_sub(2).max(1)..=top, left.saturating_sub(1).max(1)..=left);
    let found = match item.role {
        _ if item.name.is_some() => vec![],
        Role::Sheet | Role::Table => vec![],
        Role::Region => vec![corner()],
        _ if top == bottom && left == right => vec![beside()],
        _ if top == bottom => vec![beside()],
        _ if left == right => vec![above()],
        _ => vec![corner()],
    };
    found.into_iter().flatten().collect()
}

/// The text of the nearest cell there that holds one.
pub(super) fn read(item: &Item, values: &BTreeMap<Key, WorkbookCell>) -> Option<String> {
    let far = |at: &Key| {
        let (down, across) = (item.area.0.2.abs_diff(at.2), item.area.0.3.abs_diff(at.3));
        // A heading of a closed part stands highest; anything else has its text next to it.
        if item.role == Role::Region { (at.2, at.3) } else { (down, across) }
    };
    places(item).into_iter().find_map(|area| {
        values.values()
            .filter(|cell| contains(area, cell.at) && matches!(cell.shown.value, RawValue::Text(_)) && !cell.text.trim().is_empty())
            .min_by_key(|cell| far(&cell.at))
            .map(|cell| cell.text.trim().to_owned())
    })
}
