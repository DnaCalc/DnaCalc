//! A worksheet's drawing objects other than charts (dc-zjsg.1): shapes, text boxes, pictures,
//! connectors and groups, read from the drawing part its relationships name. Each anchor is read
//! into a small tree and the fields the model holds are taken from it; the part itself stays in
//! the package as stored, so what is not held here (effects, custom geometry, unsupported rich runs,
//! extension lists) is never lost. An anchor holding anything else (SmartArt, OLE, ink, an
//! alternate-content block) is counted in [`SheetShapes::unread`]; chart frames are the chart
//! reader's and are not counted.

use super::{Events, LoadError, read_xml};
use crate::opc::Package;
use crate::xml::XmlEvent;
use calc_doc_model::{
    ChartAnchor, ChartShape, ChartShapeEnd, ControlFont, ControlList, ControlLook, CustomGeometry, DrawingNode, DrawingPoint, FormControl, GeometryCommand, GeometryPath, GeometryPoint, LineEnd, ShapePattern, ShapeStyle,
    ShapeStyleRef, Shape, ShapeBody, ShapeColour, ShapeConnection, ShapeEffects, ShapeEquation, ShapeFill, ShapeGlow, ShapeReflection, ShapeShadow, ThemeFormats,
    PictureMedia, ShapeGradient, ShapeKind, ShapeLine, ShapeLink, ShapePicture, ShapeTextRun, SheetShapes,
};

const DRAWING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MATH: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const DIAGRAM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const SPREADSHEET_DRAWING: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";

/// One element with its attributes (local names), text and children.
#[derive(Default)]
pub(super) struct Node {
    pub(super) local: String,
    attributes: Vec<(String, String)>,
    pub(super) text: String,
    pub(super) children: Vec<Node>,
}

impl Node {
    pub(super) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    pub(super) fn child(&self, local: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.local == local)
    }
    pub(super) fn number(&self, name: &str) -> Option<i64> {
        self.attribute(name).and_then(|v| v.trim().parse().ok())
    }
    fn flag(&self, name: &str) -> bool {
        matches!(self.attribute(name), Some("1" | "true"))
    }
}

/// The mark of a `<br>` in the text of a legacy drawing.
const LINE_BREAK: char = '\u{b}';

/// The mark of a space that the text of a legacy drawing keeps.
const KEPT_SPACE: char = '\u{1f}';

/// The text of a legacy drawing's `textbox`. The line ends and indents of the markup are one space, and a `<br>` ends a
/// line. Excel writes several spaces as nonbreaking ones and a last plain one, in a `span` with the style
/// `mso-spacerun:yes`, and a single space at the end of the text as it is.
/// Any other space, such as a nonbreaking one outside such a `span`, is text.
fn legacy_text(textbox: &Node) -> Option<String> {
    /// Whether the last text in a `font` ends with a space, which is no indent of the markup.
    fn text(node: &Node, in_font: bool, out: &mut String, ends: &mut bool) {
        let in_font = in_font || node.local == "font";
        out.push_str(&node.text);
        if in_font && !node.text.is_empty() {
            *ends = node.text.ends_with(|letter: char| letter.is_ascii_whitespace());
        }
        for child in &node.children {
            text(child, in_font, out, ends);
        }
    }
    let (mut whole, mut ends) = (String::new(), false);
    text(textbox, false, &mut whole, &mut ends);
    let lines: Vec<String> =
        whole.split(LINE_BREAK).map(|line| line.split_ascii_whitespace().collect::<Vec<_>>().join(" ")).collect();
    if lines.iter().all(String::is_empty) {
        return None;
    }
    let last = if ends && lines.last().is_some_and(|line| !line.is_empty()) { " " } else { "" };
    Some(lines.join("\n").replace(KEPT_SPACE, " ") + last)
}

/// The text of a `span` that keeps its spaces: a nonbreaking one is a space, and plain ones, with the line end and the
/// indent that Excel may put in their place, are one together.
fn kept_spaces(text: &str) -> String {
    let mut kept = String::new();
    let mut plain = false;
    for letter in text.chars() {
        let space = letter.is_ascii_whitespace();
        if !(space && plain) {
            kept.push(if space || letter == '\u{a0}' { KEPT_SPACE } else { letter });
        }
        plain = space;
    }
    kept
}

fn tree(events: &mut Events<'_>, start: crate::xml::XmlElement) -> Result<Node, LoadError> {
    let mut node = Node {
        local: start.name.local.as_str().to_owned(),
        attributes: start
            .attributes
            .iter()
            .filter(|a| a.name.namespace.is_none())
            .map(|a| (a.name.local.as_str().to_owned(), a.value.clone()))
            .collect(),
        text: String::new(),
        children: Vec::new(),
    };
    // Namespaced attributes read: a blip's relationship id (`r:embed`), the other relationship ids (`r:id`,
    // `r:dm`) and OMML's (`m:val`).
    for attribute in &start.attributes {
        let prefix = match attribute.name.namespace.as_deref() {
            _ if attribute.name.local == "embed" && attribute.name.namespace.is_some() => "r",
            Some(RELATIONSHIPS) => "r",
            Some(MATH) => "m",
            Some("urn:schemas-microsoft-com:office:office") => "o",
            _ => continue,
        };
        node.attributes.push((format!("{prefix}:{}", attribute.name.local), attribute.value.clone()));
    }
    loop {
        match events.next()? {
            // A line break in the text of a legacy drawing, which is HTML: a mark in the text it breaks.
            Some(XmlEvent::Start(child)) if child.name.namespace.is_none() && child.name.local == "br" => {
                tree(events, child)?;
                node.text.push(LINE_BREAK);
            }
            Some(XmlEvent::Start(child)) if child.name.namespace.is_none() && child.name.local == "span" => {
                let child = tree(events, child)?;
                let style = child.attribute("style").unwrap_or_default().replace(' ', "").to_ascii_lowercase();
                if style.contains("mso-spacerun:yes") {
                    node.text.push_str(&kept_spaces(&child.text));
                } else {
                    node.children.push(child);
                }
            }
            Some(XmlEvent::Start(child)) => node.children.push(tree(events, child)?),
            Some(XmlEvent::Text(text)) => node.text.push_str(&text),
            Some(XmlEvent::End(_)) => return Ok(node),
            None => return Err(events.invalid("the part ends inside an element")),
        }
    }
}

/// The fills and shadows of a theme's `a:fmtScheme`.
pub(super) fn theme_formats(xml: &crate::xml::XmlPart) -> Result<ThemeFormats, LoadError> {
    let mut events = Events::new(xml);
    let mut formats = ThemeFormats::default();
    let fills = |list: &Node| {
        list.children.iter().map(|fill| match fill.local.as_str() {
            "solidFill" => colour(fill).map_or(ShapeFill::Other, ShapeFill::Solid),
            "gradFill" => gradient(fill).map_or(ShapeFill::Other, ShapeFill::Gradient),
            "noFill" => ShapeFill::None,
            _ => ShapeFill::Other,
        }).collect()
    };
    while let Some(event) = events.next()? {
        let XmlEvent::Start(element) = event else { continue };
        match element.name.local.as_str() {
            "fillStyleLst" => formats.fills = fills(&tree(&mut events, element)?),
            "bgFillStyleLst" => formats.backgrounds = fills(&tree(&mut events, element)?),
            "effectStyleLst" => {
                let list = tree(&mut events, element)?;
                formats.shadows = list.children.iter().map(|style| style.child("effectLst").and_then(shadow)).collect();
            }
            _ => {}
        }
    }
    Ok(formats)
}

/// The effects of an `a:effectLst` beside its outer shadow.
fn effects(list: &Node) -> ShapeEffects {
    ShapeEffects {
        own: true,
        glow: list.child("glow").and_then(|glow| {
            Some(ShapeGlow { radius: glow.number("rad").unwrap_or(0), colour: colour(glow)? })
        }),
        soft_edge: list.child("softEdge").map(|edge| edge.number("rad").unwrap_or(0)),
        reflection: list.child("reflection").map(|mirror| ShapeReflection {
            blur: mirror.number("blurRad").unwrap_or(0),
            start: mirror.number("stA").unwrap_or(100_000),
            end: mirror.number("endA").unwrap_or(0),
            size: mirror.number("endPos").unwrap_or(100_000),
            distance: mirror.number("dist").unwrap_or(0),
        }),
    }
}

/// The drawing objects of the worksheet part `sheet_part`, in the drawing's order.
pub(crate) fn read_shapes(package: &Package, sheet_part: &str) -> SheetShapes {
    let mut read = SheetShapes::default();
    let Some(drawing) = package.relationships_of(Some(sheet_part)).and_then(|r| {
        r.items()
            .iter()
            .find(|item| item.kind == DRAWING && item.mode == crate::opc::TargetMode::Internal)
            .and_then(|item| item.resolved.clone())
    }) else {
        // A sheet may hold form controls, OLE objects and ActiveX controls with no drawing part: the legacy drawing
        // carries their shapes (2 of the 2,866 sheets with OLE objects or ActiveX controls in a 31,211-file corpus
        // sample, dz1 2026-12-08).
        let (ole, controls, active_x) = sheet_objects(package, sheet_part);
        read.shapes.extend(ole);
        read.shapes.extend(active_x);
        read.controls = controls;
        finish_controls(package, sheet_part, &mut read.controls);
        return read;
    };
    let mut read = match read_drawing(package, &drawing) {
        Ok(mut shapes) => {
            let relationships = package.relationships_of(Some(&drawing));
            let mut kept = std::collections::BTreeMap::new();
            for shape in &mut shapes.shapes {
                resolve_media(package, relationships, shape, &mut kept);
                if shape.kept.as_deref() == Some("SmartArt") {
                    shape.children = diagram_shapes(package, relationships, shape).unwrap_or_default();
                }
            }
            // A slicer of a table is read from the parts it names; one of a PivotTable stays in the package.
            for shape in shapes.shapes.iter_mut().filter(|shape| shape.kind == ShapeKind::Slicer) {
                shape.slicer = shape.source_part.take().and_then(|name| super::slicers::read(package, sheet_part, &name)).map(Box::new);
            }
            let pivots = shapes.shapes.iter().filter(|shape| shape.kind == ShapeKind::Slicer && shape.slicer.is_none()).count();
            if pivots > 0 {
                shapes.shapes.retain(|shape| shape.kind != ShapeKind::Slicer || shape.slicer.is_some());
                shapes.unread += pivots;
                *shapes.unread_by.entry("graphicFrame (slicer)".into()).or_default() += pivots;
            }
            // A SmartArt frame without the drawing Excel caches for it is kept in the package, not drawn.
            let before = shapes.shapes.len();
            shapes.shapes.retain(|s| s.kept.as_deref() != Some("SmartArt") || !s.children.is_empty());
            let dropped = before - shapes.shapes.len();
            if dropped > 0 {
                shapes.unread += dropped;
                *shapes.unread_by.entry("graphicFrame (diagram)".into()).or_default() += dropped;
            }
            shapes
        }
        Err(_) => {
            read.unread += 1;
            read
        }
    };
    let (ole, controls, active_x) = sheet_objects(package, sheet_part);
    // Excel writes a hidden shape in the drawing for each control too, under the same identifier.
    let controls_of: std::collections::BTreeSet<u32> = active_x.iter().map(|control| control.id).collect();
    read.shapes.retain(|shape| !(shape.hidden && controls_of.contains(&shape.id)));
    read.shapes.extend(ole);
    read.shapes.extend(active_x);
    // A form control's caption is the text of the hidden shape Excel writes for it in the drawing, else the text of its
    // shape in the legacy drawing.
    read.controls = controls
        .into_iter()
        .map(|mut control| {
            let shape = read.shapes.iter().find(|s| s.id == control.id && s.hidden);
            control.caption = shape.and_then(|s| s.text.as_ref()).map(|p| p.join("\n")).filter(|t| !t.is_empty());
            // Excel draws a button as this shape states it, also when nothing else of the file does (dw1, 2026-11-20).
            if control.kind == "Button"
                && let Some(body) = shape.map(|s| &s.body)
            {
                control.look.font = shape_font(body);
                control.look.across = control.look.across.or_else(|| shape_side(body.alignment.first()?.as_deref()?));
                control.look.down = control.look.down.or_else(|| shape_side(body.anchor.as_deref()?));
            }
            control
        })
        .collect();
    let controls = &read.controls;
    read.shapes.retain(|shape| !(shape.hidden && controls.iter().any(|control| control.id == shape.id)));
    finish_controls(package, sheet_part, &mut read.controls);
    read
}

