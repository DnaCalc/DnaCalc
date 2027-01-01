//! Small objects of the application, a workbook and a cell (dc-jiaqa): `AutoCorrect`, `FileDialog`, `Speech`, `RecentFiles`,
//! document properties, connections, table styles, `Characters` and `Errors`.
use super::range_facts::{RANGES, failed};
use super::*;
use calc_object_model::{BookPart, FileDialog, FileType};

/// What a program has set on a `FileDialog`, and what the person chose.
#[derive(Clone, Default)]
pub(crate) struct PickerState {
    filters: Vec<(String, String)>,
    index: i32,
    title: Option<String>,
    button: String,
    several: bool,
    initial: String,
    view: i32,
    chosen: Vec<String>,
}

/// MsoFileDialogType.
const SAVE_AS: i32 = 2;
const FOLDER_PICKER: i32 = 4;

/// The built-in document properties, in the order of their numbers.
const BUILT_IN: [&str; 34] = [
    "Title", "Subject", "Author", "Keywords", "Comments", "Template", "Last author", "Revision number", "Application name",
    "Last print date", "Creation date", "Last save time", "Total editing time", "Number of pages", "Number of words",
    "Number of characters", "Security", "Category", "Format", "Manager", "Company", "Number of bytes", "Number of lines",
    "Number of paragraphs", "Number of slides", "Number of notes", "Number of hidden Slides", "Number of multimedia clips",
    "Hyperlink base", "Number of characters (with spaces)", "Content type", "Content status", "Language", "Document version",
];

impl HostRuntime {
    /// The program shows the file dialogs of its macros itself: it asks for the one that waits, and answers it.
    pub fn show_file_dialogs(&self) {
        self.app.file_dialogs_shown.set(true);
    }

    pub fn shows_file_dialogs(&self) -> bool {
        self.app.file_dialogs_shown.get()
    }
}

fn subscript() -> AutoError {
    AutoError::excel(9, "Subscript out of range")
}

fn text_of(value: &AutoValue) -> Result<String, AutoError> {
    value.as_text().ok_or_else(geometry::type_mismatch)
}

/// The dialog's number is what `object` carries: the interface name says which part of it.
fn picker(interface: &str, kind: i32) -> AutoValue {
    AutoValue::Object(object(interface, ObjectKey::Host(PICKERS | u64::from(kind.unsigned_abs()))))
}
const PICKERS: u64 = 0x4644_0000_0000_0000;

fn picker_of(target: &ObjectRef) -> Result<i32, AutoError> {
    match target.key {
        ObjectKey::Host(at) if at & PICKERS == PICKERS => Ok((at & 0xF) as i32),
        _ => Err(geometry::type_mismatch()),
    }
}

/// The dialog that a list of its filters or chosen files belongs to.
pub(super) fn picker_owner(part: &ObjectRef) -> Reply {
    picker_of(part).map(|kind| picker("FileDialog", kind))
}

/// An OLE date of a time as XML Schema writes it, in the zone it is written in.
pub(super) fn date_of(text: &str) -> Option<f64> {
    let number = |range: std::ops::Range<usize>| text.get(range).and_then(|part| part.parse::<i64>().ok());
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let seconds = number(11..13).unwrap_or(0) * 3600 + number(14..16).unwrap_or(0) * 60 + number(17..19).unwrap_or(0);
    // Days from the civil calendar, counted from 30 December 1899.
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let of_era = shifted.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468 + 25_569;
    Some(days as f64 + seconds as f64 / 86_400.0)
}

