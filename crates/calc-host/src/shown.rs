//! A cell's formula as the formula bar shows it.

use calc_doc_model::value::CellKey;
use calc_doc_model::{CellInput, DataTableInputs, FormulaText, ModelRoot};
use calc_fml::reference::column_letters;

/// The name of the table whose area holds the cell.
pub(crate) fn own_table(model: &ModelRoot, at: CellKey) -> Option<&str> {
    let mut tables = model.definitions().tables().iter();
    tables.find(|table| table.area.contains(at)).map(|table| table.display_name.as_str())
}

/// The formula of the cell `at` as Excel shows it, with its `=`: a spill as `A1#`, the row of the
/// cell's own table as `[@Qty]`, and a cell a data table fills as `=TABLE(A2,A1)`. `None` for a
/// cell without a formula.
pub fn shown_formula(model: &ModelRoot, at: CellKey) -> Option<String> {
    if let input @ Some(CellInput::Formula(_)) = model.cell(at) {
        return Some(shown_formula_text(model, at, &crate::search::entry_text(input)));
    }
    let name = |cell: CellKey| format!("{}{}", column_letters(cell.column()), cell.row());
    // Excel 16.0.20625, engine case data-table: `=TABLE(A2,A1)`, `=TABLE(,A1)`.
    Some(match model.definitions().data_table_containing(at)?.inputs() {
        DataTableInputs::Row(row) => format!("=TABLE({},)", name(row)),
        DataTableInputs::Column(column) => format!("=TABLE(,{})", name(column)),
        DataTableInputs::Both { row, column } => format!("=TABLE({},{})", name(row), name(column)),
    })
}

/// Stored formula text, with its `=`, as Excel shows it in the cell `at`.
pub fn shown_formula_text(model: &ModelRoot, at: CellKey, stored: &str) -> String {
    calc_fml::assist::display_formula_in(stored, own_table(model, at))
}

/// Only the table references of a formula shown in the cell `at`, as Excel shows them.
pub(crate) fn table_references(model: &ModelRoot, at: CellKey, shown: String) -> String {
    calc_fml::assist::display_table_references(&shown, own_table(model, at)).unwrap_or(shown)
}

/// A formula entered in the cell `at` with its table references as a file stores them.
pub(crate) fn stored_tables(model: &ModelRoot, at: CellKey, formula: &FormulaText) -> Option<FormulaText> {
    let tables = model.definitions().tables();
    if tables.is_empty() {
        return None;
    }
    let is_table = |name: &str| {
        tables.iter().any(|table| calc_doc_model::value::workbook_names_equal(&table.display_name, name))
    };
    let source = format!("={}", String::from_utf16(formula.text().utf16_code_units()).ok()?);
    let stored = calc_fml::reference::stored_table_references(&source, own_table(model, at), &is_table)?;
    let text = calc_doc_model::value::ExcelText::from_utf16_code_units(stored[1..].encode_utf16().collect());
    if formula.is_form_explicit() {
        FormulaText::with_form(text, formula.form()).ok()
    } else {
        FormulaText::new(text).ok()
    }
}