/// A setting of an anchor's `clientData`, which is on unless the file turns it off.
pub(super) fn client_flag(anchor: &Node, name: &str) -> bool {
    !anchor.child("clientData").is_some_and(|data| matches!(data.attribute(name), Some("0" | "false")))
}

/// Complete the Forms controls of the worksheet's `controls` from the sheet's legacy drawing: visibility, a caption the
/// drawing did not give, and the controls that stand only there. Excel 2007 and XlsxWriter write a Forms control only in
/// the legacy drawing (dc-wgh7b).
fn finish_controls(package: &Package, sheet_part: &str, controls: &mut Vec<FormControl>) {
    let stated = controls.len();
    for shape in vml_controls(package, sheet_part) {
        if let Some(control) = controls[..stated].iter_mut().find(|control| control.id == shape.id) {
            (control.hidden, control.lock_aspect) = (shape.hidden, shape.lock_aspect);
            if control.caption.is_none() {
                control.caption = shape.caption;
            }
            if control.look.font.is_none() {
                control.look.font = shape.font.filter(|_| control.kind == "Button");
            }
        } else if let Some(mut control) = shape.form {
            control.look.font = shape.font.filter(|_| control.kind == "Button");
            control.lock_aspect = shape.lock_aspect;
            controls.push(control);
        }
    }
}

/// A control in a sheet's legacy drawing.
struct VmlControl {
    id: u32,
    caption: Option<String>,
    /// The font its caption starts in.
    font: Option<ControlFont>,
    hidden: bool,
    /// Whether it keeps its proportions.
    lock_aspect: bool,
    /// The whole control, when it is a Forms control.
    form: Option<FormControl>,
    /// Another object, such as an ActiveX control: where it stands and what else only this drawing says of it in a file
    /// that Excel 2007 wrote.
    place: Option<VmlPlace>,
}

struct VmlPlace {
    anchor: ChartAnchor,
    edit_as: Option<String>,
    /// The relationship of the legacy drawing to the object's picture.
    picture: Option<String>,
    linked_cell: Option<String>,
    list_fill_range: Option<String>,
    prints: bool,
}

/// What the client data `data` of a legacy drawing's shape says under `name`.
fn vml_text(data: &Node, name: &str) -> Option<String> {
    data.child(name).map(|own| own.text.trim()).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// Whether `data` holds the setting `name`: an empty element is true.
fn vml_flag(data: &Node, name: &str) -> bool {
    data.child(name).is_some_and(|own| !matches!(own.text.trim().to_ascii_lowercase().as_str(), "false" | "f" | "0"))
}

/// The cells between which the client data `data` puts its shape, and how the shape follows them.
/// The numbers of an `x:Anchor`: left column, offset, top row, offset, right column, offset, bottom row, offset; the
/// offsets in pixels. Some files hold an offset below zero.
pub(crate) fn vml_anchor(text: &str) -> Option<[i64; 8]> {
    let numbers = text.split(',').map(|part| part.trim().parse::<i64>().ok()).collect::<Option<Vec<_>>>()?;
    numbers.try_into().ok()
}

fn vml_place(data: &Node) -> Option<(ChartAnchor, Option<String>)> {
    let anchor = vml_anchor(&vml_text(data, "Anchor")?)?;
    let [left, left_offset, top, top_offset, right, right_offset, bottom, bottom_offset] = anchor;
    let cell = |number: i64| u32::try_from(number.max(0)).unwrap_or(u32::MAX);
    let point = |column, x: i64, row, y: i64| DrawingPoint { column: cell(column), column_offset: x.saturating_mul(9525), row: cell(row), row_offset: y.saturating_mul(9525) };
    let anchor = ChartAnchor::TwoCell { from: point(left, left_offset, top, top_offset), to: point(right, right_offset, bottom, bottom_offset) };
    // Here the elements say that it does not.
    Some((anchor, with_cells(!vml_flag(data, "MoveWithCells"), !vml_flag(data, "SizeWithCells"))))
}

impl VmlControl {
    /// The object as a picture of the image that the file holds for it; `None` when the drawing doesn't say where it is.
    fn picture(
        &self,
        package: &Package,
        relationships: Option<&crate::opc::Relationships>,
        name: String,
        media: &mut std::collections::BTreeMap<String, PictureMedia>,
    ) -> Option<Shape> {
        let place = self.place.as_ref()?;
        let mut shape = Shape::new(self.id, name, ShapeKind::Picture, place.anchor);
        shape.edit_as = place.edit_as.clone();
        shape.hidden = self.hidden;
        shape.prints = place.prints;
        shape.picture = place.picture.clone();
        shape.media = Some(ShapePicture::default());
        resolve_media(package, relationships, &mut shape, media);
        Some(shape)
    }
}

/// The relationships of the sheet's legacy drawing.
fn vml_relationships<'a>(package: &'a Package, sheet_part: &str) -> Option<&'a crate::opc::Relationships> {
    package.relationships_of(Some(&super::header_pictures::sheet_drawing(package, sheet_part)?.1))
}

/// The controls in the sheet's legacy drawing, in its order.
fn vml_controls(package: &Package, sheet_part: &str) -> Vec<VmlControl> {
    fn walk(node: &Node, shapes: &mut Vec<VmlControl>) {
        if node.local == "shape"
            && let Some(id) = node.attribute("o:spid").or_else(|| node.attribute("id"))
                .and_then(|id| id.strip_prefix("_x0000_s"))
                .and_then(|id| id.parse().ok())
            && let Some(data) = node.child("ClientData")
            && data.attribute("ObjectType") != Some("Note")
        {
            let caption = node.child("textbox").and_then(legacy_text);
            let hidden = node.attribute("style").unwrap_or_default().split(';').any(|property| {
                property.split_once(':').is_some_and(|(key, value)| {
                    key.trim().eq_ignore_ascii_case("visibility") && value.trim().eq_ignore_ascii_case("hidden")
                })
            });
            let form = vml_form_control(node, data, id, caption.as_deref(), hidden);
            let font = node.child("textbox").and_then(|textbox| vml_font(textbox));
            let place = vml_place(data).filter(|_| form.is_none()).map(|(anchor, edit_as)| VmlPlace {
                anchor,
                edit_as,
                picture: node.child("imagedata").and_then(|image| image.attribute("o:relid")).map(str::to_owned),
                linked_cell: vml_text(data, "FmlaLink"),
                list_fill_range: vml_text(data, "FmlaRange"),
                prints: data.child("PrintObject").is_none() || vml_flag(data, "PrintObject"),
            });
            let lock_aspect = node.child("lock").is_some_and(|lock| matches!(lock.attribute("aspectratio"), Some("t" | "true")));
            shapes.push(VmlControl { id, caption, font, hidden, lock_aspect, form, place });
        }
        for child in &node.children {
            walk(child, shapes);
        }
    }
    let Some((_, part)) = super::header_pictures::sheet_drawing(package, sheet_part) else {
        return Vec::new();
    };
    let Some(root) = part_tree(package, &part) else { return Vec::new() };
    let mut shapes = Vec::new();
    walk(&root, &mut shapes);
    shapes
}

/// Whether a list of the selection type `kind` lets several items be chosen.
fn several(kind: &str) -> bool {
    matches!(kind, "multi" | "extended")
}

/// The numbers of the items chosen in a list, which commas part.
fn numbers(text: &str) -> Vec<u32> {
    text.split(',').filter_map(|number| number.trim().parse().ok()).collect()
}

/// The font of a button's caption, by the hidden shape Excel writes for the button.
fn shape_font(body: &ShapeBody) -> Option<ControlFont> {
    Some(ControlFont {
        face: body.face.clone().filter(|face| !face.starts_with('+'))?,
        size: body.size?,
        bold: body.bold,
        italic: body.italic,
        underline: body.underline,
        strike: false,
        colour: if let Some(ShapeColour::Rgb(rgb)) = body.colour { rgb } else { 0 },
    })
}

/// `algn` or `anchor` of a text body as `textHAlign` or `textVAlign` calls it.
fn shape_side(side: &str) -> Option<String> {
    Some(match side { "l" => "left", "r" => "right", "ctr" => "center", "t" => "top", "b" => "bottom", "just" => "justify", "dist" => "distributed", _ => return None }.to_owned())
}

