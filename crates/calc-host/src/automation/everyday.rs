//! Small members that recorded macros and add-ins use every day and that need no part of the model of their own (dc-3zb90).
use super::chart_parts::one;
use super::report_draw::number;
use super::*;
use InvokeKind::{Get, Method, Put};

/// The row headings and the column headings of a new window, and what stands above them, in pixels at 96 dpi.
pub(super) const HEADINGS: (f64, f64) = (26.0, 20.0);

impl WorkbookAutomation {
    pub(super) fn register_everyday(handlers: &mut Handlers<Self>) {
        // Tracer arrows are not drawn here, so there are none to clear.
        handlers.on("Worksheet", "ClearArrows", Method, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::Empty))
        });
        // The circles are the window's: it draws them round the worksheet it shows.
        for member in ["CircleInvalid", "ClearCircles"] {
            handlers.on("Worksheet", member, Method, |m, t, c| {
                no_args(c)?;
                let circles = c.member.name == "CircleInvalid";
                let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
                let mut shown = false;
                m.with_target(t, |_, meta| {
                    shown = m.book_active(meta).is_some_and(|at| at.sheet() == sheet);
                    Ok(AutoValue::Empty)
                })?;
                if shown {
                    m.runtime().send_command(if circles { "DataValidationCircleInvalid" } else { "DataValidationClearValidationCircles" });
                } else if circles {
                    return Err(AutoError::not_modelled("Worksheet.CircleInvalid on a worksheet that is not shown", "dc-3zb90"));
                }
                Ok(AutoValue::Empty)
            });
        }
        // A point of the sheet on the screen, as the window stands for this program: scrolled to its first cell shown.
        for member in ["PointsToScreenPixelsX", "PointsToScreenPixelsY"] {
            handlers.on("Window", member, Method, |m, t, c| {
                let points = number(one(c)?)?;
                let across = c.member.name.ends_with('X');
                let read = |name: &str| m.invoke_named(t, name, Get, &[]).and_then(|value| number(&value));
                let (corner, first, headings) = if across { ("Left", "ScrollColumn", HEADINGS.0) } else { ("Top", "ScrollRow", HEADINGS.1) };
                let (from, start) = (read(corner)?, read(first)? as u32);
                let AutoValue::Object(sheet) = m.invoke_named(t, "ActiveSheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
                let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(geometry::type_mismatch()) };
                let mut hidden = 0.0;
                m.with_target(&sheet, |access, _| {
                    let corner = Self::session_of(access, c)?.host().cell_corner(id, if across { 1 } else { start }, if across { start } else { 1 });
                    hidden = if across { corner.0 } else { corner.1 };
                    Ok(AutoValue::Empty)
                })?;
                // The points count as pixels, at every zoom (Excel 16.0.20729).
                Ok(AutoValue::I4((from / 0.75 + headings + points - hidden / 0.75).round() as i32))
            });
        }
        // Brings a rectangle, in pixels at 100 % whatever the documentation says (Excel 16.0.20729), to the top left of the window, or to its bottom right with Start:=False.
        handlers.on("Window", "ScrollIntoView", Method, |m, t, c| {
            if !(4..=5).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let [left, top] = [number(c.arg(0))?, number(c.arg(1))?];
            let [_, _] = [number(c.arg(2))?, number(c.arg(3))?];
            if matches!(c.arg(4), AutoValue::Bool(false)) {
                return Err(AutoError::not_modelled("Window.ScrollIntoView with Start:=False", "dc-3zb90"));
            }
            let AutoValue::Object(sheet) = m.invoke_named(t, "ActiveSheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(geometry::type_mismatch()) };
            let mut to = (1, 1);
            m.with_target(&sheet, |access, _| {
                let point = Self::session_of(access, c)?.host().point_at(id, left.max(0.0) * 0.75, top.max(0.0) * 0.75);
                to = (point.row as i32 + 1, point.column as i32 + 1);
                Ok(AutoValue::Empty)
            })?;
            m.invoke_named(t, "ScrollRow", InvokeKind::Put, &[AutoValue::I4(to.0)])?;
            m.invoke_named(t, "ScrollColumn", InvokeKind::Put, &[AutoValue::I4(to.1)])
        });
        // The visible names with what they stand for, in two columns from the first cell on.
        handlers.on("Range", "ListNames", Method, |m, t, c| {
            no_args(c)?;
            let object = |of: &ObjectRef, member: &str, kind, args: &[AutoValue]| match m.invoke_named(of, member, kind, args)? {
                AutoValue::Object(object) => Ok(object),
                _ => Err(busy()),
            };
            let sheet = object(t, "Worksheet", Get, &[])?;
            let names = object(&object(&sheet, "Parent", Get, &[])?, "Names", Get, &[])?;
            let count = geometry::integer(&m.invoke_named(&names, "Count", Get, &[])?)? as i32;
            let here = m.invoke_named(&sheet, "Name", Get, &[])?.as_text().unwrap_or_default();
            let mut rows = Vec::new();
            for at in 1..=count {
                let name = object(&names, "Item", Method, &[AutoValue::I4(at)])?;
                if matches!(m.invoke_named(&name, "Visible", Get, &[])?, AutoValue::Bool(true)) {
                    let text = |member: &str| Ok::<_, AutoError>(m.invoke_named(&name, member, Get, &[])?.as_text().unwrap_or_default());
                    let (name, refers) = (text("Name")?, text("RefersTo")?);
                    // Those of this sheet stand without it, and those of the others not at all.
                    match name.rsplit_once('!') {
                        None => rows.push((name, refers)),
                        Some((of, own)) if of.trim_matches('\'').replace("''", "'").eq_ignore_ascii_case(&here) => rows.push((own.to_owned(), refers)),
                        Some(_) => {}
                    }
                }
            }
            rows.sort_by_key(|(name, _)| name.to_lowercase());
            // Both are texts, also what begins with "=", and no cell gets an apostrophe (Excel 16.0.20729).
            let first = object(t, "Item", Get, &[AutoValue::I4(1), AutoValue::I4(1)])?;
            let AutoValue::Object(room) = m.invoke_named(&first, "Resize", Get, &[AutoValue::I4(rows.len().max(1) as i32), AutoValue::I4(2)])? else { return Err(busy()) };
            m.edit_range(&room, c, |model, session, range| {
                model.guard_locked(session, range)?;
                let from = range.areas()[0].first();
                let mut edits = Vec::new();
                for (at, (name, refers)) in rows.iter().enumerate() {
                    for (column, words) in [name, refers].into_iter().enumerate() {
                        let at = calc_value::CellKey::new(from.sheet(), from.row() + at as u32, from.column() + column as u32).map_err(|_| busy())?;
                        let text = calc_doc_model::CellText::new(calc_value::ExcelText::from_utf16_code_units(words.encode_utf16().collect())).ok_or_else(busy)?;
                        edits.push(crate::CellEdit::Set { at, input: calc_doc_model::CellInput::Text(text) });
                    }
                }
                Ok(edits)
            })?;
            Ok(AutoValue::Bool(true))
        });
        // Kept for the file; the grid draws every sheet from the left.
        handlers.on("Worksheet", "DisplayRightToLeft", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |access, _| {
                let view = Self::session_of(access, c)?.host().sheet_view(sheet).unwrap_or_default();
                Ok(AutoValue::Bool(view.right_to_left == Some(true)))
            })
        });
        handlers.on("Worksheet", "DisplayRightToLeft", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            let ObjectKey::Worksheet { sheet, .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |access, _| {
                Self::session_of(access, c)?.host().overrides().borrow_mut().entry(sheet).or_default().right_to_left = Some(on);
                Ok(AutoValue::Empty)
            })
        });
        // The one text of the cells that join this one above and below that begins so.
        handlers.on("Range", "AutoComplete", Method, |m, t, c| {
            let begin = super::report::text_arg(one(c)?)?.to_lowercase();
            let mut found: Option<String> = None;
            for step in [-1, 1] {
                for away in 1..=10_000 {
                    let Ok(AutoValue::Object(cell)) = m.invoke_named(t, "Offset", Get, &[AutoValue::I4(step * away), AutoValue::I4(0)]) else { break };
                    match m.invoke_named(&cell, "Value2", Get, &[])? {
                        AutoValue::Empty => break,
                        value @ AutoValue::Text(_) => {
                            let text = value.as_text().unwrap_or_default();
                            if !text.to_lowercase().starts_with(&begin) {
                                continue;
                            }
                            if found.as_ref().is_some_and(|found| found.to_lowercase() != text.to_lowercase()) {
                                return Ok(AutoValue::text(""));
                            }
                            found.get_or_insert(text);
                        }
                        _ => {}
                    }
                }
            }
            Ok(AutoValue::text(&found.unwrap_or_default()))
        });
        // The older way to say it: notes at the end of the sheet.
        handlers.on("PageSetup", "PrintNotes", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(geometry::integer(&m.invoke_named(t, "PrintComments", Get, &[])?)? != -4142))
        });
        handlers.on("PageSetup", "PrintNotes", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            m.invoke_named(t, "PrintComments", Put, &[AutoValue::I4(if on { 1 } else { -4142 })])?;
            Ok(AutoValue::Bool(true))
        });
        // How far the frozen part reaches, in points.
        for member in ["SplitHorizontal", "SplitVertical"] {
            handlers.on("Window", member, Get, |m, t, c| {
                no_args(c)?;
                let across = c.member.name == "SplitHorizontal";
                let AutoValue::Object(sheet) = m.invoke_named(t, "ActiveSheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
                let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(geometry::type_mismatch()) };
                let bands = number(&m.invoke_named(t, if across { "SplitColumn" } else { "SplitRow" }, Get, &[])?)? as u32;
                m.with_target(&sheet, |access, _| {
                    let corner = Self::session_of(access, c)?.host().cell_corner(id, if across { 1 } else { bands + 1 }, if across { bands + 1 } else { 1 });
                    Ok(AutoValue::R8(if across { corner.0 } else { corner.1 } + 0.0))
                })
            });
        }
    }
}
