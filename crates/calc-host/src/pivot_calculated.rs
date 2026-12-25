//! Calculated fields of a PivotTable's records: value fields whose formula reads the sums of other fields. All tables on
//! the same cache have them (dc-2y7n7.1).
use crate::pivot::relayout_all;
use crate::pivot_groups::{drop_fields, fill_records, mark_axes, tables};
use crate::{CellEdit, HostState};
use calc_doc_model::pivot::{PivotCache, PivotCacheField, PivotField, PivotTable};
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

fn fail(why: &str) -> String {
    format!("{why} (dc-2y7n7.1)")
}

pub(crate) fn is_calculated(cache: &PivotCache, field: usize) -> bool {
    cache.fields.get(field).is_some_and(|field| field.attributes.contains_key("formula"))
}

/// The formula as the file keeps it, without its equal sign.
fn bare(formula: &str) -> Result<String, String> {
    let formula = formula.trim();
    let formula = formula.strip_prefix('=').unwrap_or(formula).trim();
    if formula.is_empty() { Err(fail("Enter a formula for the calculated field")) } else { Ok(formula.to_owned()) }
}

/// Every calculated field must still be readable, also those that use the one that changed.
fn readable(cache: &PivotCache) -> Result<(), String> {
    (0..cache.fields.len()).filter(|&field| is_calculated(cache, field))
        .try_for_each(|field| calc_engine::pivot::read_calculated_field(cache, field).map_err(|issue| fail(&issue.detail)))
}

pub fn prepare_pivot_calculated(host: &HostState, table: &PivotTable, edit: &PivotCalculatedEdit) -> Result<Vec<CellEdit>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let pivots = host.model().definitions().pivots();
    relayout_all(host, pivots, table, None, |state, cache| {
        match edit {
            PivotCalculatedEdit::Add { name, formula } => {
                let name = name.trim();
                if name.is_empty() || name.encode_utf16().count() > 255 {
                    return Err(fail("Enter a name for the calculated field"));
                }
                if cache.fields.iter().any(|field| calc_value::workbook_names_equal(&field.name, name)) {
                    return Err(NAME_TAKEN.into());
                }
                cache.fields.push(PivotCacheField {
                    name: name.to_owned(),
                    shared_items: None,
                    group: None,
                    items: Vec::new(),
                    unused_items: Vec::new(),
                    formula_items: Vec::new(),
                    attributes: [("name", name), ("numFmtId", "0"), ("formula", &bare(formula)?), ("databaseField", "0")]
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
                let own = cache.fields.get_mut(*field).filter(|own| own.attributes.contains_key("formula")).ok_or_else(|| fail("The field is not a calculated one"))?;
                own.attributes.insert("formula".into(), bare(formula)?);
            }
            PivotCalculatedEdit::Delete { field } => {
                if !is_calculated(cache, *field) {
                    return Err(fail("The field is not a calculated one"));
                }
                drop_fields(state, cache, &BTreeSet::from([*field]));
                tables(state, cache.id).for_each(mark_axes);
            }
        }
        readable(cache)?;
        fill_records(cache)
    })
}
