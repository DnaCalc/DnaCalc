//! The windows of the VBA editor, as the macros of a workbook see them.
//!
//! DNA Calc has no such windows: people edit macros in an editor of their own. Macros that work on a project still open panes, hide
//! the editor while they write, and put things back as they were. So what a macro does with a window is remembered and answered,
//! and nothing of it shows.

use std::collections::BTreeMap;

use calc_object_model::{AutoError, AutoValue, Call, CodePlace, Handlers, InvokeKind, ObjectKey, ObjectRef};
use calcvba_office::ModuleKind;

use super::macro_code::{CODE, module_id, number_of, part, place};
use super::{Reply, WorkbookAutomation, geometry, no_args};

/// Its members of a window that are numbers, with what they are until a macro sets them.
const MEASURES: [(&str, i32); 5] = [("Left", 0), ("Top", 0), ("Width", 800), ("Height", 600), ("WindowState", 0)];

/// The lines that a pane has room for.
const SEEN_LINES: i32 = 30;

/// What macros did with the editor.
#[derive(Default)]
pub(crate) struct Editor {
    /// The workbook whose project a macro made the active one.
    active: Option<u64>,
    /// The module a macro showed last, and whether its form's design was shown.
    shown: Option<(u64, u32, bool)>,
    /// The forms whose design a macro opened.
    designers: Vec<(u64, u32)>,
    /// The module whose code a macro showed last.
    pane: Option<(u64, u32)>,
    /// `VBProject.BuildFileName` as macros set it.
    builds: BTreeMap<u64, String>,
    measures: BTreeMap<(u64, String), [i32; 5]>,
}

fn measure(call: &Call<'_>) -> Result<usize, AutoError> {
    MEASURES.iter().position(|(name, _)| *name == call.member.name).ok_or_else(geometry::type_mismatch)
}

/// A window as it is until a macro changes it. The code of a module fills the editor.
fn begins(target: &ObjectRef) -> Result<[i32; 5], AutoError> {
    let mut own = MEASURES.map(|(_, start)| start);
    if matches!(place(target)?.1, CodePlace::Window(Some(_))) {
        own[4] = 2;
    }
    Ok(own)
}

impl WorkbookAutomation {
    fn is_there(&self, workbook: u64, id: u32) -> bool {
        let own = part("VBProject", workbook, CodePlace::Project);
        matches!(&own, AutoValue::Object(own) if self.seen(own, |code| code.at(id)).is_ok())
    }

    /// What a macro showed last, where it is still there.
    fn shown_code(&self, target: &ObjectRef) -> Result<Option<(u64, u32, bool)>, AutoError> {
        self.code(target, |_| Ok(()))?;
        let shown = self.runtime().app.editor.borrow().shown;
        Ok(shown.filter(|(workbook, id, _)| self.is_there(*workbook, *id)))
    }

    /// The name of the file that Visual Basic would build: the workbook's with another ending.
    pub(super) fn build_file(&self, target: &ObjectRef) -> Reply {
        let name = self.code(target, |code| Ok(code.project.properties.name.clone()))?;
        let workbook = place(target)?.0;
        if let Some(own) = self.runtime().app.editor.borrow().builds.get(&workbook) {
            return Ok(AutoValue::text(own));
        }
        let book = ObjectRef::new(
            calc_object_model::Descriptor::get().id("Workbook").map(|id| calc_object_model::Descriptor::get().default_interface(id)).expect("a workbook"),
            ObjectKey::Workbook(workbook),
        );
        let path = self.invoke_named(&book, "FullName", InvokeKind::Get, &[])?.as_text().unwrap_or_default();
        let folder = path.rfind(['\\', '/']).map_or(0, |at| at + 1);
        let end = path.rfind('.').filter(|at| *at > folder).unwrap_or(path.len());
        Ok(AutoValue::text(&if folder == 0 { format!("{name}.DLL") } else { format!("{}.DLL", &path[..end]) }))
    }

