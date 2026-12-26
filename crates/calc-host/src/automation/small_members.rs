//! Members of the application, a workbook and a range that macros use now and then (dc-3zb90).
use super::chart_parts::one;
use super::range_facts::{RANGES, failed};
use super::report_draw::number;
use super::*;
use crate::{CellEdit, SessionCommand};
use InvokeKind::{Get, Method, Put};

/// The cells stand below the column headings and beside the row headings of a new window, in pixels at 96 dpi.
use super::everyday::HEADINGS;

/// The built-in properties that say who made a workbook and what it is about.
const ABOUT: [&str; 11] = [
    "Title", "Subject", "Author", "Keywords", "Comments", "Last author", "Category", "Manager", "Company", "Content type", "Content status",
];

/// What Excel puts on the clipboard for copied cells.
const CELLS_ON_CLIPBOARD: [i32; 25] =
    [0, 2, 4, 5, 6, 7, 8, 9, 11, 12, 14, 17, 19, 22, 23, 31, 32, 33, 44, 45, 50, 58, 63, 71, 72];

/// How Excel words what fails in the application and in a workbook.
fn method_failed(class: &str, member: &str) -> AutoError {
    AutoError::excel(1004, format!("Method '{member}' of object '_{class}' failed"))
}

/// A list counted from one.
fn row(values: Vec<AutoValue>) -> AutoValue {
    AutoValue::Array(Box::new(calc_object_model::AutoArray::vector(1, values)))
}

impl WorkbookAutomation {
    /// `Application.Goto`, which keeps what was selected for `PreviousSelections`.
    pub(super) fn app_goto_remembering(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = |of: &ObjectRef, name: &str| self.invoke_named(of, name, Get, &[]).ok().and_then(|value| value.as_text());
        let part = |of: &ObjectRef, name: &str| match self.invoke_named(of, name, Get, &[]) {
            Ok(AutoValue::Object(object)) => Some(object),
            _ => None,
        };
        let selected = part(target, "Selection").and_then(|range| {
            let sheet = part(&range, "Worksheet")?;
            Some((text(&part(&sheet, "Parent")?, "Name")?, text(&sheet, "Name")?, text(&range, "Address")?))
        });
        let went = self.app_goto(target, call)?;
        if let Some(selected) = selected {
            let runtime = self.runtime();
            let mut previous = runtime.app.previous.borrow_mut();
            // A range of another workbook is gone to there, which asks here once more.
            if previous.first() != Some(&selected) {
                previous.insert(0, selected);
            }
            previous.truncate(4);
        }
        Ok(went)
    }

    pub(super) fn register_small_members(handlers: &mut Handlers<Self>) {
        // No converter for other files is installed. Excel does not tell of its memory either.
        handlers.on("Application", "FileConverters", Get, |m, t, _| m.with_app_target(t, |_| Ok(AutoValue::Null)));
        handlers.on("Application", "ProductCode", Get, |m, t, c| {
            no_args(c)?;
            // The one Microsoft documents for Excel 2016 and later, 64-bit.
            m.with_app_target(t, |_| Ok(AutoValue::text("{90160000-000F-0000-1000-0000000FF1CE}")))
        });
        for member in ["MemoryFree", "MemoryUsed", "MemoryTotal"] {
            handlers.on("Application", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_app_target(t, |_| Err(geometry::type_mismatch()))
            });
        }
        // What the Repeat command says and runs. Nothing here repeats a macro, so this is only taken.
        handlers.on("Application", "OnRepeat", Method, |m, t, c| {
            if c.args.len() != 2 {
                return Err(geometry::bad_count());
            }
            for word in &c.args {
                word.as_text().ok_or_else(geometry::type_mismatch)?;
            }
            if c.arg(1).as_text().is_some_and(|name| name.is_empty()) {
                return Err(method_failed("Application", "OnRepeat"));
            }
            m.with_app_target(t, |_| Ok(AutoValue::Empty))
        });
        // No macro is recorded while another runs.
        handlers.on("Application", "RecordMacro", Method, |m, t, _| m.with_app_target(t, |_| Ok(AutoValue::Empty)));
        // No other program of Microsoft's is started from here.
        handlers.on("Application", "ActivateMicrosoftApp", Method, |m, t, c| {
            let program = geometry::integer(one(c)?)?;
            m.with_app_target(t, |_| {
                Err(if (1..=7).contains(&program) { failed("Application", "ActivateMicrosoftApp") } else { AutoError::excel(5, "Invalid procedure call or argument") })
            })
        });

