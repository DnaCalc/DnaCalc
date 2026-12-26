//! `PivotTable.CalculatedFields` and `PivotField.CalculatedItems`, and what a calculated PivotField or PivotItem has of its
//! own (dc-2y7n7.1).
use super::pivot_macros::{cache_of, place_of, refused, unable};
use super::*;
use crate::pivot_calculated::{NAME_TAKEN, WRONG_FORMULA, PivotCalculatedEdit, is_calculated, prepare_pivot_calculated};
use calc_doc_model::pivot::{PivotCache, PivotTable};
use calc_object_model::{PivotFieldKey, PivotFieldSet, ReportItem};

/// The calculated field that a source field or one of its value fields stands for.
pub(super) fn calculated(table: &PivotTable, cache: &PivotCache, key: PivotFieldKey) -> Option<usize> {
    let field = match key {
        PivotFieldKey::Source(field) => field,
        PivotFieldKey::Data(place) => table.data_fields.get(place as usize)?.field,
        PivotFieldKey::Values => return None,
    } as usize;
    is_calculated(cache, field).then_some(field)
}

/// Excel gives no words of its own for a name that is in use.
fn told(call: &Call<'_>, reason: String) -> AutoError {
    match reason {
        reason if reason == NAME_TAKEN => nameless(),
        reason if crate::pivot_calculated::is_told(&reason) => AutoError::excel(1004, reason),
        reason => refused(call)(reason),
    }
}

