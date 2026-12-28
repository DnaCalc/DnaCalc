//! Pictures and labels that macros put on a sheet (dc-3zb90): `Shapes.AddPicture`, `Worksheet.Pictures` with `Insert`,
//! and `Shapes.AddLabel`.
use super::report::{report, text_arg};
use super::report_draw::number;
use super::*;
use crate::{Points, ShapeChange, WorkbookCommand};
use InvokeKind::{Get, Method};
use calc_doc_model::ShapeKind;
use calc_object_model::ReportItem;

const PICTURES: &str = "dc-3zb90";

/// The side that Excel gives a picture asked for with none, in points: 1588 EMU.
const LEAST: f64 = 1588.0 / 12700.0;

fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

impl WorkbookAutomation {
    pub(super) fn register_pictures(handlers: &mut Handlers<Self>) {
        for member in ["AddPicture", "AddPicture2"] {
            handlers.on("Shapes", member, Method, |m, t, c| {
                // AddPicture2 also states how much to compress, which nothing here does.
                if c.args.len() != if c.member.name == "AddPicture" { 7 } else { 8 } {
                    return Err(geometry::bad_count());
                }
                let flag = |index| Ok::<_, AutoError>(geometry::integer(c.arg(index))? != 0);
                let (linked, saved) = (flag(1)?, flag(2)?);
                if !linked && !saved {
                    return Err(AutoError::excel(1004, "The specified value is out of range."));
                }
                let side = |index| number(c.arg(index));
                m.insert_picture(t, c, (side(3)?, side(4)?), (side(5)?, side(6)?), linked, "Shape")
            });
        }
        handlers.on("Shapes", "AddLabel", Method, Self::add_label);
        handlers.on("Worksheet", "Pictures", Method, |m, t, c| {
            let (workbook, sheet, _) = Self::report_key(t)?;
            m.read_host(t, |_, _, _| Ok(()))?;
            let pictures = report(workbook, sheet, "Pictures", ReportItem::Shapes);
            match (c.args.as_slice(), &pictures) {
                ([] | [AutoValue::Missing], _) => Ok(pictures),
                ([index], AutoValue::Object(pictures)) => m.invoke_named(pictures, "Item", Method, std::slice::from_ref(index)),
                _ => Err(geometry::bad_count()),
            }
        });
        handlers.on("Pictures", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, _| Ok(AutoValue::I4(Self::pictures_of(session, sheet).len() as i32)))
        });
        for (member, kind) in [("Item", Method), ("_Default", Method)] {
            if Descriptor::get().id("Pictures").is_some_and(|id| Descriptor::get().member(id, member, kind).is_some()) {
                handlers.on("Pictures", member, kind, Self::picture_item);
            }
        }
        // Excel puts it at the active cell, in the size the file has, linked to the file.
        handlers.on("Pictures", "Insert", Method, |m, t, c| {
            let corner = m.read_host(t, |session, sheet, _| {
                let at = session.selection().active.filter(|at| at.sheet() == sheet);
                Ok(at.map_or((0.0, 0.0), |at| session.host().cell_corner(sheet, at.row(), at.column())))
            })?;
            m.insert_picture(t, c, corner, (-1.0, -1.0), true, "Picture")
        });
        handlers.on("Pictures", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let pictures = m.read_host(t, |session, sheet, _| Ok(Self::pictures_of(session, sheet)))?;
            for (id, _) in pictures {
                m.shape_command(t, c, ShapeChange::Delete { id })?;
            }
            Ok(AutoValue::Bool(true))
        });
    }

    /// The pictures of the sheet from the back to the front, by number and name.
    fn pictures_of(session: &HostSession, sheet: SheetId) -> Vec<(u32, String)> {
        let shapes = session.host().model().definitions().shapes(sheet);
        shapes.iter().filter(|shape| shape.kind == ShapeKind::Picture).map(|shape| (shape.id, shape.name.clone())).collect()
    }

    fn picture_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [index] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        if let AutoValue::Array(names) = index {
            return self.several_objects(target, names);
        }
        let (workbook, sheet, _) = Self::report_key(target)?;
        let pictures = self.read_host(target, |session, sheet, _| Ok(Self::pictures_of(session, sheet)))?;
        let found = match index {
            AutoValue::Text(_) => {
                let name = text_arg(index)?;
                pictures.iter().find(|(_, held)| held.eq_ignore_ascii_case(&name))
            }
            _ => usize::try_from(geometry::integer(index)?).ok().and_then(|at| pictures.get(at.checked_sub(1)?)),
        };
        let (id, _) = found.ok_or_else(|| AutoError::excel(1004, "Unable to get the Pictures property of the Worksheet class"))?;
        Ok(report(workbook, sheet, "Picture", ReportItem::Shape(*id)))
    }

    /// The picture file that the first argument names: its path, bytes and what they say of the picture.
    pub(super) fn picture_file(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(String, Arc<[u8]>, crate::picture_size::PictureFacts), AutoError> {
        let path = text_arg(call.arg(0))?;
        self.read_host(target, |_, _, _| Ok(()))?;
        let bytes = self
            .read_file(&path)
            .ok_or_else(|| AutoError::not_modelled(format!("{} where the macro has no files", call.label()), PICTURES))?
            .map_err(|why| match why {
                // Excel's words for a file that is not there; a macro level that bars files says so itself.
                AutoError::Excel { ref description, .. } if !description.contains("macro level") => {
                    AutoError::excel(1004, "The specified file wasn't found.")
                }
                why => why,
            })?;
        let facts = crate::picture_size::picture_facts(&bytes)
            // Excel shows a placeholder for it.
            .ok_or_else(|| AutoError::not_modelled(format!("{} of a file that is no picture", call.label()), PICTURES))?;
        Ok((path, bytes.into(), facts))
    }

    /// The picture file that the first argument names, at `corner` in points. A size of -1 is the file's own.
    fn insert_picture(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        (left, top): (f64, f64),
        size: (f64, f64),
        linked: bool,
        interface: &str,
    ) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let (path, bytes, facts) = self.picture_file(target, call)?;
        let own = |stated: f64, side: fn((f64, f64)) -> f64| match stated {
            -1.0 => facts.size.map(side).ok_or_else(|| {
                AutoError::not_modelled(format!("{} in the own size of a file of type {}", call.label(), facts.content_type), PICTURES)
            }),
            0.0 => Ok(LEAST),
            stated => Ok(stated),
        };
        let (width, height) = (own(size.0, |size| size.0)?, own(size.1, |size| size.1)?);
        if [left, top].iter().any(|side| *side < 0.0) || width <= 0.0 || height <= 0.0 {
            return Err(out_of_range());
        }
        let link = linked.then(|| file_url(&self.full_path(&path)));
        let id = self.put_picture(target, call, (left, top), (width, height), facts.content_type, bytes, link, false)?;
        Ok(report(workbook, sheet, interface, ReportItem::Shape(id)))
    }

    /// Puts a picture on `sheet`, places and sizes in points. A pasted one has a number that is one less in its name. Its number in the drawing.
    pub(super) fn put_picture(
        &self, target: &ObjectRef, call: &Call<'_>, (left, top): (f64, f64), (width, height): (f64, f64), content_type: &str,
        bytes: Arc<[u8]>, link: Option<String>, pasted: bool,
    ) -> Result<u32, AutoError> {
        let (_, sheet, _) = Self::report_key(target)?;
        let mut id = None;
        self.command(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            let (own, new) = Self::next_shape(session, target)?;
            id = Some(own);
            Ok(WorkbookCommand::Shape {
                sheet,
                revision: session.host().revision().get(),
                change: Self::on_drawing(target, ShapeChange::AddPicture {
                    left: Points::new(left),
                    top: Points::new(top),
                    width: Points::new(width),
                    height: Points::new(height),
                    content_type: content_type.into(),
                    bytes: bytes.clone(),
                    description: None,
                    link: link.clone(),
                    name: Some(format!("Picture {}", if own == new && !pasted { new } else { new - 1 })),
                }),
            })
        })?;
        id.ok_or_else(busy)
    }

    /// `Shapes.AddLabel(Orientation, Left, Top, Width, Height)`: a text box without a fill or a line that fits its text.
    fn add_label(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let label = self.shapes_add_textbox(target, call)?;
        let AutoValue::Object(shape) = &label else { return Ok(label) };
        let id = Self::shape_id_of(shape)?;
        self.shape_command(shape, call, ShapeChange::Fill { id, fill: calc_doc_model::ShapeFill::None })?;
        self.shape_command(shape, call, ShapeChange::Line { id, line: calc_doc_model::ShapeLine { hidden: true, ..Default::default() } })?;
        // A label fits its text from the first change on; until then it has the size it was given (Excel 16.0.20729).
        let size = [self.invoke_named(shape, "Width", InvokeKind::Get, &[])?, self.invoke_named(shape, "Height", InvokeKind::Get, &[])?];
        self.change_body(shape, call, |_, body| {
            body.fit = calc_doc_model::ShapeFit::Shape;
            Ok(())
        })?;
        for (member, value) in ["Width", "Height"].into_iter().zip(size) {
            self.invoke_named(shape, member, InvokeKind::Put, &[value])?;
        }
        Ok(label)
    }
}

/// The address of `path` as Excel writes a link to a file.
fn file_url(path: &str) -> String {
    if path.contains("://") { path.to_owned() } else { format!("file:///{path}") }
}
