//! `Copy` and `Move` with Before or After a sheet of another open workbook (dc-fa8cx). The workbook of the anchor makes the
//! copies; a move then takes the sheets from their own workbook, whose formulas read them where they went.
use calc_doc_model::NameScope;
use super::*;
use crate::{SessionCommand, SheetChange};
use calc_object_model::ReportItem;

/// Sheets on their way to another workbook, as they stand when they leave.
pub struct Arriving {
    source: Box<HostSession>,
    sheets: Vec<SheetId>,
    /// They leave their own workbook afterwards.
    leave: bool,
}

impl WorkbookAutomation {
    /// The Before or After argument when it is a sheet of another workbook.
    fn sheet_of_another_book(&self, call: &Call<'_>) -> Result<Option<(u64, ObjectRef)>, AutoError> {
        let own = self.workbook_identity()?;
        let anchors = || call.args.iter().filter_map(|arg| match arg {
            AutoValue::Object(object) => match &object.key {
                ObjectKey::Worksheet { workbook, .. } | ObjectKey::Report { workbook, item: ReportItem::Chart(_) | ReportItem::ChartSheet, .. } => {
                    Some((*workbook, object.clone()))
                }
                _ => None,
            },
            _ => None,
        });
        Ok(anchors().find(|(workbook, _)| *workbook != own))
    }