/// The font of the first text of a legacy drawing's `textbox`: its `font` element, and the `b`, `i`, `u` and `s` around or
/// in it. The font this program writes for a control without one has the colour `auto`, and is none.
fn vml_font(textbox: &Node) -> Option<ControlFont> {
    /// Whether `node` holds text, after its elements down to the first text went to `path`.
    fn first_text<'a>(node: &'a Node, path: &mut Vec<&'a Node>) -> bool {
        path.push(node);
        if !node.text.trim_ascii().is_empty() || node.children.iter().any(|child| first_text(child, path)) {
            return true;
        }
        path.pop();
        false
    }
    let mut path = Vec::new();
    first_text(textbox, &mut path);
    let has = |name: &str| path.iter().any(|node| node.local.eq_ignore_ascii_case(name));
    let font = path.iter().rev().find(|node| node.local.eq_ignore_ascii_case("font"))?;
    let colour = font.attribute("color").unwrap_or_default().trim();
    if colour == "auto" {
        return None;
    }
    // Twentieths of a point.
    let size = font.attribute("size").and_then(|size| size.trim().parse::<i64>().ok()).filter(|size| (20..=8180).contains(size))?;
    Some(ControlFont {
        face: font.attribute("face").filter(|face| !face.trim().is_empty())?.to_owned(),
        size: size * 5,
        bold: has("b"),
        italic: has("i"),
        underline: has("u"),
        strike: has("s"),
        colour: colour.strip_prefix('#').filter(|hex| hex.len() == 6).and_then(|hex| u32::from_str_radix(hex, 16).ok()).unwrap_or(0),
    })
}

/// How an object follows its cells, as a drawing's `editAs` says it.
fn with_cells(moves: bool, sizes: bool) -> Option<String> {
    match (moves, sizes) {
        (true, true) => None,
        (true, false) => Some("oneCell".into()),
        (false, _) => Some("absolute".into()),
    }
}

/// The Forms control that a legacy drawing's `shape` with the client data `data` states; `None` for any other object.
fn vml_form_control(shape: &Node, data: &Node, id: u32, caption: Option<&str>, hidden: bool) -> Option<FormControl> {
    let kind = match data.attribute("ObjectType")? {
        "Checkbox" => "CheckBox",
        kind @ ("Button" | "Radio" | "List" | "Drop" | "Scroll" | "Spin" | "GBox" | "Label") => kind,
        _ => return None,
    };
    let text = |name: &str| vml_text(data, name);
    let number = |name: &str| text(name).and_then(|text| text.parse::<i64>().ok());
    let flag = |name: &str| vml_flag(data, name);
    let (anchor, edit_as) = vml_place(data)?;
    // Excel names the shape in `id` when `o:spid` holds the identifier, and otherwise calls it by its kind and number.
    let name = shape
        .attribute("o:spid")
        .and(shape.attribute("id"))
        .map(|name| String::from_utf16_lossy(&super::strings::decode(name)))
        .unwrap_or_else(|| {
            let kind = match kind {
                "CheckBox" => "Check Box",
                "Radio" => "Option Button",
                "List" => "List Box",
                "Drop" => "Drop Down",
                "Scroll" => "Scroll Bar",
                "Spin" => "Spinner",
                "GBox" => "Group Box",
                kind => kind,
            };
            format!("{kind} {}", id % 1024)
        });
    Some(FormControl {
        id,
        name,
        anchor,
        edit_as,
        kind: kind.to_owned(),
        caption: caption.filter(|_| matches!(kind, "Button" | "CheckBox" | "Radio" | "GBox" | "Label")).map(str::to_owned),
        hidden,
        checked: match text("Checked").as_deref() {
            Some("1") => Some("Checked".into()),
            Some("2") => Some("Mixed".into()),
            _ => None,
        },
        link: text("FmlaLink"),
        range: text("FmlaRange"),
        value: number("Val"),
        min: number("Min"),
        max: number("Max"),
        increment: number("Inc"),
        page: number("Page"),
        selected: number("Sel"),
        drop_lines: number("DropLines"),
        horizontal: flag("Horiz"),
        flat: flag("NoThreeD") || flag("NoThreeD2"),
        macro_name: text("FmlaMacro"),
        prints: data.child("PrintObject").is_none() || flag("PrintObject"),
        locked: data.child("Locked").is_none() || flag("Locked"),
        disabled: flag("Disabled"),
        description: shape.attribute("alt").map(str::to_owned),
        lock_aspect: false,
        look: ControlLook {
            font: None,
            across: text("TextHAlign").map(|side| side.to_ascii_lowercase()),
            down: text("TextVAlign").map(|side| side.to_ascii_lowercase()),
        },
        list: ControlList {
            items: data.children.iter().filter(|child| child.local == "ListItem").map(|item| item.text.clone()).collect(),
            choice: text("SelType").map(|kind| kind.to_ascii_lowercase()).filter(|kind| several(kind)),
            chosen: text("MultiSel").map(|chosen| numbers(&chosen)).unwrap_or_default(),
        },
    })
}

/// The first element of the part `part` as a tree.
pub(super) fn xml_tree(xml: &crate::xml::XmlPart) -> Option<Node> {
    let mut events = Events::new(xml);
    loop {
        match events.next().ok()?? {
            XmlEvent::Start(element) => return tree(&mut events, element).ok(),
            _ => continue,
        }
    }
}

pub(super) fn part_tree(package: &Package, part: &str) -> Option<Node> {
    let xml = read_xml(package, part).ok()?;
    xml_tree(&xml)
}

fn descendant<'a>(node: &'a Node, local: &str) -> Option<&'a Node> {
    node.children.iter().find_map(|c| if c.local == local { Some(c) } else { descendant(c, local) })
}

fn resolved(relationships: Option<&crate::opc::Relationships>, id: Option<&str>) -> Option<String> {
    relationships?
        .items()
        .iter()
        .find(|r| Some(r.id.as_str()) == id && r.mode == crate::opc::TargetMode::Internal)?
        .resolved
        .clone()
}

/// The shapes of the drawing Excel caches for a SmartArt frame (dc-zjsg.9): its data part names the diagram
/// drawing (`dsp:dataModelExt relId`, a relationship of the sheet's drawing), whose `dsp:spTree` holds ordinary
/// DrawingML shapes placed in the frame's space.
fn diagram_shapes(package: &Package, relationships: Option<&crate::opc::Relationships>, frame: &Shape) -> Option<Vec<Shape>> {
    let data = part_tree(package, &resolved(relationships, frame.source_part.as_deref())?)?;
    let id = descendant(&data, "dataModelExt")?.attribute("relId")?;
    let drawing = part_tree(package, &resolved(relationships, Some(id))?)?;
    let tree = descendant(&drawing, "spTree")?;
    Some(tree.children.iter().filter_map(|child| object_shape(child, frame.anchor)).collect())
}

/// The sheet's objects stored outside its drawing: OLE objects (dc-zjsg.9) as pictures, legacy form controls
/// (dc-zjsg.8), and ActiveX controls as pictures of the image Excel stores for them; all kept as stored.
fn sheet_objects(package: &Package, sheet_part: &str) -> (Vec<Shape>, Vec<FormControl>, Vec<Shape>) {
    let relationships = package.relationships_of(Some(sheet_part));
    let none = || (Vec::new(), Vec::new(), Vec::new());
    if !relationships.is_some_and(|r| {
        r.items().iter().any(|i| {
            i.kind.ends_with("/oleObject") || i.kind.ends_with("/package") || i.kind.ends_with("/ctrlProp") || i.kind.ends_with("/control")
        })
    }) {
        return none();
    }
    let (objects, controls) = sheet_object_nodes(package, sheet_part);
    let legacy = Legacy { shapes: vml_controls(package, sheet_part), relationships: vml_relationships(package, sheet_part) };
    let (form, mut active_x) = controls.map_or((Vec::new(), Vec::new()), |c| form_controls(package, relationships, &c, &legacy));
    for shape in &mut active_x {
        shape.hidden = legacy.shapes.iter().any(|own| own.id == shape.id && own.hidden);
    }
    (objects.map_or_else(Vec::new, |o| ole_objects(package, relationships, &o, &legacy)), form, active_x)
}

/// What a sheet's legacy drawing holds. Files that Excel 2007 wrote say only there where an embedded object or an ActiveX
/// control stands and what it looks like.
struct Legacy<'a> {
    shapes: Vec<VmlControl>,
    relationships: Option<&'a crate::opc::Relationships>,
}

impl Legacy<'_> {
    fn picture(
        &self,
        package: &Package,
        id: u32,
        name: String,
        media: &mut std::collections::BTreeMap<String, PictureMedia>,
    ) -> Option<Shape> {
        self.shapes.iter().find(|own| own.id == id)?.picture(package, self.relationships, name, media)
    }
}

fn sheet_object_nodes(package: &Package, sheet_part: &str) -> (Option<Node>, Option<Node>) {
    let Ok(xml) = read_xml(package, sheet_part) else { return (None, None) };
    let mut events = Events::new(&xml);
    let (mut objects, mut controls) = (None, None);
    while let Ok(Some(event)) = events.next() {
        if let XmlEvent::Start(element) = event {
            match element.name.local.as_str() {
                "sheetData" => {
                    if events.skip().is_err() {
                        return (None, None);
                    }
                }
                "oleObjects" => objects = tree(&mut events, element).ok(),
                "controls" => controls = tree(&mut events, element).ok(),
                _ => {}
            }
        }
    }
    (objects, controls)
}

