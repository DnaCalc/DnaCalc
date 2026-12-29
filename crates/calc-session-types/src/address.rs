//! Shared address labels and sheet-name quoting, moved intact from the shared formula UI.
//! These are inspection and pointed-reference labels, with no workbook implementation.
use calc_value::{CellKey, GridArea, SheetId};

pub use calc_value::{column_letters, parse_address, quoted_sheet};

/// What names the sheets a label shows: a DNA OneCalc session names its own sheets, and DNA Calc
/// names a workbook's (dc-rif), so both label cells, areas and refusals with these functions.
pub trait SheetNames {
    /// The name of `sheet`, or `None` when there is no such sheet.
    fn sheet_name_of(&self, sheet: SheetId) -> Option<String>;
}

fn sheet_label(names: &(impl SheetNames + ?Sized), cell: CellKey) -> String {
    names
        .sheet_name_of(cell.sheet())
        .map_or_else(|| "(no sheet)".to_owned(), |name| quoted_sheet(&name))
}

/// A cell's label: `Sheet2!B3`, or `'Q2 Data'!B3` for a sheet name that needs quotes.
pub fn cell(names: &(impl SheetNames + ?Sized), cell: CellKey) -> String {
    format!(
        "{}!{}{}",
        sheet_label(names, cell),
        column_letters(cell.column()),
        cell.row()
    )
}

/// An area's label: `Sheet1!A1:A3`, or a cell's label for one cell.
pub fn area(names: &(impl SheetNames + ?Sized), area: GridArea) -> String {
    format!("{}!{}", sheet_label(names, area.first()), local_area(area))
}

/// An area on the current worksheet, using one A1 label when it holds a single cell.
pub fn local_area(area: GridArea) -> String {
    let first = area.first();
    let last = area.last();
    let start = format!("{}{}", column_letters(first.column()), first.row());
    if first == last {
        return start;
    }
    format!("{start}:{}{}", column_letters(last.column()), last.row())
}

#[cfg(test)]
mod tests {
    use super::quoted_sheet;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sheet_names_that_need_quotes_are_quoted() {
        for (name, text) in [
            ("Sheet1", "Sheet1"),
            ("Data_2024", "Data_2024"),
            ("Totals1", "Totals1"),
            ("Summary", "Summary"),
            ("Revenue2024", "Revenue2024"),
            ("Summary.1", "Summary.1"),
            (
                "SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS",
                "SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS",
            ),
            ("XFD1048576", "'XFD1048576'"),
            ("XFE1", "XFE1"),
            ("A1048577", "A1048577"),
            ("my.sheet", "my.sheet"),
            ("Q2 Data", "'Q2 Data'"),
            ("It's", "'It''s'"),
            ("2024", "'2024'"),
            ("A1", "'A1'"),
            ("xfd1048576", "'xfd1048576'"),
            ("R1C1", "'R1C1'"),
            ("R", "'R'"),
            ("c", "'c'"),
            ("Résumé", "'Résumé'"),
            ("a-b", "'a-b'"),
        ] {
            assert_eq!(quoted_sheet(name), text, "{name}");
        }
    }
}

/// A cell address without a worksheet qualifier.
pub fn address(row: u32, column: u32) -> String {
    format!("{}{row}", column_letters(column))
}
