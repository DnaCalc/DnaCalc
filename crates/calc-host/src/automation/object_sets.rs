//! The older collections of drawing objects (dc-3zb90): `Worksheet.TextBoxes` and `Rectangles`, and what is set on every
//! object of a collection at once, such as `ActiveSheet.CheckBoxes.Value = xlOff`. Not compared with Excel yet.
use super::drawing_facts::COLLECTIONS;
use super::report::{report, text_arg};
use super::*;
use crate::ShapeChange;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::ShapeKind;
use calc_object_model::{Handler, ReportItem};

/// The collections of drawn shapes, with the class of one.
const DRAWN: [(&str, &str); 3] = [("TextBoxes", "TextBox"), ("Rectangles", "Rectangle"), ("Pictures", "Picture")];

/// What a collection passes on to each of its objects.
const SHARED: [&str; 24] = [
    "Visible", "Enabled", "Value", "_Default", "Caption", "Text", "OnAction", "Placement", "Locked", "PrintObject", "Left", "Top", "Width",
    "Height", "LinkedCell", "ListFillRange", "HorizontalAlignment", "VerticalAlignment", "Display3DShading", "MultiSelect", "DropDownLines",
    "ListIndex", "Formula", "AutoSize",
];

fn same(one: &AutoValue, other: &AutoValue) -> bool {
    format!("{one:?}") == format!("{other:?}")
}

