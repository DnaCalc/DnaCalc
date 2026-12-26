//! What-if data tables (Data > What-If Analysis > Data Table, `Range.Table`; dc-1u7pt).

use crate::{CellEdit, HostState};
use calc_doc_model::{DataTable, DataTableInputs};
use calc_value::{CellKey, GridArea};

/// The edits that make a data table of `area`: its first row and first column hold the values and
/// the formulas, and the table fills the cells below and to the right of them. The values of the
/// first row go into `row_input`, those of the first column into `column_input`; at least one is
/// given. Both are cells of the table's own sheet
/// (support.microsoft.com, "Calculate multiple results by using a data table").
pub fn prepare_data_table(
    host: &HostState,
    area: GridArea,
    row_input: Option<CellKey>,
    column_input: Option<CellKey>,
) -> Result<Vec<CellEdit>, String> {
    const INPUT: &str = "Input cell reference is not valid.";
    let (first, last) = (area.first(), area.last());
    let sheet = area.sheet();
    // One row or one column has nothing to fill.
    let filled = CellKey::new(sheet, first.row() + 1, first.column() + 1)
        .ok()
        .filter(|start| start.row() <= last.row() && start.column() <= last.column())
        .and_then(|start| GridArea::new(start, last).ok())
        .ok_or("Select the cells that hold the formulas and the values, and the cells to fill.")?;
    let inputs = match (row_input, column_input) {
        (Some(row), Some(column)) => DataTableInputs::Both { row, column },
        (Some(row), None) => DataTableInputs::Row(row),
        (None, Some(column)) => DataTableInputs::Column(column),
        (None, None) => return Err(INPUT.into()),
    };
    if [row_input, column_input].into_iter().flatten().any(|input| input.sheet() != sheet || filled.contains(input)) {
        return Err(INPUT.into());
    }
    if host.model().definitions().merges(sheet).is_some_and(|merges| merges.iter().any(|merge| merge.intersection(filled).is_some())) {
        return Err("A data table cannot fill merged cells.".into());
    }
    if filled.cell_count() > DataTable::CELL_LIMIT {
        return Err(format!("DNA Calc cannot calculate a data table of more than {} cells.", DataTable::CELL_LIMIT));
    }
    let table = DataTable::new(filled, inputs).ok_or(INPUT)?;
    Ok(vec![CellEdit::SetDataTable(table)])
}
