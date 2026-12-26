//! A cell's formula as the formula bar shows it.

use calc_doc_model::value::CellKey;
use calc_doc_model::{CellInput, DataTableInputs, FormulaForm, FormulaText, ModelRoot, NameScope};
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

/// Stored formula text, with its `=`, as Excel shows it in the cell `at`. The `@` of an ordinary formula is not
/// stored: `=@B1#` is held as `B1#` in the ordinary form, and shows its `@` (Excel 16.0.20625, dc-v3ikr.9,
/// dc-ro7b2).
pub fn shown_formula_text(model: &ModelRoot, at: CellKey, stored: &str) -> String {
    let shown = shown_without_intersections(model, at, stored);
    let ordinary = matches!(model.cell(at), Some(CellInput::Formula(formula))
        if formula.form() == FormulaForm::Legacy
            && stored.strip_prefix('=').is_some_and(|text| formula.text().to_string_lossy() == text))
        && model.array_containing(at).is_none();
    if !ordinary {
        return book_names(model, shown);
    }
    book_names(model, explicit_intersections(Some(model), at, &shown).unwrap_or(shown))
}

/// `formula` of a defined name as Excel shows it, with its `=`.
pub fn shown_name(model: &ModelRoot, formula: &str) -> String {
    book_names(model, format!("={}", formula.strip_prefix('=').unwrap_or(formula)))
}

/// The formula `shown` with the names of the other workbooks in place of the numbers a file has for them:
/// `[Book2.xlsx]Sheet1!A1` while that workbook is open, `'C:\Data\[Book2.xlsx]Sheet1'!A1` while it is closed.
pub(crate) fn book_names(model: &ModelRoot, shown: String) -> String {
    let book = |number| {
        let book = model.definitions().external_book(number)?;
        Some((book.folder.clone().unwrap_or_default(), book.file_name.clone()?))
    };
    calc_fml::array_form::with_book_names(&shown, &book).unwrap_or(shown)
}

/// Stored formula text as Excel shows it, without the `@` an ordinary formula shows.
pub(crate) fn shown_without_intersections(model: &ModelRoot, at: CellKey, stored: &str) -> String {
    calc_fml::assist::display_formula_in(stored, own_table(model, at))
}

/// The ordinary formula `shown` in the cell `at` with an `@` at each place that takes one value from several;
/// `None` when that is not known for all of it.
pub(crate) fn explicit_intersections(model: Option<&ModelRoot>, at: CellKey, shown: &str) -> Option<String> {
    calc_fml::eval::explicit_legacy_intersections(shown, |name| {
        let names = model?.definitions().name_table();
        names
            .lookup(NameScope::Sheet(at.sheet()), name)
            .or_else(|| names.lookup(NameScope::Workbook, name))
            .map(|node| node.definition().formula.as_str())
    })
}

/// Only the table references of a formula shown in the cell `at`, as Excel shows them.
pub(crate) fn table_references(model: &ModelRoot, at: CellKey, shown: String) -> String {
    calc_fml::assist::display_table_references(&shown, own_table(model, at)).unwrap_or(shown)
}

/// The text of a formula, without its `=`, with its references as Excel writes them; `None` when nothing changes.
pub(crate) fn written_references(model: &ModelRoot, text: &str) -> Option<String> {
    let sheet = |name: &str| {
        let names = model.sheets().iter().map(|sheet| sheet.name().text().to_string_lossy());
        names.into_iter().find(|own| own.chars().flat_map(char::to_uppercase).eq(name.chars().flat_map(char::to_uppercase)))
    };
    calc_fml::reference::written_references(&format!("={text}"), &sheet).map(|text| text[1..].to_owned())
}

/// A formula entered in the cell `at` with its references as Excel writes them, and its table references as a
/// file stores them.
pub(crate) fn stored_references(model: &ModelRoot, at: CellKey, formula: &FormulaText) -> Option<FormulaText> {
    let written = String::from_utf16(formula.text().utf16_code_units())
        .ok()
        .and_then(|text| written_references(model, &text))
        .and_then(|text| retexted(formula, &text));
    stored_tables(model, at, written.as_ref().unwrap_or(formula)).or(written)
}

fn retexted(formula: &FormulaText, text: &str) -> Option<FormulaText> {
    let text = calc_doc_model::value::ExcelText::from_utf16_code_units(text.encode_utf16().collect());
    if formula.is_form_explicit() {
        FormulaText::with_form(text, formula.form()).ok()
    } else {
        FormulaText::new(text).ok()
    }
}

/// A formula entered in the cell `at` with its table references as a file stores them.
fn stored_tables(model: &ModelRoot, at: CellKey, formula: &FormulaText) -> Option<FormulaText> {
    let tables = model.definitions().tables();
    if tables.is_empty() {
        return None;
    }
    let is_table = |name: &str| {
        tables.iter().any(|table| calc_doc_model::value::workbook_names_equal(&table.display_name, name))
    };
    let source = format!("={}", String::from_utf16(formula.text().utf16_code_units()).ok()?);
    let stored = calc_fml::reference::stored_table_references(&source, own_table(model, at), &is_table)?;
    retexted(formula, &stored[1..])
}