fn nameless() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_calculated(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("PivotTable", "CalculatedFields", Method, |m, t, c| {
            no_args(c)?;
            m.pivot_fields(t, c, PivotFieldSet::Calculated)
        });
        handlers.on("CalculatedFields", "Item", Method, |m, t, c| {
            // Another error than PivotFields has for a name that it does not know.
            m.pivot_fields(t, c, PivotFieldSet::Calculated).map_err(|error| match error {
                AutoError::Excel { .. } => AutoError::excel(9, "Subscript out of range"),
                other => other,
            })
        });
        handlers.on("CalculatedFields", "_Default", Get, |m, t, c| m.pivot_fields(t, c, PivotFieldSet::Calculated));
        for member in ["Add", "_Add"] {
            handlers.on("CalculatedFields", member, Method, |m, t, c| {
                if !(2..=3).contains(&c.args.len()) {
                    return Err(geometry::bad_count());
                }
                // The third argument says how the formula is spelled. Here it is always as English of the United States writes it.
                let (name, formula) = (report::text_arg(c.arg(0))?, report::text_arg(c.arg(1))?);
                let mut wrong = false;
                m.edit_table(t, c, |host, table| {
                    match prepare_pivot_calculated(host, table, &PivotCalculatedEdit::Add { name: name.clone(), formula: formula.clone() }) {
                        // Excel adds nothing then and raises no error; the next use of the name does.
                        Err(reason) if reason == WRONG_FORMULA => {
                            wrong = true;
                            Ok(Vec::new())
                        }
                        done => done.map_err(|reason| told(c, reason)),
                    }
                })?;
                if wrong {
                    return Ok(AutoValue::Empty);
                }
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
                if let PivotFieldKey::Data(_) = key {
                    return Err(unable(c, "PivotField"));
                }
                let field = calculated(table, cache, key).ok_or_else(|| unable(c, "PivotField"))?;
                Ok(AutoValue::text(&format!("={}", cache.fields[field].attributes["formula"])))
            }));
            handlers.on("PivotField", member, Put, |m, t, c| {
                let formula = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
                m.edit_field(t, c, |host, table, cache, key| {
                    let Some(field) = calculated(table, cache, key) else {
                        // A column of the source takes a formula without a word, and keeps none.
                        return if let PivotFieldKey::Source(_) = key { Ok(Vec::new()) } else { Err(unable(c, "PivotField")) };
                    };
                    prepare_pivot_calculated(host, table, &PivotCalculatedEdit::Formula { field, formula: formula.clone() }).map_err(|reason| told(c, reason))
                })
            });
        }
        handlers.on("PivotField", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.edit_field(t, c, |host, table, cache, key| {
                let PivotFieldKey::Source(field) = key else { return Err(unable(c, "PivotField")) };
                if !is_calculated(cache, field as usize) {
                    return Err(nameless());
                }
                prepare_pivot_calculated(host, table, &PivotCalculatedEdit::Delete { field: field as usize }).map_err(|reason| told(c, reason))
            })
        });
        Self::register_pivot_calculated_items(handlers);
        handlers.on("PivotTable", "ListFormulas", Method, |m, t, c| {
            no_args(c)?;
            m.make_pivot_sheet(t, c, |session, table, active| {
                // Without a page no text can be measured, so the columns keep the ordinary width.
                session.prepare_pivot_formula_list(table.area.first(), active, &[]).map_err(refused(c))
            })?;
            Ok(AutoValue::Empty)
        });
        handlers.on("PivotTable", "ShowPages", Method, Self::show_pivot_pages);
    }

    /// A worksheet for each item of a report filter. Excel makes the last one first, each left of the active sheet.
    fn show_pivot_pages(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let name = match call.args.as_slice() {
            [name] => name,
            [] => return Err(AutoError::not_modelled("PivotTable.ShowPages without a field", super::pivot_tables::OWNER)),
            _ => return Err(geometry::bad_count()),
        };
        let mut pages = None;
        self.read_pivot_host(target, |host, table| {
            let cache = cache_of(host, table)?;
            let field = super::pivot_macros::find_field(table, cache, PivotFieldSet::All, name);
            pages = field.and_then(|field| {
                let PivotFieldKey::Source(field) = field else { return None };
                crate::pivot_filter_pages(host, table.area.first()).into_iter().find(|(page, _)| *page == field)
            });
            Ok(AutoValue::Empty)
        })?;
        let (field, items) = pages.ok_or_else(|| AutoError::excel(1004, "ShowPages method of PivotTable class failed"))?;
        for item in items.into_iter().rev() {
            self.make_pivot_sheet(target, call, |session, table, active| {
                session.prepare_pivot_filter_page(table.area.first(), field, item, active).map_err(refused(call))
            })?;
        }
        Ok(AutoValue::Empty)
    }

    fn register_pivot_calculated_items(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        for member in ["Add", "_Add"] {
            handlers.on("CalculatedItems", member, Method, |m, t, c| {
                if !(2..=3).contains(&c.args.len()) {
                    return Err(geometry::bad_count());
                }
                let (name, formula) = (super::pivot_macros::label_arg(c.arg(0))?, report::text_arg(c.arg(1))?);
                let (workbook, sheet, ReportItem::PivotItems(part, field, _)) = Self::report_key(t)? else { return Err(geometry::type_mismatch()) };
                let edit = PivotCalculatedEdit::AddItem { field: field as usize, name, formula };
                m.edit_table(t, c, |host, table| prepare_pivot_calculated(host, table, &edit).map_err(|reason| told(c, reason)))?;
                m.read_pivot_host(t, |host, table| {
                    let added = cache_of(host, table)?.calculated_items.last().map(|own| own.item);
                    Ok(report::report(workbook, sheet, "PivotItem", ReportItem::PivotItem(part.clone(), field, added)))
                })
            });
        }
        for member in ["Formula", "StandardFormula"] {
            handlers.on("PivotItem", member, Get, |m, t, c| {
                let ReportItem::PivotItem(_, field, item) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                no_args(c)?;
                m.read_pivot_host(t, |host, table| {
                    let cache = cache_of(host, table)?;
                    let own = cache.calculated_items.iter().find(|own| own.field == field && Some(own.item) == item).ok_or_else(|| unable(c, "PivotItem"))?;
                    let formula = calc_engine::pivot::shown_item_formula(cache, own).map_err(|issue| refused(c)(issue.text().into()))?;
                    Ok(AutoValue::text(&format!("={formula}")))
                })
            });
            handlers.on("PivotItem", member, Put, |m, t, c| {
                let formula = report::text_arg(c.args.last().ok_or_else(geometry::bad_count)?)?;
                let ReportItem::PivotItem(_, field, Some(item)) = Self::report_key(t)?.2 else { return Err(unable(c, "PivotItem")) };
                let edit = PivotCalculatedEdit::ItemFormula { field: field as usize, item, formula };
                m.edit_table(t, c, |host, table| {
                    if !cache_of(host, table)?.calculated_items.iter().any(|own| own.field == field && own.item == item) {
                        return Err(unable(c, "PivotItem"));
                    }
                    prepare_pivot_calculated(host, table, &edit).map_err(|reason| told(c, reason))
                })
            });
        }
        handlers.on("PivotItem", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let ReportItem::PivotItem(_, field, Some(item)) = Self::report_key(t)?.2 else { return Err(nameless()) };
            m.edit_table(t, c, |host, table| {
                place_of(table, field, item).ok_or_else(nameless)?;
                // An item of the source can't be deleted.
                if !cache_of(host, table)?.calculated_items.iter().any(|own| own.field == field && own.item == item) {
                    return Err(nameless());
                }
                prepare_pivot_calculated(host, table, &PivotCalculatedEdit::DeleteItem { field: field as usize, item }).map_err(|reason| told(c, reason))
            })
        });
    }
}
