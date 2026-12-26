//! Worksheet.Copy and Sheets.Copy (dc-oxh8w.43). A copy within the workbook is the plan the tab menu's Move or
//! Copy commits too ([`crate::HostSession::prepare_sheet_copy`]): one undo step, and a typed error naming the
//! owning bead for sheet state the copy cannot hold, before anything changes.
use super::*;
use crate::{SessionCommand, SheetChange};

const OWNER: &str = "dc-oxh8w.43";

impl WorkbookAutomation {
    pub(super) fn register_sheet_copy(handlers: &mut Handlers<Self>) {
        handlers.on(
            "Worksheet",
            "Copy",
            InvokeKind::Method,
            Self::worksheet_copy,
        );
        handlers.on("Sheets", "Copy", InvokeKind::Method, Self::sheets_copy);
    }

    fn worksheet_copy(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let source = Self::worksheet_sheet(target)?;
        let (before, after) = self.copy_anchors(call)?;
        if before.is_none() && after.is_none() {
            return self.with_write(|session| {
                let meta = self.metadata()?;
                self.validate(target, &meta)?;
                let very_hidden = calc_doc_model::SheetVisibility::VeryHidden;
                if session.host().model().sheet_by_id(source).is_some_and(|sheet| sheet.visibility() == very_hidden) {
                    return Err(AutoError::excel(1004, crate::sheet_copy::VERY_HIDDEN));
                }
                self.copy_to_new_book(session, &[source], false, call)
            });
        }
        let reply = self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            self.copy_one(session, source, before, after, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        });
        reply
    }

    /// Sheets.Copy / Worksheets.Copy: every worksheet the collection lists is copied, in order, to the
    /// Before or After anchor (each copy lands after the previous one, or before the same anchor).
    fn sheets_copy(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if matches!(target.key, ObjectKey::DialogSheets(_) | ObjectKey::MacroSheets(_)) {
            return Err(AutoError::not_modelled(
                "DialogSheets.Copy",
                "dc-oxh8w.57",
            ));
        }
        let (before, after) = self.copy_anchors(call)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let listed: Vec<SheetId> = self.listed(target, &meta).iter().map(|s| s.id()).collect();
            if matches!(target.key, ObjectKey::Charts(_))
                || listed.iter().any(|s| meta.chart_sheets.contains(s))
            {
                return Err(AutoError::not_modelled(
                    "Sheets.Copy of chart sheets",
                    OWNER,
                ));
            }
            if before.is_none() && after.is_none() {
                return self.copy_to_new_book(session, &listed, false, call);
            }
            // Refuse before anything changes.
            for source in &listed {
                crate::sheet_copy::check_copyable(session.host(), *source).map_err(copy_refusal)?;
            }
            let mut after = after;
            for source in listed {
                let added = self.copy_one(session, source, before, after, call)?;
                if after.is_some() {
                    after = Some(added);
                }
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// Copy with no Before and After: a new workbook (`Workbooks.Add`, active) made from this workbook as it
    /// stands, kept to the named sheets, in their tab order. Every part of those sheets comes along (tables,
    /// notes, drawing objects, sheet-local names); references from a kept sheet to a sheet left behind are
    /// #REF! (Excel makes external links: dc-oxh8w.43).
    pub(super) fn copy_to_new_book(
        &self,
        session: &mut HostSession,
        sheets: &[SheetId],
        remove: bool,
        call: &Call<'_>,
    ) -> Reply {
        let model = session.host().model();
        let kept: Vec<_> = sheets.iter().filter_map(|s| model.sheet_by_id(*s)).collect();
        // A new workbook has to show a sheet. One hidden beside a visible one comes along, still hidden.
        if !remove && kept.iter().all(|sheet| sheet.visibility() != calc_doc_model::SheetVisibility::Visible) {
            return Err(AutoError::excel(1004, "We couldn't copy this sheet."));
        }
        let names: Vec<String> = kept
            .iter()
            .map(|s| s.name().text().to_string_lossy())
            .collect();
        if remove && model.definitions().macro_enabled() {
            return Err(AutoError::not_modelled(
                "Move of sheets out of a macro-enabled workbook",
                "dc-2g5fn",
            ));
        }
        if remove && model.sheets().len() <= sheets.len() {
            // Excel keeps at least one sheet in the workbook the sheets leave.
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        }
        // Excel turns what stays behind into links to the new workbook. Those are not modelled, and a Move must not
        // leave #REF! in their place (dc-oxh8w.43).
        if remove && read_from_outside(session, sheets)? {
            return Err(AutoError::excel(
                1004,
                "Move method of Worksheet class failed: other sheets or names read the sheets that leave, and links to another workbook are not modelled (dc-oxh8w.43)",
            ));
        }
        // A workbook with a VBA project cannot be written as .xlsx; its package carries the project, which the
        // new workbook does not run (the application gives it no macro grant).
        let mut bytes = Vec::new();
        let mut written = Err(AutoError::excel(
            1004,
            "Copy method of Worksheet class failed",
        ));
        for format in [
            crate::SpreadsheetFormat::Xlsx,
            crate::SpreadsheetFormat::Xlsm,
        ] {
            let policy = crate::SavePolicy {
                format: crate::SaveFormat::Spreadsheet(format),
                ..Default::default()
            };
            bytes.clear();
            written = crate::prepare_save(session.host(), &policy)
                .and_then(|prepared| prepared.write(&mut bytes))
                .map_err(|e| {
                    AutoError::excel(1004, format!("Copy method of Worksheet class failed: {e}"))
                });
            if written.is_ok() {
                break;
            }
        }
        written?;
        let id = self.factory()?.add_package(bytes)?;
        let runner = self
            .open_books()?
            .into_iter()
            .find(|book| book.id == id)
            .and_then(|book| book.runner)
            .ok_or_else(|| {
                AutoError::not_modelled(
                    "Sheet copy to a workbook the application does not run",
                    OWNER,
                )
            })?;
        // Any failure from here on leaves no new workbook behind and the active workbook as it was.
        let abandon = |error: AutoError| {
            let _ = runner.close();
            self.unregister(id);
            error
        };
        runner.keep_sheets(names).map_err(abandon)?;
        if remove {
            let mut progress = None;
            for sheet in sheets {
                match Self::sheet_command(session, Some(*sheet), SheetChange::Remove) {
                    Ok(next) => progress = next.or(progress),
                    Err(error) => return Err(abandon(error)),
                }
            }
            Self::settle(session, progress, call).map_err(abandon)?;
            self.context_changed(session);
        }
        Ok(AutoValue::Empty)
    }

    /// Reduces this workbook to the named sheets and makes the first of them current (see [`BookRunner::keep_sheets`]).
    pub fn keep_sheets(&self, names: &[String]) -> Result<(), AutoError> {
        self.with_write(|session| {
            let sheets: Vec<(SheetId, String)> = session
                .host()
                .model()
                .sheets()
                .iter()
                .map(|s| (s.id(), s.name().text().to_string_lossy()))
                .collect();
            let kept = |name: &str| {
                names
                    .iter()
                    .any(|n| calc_value::workbook_names_equal(n, name))
            };
            // The new workbook is made from a macro-enabled package only to carry the sheets; it runs no project, so
            // it is not macro-enabled and its sheets can be removed.
            let identity = session
                .host()
                .model()
                .definitions()
                .workbook_name()
                .map(str::to_owned);
            if let Some(name) =
                identity.filter(|_| session.host().model().definitions().macro_enabled())
            {
                session.set_file_identity(&name, false);
            }
            let mut progress = None;
            for (sheet, name) in &sheets {
                if !kept(name) {
                    progress = Self::sheet_command(session, Some(*sheet), SheetChange::Remove)?
                        .or(progress);
                }
            }
            let first = |shown: bool| {
                sheets.iter().find(|(sheet, name)| kept(name) && (!shown || Self::visible_sheet(session, *sheet)))
            };
            if let Some((first, _)) = first(true).or_else(|| first(false)) {
                let at = CellKey::new(*first, 1, 1).map_err(|_| geometry::type_mismatch())?;
                self.select_announced(session, crate::Selection::cell(at),
                );
            }
            Self::settle_as(session, progress, "Worksheet.Copy")?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
        .map(|_| ())
    }

    fn copy_anchors(
        &self,
        call: &Call<'_>,
    ) -> Result<(Option<SheetId>, Option<SheetId>), AutoError> {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let before = self.local_sheet_argument(
            call.arg(0),
            "Worksheet.Copy Before as other than a worksheet",
        )?;
        let after = self.local_sheet_argument(
            call.arg(1),
            "Worksheet.Copy After as other than a worksheet",
        )?;
        if before.is_some() && after.is_some() {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        }
        Ok((before, after))
    }

    /// Copies one worksheet next to an anchor; returns the new sheet.
    fn copy_one(
        &self,
        session: &mut HostSession,
        source: SheetId,
        before: Option<SheetId>,
        after: Option<SheetId>,
        call: &Call<'_>,
    ) -> Result<SheetId, AutoError> {
        let before = match (before, after) {
            (Some(before), _) => Some(before),
            (_, after) => {
                let mut sheets = session.host().model().sheets().iter().map(|s| s.id());
                sheets.by_ref().find(|s| Some(*s) == after).ok_or_else(|| {
                    AutoError::excel(1004, "Application-defined or object-defined error")
                })?;
                sheets.next()
            }
        };
        let copy = session.prepare_sheet_copy(source, before).map_err(copy_refusal)?;
        let added = copy.sheet();
        let receipt = session.execute(SessionCommand::Edit { edits: copy.edits().to_vec() });
        if let Some(error) = receipt.error {
            return Err(AutoError::excel(
                1004,
                format!("Copy method of Worksheet class failed: {error}"),
            ));
        }
        session.finish_sheet_copy(&copy);
        // The clone becomes the active sheet, with its source's selection; a hidden one leaves the active sheet.
        if !copy.hidden() {
            self.select_announced(session, copy.selection().clone());
        }
        Self::settle(session, receipt.recalc, call)?;
        Ok(added)
    }
}

/// Whether a formula on another sheet, or a name that stays, reads one of `sheets` or a table on it.
fn read_from_outside(session: &mut HostSession, sheets: &[SheetId]) -> Result<bool, AutoError> {
    let remove = |&sheet: &SheetId| crate::CellEdit::Sheet(calc_doc_model::SheetEdit::Remove { sheet });
    let edits: Vec<_> = sheets.iter().map(remove).collect();
    let after = session.preview_edits(&edits).map_err(|error| AutoError::excel(1004, error.to_string()))?;
    let before = session.host().model();
    let names = |model: &calc_doc_model::ModelRoot| {
        model.definitions().names().iter().map(|name| (name.scope, name.name.clone(), name.formula.clone())).collect::<Vec<_>>()
    };
    let held = names(before);
    if names(&after).iter().any(|name| !held.contains(name)) {
        return Ok(true);
    }
    for sheet in after.sheets() {
        let corner = |row, column| CellKey::new(sheet.id(), row, column);
        let whole = corner(1, 1).and_then(|first| calc_doc_model::value::GridArea::new(first, corner(calc_doc_model::value::MAX_ROWS, calc_doc_model::value::MAX_COLUMNS)?));
        let Ok(whole) = whole else { continue };
        let (was, is) = (before.cells(whole).into_iter().flatten(), after.cells(whole).into_iter().flatten());
        if !was.eq(is) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn copy_refusal(refusal: crate::SheetCopyRefusal) -> AutoError {
    match refusal {
        crate::SheetCopyRefusal::NotModelled { what, owner } => {
            AutoError::not_modelled(format!("Worksheet.Copy of a sheet with {what}"), owner)
        }
        crate::SheetCopyRefusal::Refused(why) if why == crate::sheet_copy::VERY_HIDDEN => {
            AutoError::excel(1004, why)
        }
        crate::SheetCopyRefusal::Refused(why) => {
            AutoError::excel(1004, format!("Copy method of Worksheet class failed: {why}"))
        }
    }
}