        // XlClipboardFormat, or -1 alone where nothing is on the clipboard.
        handlers.on("Application", "ClipboardFormats", Get, |m, t, c| {
            if c.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            let marked = geometry::integer(&m.invoke_named(t, "CutCopyMode", Get, &[])?)? != 0;
            let formats: &[i32] = if marked { &CELLS_ON_CLIPBOARD } else { &[-1] };
            if !c.arg(0).is_missing() {
                let at = usize::try_from(geometry::integer(c.arg(0))? - 1).ok();
                return at.and_then(|at| formats.get(at)).map(|format| AutoValue::R8(f64::from(*format))).ok_or_else(|| failed("Application", "ClipboardFormats"));
            }
            Ok(row(formats.iter().map(|format| AutoValue::R8(f64::from(*format))).collect()))
        });
        // The ranges that were selected before the last four times a macro went somewhere, the latest first.
        handlers.on("Application", "PreviousSelections", Get, |m, t, c| {
            if c.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            let held = m.with_app_target(t, |_| Ok(AutoValue::Empty)).map(|_| m.runtime().app.previous.borrow().clone())?;
            let range = |(book, sheet, address): &(String, String, String)| -> Reply {
                let object_of = |value| match value {
                    AutoValue::Object(object) => Ok(object),
                    _ => Err(geometry::type_mismatch()),
                };
                let book = object_of(m.invoke_named(&object_of(m.invoke_named(t, "Workbooks", Get, &[])?)?, "Item", Get, &[AutoValue::text(book)])?)?;
                let sheet = object_of(m.invoke_named(&object_of(m.invoke_named(&book, "Worksheets", Get, &[])?)?, "Item", Get, &[AutoValue::text(sheet)])?)?;
                m.invoke_named(&sheet, "Range", Get, &[AutoValue::text(address)])
            };
            if c.arg(0).is_missing() {
                return if held.is_empty() { Err(AutoError::excel(91, "Object variable or With block variable not set")) } else { Ok(row(held.iter().map(range).collect::<Result<_, _>>()?)) };
            }
            let at = usize::try_from(geometry::integer(c.arg(0))? - 1).ok().filter(|at| *at < 4)
                .ok_or_else(|| method_failed("Application", "PreviousSelections"))?;
            held.get(at).map_or_else(|| Err(AutoError::excel(9, "Subscript out of range")), range)
        });
        // Nothing a person did waits to be done again while a macro runs.
        handlers.on("Application", "Repeat", Method, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Err(method_failed("Application", "Repeat")))
        });
        for member in ["ConsolidationFunction", "ConsolidationSources", "ConsolidationOptions"] {
            handlers.on("Worksheet", member, Get, |m, t, c| {
                let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
                m.with_target(t, |_, _| Ok(AutoValue::Empty))?;
                let held = m.with_book_state(|state| state.consolidated.get(&sheet).cloned());
                let (function, sources, options) = held.unwrap_or((-4157, Vec::new(), [false; 3]));
                Ok(match c.member.name.as_str() {
                    "ConsolidationFunction" => AutoValue::I4(function),
                    "ConsolidationOptions" => row(options.map(AutoValue::Bool).into()),
                    _ if sources.is_empty() => AutoValue::Empty,
                    _ => row(sources.iter().map(|source| AutoValue::text(source)).collect()),
                })
            });
        }

        // The page breaks of a sheet under their older name.
        handlers.on("Worksheet", "DisplayAutomaticPageBreaks", Get, |m, t, c| m.invoke_named(t, "DisplayPageBreaks", Get, &c.args));
        handlers.on("Worksheet", "DisplayAutomaticPageBreaks", Put, |m, t, c| m.invoke_named(t, "DisplayPageBreaks", Put, &c.args));
        handlers.on("Range", "CalculateRowMajorOrder", Method, |m, t, c| {
            m.invoke_named(t, "Calculate", Method, &c.args)?;
            Ok(AutoValue::Null)
        });
        // Range.Sort with its arguments in another order; the method of sorting comes first.
        handlers.on("Range", "SortSpecial", Method, |m, t, c| {
            if c.args.len() > 15 {
                return Err(geometry::bad_count());
            }
            let order = [1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11, 0, 12, 13, 14];
            m.invoke_named(t, "Sort", Method, &order.map(|at| c.arg(at).clone()))
        });

        handlers.on("Window", "RangeFromPoint", Method, Self::range_from_point);
        // The tabs of the sheets are scrolled on the screen alone.
        handlers.on("Window", "ScrollWorkbookTabs", Method, |m, t, c| {
            if c.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            let given: Vec<_> = c.args.iter().filter(|arg| !arg.is_missing()).collect();
            if given.is_empty() {
                return Err(failed("Window", "ScrollWorkbookTabs"));
            }
            given.iter().try_for_each(|value| geometry::integer(value).map(|_| ()))?;
            m.with_target(t, |_, _| Ok(AutoValue::Empty))
        });

        handlers.on("Workbook", "DeleteNumberFormat", Method, Self::delete_number_format);
        // xlReadWrite 2, xlReadOnly 3.
        handlers.on("Workbook", "ChangeFileAccess", Method, |m, t, c| {
            if c.args.is_empty() || c.args.len() > 3 {
                return Err(geometry::bad_count());
            }
            let refused = || method_failed("Workbook", "ChangeFileAccess");
            let read_only = match geometry::integer(c.arg(0))? {
                2 => false,
                3 => true,
                _ => return Err(refused()),
            };
            let ObjectKey::Workbook(workbook) = t.key else { return Err(geometry::type_mismatch()) };
            let path = m.invoke_named(t, "Path", Get, &[])?.as_text().unwrap_or_default();
            let now = m.runtime().is_read_only(workbook);
            if path.is_empty() || now == read_only {
                return Err(refused());
            }
            if matches!(m.invoke_named(t, "Saved", Get, &[])?, AutoValue::Bool(false)) {
                return Err(AutoError::not_modelled("Workbook.ChangeFileAccess with changes that are not saved", RANGES));
            }
            m.runtime().set_book_read_only(workbook, read_only);
            Ok(AutoValue::Empty)
        });
        handlers.on("Workbook", "RemoveDocumentInformation", Method, Self::remove_document_information);
    }

    /// What stands at a point of the screen, in pixels: a shape, a cell, or nothing outside the cells.
    fn range_from_point(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 2 {
            return Err(geometry::bad_count());
        }
        let place = [number(call.arg(0))?, number(call.arg(1))?];
        let object_of = |value| match value {
            AutoValue::Object(object) => Ok(object),
            _ => Err(geometry::type_mismatch()),
        };
        let read = |of: &ObjectRef, name: &str| self.invoke_named(of, name, Get, &[]).and_then(|value| number(&value));
        let sheet = object_of(self.invoke_named(target, "ActiveSheet", Get, &[])?)?;
        let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(failed("Window", "RangeFromPoint")) };
        let mut points = [0.0; 2];
        for (at, (corner, first, headings, size)) in
            [("Left", "ScrollColumn", HEADINGS.0, "UsableWidth"), ("Top", "ScrollRow", HEADINGS.1, "UsableHeight")].into_iter().enumerate()
        {
            let inside = place[at] - read(target, corner)? / 0.75 - headings;
            if inside < 0.0 || inside * 0.75 > read(target, size)? {
                return Ok(AutoValue::Empty);
            }
            let start = read(target, first)? as u32;
            let mut hidden = 0.0;
            self.with_target(&sheet, |access, _| {
                let corner = Self::session_of(access, call)?.host().cell_corner(id, if at == 0 { 1 } else { start }, if at == 0 { start } else { 1 });
                hidden = if at == 0 { corner.0 } else { corner.1 };
                Ok(AutoValue::Empty)
            })?;
            points[at] = inside * 0.75 + hidden;
        }
        let shapes = object_of(self.invoke_named(&sheet, "Shapes", Get, &[])?)?;
        for at in (1..=read(&shapes, "Count")? as i32).rev() {
            let shape = object_of(self.invoke_named(&shapes, "Item", Method, &[AutoValue::I4(at)])?)?;
            let seen = geometry::boolean(&self.invoke_named(&shape, "Visible", Get, &[])?)?;
            let within = |from: &str, size: &str, point: f64| Ok::<_, AutoError>((0.0..=read(&shape, size)?).contains(&(point - read(&shape, from)?)));
            if seen && within("Left", "Width", points[0])? && within("Top", "Height", points[1])? {
                return Ok(AutoValue::Object(shape));
            }
        }
        self.with_target(&sheet, |access, _| {
            let point = Self::session_of(access, call)?.host().point_at(id, points[0], points[1]);
            let cell = calc_value::CellKey::new(id, point.row + 1, point.column + 1).map_err(|_| busy())?;
            self.acquire(access, &ReferenceLike::area(GridArea::cell(cell)), RangeAxis::Cells)
        })
    }

    /// Cells with this format get General. A format of Excel's own can't be deleted.
    fn delete_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let code = one(call)?.as_text().ok_or_else(geometry::type_mismatch)?;
        self.mutate_with_owner(target, call, RANGES, |session, _| {
            let mut styles = (**session.host().styles()).clone();
            let held: Vec<_> = styles.number_formats.iter().filter(|held| held.code == code).map(|held| held.id).collect();
            if (0..=49).any(|id| session.host().builtin_format(id).is_some_and(|format| *format == code)) {
                return Err(method_failed("Workbook", "DeleteNumberFormat"));
            }
            for format in styles.cell_formats.iter_mut().chain(&mut styles.cell_style_formats) {
                if format.number_format_id.is_some_and(|id| held.contains(&id)) {
                    format.number_format_id = Some(0);
                }
            }
            styles.number_formats.retain(|format| !held.contains(&format.id));
            Ok(SessionCommand::Edit { edits: vec![CellEdit::Styles(std::sync::Arc::new(styles))] })
        })?;
        Ok(AutoValue::Empty)
    }

    /// `RemoveDocumentInformation(XlRemoveDocInfoType)`: what a person takes out before giving a workbook to others.
    fn remove_document_information(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let kind = geometry::integer(one(call)?)?;
        // Mail headers, routing, shared workspaces, ink, servers, printers, web add-ins: nothing here writes any.
        const NONE_HERE: [i64; 11] = [5, 6, 7, 11, 13, 14, 15, 16, 20, 21, 22];
        let object_of = |value| match value {
            AutoValue::Object(object) => Ok(object),
            _ => Err(geometry::type_mismatch()),
        };
        let all = kind == 99;
        let each = |collection: ObjectRef, change: &dyn Fn(&ObjectRef) -> Result<(), AutoError>| {
            let count = geometry::integer(&self.invoke_named(&collection, "Count", Get, &[])?)? as i32;
            // From the last one on, since a change may take it out of the list.
            (1..=count).rev().try_for_each(|at| {
                let item = self.invoke_named(&collection, "Item", Get, &[AutoValue::I4(at)])
                    .or_else(|_| self.invoke_named(&collection, "Item", Method, &[AutoValue::I4(at)]))?;
                change(&object_of(item)?)
            })
        };
        let list = |of: &ObjectRef, name: &str| object_of(self.invoke_named(of, name, Get, &[])?);
        if !all && ![1, 4, 8, 12, 18].contains(&kind) {
            return if NONE_HERE.contains(&kind) {
                self.with_target(target, |_, _| Ok(AutoValue::Empty))
            } else if kind == 19 {
                // Connections that nothing uses.
                each(list(target, "Connections")?, &|connection| {
                    let ranges = list(connection, "Ranges")?;
                    if geometry::integer(&self.invoke_named(&ranges, "Count", Get, &[])?)? == 0 {
                        self.invoke_named(connection, "Delete", Method, &[])?;
                    }
                    Ok(())
                })?;
                Ok(AutoValue::Empty)
            } else if kind == 23 {
                // Taking out a data model that the file brought is not built; without one there is nothing to do.
                each(list(target, "Connections")?, &|connection| {
                    const MODEL: i64 = 7;
                    if geometry::integer(&self.invoke_named(connection, "Type", Get, &[])?)? == MODEL {
                        return Err(AutoError::not_modelled(format!("Workbook.RemoveDocumentInformation({kind})"), RANGES));
                    }
                    Ok(())
                })?;
                Ok(AutoValue::Empty)
            } else {
                Err(AutoError::excel(5, "Invalid procedure call or argument"))
            };
        }
        if all || kind == 1 {
            each(list(target, "Worksheets")?, &|sheet| {
                let cells = list(sheet, "Cells")?;
                self.invoke_named(&cells, "ClearComments", Method, &[]).map(|_| ())
            })?;
        }
        if all || kind == 4 || kind == 8 {
            self.invoke_named(target, "RemovePersonalInformation", Put, &[AutoValue::Bool(true)])?;
        }
        if all || kind == 8 {
            let properties = list(target, "BuiltinDocumentProperties")?;
            for name in ABOUT {
                if let Ok(AutoValue::Object(property)) = self.invoke_named(&properties, "Item", Get, &[AutoValue::text(name)]) {
                    self.invoke_named(&property, "Value", Put, &[AutoValue::text("")])?;
                }
            }
            each(list(target, "CustomDocumentProperties")?, &|property| self.invoke_named(property, "Delete", Method, &[]).map(|_| ()))?;
        }
        if all || kind == 12 {
            each(list(target, "Worksheets")?, &|sheet| {
                each(object_of(self.invoke_named(sheet, "Scenarios", Method, &[])?)?, &|scenario| {
                    self.invoke_named(scenario, "Comment", Put, &[AutoValue::text("")]).map(|_| ())
                })
            })?;
        }
        if all || kind == 18 {
            each(list(target, "Names")?, &|name| self.invoke_named(name, "Comment", Put, &[AutoValue::text("")]).map(|_| ()))?;
        }
        Ok(AutoValue::Empty)
    }
}