/// SpreadsheetML's `control@name` is the code name. A separate DrawingML or VML
/// shape name identifies the object in Excel's Shapes and OLEObjects collections.
pub(super) fn active_x_controls(package: &Package, sheet_part: &str) -> Vec<super::SheetActiveXControl> {
    const CONTROL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/control";
    const ACTIVE_X: &str = "http://schemas.microsoft.com/office/2006/activeX";
    const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let Some(relationships) = package.relationships_of(Some(sheet_part)) else { return Vec::new() };
    let parts: std::collections::BTreeMap<_, _> = relationships
        .items()
        .iter()
        .filter(|item| item.kind == CONTROL && item.mode == crate::TargetMode::Internal)
        .filter_map(|item| Some((item.id.as_str(), item.resolved.as_deref()?)))
        .collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let (_, controls) = sheet_object_nodes(package, sheet_part);
    let Some(controls) = controls else { return Vec::new() };
    let shapes = vml_controls(package, sheet_part);
    controls.children.iter().filter_map(|node| {
        let control = if node.local == "AlternateContent" {
            node.children.iter().find_map(|branch| branch.child("control"))?
        } else {
            node
        };
        if control.local != "control" {
            return None;
        }
        let name = control.attribute("name")?;
        let id = control.number("shapeId").and_then(|id| u32::try_from(id).ok()).unwrap_or_default();
        let part = parts.get(control.attribute("r:id")?)?;
        let (class_id, state) = (|| {
            let xml = package.read_xml(part).ok()?;
            let mut reader = xml.reader();
            while let Some(event) = reader.next_event().ok()? {
                if let XmlEvent::Start(root) = event {
                    if !root.name.is(ACTIVE_X, "ocx") {
                        return None;
                    }
                    let class = root.attributes.iter().find(|attr| attr.name.is(ACTIVE_X, "classid"));
                    let state = root.attributes.iter().find(|attr| attr.name.is(RELATIONSHIPS, "id"));
                    return Some((class.map(|attr| attr.value.clone()), state.map(|attr| attr.value.clone())));
                }
            }
            None
        })()
        .unwrap_or_default();
        let data = state.and_then(|id| {
            let own = package.relationships_of(Some(part))?;
            let binary = own.items().iter().find(|item| item.id == id)?.resolved.clone()?;
            Some((package.read_part(&binary).ok()?, binary))
        });
        let (data, data_part) = data.unzip();
        let properties = control.child("controlPr");
        let text = |name: &str| properties.and_then(|own| own.attribute(name)).unwrap_or_default().to_owned();
        let legacy = shapes.iter().find(|own| own.id == id);
        let place = legacy.and_then(|own| own.place.as_ref()).filter(|_| properties.is_none());
        let text = |name: &str, legacy: fn(&VmlPlace) -> &Option<String>| match place {
            Some(place) => legacy(place).clone().unwrap_or_default(),
            None => text(name),
        };
        let anchor = properties.and_then(|own| own.child("anchor")).map(|anchor| ChartAnchor::TwoCell {
            from: anchor.child("from").map(point).unwrap_or_default(),
            to: anchor.child("to").map(point).unwrap_or_default(),
        });
        Some(super::SheetActiveXControl {
            id,
            hidden: legacy.is_some_and(|own| own.hidden),
            name: name.to_owned(),
            class_id,
            data,
            data_part,
            linked_cell: text("linkedCell", |own| &own.linked_cell),
            list_fill_range: text("listFillRange", |own| &own.list_fill_range),
            prints: match place {
                Some(place) => place.prints,
                None => properties.is_none_or(|own| own.attribute("print").is_none() || own.flag("print")),
            },
            auto_load: properties.is_some_and(|own| own.flag("autoLoad")),
            anchor: anchor.or(place.map(|own| own.anchor)),
            edit_as: match (properties.and_then(|own| own.child("anchor")), place) {
                (Some(anchor), _) => with_cells(anchor.flag("moveWithCells"), anchor.flag("sizeWithCells")),
                (None, place) => place.and_then(|own| own.edit_as.clone()),
            },
        })
    }).collect()
}

/// The element `local` in the alternatives of `item`, one with `properties` before one without.
fn alternative<'a>(item: &'a Node, local: &str, properties: &str) -> Option<&'a Node> {
    let branches = item.children.iter().filter(|branch| branch.local == "Choice" || branch.local == "Fallback");
    branches.flat_map(|branch| branch.children.iter()).filter(|own| own.local == local).max_by_key(|own| own.child(properties).is_some())
}

/// The anchored `control`s of a worksheet's `controls`: a form control from its ctrlProp part, an ActiveX control
/// (its relationship names an ActiveX part) as a kept picture of its `controlPr` image, else of the legacy drawing's.
fn form_controls(package: &Package, relationships: Option<&crate::opc::Relationships>, controls: &Node, legacy: &Legacy<'_>) -> (Vec<FormControl>, Vec<Shape>) {
    let (mut kept, mut kept_there) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    let (mut form, mut active_x) = (Vec::new(), Vec::new());
    for item in &controls.children {
        let control = match item.local.as_str() {
            "AlternateContent" => alternative(item, "control", "controlPr"),
            "control" => Some(item),
            _ => None,
        };
        let Some(control) = control else { continue };
        let Some(id) = control.number("shapeId").and_then(|v| u32::try_from(v).ok()) else { continue };
        let name = control.attribute("name").unwrap_or_default().to_owned();
        let relationship = relationships.and_then(|r| r.items().iter().find(|i| Some(i.id.as_str()) == control.attribute("r:id")));
        let is_active_x = relationship.is_some_and(|r| r.kind.ends_with("/control"));
        let Some(properties) = control.child("controlPr") else {
            if is_active_x && let Some(mut shape) = legacy.picture(package, id, name, &mut kept_there) {
                shape.kept = Some("ActiveX control".into());
                active_x.push(shape);
            }
            continue;
        };
        let Some(anchor) = properties.child("anchor") else { continue };
        let position = ChartAnchor::TwoCell {
            from: anchor.child("from").map(point).unwrap_or_default(),
            to: anchor.child("to").map(point).unwrap_or_default(),
        };
        if is_active_x {
            let mut shape = Shape::new(id, name, ShapeKind::Picture, position);
            shape.kept = Some("ActiveX control".into());
            shape.edit_as = with_cells(anchor.flag("moveWithCells"), anchor.flag("sizeWithCells"));
            shape.prints = !matches!(properties.attribute("print"), Some("0" | "false"));
            shape.picture = properties.attribute("r:id").map(str::to_owned);
            shape.media = Some(ShapePicture::default());
            resolve_media(package, relationships, &mut shape, &mut kept);
            active_x.push(shape);
            continue;
        }
        let Some(part) = relationship.filter(|r| r.kind.ends_with("/ctrlProp")).and_then(|r| r.resolved.clone()) else { continue };
        let Some(pr) = part_tree(package, &part) else { continue };
        let number = |name: &str| pr.number(name);
        form.push(FormControl {
            id,
            name,
            anchor: position,
            edit_as: with_cells(anchor.flag("moveWithCells"), anchor.flag("sizeWithCells")),
            kind: pr.attribute("objectType").unwrap_or("Button").to_owned(),
            caption: None,
            hidden: false,
            checked: pr.attribute("checked").map(str::to_owned),
            link: pr.attribute("fmlaLink").map(str::to_owned),
            range: pr.attribute("fmlaRange").map(str::to_owned),
            value: number("val"),
            min: number("min"),
            max: number("max"),
            increment: number("inc"),
            page: number("page"),
            selected: number("sel"),
            drop_lines: number("dropLines"),
            horizontal: pr.flag("horiz"),
            flat: pr.flag("noThreeD"),
            macro_name: properties.attribute("macro").map(str::to_owned),
            prints: !matches!(properties.attribute("print"), Some("0" | "false")),
            locked: !matches!(properties.attribute("locked"), Some("0" | "false")),
            disabled: properties.flag("disabled"),
            description: properties.attribute("altText").map(str::to_owned),
            lock_aspect: false,
            look: ControlLook {
                font: None,
                across: pr.attribute("textHAlign").map(str::to_ascii_lowercase),
                down: pr.attribute("textVAlign").map(str::to_ascii_lowercase),
            },
            list: ControlList {
                items: pr.child("itemLst").into_iter().flat_map(|list| &list.children)
                    .filter_map(|item| item.attribute("val")).map(str::to_owned).collect(),
                choice: pr.attribute("seltype").map(str::to_ascii_lowercase).filter(|kind| several(kind)),
                chosen: pr.attribute("multiSel").map(numbers).unwrap_or_default(),
            },
        });
    }
    (form, active_x)
}

/// The anchored `oleObject`s of a worksheet's `oleObjects` (dc-zjsg.9), each as a picture of the image Excel stores
/// for it (its `objectPr r:id`, a relationship of the sheet, else the legacy drawing's), kept as stored.
fn ole_objects(package: &Package, relationships: Option<&crate::opc::Relationships>, objects: &Node, legacy: &Legacy<'_>) -> Vec<Shape> {
    let (mut kept, mut kept_there) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    let mut out = Vec::new();
    for item in &objects.children {
        let object = match item.local.as_str() {
            "AlternateContent" => alternative(item, "oleObject", "objectPr"),
            "oleObject" => Some(item),
            _ => None,
        };
        let Some(object) = object else { continue };
        let Some(id) = object.number("shapeId").and_then(|v| u32::try_from(v).ok()) else { continue };
        let name = format!("Object {}", id.saturating_sub(1024));
        let Some(properties) = object.child("objectPr") else {
            if let Some(mut shape) = legacy.picture(package, id, name, &mut kept_there) {
                shape.kept = Some("OLE object".into());
                shape.description = object.attribute("progId").map(str::to_owned);
                out.push(shape);
            }
            continue;
        };
        let Some(anchor) = properties.child("anchor") else { continue };
        let position = ChartAnchor::TwoCell {
            from: anchor.child("from").map(point).unwrap_or_default(),
            to: anchor.child("to").map(point).unwrap_or_default(),
        };
        let mut shape = Shape::new(id, name, ShapeKind::Picture, position);
        shape.kept = Some("OLE object".into());
        shape.edit_as = with_cells(anchor.flag("moveWithCells"), anchor.flag("sizeWithCells"));
        shape.prints = !matches!(properties.attribute("print"), Some("0" | "false"));
        shape.picture = properties.attribute("r:id").map(str::to_owned);
        shape.media = Some(ShapePicture::default());
        shape.description = object.attribute("progId").map(str::to_owned);
        resolve_media(package, relationships, &mut shape, &mut kept);
        out.push(shape);
    }
    out
}

/// The `cNvPr id` and `name` of the object an anchor holds.
/// The relationship of a chart to the shapes that lie in it.
pub(crate) const CHART_SHAPES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartUserShapes";

/// The shapes that lie in the chart of `chart_part`.
pub(super) fn chart_shapes(package: &Package, chart_part: &str) -> Vec<ChartShape> {
    let Some(part) = package.relationships_of(Some(chart_part)).and_then(|related| {
        let held = related.items().iter().find(|item| item.kind == CHART_SHAPES && item.mode == crate::opc::TargetMode::Internal);
        held?.resolved.clone()
    }) else {
        return Vec::new();
    };
    let Some(root) = part_tree(package, &part) else { return Vec::new() };
    let relationships = package.relationships_of(Some(&part));
    let mut kept = std::collections::BTreeMap::new();
    let corner = |node: &Node| {
        let side = |name: &str| {
            let value = node.child(name)?.text.trim().parse::<f64>().ok().filter(|value| value.is_finite())?;
            Some((value * 1_000_000.0).round() as i64)
        };
        Some((side("x")?, side("y")?))
    };
    let anchors = root.children.iter().flat_map(|child| match alternate_content_branch(child) {
        Some(branch) if child.local == "AlternateContent" => branch.children.iter().collect(),
        _ => vec![child],
    });
    anchors.filter_map(|anchor| {
        let from = corner(anchor.child("from")?)?;
        let to = match anchor.local.as_str() {
            "relSizeAnchor" => {
                let (x, y) = corner(anchor.child("to")?)?;
                ChartShapeEnd::Corner(x, y)
            }
            "absSizeAnchor" => {
                let size = anchor.child("ext")?;
                ChartShapeEnd::Size(size.number("cx")?, size.number("cy")?)
            }
            _ => return None,
        };
        let object = anchor.children.iter().find(|child| !matches!(child.local.as_str(), "from" | "to" | "ext"))?;
        let object = alternate_branch(object).unwrap_or(object);
        let mut shape = object_shape(object, ChartAnchor::Absolute { x: 0, y: 0, width: 0, height: 0 })?;
        resolve_media(package, relationships, &mut shape, &mut kept);
        Some(ChartShape { from, to, shape, made: false })
    }).collect()
}

