//! The box of a note as a shape (dc-3zb90): `Comment.Shape`, its fill, text frame, characters and font. Its place and size
//! are the note's own ([`calc_doc_model::NoteFrame`]), its font is that of the note's text, and each change is one of the
//! note. The classes serve the shapes of a sheet as well, whose members these come before.
use super::chart_elements::{color_text, palette_color};
use super::chart_format::{bgr, palette_index};
use super::chart_parts::one;
use super::range_rules::is_note;
use super::report::{report, text_arg};
use super::report_draw::number;
use super::*;
use crate::ReviewNote;
use crate::review::{NOTE_POINTS, fit_note, note_frame, note_rectangle, place_note};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{NoteStyle, NoteStylePatch};
use calc_object_model::{NotePart, ReportItem};

const NOTES: &str = "dc-3zb90";
/// The fill of a new note.
const NEW_FILL: &str = "FFFFE1";
const NEW_FONT: &str = "Tahoma";

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

fn on(value: &AutoValue) -> Result<bool, AutoError> {
    match value {
        AutoValue::Bool(on) => Ok(*on),
        other => Ok(number(other)? != 0.),
    }
}

/// `msoTrue` or `msoFalse`.
fn tri(on: bool) -> AutoValue {
    AutoValue::I4(if on { -1 } else { 0 })
}

/// The part of a text that `Characters` with those numbers stands for, in UTF-16 units.
fn span(note: &ReviewNote, from: u32, count: u32) -> (u32, u32) {
    let length = note.text.encode_utf16().count() as u32;
    let from = from.min(length);
    (from, from.saturating_add(count).min(length))
}

/// What the characters have in common; `None` where they differ.
fn common<T: PartialEq>(note: &ReviewNote, (from, to): (u32, u32), read: impl Fn(&NoteStyle) -> T) -> Option<T> {
    let mut at = 0;
    let mut held = None;
    for (text, style) in calc_doc_model::note_segments(note) {
        let next = at + text.encode_utf16().count() as u32;
        if at < to && next > from {
            let value = read(&style);
            if held.as_ref().is_some_and(|held| *held != value) {
                return None;
            }
            held = Some(value);
        }
        at = next;
    }
    held.or_else(|| Some(read(&note.style_at(from.saturating_sub(1)))))
}

/// The cells of a sheet's notes in the order of `Shapes`: that in which they were made.
pub(super) fn boxes(host: &crate::HostState, sheet: SheetId) -> Vec<CellKey> {
    host.model().definitions().review_notes(sheet).iter().filter(|note| is_note(note)).map(|note| note.at).collect()
}

