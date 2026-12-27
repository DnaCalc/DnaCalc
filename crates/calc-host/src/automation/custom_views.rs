//! `Workbook.CustomViews` (dc-yw6b7). What a view keeps and gives back: `crate::custom_views`.
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_object_model::BookPart;
use crate::custom_views::{self as views, Attributes};

/// What a view keeps of the window beside the sheets: its attribute, and whose property it is.
const AROUND: [(&str, bool, &str); 2] = [("showSheetTabs", true, "DisplayWorkbookTabs"), ("showFormulaBar", false, "DisplayFormulaBar")];

fn refused() -> AutoError {
    AutoError::excel(1004, views::REFUSED)
}

fn no_such() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

fn guid_of(target: &ObjectRef) -> Result<&str, AutoError> {
    match &target.key {
        ObjectKey::BookPart { part: BookPart::CustomView(guid), .. } => Ok(guid),
        _ => Err(geometry::type_mismatch()),
    }
}

fn view_object(workbook: u64, guid: &str) -> Reply {
    Ok(AutoValue::Object(object("CustomView", ObjectKey::BookPart { workbook, part: BookPart::CustomView(guid.to_owned()) })))
}

impl WorkbookAutomation {
    pub(super) fn register_custom_views(handlers: &mut Handlers<Self>) {
        handlers.on("CustomViews", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.held_views(t, c)?.1.len() as i32))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("CustomViews", member, kind, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let (workbook, held) = m.held_views(t, c)?;
                let found = match index.as_text() {
                    Some(name) => held.iter().find(|view| calc_value::workbook_names_equal(&view.name, &name)),
                    None => usize::try_from(geometry::integer(index)?).ok().and_then(|number| held.get(number.checked_sub(1)?)),
                };
                view_object(workbook, &found.ok_or_else(no_such)?.guid)
            });
        }
        handlers.on("CustomViews", "Add", Method, |m, t, c| {
            if !(1..=3).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let name = c.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
            let flag = |at: usize| match c.arg(at) {
                AutoValue::Missing | AutoValue::Empty => Ok(true),
                value => geometry::boolean(value),
            };
            let (print, rows) = (flag(1)?, flag(2)?);
            if name.is_empty() || name.encode_utf16().count() > 255 {
                return Err(no_such());
            }
            let mut around = Attributes::new();
            for (attribute, of_window, member) in AROUND {
                if matches!(m.around(t, of_window, member, Get, &[])?, AutoValue::Bool(false)) {
                    around.insert(attribute.into(), "0".into());
                }
            }
            let mut made = String::new();
            m.change_views(t, |session| {
                made = views::add(session, &name, print, rows, around.clone())?;
                Ok(())
            })?;
            view_object(m.held_views(t, c)?.0, &made)
        });
        for member in ["Name", "PrintSettings", "RowColSettings"] {
            handlers.on("CustomView", member, Get, |m, t, c| {
                no_args(c)?;
                let view = m.held_view(t, c)?;
                Ok(match c.member.name.as_str() {
                    "Name" => AutoValue::text(&view.name),
                    "PrintSettings" => AutoValue::Bool(view.print),
                    _ => AutoValue::Bool(view.rows_and_columns),
                })
            });
        }
        handlers.on("CustomView", "Show", Method, |m, t, c| {
            no_args(c)?;
            let view = m.held_view(t, c)?;
            let guid = guid_of(t)?;
            let mut shown = None;
            m.change_views(t, |session| {
                shown = Some(views::show(session, guid)?);
                Ok(())
            })?;
            let shown = shown.ok_or_else(refused)?;
            for (attribute, of_window, member) in AROUND {
                let on = view.attributes.get(attribute).is_none_or(|value| matches!(value.as_str(), "1" | "true"));
                m.around(t, of_window, member, Put, &[AutoValue::Bool(on)])?;
            }
            let ObjectKey::BookPart { workbook, .. } = t.key else { return Err(geometry::type_mismatch()) };
            // Splits that a macro asked for are gone with the panes.
            m.runtime().app.asked_splits.borrow_mut().retain(|(book, ..), _| *book != workbook);
            m.with_write(|session| {
                for (sheet, selection) in &shown.selections {
                    session.remember_selection(*sheet, selection.clone());
                }
                let active = shown.active.filter(|sheet| Self::visible_sheet(session, *sheet)).or(session.selected_sheet());
                if let Some(sheet) = active {
                    let selection = session.selection_on(sheet);
                    HostRuntime::apply_view(m.actor(), session, &ViewCommand::Activate { workbook, window: 1, sheet })?;
                    if session.active_chart().is_none() && session.selection() != selection {
                        HostRuntime::apply_view(m.actor(), session, &ViewCommand::Select { workbook, window: 1, selection })?;
                    }
                    // Leaving a sheet remembers what was selected there.
                    for (own, selection) in shown.selections.iter().filter(|(own, _)| *own != sheet) {
                        session.remember_selection(*own, selection.clone());
                    }
                }
                m.context_changed(session);
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("CustomView", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.held_view(t, c)?;
            let guid = guid_of(t)?;
            m.change_views(t, |session| views::delete(session, guid))?;
            Ok(AutoValue::Empty)
        });
    }

    /// A property of the workbook's first window, or of the application.
    fn around(&self, target: &ObjectRef, of_window: bool, member: &str, kind: InvokeKind, args: &[AutoValue]) -> Reply {
        let owner = if of_window {
            let ObjectKey::BookPart { workbook, .. } = target.key else { return Err(geometry::type_mismatch()) };
            let book = object("Workbook", ObjectKey::Workbook(workbook));
            let AutoValue::Object(windows) = self.invoke_named(&book, "Windows", Get, &[])? else { return Err(refused()) };
            let AutoValue::Object(window) = self.invoke_named(&windows, "Item", Get, &[AutoValue::I4(1)])? else { return Err(refused()) };
            window
        } else {
            self.application()
        };
        self.invoke_named(&owner, member, kind, args)
    }

    fn held_views(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(u64, Vec<calc_doc::CustomView>), AutoError> {
        let mut held = None;
        self.with_target(target, |access, meta| {
            let found = Self::session_of(access, call)?.host().custom_views();
            held = Some((meta.workbook, found.map_err(|error| AutoError::excel(1004, error.to_string()))?));
            Ok(AutoValue::Empty)
        })?;
        held.ok_or_else(refused)
    }

    fn held_view(&self, target: &ObjectRef, call: &Call<'_>) -> Result<calc_doc::CustomView, AutoError> {
        let guid = guid_of(target)?;
        self.held_views(target, call)?.1.into_iter().find(|view| view.guid == guid).ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    fn change_views(&self, target: &ObjectRef, mut change: impl FnMut(&mut HostSession) -> Result<(), String>) -> Result<(), AutoError> {
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        self.with_write(|session| {
            // Excel keeps none in a workbook with a table.
            if views::refused(session.host()) {
                return Err(refused());
            }
            let changed = change(session);
            self.context_changed(session);
            changed.map(|()| AutoValue::Empty).map_err(|why| AutoError::excel(1004, why))
        })?;
        Ok(())
    }
}