fn identity(node: &Node) -> Option<(u32, String)> {
    if node.local == "cNvPr" {
        return Some((node.attribute("id")?.parse().ok()?, node.attribute("name").unwrap_or_default().to_owned()));
    }
    node.children.iter().find_map(identity)
}

fn read_drawing(package: &Package, part: &str) -> Result<SheetShapes, LoadError> {
    let xml = super::identities::distinct(read_xml(package, part)?);
    let mut events = Events::new(&xml);
    events.root(
        SPREADSHEET_DRAWING,
        "wsDr",
        "the document element is not a spreadsheet drawing",
    )?;
    let mut read = SheetShapes::default();
    loop {
        let start = match events.next()? {
            Some(XmlEvent::Start(element)) => element,
            Some(XmlEvent::Text(_)) => continue,
            Some(XmlEvent::End(_)) => break,
            None => return Err(events.invalid("the part ends inside wsDr")),
        };
        if !matches!(
            start.name.local.as_str(),
            "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor"
        ) {
            // A block with a fallback around whole anchors: say what its first branch holds.
            let label = if start.name.local == "AlternateContent" {
                let block = tree(&mut events, start)?;
                // Whole anchors in a block with a fallback (Excel writes a shape with an effect
                // it added later, a form control, a slicer or a chartex frame this way): the
                // branch Excel reads gives the anchors, read as any other.
                if let Some(branch) = alternate_content_branch(&block) {
                    if branch.children.iter().any(is_anchor) {
                        // Ink is drawn from the Fallback Excel writes beside it, its picture (dc-zjsg.9).
                        let fallback = block.child("Fallback").filter(|f| f.children.iter().any(is_anchor));
                        let (taken, kept) = match fallback {
                            Some(fallback) if descendant(branch, "contentPart").is_some() => (fallback, Some("ink")),
                            _ => (branch, None),
                        };
                        for anchor in taken.children.iter().filter(|c| is_anchor(c)) {
                            read.layers.extend(identity(anchor));
                            match anchor_shape(anchor) {
                                Anchored::Shape(mut shape) => {
                                    if kept.is_some() {
                                        shape.kept = kept.map(str::to_owned);
                                    }
                                    if let Some(fallback) = fallback {
                                        linear_equations(&mut shape, fallback);
                                    }
                                    read.shapes.push(shape)
                                }
                                Anchored::Chart => {}
                                Anchored::Unread(label) => {
                                    read.unread += 1;
                                    *read.unread_by.entry(label).or_default() += 1;
                                }
                            }
                        }
                        continue;
                    }
                }
                let held = block
                    .child("Choice")
                    .and_then(|c| c.children.first())
                    .and_then(|anchor| {
                        anchor.children.iter().find(|c| {
                            !matches!(
                                c.local.as_str(),
                                "from" | "to" | "pos" | "ext" | "clientData"
                            )
                        })
                    })
                    .map_or("nothing".to_owned(), |held| match held.local.as_str() {
                        "graphicFrame" => held
                            .child("graphic")
                            .and_then(|g| g.child("graphicData"))
                            .and_then(|d| d.attribute("uri"))
                            .map_or("graphicFrame", |uri| uri.rsplit('/').next().unwrap_or(uri))
                            .to_owned(),
                        other => other.to_owned(),
                    });
                format!("AlternateContent ({held})")
            } else {
                let label = start.name.local.as_str().to_owned();
                events.skip()?;
                label
            };
            read.unread += 1;
            *read.unread_by.entry(label).or_default() += 1;
            continue;
        }
        let anchor = tree(&mut events, start)?;
        read.layers.extend(identity(&anchor));
        match anchor_shape(&anchor) {
            Anchored::Shape(shape) => read.shapes.push(shape),
            Anchored::Chart => {}
            Anchored::Unread(label) => {
                read.unread += 1;
                *read.unread_by.entry(label).or_default() += 1;
            }
        }
    }
    Ok(read)
}

/// The largest media part whose bytes the model keeps.
const MEDIA_LIMIT: u64 = 32 * 1024 * 1024;

/// Fills in the media of a picture (and of a group's pictures) from the parts the drawing's relationships name.
fn resolve_media(
    package: &Package,
    relationships: Option<&crate::opc::Relationships>,
    shape: &mut Shape,
    kept: &mut std::collections::BTreeMap<String, PictureMedia>,
) {
    for child in &mut shape.children {
        resolve_media(package, relationships, child, kept);
    }
    // Until here the address holds the relationship's id.
    shape.link = shape.link.take().and_then(|link| {
        let held = relationships?.items().iter().find(|r| Some(&r.id) == link.address.as_ref())?;
        Some(ShapeLink::of_target(&held.target, link.tip))
    });
    let Some(media) = shape.media.as_mut() else {
        return;
    };
    let mut find = |id: &Option<String>| -> Option<PictureMedia> {
        let target = relationships?
            .items()
            .iter()
            .find(|r| Some(r.id.as_str()) == id.as_deref() && r.mode == crate::opc::TargetMode::Internal)?
            .resolved
            .clone()?;
        if let Some(found) = kept.get(&target) {
            return Some(found.clone());
        }
        let part = package.part(&target)?;
        let size = part.size();
        let bytes = if size <= MEDIA_LIMIT { package.read_part(&target).ok()? } else { Vec::new() };
        let content_type = package.content_types().of(&target).unwrap_or("application/octet-stream").to_owned();
        let found = PictureMedia { part: target.clone(), content_type, size, bytes: bytes.into() };
        kept.insert(target, found.clone());
        Some(found)
    };
    media.image = find(&shape.picture);
    media.svg = find(&shape.picture_svg);
    // Until here `link` holds the relationship's id.
    media.link = media.link.take().and_then(|id| {
        let link = relationships?.items().iter().find(|r| r.id == id && r.mode == crate::opc::TargetMode::External)?;
        Some(link.target.clone())
    });
}

/// The equations in a text (`a14:m`). Each one's line of text is its letters until [`linear_equations`] finds a better one.
fn equations(body: &Node) -> Vec<ShapeEquation> {
    fn letters(node: &Node) -> String {
        if node.local == "t" { node.text.clone() } else { node.children.iter().map(letters).collect() }
    }
    let mut out = Vec::new();
    for (paragraph, p) in body.children.iter().filter(|p| p.local == "p").enumerate() {
        let mut at = 0;
        for child in &p.children {
            let markup = child.children.iter().find(|m| child.local == "m" && matches!(m.local.as_str(), "oMathPara" | "oMath"));
            if let Some(markup) = markup {
                // The first run's letters: its `a:rPr`, not the `m:rPr` beside it.
                let look = |own: &dyn Fn(&Node) -> bool| find_node(markup, &|node| node.local == "rPr" && own(node));
                out.push(ShapeEquation {
                    paragraph,
                    at,
                    markup: drawing_node(markup),
                    linear: letters(markup),
                    size: look(&|node| node.number("sz").is_some()).and_then(|node| node.number("sz")).filter(|size| (100..=400_000).contains(size)),
                    colour: look(&|node| node.child("solidFill").is_some()).and_then(|node| colour(node.child("solidFill")?)),
                });
            }
            at += child_text(child).len();
        }
    }
    out
}

fn find_node<'a>(node: &'a Node, wanted: &dyn Fn(&Node) -> bool) -> Option<&'a Node> {
    if wanted(node) { Some(node) } else { node.children.iter().find_map(|child| find_node(child, wanted)) }
}

/// The text that `child` gives its paragraph.
fn child_text(child: &Node) -> String {
    match child.local.as_str() {
        "r" | "fld" => child.child("t").map(|t| t.text.clone()).unwrap_or_default(),
        "br" => "\u{b}".to_owned(),
        _ => String::new(),
    }
}

/// The text of each paragraph.
fn paragraph_texts(body: &Node) -> Vec<String> {
    body.children.iter().filter(|p| p.local == "p").map(|p| p.children.iter().map(child_text).collect()).collect()
}

/// Give the equations of `shape`, and of the shapes in it, the line of text that `fallback` has in their places: the same
/// objects, with the equations written among the words.
fn linear_equations(shape: &mut Shape, fallback: &Node) {
    for child in &mut shape.children {
        linear_equations(child, fallback);
    }
    if shape.equations.is_empty() {
        return;
    }
    let id = i64::from(shape.id);
    let own = find_node(fallback, &|node| {
        node.local == "sp" && node.child("nvSpPr").and_then(|n| n.child("cNvPr")).and_then(|n| n.number("id")) == Some(id)
    });
    let Some(body) = own.and_then(|own| own.child("txBody")) else { return };
    let texts = shape.text.as_deref().unwrap_or_default();
    let written = paragraph_texts(body);
    if written.len() != texts.len() {
        return;
    }
    for (index, (text, written)) in texts.iter().zip(&written).enumerate() {
        let mut held: Vec<&mut ShapeEquation> = shape.equations.iter_mut().filter(|own| own.paragraph == index).collect();
        let places: Vec<(usize, &str)> = held.iter().map(|own| (own.at, own.linear.as_str())).collect();
        if let Some(lines) = between_words(text, &places, written).map(|lines| lines.into_iter().map(str::to_owned).collect::<Vec<_>>()) {
            for (own, line) in held.iter_mut().zip(lines) {
                own.linear = line;
            }
        }
    }
}

/// What `written` has at `places` of `text`, where all else in it is `text`. `None` when it isn't, or when two places have
/// nothing between them. Beside each place are the letters of its equation: they tell which `+` of `1+2+3` stands between
/// the equations `1+2` and `3`, and `None` when they do not.
fn between_words<'a>(text: &str, places: &[(usize, &str)], written: &'a str) -> Option<Vec<&'a str>> {
    let (&(first, _), &(last, _)) = (places.first()?, places.last()?);
    let bare = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let mut rest = written.strip_prefix(text.get(..first)?)?.strip_suffix(text.get(last..)?)?;
    let mut out = Vec::new();
    for pair in places.windows(2) {
        let words = text.get(pair[0].0..pair[1].0).filter(|words| !words.is_empty())?;
        let ends: Vec<usize> = (0..rest.len()).filter(|at| rest.is_char_boundary(*at) && rest[*at..].starts_with(words)).collect();
        let end = match ends[..] {
            [end] => end,
            _ => ends.into_iter().find(|end| bare(&rest[..*end]) == bare(pair[0].1))?,
        };
        out.push(&rest[..end]);
        rest = &rest[end + words.len()..];
    }
    out.push(rest);
    out.iter().all(|line| !line.is_empty()).then_some(out)
}

