//! The older collections of drawing objects (dc-3zb90): `Worksheet.TextBoxes` and `Rectangles`, and what is set on every
//! object of a collection at once, such as `ActiveSheet.CheckBoxes.Value = xlOff`. Compared with Excel 16.0.20729.
use super::drawing_facts::COLLECTIONS;
use super::report::{report, text_arg};
use super::*;
use crate::ShapeChange;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::ShapeKind;
use calc_object_model::{Handler, ReportItem};

/// The collections of drawn shapes, with the class of one.
const DRAWN: [(&str, &str); 8] = [
    ("TextBoxes", "TextBox"), ("Rectangles", "Rectangle"), ("Ovals", "Oval"), ("Lines", "Line"), ("Arcs", "Arc"), ("Drawings", "Drawing"),
    ("GroupObjects", "GroupObject"), ("Pictures", "Picture"),
];

/// What a collection passes on to each of its objects.
const SHARED: [&str; 24] = [
    "Visible", "Enabled", "Value", "_Default", "Caption", "Text", "OnAction", "Placement", "Locked", "PrintObject", "Left", "Top", "Width",
    "Height", "LinkedCell", "ListFillRange", "HorizontalAlignment", "VerticalAlignment", "Display3DShading", "MultiSelect", "DropDownLines",
    "ListIndex", "Formula", "AutoSize",
];

/// `Worksheet.CheckBoxes(9)` names the collection where `Worksheet.CheckBoxes.Item(9)` names Item (Excel 16.0.20729).
pub(super) fn of_the_sheet(error: AutoError, collection: &str) -> AutoError {
    match error {
        AutoError::Excel { description, .. } if description == format!("Unable to get the Item property of the {collection} class") => {
            AutoError::excel(1004, format!("Unable to get the {collection} property of the Worksheet class"))
        }
        other => other,
    }
}

fn same(one: &AutoValue, other: &AutoValue) -> bool {
    format!("{one:?}") == format!("{other:?}")
}

/// What several shapes answer where they differ (Excel 16.0.20729): the smallest number of the kind, `msoTriStateMixed` for
/// what counts in words, and an error for a text.
pub(super) fn mixed(value: &AutoValue) -> Reply {
    Ok(match value {
        AutoValue::R4(_) => AutoValue::R4(-2_147_483_648.0),
        AutoValue::R8(_) => AutoValue::R8(-2_147_483_648.0),
        AutoValue::I4(_) | AutoValue::I2(_) | AutoValue::Bool(_) => AutoValue::I4(-2),
        _ => return Err(AutoError::excel(-2147024891, "This member can only be accessed for a single shape.")),
    })
}

/// `XlBorderWeight` and the width in points that Excel 16.0.20729 gives the line for it. The hairline is one EMU.
const WEIGHTS: [(i64, f64); 4] = [(1, 1.0 / 12_700.0), (2, 0.75), (-4138, 1.35), (4, 1.95)];
/// The weight of a line of so many points: by whole pixels, one thin, two medium, more thick.
fn weight_of(points: f64) -> i32 {
    match (points / 0.75).round() as i64 {
        _ if points < 0.01 => 1,
        ..2 => 2,
        2 => -4138,
        _ => 4,
    }
}
/// `XlLineStyle` and the `MsoLineDashStyle` that Excel 16.0.20729 gives the line for it.
const DASHES: [(i64, i32); 5] = [(1, 1), (-4115, 7), (4, 8), (5, 6), (-4118, 4)];

