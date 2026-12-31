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
        if let Some(arrived) = self.sheets_arrive(call) {
            return arrived;
        }
        let source = Self::worksheet_sheet(target)?;
        if self.sheets_to_another_book(target, |_| vec![source], false, call)?.is_some() {
            return Ok(AutoValue::Empty);
        }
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
            self.copy_one(session, None, source, before, after, call)?;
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
        if self.sheets_to_another_book(target, |meta| self.listed(target, meta).iter().map(|s| s.id()).collect(), false, call)?.is_some() {
            return Ok(AutoValue::Empty);
        }
        let (before, after) = self.copy_anchors(call)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let listed: Vec<SheetId> = self.listed(target, &meta).iter().map(|s| s.id()).collect();
            if before.is_none() && after.is_none() {
                return self.copy_to_new_book(session, &listed, false, call);
            }
            // Refuse before anything changes.
            for source in &listed {
                crate::sheet_copy::check_copyable(session.host(), *source).map_err(copy_refusal)?;
            }
            let mut after = after;
            for source in listed {
                let (added, _) = self.copy_one(session, None, source, before, after, call)?;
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
    /// notes, drawing objects, sheet-local names). A kept sheet reads those left behind in the workbook they are in
    /// (Excel 16.0.20729), and after a move what stays reads the sheets that left in the new workbook.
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
        // A workbook with a VBA project cannot be written as .xlsx; its package carries the project, which the
        // new workbook does not run (the application gives it no macro grant).
        let protections = session.host.sheet_protection_saves.clone();
        for sheet in sheets {
            if let Some(held) = session.host().held_protection(*sheet).filter(|held| held.user_interface_only) {
                session.host.sheet_protection_saves.insert(*sheet, Some(held.of_copy()));
            }
        }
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
        session.host.sheet_protection_saves = protections;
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
        let own_name = session.host().full_name();
        runner.keep_sheets(names.clone(), own_name).map_err(abandon)?;
        if remove {
            let there = self.open_books()?.into_iter().find(|book| book.id == id).map(|book| book.full_name).unwrap_or_default();
            let gone: Vec<_> = sheets.iter().copied().zip(names.iter().map(String::as_str)).collect();
            let edits = crate::between_books::sheets_leave(session.host(), &gone, &there);
            Self::rewrite(session, edits, call).map_err(abandon)?;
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

    /// Reduces this workbook, a copy of the one at `full_name`, to the named sheets and makes the first of them current (see [`BookRunner::keep_sheets`]).
    pub fn keep_sheets(&self, names: &[String], full_name: &str) -> Result<(), AutoError> {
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
            // What the kept sheets read of the others they read in the workbook these are in. Of the workbook's names those
            // stay that read a kept sheet, or that something kept uses.
            let left: Vec<_> = sheets.iter().filter(|(_, name)| !kept(name)).map(|(sheet, name)| (*sheet, name.as_str())).collect();
            if !left.is_empty() {
                let mut edits = crate::between_books::sheets_leave(session.host(), &left, full_name);
                let unused = crate::between_books::unused_names(session.host(), &left.iter().map(|(sheet, _)| *sheet).collect::<Vec<_>>());
                edits.retain(|edit| !matches!(edit, crate::CellEdit::SetName { name, scope: calc_doc_model::NameScope::Workbook, .. } if unused.contains(name)));
                edits.extend(Self::rules_without(session.host(), &left.iter().map(|(sheet, _)| *sheet).collect::<Vec<_>>()));
                edits.extend(unused.into_iter().map(|name| crate::CellEdit::SetName { name, scope: calc_doc_model::NameScope::Workbook, formula: None }));
                if !edits.is_empty() {
                    let receipt = session.execute(SessionCommand::Edit { edits });
                    if let Some(error) = receipt.error {
                        return Err(AutoError::excel(1004, format!("Copy method of Worksheet class failed: {error}")));
                    }
                    Self::settle_as(session, receipt.recalc, "Worksheet.Copy")?;
                }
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

    /// The other worksheets without the conditional formats and data validations that read the worksheets `gone`: Excel
    /// leaves those out of a new workbook (16.0.20729, 28 December 2026, dc-3zb90).
    fn rules_without(host: &crate::HostState, gone: &[SheetId]) -> Vec<crate::CellEdit> {
        let model = host.model();
        let definitions = model.definitions();
        let whole = |sheet: SheetId| {
            let cell = |row, column| CellKey::new(sheet, row, column).expect("a cell of the grid");
            GridArea::new(cell(1, 1), cell(calc_value::MAX_ROWS, calc_value::MAX_COLUMNS)).expect("the whole worksheet")
        };
        let gone_cells: Vec<_> = gone.iter().map(|sheet| whole(*sheet)).collect();
        let reads = |texts: Vec<&String>, at: CellKey| {
            texts.iter().any(|text| gone_cells.iter().any(|area| calc_engine::refers_to(model, text, at, *area)))
        };
        let mut edits = Vec::new();
        for sheet in model.sheets().iter().map(|entry| entry.id()).filter(|sheet| !gone.contains(sheet)) {
            let rules = definitions.conditional_rules(sheet);
            let kept: Vec<_> = rules.iter()
                .filter(|rule| !rule.origin().is_some_and(|at| reads(rule.formulas.iter().chain(&rule.threshold_formulas).collect(), at)))
                .cloned().collect();
            if kept.len() != rules.len() {
                edits.push(crate::CellEdit::ConditionalRules { sheet, rules: kept });
            }
            let rules = definitions.validations(sheet);
            let kept: Vec<_> = rules.iter()
                .filter(|rule| !rule.areas.first().and_then(|area| CellKey::new(sheet, area.0, area.1).ok()).is_some_and(|at| reads(rule.formula1.iter().chain(&rule.formula2).collect(), at)))
                .cloned().collect();
            if kept.len() != rules.len() {
                edits.push(crate::CellEdit::Validations { sheet, rules: kept });
            }
        }
        edits
    }

    pub(super) fn copy_anchors(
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

    /// Copies one worksheet, of the workbook `from` or of this one, next to an anchor; returns the new sheet and its name.
    pub(super) fn copy_one(
        &self,
        session: &mut HostSession,
        from: Option<(&HostSession, &[SheetId])>,
        source: SheetId,
        before: Option<SheetId>,
        after: Option<SheetId>,
        call: &Call<'_>,
    ) -> Result<(SheetId, String), AutoError> {
        let (from, together) = from.map_or((None, &[][..]), |(from, together)| (Some(from), together));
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
        if from.is_none() {
            // The copies of running controls are as those are now.
            session.keep_controls();
        }
        let mut copy = session.prepare_sheet_copy_from(from, source, before, together).map_err(copy_refusal)?;
        if from.is_some() {
            // The links that its formulas make number the sheets of the other workbook too, so they come first.
            session.link_entered(&crate::SkinIntent::Edit { edits: copy.edits().to_vec() });
            copy = session.prepare_sheet_copy_from(from, source, before, together).map_err(copy_refusal)?;
        }
        let added = copy.sheet();
        let receipt = session.execute(SessionCommand::Edit { edits: copy.edits().to_vec() });
        if let Some(error) = receipt.error {
            return Err(AutoError::excel(
                1004,
                format!("Copy method of Worksheet class failed: {error}"),
            ));
        }
        session.finish_sheet_copy_from(from, &copy);
        // The clone becomes the active sheet, with its source's selection; a hidden one leaves the active sheet.
        if !copy.hidden() {
            self.select_announced(session, copy.selection().clone());
        }
        Self::settle(session, receipt.recalc, call)?;
        Ok((added, copy.name().to_owned()))
    }
}

pub(super) fn copy_refusal(refusal: crate::SheetCopyRefusal) -> AutoError {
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
