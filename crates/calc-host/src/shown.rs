//! A cell's formula as the formula bar shows it.

use calc_doc_model::value::CellKey;
use calc_doc_model::{CellInput, FormulaForm, FormulaText, ModelRoot, NameScope};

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
    model.definitions().data_table_containing(at).map(|table| calc_engine::shown_call(table))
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

fn file_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The text of a formula, without its `=`, with the workbook's own names that it reads after a sheet without such a name,
/// or after the workbook, as a file has them (`[0]!Rate`); `None` when nothing changes. `has` says which names there are.
pub(crate) fn stored_workbook_names(model: &ModelRoot, text: &str, has: &dyn Fn(NameScope, &str) -> bool) -> Option<String> {
    let own = |before: &str, name: &str| {
        let sheet = model.sheets().iter().find(|sheet| calc_doc_model::value::workbook_names_equal(&sheet.name().text().to_string_lossy(), before));
        has(NameScope::Workbook, name) && match sheet {
            Some(sheet) => !has(NameScope::Sheet(sheet.id()), name),
            None => model.definitions().workbook_name().is_some_and(|own| calc_doc_model::value::workbook_names_equal(file_of(own), before)),
        }
    };
    calc_fml::reference::stored_workbook_names(&format!("={text}"), &own).map(|text| text[1..].to_owned())
}

/// The formula `shown` with the names of the other workbooks in place of the numbers a file has for them:
/// `[Book2.xlsx]Sheet1!A1` while that workbook is open, `'C:\Data\[Book2.xlsx]Sheet1'!A1` while it is closed.
pub(crate) fn book_names(model: &ModelRoot, shown: String) -> String {
    let book = |number| {
        let book = model.definitions().external_book(number)?;
        Some((book.folder.clone().unwrap_or_default(), book.file_name.clone()?))
    };
    let shown = match model.definitions().workbook_name() {
        Some(own) => calc_fml::reference::shown_workbook_names(&shown, file_of(own)).unwrap_or(shown),
        None => shown,
    };
    calc_fml::array_form::with_book_names(&shown, &book).unwrap_or(shown)
}

impl crate::HostState {
    /// [`shown_formula`] with the functions of the loaded add-ins under their own names.
    pub fn shown_formula(&self, at: CellKey) -> Option<String> {
        shown_formula(&self.model, at).map(|shown| self.own_add_in_names(shown))
    }

    /// [`shown_formula_text`] with the functions of the loaded add-ins under their own names.
    pub fn shown_formula_text(&self, at: CellKey, stored: &str) -> String {
        self.own_add_in_names(shown_formula_text(&self.model, at, stored))
    }

    /// The formula of the cell `at` when `text` is what it shows, and shows more than is stored: the `@` of an ordinary
    /// formula, or a linked workbook by its file. An error such as #CALC! too, whose text is no entry for one.
    pub(crate) fn as_shown(&self, at: CellKey, text: &str) -> Option<CellInput> {
        if let Some(CellInput::Error(code)) = self.model.cell(at) {
            return (code.excel_spelling() == text).then_some(CellInput::Error(*code));
        }
        let input @ Some(CellInput::Formula(formula)) = self.model.cell(at) else { return None };
        if !text.contains(['@', '[']) || self.model.array_containing(at).is_some() || self.shown_formula(at).as_deref() != Some(text) {
            return None;
        }
        let more = book_names(&self.model, shown_without_intersections(&self.model, at, &crate::search::entry_text(input))) != text
            || !calc_fml::array_form::numbered_books(&format!("={}", formula.text().to_string_lossy())).is_empty();
        let held = FormulaText::with_form(formula.text().clone(), formula.form()).ok()?;
        more.then_some(CellInput::Formula(held))
    }

    /// A formula without the `_xll.` that the model and a file write before a loaded XLL's functions.
    pub(crate) fn own_add_in_names(&self, shown: String) -> String {
        let loaded = |name: &str| self.functions.xll_function(name).is_some();
        calc_fml::assist::shown_add_in_calls(&shown, &loaded).unwrap_or(shown)
    }
}

/// An entered formula with `_xll.` before the functions of the loaded XLLs, as Excel saves it; `None` when it calls none.
pub(crate) fn stored_add_in_calls(functions: &calc_fml::CallableTable, formula: &FormulaText) -> Option<FormulaText> {
    let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
    let own = |name: &str| functions.xll_function(name).map(str::to_owned);
    let written = calc_fml::assist::stored_add_in_calls(&format!("={text}"), &own)?;
    retexted(formula, &written[1..])
}

/// Stored formula text as Excel shows it, without the `@` an ordinary formula shows.
pub(crate) fn shown_without_intersections(model: &ModelRoot, at: CellKey, stored: &str) -> String {
    calc_fml::assist::display_formula_in(stored, own_table(model, at))
}

/// The ordinary formula `shown` in the cell `at` with an `@` at each place that takes one value from several;
/// `None` when that is not known for all of it.
pub(crate) fn explicit_intersections(model: Option<&ModelRoot>, at: CellKey, shown: &str) -> Option<String> {
    let Some(model) = model else {
        return calc_fml::eval::explicit_legacy_intersections(shown, |_| None);
    };
    intersections_with(model, at, shown, &|name| match model.cell(at) {
        Some(CellInput::Formula(formula)) => formula.settled_name(name),
        _ => None,
    })
}

/// [`explicit_intersections`] where `settled` says which names show an `@` whatever they stand for.
pub(crate) fn intersections_with(model: &ModelRoot, at: CellKey, shown: &str, settled: &dyn Fn(&str) -> Option<bool>) -> Option<String> {
    calc_fml::eval::explicit_legacy_intersections(shown, |name| {
        settled(name).or_else(|| names_intersection(model, at, name))
    })
}

/// `formula` as an ordinary one entered in the cell `at`, with the `@` that Excel then writes into its LAMBDA bodies.
pub(crate) fn entered_ordinary(model: &ModelRoot, at: CellKey, formula: &FormulaText) -> FormulaText {
    let marked = calc_fml::eval::with_lambda_intersections(&formula.text().to_string_lossy(), |name| names_intersection(model, at, name));
    let text = marked.map_or_else(|| formula.text().clone(), |text| calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect()));
    FormulaText::with_form(text, FormulaForm::Legacy).expect("a formula has a text")
}

fn names_intersection(model: &ModelRoot, at: CellKey, name: &str) -> Option<bool> {
    let names = model.definitions().name_table();
    let node = names.lookup(NameScope::Sheet(at.sheet()), name).or_else(|| names.lookup(NameScope::Workbook, name))?;
    calc_fml::eval::name_shows_intersection(&node.definition().formula)
}

/// Only the table references of a formula shown in the cell `at`, as Excel shows them.
pub(crate) fn table_references(model: &ModelRoot, at: CellKey, shown: String) -> String {
    calc_fml::assist::display_table_references(&shown, own_table(model, at)).unwrap_or(shown)
}

/// The text of a formula, without its `=`, with its references as Excel writes them; `None` when nothing changes.
pub(crate) fn written_references(model: &ModelRoot, text: &str) -> Option<String> {
    let sheet = |name: &str| {
        let names = model.sheets().iter().map(|sheet| sheet.name().text().to_string_lossy());
        names.into_iter().find(|own| calc_doc_model::value::workbook_names_equal(own, name))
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

pub(crate) fn retexted(formula: &FormulaText, text: &str) -> Option<FormulaText> {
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