fn drawing_node(node: &Node) -> DrawingNode {
    DrawingNode {
        local: node.local.clone(),
        attributes: node.attributes.clone(),
        text: node.text.clone(),
        children: node.children.iter().map(drawing_node).collect(),
    }
}

enum Anchored {
    Shape(Shape),
    Chart,
    Unread(String),
}

pub(super) fn point(node: &Node) -> DrawingPoint {
    let value = |name: &str| {
        node.child(name)
            .and_then(|c| c.text.trim().parse::<i64>().ok())
            .unwrap_or(0)
    };
    DrawingPoint {
        column: u32::try_from(value("col")).unwrap_or(0),
        column_offset: value("colOff"),
        row: u32::try_from(value("row")).unwrap_or(0),
        row_offset: value("rowOff"),
    }
}

fn anchor_shape(anchor: &Node) -> Anchored {
    let position = match anchor.local.as_str() {
        "twoCellAnchor" => ChartAnchor::TwoCell {
            from: anchor.child("from").map(point).unwrap_or_default(),
            to: anchor.child("to").map(point).unwrap_or_default(),
        },
        "oneCellAnchor" => ChartAnchor::OneCell {
            from: anchor.child("from").map(point).unwrap_or_default(),
            width: anchor
                .child("ext")
                .and_then(|e| e.number("cx"))
                .unwrap_or(0),
            height: anchor
                .child("ext")
                .and_then(|e| e.number("cy"))
                .unwrap_or(0),
        },
        _ => ChartAnchor::Absolute {
            x: anchor.child("pos").and_then(|e| e.number("x")).unwrap_or(0),
            y: anchor.child("pos").and_then(|e| e.number("y")).unwrap_or(0),
            width: anchor
                .child("ext")
                .and_then(|e| e.number("cx"))
                .unwrap_or(0),
            height: anchor
                .child("ext")
                .and_then(|e| e.number("cy"))
                .unwrap_or(0),
        },
    };
    let Some(object) = anchor.children.iter().find(|c| {
        !matches!(
            c.local.as_str(),
            "from" | "to" | "pos" | "ext" | "clientData"
        )
    }) else {
        return Anchored::Unread("empty anchor".into());
    };
    // A block with a fallback around the object (Excel writes a shape with an effect it adds
    // later, a slicer, a timeline, a chartex frame this way): read the branch Excel reads. The
    // saved part is never rewritten from what is read here, so an untouched save keeps the block.
    let mut kept = None;
    let fallback = object.child("Fallback").filter(|_| object.local == "AlternateContent");
    let object = match alternate_branch(object) {
        // Ink inside an anchor: its Fallback picture (dc-zjsg.9).
        Some(chosen) if chosen.local == "contentPart" => match object.child("Fallback").and_then(|f| f.children.first()) {
            Some(fallback) => {
                kept = Some("ink");
                fallback
            }
            None => chosen,
        },
        Some(chosen) => chosen,
        None => object,
    };
    if object.local == "graphicFrame" && is_chart_frame(object) {
        return Anchored::Chart;
    }
    // A SmartArt frame: a group whose children are read from the drawing Excel caches for it (`read_shapes`).
    if object.local == "graphicFrame"
        && let Some(ids) = object.child("graphic").and_then(|g| g.child("graphicData")).filter(|d| d.attribute("uri") == Some(DIAGRAM)).and_then(|d| d.child("relIds"))
        && let Some(identity) = object.child("nvGraphicFramePr").and_then(|n| n.child("cNvPr"))
        && let Some(id) = identity.number("id").and_then(|v| u32::try_from(v).ok())
    {
        let mut shape = Shape::new(id, identity.attribute("name").unwrap_or_default().to_owned(), ShapeKind::Group, position);
        shape.hidden = identity.flag("hidden");
        if let Some(ext) = object.child("xfrm").and_then(|x| x.child("ext")) {
            shape.extent = (ext.number("cx").unwrap_or(0), ext.number("cy").unwrap_or(0));
            shape.child_extent = shape.extent;
        }
        shape.kept = Some("SmartArt".into());
        shape.source_part = ids.attribute("r:dm").map(str::to_owned);
        shape.edit_as = anchor.attribute("editAs").map(str::to_owned);
        return Anchored::Shape(shape);
    }
    // A slicer: `read_shapes` reads what it shows, or leaves it to the file.
    if object.local == "graphicFrame"
        && let Some(name) = object.child("graphic").and_then(|g| g.child("graphicData")).filter(|d| d.attribute("uri") == Some(super::slicers::FRAME))
            .and_then(|d| d.child("slicer")).and_then(|slicer| slicer.attribute("name"))
        && let Some(identity) = object.child("nvGraphicFramePr").and_then(|n| n.child("cNvPr"))
        && let Some(id) = identity.number("id").and_then(|v| u32::try_from(v).ok())
    {
        let mut shape = Shape::new(id, identity.attribute("name").unwrap_or_default().to_owned(), ShapeKind::Slicer, position);
        shape.hidden = identity.flag("hidden");
        shape.description = identity.attribute("descr").map(str::to_owned);
        if let Some((off, ext)) = object.child("xfrm").and_then(|x| x.child("off").zip(x.child("ext"))) {
            shape.offset = (off.number("x").unwrap_or(0), off.number("y").unwrap_or(0));
            shape.extent = (ext.number("cx").unwrap_or(0), ext.number("cy").unwrap_or(0));
        }
        shape.source_part = Some(name.to_owned());
        shape.edit_as = anchor.attribute("editAs").map(str::to_owned);
        (shape.prints, shape.locked) = (client_flag(anchor, "fPrintsWithSheet"), client_flag(anchor, "fLocksWithSheet"));
        return Anchored::Shape(shape);
    }
    let Some(mut shape) = object_shape(object, position) else {
        let label = match object.local.as_str() {
            "graphicFrame" => format!(
                "graphicFrame ({})",
                object
                    .child("graphic")
                    .and_then(|g| g.child("graphicData"))
                    .and_then(|d| d.attribute("uri"))
                    .map_or("no data", |uri| uri.rsplit('/').next().unwrap_or(uri))
            ),
            "sp" | "pic" | "cxnSp" | "grpSp" => format!("{} (not read)", object.local),
            // A block with a fallback: what its first branch holds (a shape with an effect the
            // fallback leaves out, a slicer or timeline frame, a content part).
            "AlternateContent" => {
                let held = object
                    .child("Choice")
                    .and_then(|c| c.children.first())
                    .map_or("nothing", |held| match held.local.as_str() {
                        "graphicFrame" => held
                            .child("graphic")
                            .and_then(|g| g.child("graphicData"))
                            .and_then(|d| d.attribute("uri"))
                            .map_or("graphicFrame", |uri| uri.rsplit('/').next().unwrap_or(uri)),
                        other => other,
                    });
                format!("AlternateContent ({held})")
            }
            other => other.to_owned(),
        };
        return Anchored::Unread(label);
    };
    shape.edit_as = anchor.attribute("editAs").map(str::to_owned);
    shape.kept = kept.map(str::to_owned);
    if let Some(fallback) = fallback {
        linear_equations(&mut shape, fallback);
    }
    (shape.prints, shape.locked) = (client_flag(anchor, "fPrintsWithSheet"), client_flag(anchor, "fLocksWithSheet"));
    Anchored::Shape(shape)
}

/// The namespace prefixes a `mc:Choice` may require and Excel understands (the producers' usual
/// prefixes: shape effects, drawing extensions, slicers, timelines, chartex, word-processing shapes).
fn understood_prefix(prefix: &str) -> bool {
    matches!(
        prefix,
        "a14" | "a15" | "a16" | "a1" | "wps" | "wpg" | "wp14" | "sle15" | "sle" | "tsle" | "xdr14"
            | "x14" | "x15" | "x12ac" | "v" | "w14" | "w15" | "cx" | "cx1" | "cx2" | "cx3" | "cx4"
            | "cx5" | "cx6" | "cx7" | "cx8" | "c14" | "c16" | "c16r2" | "c16r3" | "dgm14"
    )
}

/// The first object of the branch of an `mc:AlternateContent` block Excel takes: the `Choice`
/// whose required namespaces it understands, else the `Fallback`. `None` when `object` is not
/// such a block or the branch holds nothing.
fn alternate_branch(object: &Node) -> Option<&Node> {
    if object.local != "AlternateContent" {
        return None;
    }
    alternate_content_branch(object)?.children.first()
}

/// The branch of the `mc:AlternateContent` block `block` that Excel takes.
pub(super) fn alternate_content_branch(block: &Node) -> Option<&Node> {
    let choice = block.children.iter().find(|choice| {
        choice.local == "Choice"
            && choice
                .attribute("Requires")
                .is_none_or(|requires| requires.split_whitespace().all(understood_prefix))
    });
    choice.or_else(|| block.child("Fallback"))
}

fn is_anchor(node: &Node) -> bool {
    matches!(
        node.local.as_str(),
        "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor"
    )
}

fn is_chart_frame(frame: &Node) -> bool {
    frame
        .child("graphic")
        .and_then(|g| g.child("graphicData"))
        .and_then(|d| d.attribute("uri"))
        .is_some_and(|uri| uri == "http://schemas.openxmlformats.org/drawingml/2006/chart")
        || super::chartex::is_chartex_frame(frame)
}

