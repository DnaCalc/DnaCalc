//! The commands about the table under the selection: Home's Insert, Delete and Clear Rules menus, and the Table Design
//! tab.

use calc_skin::grid::{Area, Key};
use calc_skin::{ClearWhat, ModelChange, Stamp, TableEdit, TableOption, TableShift};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::dialogs::table_design::selected_table;
use dna_kit::{Live, Session, ViewCommand};

use serde_json::json;

use super::{Direction, GridMetrics, containing_table, model_batch, next_cell, select_cell_or_merge, selected_areas};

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

fn design(session: Session, label: &str, change: TableEdit) -> Result<(), String> {
    let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select a cell of a table.")?;
    session.submit(model_batch(stamp, label, ModelChange::ChangeTable { at, change }));
    Ok(())
}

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
    let mut commands: Vec<ViewCommand> = SHIFTS.into_iter().map(|(id, label, shift)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let areas = selected_areas(session);
            let [selected] = areas[..] else { return Err("Select one range of a table.".into()) };
            let stamp = session.stamp().ok_or("Select cells of a table.")?;
            session.submit(model_batch(stamp, label, ModelChange::ShiftTable { selected, shift }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Table(Some(shift)))
    }).collect();
    commands.push(
        ViewCommand::new(view, "grid.clear-table-rules", "Clear Rules from This Table", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select a cell of a table.")?;
            let Live::Ready(geometry) = session.worksheet_geometry() else {
                return Err("The worksheet is still loading.".into());
            };
            let (whole, _) = *containing_table(Area(at, at), &geometry.body).ok_or("Select a cell of a table.")?;
            let change = ModelChange::Clear { areas: vec![whole], what: ClearWhat::ConditionalRules };
            session.submit(model_batch(stamp, "Clear Rules from This Table", change));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Table(None)),
    );
    commands.push(
        ViewCommand::new(view, "grid.table-name", "Table Name", &[], move |invocation| {
            let name = invocation.args.as_str().ok_or("Enter a name for the table.")?.trim().to_owned();
            if selected_table(session).is_some_and(|table| table.name == name) {
                return Ok(());
            }
            design(session, "Table Name", TableEdit::Rename(name))
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::TableName),
    );
    commands.extend(OPTIONS.into_iter().map(|(id, label, option)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let table = selected_table(session).ok_or("Select a cell of a table.")?;
            design(session, label, TableEdit::Set { option, on: !table.options.contains(&option) })
        })
        .when("mode:ready && writable")
        .state(StateBinding::TableOption(option))
    }));
    commands.push(
        ViewCommand::new(view, "grid.table-style-clear", "Clear", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select a cell of a table.")?;
            session.submit(model_batch(stamp, "Table Style", ModelChange::StyleTable { at, style: String::new() }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Table(None)),
    );
    commands
}
