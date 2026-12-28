//! Worksheet pivot collections and refresh through the ordinary pivot workbook command.
use super::*;
use crate::{SessionCommand, WorkbookCommand};
use calc_doc_model::pivot::{PivotState, PivotTable};
use calc_object_model::ReportItem;

pub(super) const OWNER: &str = "dc-2y7n7.1";

pub(super) fn pivot_tables_on(state: &PivotState, sheet: SheetId) -> Result<&[PivotTable], AutoError> {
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

pub(super) fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_tables(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "PivotTable", InvokeKind::Get, Self::pivot_of_cell);
        use InvokeKind::{Get, Method, Put};
        handlers.on("Range", "ShowDetail", Get, Self::show_detail);
        handlers.on("Range", "ShowDetail", Put, Self::put_show_detail);
        handlers.on("Worksheet", "PivotTables", Method, Self::sheet_pivot_tables);
        handlers.on("PivotTables", "Count", Get, Self::pivot_tables_count);
        handlers.on("PivotTables", "Item", Method, Self::pivot_tables_item);
        handlers.on("PivotTable", "Name", Get, Self::pivot_name);
        handlers.on("PivotTable", "PivotCache", Method, Self::pivot_cache);
        handlers.on("PivotTable", "RefreshTable", Method, Self::pivot_refresh);
        handlers.on("PivotTable", "Location", Get, Self::pivot_location);
        handlers.on("PivotTable", "Location", Put, Self::put_pivot_location);
        handlers.on("PivotTable", "TableRange1", Get, |model, target, call| model.pivot_range(target, call, |table| table.area));
        handlers.on("PivotTable", "TableRange2", Get, |model, target, call| model.pivot_range(target, call, |table| {
            // With fields in the filters alone it is they (Excel 16.0.20729, dc-2y7n7.1).
            let alone = table.row_fields.is_empty() && table.column_fields.is_empty() && table.data_fields.is_empty();
            super::pivot_macros::page_range(table).filter(|_| alone).unwrap_or_else(|| crate::pivot::output_extent(table))
        }));
        handlers.on("PivotCache", "Refresh", Method, Self::pivot_refresh);
    }

    /// Whether a range begins in a PivotTable.
    fn in_pivot(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        let mut inside = false;
        self.with_range(target, |_, meta, range, _| {
            inside = meta.model.definitions().pivots().contains(range.areas()[0].first());
            Ok(AutoValue::Empty)
        })?;
        Ok(inside)
    }

    /// `Range.ShowDetail` of a row or column label of a PivotTable. An item of the innermost field is open.
    fn show_detail(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if !self.in_pivot(target)? {
            return self.range_show_detail(target, call);
        }
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("Range.ShowDetail inside a worksheet invocation", "dc-b4k8c"));
            };
            match range.areas() {
                [area] if area.cell_count() == 1 => crate::pivot_label(session.host(), area.first()),
                _ => None,
            }
            .map(|label| AutoValue::Bool(label.expanded.unwrap_or(true)))
            .ok_or_else(|| AutoError::not_modelled("Range.ShowDetail outside the row and column labels of a PivotTable", "dc-b4k8c"))
        })
    }

    /// `Range.ShowDetail = True` on a value of a PivotTable: the rows behind it on a new `Sheet1` (dc-b4k8c). On a
    /// row or column label it opens or closes the item. Outside a PivotTable it is the outline's ([`Self::put_range_show_detail`]).
    fn put_show_detail(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let show = geometry::boolean(value)?;
        if !self.in_pivot(target)? {
            return self.put_range_show_detail(target, call);
        }
        let failed = || AutoError::excel(1004, "Unable to set the ShowDetail property of the Range class");
        let missing = |what: &str| AutoError::not_modelled(format!("Range.ShowDetail {what}"), "dc-b4k8c");
        let (ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. }) = &target.key else {
            return Err(geometry::type_mismatch());
        };
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let range = self.resolve(&mut Access::Session(session, false), held)?;
            let at = range.areas()[0].first();
            if range.areas() != [GridArea::cell(at)] {
                return Err(missing("for several cells"));
            }
            self.guard_edit_as(session, at.sheet(), crate::ProtectedEdit::PivotDetail, failed)?;
            if let Some(crate::PivotLabel { expanded: Some(_), .. }) = crate::pivot_label(session.host(), at) {
                let edits = crate::prepare_pivot_expand(session.host(), at, show)
                    .map_err(|reason| AutoError::not_modelled(format!("Range.ShowDetail: {reason}"), "dc-b4k8c"))?;
                if !edits.is_empty() {
                    let receipt = session.execute(crate::SessionCommand::Edit { edits });
                    if receipt.error.is_some() {
                        return Err(failed());
                    }
                    Self::settle(session, receipt.recalc, call)?;
                    self.context_changed(session);
                }
                return Ok(AutoValue::Empty);
            }
            if !show && crate::pivot_detail(session.host(), at) != Err(crate::DetailRefusal::Label) {
                return Err(missing("with False"));
            }
            // Without a page no text can be measured, so the columns keep the ordinary width.
            let detail = session.prepare_pivot_detail(at, crate::DetailSheet::Macro, &[]).map_err(|refused| match refused {
                // A label without a field under it, which True and False both fail on in Excel.
                crate::DetailRefusal::Label => failed(),
                crate::DetailRefusal::NoValue => missing("on a heading of a PivotTable"),
                crate::DetailRefusal::Refused(_) => failed(),
            })?;
            let receipt = session.execute(crate::SessionCommand::Edit { edits: detail.edits });
            if receipt.error.is_some() {
                return Err(failed());
            }
            self.select_announced(session, detail.selection);
            Self::settle(session, receipt.recalc, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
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

    /// `Range.PivotTable`: the one that the range's first cell belongs to, with its report filters.
    fn pivot_of_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |_, meta, range, _| {
            no_args(call)?;
            let at = range.areas()[0].first();
            let tables = pivot_tables_on(meta.model.definitions().pivots(), at.sheet())?;
            let table = tables.iter().find(|table| super::pivot_cells::on_table(table, at)).ok_or_else(|| {
                AutoError::excel(1004, "Unable to get the PivotTable property of the Range class")
            })?;
            Ok(report::report(meta.workbook, at.sheet(), "PivotTable", ReportItem::PivotTable(table.part.clone())))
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

    /// `PivotTable.TableRange1` and `TableRange2`: the table without and with its report filters.
    fn pivot_range(&self, target: &ObjectRef, call: &Call<'_>, pick: impl Fn(&PivotTable) -> GridArea) -> Reply {
        let mut area = None;
        self.read_pivot(target, call, |_, table| {
            area = Some(pick(table));
            Ok(AutoValue::Empty)
        })?;
        let area = area.ok_or_else(gone)?;
        self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))
    }

    /// Excel 16.0.20625 reads an empty text (dc-2y7n7).
    fn pivot_location(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_pivot(target, call, |_, _| Ok(AutoValue::text("")))
    }

    /// `PivotTable.Location = "D10"` moves the table's own corner there, with its report filters above it. A text that
    /// is not one cell in A1 form, such as `'Sheet'!R10C4`, fails with 1004 (Excel 16.0.20625, dc-2y7n7).
    fn put_pivot_location(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let destination = report::text_arg(value)?;
        self.mutate_with_owner(target, call, OWNER, |session, _| {
            let (_, sheet, ReportItem::PivotTable(part)) = Self::report_key(target)? else {
                return Err(geometry::type_mismatch());
            };
            let host = session.host();
            let table = pivot_tables_on(host.model().definitions().pivots(), sheet)?
                .iter()
                .find(|table| table.part == part)
                .ok_or_else(gone)?;
            match host.resolve_reference_text(table.area.first(), &destination) {
                calc_fml::reference::TextReference::Area(area) if area.cell_count() == 1 => {}
                _ => return Err(AutoError::excel(1004, "Application-defined or object-defined error")),
            }
            Ok(SessionCommand::Command(WorkbookCommand::PivotMove {
                sheet,
                revision: host.revision().get(),
                part: part.clone(),
                destination: destination.clone(),
            }))
        })?;
        Ok(AutoValue::Empty)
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
