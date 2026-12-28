//! Members that add-ins and macros use now and then (dc-3zb90): the comment of a name, the panes and the view of a window,
//! a workbook's plain facts, Flash Fill, header rows and the circular reference of a sheet.
use super::range_facts::{RANGES, failed};
use super::chart_parts::one;
use super::*;
use crate::{CellEdit, PasteMode, PasteSource, SessionCommand, WorkbookCommand};
use InvokeKind::{Get, Method, Put};
use calc_object_model::BookPart;

/// Members of a window that its active pane and the view of its active sheet have too.
const OF_PANE: [(&str, InvokeKind); 10] = [
    ("ScrollRow", Get), ("ScrollRow", Put), ("ScrollColumn", Get), ("ScrollColumn", Put), ("SmallScroll", Method),
    ("LargeScroll", Method), ("VisibleRange", Get), ("PointsToScreenPixelsX", Method), ("PointsToScreenPixelsY", Method), ("ScrollIntoView", Method),
];
const OF_VIEW: [&str; 6] = ["DisplayGridlines", "DisplayFormulas", "DisplayHeadings", "DisplayOutline", "DisplayZeros", "DisplayDataTypeIcons"];

fn window_of(target: &ObjectRef) -> ObjectRef {
    object("Window", match target.key {
        ObjectKey::BookPart { workbook, part: BookPart::FrozenPane(number, _) } => ObjectKey::BookWindow { workbook, number },
        _ => target.key.clone(),
    })
}

impl WorkbookAutomation {
    pub(super) fn register_more_members(handlers: &mut Handlers<Self>) {
        Self::register_names_more(handlers);
        Self::register_views(handlers);

        // A workbook is edited here by one person, and is never signed or marked as final.
        for member in ["WriteReserved", "MultiUserEditing", "AutoSaveOn", "Final", "VBASigned", "IsInplace", "ForceFullCalculation", "CheckCompatibility"] {
            handlers.on("Workbook", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_target(t, |_, _| Ok(AutoValue::Bool(false)))
            });
        }
        for member in ["AutoSaveOn", "Final", "ForceFullCalculation", "CheckCompatibility"] {
            handlers.on("Workbook", member, Put, |m, t, c| match c.args.as_slice() {
                [value] if !geometry::boolean(value)? => m.with_target(t, |_, _| Ok(AutoValue::Empty)),
                [_] => Err(AutoError::not_modelled(format!("{} = True", c.label()), RANGES)),
                _ => Err(geometry::bad_count()),
            });
        }
        handlers.on("Workbook", "RunAutoMacros", Method, |m, t, c| {
            let [which] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            // XlRunAutoMacro.
            let name = match geometry::integer(which)? {
                1 => "Auto_Open",
                2 => "Auto_Close",
                3 => "Auto_Activate",
                4 => "Auto_Deactivate",
                _ => return Err(AutoError::excel(5, "Invalid procedure call or argument")),
            };
            let book = m.invoke_named(t, "Name", Get, &[])?.as_text().unwrap_or_default();
            let macro_name = AutoValue::text(&format!("'{}'!{name}", book.replace('\'', "''")));
            match m.invoke_named(&application_object(), "Run", Method, &[macro_name]) {
                // A workbook without this macro is as good as one that has run it.
                Err(AutoError::Excel { number: 1004, description, .. }) if description.starts_with("Cannot run the macro") => Ok(AutoValue::Empty),
                ran => ran.map(|_| AutoValue::Empty),
            }
        });