impl WorkbookAutomation {
    pub(super) fn register_object_sets(handlers: &mut Handlers<Self>) {
        let descriptor = Descriptor::get();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            if descriptor.id(interface).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, kind).is_some()) {
                handlers.on(interface, member, kind, handler);
            }
        };
        // `Pictures` has its own members.
        for (collection, _) in &DRAWN[..2] {
            on("Worksheet", collection, Method, |m, t, c| {
                let (workbook, sheet, _) = Self::report_key(t)?;
                m.read_host(t, |_, _, _| Ok(()))?;
                let held = report(workbook, sheet, &c.member.name, ReportItem::Shapes);
                match (c.args.as_slice(), &held) {
                    ([] | [AutoValue::Missing], _) => Ok(held),
                    ([index], AutoValue::Object(set)) => m.invoke_named(set, "Item", Method, std::slice::from_ref(index)),
                    _ => Err(geometry::bad_count()),
                }
            });
            on(collection, "Count", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(m.drawn_of(t)?.len() as i32))
            });
            on(collection, "Item", Method, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let held = m.drawn_of(t)?;
                let found = match index {
                    AutoValue::Text(_) => {
                        let name = text_arg(index)?;
                        held.iter().find(|(_, own)| own.eq_ignore_ascii_case(&name))
                    }
                    _ => usize::try_from(geometry::integer(index)?).ok().and_then(|at| held.get(at.checked_sub(1)?)),
                };
                let (collection, class) = Self::drawn_set(t)?;
                let (id, _) = found.ok_or_else(|| AutoError::excel(1004, format!("Unable to get the {collection} property of the Worksheet class")))?;
                let (workbook, sheet, _) = Self::report_key(t)?;
                Ok(report(workbook, sheet, class, ReportItem::Shape(*id)))
            });
            on(collection, "Add", Method, |m, t, c| {
                if c.args.len() != 4 {
                    return Err(geometry::bad_count());
                }
                let (workbook, sheet, _) = Self::report_key(t)?;
                let AutoValue::Object(shapes) = report(workbook, sheet, "Shapes", ReportItem::Shapes) else { return Err(busy()) };
                let (collection, class) = Self::drawn_set(t)?;
                let (member, kind) = if collection == "TextBoxes" { ("AddTextbox", 1) } else { ("AddShape", 1) };
                let mut args = vec![AutoValue::I4(kind)];
                args.extend(c.args.iter().cloned());
                let AutoValue::Object(made) = m.invoke_named(&shapes, member, Method, &args)? else { return Err(busy()) };
                Ok(report(workbook, sheet, class, ReportItem::Shape(Self::shape_id_of(&made)?)))
            });
            on(collection, "Delete", Method, |m, t, c| {
                no_args(c)?;
                for (id, _) in m.drawn_of(t)? {
                    m.shape_command(t, c, ShapeChange::Delete { id })?;
                }
                Ok(AutoValue::Bool(true))
            });
        }
        for collection in DRAWN.into_iter().map(|(name, _)| name).chain(COLLECTIONS.into_iter().map(|(name, _)| name)) {
            for member in SHARED {
                on(collection, member, Get, Self::set_get);
                on(collection, member, Put, Self::set_put);
            }
        }
        // `Sheets(Array("a", "b")).Visible = False`. Several of them that differ have no shared answer yet.
        for collection in ["Sheets", "Worksheets"] {
            on(collection, "Visible", Get, |m, t, c| {
                no_args(c)?;
                let mut shared = None;
                for tab in m.tabs(t)? {
                    let own = m.invoke_named(&tab, "Visible", Get, &[])?;
                    if shared.as_ref().is_some_and(|held| !same(held, &own)) {
                        return Err(AutoError::not_modelled(format!("{} of sheets that differ", c.label()), "dc-3zb90"));
                    }
                    shared = Some(own);
                }
                shared.ok_or_else(busy)
            });
            on(collection, "Visible", Put, |m, t, c| {
                for tab in m.tabs(t)? {
                    m.invoke_named(&tab, "Visible", Put, &c.args)?;
                }
                Ok(AutoValue::Empty)
            });
        }
        // `DrawingObjects("Text Box 1")`: the object behind the shape. The collection itself has no class here yet.
        on("Worksheet", "DrawingObjects", Method, |m, t, c| {
            let index @ (AutoValue::Text(_) | AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R8(_)) = c.arg(0) else {
                return Err(AutoError::not_modelled("Worksheet.DrawingObjects without the number or name of one", "dc-3zb90"));
            };
            let (workbook, sheet, _) = Self::report_key(t)?;
            let AutoValue::Object(shapes) = report(workbook, sheet, "Shapes", ReportItem::Shapes) else { return Err(busy()) };
            let found = m.invoke_named(&shapes, "Item", Method, std::slice::from_ref(index));
            let Ok(AutoValue::Object(shape)) = found else {
                return Err(AutoError::excel(1004, "Unable to get the DrawingObjects property of the Worksheet class"));
            };
            m.invoke_named(&shape, "DrawingObject", Get, &[])
        });
    }

    /// What `member` of the shapes of a range is, for all of them at once.
    pub(super) fn part_of_shapes(&self, range: &ObjectRef, member: &str) -> Reply {
        let (workbook, sheet, item) = Self::report_key(range)?;
        let (shapes, mut path) = match item {
            ReportItem::ShapeRange(shapes) => (shapes, Vec::new()),
            ReportItem::ShapeRangePart(shapes, path) => (shapes, path),
            _ => return Err(busy()),
        };
        path.push(member.to_owned());
        let first = self.reach(workbook, sheet, shapes.first().ok_or_else(busy)?, &path)?;
        let key = ObjectKey::Report { workbook, sheet, item: ReportItem::ShapeRangePart(shapes, path) };
        Ok(AutoValue::Object(ObjectRef { key, ..first }))
    }

    /// The object that the members of `path` lead to from one shape.
    fn reach(&self, workbook: u64, sheet: SheetId, shape: &ReportItem, path: &[String]) -> Result<ObjectRef, AutoError> {
        let AutoValue::Object(mut at) = report(workbook, sheet, "Shape", shape.clone()) else { return Err(busy()) };
        for member in path {
            let AutoValue::Object(next) = self.invoke_named(&at, member, Get, &[])? else { return Err(busy()) };
            at = next;
        }
        Ok(at)
    }

    /// A call on what several shapes have in common: it goes to each of them. `None` for every other object.
    pub(super) fn shapes_part_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { workbook, sheet, item: ReportItem::ShapeRangePart(shapes, path) } = &target.key else { return None };
        Some(self.shapes_part_reply(call, (*workbook, *sheet), shapes, path, target))
    }

    fn shapes_part_reply(
        &self, call: &Call<'_>, (workbook, sheet): (u64, SheetId), shapes: &[ReportItem], path: &[String], target: &ObjectRef,
    ) -> Reply {
        let (member, kind) = (call.member.name.as_str(), call.member.invoke);
        let mut shared: Option<AutoValue> = None;
        for shape in shapes {
            let object = self.reach(workbook, sheet, shape, path)?;
            let own = self.invoke_named(&object, member, kind, &call.args)?;
            if kind != Get || matches!(member, "Application" | "Creator") {
                if kind == Get {
                    return Ok(own);
                }
                shared = Some(AutoValue::Empty);
                continue;
            }
            match (&own, &shared) {
                (AutoValue::Object(_), _) if member == "Parent" => {
                    let (whole, interface) = match path {
                        [] | [_] => (ReportItem::ShapeRange(shapes.to_vec()), "ShapeRange"),
                        _ => return Err(AutoError::not_modelled(format!("{} of several shapes", call.label()), "dc-3zb90")),
                    };
                    return Ok(report(workbook, sheet, interface, whole));
                }
                (AutoValue::Object(_), _) if call.args.is_empty() => return self.part_of_shapes(target, member),
                (AutoValue::Object(_), _) => return Err(AutoError::not_modelled(format!("{} of several shapes", call.label()), "dc-3zb90")),
                (own, Some(held)) if !same(held, own) => {
                    return Err(AutoError::not_modelled(format!("{} of shapes that differ", call.label()), "dc-3zb90"));
                }
                _ => shared = Some(own),
            }
        }
        shared.ok_or_else(busy)
    }

    /// The collection of drawn shapes that `target` is, and the class of one of them.
    fn drawn_set(target: &ObjectRef) -> Result<(&'static str, &'static str), AutoError> {
        DRAWN.into_iter().find(|(name, _)| Descriptor::get().id(name) == Some(target.interface)).ok_or_else(geometry::type_mismatch)
    }

    /// The shapes of a collection from the back to the front, by number and name.
    fn drawn_of(&self, target: &ObjectRef) -> Result<Vec<(u32, String)>, AutoError> {
        let (collection, _) = Self::drawn_set(target)?;
        self.read_host(target, |session, sheet, _| {
            let shapes = session.host().model().definitions().shapes(sheet);
            Ok(shapes.iter().filter(|shape| match collection {
                "TextBoxes" => shape.kind == ShapeKind::TextBox,
                "Pictures" => shape.kind == ShapeKind::Picture,
                _ => shape.kind == ShapeKind::Shape && matches!(shape.geometry.as_deref(), Some("rect" | "roundRect")),
            }).map(|shape| (shape.id, shape.name.clone())).collect())
        })
    }

    /// The objects of a collection of controls or shapes.
    fn set_objects(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        let count = geometry::integer(&self.invoke_named(target, "Count", Get, &[])?)? as i32;
        (1..=count).map(|at| match self.invoke_named(target, "Item", Method, &[AutoValue::I4(at)])? {
            AutoValue::Object(object) => Ok(object),
            _ => Err(busy()),
        }).collect()
    }

    /// The value that every object of the collection has, or Null.
    fn set_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let member = call.member.name.as_str();
        let mut shared = None;
        for object in self.set_objects(target)? {
            let own = self.invoke_named(&object, member, Get, &call.args)?;
            if shared.as_ref().is_some_and(|held| !same(held, &own)) {
                return Ok(AutoValue::Null);
            }
            shared = Some(own);
        }
        shared.ok_or_else(|| AutoError::excel(1004, format!("Unable to get the {member} property of the class")))
    }

    fn set_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        for object in self.set_objects(target)? {
            self.invoke_named(&object, call.member.name.as_str(), Put, &call.args)?;
        }
        Ok(AutoValue::Empty)
    }
}
