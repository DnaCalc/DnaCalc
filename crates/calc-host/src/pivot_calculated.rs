//! Calculated fields of a PivotTable's records: value fields whose formula reads the sums of other fields. All tables on
//! the same cache have them (dc-2y7n7.1).
use crate::pivot::{changed_table, free_caption, new_value_field, place_values, relayout_all};
use crate::pivot_groups::{drop_fields, fill_records, mark_axes, tables};
use crate::{CellEdit, HostState};
use calc_doc_model::pivot::{PivotCache, PivotCacheField, PivotField, PivotState, PivotTable};
use calc_engine::pivot::{FormulaIssue, kept_formula};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotCalculatedEdit {
    /// A new field, which no table shows yet.
    Add { name: String, formula: String },
    /// Another formula for the calculated field of this number.
    Formula { field: usize, formula: String },
    Delete { field: usize },
}

pub(crate) const NAME_TAKEN: &str = "PivotTable field name already exists.";
pub(crate) const WRONG_FORMULA: &str = FormulaIssue::Wrong.text();

fn fail(why: &str) -> String {
    format!("{why} (dc-2y7n7.1)")
}

pub(crate) fn is_calculated(cache: &PivotCache, field: usize) -> bool {
    cache.fields.get(field).is_some_and(|field| field.attributes.contains_key("formula"))
}

/// What Excel refuses, and what is not modelled here.
fn told(issue: FormulaIssue) -> String {
    match issue {
        FormulaIssue::Wrong => WRONG_FORMULA.into(),
        FormulaIssue::NotModelled(why) => fail(why),
    }
}

/// The formula as Excel and the file keep it, without its equal sign.
fn bare(cache: &PivotCache, formula: &str) -> Result<String, String> {
    let formula = formula.trim();
    let formula = formula.strip_prefix('=').unwrap_or(formula).trim();
    if formula.is_empty() { Err(WRONG_FORMULA.into()) } else { kept_formula(cache, formula, |_| false).map_err(told) }
}

/// Every calculated field must still be readable, also those that use the one that changed.
fn readable(cache: &PivotCache) -> Result<(), String> {
    (0..cache.fields.len()).filter(|&field| is_calculated(cache, field))
        .try_for_each(|field| calc_engine::pivot::read_calculated_field(cache, field).map_err(told))
}

/// A calculated field as its window sends it: another formula, a new field, or none for a field to delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotCalculatedField {
    pub name: String,
    pub formula: Option<String>,
}

pub fn prepare_pivot_calculated(host: &HostState, table: &PivotTable, edit: &PivotCalculatedEdit) -> Result<Vec<CellEdit>, String> {
    changed(host, table, |state, cache| apply(state, cache, edit))
}

/// What the window Insert Calculated Field does with its OK: `table` shows the sum of each new field at once.
pub fn prepare_pivot_calculated_fields(host: &HostState, table: &PivotTable, fields: &[PivotCalculatedField]) -> Result<Vec<CellEdit>, String> {
    changed(host, table, |state, cache| {
        for PivotCalculatedField { name, formula } in fields {
            let known = cache.fields.iter().position(|field| field.attributes.contains_key("formula") && calc_value::workbook_names_equal(&field.name, name));
            let edit = match (known, formula.clone()) {
                (Some(field), Some(formula)) => PivotCalculatedEdit::Formula { field, formula },
                (Some(field), None) => PivotCalculatedEdit::Delete { field },
                (None, Some(formula)) => PivotCalculatedEdit::Add { name: name.clone(), formula },
                (None, None) => return Err(fail("There is no calculated field of this name")),
            };
            apply(state, cache, &edit)?;
            if matches!(edit, PivotCalculatedEdit::Add { .. }) {
                let table = changed_table(state, table)?;
                let names: Vec<_> = cache.fields.iter().map(|field| field.name.clone()).collect();
                show_sum(table, cache.fields.len() - 1, &names);
            }
        }
        Ok(())
    })
}

/// Puts the sum of a field after the other values.
fn show_sum(table: &mut PivotTable, field: usize, names: &[String]) {
    let taken: Vec<_> = table.data_fields.iter().filter_map(|data| data.name.clone()).collect();
    table.data_fields.push(new_value_field(field as u32, "sum", free_caption(format!("Sum of {}", names[field]), names, &taken)));
    table.fields[field].attributes.insert("dataField".into(), "1".into());
    if table.data_fields.len() == 2 {
        table.column_fields.push(-2);
    }
    place_values(table);
}

fn changed(
    host: &HostState,
    table: &PivotTable,
    change: impl FnOnce(&mut PivotState, &mut PivotCache) -> Result<(), String>,
) -> Result<Vec<CellEdit>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let pivots = host.model().definitions().pivots();
    relayout_all(host, pivots, table, None, |state, cache| {
        change(state, cache)?;
        readable(cache)?;
        fill_records(cache)
    })
}

fn apply(state: &mut PivotState, cache: &mut PivotCache, edit: &PivotCalculatedEdit) -> Result<(), String> {
    match edit {
        PivotCalculatedEdit::Add { name, formula } => {
            // Excel takes a name of one space too.
            if name.is_empty() || name.encode_utf16().count() > 255 {
                return Err(fail("Enter a name for the calculated field"));
            }
            // Neither a field nor a value field of a table has the name (Excel refuses `Sum of Amount` too).
            let captions = || state.tables().filter(|table| table.cache_id == cache.id).flat_map(|table| &table.data_fields).filter_map(|data| data.name.as_deref());
            if cache.fields.iter().map(|field| field.name.as_str()).chain(captions()).any(|taken| calc_value::workbook_names_equal(taken, name)) {
                return Err(NAME_TAKEN.into());
            }
            let formula = bare(cache, formula)?;
            cache.fields.push(PivotCacheField {
                name: name.clone(),
                shared_items: None,
                group: None,
                items: Vec::new(),
                unused_items: Vec::new(),
                formula_items: Vec::new(),
                attributes: [("name", name.as_str()), ("numFmtId", "0"), ("formula", formula.as_str()), ("databaseField", "0")]
                    .map(|(name, value)| (name.to_owned(), value.to_owned())).into(),
            });
            // As Excel's files have it: the field can only stand among the values.
            let attributes: BTreeMap<_, _> = ["dragToRow", "dragToCol", "dragToPage", "showAll", "defaultSubtotal"]
                .map(|name| (name.to_owned(), "0".to_owned())).into();
            for table in tables(state, cache.id) {
                table.fields.push(PivotField { attributes: attributes.clone(), ..PivotField::default() });
            }
        }
        PivotCalculatedEdit::Formula { field, formula } => {
            let formula = bare(cache, formula)?;
            let own = cache.fields.get_mut(*field).filter(|own| own.attributes.contains_key("formula")).ok_or_else(|| fail("The field is not a calculated one"))?;
            own.attributes.insert("formula".into(), formula);
        }
        PivotCalculatedEdit::Delete { field } => {
            if !is_calculated(cache, *field) {
                return Err(fail("The field is not a calculated one"));
            }
            // The other formulas keep their words with #NAME? in its place.
            for other in (0..cache.fields.len()).filter(|other| other != field && is_calculated(cache, *other)).collect::<Vec<_>>() {
                let formula = kept_formula(cache, &cache.fields[other].attributes["formula"], |gone| gone == *field).map_err(told)?;
                cache.fields[other].attributes.insert("formula".into(), formula);
            }
            drop_fields(state, cache, &BTreeSet::from([*field]));
            tables(state, cache.id).for_each(mark_axes);
        }
    }
    Ok(())
}
