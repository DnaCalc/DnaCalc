//! GET.OBJECT: the shapes, pictures, charts and Forms controls of a sheet.
use super::*;
use crate::automation::drawing_facts::shown_macro;
use calc_doc_model::{ChartAnchor, FormControl, Shape, ShapeKind};
use crate::DrawingItem;

const EMU: f64 = 12_700.0;

pub(super) struct Object<'a> {
    pub(super) name: String,
    id: Option<u32>,
    /// Left, top, width and height in points.
    place: (f64, f64, f64, f64),
    kind: Kind<'a>,
}

enum Kind<'a> {
    Shape(&'a Shape),
    Control(FormControl),
    Chart { prints: bool, anchor: ChartAnchor, edit_as: Option<String> },
}

impl Object<'_> {
    /// The words before the number in the name of a new object of this kind.
    fn class(&self) -> &str {
        match &self.kind {
            Kind::Chart { .. } => "Chart",
            Kind::Control(control) => match control.kind.as_str() {
                "CheckBox" => "Check Box",
                "Radio" => "Option Button",
                "GBox" => "Group Box",
                "List" => "List Box",
                "Drop" => "Drop Down",
                "Scroll" => "Scroll Bar",
                "Spin" => "Spinner",
                own => own,
            },
            Kind::Shape(shape) => match shape.kind {
                ShapeKind::TextBox => "TextBox",
                ShapeKind::Picture => "Picture",
                ShapeKind::Group => "Group",
                ShapeKind::Slicer => "Slicer",
                ShapeKind::Connector => "Straight Connector",
                ShapeKind::Shape if shape.custom_geometry.is_some() => "Freeform",
                ShapeKind::Shape => crate::automation::drawing_facts::auto_shape_name(shape.geometry.as_deref().unwrap_or("rect")),
            },
        }
    }
}