fn object_shape(node: &Node, anchor: ChartAnchor) -> Option<Shape> {
    let (kind, non_visual, properties) = match node.local.as_str() {
        "sp" => (ShapeKind::Shape, "nvSpPr", "spPr"),
        "cxnSp" => (ShapeKind::Connector, "nvCxnSpPr", "spPr"),
        "pic" => (ShapeKind::Picture, "nvPicPr", "spPr"),
        "grpSp" => (ShapeKind::Group, "nvGrpSpPr", "grpSpPr"),
        _ => return None,
    };
    let non_visual = node.child(non_visual)?;
    let identity = non_visual.child("cNvPr")?;
    let mut shape = Shape::new(
        u32::try_from(identity.number("id")?).ok()?,
        identity.attribute("name").unwrap_or_default().to_owned(),
        kind,
        anchor,
    );
    shape.macro_name = node.attribute("macro").filter(|name| !name.is_empty()).map(str::to_owned);
    shape.locks_text = !matches!(node.attribute("fLocksText"), Some("0" | "false"));
    shape.text_link = node.attribute("textlink").filter(|_| kind == ShapeKind::Shape)
        .map(|link| link.trim_start_matches('=')).filter(|link| !link.is_empty()).map(str::to_owned);
    shape.hidden = identity.flag("hidden");
    shape.description = identity.attribute("descr").map(str::to_owned);
    shape.link = identity.child("hlinkClick").map(|link| ShapeLink {
        address: link.attribute("r:id").map(str::to_owned),
        location: None,
        tip: link.attribute("tooltip").map(str::to_owned),
    });
    shape.title = identity.attribute("title").map(str::to_owned);
    shape.decorative = identity.child("extLst").into_iter().flat_map(|list| &list.children)
        .filter_map(|ext| ext.child("decorative")).any(|own| own.flag("val"));
    shape.lock_aspect = non_visual.children.iter()
        .flat_map(|own| &own.children)
        .any(|locks| locks.local.ends_with("Locks") && locks.flag("noChangeAspect"));
    if kind == ShapeKind::Shape && non_visual.child("cNvSpPr").is_some_and(|p| p.flag("txBox")) {
        shape.kind = ShapeKind::TextBox;
    }
    if let Some(properties) = node.child(properties) {
        shape_properties(&mut shape, properties);
    }
    shape.style = node.child("style").map(style);
    // A shape filled with a picture holds its image as a picture does (dc-zjsg.9).
    if let ShapeFill::Picture(embed) = &shape.fill
        && kind != ShapeKind::Picture
    {
        let crop = node.child(properties).and_then(|p| p.child("blipFill")).and_then(|f| f.child("srcRect"));
        shape.picture = Some(embed.clone());
        shape.media = Some(ShapePicture {
            crop: crop.map_or([0; 4], |r| ["l", "t", "r", "b"].map(|side| r.number(side).unwrap_or(0))),
            ..Default::default()
        });
    }
    match kind {
        ShapeKind::Connector => {
            let connection = |name: &str| {
                non_visual
                    .child("cNvCxnSpPr")
                    .and_then(|p| p.child(name))
                    .and_then(|c| {
                        Some(ShapeConnection {
                            shape: u32::try_from(c.number("id")?).ok()?,
                            site: u32::try_from(c.number("idx")?).ok()?,
                        })
                    })
            };
            shape.begin = connection("stCxn");
            shape.end = connection("endCxn");
        }
        ShapeKind::Picture => {
            let blip = node.child("blipFill").and_then(|f| f.child("blip"));
            shape.picture = blip.and_then(|b| b.attribute("r:embed")).map(str::to_owned);
            shape.picture_svg = blip
                .and_then(|b| b.child("extLst"))
                .and_then(|l| l.children.iter().find_map(|e| e.child("svgBlip")))
                .and_then(|b| b.attribute("r:embed"))
                .map(str::to_owned);
            let crop = node.child("blipFill").and_then(|f| f.child("srcRect"));
            shape.media = Some(ShapePicture {
                link: blip.and_then(|b| b.attribute("r:link")).map(str::to_owned),
                crop: crop.map_or([0; 4], |r| ["l", "t", "r", "b"].map(|side| r.number(side).unwrap_or(0))),
                ..Default::default()
            });
        }
        ShapeKind::Group => {
            shape.children = node
                .children
                .iter()
                .filter_map(|child| {
                    // Excel writes a shape with an equation this way inside a group too.
                    let mut shape = object_shape(alternate_branch(child).unwrap_or(child), anchor)?;
                    if let Some(fallback) = child.child("Fallback").filter(|_| child.local == "AlternateContent") {
                        linear_equations(&mut shape, fallback);
                    }
                    Some(shape)
                })
                .collect();
        }
        _ => {}
    }
    if let Some(body) = node.child("txBody") {
        shape.body = text_body(body);
        let runs = rich_text_runs(body);
        (shape.body.other_parts, shape.body.runs) = (runs.is_none(), runs.unwrap_or_default());
        shape.text = Some(paragraph_texts(body));
        shape.equations = equations(body);
    }
    Some(shape)
}

/// The runs of a text, none where one font serves for all. `None` for a text with something in it that the model doesn't
/// keep: a field, a line break, an effect.
fn rich_text_runs(body: &Node) -> Option<Vec<Vec<ShapeTextRun>>> {
    let mut out = Vec::new();
    for paragraph in body.children.iter().filter(|p| p.local == "p") {
        let mut runs = Vec::new();
        for child in &paragraph.children {
            match child.local.as_str() {
                "pPr" | "endParaRPr" => continue,
                "r" => {}
                _ => return None,
            }
            if child.children.iter().any(|n| !matches!(n.local.as_str(), "rPr" | "t"))
                || child.children.iter().filter(|n| n.local == "t").count() != 1 { return None; }
            let plain = Node::default();
            let properties = child.child("rPr").unwrap_or(&plain);
            const KEPT: [&str; 17] = [
                "sz", "b", "i", "u", "strike", "cap", "baseline", "spc", "kern", "lang", "altLang", "dirty", "err", "smtClean", "noProof",
                "normalizeH", "kumimoji",
            ];
            if properties.attributes.iter().any(|(k, _)| !KEPT.contains(&k.as_str()))
                || properties.children.iter().any(|n| !matches!(n.local.as_str(), "solidFill" | "latin" | "ea" | "cs" | "sym") && !(n.local == "effectLst" && n.children.is_empty()))
                || ["solidFill", "latin"].iter().any(|one| properties.children.iter().filter(|n| n.local == *one).count() > 1) { return None; }
            let size = properties.number("sz").unwrap_or(calc_doc_model::DEFAULT_TEXT_SIZE);
            if !(100..=400_000).contains(&size) { return None; }
            let colour = match properties.child("solidFill") {
                Some(fill) => Some(colour(fill)?),
                None => None,
            };
            runs.push(ShapeTextRun {
                text: child.child("t")?.text.clone(), face: typeface(properties, "latin"), size, bold: properties.flag("b"),
                italic: properties.flag("i"), underline: properties.attribute("u") == Some("sng"), colour, look: run_look(properties),
            });
        }
        out.push(runs);
    }
    let mut runs = out.iter().flatten();
    let first = runs.next();
    if first.is_none_or(|first| runs.all(|run| run.same_style_as(first))) {
        out.clear();
    }
    Some(out)
}

/// The typeface that `properties` (`a:rPr`) names for `script`: `latin`, `ea`, `cs` or `sym`.
fn typeface(properties: &Node, script: &str) -> Option<String> {
    let face = properties.child(script)?.attribute("typeface")?;
    let kept = !face.is_empty() && !face.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'));
    kept.then(|| face.to_owned())
}

fn run_look(properties: &Node) -> calc_doc_model::RunLook {
    let text = |name: &str| properties.attribute(name).map(str::to_owned);
    calc_doc_model::RunLook {
        east_asian: typeface(properties, "ea"),
        complex: typeface(properties, "cs"),
        symbol: typeface(properties, "sym"),
        underline: text("u").filter(|line| !matches!(line.as_str(), "none" | "sng")),
        strike: text("strike"),
        caps: text("cap"),
        baseline: percent(properties, "baseline"),
        spacing: properties.number("spc"),
        kerning: properties.number("kern"),
    }
}

/// A share in thousandths of a percent, which newer files write as `30%`.
fn percent(node: &Node, name: &str) -> Option<i64> {
    match node.attribute(name)?.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok().map(|percent| (percent * 1000.0).round() as i64),
        None => node.number(name),
    }
}

fn paragraph_look(properties: Option<&Node>) -> calc_doc_model::ParagraphLook {
    let Some(own) = properties else { return Default::default() };
    let space = |name: &str| {
        let space = own.child(name)?;
        match (space.child("spcPct"), space.child("spcPts")) {
            (Some(lines), _) => percent(lines, "val").map(calc_doc_model::TextSpace::Lines),
            (_, Some(points)) => points.number("val").map(calc_doc_model::TextSpace::Points),
            _ => None,
        }
    };
    let flag = |name: &str| own.attribute(name).map(|_| own.flag(name));
    calc_doc_model::ParagraphLook {
        left: own.number("marL"),
        right: own.number("marR"),
        first: own.number("indent"),
        level: own.number("lvl"),
        within: space("lnSpc"),
        before: space("spcBef"),
        after: space("spcAft"),
        on_line: own.attribute("fontAlgn").map(str::to_owned),
        right_to_left: flag("rtl"),
        hanging: flag("hangingPunct"),
    }
}

/// The properties of a text body: `a:bodyPr`, each paragraph's alignment and the first run's font.
fn text_body(body: &Node) -> ShapeBody {
    let mut read = ShapeBody::default();
    if let Some(properties) = body.child("bodyPr") {
        read.left_inset = properties.number("lIns");
        read.top_inset = properties.number("tIns");
        read.right_inset = properties.number("rIns");
        read.bottom_inset = properties.number("bIns");
        read.anchor = properties.attribute("anchor").map(str::to_owned);
        read.anchor_centre = properties.attribute("anchorCtr").is_some_and(|value| matches!(value, "1" | "true"));
        read.wrap = properties.attribute("wrap").map(str::to_owned);
        read.vertical_overflow = properties.attribute("vertOverflow").map(str::to_owned);
        read.fit = match () {
            () if properties.child("spAutoFit").is_some() => calc_doc_model::ShapeFit::Shape,
            () if properties.child("normAutofit").is_some() => calc_doc_model::ShapeFit::Text,
            () => calc_doc_model::ShapeFit::None,
        };
        read.horizontal_overflow = properties.attribute("horzOverflow").map(str::to_owned);
    }
    let paragraphs = || body.children.iter().filter(|p| p.local == "p");
    read.alignment = paragraphs()
        .map(|p| {
            p.child("pPr")
                .and_then(|p| p.attribute("algn"))
                .map(str::to_owned)
        })
        .collect();
    read.paragraphs = paragraphs().map(|p| paragraph_look(p.child("pPr"))).collect();
    if read.paragraphs.iter().all(|own| *own == Default::default()) {
        read.paragraphs.clear();
    }
    let run = paragraphs()
        .flat_map(|p| p.children.iter())
        .find(|r| matches!(r.local.as_str(), "r" | "fld"))
        .and_then(|r| r.child("rPr"));
    if let Some(run) = run {
        read.size = run.number("sz");
        read.face = typeface(run, "latin");
        read.look = run_look(run);
        read.bold = run.flag("b");
        read.italic = run.flag("i");
        read.underline = run.attribute("u") == Some("sng");
        read.colour = run.child("solidFill").and_then(colour);
        read.text_hidden = run.child("noFill").is_some();
    }
    read
}