        handlers.on("Worksheet", "CircularReference", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |access, _| {
                let first = Self::session_of(access, c)?.host().circular_cells().into_iter().find(|at| at.sheet() == sheet);
                let Some(at) = first else { return Ok(AutoValue::Empty) };
                let cell = GridArea::new(at, at).expect("one cell is an area");
                let reference = ReferenceLike::from_areas(vec![cell]).map_err(|_| geometry::type_mismatch())?;
                m.acquire(access, &reference, RangeAxis::Cells)
            })
        });

        handlers.on("Range", "ListHeaderRows", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let host = Self::session_of(access, c)?.host();
                let area = range.areas()[0];
                // One cell stands for the list around it.
                let list = if area.cell_count() == 1 { crate::filter::current_region_of(host, area.first()) } else { area };
                Ok(AutoValue::I4(i32::from(list.row_count() > 1 && crate::actions::has_header(host, list))))
            })
        });
        handlers.on("Range", "FlashFill", Method, |m, t, c| {
            no_args(c)?;
            m.mutate_with_owner(t, c, RANGES, |session, range| {
                let range = range.ok_or_else(geometry::type_mismatch)?;
                let [area] = range.areas() else { return Err(failed("Range", "FlashFill")) };
                m.guard_area(session, *area)?;
                crate::prepare_paste(session.host(), PasteSource::FlashFill, *area, PasteMode::Values)
                    .map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                    .map_err(|why| AutoError::excel(1004, why))
            })?;
            Ok(AutoValue::Empty)
        });
    }

    fn register_names_more(handlers: &mut Handlers<Self>) {
        handlers.on("Name", "Comment", Get, |m, t, c| {
            m.with_name(t, c, |_, _, name| Ok(AutoValue::text(name.comment.as_deref().unwrap_or_default())))
        });
        handlers.on("Name", "Comment", Put, |m, t, c| {
            let [text] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let text = text.as_text().ok_or_else(geometry::type_mismatch)?;
            m.mutate(t, c, |session, _| {
                let ObjectKey::Name { id, .. } = t.key else { return Err(geometry::type_mismatch()) };
                let table = session.host().model().definitions().name_table();
                let name = table.get(id).ok_or_else(|| AutoError::excel(1004, ""))?;
                if text.encode_utf16().count() > 255 {
                    return Err(AutoError::excel(1004, "A name comment can contain up to 255 characters."));
                }
                let mut held = table.snapshot_keys(std::slice::from_ref(name.key()), false);
                let record = held[0].records.iter_mut().find(|record| record.origin == name.origin()).ok_or(AutoError::Disconnected)?;
                record.definition.comment = Some(text.clone()).filter(|text| !text.is_empty());
                Ok(SessionCommand::Edit { edits: vec![CellEdit::RestoreNames(held)] })
            })
        });
        // XlXLMMacroType: a function, a command, or xlNone (Excel 16.0.20729) for a name that is no macro of Excel 4.0.
        handlers.on("Name", "MacroType", Get, |m, t, c| {
            m.with_name(t, c, |_, _, name| {
                Ok(AutoValue::I4(match (name.function, name.xlm || name.vb_procedure) {
                    (true, _) => 1,
                    (false, true) => 2,
                    _ => -4142,
                }))
            })
        });
        handlers.on("Name", "WorkbookParameter", Get, |m, t, c| m.with_name(t, c, |_, _, _| Ok(AutoValue::Bool(false))));
    }

    /// The panes of a window: one, unless rows or columns are frozen. The active one is the one that scrolls.
    fn register_views(handlers: &mut Handlers<Self>) {
        handlers.on("Window", "ActiveChart", Get, |m, t, c| {
            no_args(c)?;
            m.invoke_named(t, "Caption", Get, &[])?;
            let AutoValue::Object(book) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
            m.invoke_named(&book, "ActiveChart", Get, &[])
        });
        for member in ["ActivateNext", "ActivatePrevious"] {
            handlers.on("Window", member, Method, |m, t, c| {
                no_args(c)?;
                m.beside_window(t, c.member.name == "ActivateNext")
            });
        }
        for member in ["ActivePane", "Panes", "ActiveSheetView"] {
            handlers.on("Window", member, Get, |m, t, c| {
                no_args(c)?;
                m.invoke_named(t, "Caption", Get, &[])?;
                let class = match c.member.name.as_str() {
                    "ActivePane" => "Pane",
                    "Panes" => "Panes",
                    _ => "WorksheetView",
                };
                Ok(AutoValue::Object(object(class, t.key.clone())))
            });
        }
        handlers.on("Panes", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.pane_count(t).map(AutoValue::I4)
        });
        for member in ["Item", "_Default"] {
            handlers.on("Panes", member, Get, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let (index, count) = (geometry::integer(index)?, i64::from(m.pane_count(t)?));
                match index {
                    index if index == count => Ok(AutoValue::Object(object("Pane", t.key.clone()))),
                    index if (1..count).contains(&index) => match t.key {
                        ObjectKey::BookWindow { workbook, number } => {
                            Ok(AutoValue::Object(object("Pane", ObjectKey::BookPart { workbook, part: BookPart::FrozenPane(number, index as u8) })))
                        }
                        _ => Err(geometry::type_mismatch()),
                    },
                    _ => Err(AutoError::excel(1004, "Application-defined or object-defined error")),
                }
            });
        }
        handlers.on("Pane", "Index", Get, |m, t, c| {
            no_args(c)?;
            m.pane_number(t).map(AutoValue::I4)
        });
        // The pane that scrolls is the active one, wherever the active cell is (Excel 16.0.20729).
        handlers.on("Pane", "Activate", Method, |m, t, c| {
            no_args(c)?;
            if m.pane_number(t)? < m.pane_count(t)? {
                return Err(failed("Pane", "Activate"));
            }
            m.invoke_named(&window_of(t), "Activate", Method, &[])?;
            Ok(AutoValue::Bool(true))
        });
        for (member, kind) in OF_PANE {
            handlers.on("Pane", member, kind, Self::pane_member);
        }
        for member in OF_VIEW {
            for kind in [Get, Put] {
                handlers.on("WorksheetView", member, kind, |m, t, c| m.invoke_named(&window_of(t), &c.member.name, c.member.invoke, &c.args));
            }
        }
        handlers.on("WorksheetView", "Sheet", Get, |m, t, c| match t.key {
            ObjectKey::Report { workbook, sheet, .. } => Ok(AutoValue::Object(object("Worksheet", ObjectKey::Worksheet { workbook, sheet }))),
            _ => m.invoke_named(&window_of(t), "ActiveSheet", Get, &c.args),
        });
        // A view for every sheet, in the order of the tabs.
        handlers.on("Window", "SheetViews", Get, |m, t, c| {
            no_args(c)?;
            m.invoke_named(t, "Caption", Get, &[])?;
            Ok(AutoValue::Object(object("SheetViews", t.key.clone())))
        });
        fn sheets_of(m: &WorkbookAutomation, t: &ObjectRef) -> Result<ObjectRef, AutoError> {
            let AutoValue::Object(book) = m.invoke_named(&window_of(t), "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let AutoValue::Object(sheets) = m.invoke_named(&book, "Sheets", Get, &[])? else { return Err(geometry::type_mismatch()) };
            Ok(sheets)
        }
        handlers.on("SheetViews", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.invoke_named(&sheets_of(m, t)?, "Count", Get, &[])
        });
        for member in ["Item", "_Default"] {
            handlers.on("SheetViews", member, Get, |m, t, c| {
                let sheet = m.invoke_named(&sheets_of(m, t)?, "Item", Get, &[one(c)?.clone()])?;
                let number = geometry::integer(&m.invoke_named(&window_of(t), "WindowNumber", Get, &[])?)? as u32;
                match sheet {
                    AutoValue::Object(ObjectRef { key: ObjectKey::Worksheet { workbook, sheet }, .. }) => {
                        Ok(super::report::report(workbook, sheet, "WorksheetView", calc_object_model::ReportItem::View(number)))
                    }
                    _ => Err(AutoError::not_modelled("the view of a chart sheet", RANGES)),
                }
            });
        }
        // Every window fills the program's own, so there is nothing to put beside or under another.
        handlers.on("Windows", "Arrange", Method, |_, _, _| Ok(AutoValue::Bool(true)));
    }

    fn pane_count(&self, target: &ObjectRef) -> Result<i32, AutoError> {
        let window = window_of(target);
        let side = |member: &str| -> Result<i32, AutoError> {
            Ok(1 + i32::from(geometry::integer(&self.invoke_named(&window, member, Get, &[])?)? > 0))
        };
        if !geometry::boolean(&self.invoke_named(&window, "Split", Get, &[])?)? {
            return Ok(1);
        }
        Ok(side("SplitRow")? * side("SplitColumn")?)
    }

    /// The number of a pane, from 1 in the corner.
    fn pane_number(&self, pane: &ObjectRef) -> Result<i32, AutoError> {
        match pane.key {
            ObjectKey::BookPart { part: BookPart::FrozenPane(_, number), .. } => Ok(i32::from(number)),
            _ => self.pane_count(pane),
        }
    }

    /// A member that a pane has from its window. Scrolling a frozen pane scrolls the part that isn't frozen.
    fn pane_member(&self, pane: &ObjectRef, call: &Call<'_>) -> Reply {
        let window = window_of(pane);
        let (number, count) = (self.pane_number(pane)?, self.pane_count(pane)?);
        let member = call.member.name.as_str();
        if number == count || call.member.invoke != Get {
            return self.invoke_named(&window, member, call.member.invoke, &call.args);
        }
        // Of two panes only one direction is frozen. Of four, Excel 16.0.20729 counts the second as the one below the
        // corner when it says which cells it shows, and as the one beside it when it says where that is scrolled to.
        let whole = |member: &str| Ok::<_, AutoError>(geometry::integer(&self.invoke_named(&window, member, Get, &[])?)? == 0);
        let scrolled = match (count, member) {
            (2, _) => (whole("SplitRow")?, whole("SplitColumn")?),
            (_, "VisibleRange") => (number == 2, number == 3),
            _ => (number == 3, number == 2),
        };
        match member {
            "ScrollRow" if !scrolled.0 => Ok(AutoValue::I4(1)),
            "ScrollColumn" if !scrolled.1 => Ok(AutoValue::I4(1)),
            "VisibleRange" => self.pane_cells(&window, call, scrolled),
            _ => self.invoke_named(&window, member, Get, &call.args),
        }
    }

    /// The window after this one or before it, round and round.
    fn beside_window(&self, target: &ObjectRef, next: bool) -> Reply {
        let AutoValue::Object(windows) = self.invoke_named(&application_object(), "Windows", Get, &[])? else { return Err(geometry::type_mismatch()) };
        let count = geometry::integer(&self.invoke_named(&windows, "Count", Get, &[])?)?;
        let own = geometry::integer(&self.invoke_named(target, "Index", Get, &[])?)?;
        let at = (own - 1 + if next { 1 } else { -1 }).rem_euclid(count) + 1;
        if at != own {
            let AutoValue::Object(window) = self.invoke_named(&windows, "Item", Get, &[AutoValue::I4(at as i32)])? else { return Err(geometry::type_mismatch()) };
            self.invoke_named(&window, "Activate", Method, &[])?;
        }
        Ok(AutoValue::Bool(true))
    }
}

fn application_object() -> ObjectRef {
    object("Application", ObjectKey::Application)
}
