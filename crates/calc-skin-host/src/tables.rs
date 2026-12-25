//! The Table Design tab: what one change of it does to the table at a cell.

use calc_host::value::CellKey;
use calc_host::{CellEdit, HostSession, HostState, TableChange, WorkbookCommand};
use calc_skin::{Refusal, TableEdit, TableOption};

use crate::grid_area;

pub(crate) fn prepare(session: &HostSession, host: &HostState, at: CellKey, change: &TableEdit) -> Result<Vec<CellEdit>, Refusal> {
    let excel = |reason: &str| Refusal::Excel { reason: reason.into() };
    let table = host.model().definitions().tables().iter().find(|table| table.area.contains(at))
        .ok_or_else(|| excel("Select a cell of a table."))?;
    let part = table.part.clone();
    let change = match change {
        TableEdit::Rename(name) => {
            // Excel takes a name here that a defined name could have, and that nothing else in the workbook has.
            let written = name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?'));
            if !written || calc_doc_model::table_display_name(name, |_| false) != *name {
                return Err(excel(
                    "The syntax of this name isn't correct. A name begins with a letter or underscore (_), has no spaces \
                     or other invalid characters, and is not the address of a cell.",
                ));
            }
            let same = |other: &str| calc_host::value::workbook_names_equal(other, name);
            let definitions = host.model().definitions();
            if definitions.names().iter().any(|other| same(&other.name))
                || definitions.tables().iter().any(|other| other.part != part && (same(&other.name) || same(&other.display_name)))
            {
                return Err(excel("The name already exists. Enter a unique name."));
            }
            TableChange::Rename { part, name: name.clone() }
        }
        TableEdit::Resize(area) => {
            let area = grid_area(*area)?;
            if area.sheet() != table.sheet || area.first().row() != table.area.first().row() || area.intersection(table.area).is_none() {
                return Err(excel(
                    "The range must be on the same worksheet, start in the row of the table's headers and overlap the table.",
                ));
            }
            TableChange::Resize { part, area }
        }
        TableEdit::ConvertToRange => TableChange::Convert { part },
        TableEdit::Set { option: TableOption::FilterButton, on } => {
            if table.filter.is_some() == *on {
                return Ok(Vec::new());
            }
            return calc_host::prepare_filter_toggle(host, table.area).map_err(|reason| excel(&reason));
        }
        TableEdit::Set { option, on } => {
            let look = &table.style;
            let set = |own: TableOption, now: bool| if own == *option { *on } else { now };
            TableChange::Options {
                part,
                headers: set(TableOption::HeaderRow, table.header_rows > 0),
                totals: set(TableOption::TotalRow, table.totals_rows > 0),
                style: look.name.clone().unwrap_or_default(),
                row_stripes: set(TableOption::BandedRows, look.row_stripes),
                column_stripes: set(TableOption::BandedColumns, look.column_stripes),
                first_column: set(TableOption::FirstColumn, look.first_column),
                last_column: set(TableOption::LastColumn, look.last_column),
            }
        }
    };
    let command = WorkbookCommand::Table { revision: host.revision().get(), change };
    session.prepare_workbook_command(command).map_err(crate::batch::refusal)
}
