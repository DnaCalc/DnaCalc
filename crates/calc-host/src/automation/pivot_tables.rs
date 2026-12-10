//! Worksheet pivot collections and refresh through the ordinary pivot workbook command.
use super::*;
use crate::{SessionCommand, WorkbookCommand};
use calc_doc_model::pivot::{PivotState, PivotTable};
use calc_object_model::ReportItem;

const OWNER: &str = "dc-8wp";

fn pivot_tables_on(state: &PivotState, sheet: SheetId) -> Result<&[PivotTable], AutoError> {
    match state.sheet(sheet) {
        None => Ok(&[]),
        Some(pivots) if pivots.issues.is_empty() => Ok(&pivots.tables),
        Some(_) => Err(AutoError::not_modelled(
            "Worksheet.PivotTables with unread reports",
            OWNER,
        )),
    }
}

fn pivot_at(tables: &[PivotTable], index: i64) -> Option<&PivotTable> {
    let index = usize::try_from(index.checked_sub(1)?).ok()?;
    tables.get(index)
}

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_tables(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method};
        handlers.on("Worksheet", "PivotTables", Method, Self::sheet_pivot_tables);
        handlers.on("PivotTables", "Count", Get, Self::pivot_tables_count);
        handlers.on("PivotTables", "Item", Method, Self::pivot_tables_item);
        handlers.on("PivotTable", "Name", Get, Self::pivot_name);
        handlers.on("PivotTable", "PivotCache", Method, Self::pivot_cache);
        handlers.on("PivotTable", "RefreshTable", Method, Self::pivot_refresh);
        handlers.on("PivotCache", "Refresh", Method, Self::pivot_refresh);
    }

    fn sheet_pivot_tables(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        if !call.arg(0).is_missing() {
            return self.pivot_tables_item(target, call);
        }
        let sheet = Self::worksheet_sheet(target)?;
        self.with_target(target, |_, meta| {
            Ok(report::report(
                meta.workbook,
                sheet,
                "PivotTables",
                ReportItem::PivotTables,
            ))
        })
    }

    fn pivot_tables_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_target(target, |_, meta| {
            let tables = pivot_tables_on(meta.model.definitions().pivots(), sheet)?;
            Ok(AutoValue::I4(tables.len() as i32))
        })
    }

    fn pivot_tables_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [index] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_target(target, |_, meta| {
            let tables = pivot_tables_on(meta.model.definitions().pivots(), sheet)?;
            let table = match index {
                AutoValue::Text(name) => {
                    let name = name.to_string_lossy();
                    tables
                        .iter()
                        .find(|table| calc_value::workbook_names_equal(&name, &table.name))
                        .ok_or_else(|| {
                            AutoError::excel(
                                1004,
                                "Method 'PivotTables' of object '_Worksheet' failed",
                            )
                        })?
                }
                _ => pivot_at(tables, geometry::integer(index)?).ok_or_else(|| {
                    AutoError::excel(
                        1004,
                        "Unable to get the PivotTables property of the Worksheet class",
                    )
                })?,
            };
            Ok(report::report(
                meta.workbook,
                sheet,
                "PivotTable",
                ReportItem::PivotTable(table.part.clone()),
            ))
        })
    }

    fn read_pivot(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        mut read: impl FnMut(&BookView, &PivotTable) -> Reply,
    ) -> Reply {
        no_args(call)?;
        let (_, sheet, ReportItem::PivotTable(part)) = Self::report_key(target)? else {
            return Err(geometry::type_mismatch());
        };
        self.with_target(target, |_, meta| {
            let table = pivot_tables_on(meta.model.definitions().pivots(), sheet)?
                .iter()
                .find(|table| table.part == part)
                .ok_or_else(gone)?;
            read(meta, table)
        })
    }

    fn pivot_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_pivot(target, call, |_, table| Ok(AutoValue::text(&table.name)))
    }

    fn pivot_cache(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_pivot(target, call, |meta, table| {
            Ok(AutoValue::Object(object(
                "PivotCache",
                ObjectKey::PivotCache {
                    workbook: meta.workbook,
                    cache: table.cache_id,
                },
            )))
        })
    }

    fn pivot_refresh(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.mutate_with_owner(target, call, OWNER, |session, _| {
            let host = session.host();
            let state = host.model().definitions().pivots();
            let pivot = match &target.key {
                ObjectKey::PivotCache { cache, .. } => {
                    state.tables().find(|table| table.cache_id == *cache)
                }
                ObjectKey::Report {
                    sheet,
                    item: ReportItem::PivotTable(part),
                    ..
                } => pivot_tables_on(state, *sheet)?
                    .iter()
                    .find(|table| table.part == *part),
                _ => return Err(geometry::type_mismatch()),
            }
            .ok_or_else(gone)?;
            Ok(SessionCommand::Command(WorkbookCommand::PivotRefresh {
                sheet: pivot.area.sheet(),
                revision: host.revision().get(),
                part: pivot.part.clone(),
            }))
        })?;
        Ok(match target.key {
            ObjectKey::PivotCache { .. } => AutoValue::Empty,
            _ => AutoValue::Bool(true),
        })
    }
}