impl WorkbookAutomation {
    pub(super) fn register_object_sets(handlers: &mut Handlers<Self>) {
        let descriptor = Descriptor::get();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            if descriptor.id(interface).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, kind).is_some()) {
                handlers.on(interface, member, kind, handler);
            }
        };
        // `Pictures` has its own members.
        for (collection, _) in &DRAWN[..7] {
            on("Worksheet", collection, Method, |m, t, c| {
                let (workbook, sheet, _) = Self::report_key(t)?;
                m.read_host(t, |_, _, _| Ok(()))?;
                let held = report(workbook, sheet, &c.member.name, ReportItem::Shapes);
                match (c.args.as_slice(), &held) {
                    ([] | [AutoValue::Missing], _) => Ok(held),
                    ([index], AutoValue::Object(set)) => m.invoke_named(set, "Item", Method, std::slice::from_ref(index)).map_err(|error| of_the_sheet(error, &c.member.name)),
                    _ => Err(geometry::bad_count()),
                }
            });
            on(collection, "Count", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(m.drawn_of(t)?.len() as i32))
            });
            on(collection, "Item", Method, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                if let AutoValue::Array(names) = index {
                    return m.several_objects(t, names);
                }
                let held = m.drawn_of(t)?;
                let found = match index {
                    AutoValue::Text(_) => {
                        let name = text_arg(index)?;
                        held.iter().find(|(_, own)| own.eq_ignore_ascii_case(&name))
                    }
                    _ => usize::try_from(geometry::integer(index)?).ok().and_then(|at| held.get(at.checked_sub(1)?)),
                };
                let (collection, class) = Self::drawn_set(t)?;
                let (id, _) = found.ok_or_else(|| AutoError::excel(1004, format!("Unable to get the {} property of the {collection} class", c.member.name)))?;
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
                let (member, kind) = match collection {
                    "TextBoxes" => ("AddTextbox", 1),
                    "Ovals" => ("AddShape", 9),
                    "Arcs" => ("AddShape", 25),
                    // The two ends, not a place and a size.
                    "Lines" => ("AddLine", 0),
                    "Rectangles" => ("AddShape", 1),
                    _ => return Err(AutoError::not_modelled(c.label(), "dc-3zb90")),
                };
                let mut args = if kind == 0 { Vec::new() } else { vec![AutoValue::I4(kind)] };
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
        // `DrawingObjects`: every object of the sheet, or those a macro selected together.
        on("DrawingObjects", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.objects_of(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            on("DrawingObjects", member, Method, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                if let AutoValue::Array(names) = index {
                    return m.several_objects(t, names);
                }
                let held = m.objects_of(t)?;
                let found = match index {
                    AutoValue::Text(_) => {
                        let name = text_arg(index)?;
                        let mut found = None;
                        for object in &held {
                            if text_arg(&m.invoke_named(object, "Name", Get, &[])?)?.eq_ignore_ascii_case(&name) {
                                found = Some(object);
                                break;
                            }
                        }
                        found
                    }
                    _ => usize::try_from(geometry::integer(index)?).ok().and_then(|at| held.get(at.checked_sub(1)?)),
                };
                found.cloned().map(AutoValue::Object)
                    .ok_or_else(|| AutoError::excel(1004, "Unable to get the DrawingObjects property of the Worksheet class"))
            });
        }
        on("DrawingObjects", "ShapeRange", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let items = m.objects_of(t)?.iter().map(|object| Ok(Self::report_key(object)?.2.clone())).collect::<Result<Vec<_>, AutoError>>()?;
            let items = items.into_iter().map(|item| match item { ReportItem::ChartObject(part) => ReportItem::ChartShape(part), item => item }).collect();
            Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(items)))
        });
        on("DrawingObjects", "Delete", Method, |m, t, c| {
            no_args(c)?;
            for object in m.objects_of(t)? {
                m.invoke_named(&object, "Delete", Method, &[])?;
            }
            Ok(AutoValue::Bool(true))
        });
        on("DrawingObjects", "Select", Method, |m, t, c| {
            m.select_objects(t, m.objects_of(t)?.iter().map(|object| Ok(Self::report_key(object)?.2.clone())).collect::<Result<Vec<_>, AutoError>>()?)?;
            let _ = c;
            Ok(AutoValue::Bool(true))
        });
        for member in SHARED {
            on("DrawingObjects", member, Get, Self::set_get);
            on("DrawingObjects", member, Put, Self::set_put);
        }
        on("Shapes", "SelectAll", Method, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let AutoValue::Object(all) = report(workbook, sheet, "DrawingObjects", ReportItem::Shapes) else { return Err(busy()) };
            m.invoke_named(&all, "Select", Method, &[])?;
            Ok(AutoValue::Empty)
        });
        for class in ["Rectangle", "TextBox", "Oval", "Arc", "Drawing", "Line", "GroupObject", "Picture"] {
            for member in ["Interior", "Border"] {
                on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    m.read_host(t, |_, _, _| Ok(()))?;
                    let (workbook, sheet, item) = Self::report_key(t)?;
                    Ok(report(workbook, sheet, &c.member.name, item))
                });
            }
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
                let tabs = m.tabs(t)?;
                // Of several sheets Excel 16.0.20729 answers an error, also where they are alike.
                if tabs.len() > 1 {
                    return Err(AutoError::excel(1004, "Unable to get the Visible property of the Sheets class"));
                }
                for tab in tabs {
                    let own = m.invoke_named(&tab, "Visible", Get, &[])?;
                    if shared.as_ref().is_some_and(|held| !same(held, &own)) {
                        return Err(AutoError::excel(1004, "Unable to get the Visible property of the Sheets class"));
                    }
                    shared = Some(own);
                }
                shared.ok_or_else(busy)
            });
            on(collection, "Visible", Put, |m, t, c| {
                // All of them or none: not where one is hidden already, nor where no sheet would be left (Excel 16.0.20729).
                let failed = || AutoError::excel(1004, "Unable to set the Visible property of the Sheets class");
                let shown = |m: &Self, tab: &ObjectRef| Ok::<_, AutoError>(geometry::integer(&m.invoke_named(tab, "Visible", Get, &[])?)? == -1);
                let tabs = m.tabs(t)?;
                let hides = !super::drawing_facts::truth(c.arg(0))? || matches!(geometry::integer(c.arg(0)), Ok(2));
                if tabs.len() > 1 {
                    for tab in &tabs {
                        if !shown(m, tab)? {
                            return Err(failed());
                        }
                    }
                }
                if hides && tabs.len() > 1 {
                    let AutoValue::Object(book) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(busy()) };
                    let AutoValue::Object(sheets) = m.invoke_named(&book, "Sheets", Get, &[])? else { return Err(busy()) };
                    let book = m.tabs(&sheets)?;
                    let mut left = 0usize;
                    for tab in &book {
                        left += usize::from(shown(m, tab)?);
                    }
                    if left <= tabs.len() {
                        return Err(failed());
                    }
                }
                for tab in tabs {
                    m.invoke_named(&tab, "Visible", Put, &c.args)?;
                }
                Ok(AutoValue::Empty)
            });
        }
        // `DrawingObjects("Text Box 1")`: the object behind the shape.
        on("Worksheet", "DrawingObjects", Method, |m, t, c| {
            let (workbook, sheet, _) = Self::report_key(t)?;
            let index = match c.args.as_slice() {
                [] | [AutoValue::Missing] => {
                    m.read_host(t, |_, _, _| Ok(()))?;
                    return Ok(report(workbook, sheet, "DrawingObjects", ReportItem::Shapes));
                }
                [index @ (AutoValue::Text(_) | AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R8(_))] => index,
                [AutoValue::Array(names)] => {
                    let AutoValue::Object(all) = report(workbook, sheet, "DrawingObjects", ReportItem::Shapes) else { return Err(busy()) };
                    return m.several_objects(&all, names);
                }
                [_] => return Err(geometry::type_mismatch()),
                _ => return Err(geometry::bad_count()),
            };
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
                    // A color is a number of its own; the rest counts in words.
                    return match own {
                        AutoValue::I4(_) if matches!(member, "RGB" | "_Default") => Ok(AutoValue::I4(i32::MIN)),
                        own => mixed(own),
                    };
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
                "GroupObjects" => shape.kind == ShapeKind::Group,
                "Lines" => shape.kind == ShapeKind::Connector || shape.kind == ShapeKind::Shape && shape.geometry.as_deref() == Some("line"),
                "Ovals" => shape.kind == ShapeKind::Shape && shape.geometry.as_deref() == Some("ellipse"),
                "Arcs" => shape.kind == ShapeKind::Shape && shape.geometry.as_deref() == Some("arc"),
                "Drawings" => shape.kind == ShapeKind::Shape && shape.geometry.is_none(),
                _ => shape.kind == ShapeKind::Shape && matches!(shape.geometry.as_deref(), Some("rect" | "roundRect")),
            }).map(|shape| (shape.id, shape.name.clone())).collect())
        })
    }

    /// The objects of `DrawingObjects`, each as the object of the older classes that it is, from the bottom of the drawing.
    fn objects_of(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let items = match item {
            ReportItem::ShapeRange(items) => items,
            _ => self.read_host(target, |session, sheet, _| {
                let host = session.host();
                let charts = host.model().definitions().charts(sheet);
                Ok(host.drawing_order(sheet).into_iter().map(|item| match item {
                    crate::DrawingItem::Chart(at) => ReportItem::ChartShape(charts[at].part.clone()),
                    crate::DrawingItem::Shape(id) => ReportItem::Shape(id),
                    crate::DrawingItem::Control(id) => ReportItem::FormControl(id),
                }).collect())
            })?,
        };
        items.into_iter().map(|item| {
            let AutoValue::Object(shape) = report(workbook, sheet, "Shape", item) else { return Err(busy()) };
            match self.invoke_named(&shape, "DrawingObject", Get, &[])? {
                AutoValue::Object(object) => Ok(object),
                _ => Err(busy()),
            }
        }).collect()
    }

    /// `CheckBoxes(Array("one", "two"))`: those objects of the collection, by name or number, as one.
    pub(super) fn several_objects(&self, collection: &ObjectRef, names: &AutoArray) -> Reply {
        let (workbook, sheet, _) = Self::report_key(collection)?;
        let items = names.values.iter().map(|name| {
            if matches!(name, AutoValue::Array(_)) {
                return Err(geometry::type_mismatch());
            }
            // One that isn't there is named in these words (Excel 16.0.20729).
            let missing = |_| AutoError::excel(1004, "The item with the specified name wasn't found.");
            let AutoValue::Object(object) = self.invoke_named(collection, "Item", Method, std::slice::from_ref(name)).map_err(missing)? else { return Err(busy()) };
            Ok(match Self::report_key(&object)?.2 {
                ReportItem::ChartObject(part) => ReportItem::ChartShape(part),
                item => item,
            })
        }).collect::<Result<Vec<_>, AutoError>>()?;
        // They stay the collection they were taken from (Excel 16.0.20729).
        Ok(AutoValue::Object(ObjectRef { key: ObjectKey::Report { workbook, sheet, item: ReportItem::ShapeRange(items) }, ..collection.clone() }))
    }

    /// A call on `CheckBoxes(Array("one", "two"))`: `DrawingObjects` of the same objects answers it. `None` for every
    /// other object.
    pub(super) fn several_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { workbook, sheet, item: item @ ReportItem::ShapeRange(_) } = &target.key else { return None };
        let class = super::ownership::class_name(target);
        let of_a_class = DRAWN.iter().map(|(name, _)| *name).chain(COLLECTIONS.iter().map(|(name, _)| *name)).any(|name| name == class);
        let member = call.member.name.as_str();
        if !of_a_class || matches!(member, "Parent" | "Application" | "Creator") {
            return None;
        }
        // An index into them counts all of the sheet's objects of the class (Excel 16.0.20729): the first of
        // `CheckBoxes(Array("two", "three"))` is the first check box of the sheet.
        if matches!(member, "Item" | "_Default") {
            let sheet = object("Worksheet", ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet });
            let all = self.invoke_named(&sheet, class, InvokeKind::Method, &[]);
            return Some(match all {
                Ok(AutoValue::Object(all)) => self.invoke_named(&all, member, call.member.invoke, &call.args),
                other => other,
            });
        }
        let AutoValue::Object(objects) = report(*workbook, *sheet, "DrawingObjects", item.clone()) else { return None };
        Some(self.invoke_named(&objects, member, call.member.invoke, &call.args))
    }

    /// `Selection` is these objects until something else is selected: the object itself for one, `DrawingObjects` for more.
    pub(super) fn select_objects(&self, target: &ObjectRef, items: Vec<ReportItem>) -> Result<(), AutoError> {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let items: Vec<_> = items.into_iter().map(|item| match item { ReportItem::ChartObject(part) => ReportItem::ChartShape(part), item => item }).collect();
        match items.as_slice() {
            [] => Ok(()),
            [one] => {
                let AutoValue::Object(shape) = report(workbook, sheet, "Shape", one.clone()) else { return Err(busy()) };
                self.invoke_named(&shape, "Select", Method, &[]).map(|_| ())
            }
            _ => {
                self.read_host(target, |session, sheet, _| {
                    if Self::session_active_sheet(session) != Some(sheet) {
                        return Err(AutoError::excel(1004, "Select method of Shapes class failed"));
                    }
                    Ok(())
                })?;
                self.with_write(|session| {
                    session.set_selected_chart(None);
                    Ok(AutoValue::Empty)
                })?;
                let AutoValue::Object(chosen) = report(workbook, sheet, "DrawingObjects", ReportItem::ShapeRange(items)) else { return Err(busy()) };
                *self.runtime().app.selected_drawing.borrow_mut() = Some((workbook, sheet, chosen));
                self.with_write(|session| {
                    session.set_selected_chart(None);
                    session.notify_active_chart(None, false);
                    Ok(AutoValue::Empty)
                })?;
                Ok(())
            }
        }
    }

    /// `Interior` and `Border` of the older classes: the fill and the line of the shape. `None` for every other object.
    pub(super) fn old_look_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item: item @ (ReportItem::Shape(_) | ReportItem::FormControl(_)), .. } = &target.key else { return None };
        let class = super::ownership::class_name(target);
        let member = call.member.name.as_str();
        if !matches!(class, "Interior" | "Border") || matches!(member, "Application" | "Creator" | "Parent") {
            return None;
        }
        Some(self.old_look(target, call, item, class == "Border"))
    }

    fn old_look(&self, target: &ObjectRef, call: &Call<'_>, item: &ReportItem, line: bool) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let side = self.reach(workbook, sheet, item, &[if line { "Line" } else { "Fill" }.to_owned()])?;
        let colour = || match self.invoke_named(&side, "ForeColor", Get, &[])? {
            AutoValue::Object(colour) => Ok(colour),
            _ => Err(busy()),
        };
        let shown = || super::drawing_facts::truth(&self.invoke_named(&side, "Visible", Get, &[])?);
        let show = |on: bool| self.invoke_named(&side, "Visible", Put, &[AutoValue::I4(if on { -1 } else { 0 })]);
        let hex = |bgr: i64| format!("{:02X}{:02X}{:02X}", bgr & 0xFF, bgr >> 8 & 0xFF, bgr >> 16 & 0xFF);
        const NONE: i64 = -4142;
        if call.member.invoke == Get {
            no_args(call)?;
            return Ok(match call.member.name.as_str() {
                "Color" | "_Default" => AutoValue::R8(geometry::integer(&self.invoke_named(&colour()?, "RGB", Get, &[])?)? as f64),
                "ColorIndex" | "Pattern" | "PatternColorIndex" | "LineStyle" if !shown()? => AutoValue::I4(NONE as i32),
                "ColorIndex" | "PatternColorIndex" => AutoValue::I4(super::chart_format::palette_index(&hex(geometry::integer(&self.invoke_named(&colour()?, "RGB", Get, &[])?)?))?),
                "Pattern" if !line => AutoValue::I4(1),
                "LineStyle" if line => {
                    let dash = geometry::integer(&self.invoke_named(&side, "DashStyle", Get, &[])?)?;
                    AutoValue::I4(DASHES.iter().find(|(_, own)| i64::from(*own) == dash).map_or(1, |(style, _)| *style as i32))
                }
                "Weight" if line => {
                    let points = super::report_draw::number(&self.invoke_named(&side, "Weight", Get, &[])?)?;
                    AutoValue::I4(weight_of(points))
                }
                _ => return Err(AutoError::not_modelled(format!("{} of a shape", call.label()), "dc-3zb90")),
            });
        }
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        match call.member.name.as_str() {
            "Color" | "_Default" => {
                show(true)?;
                self.invoke_named(&colour()?, "RGB", Put, &[AutoValue::I4(geometry::integer(value)? as i32)])
            }
            "ColorIndex" | "Pattern" | "LineStyle" if geometry::integer(value)? == NONE => show(false),
            "ColorIndex" => {
                let rgb = match geometry::integer(value)? {
                    -4105 => if line { "000000".to_owned() } else { "FFFFFF".to_owned() },
                    at => super::chart_elements::palette_color(at)
                        .ok_or_else(|| AutoError::excel(1004, format!("Unable to set the ColorIndex property of the {} class", if line { "Border" } else { "Interior" })))?,
                };
                show(true)?;
                self.invoke_named(&colour()?, "RGB", Put, &[AutoValue::I4(super::chart_format::bgr(&rgb).unwrap_or(0))])
            }
            "Pattern" if !line && geometry::integer(value)? == 1 => show(true),
            "LineStyle" if line => {
                let style = geometry::integer(value)?;
                let (_, dash) = DASHES.iter().find(|(own, _)| *own == style)
                    .ok_or_else(|| AutoError::excel(1004, "Unable to set the LineStyle property of the Border class"))?;
                show(true)?;
                self.invoke_named(&side, "DashStyle", Put, &[AutoValue::I4(*dash)])
            }
            "Weight" if line => {
                let weight = geometry::integer(value)?;
                let (_, points) = WEIGHTS.iter().find(|(own, _)| *own == weight)
                    .ok_or_else(|| AutoError::excel(1004, "Unable to set the Weight property of the Border class"))?;
                show(true)?;
                self.invoke_named(&side, "Weight", Put, &[AutoValue::R4(*points as f32)])
            }
            _ => Err(AutoError::not_modelled(format!("{} of a shape", call.label()), "dc-3zb90")),
        }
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
                // The collections of controls and shapes answer an error (Excel 16.0.20729).
                let class = super::ownership::class_name(target);
                return Err(AutoError::excel(1004, format!("Unable to get the {member} property of the {class} class")));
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
