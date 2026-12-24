//! The table under the active cell: its rows and columns, its options, its name and its style.

use super::{Edit, Given, Made, Make};
use crate::movement::containing_table;
use calc_skin::grid::{Area, Key};
use calc_skin::{ClearWhat, ModelChange, TableEdit, TableOption, TableShift, WorksheetGeometry};

pub(super) fn make(command: &str) -> Option<Make> {
    Some(match command {
        "grid.insert-table-rows" => |given| shift(given, TableShift::RowsAbove),
        "grid.insert-table-row-below" => |given| shift(given, TableShift::RowBelow),
        "grid.insert-table-columns" => |given| shift(given, TableShift::ColumnsLeft),
        "grid.insert-table-column-right" => |given| shift(given, TableShift::ColumnRight),
        "grid.delete-table-rows" => |given| shift(given, TableShift::DeleteRows),
        "grid.delete-table-columns" => |given| shift(given, TableShift::DeleteColumns),

        "grid.table-header-row" => |given| toggle(given, TableOption::HeaderRow),
        "grid.table-total-row" => |given| toggle(given, TableOption::TotalRow),
        "grid.table-banded-rows" => |given| toggle(given, TableOption::BandedRows),
        "grid.table-first-column" => |given| toggle(given, TableOption::FirstColumn),
        "grid.table-last-column" => |given| toggle(given, TableOption::LastColumn),
        "grid.table-banded-columns" => |given| toggle(given, TableOption::BandedColumns),
        "grid.table-filter-button" => |given| toggle(given, TableOption::FilterButton),

        "grid.table-name" => |given| {
            let name = given.args.as_str().ok_or("Enter a name for the table.")?.trim().to_owned();
            let at = given.cell(NO_TABLE)?;
            if (given.geometry)().is_some_and(|geometry| geometry.table_at(at).is_some_and(|table| table.name == name)) {
                return Ok(Edit::Nothing);
            }
            Ok(Edit::Change(ModelChange::ChangeTable { at, change: TableEdit::Rename(name) }))
        },
        // Elsewhere Excel asks for the range of a new table first.
        "grid.table-style" => |given| {
            let style = given.args.as_str().ok_or("Choose one of the list.")?.to_owned();
            let at = given.cell(super::TO_FORMAT)?;
            Ok(if whole(&read(given)?, at).is_some() {
                Edit::Change(ModelChange::StyleTable { at, style })
            } else {
                Edit::Ask("classic.create-table")
            })
        },
        "grid.table-style-clear" => |given| {
            Ok(Edit::Change(ModelChange::StyleTable { at: given.cell(NO_TABLE)?, style: String::new() }))
        },
        "grid.clear-table-rules" => |given| {
            let at = given.cell(NO_TABLE)?;
            let areas = vec![whole(&read(given)?, at).ok_or(NO_TABLE)?];
            Ok(Edit::Change(ModelChange::Clear { areas, what: ClearWhat::ConditionalRules }))
        },
        _ => return None,
    })
}

const NO_TABLE: &str = "Select a cell of a table.";

fn read(given: &Given) -> Result<WorksheetGeometry, &'static str> {
    (given.geometry)().ok_or("The worksheet is still loading.")
}

/// The whole table that holds a cell.
fn whole(geometry: &WorksheetGeometry, at: Key) -> Option<Area> {
    containing_table(Area(at, at), geometry).map(|(whole, _)| *whole)
}

fn shift(given: &Given, shift: TableShift) -> Made {
    Ok(Edit::Change(ModelChange::ShiftTable { selected: given.one("Select one range of a table.")?, shift }))
}

fn toggle(given: &Given, option: TableOption) -> Made {
    let at = given.cell(NO_TABLE)?;
    let geometry = (given.geometry)().ok_or(NO_TABLE)?;
    let on = !geometry.table_at(at).ok_or(NO_TABLE)?.options.contains(&option);
    Ok(Edit::Change(ModelChange::ChangeTable { at, change: TableEdit::Set { option, on } }))
}
