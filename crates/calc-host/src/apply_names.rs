//! Formulas > Define Name > Apply Names: references in formulas written as the names of their cells.

use crate::{CellEdit, HostState};
use calc_doc_model::value::{ExcelText, NameScope};
use calc_doc_model::{CellInput, FormulaText};
use calc_fml::reference::{FormulaAnchor, apply_names, named_area};
use calc_value::{CellKey, GridArea, SheetId};

fn same(one: &str, other: &str) -> bool {
    calc_doc_model::value::workbook_names_equal(one, other)
}

fn sheet_named(host: &HostState, name: &str) -> Option<SheetId> {
    host.model().sheets().iter().find(|sheet| same(&sheet.name().text().to_string_lossy(), name)).map(|sheet| sheet.id())
}

/// The defined name that stands for exactly the cell `at`, if there is one: one of its worksheet before one of the workbook.
pub fn name_of_cell(host: &HostState, at: CellKey) -> Option<String> {
    let home = FormulaAnchor::new(CellKey::new(at.sheet(), 1, 1).ok()?);
    let names = host.model().definitions().names().iter()
        .filter(|name| name.scope == NameScope::Sheet(at.sheet()) || name.scope == NameScope::Workbook)
        .filter(|name| named_area(&name.formula, home, &|name: &str| sheet_named(host, name)) == Some(GridArea::cell(at)));
    names.min_by_key(|name| name.scope == NameScope::Workbook).map(|name| name.name.clone())
}

/// The edits that write `names` in the formulas of `areas`, all on one worksheet, for the references that stand for
/// exactly their cells. With `absolute_only` the relative references stay. A name counts when it always refers to the
/// same cells: one absolute reference with its worksheet.
pub fn prepare_apply_names(
    host: &HostState,
    areas: &[GridArea],
    names: &[String],
    absolute_only: bool,
) -> Result<Vec<CellEdit>, String> {
    let sheet = areas.first().ok_or("Select the cells to apply names to")?.sheet();
    let sheet_named = |name: &str| sheet_named(host, name);
    let home = FormulaAnchor::new(CellKey::new(sheet, 1, 1).map_err(|_| "The worksheet is unavailable")?);
    // A name of the worksheet hides the workbook's name with the same spelling there.
    let seen: Vec<_> = host.model().definitions().names().iter()
        .filter(|name| name.scope == NameScope::Sheet(sheet) || name.scope == NameScope::Workbook).collect();
    let named: Vec<(GridArea, &str)> = seen.iter()
        .filter(|name| names.iter().any(|wanted| same(wanted, &name.name)))
        .filter(|name| name.scope != NameScope::Workbook
            || !seen.iter().any(|other| other.scope != NameScope::Workbook && same(&other.name, &name.name)))
        .filter_map(|name| Some((named_area(&name.formula, home, &sheet_named)?, name.name.as_str())))
        .collect();
    let mut edits = Vec::new();
    for (at, input) in host.model().sheet_cells(sheet).into_iter().flatten() {
        let CellInput::Formula(formula) = input else { continue };
        if !areas.iter().any(|area| area.contains(at)) {
            continue;
        }
        let Ok(source) = String::from_utf16(formula.text().utf16_code_units()) else { continue };
        let name = |area: GridArea| named.iter().find(|(cells, _)| *cells == area).map(|(_, name)| (*name).to_owned());
        let Some(next) = apply_names(&format!("={source}"), FormulaAnchor::new(at), &sheet_named, absolute_only, &name) else { continue };
        let next = ExcelText::from_utf16_code_units(next[1..].encode_utf16().collect());
        let formula = if formula.is_form_explicit() { FormulaText::with_form(next, formula.form()) } else { FormulaText::new(next) }
            .map_err(|_| "The formula is empty")?;
        edits.push(match host.model().definitions().arrays().find(|array| array.anchor() == at) {
            Some(array) => CellEdit::SetArray { array: *array, formula },
            None => CellEdit::Set { at, input: CellInput::Formula(formula) },
        });
    }
    if edits.is_empty() {
        return Err("Microsoft Excel cannot find any references to replace.".into());
    }
    Ok(edits)
}