    pub(super) fn set_build_file(&self, workbook: u64, name: String) {
        self.runtime().app.editor.borrow_mut().builds.insert(workbook, name);
    }

    pub(super) fn show_code(&self, target: &ObjectRef, design: bool) -> Result<(), AutoError> {
        let (workbook, id) = (place(target)?.0, module_id(target)?);
        self.seen(target, |code| code.at(id).map(|_| ()))?;
        let runtime = self.runtime();
        let mut editor = runtime.app.editor.borrow_mut();
        editor.active = Some(workbook);
        editor.shown = Some((workbook, id, design));
        if !design {
            editor.pane = Some((workbook, id));
        }
        if design && !editor.designers.contains(&(workbook, id)) {
            editor.designers.push((workbook, id));
        }
        Ok(())
    }

    fn active_code_project(&self, target: &ObjectRef) -> Reply {
        self.code(target, |_| Ok(()))?;
        let own = self.runtime().app.editor.borrow().active;
        let workbook = own.filter(|own| self.coded_books().is_ok_and(|books| books.contains(own)));
        Ok(part("VBProject", workbook.map_or_else(|| place(target).map(|(book, _)| book), Ok)?, CodePlace::Project))
    }

    /// The lines that a pane begins with.
    fn set_top_line(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let line = number_of(call, 0)?;
        if line < 1 {
            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
        }
        let at = self.seen(target, |code| code.at(module_id(target)?))?;
        if let Some(code) = self.runtime().app.macro_code.borrow_mut().get_mut(&place(target)?.0) {
            // A pane shows as many lines as it can.
            let last = (code.units[at].lines.len() as i32 + 1 - SEEN_LINES).max(1);
            code.units[at].top = line.min(last);
        }
        Ok(AutoValue::Empty)
    }

    fn window_key(&self, target: &ObjectRef) -> Result<(u64, String), AutoError> {
        self.code(target, |_| Ok(()))?;
        let (workbook, own) = place(target)?;
        Ok(match own {
            CodePlace::Window(None) => (0, String::new()),
            own => (workbook, format!("{own:?}")),
        })
    }