impl WorkbookAutomation {
    pub(super) fn register_small_objects(handlers: &mut Handlers<Self>) {
        for member in ["Id", "Tag", "Context"] {
            handlers.on("IRibbonControl", member, Get, |m, t, c| {
                no_args(c)?;
                let ObjectKey::RibbonControl { id, tag } = &t.key else { return Err(AutoError::Disconnected) };
                match c.member.name.as_str() {
                    "Id" => Ok(AutoValue::text(id)),
                    "Tag" => Ok(AutoValue::text(tag)),
                    _ => m.invoke_named(&m.application(), "ActiveWindow", Get, &[]),
                }
            });
        }
        use InvokeKind::{Get, Method};
        for member in ["AutoCorrect", "Speech"] {
            handlers.on("Application", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_app_target(t, |_| Ok(AutoValue::Object(object(&c.member.name, ObjectKey::Application))))
            });
        }
        // Every file opens for editing, so there is never a Protected View window.
        handlers.on("Application", "ProtectedViewWindows", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::Object(object("ProtectedViewWindows", ObjectKey::Application))))
        });
        handlers.on("Application", "ActiveProtectedViewWindow", Get, |_, _, c| no_args(c).map(|()| AutoValue::Empty));
        handlers.on("ProtectedViewWindows", "Count", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(0)));
        for member in ["Item", "_Default"] {
            handlers.on("ProtectedViewWindows", member, Get, |_, _, _| Err(subscript()));
        }
        for member in ["Application", "Parent"] {
            handlers.on("ProtectedViewWindows", member, Get, |m, _, c| no_args(c).map(|()| AutoValue::Object(m.application())));
        }
        // Excel 5's menu bar. Add-ins read it to learn whether a sheet can be worked on. Excel answers the same with no
        // workbook open. Its menus are not kept here, so they are refused by name.
        handlers.on("Application", "ActiveMenuBar", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::Object(object("MenuBar", ObjectKey::Application))))
        });
        handlers.on("MenuBar", "Caption", Get, |_, _, c| no_args(c).map(|()| AutoValue::text("Worksheet")));
        // xlWorksheet.
        handlers.on("MenuBar", "Index", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(-4167)));
        handlers.on("MenuBar", "BuiltIn", Get, |_, _, c| no_args(c).map(|()| AutoValue::Bool(true)));
        handlers.on("Speech", "Speak", Method, |_, _, c| match c.arg(0) {
            AutoValue::Text(_) if c.args.len() <= 4 => Ok(AutoValue::Empty),
            _ => Err(geometry::type_mismatch()),
        });
        Self::register_file_dialog(handlers);

        for (member, part) in [("Connections", BookPart::Connections), ("CustomViews", BookPart::CustomViews), ("TableStyles", BookPart::TableStyles)] {
            let _ = part;
            handlers.on("Workbook", member, Get, |m, t, c| {
                no_args(c)?;
                let part = match c.member.name.as_str() {
                    "Connections" => BookPart::Connections,
                    "CustomViews" => BookPart::CustomViews,
                    _ => BookPart::TableStyles,
                };
                m.with_target(t, |_, meta| Ok(AutoValue::Object(object(&c.member.name, ObjectKey::BookPart { workbook: meta.workbook, part: part.clone() }))))
            });
        }
        Self::register_document_properties(handlers);
        Self::register_cell_objects(handlers);
    }

    fn register_file_dialog(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Application", "FileDialog", Get, |m, t, c| {
            let [kind] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let kind = geometry::integer(kind)? as i32;
            if !(1..=4).contains(&kind) {
                return Err(geometry::type_mismatch());
            }
            m.with_app_target(t, |_| {
                m.runtime().app.file_dialogs.borrow_mut().entry(kind).or_insert_with(|| PickerState {
                    index: 0,
                    several: matches!(kind, 1 | 3),
                    view: 1,
                    // Excel's own lists for opening and saving are longer: 21 and 29 kinds of file (16.0.20729).
                    filters: match kind {
                        1 => vec![("All Files".into(), "*.*".into())],
                        SAVE_AS => vec![("Excel Workbook".into(), "*.xlsx".into())],
                        _ => Vec::new(),
                    },
                    ..Default::default()
                });
                Ok(picker("FileDialog", kind))
            })
        });
        handlers.on("FileDialog", "DialogType", Get, |_, t, c| no_args(c).and_then(|()| Ok(AutoValue::I4(picker_of(t)?))));
        for (member, interface) in [("Filters", "FileDialogFilters"), ("SelectedItems", "FileDialogSelectedItems")] {
            let _ = interface;
            handlers.on("FileDialog", member, Get, |_, t, c| {
                no_args(c)?;
                let interface = if c.member.name == "Filters" { "FileDialogFilters" } else { "FileDialogSelectedItems" };
                Ok(picker(interface, picker_of(t)?))
            });
        }
        for member in ["Title", "ButtonName", "InitialFileName", "InitialView", "FilterIndex", "AllowMultiSelect", "Item"] {
            handlers.on("FileDialog", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_picker(t, |kind, state| Ok(match c.member.name.as_str() {
                    "Title" => AutoValue::text(state.title.as_deref().unwrap_or(["", "File Open", "File Save", "Browse", "Browse"][kind as usize])),
                    "ButtonName" if state.button.is_empty() => AutoValue::text(["", "&Open", "&Save", "OK", "OK"][kind as usize]),
                    "ButtonName" => AutoValue::text(&state.button),
                    "InitialFileName" => AutoValue::text(&state.initial),
                    "InitialView" => AutoValue::I4(state.view),
                    "FilterIndex" => AutoValue::I4(state.index),
                    "AllowMultiSelect" => AutoValue::Bool(state.several),
                    _ => AutoValue::text([
                        "", "FileDialog(msoFileDialogOpen)", "FileDialog(msoFileDialogSaveAs)", "FileDialog(msoFileDialogFilePicker)",
                        "FileDialog(msoFileDialogFolderPicker)",
                    ][kind as usize]),
                }))
            });
        }
        for member in ["Title", "ButtonName", "InitialFileName", "InitialView", "FilterIndex", "AllowMultiSelect"] {
            handlers.on("FileDialog", member, Put, |m, t, c| {
                let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                m.with_picker(t, |kind, state| {
                    match c.member.name.as_str() {
                        // One folder is chosen, whatever a macro asks for.
                        "AllowMultiSelect" if kind == FOLDER_PICKER => {
                            geometry::boolean(value)?;
                        }
                        "Title" => state.title = Some(text_of(value)?),
                        "ButtonName" => state.button = text_of(value)?,
                        "InitialFileName" => state.initial = text_of(value)?,
                        "InitialView" => state.view = geometry::integer(value)? as i32,
                        "FilterIndex" => state.index = geometry::integer(value)? as i32,
                        _ => state.several = geometry::boolean(value)?,
                    }
                    Ok(AutoValue::Empty)
                })
            });
        }
        handlers.on("FileDialog", "Show", Method, |m, t, c| {
            no_args(c)?;
            let kind = picker_of(t)?;
            let state = m.runtime().app.file_dialogs.borrow().get(&kind).cloned().unwrap_or_default();
            let types: Vec<_> = state.filters.iter().map(|(label, patterns)| FileType {
                label: label.clone(),
                patterns: patterns.split([';', ',']).map(|pattern| pattern.trim().to_owned()).collect(),
            }).collect();
            let type_index = u32::try_from(state.index).ok().filter(|index| (1..=types.len() as u32).contains(index)).unwrap_or(1);
            let picked = m.host.pick_files(&FileDialog {
                save: kind == SAVE_AS,
                folder: kind == FOLDER_PICKER,
                title: state.title,
                types,
                type_index,
                suggested: Some(state.initial).filter(|initial| !initial.is_empty()),
                multi_select: state.several && !matches!(kind, SAVE_AS | FOLDER_PICKER),
            })?;
            let shown = picked.as_ref().is_some_and(|paths| !paths.is_empty());
            m.with_picker(t, |_, state| {
                state.chosen = picked.unwrap_or_default();
                Ok(AutoValue::I4(if shown { -1 } else { 0 }))
            })
        });
        handlers.on("FileDialogSelectedItems", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_picker(t, |_, state| Ok(AutoValue::I4(state.chosen.len() as i32)))
        });
        handlers.on("FileDialogSelectedItems", "Item", Method, |m, t, c| {
            let index = geometry::integer(c.arg(0))?;
            m.with_picker(t, |_, state| {
                usize::try_from(index - 1).ok().and_then(|at| state.chosen.get(at)).map(|path| AutoValue::text(path)).ok_or_else(subscript)
            })
        });
        handlers.on("FileDialogFilters", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_picker(t, |_, state| Ok(AutoValue::I4(state.filters.len() as i32)))
        });
        handlers.on("FileDialogFilters", "Clear", Method, |m, t, c| {
            no_args(c)?;
            m.with_picker(t, |_, state| {
                state.filters.clear();
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("FileDialogFilters", "Add", Method, |m, t, c| {
            if !(2..=3).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let filter = (text_of(c.arg(0))?, text_of(c.arg(1))?);
            let at = if c.arg(2).is_missing() { None } else { Some(geometry::integer(c.arg(2))?) };
            let kind = picker_of(t)?;
            if kind == FOLDER_PICKER {
                return Err(AutoError::excel(438, "Object doesn't support this property or method"));
            }
            m.with_picker(t, |_, state| {
                let at = at.map_or(Some(state.filters.len()), |at| usize::try_from(at - 1).ok()).filter(|at| *at <= state.filters.len()).ok_or_else(subscript)?;
                state.filters.insert(at, filter);
                Ok(AutoValue::Object(object("FileDialogFilter", ObjectKey::Host(PICKERS | (at as u64 + 1) << 8 | kind as u64))))
            })
        });
        handlers.on("FileDialogFilters", "Item", Method, |m, t, c| {
            let index = geometry::integer(c.arg(0))?;
            m.with_picker(t, |kind, state| {
                if !(1..=state.filters.len() as i64).contains(&index) {
                    return Err(subscript());
                }
                Ok(AutoValue::Object(object("FileDialogFilter", ObjectKey::Host(PICKERS | (index as u64) << 8 | kind as u64))))
            })
        });
        for member in ["Description", "Extensions"] {
            handlers.on("FileDialogFilter", member, Get, |m, t, c| {
                no_args(c)?;
                let ObjectKey::Host(at) = t.key else { return Err(geometry::type_mismatch()) };
                let index = ((at & !PICKERS) >> 8) as usize;
                m.with_picker(t, |_, state| {
                    let (label, patterns) = state.filters.get(index.wrapping_sub(1)).ok_or_else(subscript)?;
                    Ok(AutoValue::text(if c.member.name == "Description" { label } else { patterns }))
                })
            });
        }
    }

    fn with_picker(&self, target: &ObjectRef, work: impl FnOnce(i32, &mut PickerState) -> Reply) -> Reply {
        let kind = picker_of(target)?;
        let runtime = self.runtime();
        let mut dialogs = runtime.app.file_dialogs.borrow_mut();
        work(kind, dialogs.entry(kind).or_default())
    }

    fn register_document_properties(handlers: &mut Handlers<Self>) {
        use InvokeKind::Get;
        for member in ["BuiltinDocumentProperties", "CustomDocumentProperties"] {
            handlers.on("Workbook", member, Get, |m, t, c| {
                let custom = c.member.name.starts_with("Custom");
                let ObjectKey::Workbook(workbook) = t.key else { return Err(geometry::type_mismatch()) };
                let all = object("DocumentProperties", ObjectKey::BookPart { workbook, part: BookPart::Properties(custom) });
                match c.args.as_slice() {
                    [] | [AutoValue::Missing] => Ok(AutoValue::Object(all)),
                    // `BuiltinDocumentProperties("Title")`: the collection's default member takes the name.
                    args => m.invoke_named(&all, "Item", Get, args),
                }
            });
        }
        handlers.on("DocumentProperties", "Count", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::BookPart { part: BookPart::Properties(custom), .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.with_properties(t, |properties| Ok(AutoValue::I4(if custom { properties.custom.len() } else { BUILT_IN.len() } as i32)))
        });
        handlers.on("DocumentProperties", "Item", Get, |m, t, c| {
            let ObjectKey::BookPart { workbook, part: BookPart::Properties(custom) } = t.key else { return Err(geometry::type_mismatch()) };
            let index = c.arg(0);
            m.with_properties(t, |properties| {
                let names: Vec<&str> = if custom { properties.custom.iter().map(|held| held.name.as_str()).collect() } else { BUILT_IN.to_vec() };
                let at = match index {
                    AutoValue::Text(name) => {
                        let name = name.to_string_lossy();
                        names.iter().position(|held| held.eq_ignore_ascii_case(&name))
                    }
                    number => usize::try_from(geometry::integer(number)? - 1).ok().filter(|at| *at < names.len()),
                };
                let part = BookPart::Property(custom, at.ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))? as u32);
                Ok(AutoValue::Object(object("DocumentProperty", ObjectKey::BookPart { workbook, part })))
            })
        });
        for member in ["Name", "Value", "Type", "LinkToContent"] {
            handlers.on("DocumentProperty", member, Get, |m, t, c| {
                let ObjectKey::BookPart { part: BookPart::Property(custom, at), .. } = t.key else { return Err(geometry::type_mismatch()) };
                m.with_properties(t, |properties| document_property(properties, custom, at as usize, &c.member.name))
            });
        }
        handlers.on("DocumentProperty", "Value", InvokeKind::Put, |m, t, c| {
            let ObjectKey::BookPart { part: BookPart::Property(custom, at), .. } = t.key else { return Err(geometry::type_mismatch()) };
            let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            m.change_properties(t, |properties| {
                if custom {
                    let held = properties.custom.get_mut(at as usize).ok_or_else(|| AutoError::excel(424, "Object required"))?;
                    // The property keeps its type, and the value is converted to it.
                    held.value = property_text(held.kind, value)?;
                    return Ok(AutoValue::Empty);
                }
                let name = BUILT_IN.get(at as usize).copied().unwrap_or_default();
                let place = match name {
                    "Title" => &mut properties.title,
                    "Subject" => &mut properties.subject,
                    "Author" => &mut properties.author,
                    "Keywords" => &mut properties.keywords,
                    "Comments" => &mut properties.description,
                    "Last author" => &mut properties.last_modified_by,
                    "Category" => &mut properties.category,
                    "Manager" => &mut properties.manager,
                    "Company" => &mut properties.company,
                    "Content status" => &mut properties.status,
                    "Content type" => &mut properties.content_type,
                    "Language" => &mut properties.language,
                    "Document version" => &mut properties.version,
                    "Format" => &mut properties.presentation_format,
                    "Template" => &mut properties.template,
                    "Hyperlink base" => &mut properties.hyperlink_base,
                    // A number, or nothing (Excel 16.0.20729).
                    "Revision number" => {
                        let text = text_of(value).or_else(|_| super::report_draw::number(value).map(|number| number.to_string()))?;
                        if !text.is_empty() && text.trim().parse::<u32>().is_err() {
                            return Err(AutoError::excel(-2_147_467_259, "Method 'Value' of object 'DocumentProperty' failed"));
                        }
                        properties.revision = Some(text).filter(|text| !text.is_empty());
                        return Ok(AutoValue::Empty);
                    }
                    _ => return Err(AutoError::not_modelled(format!("Setting the document property {name}"), RANGES)),
                };
                *place = Some(text_of(value)?).filter(|text| !text.is_empty());
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("DocumentProperties", "Add", InvokeKind::Method, |m, t, c| {
            let ObjectKey::BookPart { workbook, part: BookPart::Properties(true) } = t.key else {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            };
            let name = text_of(c.arg(0))?;
            if !matches!(c.arg(1), AutoValue::Missing) && geometry::boolean(c.arg(1))? {
                return Err(AutoError::not_modelled("A document property linked to a cell", RANGES));
            }
            let kind = match geometry::integer(c.arg(2))? {
                1 | 5 => calc_doc::PropertyKind::Number,
                2 => calc_doc::PropertyKind::YesNo,
                3 => calc_doc::PropertyKind::Date,
                4 => calc_doc::PropertyKind::Text,
                _ => return Err(AutoError::excel(5, "Invalid procedure call or argument")),
            };
            m.change_properties(t, |properties| {
                if properties.custom.iter().any(|held| held.name.eq_ignore_ascii_case(&name)) {
                    return Err(AutoError::excel(-2_147_467_259, "Automation error\nUnspecified error"));
                }
                let value = property_text(kind, c.arg(3))?;
                properties.custom.push(calc_doc::CustomProperty { name: name.clone(), kind, value });
                let part = BookPart::Property(true, properties.custom.len() as u32 - 1);
                Ok(AutoValue::Object(object("DocumentProperty", ObjectKey::BookPart { workbook, part })))
            })
        });
        handlers.on("DocumentProperty", "Delete", InvokeKind::Method, |m, t, c| {
            no_args(c)?;
            let ObjectKey::BookPart { part: BookPart::Property(custom, at), .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.change_properties(t, |properties| {
                if !custom || at as usize >= properties.custom.len() {
                    return Err(AutoError::excel(-2_147_467_259, "Automation error\nUnspecified error"));
                }
                properties.custom.remove(at as usize);
                Ok(AutoValue::Empty)
            })
        });
    }

    fn with_properties(&self, target: &ObjectRef, read: impl Fn(&calc_doc::DocumentProperties) -> Reply) -> Reply {
        self.with_target(target, |access, meta| {
            let properties = match access {
                Access::Session(session, _) => session.host().document_properties(),
                Access::Invocation(_) => meta.document_properties.read(),
            }
            .map_err(|why| AutoError::not_modelled(format!("The document properties of this file: {why}"), RANGES))?;
            read(&properties)
        })
    }

    fn change_properties(
        &self, target: &ObjectRef, change: impl Fn(&mut calc_doc::DocumentProperties) -> Reply,
    ) -> Reply {
        let changed = std::cell::RefCell::new(None);
        self.with_properties(target, |properties| {
            let mut properties = properties.clone();
            let reply = change(&mut properties)?;
            *changed.borrow_mut() = Some(properties);
            Ok(reply)
        }).and_then(|reply| {
            let properties = changed.borrow_mut().take().expect("the change was made");
            self.with_write(|session| {
                session.set_document_properties(properties.clone());
                Ok(AutoValue::Empty)
            })?;
            Ok(reply)
        })
    }

    fn register_cell_objects(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Put};
        // Range.ID: Excel keeps it until the workbook is closed.
        for kind in [Get, Put] {
            handlers.on("Range", "ID", kind, |m, t, c| {
                m.with_range(t, |_, meta, range, _| {
                    let key = (meta.workbook, range.areas()[0].first());
                    let runtime = m.runtime();
                    let mut held = runtime.app.range_ids.borrow_mut();
                    if c.member.invoke == Get {
                        return Ok(AutoValue::text(held.get(&key).map_or("", String::as_str)));
                    }
                    held.insert(key, text_of(c.arg(0))?);
                    Ok(AutoValue::Empty)
                })
            });
        }
        // The green corners of cells are settings of the person's view: a macro turns one off and reads it back.
        handlers.on("Range", "Errors", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let reference = m.retain_range(access, range)?;
                Ok(AutoValue::Object(object("Errors", ObjectKey::RangeEdge { reference, edge: 0 })))
            })
        });
        for member in ["Item", "_Default"] {
            handlers.on("Errors", member, Get, |m, t, c| {
                let index = geometry::integer(c.arg(0))?;
                let ObjectKey::RangeEdge { reference, .. } = &t.key else { return Err(geometry::type_mismatch()) };
                if !(1..=9).contains(&index) {
                    return Err(subscript());
                }
                m.with_range(&object("Range", ObjectKey::Range(reference.clone())), |access, _, range, _| {
                    let reference = m.retain_range(access, range)?;
                    Ok(AutoValue::Object(object("Error", ObjectKey::RangeEdge { reference, edge: index as i32 })))
                })
            });
        }
        for kind in [Get, Put] {
            handlers.on("Error", "Ignore", kind, |m, t, c| {
                let ObjectKey::RangeEdge { reference, edge } = &t.key else { return Err(geometry::type_mismatch()) };
                m.with_range(&object("Range", ObjectKey::Range(reference.clone())), |_, meta, range, _| {
                    let first = range.areas()[0].first();
                    let key = (meta.workbook, Some(first.sheet()), format!("Error {edge} {} {}", first.row(), first.column()));
                    let runtime = m.runtime();
                    let mut kept = runtime.app.kept.borrow_mut();
                    if c.member.invoke == Get {
                        return Ok(kept.get(&key).cloned().unwrap_or(AutoValue::Bool(false)));
                    }
                    kept.insert(key, AutoValue::Bool(geometry::boolean(c.arg(0))?));
                    Ok(AutoValue::Empty)
                })
            });
        }
        handlers.on("Range", "Show", InvokeKind::Method, |m, t, c| {
            no_args(c)?;
            // Scroll it into view, which only a window does; the selection stays.
            m.with_range(t, |_, _, _, _| Ok(AutoValue::Bool(true)))
        });
        // DisplayFormat: the cell's look with its conditional formats.
        handlers.on("Range", "DisplayFormat", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let reference = m.retain_range(access, range)?;
                Ok(AutoValue::Object(object("DisplayFormat", ObjectKey::RangeFormat(reference))))
            })
        });
        for member in ["Interior", "Font", "Borders", "NumberFormat", "HorizontalAlignment", "VerticalAlignment", "WrapText", "Locked", "Style",
            "AddIndent", "FormulaHidden", "IndentLevel", "MergeCells", "NumberFormatLocal", "Orientation", "ReadingOrder", "ShrinkToFit", "Characters"] {
            handlers.on("DisplayFormat", member, Get, |m, t, c| {
                let ObjectKey::RangeFormat(reference) = &t.key else { return Err(geometry::type_mismatch()) };
                let range = object("Range", ObjectKey::Range(reference.clone()));
                let mut ruled = None;
                let mut dressed = None;
                m.with_range(&range, |access, _, cells, _| {
                    let definitions = Self::session_of(access, c)?.host().model().definitions();
                    let sheet = cells.areas()[0].sheet();
                    let rules = definitions.conditional_rules(sheet);
                    let meets = |area: GridArea| cells.areas().iter().any(|cells| cells.intersection(area).is_some());
                    let in_table = definitions.tables().iter().any(|table| table.sheet == sheet && meets(table.area))
                        || definitions.pivots().sheet(sheet).is_some_and(|sheet| sheet.tables.iter().any(|table| meets(table.area)));
                    if rules.iter().flat_map(|rule| &rule.areas).any(|area| meets(*area)) {
                        ruled = Some(m.retain_range(access, cells)?);
                    } else if in_table {
                        dressed = Some(m.retain_range(access, cells)?);
                    }
                    Ok(AutoValue::Empty)
                })?;
                let whole = matches!(c.member.name.as_str(), "Interior" | "Font");
                match (ruled.or(dressed.filter(|_| whole)), c.member.name.as_str()) {
                    (Some(shown), "Interior" | "Font") => {
                        no_args(c)?;
                        Ok(AutoValue::Object(object(&c.member.name, ObjectKey::ShownFormat(shown))))
                    }
                    (Some(shown), "NumberFormat") => m.shown_format(&object("DisplayFormat", ObjectKey::ShownFormat(shown)), c),
                    (Some(shown), "NumberFormatLocal") => {
                        let mut profile = None;
                        m.with_range(&range, |_, meta, _, _| {
                            profile = meta.formats.profile;
                            Ok(AutoValue::Empty)
                        })?;
                        m.format_code_local(&object("DisplayFormat", ObjectKey::ShownFormat(shown)), c, profile)
                    }
                    (Some(_), "Borders") => Err(AutoError::not_modelled("DisplayFormat.Borders of cells with conditional formats", RANGES)),
                    _ => m.invoke_named(&range, &c.member.name, Get, &c.args),
                }
            });
        }
        // Checkboxes in cells: CellControl, and RemoveControls takes them away.
        handlers.on("Range", "CellControl", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let reference = m.retain_range(access, range)?;
                Ok(AutoValue::Object(object("CellControl", ObjectKey::RangeFormat(reference))))
            })
        });
        // XlCellControlType: none, unknown, checkbox; Empty where the cells differ.
        handlers.on("CellControl", "Type", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::RangeFormat(reference) = &t.key else { return Err(geometry::type_mismatch()) };
            m.with_range(&object("Range", ObjectKey::Range(reference.clone())), |access, _, range, _| {
                let host = Self::session_of(access, c)?.host();
                let mut shown = None;
                for area in range.areas() {
                    for run in crate::format_regions(host, *area).map_err(|reason| AutoError::not_modelled(reason, RANGES))? {
                        let own = host.style_checkbox(run.format);
                        if shown.is_some_and(|shown| shown != own) {
                            return Ok(AutoValue::Empty);
                        }
                        shown = Some(own);
                    }
                }
                Ok(AutoValue::I4(if shown == Some(true) { 2 } else { 0 }))
            })
        });
        for (class, member) in [("CellControl", "SetCheckbox"), ("Range", "RemoveControls")] {
            handlers.on(class, member, InvokeKind::Method, |m, t, c| {
                no_args(c)?;
                let range = match &t.key {
                    ObjectKey::RangeFormat(reference) => object("Range", ObjectKey::Range(reference.clone())),
                    _ => t.clone(),
                };
                let mut areas = Vec::new();
                m.with_range(&range, |_, _, range, _| {
                    areas = range.areas().to_vec();
                    Ok(AutoValue::Empty)
                })?;
                let change = if c.member.name == "SetCheckbox" { crate::CheckboxChange::Insert } else { crate::CheckboxChange::Remove };
                m.mutate_with_owner(&range, c, RANGES, |session, _| {
                    let Some(sheet) = areas.first().map(|area| area.sheet()) else { return Err(geometry::type_mismatch()) };
                    // Excel gives cells of a protected sheet checkboxes, and does not take them away (16.0.20729).
                    if c.member.name == "RemoveControls"
                        && session.host().protection_refuses(sheet, crate::ProtectedEdit::Format).map_err(|reason| AutoError::not_modelled(reason, RANGES))?
                    {
                        return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
                    }
                    let edits = crate::prepare_checkboxes(session.host(), &areas, change).map_err(|reason| AutoError::not_modelled(reason, RANGES))?;
                    Ok(crate::SessionCommand::Edit { edits })
                })?;
                Ok(AutoValue::Empty)
            });
        }
        // Characters(Start, Length) of a cell's text.
        handlers.on("Range", "Characters", Get, |m, t, c| {
            if c.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            let place = |index: usize| if c.arg(index).is_missing() { Ok(None) } else { geometry::integer(c.arg(index)).map(Some) };
            let (start, length) = (place(0)?.unwrap_or(1).max(1) as u32, place(1)?.map(|length| length.max(0) as u32));
            m.with_range(t, |access, _, range, _| {
                let reference = m.retain_range(access, range)?;
                Ok(AutoValue::Object(object("Characters", ObjectKey::Characters { reference, start, length })))
            })
        });
        handlers.on("Characters", "Count", Get, |m, t, c| {
            if Self::of_drawing(t) { return m.drawing_characters_member(t, c); }
            no_args(c)?;
            Ok(AutoValue::I4(m.characters(t)?.1.len() as i32))
        });
        for member in ["Text", "Caption"] {
            handlers.on("Characters", member, Get, |m, t, c| {
                if Self::of_drawing(t) { return m.drawing_characters_member(t, c); }
                no_args(c)?;
                let (before, shown, after) = m.characters(t)?;
                // The text that a formula gives has no characters of its own to read (Excel 16.0.20729).
                if let ObjectKey::Characters { reference, .. } = &t.key
                    && before.iter().chain(&shown).chain(&after).next() == Some(&u16::from(b'='))
                    && matches!(m.invoke_named(&object("Range", ObjectKey::Range(reference.clone())), "HasFormula", Get, &[])?, AutoValue::Bool(true))
                {
                    return Err(AutoError::excel(1004, format!("Unable to get the {} property of the Characters class", c.member.name)));
                }
                Ok(AutoValue::text(&String::from_utf16_lossy(&shown)))
            });
            handlers.on("Characters", member, Put, |m, t, c| {
                if Self::of_drawing(t) { return m.drawing_characters_member(t, c); }
                m.put_characters(t, c, text_of(c.arg(0))?)
            });
        }
        handlers.on("Characters", "Insert", InvokeKind::Method, |m, t, c| {
            if Self::of_drawing(t) { return m.drawing_characters_member(t, c); }
            m.put_characters(t, c, text_of(c.arg(0))?)
        });
        handlers.on("Characters", "Delete", InvokeKind::Method, |m, t, c| {
            if Self::of_drawing(t) { return m.drawing_characters_member(t, c); }
            no_args(c)?;
            m.put_characters(t, c, String::new())
        });
        handlers.on("Characters", "Font", Get, |m, t, c| {
            if Self::of_drawing(t) { return m.drawing_characters_member(t, c); }
            no_args(c)?;
            let (before, _, after) = m.characters(t)?;
            let ObjectKey::Characters { reference, start, length } = &t.key else { return Err(geometry::type_mismatch()) };
            if !before.is_empty() || !after.is_empty() {
                return m.about_same_cells(t, "Font", |reference| ObjectKey::Characters { reference, start: *start, length: *length });
            }
            m.invoke_named(&object("Range", ObjectKey::Range(reference.clone())), "Font", Get, &[])
        });
    }

    /// The text before the characters, the characters and the text after them.
    fn characters(&self, target: &ObjectRef) -> Result<(Vec<u16>, Vec<u16>, Vec<u16>), AutoError> {
        let ObjectKey::Characters { reference, start, length } = &target.key else { return Err(geometry::type_mismatch()) };
        let range = object("Range", ObjectKey::Range(reference.clone()));
        let text: Vec<u16> = match self.invoke_named(&range, "Formula", InvokeKind::Get, &[])? {
            AutoValue::Text(text) => text.utf16_code_units().to_vec(),
            AutoValue::Array(_) | AutoValue::Null => return Err(failed("Range", "Characters")),
            _ => Vec::new(),
        };
        let from = (*start as usize - 1).min(text.len());
        let to = length.map_or(text.len(), |length| (from + length as usize).min(text.len()));
        Ok((text[..from].to_vec(), text[from..to].to_vec(), text[to..].to_vec()))
    }

    fn put_characters(&self, target: &ObjectRef, call: &Call<'_>, text: String) -> Reply {
        let (mut whole, old, after) = self.characters(target)?;
        let ObjectKey::Characters { reference, .. } = &target.key else { return Err(geometry::type_mismatch()) };
        // The other parts of the text keep their looks.
        let mut rich = false;
        self.with_range(target, |access, _, range, _| {
            if let Access::Session(session, _) = access {
                rich = !session.host().text_runs(range.areas()[0].first()).is_empty();
            }
            Ok(AutoValue::Empty)
        })?;
        if rich {
            let new: Vec<u16> = text.encode_utf16().collect();
            let (from, to) = (whole.len() as u32, (whole.len() + old.len()) as u32);
            let range = object("Range", ObjectKey::Range(reference.clone()));
            return self.mutate_areas(&range, call, |session, range| {
                let edits = crate::rich_text::replace_part(session.host(), range.areas()[0].first(), from, to, &new)
                    .map_err(|reason| AutoError::not_modelled(reason, RANGES))?;
                Ok(crate::SessionCommand::Edit { edits })
            });
        }
        whole.extend(text.encode_utf16());
        whole.extend(after);
        let range = object("Range", ObjectKey::Range(reference.clone()));
        self.invoke_named(&range, "Value", InvokeKind::Put, &[AutoValue::Missing, AutoValue::text(&String::from_utf16_lossy(&whole))])
    }
}