fn colour(fill: &Node) -> Option<ShapeColour> {
    let c = fill.children.first()?;
    let base = match c.local.as_str() {
        "srgbClr" => ShapeColour::Rgb(u32::from_str_radix(c.attribute("val")?, 16).ok()?),
        "schemeClr" => ShapeColour::Scheme(c.attribute("val")?.to_owned()),
        "prstClr" => ShapeColour::Rgb(preset_colour(c.attribute("val")?)?),
        _ => return None,
    };
    // The modifiers (`a:lumMod`, `a:tint`, `a:alpha`, ...) in file order; one without a value is kept out.
    let modifiers: Vec<(String, i64)> = c
        .children
        .iter()
        .filter_map(|m| Some((m.local.clone(), m.number("val")?)))
        .collect();
    Some(if modifiers.is_empty() { base } else { ShapeColour::Modified(Box::new(base), modifiers) })
}

/// A color by its name (`a:prstClr`): the sixteen of HTML, of which shadows use black.
pub(super) fn preset_colour(name: &str) -> Option<u32> {
    Some(match name {
        "black" => 0,
        "white" => 0xFF_FFFF,
        "silver" => 0xC0_C0C0,
        "gray" | "grey" => 0x80_8080,
        "red" => 0xFF_0000,
        "maroon" => 0x80_0000,
        "yellow" => 0xFF_FF00,
        "olive" => 0x80_8000,
        "lime" => 0x00_FF00,
        "green" => 0x00_8000,
        "aqua" | "cyan" => 0x00_FFFF,
        "teal" => 0x00_8080,
        "blue" => 0x00_00FF,
        "navy" => 0x00_0080,
        "fuchsia" | "magenta" => 0xFF_00FF,
        "purple" => 0x80_0080,
        _ => return None,
    })
}

/// `a:outerShdw` of an `a:effectLst`.
fn shadow(effects: &Node) -> Option<ShapeShadow> {
    let s = effects.child("outerShdw")?;
    Some(ShapeShadow {
        blur: s.number("blurRad").unwrap_or(0),
        distance: s.number("dist").unwrap_or(0),
        direction: s.number("dir").unwrap_or(0),
        scale: (s.number("sx").unwrap_or(100_000), s.number("sy").unwrap_or(100_000)),
        align: s.attribute("algn").map(str::to_owned),
        rotate_with_shape: s.attribute("rotWithShape").is_none_or(|v| matches!(v, "1" | "true")),
        colour: colour(s)?,
    })
}

/// `a:gradFill`: its stops and its linear direction or path; `None` when no stop has a colour held here.
fn gradient(fill: &Node) -> Option<ShapeGradient> {
    let mut read = ShapeGradient::default();
    for stop in fill.child("gsLst")?.children.iter().filter(|s| s.local == "gs") {
        read.stops.push((stop.number("pos")?, colour(stop)?));
    }
    if read.stops.is_empty() {
        return None;
    }
    if let Some(lin) = fill.child("lin") {
        read.angle = Some(lin.number("ang").unwrap_or(0));
        read.scaled = lin.flag("scaled");
    }
    if let Some(path) = fill.child("path") {
        read.path = Some(path.attribute("path").unwrap_or("rect").to_owned());
        read.focus = path.child("fillToRect").map(|r| {
            ["l", "t", "r", "b"].map(|side| r.number(side).unwrap_or(0))
        });
    }
    Some(read)
}

/// `xdr:style`: its line, fill and effect references and the font reference's colour.
fn style(node: &Node) -> ShapeStyle {
    let reference = |name: &str| {
        node.child(name).map_or_else(ShapeStyleRef::default, |r| ShapeStyleRef {
            index: r.number("idx").unwrap_or(0),
            colour: colour(r),
        })
    };
    ShapeStyle {
        line: reference("lnRef"),
        fill: reference("fillRef"),
        effect: reference("effectRef"),
        font: node.child("fontRef").and_then(colour),
    }
}

/// `a:custGeom`: its guides, text rectangle and paths as the file states them.
fn custom_geometry(node: &Node) -> CustomGeometry {
    let guides = |list: &str| {
        node.child(list).map_or_else(Vec::new, |l| {
            l.children
                .iter()
                .filter(|gd| gd.local == "gd")
                .filter_map(|gd| Some((gd.attribute("name")?.to_owned(), gd.attribute("fmla")?.to_owned())))
                .collect()
        })
    };
    let point = |p: &Node| -> Option<GeometryPoint> { Some((p.attribute("x")?.to_owned(), p.attribute("y")?.to_owned())) };
    let points = |c: &Node| c.children.iter().filter(|p| p.local == "pt").filter_map(point).collect::<Vec<_>>();
    let paths = node.child("pathLst").map_or_else(Vec::new, |list| {
        list.children
            .iter()
            .filter(|p| p.local == "path")
            .map(|p| GeometryPath {
                width: p.number("w"),
                height: p.number("h"),
                fill: p.attribute("fill").map(str::to_owned),
                stroke: p.attribute("stroke").is_none_or(|v| matches!(v, "1" | "true")),
                commands: p
                    .children
                    .iter()
                    .filter_map(|c| {
                        let pts = points(c);
                        Some(match c.local.as_str() {
                            "moveTo" => GeometryCommand::Move(pts.into_iter().next()?),
                            "lnTo" => GeometryCommand::Line(pts.into_iter().next()?),
                            "arcTo" => GeometryCommand::Arc(
                                ["wR", "hR", "stAng", "swAng"].map(|a| c.attribute(a).unwrap_or("0").to_owned()),
                            ),
                            "quadBezTo" => GeometryCommand::Quad(<[GeometryPoint; 2]>::try_from(pts).ok()?),
                            "cubicBezTo" => GeometryCommand::Cubic(<[GeometryPoint; 3]>::try_from(pts).ok()?),
                            "close" => GeometryCommand::Close,
                            _ => return None,
                        })
                    })
                    .collect(),
            })
            .collect()
    });
    CustomGeometry {
        adjust: guides("avLst"),
        guides: guides("gdLst"),
        text_rect: node.child("rect").map(|r| ["l", "t", "r", "b"].map(|a| r.attribute(a).unwrap_or("0").to_owned())),
        paths,
        sites: node.child("cxnLst").map_or_else(Vec::new, |list| {
            list.children
                .iter()
                .filter_map(|c| c.child("pos"))
                .filter_map(|p| Some((p.attribute("x")?.to_owned(), p.attribute("y")?.to_owned())))
                .collect()
        }),
    }
}

fn shape_properties(shape: &mut Shape, properties: &Node) {
    // One of the schema's words, as it goes back into the file.
    shape.black_white = properties.attribute("bwMode")
        .filter(|mode| mode.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_owned);
    if let Some(xfrm) = properties.child("xfrm") {
        shape.rotation = xfrm.number("rot").unwrap_or(0);
        shape.flip_horizontal = xfrm.flag("flipH");
        shape.flip_vertical = xfrm.flag("flipV");
        if let Some(off) = xfrm.child("off") {
            shape.offset = (off.number("x").unwrap_or(0), off.number("y").unwrap_or(0));
        }
        if let Some(ext) = xfrm.child("ext") {
            shape.extent = (ext.number("cx").unwrap_or(0), ext.number("cy").unwrap_or(0));
        }
        if let Some(off) = xfrm.child("chOff") {
            shape.child_offset = (off.number("x").unwrap_or(0), off.number("y").unwrap_or(0));
        }
        if let Some(ext) = xfrm.child("chExt") {
            shape.child_extent = (ext.number("cx").unwrap_or(0), ext.number("cy").unwrap_or(0));
        }
    }
    let preset = properties.child("prstGeom");
    shape.geometry = preset.and_then(|g| g.attribute("prst")).map(str::to_owned);
    if let Some(list) = preset.and_then(|g| g.child("avLst")) {
        shape.adjust = list
            .children
            .iter()
            .filter(|gd| gd.local == "gd")
            .filter_map(|gd| {
                let value = gd.attribute("fmla")?.trim().strip_prefix("val ")?;
                Some((gd.attribute("name")?.to_owned(), value.trim().parse().ok()?))
            })
            .collect();
    }
    for child in &properties.children {
        match child.local.as_str() {
            "noFill" => shape.fill = ShapeFill::None,
            "solidFill" => {
                shape.fill = colour(child).map_or(ShapeFill::Other, ShapeFill::Solid);
            }
            "gradFill" => shape.fill = gradient(child).map_or(ShapeFill::Other, ShapeFill::Gradient),
            "effectLst" => (shape.shadow, shape.effects) = (shadow(child), effects(child)),
            "pattFill" => {
                shape.fill = ShapeFill::Pattern(ShapePattern {
                    preset: child.attribute("prst").unwrap_or("pct5").to_owned(),
                    foreground: child.child("fgClr").and_then(colour),
                    background: child.child("bgClr").and_then(colour),
                })
            }
            "blipFill" => {
                shape.fill = child
                    .child("blip")
                    .and_then(|b| b.attribute("r:embed"))
                    .map_or(ShapeFill::Other, |embed| ShapeFill::Picture(embed.to_owned()))
            }
            "grpFill" => shape.fill = ShapeFill::Other,
            "custGeom" => shape.custom_geometry = Some(custom_geometry(child)),
            "ln" => {
                let mut line = ShapeLine {
                    weight: child.number("w"),
                    ..Default::default()
                };
                for part in &child.children {
                    match part.local.as_str() {
                        "noFill" => line.hidden = true,
                        "solidFill" => line.colour = colour(part),
                        "prstDash" => line.dash = part.attribute("val").map(str::to_owned),
                        "headEnd" | "tailEnd" => {
                            let end = LineEnd {
                                kind: part.attribute("type").unwrap_or("none").to_owned(),
                                width: part.attribute("w").map(str::to_owned),
                                length: part.attribute("len").map(str::to_owned),
                            };
                            if part.local == "headEnd" {
                                line.head = Some(end);
                            } else {
                                line.tail = Some(end);
                            }
                        }
                        _ => {}
                    }
                }
                shape.line = line;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn words_that_an_equation_holds_too_part_two_equations_in_their_place() {
        let split = |written| super::between_words("+", &[(0, "1+2"), (1, "3")], written);
        assert_eq!(split("1+2+\u{25ad}3"), Some(vec!["1+2", "\u{25ad}3"]));
        assert_eq!(split("1+3"), Some(vec!["1", "3"]));
        assert_eq!(split("4+5+6"), None);
    }
}