    pub(super) fn register_macro_editor(handlers: &mut Handlers<Self>) {
        use CodePlace as P;
        use InvokeKind::{Get, Method, Put, Putref};

        handlers.on("VBE", "ActiveVBProject", Get, |m, t, c| {
            no_args(c)?;
            m.active_code_project(t)
        });
        handlers.on("VBE", "ActiveVBProject", Putref, |m, t, c| {
            let AutoValue::Object(own) = c.arg(0) else { return Err(geometry::type_mismatch()) };
            let (workbook, P::Project) = place(own)? else { return Err(geometry::type_mismatch()) };
            m.code(t, |_| Ok(()))?;
            m.runtime().app.editor.borrow_mut().active = Some(workbook);
            Ok(AutoValue::Empty)
        });
        handlers.on("VBE", "SelectedVBComponent", Get, |m, t, c| {
            no_args(c)?;
            Ok(m.shown_code(t)?.map_or(AutoValue::Empty, |(book, id, _)| part("VBComponent", book, P::Component(id))))
        });
        // Nothing is open until a macro shows it.
        fn active_pane(m: &WorkbookAutomation, t: &ObjectRef, c: &Call<'_>) -> Reply {
            no_args(c)?;
            m.code(t, |_| Ok(()))?;
            // One that lies under a form's design is still the active one.
            let pane = m.runtime().app.editor.borrow().pane;
            let pane = pane.filter(|(book, id)| m.is_there(*book, *id));
            Ok(pane.map_or(AutoValue::Empty, |(book, id)| part("CodePane", book, P::Pane(id))))
        }
        fn show_pane(m: &WorkbookAutomation, _: &ObjectRef, c: &Call<'_>) -> Reply {
            let AutoValue::Object(own) = c.arg(0) else { return Err(geometry::type_mismatch()) };
            let P::Pane(_) = place(own)?.1 else { return Err(geometry::type_mismatch()) };
            m.show_code(own, false)?;
            Ok(AutoValue::Empty)
        }
        handlers.on("VBE", "ActiveCodePane", Get, active_pane);
        handlers.on("VBE", "ActiveCodePane", Putref, show_pane);
        handlers.on("CodePanes", "Current", Get, active_pane);
        handlers.on("CodePanes", "Current", Put, show_pane);
        handlers.on("VBE", "ActiveWindow", Get, |m, t, c| {
            no_args(c)?;
            Ok(m.shown_code(t)?.map_or(AutoValue::Empty, |(book, id, design)| {
                part("Window", book, if design { P::DesignWindow(id) } else { P::Window(Some(id)) })
            }))
        });
        // The programs that each class of the library names as its own is the editor.
        for (class, member) in [
            ("Property", "Application"),
            ("Properties", "Application"),
            ("Addins", "Parent"),
            ("Addins", "VBE"),
            ("Windows", "VBE"),
            ("Windows", "Parent"),
            ("Window", "VBE"),
            ("LinkedWindows", "VBE"),
        ] {
            handlers.on_in("VBIDE", class, member, Get, |m, t, c| {
                no_args(c)?;
                m.code(t, |_| Ok(part("VBE", place(t)?.0, P::Editor)))
            });
        }

        handlers.on("VBComponent", "Activate", Method, |m, t, c| {
            no_args(c)?;
            let form = m.is_form(t)?;
            m.show_code(t, form)?;
            Ok(AutoValue::Empty)
        });
        handlers.on("VBComponent", "HasOpenDesigner", Get, |m, t, c| {
            no_args(c)?;
            let own = (place(t)?.0, module_id(t)?);
            m.seen(t, |_| Ok(AutoValue::Bool(m.runtime().app.editor.borrow().designers.contains(&own))))
        });
        handlers.on("VBComponent", "DesignerWindow", Method, |m, t, c| {
            no_args(c)?;
            let form = m.is_form(t)?;
            Ok(if form { part("Window", place(t)?.0, P::DesignWindow(module_id(t)?)) } else { AutoValue::Empty })
        });

        // The window of each module's code, as they are listed; none of them is on show.
        handlers.on("VBE", "Windows", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |_| Ok(part("Windows", place(t)?.0, P::Windows)))
        });
        handlers.on_in("VBIDE", "Windows", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::I4(code.units.len() as i32)))
        });
        handlers.on_in("VBIDE", "Windows", "Item", Method, |m, t, c| {
            let id = m.seen(t, |code| {
                let names: Vec<_> = code.project.modules.iter().map(|module| format!("{} (Code)", module.name)).collect();
                Ok(code.units[Self::picked(c, &names)?].id)
            })?;
            Ok(part("Window", place(t)?.0, P::Window(Some(id))))
        });

        handlers.on_in("VBIDE", "Window", "Caption", Get, |m, t, c| {
            no_args(c)?;
            let book = m.open_books()?.into_iter().find(|own| place(t).is_ok_and(|(id, _)| own.id == id)).map_or_else(String::new, |own| crate::linked_books::split(&own.full_name).1.to_owned());
            m.code(t, |code| match place(t)?.1 {
                P::Window(Some(id)) => Ok(AutoValue::text(&format!("{} (Code)", code.module(*id)?.name))),
                P::DesignWindow(id) => Ok(AutoValue::text(&format!("{book} - {} (UserForm)", code.module(*id)?.name))),
                P::Window(None) => Ok(AutoValue::text("Microsoft Visual Basic for Applications")),
                _ => Err(geometry::type_mismatch()),
            })
        });
        handlers.on_in("VBIDE", "Window", "Type", Get, |m, t, c| {
            no_args(c)?;
            let own = match place(t)?.1 {
                P::Window(Some(_)) => 0,
                P::DesignWindow(_) => 1,
                _ => 12,
            };
            m.code(t, |_| Ok(AutoValue::I4(own)))
        });
        // Macros hide the editor while they work. There is none to show.
        handlers.on_in("VBIDE", "Window", "Visible", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(AutoValue::Bool(false)))
        });
        handlers.on_in("VBIDE", "Window", "Visible", Put, |m, t, c| {
            geometry::boolean(c.arg(0))?;
            m.code(t, |_| Ok(AutoValue::Empty))
        });
        for (member, _) in MEASURES {
            handlers.on_in("VBIDE", "Window", member, Get, |m, t, c| {
                let at = measure(c)?;
                let key = m.window_key(t)?;
                let own = m.runtime().app.editor.borrow().measures.get(&key).map(|own| own[at]);
                Ok(AutoValue::I4(own.unwrap_or(begins(t)?[at])))
            });
            handlers.on_in("VBIDE", "Window", member, Put, |m, t, c| {
                let (at, value) = (measure(c)?, number_of(c, 0)?);
                if at == 4 && !(0..=2).contains(&value) {
                    return Err(AutoError::excel(440, "Automation error"));
                }
                let begins = begins(t)?;
                let key = m.window_key(t)?;
                m.runtime().app.editor.borrow_mut().measures.entry(key).or_insert(begins)[at] = value;
                Ok(AutoValue::Empty)
            });
        }
        handlers.on_in("VBIDE", "Window", "Collection", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(part("Windows", place(t)?.0, P::Windows)))
        });
        handlers.on_in("VBIDE", "Window", "LinkedWindows", Get, |m, t, c| {
            no_args(c)?;
            let own = if let P::Window(own) = place(t)?.1 { *own } else { None };
            m.code(t, |_| Ok(part("LinkedWindows", place(t)?.0, P::LinkedWindows(own))))
        });
        // A module's window is docked nowhere.
        handlers.on_in("VBIDE", "Window", "LinkedWindowFrame", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(AutoValue::Empty))
        });
        handlers.on_in("VBIDE", "Window", "HWnd", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(AutoValue::I4(0)))
        });
        handlers.on_in("VBIDE", "Window", "SetFocus", Method, |m, t, c| {
            no_args(c)?;
            match place(t)?.1 {
                P::Window(Some(_)) => m.show_code(t, false)?,
                P::DesignWindow(_) => m.show_code(t, true)?,
                _ => m.code(t, |_| Ok(()))?,
            }
            Ok(AutoValue::Empty)
        });
        handlers.on_in("VBIDE", "Window", "Close", Method, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(()))?;
            let (book, own) = place(t)?;
            let runtime = m.runtime();
            let mut editor = runtime.app.editor.borrow_mut();
            let closed = match own {
                P::Window(Some(id)) => Some((book, *id, false)),
                P::DesignWindow(id) => {
                    editor.designers.retain(|open| *open != (book, *id));
                    Some((book, *id, true))
                }
                _ => None,
            };
            if closed.is_some() && editor.shown == closed {
                editor.shown = None;
            }
            if let Some((book, id, false)) = closed && editor.pane == Some((book, id)) {
                editor.pane = None;
            }
            Ok(AutoValue::Empty)
        });
        // Only the editor's own window has others docked to it.
        fn docks(t: &ObjectRef) -> Result<(), AutoError> {
            match place(t)?.1 {
                P::LinkedWindows(None) => Ok(()),
                _ => Err(AutoError::excel(5, "Invalid procedure call or argument")),
            }
        }
        handlers.on_in("VBIDE", "LinkedWindows", "Count", Get, |m, t, c| {
            no_args(c)?;
            docks(t)?;
            m.code(t, |_| Ok(AutoValue::I4(0)))
        });
        handlers.on_in("VBIDE", "LinkedWindows", "Item", Method, |m, t, c| m.code(t, |_| Self::picked(c, &[]).map(|_| AutoValue::Empty)));
        handlers.on_in("VBIDE", "LinkedWindows", "Parent", Get, |m, t, c| {
            no_args(c)?;
            docks(t)?;
            m.code(t, |_| Ok(part("Window", place(t)?.0, P::Window(None))))
        });

        // No add-ins of the editor are loaded, so there is never one to ask.
        handlers.on("VBE", "Addins", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(part("Addins", place(t)?.0, P::Tools)))
        });
        handlers.on_in("VBIDE", "Addins", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(AutoValue::I4(0)))
        });
        handlers.on_in("VBIDE", "Addins", "Item", Method, |m, t, c| m.code(t, |_| Self::picked(c, &[]).map(|_| AutoValue::Empty)));
        handlers.on_in("VBIDE", "Addins", "Update", Method, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(AutoValue::Empty))
        });

        handlers.on("CodePanes", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::I4(code.units.len() as i32)))
        });
        handlers.on("CodePanes", "Item", Method, |m, t, c| {
            let id = m.seen(t, |code| Ok(code.units[Self::picked(c, &vec![String::new(); code.units.len()])?].id))?;
            Ok(part("CodePane", place(t)?.0, P::Pane(id)))
        });
        handlers.on("CodePane", "Show", Method, |m, t, c| {
            no_args(c)?;
            m.show_code(t, false)?;
            Ok(AutoValue::Empty)
        });
        handlers.on("CodePane", "GetSelection", Method, |m, t, _| {
            let id = module_id(t)?;
            let chosen = m.seen(t, |code| Ok(code.units[code.at(id)?].chosen))?;
            *m.runtime().app.changed_arguments.borrow_mut() = chosen.iter().enumerate().map(|(at, value)| (at, AutoValue::I4(*value))).collect();
            Ok(AutoValue::Empty)
        });
        handlers.on("CodePane", "SetSelection", Method, |m, t, c| {
            let id = module_id(t)?;
            let mut chosen = [1; 4];
            for (at, place) in chosen.iter_mut().enumerate() {
                *place = number_of(c, at)?;
            }
            let at = m.seen(t, |code| code.at(id))?;
            if let Some(code) = m.runtime().app.macro_code.borrow_mut().get_mut(&place(t)?.0) {
                code.units[at].chosen = chosen;
            }
            Ok(AutoValue::Empty)
        });
        handlers.on("CodePane", "TopLine", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |code| Ok(AutoValue::I4(code.units[code.at(module_id(t)?)?].top)))
        });
        handlers.on("CodePane", "TopLine", Put, Self::set_top_line);
        handlers.on("CodePane", "CountOfVisibleLines", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |_| Ok(AutoValue::I4(SEEN_LINES)))
        });
        // All procedures of the module, one below the other.
        handlers.on("CodePane", "CodePaneView", Get, |m, t, c| {
            no_args(c)?;
            m.seen(t, |_| Ok(AutoValue::I4(1)))
        });

        handlers.on("VBE", "Events", Get, |m, t, c| {
            no_args(c)?;
            m.code(t, |_| Ok(part("Events", place(t)?.0, P::Events)))
        });
        handlers.on("Events", "ReferencesEvents", Get, |m, t, c| {
            if c.args.is_empty() {
                return Err(geometry::bad_count());
            }
            let AutoValue::Object(own) = c.arg(0) else { return Err(geometry::type_mismatch()) };
            let (workbook, P::Project) = place(own)? else { return Err(geometry::type_mismatch()) };
            m.code(t, |_| Ok(part("ReferencesEvents", workbook, P::ReferencesEvents)))
        });
        handlers.on("Events", "CommandBarEvents", Get, |m, t, c| {
            if c.args.is_empty() {
                return Err(geometry::bad_count());
            }
            let AutoValue::Object(own) = c.arg(0) else { return Err(geometry::type_mismatch()) };
            let ObjectKey::Host(control) = own.key else { return Err(geometry::type_mismatch()) };
            m.code(t, |_| Ok(part("CommandBarEvents", 0, P::BarEvents(control))))
        });
    }
}