    /// Puts copies of `sheets` beside the sheet of another workbook that `call` names, which is then the active workbook.
    /// The names they have there; `None` when `call` names no sheet of another workbook.
    pub(super) fn sheets_to_another_book(&self, target: &ObjectRef, sheets: impl Fn(&BookView) -> Vec<SheetId>, leave: bool, call: &Call<'_>) -> Result<Option<Vec<String>>, AutoError> {
        let Some((workbook, anchor)) = self.sheet_of_another_book(call)? else { return Ok(None) };
        if call.args.len() > 2 || call.args.iter().filter(|arg| !matches!(arg, AutoValue::Missing | AutoValue::Empty)).count() > 1 {
            return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
        }
        let mut arriving = None;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let source = Box::new(session.for_staged_edits(session.host().model().clone()));
            arriving = Some(Arriving { source, sheets: sheets(&meta), leave });
            Ok(AutoValue::Empty)
        })?;
        let runtime = self.runtime();
        runtime.app.arriving.replace(arriving);
        let anchor = object("Worksheet", match anchor.key {
            ObjectKey::Report { workbook, sheet, .. } => ObjectKey::Worksheet { workbook, sheet },
            key => key,
        });
        let added = self.invoke_named(&anchor, "Copy", InvokeKind::Method, &call.args);
        runtime.app.arriving.take();
        let names = match added? {
            AutoValue::Text(names) => names.to_string_lossy().split('\n').map(str::to_owned).collect(),
            _ => Vec::new(),
        };
        self.invoke_named(&object("Workbook", ObjectKey::Workbook(workbook)), "Activate", InvokeKind::Method, &[])?;
        Ok(Some(names))
    }

    /// Takes in the sheets that another workbook sends here, if it does. Their names here, a line for each.
    pub(super) fn sheets_arrive(&self, call: &Call<'_>) -> Option<Reply> {
        let arriving = self.runtime().app.arriving.take()?;
        Some(self.copy_anchors(call).and_then(|(before, mut after)| {
            self.with_write(|session| {
                for source in &arriving.sheets {
                    crate::sheet_copy::check_copyable(arriving.source.host(), *source).map_err(super::sheet_copy::copy_refusal)?;
                }
                // A copy leaves alone what the names here mean. A formula that comes along and needs another meaning gets a
                // name of its worksheet.
                let together: &[SheetId] = if arriving.leave { &[] } else { &arriving.sheets };
                let held: Vec<_> = session.host().model().definitions().names().iter()
                    .filter(|name| !arriving.leave && name.scope == NameScope::Workbook).map(|name| name.name.clone()).collect();
                let (mut names, mut added_here) = (Vec::new(), Vec::new());
                for source in &arriving.sheets {
                    let (added, name) = self.copy_one(session, Some((&arriving.source, together)), *source, before, after, call)?;
                    names.push(name);
                    added_here.push(added);
                    if after.is_some() {
                        after = Some(added);
                    }
                }
                // Sheets that came together read each other here. After a move everything here does.
                let there = arriving.source.host();
                let came: Vec<_> = arriving.sheets.iter().zip(&names).filter_map(|(sheet, name)| {
                    Some((there.model().sheet_by_id(*sheet)?.name().text().to_string_lossy(), name.clone()))
                }).collect();
                let edits = crate::between_books::sheets_came(session.host(), &came, &there.full_name(), &|sheet| arriving.leave || added_here.contains(&sheet));
                let kept = |edit: &crate::CellEdit| matches!(edit, crate::CellEdit::SetName { name, scope: NameScope::Workbook, .. }
                    if held.iter().any(|held| calc_value::workbook_names_equal(held, name)));
                Self::rewrite(session, edits.into_iter().filter(|edit| !kept(edit)).collect(), call)?;
                let together: Vec<_> = arriving.sheets.iter().zip(&added_here).zip(&names)
                    .map(|((there, here), name)| crate::sparklines::Came { there: *there, here: *here, name: name.clone() }).collect();
                let edits = crate::sparklines::read_each_other(session.host(), there, &together);
                Self::rewrite(session, edits, call)?;
                crate::control_cells::read_each_other(session, there, &together);
                // A name that a later sheet of these took for itself is the workbook's again where that means the same now.
                let theirs = there.model().definitions();
                let definitions = session.host().model().definitions();
                let edits = added_here.iter().zip(&arriving.sheets).skip(1).flat_map(|(added, source)| {
                    definitions.names().iter().filter(|name| {
                        name.scope == NameScope::Sheet(*added) && !theirs.names().iter().any(|held| held.scope == NameScope::Sheet(*source) && calc_value::workbook_names_equal(&held.name, &name.name))
                            && definitions.names().iter().any(|held| {
                                held.scope == NameScope::Workbook && held.formula == name.formula && calc_value::workbook_names_equal(&held.name, &name.name)
                            })
                    })
                }).map(|name| crate::CellEdit::SetName { name: name.name.clone(), scope: name.scope, formula: None }).collect();
                Self::rewrite(session, edits, call)?;
                if let Some(first) = added_here.first().filter(|first| Self::visible_sheet(session, **first)) {
                    self.activate_in_session(session, *first, "Worksheet", "Copy")?;
                }
                self.context_changed(session);
                Ok(AutoValue::text(&names.join("\n")))
            })
        }))
    }

    /// The sheets have gone to the workbook `call` names, under `names`: they leave this one.
    pub(super) fn sheets_leave(&self, sheets: &[SheetId], names: &[String], full_name: &str, call: &Call<'_>) -> Reply {
        self.with_write(|session| {
            let gone: Vec<_> = sheets.iter().copied().zip(names.iter().map(String::as_str)).collect();
            let edits = crate::between_books::sheets_leave(session.host(), &gone, full_name);
            Self::rewrite(session, edits, call)?;
            let mut progress = None;
            for sheet in sheets {
                progress = Self::sheet_command(session, Some(*sheet), SheetChange::Remove)?.or(progress);
            }
            Self::settle(session, progress, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// Formulas that a copy or a move of sheets changes in a workbook.
    pub(super) fn rewrite(session: &mut HostSession, edits: Vec<crate::CellEdit>, call: &Call<'_>) -> Result<(), AutoError> {
        if edits.is_empty() {
            return Ok(());
        }
        let receipt = session.execute(SessionCommand::Edit { edits });
        if let Some(error) = receipt.error {
            return Err(AutoError::excel(1004, format!("{} method of Worksheet class failed: {error}", call.member.name)));
        }
        Self::settle(session, receipt.recalc, call)
    }

    /// Whether the sheets may leave their workbook at all.
    pub(super) fn may_leave(&self, call: &Call<'_>, sheets: usize) -> Result<Option<String>, AutoError> {
        let Some((workbook, _)) = self.sheet_of_another_book(call)? else { return Ok(None) };
        let full_name = self.open_books()?.into_iter().find(|book| book.id == workbook).map(|book| book.full_name).ok_or_else(|| AutoError::excel(424, "Object required"))?;
        let mut may = Ok(());
        self.with_write(|session| {
            let model = session.host().model();
            may = if model.definitions().macro_enabled() {
                Err(AutoError::not_modelled("Move of sheets out of a macro-enabled workbook", "dc-2g5fn"))
            } else if model.sheets().len() <= sheets || session.host().structure_protected() {
                Err(AutoError::excel(1004, "Application-defined or object-defined error"))
            } else {
                Ok(())
            };
            Ok(AutoValue::Empty)
        })?;
        may.map(|()| Some(full_name))
    }
}