/// A value as the file writes a property of this type.
fn property_text(kind: calc_doc::PropertyKind, value: &AutoValue) -> Result<String, AutoError> {
    use calc_doc::PropertyKind;
    Ok(match kind {
        // A text property that is given a number keeps the number's text.
        PropertyKind::Text => match value {
            AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R4(_) | AutoValue::R8(_) => {
                super::report_draw::number(value)?.to_string()
            }
            _ => text_of(value)?,
        },
        PropertyKind::YesNo => geometry::boolean(value)?.to_string(),
        PropertyKind::Number => super::report_draw::number(value)?.to_string(),
        PropertyKind::Date => date_text(super::report_draw::number(value)?),
    })
}

/// The time of an OLE date as XML Schema writes it.
fn date_text(date: f64) -> String {
    let seconds = (date * 86_400.).round() as i64;
    let (days, seconds) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // The civil calendar from days, counted from 1 March of the year 0.
    let days = days - 25_569 + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let (day, month) = (of_year - (153 * shifted + 2) / 5 + 1, if shifted < 10 { shifted + 3 } else { shifted - 9 });
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", seconds / 3_600, seconds / 60 % 60, seconds % 60)
}

fn document_property(properties: &calc_doc::DocumentProperties, custom: bool, at: usize, member: &str) -> Reply {
    use calc_doc::PropertyKind;
    // MsoDocProperties: number 1, yes or no 2, date 3, text 4, floating point 5.
    let (name, value, kind) = if custom {
        let held = properties.custom.get(at).ok_or_else(|| AutoError::excel(424, "Object required"))?;
        let text = AutoValue::text(&held.value);
        let (value, kind) = match held.kind {
            PropertyKind::Text => (text, 4),
            PropertyKind::Number => match held.value.parse::<i32>() {
                Ok(number) => (AutoValue::I4(number), 1),
                Err(_) => (held.value.parse().map_or(text, AutoValue::R8), 5),
            },
            PropertyKind::Date => (date_of(&held.value).map_or(text, AutoValue::Date), 3),
            PropertyKind::YesNo => (AutoValue::Bool(matches!(held.value.as_str(), "true" | "1")), 2),
        };
        (held.name.clone(), Some(value), kind)
    } else {
        let name = *BUILT_IN.get(at).ok_or_else(|| AutoError::excel(424, "Object required"))?;
        // A property that was never set is Empty, without an error (Excel 16.0.20729).
        let text = |value: &Option<String>| (Some(value.as_deref().map_or(AutoValue::Empty, AutoValue::text)), 4);
        let date = |value: &Option<String>| (value.as_deref().and_then(date_of).map(AutoValue::Date), 3);
        let (value, kind) = match name {
            "Title" => text(&properties.title),
            "Subject" => text(&properties.subject),
            "Author" => text(&properties.author),
            "Keywords" => text(&properties.keywords),
            "Comments" => text(&properties.description),
            "Last author" => text(&properties.last_modified_by),
            "Application name" => (Some(AutoValue::text("Microsoft Excel")), 4),
            "Category" => text(&properties.category),
            "Manager" => text(&properties.manager),
            "Company" => text(&properties.company),
            "Content status" => text(&properties.status),
            "Last print date" => date(&properties.last_printed),
            "Creation date" => date(&properties.created),
            "Last save time" => date(&properties.modified),
            "Template" => text(&properties.template),
            "Revision number" => text(&properties.revision),
            "Format" => text(&properties.presentation_format),
            "Hyperlink base" => text(&properties.hyperlink_base),
            "Content type" => text(&properties.content_type),
            "Language" => text(&properties.language),
            "Document version" => text(&properties.version),
            "Security" => (Some(AutoValue::I4(0)), 1),
            _ => (None, 1),
        };
        (name.to_owned(), value, kind)
    };
    match member {
        "Name" => Ok(AutoValue::text(&name)),
        "Type" => Ok(AutoValue::I4(kind)),
        "LinkToContent" => Ok(AutoValue::Bool(false)),
        // Excel has no value for the counts that only Word and PowerPoint keep, nor for a date that never was.
        _ => value.ok_or_else(|| AutoError::excel(-2_147_467_259, "Automation error\nUnspecified error")),
    }
}