impl Asking<'_> {
    /// The objects of a sheet, the lowest first.
    pub(super) fn objects(&self, sheet: SheetId) -> Vec<Object<'_>> {
        let host = self.host;
        let charts = host.model().definitions().charts(sheet);
        let controls = host.form_controls(sheet);
        host.drawing_order(sheet).into_iter().filter_map(|item| {
            Some(match item {
                DrawingItem::Chart(at) => {
                    let chart = charts.get(at)?;
                    Object {
                        name: chart.name.clone(),
                        id: chart.drawing_id.or_else(|| {
                            let layers = host.loaded().sheet(sheet).map_or(&[][..], |own| own.shapes().layers.as_slice());
                            let mut same = layers.iter().filter(|(_, name)| *name == chart.name);
                            same.next().filter(|_| same.next().is_none()).map(|(id, _)| *id)
                        }),
                        place: host.anchor_rectangle(sheet, &chart.anchor),
                        kind: Kind::Chart { prints: chart.prints, anchor: chart.anchor, edit_as: chart.edit_as.clone() },
                    }
                }
                DrawingItem::Shape(id) => {
                    let shape = host.shapes(sheet).iter().find(|shape| shape.id == id)?;
                    Object { name: shape.name.clone(), id: Some(id), place: host.shape_rectangle(sheet, shape), kind: Kind::Shape(shape) }
                }
                DrawingItem::Control(id) => {
                    let control = controls.iter().find(|own| own.control.id == id)?.control.clone();
                    Object { name: control.name.clone(), id: Some(id), place: host.anchor_rectangle(sheet, &control.anchor), kind: Kind::Control(control) }
                }
            })
        }).collect()
    }

    pub(super) fn get_object(&mut self, item: i64, rest: &[CalcValue]) -> Answer {
        let name = self.text_of(rest.first())?.ok_or_else(|| unmodelled("GET.OBJECT of the selected object"))?;
        let start = self.count_of(rest.get(1))?.unwrap_or(1).max(1) as usize - 1;
        let count = self.count_of(rest.get(2))?.unwrap_or(255).clamp(0, 255) as usize;
        let sheet = self.current_sheet()?;
        let host = self.host;
        let objects = self.objects(sheet);
        let named = |own: &Object<'_>| calc_value::workbook_names_equal(&own.name, &name) || own.id.is_some_and(|id| id.to_string() == name);
        let at = objects.iter().position(named).ok_or(NO_SUCH_ITEM)?;
        let object = &objects[at];
        // Excel's objects stand on whole pixels of the screen, each side at or before its place.
        let pixel = |points: f64| (points / 0.75 + 1e-6).floor() * 0.75;
        let (left, top, width, height) = object.place;
        let (left, top, right, bottom) = (pixel(left), pixel(top), pixel(left + width), pixel(top + height));
        let logical = |on: bool| Ok(CalcValue::logical(on));
        let shape = match object.kind { Kind::Shape(shape) => Some(shape), _ => None };
        let line = shape.is_some_and(|own| own.kind == ShapeKind::Connector || own.geometry.as_deref() == Some("line"));
        // Shapes with a text; what is asked of the text of any other object is #N/A.
        let written = shape.filter(|own| !line && matches!(own.kind, ShapeKind::Shape | ShapeKind::TextBox | ShapeKind::Group));
        let body = || match written {
            None => Err(NOT_AVAILABLE),
            Some(own) if own.body.runs.iter().flatten().count() > 1 => Err(unmodelled("the font of a text in several fonts")),
            Some(own) => Ok(&own.body),
        };
        match item {
            1 => Ok(number(match (&object.kind, shape) {
                (Kind::Chart { .. }, _) => 5,
                // Excel answered 30 for a button, a check box, both kinds of list and a spinner, where Microsoft's page
                // has a number for each kind of control.
                (Kind::Control(_), _) => 30,
                _ if line => 1,
                (_, Some(own)) => match (own.kind, own.geometry.as_deref()) {
                    (ShapeKind::TextBox, _) => 6,
                    (ShapeKind::Picture, _) => 8,
                    (ShapeKind::Group, _) => 0,
                    (_, Some("rect")) => 2,
                    (_, Some("ellipse")) => 3,
                    (_, Some("arc")) => 4,
                    (_, None) if own.custom_geometry.is_some() => 9,
                    _ => return Err(unmodelled("the type number of a newer shape")),
                },
                _ => return Err(NO_SUCH_ITEM),
            })),
            // The shapes of a group count as well.
            3 => {
                fn all(shapes: &[Shape]) -> usize { shapes.iter().map(|own| 1 + all(&own.children)).sum() }
                let below: usize = objects[..at].iter().map(|own| match &own.kind { Kind::Shape(own) => 1 + all(&own.children), _ => 1 }).sum();
                Ok(number((below + 1) as f64))
            }
            4..=9 => {
                let end = item >= 7;
                let point = if end { host.point_at(sheet, right, bottom) } else { host.point_at(sheet, left, top) };
                match item {
                    4 | 7 => Ok(text(&format!("R{}C{}", point.row + 1, point.column + 1))),
                    5 | 8 => Ok(number(point.column_offset as f64 / EMU)),
                    _ => Ok(number(point.row_offset as f64 / EMU)),
                }
            }
            10 => {
                let own = match &object.kind { Kind::Shape(own) => own.macro_name.as_deref(), Kind::Control(own) => own.macro_name.as_deref(), Kind::Chart { .. } => None };
                // An add-in's command is no macro of a workbook, also where the file states it as `[0]!_xll.Name`.
                let command = |own: &str| own.rsplit('!').next().is_some_and(|name| name.starts_with("_xll."));
                match own.filter(|own| !own.is_empty() && !command(own)) {
                    Some(own) => Ok(text(&shown_macro(Some(&calc_doc_model::file_macro(own)), &self.book_text()))),
                    None => logical(false),
                }
            }
            11 => {
                let (anchor, edit_as) = match &object.kind {
                    Kind::Shape(own) => (own.anchor, own.edit_as.as_deref()),
                    Kind::Chart { anchor, edit_as, .. } => (*anchor, edit_as.as_deref()),
                    Kind::Control(_) => return Err(unmodelled("how a control moves with its cells")),
                };
                Ok(number(match (anchor, edit_as) {
                    (ChartAnchor::Absolute { .. }, _) | (_, Some("absolute")) => 3,
                    (ChartAnchor::OneCell { .. }, _) | (_, Some("oneCell")) => 2,
                    _ => 1,
                }))
            }
            12 => {
                let own = written.ok_or(NOT_AVAILABLE)?;
                let units: Vec<u16> = own.text.clone().unwrap_or_default().join("\n").encode_utf16().skip(start).take(count).collect();
                Ok(CalcValue::text(calc_value::ExcelText::from_utf16_code_units(units)))
            }
            // A text that states no font has the standard one.
            13 => body()?.face.as_deref().or(host.default_font_name()).map(text).ok_or_else(|| unmodelled("the font of a workbook without fonts")),
            14 => {
                let own = body()?;
                let stated = own.size.map(|size| size as f64 / 100.0).or_else(|| shape?.text.as_ref().is_none_or(|own| own.concat().is_empty()).then_some(11.0));
                stated.map(number).ok_or_else(|| unmodelled("the size of a text that states none"))
            }
            15 => logical(body()?.bold),
            16 => logical(body()?.italic),
            17 => logical(body()?.underline),
            // Struck out text is not read.
            18 => body().and_then(|_| logical(false)),
            // Outlined and shadowed text of a Macintosh.
            19 | 20 => Err(NOT_AVAILABLE),
            21 => match &body()?.colour {
                None => Ok(number(0)),
                Some(_) => Err(unmodelled("the palette number of a text's own colour")),
            },
            22 | 25 if shape.is_some_and(|own| own.kind == ShapeKind::TextBox) => Err(NOT_AVAILABLE),
            22 => match body()?.alignment.first().and_then(|own| own.as_deref()).unwrap_or("l") {
                "l" => Ok(number(1)),
                "ctr" => Ok(number(2)),
                "r" => Ok(number(3)),
                "just" => Ok(number(4)),
                own => Err(unmodelled(format!("the alignment {own} of a text"))),
            },
            23 => Ok(number(match body()?.anchor.as_deref() {
                Some("ctr") => 2,
                Some("b") => 3,
                Some("just" | "dist") => 4,
                _ => 1,
            })),
            24 => body().map(|_| number(0)),
            25 => body().and_then(|_| logical(false)),
            26 => logical(!match &object.kind { Kind::Shape(own) => own.hidden, Kind::Control(own) => own.hidden, Kind::Chart { .. } => false }),
            // How the line and the inside of an object are drawn. A drawn shape has its own colours, so its line and
            // fill are never the automatic ones (0) and have no number in the palette (#N/A). A control or a chart has
            // the automatic ones, whose number is 57 here.
            27..=34 => {
                let Some(own) = shape else {
                    return Ok(number(match item { 29 | 33 | 34 => 57, _ => 1 }));
                };
                match item {
                    27..=30 if own.line.hidden => Err(unmodelled("the line of a shape without one")),
                    27 => Ok(number(0)),
                    28 => match own.line.dash.as_deref().unwrap_or("solid") {
                        "solid" => Ok(number(1)),
                        "dash" | "lgDash" | "sysDash" => Ok(number(2)),
                        "dot" | "sysDot" => Ok(number(3)),
                        "dashDot" | "lgDashDot" | "sysDashDot" => Ok(number(4)),
                        "lgDashDotDot" | "sysDashDotDot" => Ok(number(5)),
                        dash => Err(unmodelled(format!("the dashes {dash} of a line"))),
                    },
                    29 => Err(NOT_AVAILABLE),
                    30 => {
                        let index = own.style.as_ref().map(|style| style.line.index as usize);
                        let styled = || index.and_then(|index| host.theme_line_widths().get(index.checked_sub(1)?).copied());
                        // A group has the line of its first shape.
                        let first = || own.children.first().and_then(|own| own.line.weight.or_else(|| host.theme_line_widths().get((own.style.as_ref()?.line.index as usize).checked_sub(1)?).copied()));
                        let width = own.line.weight.or_else(styled).or_else(first).ok_or_else(|| unmodelled("the weight of this line"))? as f64 / EMU;
                        Ok(number(match width { ..0.75 => 1, ..1.5 => 2, ..2.25 => 3, _ => 4 }))
                    }
                    31 if line => Ok(number(1)),
                    33 | 34 if line => Ok(number(57)),
                    32 if line => Ok(number(1)),
                    _ if matches!(own.fill, calc_doc_model::ShapeFill::None) => Err(unmodelled("the fill of a shape without one")),
                    _ if !matches!(own.fill, calc_doc_model::ShapeFill::Style | calc_doc_model::ShapeFill::Solid(_)) && own.kind != ShapeKind::Group => {
                        Err(unmodelled("the fill of a shape with a gradient, a pattern or a picture"))
                    }
                    31 => Ok(number(0)),
                    32 => Ok(number(1)),
                    _ => Err(NOT_AVAILABLE),
                }
            }
            35..=37 => {
                let own = shape.filter(|_| line).ok_or(NOT_AVAILABLE)?;
                let some = |end: &Option<calc_doc_model::LineEnd>| end.clone().filter(|own| own.kind != "none");
                let (head, tail) = (some(&own.line.head), some(&own.line.tail));
                let end = tail.as_ref().or(head.as_ref());
                let size = |own: Option<&str>| match own { Some("sm") => 1, Some("lg") => 3, _ => 2 };
                match item {
                    35 => Ok(number(size(end.and_then(|own| own.width.as_deref())))),
                    36 => Ok(number(size(end.and_then(|own| own.length.as_deref())))),
                    _ => match (end.map(|own| own.kind.as_str()), head.is_some() && tail.is_some()) {
                        (None, _) => Ok(number(1)),
                        (Some("arrow"), both) => Ok(number(if both { 4 } else { 2 })),
                        (Some("triangle"), both) => Ok(number(if both { 5 } else { 3 })),
                        (Some(kind), _) => Err(unmodelled(format!("the arrowhead {kind}"))),
                    },
                }
            }
            38 if shape.is_none_or(|own| own.kind == ShapeKind::Group) => Err(NOT_AVAILABLE),
            38 => logical(shape.is_some_and(|own| own.geometry.as_deref() == Some("roundRect"))),
            39 => logical(shape.is_some_and(|own| own.shadow.is_some())),
            // Whether the object and its text are locked, which the workbook keeps but this host does not read.
            2 | 40 => match host.sheet_limits(sheet) {
                None => logical(true),
                Some(_) => Err(unmodelled("which objects of a protected sheet are unlocked")),
            },
            41 => logical(match &object.kind {
                Kind::Shape(own) => own.prints,
                Kind::Control(own) => own.prints,
                Kind::Chart { prints, .. } => *prints,
            }),
            42..=45 => {
                let first = CellKey::new(sheet, 1, 1).map_err(|_| NO_SUCH_ITEM)?;
                // One pixel and one point less than for a cell.
                let (x, y) = self.from_window(first).map(|(x, y)| (x - 1.75, y - 1.75))?;
                Ok(number(match item { 42 => x + left, 43 => y + top, 44 => x + right, _ => y + bottom }))
            }
            // The corners of a polygon of Excel 95, which a freeform of today is not.
            46 | 47 => Err(NOT_AVAILABLE),
            // Also for a control whose value is linked to a cell.
            48 => logical(false),
            49 => object.id.map(number).ok_or_else(|| unmodelled("the number of a chart without one")),
            50 => Ok(text(object.class())),
            51 => Ok(text(&object.name)),
            52 => Ok(number(left)),
            53 => Ok(number(top)),
            54 => Ok(number(right - left)),
            55 => Ok(number(bottom - top)),
            56 => logical(true),
            // The controls of a dialog sheet. Excel answers so for the controls of a worksheet too.
            57..=88 => Err(NOT_AVAILABLE),
            _ => Err(NO_SUCH_ITEM),
        }
    }
}
