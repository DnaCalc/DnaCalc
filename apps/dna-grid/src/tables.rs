//! The commands about the table under the selection: Home's Insert, Delete and Clear Rules menus, and the Table Design
//! tab.

use calc_skin::grid::{Area, Key};
use calc_skin::{ModelChange, Stamp, TableOption, TableShift};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::{Live, Session, ViewCommand, edits};

use serde_json::json;

use super::{Direction, GridMetrics, containing_table, model_batch, next_cell, select_cell_or_merge};

const SHIFTS: [(&str, &str, TableShift); 6] = [
    ("grid.insert-table-rows", "Insert Table Rows Above", TableShift::RowsAbove),
    ("grid.insert-table-row-below", "Insert Table Row Below", TableShift::RowBelow),
    ("grid.insert-table-columns", "Insert Table Columns to the Left", TableShift::ColumnsLeft),
    ("grid.insert-table-column-right", "Insert Table Columns to the Right", TableShift::ColumnRight),
    ("grid.delete-table-rows", "Delete Table Rows", TableShift::DeleteRows),
    ("grid.delete-table-columns", "Delete Table Columns", TableShift::DeleteColumns),
];

const OPTIONS: [(&str, &str, TableOption); 7] = [
    ("grid.table-header-row", "Header Row", TableOption::HeaderRow),
    ("grid.table-total-row", "Total Row", TableOption::TotalRow),
    ("grid.table-banded-rows", "Banded Rows", TableOption::BandedRows),
    ("grid.table-first-column", "First Column", TableOption::FirstColumn),
    ("grid.table-last-column", "Last Column", TableOption::LastColumn),
    ("grid.table-banded-columns", "Banded Columns", TableOption::BandedColumns),
    ("grid.table-filter-button", "Filter Button", TableOption::FilterButton),
];

/// Tab from the last column of a table goes to the first cell of its next row, and from the last cell of its data to
/// that of a row it adds, also above the total row. Whether `at` is such a cell: elsewhere Tab only moves.
pub(super) fn next_row(session: Session, stamp: Option<Stamp>, at: Key, layout: &GridMetrics) -> bool {
    let Live::Ready(geometry) = session.worksheet_geometry() else { return false };
    let Some(Area(first, last)) = containing_table(Area(at, at), &geometry.body).and_then(|(_, data)| *data) else { return false };
    if at.3 != last.3 || !(first.2..=last.2).contains(&at.2) {
        return false;
    }
    if at.2 < last.2 {
        // The next row that is not hidden, as a filter does. A table has no merged cells.
        let next = next_cell(Key(at.0, at.1, at.2, first.3), Direction::Down, layout, &[]);
        let within = at.2 < next.2 && next.2 <= last.2;
        if within {
            select_cell_or_merge(session, next, &[]);
        }
        return within;
    }
    let next = Key(at.0, at.1, at.2 + 1, first.3);
    if session.context().read_only || dna_kit::dialogs::protection::sheet_protected(session) {
        return false;
    }
    let Some(stamp) = stamp else { return false };
    let change = ModelChange::ShiftTable { selected: Area(at, at), shift: TableShift::RowBelow };
    // The selection moves once the row is there: a change is refused when it moves while the change is on its way.
    session.submit_then(model_batch(stamp, "Insert Table Row Below", change), move || {
        select_cell_or_merge(session, next, &[]);
    });
    true
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let keyed = |id, label, chords: &[&'static str]| edits::command(view, session, id, label, chords);
    let edit = |id, label| keyed(id, label, &[]);
    SHIFTS.into_iter().map(|(id, label, shift)| edit(id, label).state(StateBinding::Table(Some(shift))))
        .chain([
            edit("grid.clear-table-rules", "Clear Rules from This Table").state(StateBinding::Table(None)),
            edit("grid.table-name", "Table Name").args(Args::Schema(json!({ "type": "string" }))).state(StateBinding::TableName),
        ])
        .chain(OPTIONS.into_iter().map(|(id, label, option)| {
            let chords: &[&'static str] = if option == TableOption::TotalRow { &["Ctrl+Shift+T"] } else { &[] };
            keyed(id, label, chords).state(StateBinding::TableOption(option))
        }))
        .chain([edit("grid.table-style-clear", "Clear").state(StateBinding::Table(None))])
        .collect()
}
