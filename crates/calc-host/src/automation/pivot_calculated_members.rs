//! `PivotTable.CalculatedFields`, and what a calculated PivotField has of its own (dc-2y7n7.1).
use super::pivot_macros::{refused, unable};
use super::*;
use crate::pivot_calculated::{NAME_TAKEN, PivotCalculatedEdit, is_calculated, prepare_pivot_calculated};
use calc_doc_model::pivot::{PivotCache, PivotTable};
use calc_object_model::{PivotFieldKey, PivotFieldSet};

/// The calculated field that a source field or one of its value fields stands for.
fn calculated(table: &PivotTable, cache: &PivotCache, key: PivotFieldKey) -> Option<usize> {
    let field = match key {
        PivotFieldKey::Source(field) => field,
        PivotFieldKey::Data(place) => table.data_fields.get(place as usize)?.field,
        PivotFieldKey::Values => return None,
    } as usize;
    is_calculated(cache, field).then_some(field)
}

/// Excel's own message where it has one, and otherwise what is not modelled.
fn told(call: &Call<'_>, reason: String) -> AutoError {
    if reason == NAME_TAKEN { AutoError::excel(1004, reason) } else { refused(call)(reason) }
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_calculated(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("PivotTable", "CalculatedFields", Method, |m, t, c| {
            no_args(c)?;
            m.pivot_fields(t, c, PivotFieldSet::Calculated)
        });
        handlers.on("CalculatedFields", "_Default", Get, |m, t, c| m.pivot_fields(t, c, PivotFieldSet::Calculated));
        for member in ["Add", "_Add"] {
            handlers.on("CalculatedFields", member, Method, |m, t, c| {
                if !(2..=3).contains(&c.args.len()) {
                    return Err(geometry::bad_count());
                }
                // The third argument says how the formula is spelled. Here it is always as English of the United States writes it.
                let (name, formula) = (report::text_arg(c.arg(0))?, report::text_arg(c.arg(1))?);
                m.edit_table(t, c, |host, table| {
                    prepare_pivot_calculated(host, table, &PivotCalculatedEdit::Add { name: name.clone(), formula: formula.clone() }).map_err(|reason| told(c, reason))
                })?;
                let mut added = None;
                m.read_table_any(t, |_, table| {
                    added = table.fields.len().checked_sub(1);
                    Ok(AutoValue::Empty)
                })?;
                let added = added.ok_or_else(|| unable(c, "CalculatedFields"))?;
                m.field_reply(t, |_, _| Ok(PivotFieldKey::Source(added as u32)))
            });
        }
        for member in ["Formula", "StandardFormula"] {
            handlers.on("PivotField", member, Get, |m, t, c| m.read_field(t, c, |_, table, cache, key| {
                let field = calculated(table, cache, key).ok_or_else(|| unable(c, "PivotField"))?;
                Ok(AutoValue::text(&format!("={}", cache.fields[field].attributes["formula"])))
            }));
            handlers.on("PivotField", member, Put, |m, t, c| {
                let formula = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
                m.edit_field(t, c, |host, table, cache, key| {
                    let field = calculated(table, cache, key).ok_or_else(|| unable(c, "PivotField"))?;
                    prepare_pivot_calculated(host, table, &PivotCalculatedEdit::Formula { field, formula: formula.clone() }).map_err(|reason| told(c, reason))
                })
            });
        }
        handlers.on("PivotField", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.edit_field(t, c, |host, table, cache, key| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                if !is_calculated(cache, field as usize) {
                    return Err(AutoError::excel(1004, "Delete method of PivotField class failed"));
                }
                prepare_pivot_calculated(host, table, &PivotCalculatedEdit::Delete { field: field as usize }).map_err(|reason| told(c, reason))
            })
        });
    }
}