impl WorkbookAutomation {
    /// The members of the box of a note and of its parts. Who they belong to is answered with that of other objects.
    pub(super) fn note_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item: ReportItem::Note(cell, part), .. } = &target.key else { return None };
        let member = call.member.name.as_str();
        if matches!(member, "Application" | "Creator" | "Parent") {
            return None;
        }
        Some(match part {
            NotePart::Box => self.note_box(target, call, *cell),
            NotePart::Fill | NotePart::Colour => self.note_fill(target, call, *cell),
            NotePart::Line | NotePart::LineColour | NotePart::Shadow => self.note_line(target, call, *cell),
            NotePart::Frame => self.note_text_frame(target, call, *cell),
            NotePart::Characters(from, count) => self.note_characters(target, call, *cell, *from, *count),
            NotePart::Font(from, count) => self.note_font(target, call, *cell, *from, *count),
        })
    }

    fn note_part(&self, target: &ObjectRef, call: &Call<'_>, class: &str, cell: CellKey, part: NotePart) -> Reply {
        no_args(call)?;
        self.note_read(target, cell, |_, _| Ok(()))?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, class, ReportItem::Note(cell, part)))
    }

    fn note_read<T>(&self, target: &ObjectRef, cell: CellKey, read: impl Fn(&crate::HostState, &ReviewNote) -> Result<T, AutoError>) -> Result<T, AutoError> {
        self.read_host(target, |session, sheet, _| {
            let host = session.host();
            let note = host.model().definitions().review_notes(sheet).iter().find(|note| note.at == cell && is_note(note));
            read(host, note.ok_or_else(|| AutoError::excel(424, "Object required"))?)
        })
    }

    /// The comment the box belongs to.
    fn note_comment(&self, target: &ObjectRef, cell: CellKey) -> Result<ObjectRef, AutoError> {
        match self.with_target(target, |access, _| self.comment_at(access, cell))? {
            AutoValue::Object(comment) => Ok(comment),
            _ => Err(refused()),
        }
    }

    fn change_note(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        cell: CellKey,
        change: impl Fn(&crate::HostState, &mut ReviewNote) -> Result<(), AutoError>,
    ) -> Reply {
        self.change_comment(&self.note_comment(target, cell)?, call, change)
    }

    fn note_box(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey) -> Reply {
        let (member, kind) = (call.member.name.as_str(), call.member.invoke);
        let side = ["Left", "Top", "Width", "Height"].iter().position(|name| *name == member);
        match (member, kind) {
            ("Fill", Get) => self.note_part(target, call, "FillFormat", cell, NotePart::Fill),
            ("Line", Get) => self.note_part(target, call, "LineFormat", cell, NotePart::Line),
            ("Shadow", Get) => self.note_part(target, call, "ShadowFormat", cell, NotePart::Shadow),
            // xlFreeFloating.
            ("Placement", Get) => self.note_fact(target, call, cell, AutoValue::I4(3)),
            ("Locked", Get) => {
                no_args(call)?;
                self.note_read(target, cell, |_, note| Ok(AutoValue::Bool(note_frame(note).locked)))
            }
            ("Locked", Put) => {
                let locked = on(one(call)?)?;
                self.change_note(target, call, cell, |_, note| {
                    note.frame = Some(calc_doc_model::NoteFrame { locked, ..note_frame(note) });
                    Ok(())
                })
            }
            ("OnAction" | "AlternativeText" | "Title", Get) => self.note_fact(target, call, cell, AutoValue::text("")),
            ("Connector" | "HorizontalFlip" | "VerticalFlip", Get) => self.note_fact(target, call, cell, tri(false)),
            ("TextFrame", Get) => self.note_part(target, call, "TextFrame", cell, NotePart::Frame),
            ("Left" | "Top" | "Width" | "Height", Get) => {
                no_args(call)?;
                self.note_read(target, cell, |host, note| Ok(AutoValue::R4(note_rectangle(host, note)[side.unwrap_or(0)] as f32)))
            }
            ("Left" | "Top" | "Width" | "Height", Put) => {
                let points = number(one(call)?)?;
                let side = side.unwrap_or(0);
                if side > 1 && points < 0. {
                    return Err(out_of_range());
                }
                self.move_note(target, call, cell, |place| place[side] = points)
            }
            ("IncrementLeft" | "IncrementTop", Method) => {
                let by = number(one(call)?)?;
                self.move_note(target, call, cell, |place| place[usize::from(member == "IncrementTop")] += by)
            }
            ("ScaleWidth" | "ScaleHeight", Method) => {
                if !(2..=3).contains(&call.args.len()) {
                    return Err(geometry::bad_count());
                }
                let by = number(call.arg(0))?;
                // Only a picture has an original size.
                if on(call.arg(1))? {
                    return Err(out_of_range());
                }
                let from = if call.arg(2).is_missing() { 0 } else { geometry::integer(call.arg(2))? };
                let across = usize::from(member == "ScaleHeight");
                if by < 0. || !(0..=2).contains(&from) {
                    return Err(out_of_range());
                }
                self.move_note(target, call, cell, |place| {
                    let grown = place[2 + across] * (by - 1.);
                    place[across] -= grown * from_part(from);
                    place[2 + across] += grown;
                })
            }
            ("Visible", Get) => {
                no_args(call)?;
                self.note_read(target, cell, |_, note| Ok(tri(note.shown)))
            }
            ("Visible", Put) => {
                let shown = on(one(call)?)?;
                self.change_note(target, call, cell, |_, note| {
                    note.shown = shown;
                    Ok(())
                })
            }
            // msoComment, msoShapeRectangle.
            ("Type", Get) => self.note_fact(target, call, cell, AutoValue::I4(4)),
            ("AutoShapeType", Get) => self.note_fact(target, call, cell, AutoValue::I4(1)),
            ("AutoShapeType", Put) if geometry::integer(one(call)?)? == 1 => self.note_read(target, cell, |_, _| Ok(AutoValue::Empty)),
            // The file names no box of a note; this counts them in the order they were made.
            ("Name", Get) => {
                no_args(call)?;
                let place = self.read_host(target, |session, sheet, _| Ok(boxes(session.host(), sheet).iter().position(|at| *at == cell)))?;
                Ok(AutoValue::text(&format!("Comment {}", place.ok_or_else(refused)? + 1)))
            }
            ("ZOrderPosition", Get) => {
                no_args(call)?;
                let place = self.read_host(target, |session, sheet, _| {
                    let at = boxes(session.host(), sheet).iter().position(|at| *at == cell);
                    Ok(at.map(|at| at + session.host().drawing_order(sheet).len()))
                })?;
                Ok(AutoValue::I4(place.ok_or_else(refused)? as i32 + 1))
            }
            ("Rotation", Get) => self.note_fact(target, call, cell, AutoValue::R4(0.)),
            ("LockAspectRatio" | "HasChart" | "Child", Get) => self.note_fact(target, call, cell, tri(false)),
            ("LockAspectRatio", Put) if !on(one(call)?)? => self.note_read(target, cell, |_, _| Ok(AutoValue::Empty)),
            ("TopLeftCell" | "BottomRightCell", Get) => {
                no_args(call)?;
                let [left, dx, top, dy, right, dx2, bottom, dy2] = self.note_read(target, cell, |_, note| Ok(note_frame(note).anchor(note.at)))?;
                let _ = (dx, dy);
                // An edge on a cell's border belongs to the cell the box covers.
                let (row, column) = if member == "TopLeftCell" { (top, left) } else {
                    (bottom - u32::from(dy2 == 0 && bottom > top), right - u32::from(dx2 == 0 && right > left))
                };
                let at = CellKey::new(cell.sheet(), row + 1, column + 1).map_err(|_| refused())?;
                self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::area(GridArea::cell(at)), RangeAxis::Cells))
            }
            ("Delete", Method) => {
                no_args(call)?;
                self.invoke_named(&self.note_comment(target, cell)?, "Delete", Method, &[])
            }
            _ => Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
        }
    }

    fn note_fact(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey, value: AutoValue) -> Reply {
        no_args(call)?;
        self.note_read(target, cell, |_, _| Ok(value.clone()))
    }

    fn move_note(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey, change: impl Fn(&mut [f64; 4])) -> Reply {
        self.change_note(target, call, cell, |host, note| {
            let mut place = note_rectangle(host, note);
            change(&mut place);
            let held = note_rectangle(host, note);
            // A box that is given a size keeps it.
            if (held[2], held[3]) != (place[2], place[3]) {
                note.frame = Some(calc_doc_model::NoteFrame { auto_size: false, ..note_frame(note) });
            }
            place_note(host, note, place);
            Ok(())
        })
    }

    /// The line round the box and its shadow, as those of a new note are: black, 0.75 points wide, no shadow to speak of.
    fn note_line(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey) -> Reply {
        let class = super::ownership::class_name(target);
        match (class, call.member.name.as_str(), call.member.invoke) {
            ("LineFormat", "ForeColor", Get) => self.note_part(target, call, "ColorFormat", cell, NotePart::LineColour),
            ("LineFormat", "Visible", Get) => self.note_fact(target, call, cell, tri(true)),
            ("LineFormat", "Weight", Get) => self.note_fact(target, call, cell, AutoValue::R4(0.75)),
            ("ColorFormat", "RGB" | "_Default", Get) => self.note_fact(target, call, cell, AutoValue::I4(0)),
            ("ShadowFormat", "Visible", Get) => self.note_fact(target, call, cell, tri(false)),
            _ => Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
        }
    }

    fn note_fill(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey) -> Reply {
        let class = super::ownership::class_name(target);
        let put = |fill: String| {
            self.change_note(target, call, cell, |_, note| {
                let mut frame = note_frame(note);
                frame.fill = Some(fill.clone());
                note.frame = Some(frame);
                Ok(())
            })
        };
        let fill = || self.note_read(target, cell, |_, note| Ok(note_frame(note).fill.unwrap_or_else(|| NEW_FILL.to_owned())));
        // The colour stays while the fill is off, but the note doesn't say which it was.
        let colour = || fill().map(|fill| if fill == "none" { NEW_FILL.to_owned() } else { fill });
        match (class, call.member.name.as_str(), call.member.invoke) {
            ("FillFormat", "ForeColor", Get) => self.note_part(target, call, "ColorFormat", cell, NotePart::Colour),
            ("FillFormat", "Visible", Get) => {
                no_args(call)?;
                Ok(tri(fill()? != "none"))
            }
            ("FillFormat", "Visible", Put) => {
                let shown = on(one(call)?)?;
                if shown == (fill()? != "none") { Ok(AutoValue::Empty) } else { put(if shown { NEW_FILL.to_owned() } else { "none".to_owned() }) }
            }
            ("FillFormat", "Solid", Method) => {
                no_args(call)?;
                put(colour()?)
            }
            ("FillFormat", "Transparency", Get) => self.note_fact(target, call, cell, AutoValue::R4(0.)),
            ("FillFormat", "Transparency", Put) if number(one(call)?)? == 0. => Ok(AutoValue::Empty),
            ("ColorFormat", "RGB" | "_Default", Get) => {
                no_args(call)?;
                Ok(AutoValue::I4(bgr(&colour()?).ok_or_else(refused)?))
            }
            ("ColorFormat", "RGB" | "_Default", Put) => put(color_text(one(call)?)?),
            // A new note has the color of the system for notes.
            ("ColorFormat", "SchemeColor", Get) => {
                no_args(call)?;
                let hex = colour()?;
                Ok(AutoValue::I4(if hex == NEW_FILL { 80 } else { palette_index(&hex)? + 7 }))
            }
            ("ColorFormat", "Type", Get) => {
                no_args(call)?;
                Ok(AutoValue::I4(if colour()? == NEW_FILL { 2 } else { 1 }))
            }
            ("ColorFormat", "SchemeColor", Put) => {
                let at = u32::try_from(geometry::integer(one(call)?)?).ok().filter(|at| (0..=81).contains(at)).ok_or_else(out_of_range)?;
                let hex = match at {
                    // The colours of the system: the text and background of a window and of a note.
                    64 | 81 => Some("000000".to_owned()),
                    65 => Some("FFFFFF".to_owned()),
                    80 => Some(NEW_FILL.to_owned()),
                    _ => self.read_host(target, |session, _, _| Ok(session.host().indexed_color(at)))?,
                };
                let hex = hex.and_then(|hex| hex.get(hex.len().checked_sub(6)?..).map(str::to_ascii_uppercase)).ok_or_else(out_of_range)?;
                put(hex)
            }
            _ => Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
        }
    }

    fn note_text_frame(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey) -> Reply {
        match (call.member.name.as_str(), call.member.invoke) {
            ("AutoSize", Get) => {
                no_args(call)?;
                self.note_read(target, cell, |_, note| Ok(AutoValue::Bool(note_frame(note).auto_size)))
            }
            ("AutoSize", Put) => {
                let fits = on(one(call)?)?;
                self.change_note(target, call, cell, |host, note| {
                    let mut frame = note_frame(note);
                    frame.auto_size = fits;
                    note.frame = Some(frame);
                    if fits {
                        fit_note(host, note);
                    }
                    Ok(())
                })
            }
            ("HorizontalAlignment", Get) => self.note_fact(target, call, cell, AutoValue::I4(-4131)),
            ("VerticalAlignment", Get) => self.note_fact(target, call, cell, AutoValue::I4(-4160)),
            ("MarginLeft" | "MarginRight", Get) => self.note_fact(target, call, cell, AutoValue::R4(7.2)),
            ("MarginTop" | "MarginBottom", Get) => self.note_fact(target, call, cell, AutoValue::R4(3.6)),
            ("Orientation", Get) => self.note_fact(target, call, cell, AutoValue::I4(1)),
            ("Characters", Method) => {
                if call.args.len() > 2 {
                    return Err(geometry::bad_count());
                }
                let number = |value: &AutoValue, left_out: u32| match value {
                    AutoValue::Missing | AutoValue::Empty => Ok(left_out),
                    value => Ok::<_, AutoError>(u32::try_from(geometry::integer(value)?.max(0)).unwrap_or(u32::MAX)),
                };
                let from = number(call.arg(0), 1)?.max(1) - 1;
                let count = number(call.arg(1), u32::MAX)?;
                self.note_read(target, cell, |_, _| Ok(()))?;
                let (workbook, sheet, _) = Self::report_key(target)?;
                Ok(report(workbook, sheet, "Characters", ReportItem::Note(cell, NotePart::Characters(from, count))))
            }
            _ => Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
        }
    }

    fn note_characters(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey, from: u32, count: u32) -> Reply {
        let part = |note: &ReviewNote| {
            let units: Vec<u16> = note.text.encode_utf16().collect();
            let (from, to) = span(note, from, count);
            (units[..from as usize].to_vec(), units[from as usize..to as usize].to_vec(), units[to as usize..].to_vec())
        };
        let put = |text: String| {
            self.change_note(target, call, cell, |_, note| {
                let (before, _, after) = part(note);
                note.replace_text(format!("{}{text}{}", String::from_utf16_lossy(&before), String::from_utf16_lossy(&after)));
                Ok(())
            })
        };
        match (call.member.name.as_str(), call.member.invoke) {
            ("Font", Get) => self.note_part(target, call, "Font", cell, NotePart::Font(from, count)),
            ("Text" | "Caption", Get) => {
                no_args(call)?;
                self.note_read(target, cell, |_, note| Ok(AutoValue::text(&String::from_utf16_lossy(&part(note).1))))
            }
            ("Text" | "Caption", Put) | ("Insert", Method) => put(text_arg(one(call)?)?),
            ("Delete", Method) => {
                no_args(call)?;
                put(String::new())
            }
            ("Count", Get) => {
                no_args(call)?;
                self.note_read(target, cell, |_, note| Ok(AutoValue::I4(part(note).1.len() as i32)))
            }
            _ => Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
        }
    }

    fn note_font(&self, target: &ObjectRef, call: &Call<'_>, cell: CellKey, from: u32, count: u32) -> Reply {
        let member = call.member.name.as_str();
        if call.member.invoke == Get {
            no_args(call)?;
            return self.note_read(target, cell, |_, note| {
                let at = span(note, from, count);
                let flag = |read: fn(&NoteStyle) -> bool| common(note, at, read).map_or(AutoValue::Null, AutoValue::Bool);
                let colour = || common(note, at, |style| {
                    let hex = style.color.as_deref().unwrap_or("000000").trim_start_matches('#');
                    hex.get(hex.len().saturating_sub(6)..).unwrap_or("000000").to_ascii_uppercase()
                });
                Ok(match member {
                    "Bold" => flag(|style| style.bold),
                    "Italic" => flag(|style| style.italic),
                    "Strikethrough" => flag(|style| style.strike),
                    "Underline" => common(note, at, |style| style.underline).map_or(AutoValue::Null, |on| AutoValue::I4(if on { 2 } else { -4142 })),
                    "Size" => common(note, at, |style| style.size.as_deref().and_then(|size| size.parse::<f64>().ok()).unwrap_or(NOTE_POINTS))
                        .map_or(AutoValue::Null, AutoValue::R8),
                    "Name" => common(note, at, |style| style.font.clone().unwrap_or_else(|| NEW_FONT.to_owned()))
                        .map_or(AutoValue::Null, |name| AutoValue::text(&name)),
                    "FontStyle" => common(note, at, |style| (style.bold, style.italic)).map_or(AutoValue::Null, |style| AutoValue::text(match style {
                        (true, true) => "Bold Italic",
                        (true, false) => "Bold",
                        (false, true) => "Italic",
                        _ => "Regular",
                    })),
                    "Color" => match colour() {
                        Some(hex) => AutoValue::R8(f64::from(bgr(&hex).ok_or_else(refused)?)),
                        None => AutoValue::Null,
                    },
                    // The color of the text of a tip, which no style states.
                    "ColorIndex" if common(note, at, |style| style.color.is_none()) == Some(true) => AutoValue::I4(74),
                    "ColorIndex" => match colour() {
                        Some(hex) => AutoValue::I4(palette_index(&hex)?),
                        None => AutoValue::Null,
                    },
                    _ => return Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
                })
            });
        }
        let value = one(call)?;
        let mut patch = NoteStylePatch::default();
        match member {
            "Bold" => patch.bold = Some(on(value)?),
            "Italic" => patch.italic = Some(on(value)?),
            "Strikethrough" => patch.strike = Some(on(value)?),
            "Underline" => patch.underline = Some(!matches!(value, AutoValue::Bool(false)) && !matches!(geometry::integer(value), Ok(0 | -4142))),
            "Size" => {
                let points = number(value)?;
                if !(1. ..=409.).contains(&points) {
                    return Err(refused());
                }
                patch.size = Some(((points * 2.).round() / 2.).to_string());
            }
            "Name" => patch.font = Some(text_arg(value)?).filter(|name| !name.is_empty()),
            "FontStyle" => {
                let style = text_arg(value)?.to_ascii_lowercase();
                (patch.bold, patch.italic) = (Some(style.contains("bold")), Some(style.contains("italic")));
            }
            "Color" => patch.color = Some(color_text(value)?),
            "ColorIndex" => patch.color = Some(match geometry::integer(value)? {
                -4105 | 0 => "000000".to_owned(),
                index => palette_color(index).ok_or_else(refused)?,
            }),
            _ => return Err(AutoError::not_modelled(format!("{} of a note", call.label()), NOTES)),
        }
        self.change_note(target, call, cell, |_, note| {
            let (from, to) = span(note, from, count);
            // Of no characters there is nothing to change.
            if from < to {
                note.format(from, to, &patch).map_err(|_| refused())?;
            }
            Ok(())
        })
    }
}

/// How much of what a box grows by goes to its left or top: none, half or all (`msoScaleFromTopLeft`, `Middle`,
/// `BottomRight`).
fn from_part(from: i64) -> f64 {
    from as f64 / 2.
}
