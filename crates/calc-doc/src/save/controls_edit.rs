//! Editing and removing stored legacy form controls (dc-yddnw). A stored control lives in four places: the worksheet's
//! `controls` (a `control` with its `controlPr` anchor, in alternate content), its ctrlProp part (`formControlPr`), its
//! shape in the legacy VML drawing, and the hidden shape Excel writes for it in the sheet's DrawingML drawing (its
//! caption). A changed control has the changed fields written in each place as byte edits, everything else as stored;
//! a removed control leaves all four (its ctrlProp part and relationship with it).

use super::{
    SaveRefusal,
    author::Changes,
    controls::{check, chosen, control_unit, div_side, escape, first_buttons, item_list, quoted, vml_anchor, vml_caption, vml_points, vml_shape, vml_side, vml_text, with_units},
    parts,
    reader::Reader,
    text::{RawTag, Splice},
};
use crate::{
    load::manifest::{Node, tree},
    opc::Package,
    xml::{XmlEvent, XmlPart},
};
use calc_doc_model::{ChartAnchor, DrawingPoint, FormControl, file_macro};
use std::collections::BTreeSet;

const OWNER: &str = "dc-wgh7b";

fn refuse(sheet: &str, detail: impl Into<String>) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: sheet.into(), detail: detail.into(), owner: OWNER }
}

type Edit = ((usize, usize), Vec<u8>);

fn apply(source: &[u8], mut edits: Vec<Edit>) -> Vec<u8> {
    edits.sort_by_key(|(range, _)| *range);
    let mut splice = Splice::new(source);
    for (range, bytes) in edits {
        splice.replace(range, &bytes);
    }
    splice.finish()
}

fn descendants<'a>(node: &'a Node, local: &str, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        if child.element.name.local == local {
            out.push(child);
        }
        descendants(child, local, out);
    }
}

pub(super) fn all<'a>(node: &'a Node, local: &str) -> Vec<&'a Node> {
    let mut out = Vec::new();
    descendants(node, local, &mut out);
    out
}

pub(super) fn parse(sheet: &str, xml: &XmlPart) -> Result<Node, SaveRefusal> {
    tree(xml).map_err(|_| refuse(sheet, "A part holding stored form controls is not well-formed XML"))
}

/// The tag of `node` rebuilt with `changes`.
fn retag(source: &[u8], node: &Node, changes: &[(&str, Option<&str>)]) -> Edit {
    let tag = RawTag::parse(&source[node.start_tag.0..node.start_tag.1]);
    (node.start_tag, tag.rebuilt(changes, tag.is_empty()))
}

/// The part's text between the tags of `node`.
fn inner(node: &Node) -> (usize, usize) {
    (node.start_tag.1, node.end_tag.0)
}

pub(super) fn relationship_target(package: &Package, from: &str, kind_suffix: &str) -> Option<(String, String)> {
    if kind_suffix == "/vmlDrawing" {
        return crate::load::header_pictures::sheet_drawing(package, from);
    }
    package
        .relationships_of(Some(from))?
        .items()
        .iter()
        .find(|r| r.kind.ends_with(kind_suffix) && r.mode == crate::opc::TargetMode::Internal)
        .and_then(|r| Some((r.id.clone(), r.resolved.clone()?)))
}

pub(super) fn remove_part(package: &Package, out: &mut Changes, name: &str) -> Result<(), SaveRefusal> {
    if !out.removed.iter().any(|n| n == name) {
        out.removed.push(name.to_owned());
    }
    out.rewritten.remove(name);
    let xml = match &out.content_types {
        Some(bytes) => XmlPart::new("[Content_Types].xml".into(), bytes.clone(), crate::xml::XmlLimits::default()),
        None => package
            .content_types_xml()
            .map_err(|error| SaveRefusal::Part { part: crate::opc::CONTENT_TYPES_ENTRY.into(), error })?,
    };
    out.content_types = Some(parts::content_types(&xml, Some(name), &[])?);
    Ok(())
}

fn number(value: Option<i64>) -> Option<String> {
    value.map(|v| v.to_string())
}

/// The ctrlProp attributes `after` changes from `before`.
fn property_changes(before: &FormControl, after: &FormControl) -> Vec<(&'static str, Option<String>)> {
    let flag = |on: bool| on.then(|| "1".to_owned());
    let mut out = Vec::new();
    let mut put = |changed: bool, name, value| {
        if changed {
            out.push((name, value));
        }
    };
    put(before.value != after.value, "val", number(after.value));
    put(before.min != after.min, "min", number(after.min));
    put(before.max != after.max, "max", number(after.max));
    put(before.increment != after.increment, "inc", number(after.increment));
    put(before.page != after.page, "page", number(after.page));
    put(before.selected != after.selected, "sel", number(after.selected));
    put(before.drop_lines != after.drop_lines, "dropLines", number(after.drop_lines));
    put(before.checked != after.checked, "checked", after.checked.clone());
    put(before.link != after.link, "fmlaLink", after.link.clone());
    put(before.range != after.range, "fmlaRange", after.range.clone());
    put(before.horizontal != after.horizontal, "horiz", flag(after.horizontal));
    put(before.flat != after.flat, "noThreeD", flag(after.flat));
    put(before.look.across != after.look.across, "textHAlign", after.look.across.clone());
    put(before.look.down != after.look.down, "textVAlign", after.look.down.clone());
    put(before.list.choice != after.list.choice, "seltype", after.list.choice.clone());
    put(before.list.chosen != after.list.chosen, "multiSel", Some(chosen(after)).filter(|chosen| !chosen.is_empty()));
    out
}

/// The caption's font and place in the hidden shape that Excel keeps for a control in the sheet's drawing. The legacy
/// drawing is what holds them; this copy follows where it states them. Whether it
/// took a changed font.
fn drawing_look(source: &[u8], unit: &Node, old: &FormControl, new: &FormControl, edits: &mut Vec<Edit>) -> bool {
    if old.look.across != new.look.across {
        let side = match new.look.across.as_deref() {
            Some("center") => "ctr",
            Some("right") => "r",
            Some("justify") => "just",
            Some("distributed") => "dist",
            _ => "l",
        };
        for paragraph in all(unit, "pPr") {
            edits.push(retag(source, paragraph, &[("algn", Some(side))]));
        }
    }
    if old.look.down != new.look.down {
        let side = match new.look.down.as_deref() {
            Some("center") => "ctr",
            Some("bottom") => "b",
            Some("justify") => "just",
            Some("distributed") => "dist",
            _ => "t",
        };
        for body in all(unit, "bodyPr") {
            edits.push(retag(source, body, &[("anchor", Some(side))]));
        }
    }
    if old.look.font != new.look.font
        && let Some(font) = &new.look.font
    {
        let flag = |on: bool| if on { "1" } else { "0" };
        let look = format!(
            "<a:rPr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" sz=\"{}\" b=\"{}\" i=\"{}\" u=\"{}\" strike=\"{}\"><a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill><a:latin typeface={face}/><a:cs typeface={face}/></a:rPr>",
            font.size,
            flag(font.bold),
            flag(font.italic),
            if font.underline { "sng" } else { "none" },
            if font.strike { "sngStrike" } else { "noStrike" },
            font.colour,
            face = quoted(&font.face),
        );
        let runs = all(unit, "rPr");
        for run in &runs {
            edits.push((unit_range(run), look.clone().into_bytes()));
        }
        return !runs.is_empty();
    }
    false
}

/// The VML child elements (`x:Tag`) `after` changes from `before`: the tag and its text (`None` removes it, `Some("")`
/// is an empty element).
fn vml_changes(before: &FormControl, after: &FormControl) -> Vec<(&'static str, Option<String>)> {
    let flag = |on: bool| on.then(String::new);
    let checked = |c: &Option<String>| match c.as_deref() {
        Some("Checked") => Some("1".to_owned()),
        Some("Mixed") => Some("2".to_owned()),
        _ => None,
    };
    let mut out = Vec::new();
    let mut put = |changed: bool, name, value| {
        if changed {
            out.push((name, value));
        }
    };
    put(before.anchor != after.anchor, "Anchor", Some(vml_anchor(after)));
    put(before.edit_as != after.edit_as, "MoveWithCells", flag(after.edit_as.as_deref() == Some("absolute")));
    put(before.edit_as != after.edit_as, "SizeWithCells", flag(after.edit_as.is_some()));
    put(before.link != after.link, "FmlaLink", after.link.as_deref().map(escape));
    put(before.range != after.range, "FmlaRange", after.range.as_deref().map(escape));
    put(before.macro_name != after.macro_name, "FmlaMacro", after.macro_name.as_deref().map(|name| escape(&file_macro(name))));
    put(before.value != after.value, "Val", number(after.value));
    put(before.min != after.min, "Min", number(after.min));
    put(before.max != after.max, "Max", number(after.max));
    put(before.increment != after.increment, "Inc", number(after.increment));
    put(before.page != after.page, "Page", number(after.page));
    put(before.selected != after.selected, "Sel", number(after.selected));
    put(before.drop_lines != after.drop_lines, "DropLines", number(after.drop_lines));
    put(before.checked != after.checked, "Checked", checked(&after.checked));
    put(before.horizontal != after.horizontal, "Horiz", flag(after.horizontal));
    put(before.flat != after.flat, "NoThreeD", flag(after.flat));
    put(before.locked != after.locked, "Locked", (!after.locked).then(|| "False".to_owned()));
    put(before.look.across != after.look.across, "TextHAlign", after.look.across.as_deref().map(vml_side));
    put(before.look.down != after.look.down, "TextVAlign", after.look.down.as_deref().map(vml_side));
    put(before.list.choice != after.list.choice, "SelType", Some(vml_side(after.list.choice.as_deref().unwrap_or("single"))));
    put(before.list.chosen != after.list.chosen, "MultiSel", Some(chosen(after)).filter(|chosen| !chosen.is_empty()));
    put(before.disabled != after.disabled, "Disabled", flag(after.disabled));
    out
}

/// The prefix, with its colon, of the elements in the client data `data`.
fn data_prefix(source: &[u8], data: &Node) -> String {
    let tag = RawTag::parse(&source[data.start_tag.0..data.start_tag.1]);
    let name = tag.qualified_name();
    String::from_utf8_lossy(&name[..name.iter().position(|&byte| byte == b':').map_or(0, |colon| colon + 1)]).into_owned()
}

/// Put `changes` in the client data `data`: each element with its text, or taken away.
fn data_edits(data: &Node, prefix: &str, changes: Vec<(&'static str, Option<String>)>, edits: &mut Vec<Edit>) {
    for (name, value) in changes {
        for existing in data.children.iter().filter(|child| child.element.name.local == name) {
            edits.push((unit_range(existing), Vec::new()));
        }
        if let Some(value) = value {
            let element = if value.is_empty() {
                format!("<{prefix}{name}/>")
            } else {
                format!("<{prefix}{name}>{value}</{prefix}{name}>")
            };
            edits.push(((data.end_tag.0, data.end_tag.0), element.into_bytes()));
        }
    }
}

fn point_text(p: &DrawingPoint, part: &str) -> String {
    match part {
        "col" => p.column.to_string(),
        "colOff" => p.column_offset.to_string(),
        "row" => p.row.to_string(),
        _ => p.row_offset.to_string(),
    }
}

/// The points in the `from` and `to` in `node`.
fn anchor_edits(node: &Node, from: &DrawingPoint, to: &DrawingPoint, edits: &mut Vec<Edit>) {
    for (side, point) in [("from", from), ("to", to)] {
        for side_node in all(node, side) {
            for part in ["col", "colOff", "row", "rowOff"] {
                for item in all(side_node, part) {
                    edits.push((inner(item), point_text(point, part).into_bytes()));
                }
            }
        }
    }
}

/// The identifier of a `shape` in the legacy drawing.
fn shape_id(shape: &Node) -> Option<u32> {
    shape.element.attributes.iter()
        .find(|attribute| attribute.name.is("urn:schemas-microsoft-com:office:office", "spid"))
        .map(|attribute| attribute.value.as_str())
        .or_else(|| shape.element.attribute("id"))
        .and_then(|id| id.strip_prefix("_x0000_s"))
        .and_then(|id| id.parse().ok())
}

/// The style of a `shape` in the legacy drawing, hidden or shown.
fn style_with(shape: &Node, hidden: bool) -> String {
    let mut style = shape.element.attribute("style").unwrap_or_default()
        .split(';')
        .filter(|property| !property.split_once(':').is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("visibility")))
        .map(str::trim)
        .filter(|property| !property.is_empty())
        .collect::<Vec<_>>();
    style.push(if hidden { "visibility:hidden" } else { "visibility:visible" });
    style.join(";")
}

/// The cell that keeps the value of an ActiveX control, or the cells of its list, and what that text meant when it was
/// written. A save takes `text` as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlCells {
    /// Empty for none.
    pub text: String,
    /// How many row and column edits the session had made by then: the later ones move the cells.
    pub edits: usize,
    /// The worksheet that the text names.
    pub sheet: Option<calc_doc_model::value::SheetId>,
    /// The defined name that the text is.
    pub name: Option<calc_doc_model::NameOrigin>,
}

/// Where an ActiveX control stands, whether it is hidden, and what else the sheet says of it, where that is not as in
/// the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveXPlace {
    pub anchor: Option<ChartAnchor>,
    pub hidden: Option<bool>,
    /// The cell that keeps its value.
    pub linked_cell: Option<ControlCells>,
    /// The cells that its list comes from.
    pub list_fill_range: Option<ControlCells>,
    pub prints: Option<bool>,
    pub auto_load: Option<bool>,
    /// How it follows its cells, as a drawing's `editAs` says it: none inside for one that moves and sizes with them.
    pub edit_as: Option<Option<String>>,
}

/// The flags of a worksheet's `anchor` for `edit_as`.
fn follow_flags(edit_as: Option<&str>) -> [(&'static str, Option<&'static str>); 2] {
    [
        ("moveWithCells", (edit_as != Some("absolute")).then_some("1")),
        ("sizeWithCells", edit_as.is_none().then_some("1")),
    ]
}

impl ActiveXPlace {
    /// Give `control` what is said here.
    pub fn put_on(&self, control: &mut crate::SheetActiveXControl) {
        if self.anchor.is_some() {
            control.anchor = self.anchor;
        }
        control.hidden = self.hidden.unwrap_or(control.hidden);
        control.prints = self.prints.unwrap_or(control.prints);
        control.auto_load = self.auto_load.unwrap_or(control.auto_load);
        for (own, held) in [(&mut control.linked_cell, &self.linked_cell), (&mut control.list_fill_range, &self.list_fill_range)] {
            if let Some(held) = held {
                own.clone_from(&held.text);
            }
        }
    }
}

/// Write the changed `places` of ActiveX controls of `sheet`, by the identifiers of their shapes: in the
/// worksheet's `controls`, the legacy drawing and the hidden shape in the sheet's drawing.
pub(super) fn place_active_x(
    package: &Package,
    sheet: &str,
    places: &std::collections::BTreeMap<u32, &ActiveXPlace>,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let points = |id: u32| match places.get(&id)?.anchor.as_ref()? {
        ChartAnchor::TwoCell { from, to } => Some((from, to)),
        _ => None,
    };
    let part = parts::current_part(package, out, sheet, b"")?;
    let root = parse(sheet, &part)?;
    let mut edits = Vec::new();
    let mut legacy: BTreeSet<u32> = BTreeSet::new();
    for control in root.children.iter().filter(|node| node.element.name.local == "controls").flat_map(|node| all(node, "control")) {
        let id = control.element.attribute("shapeId").and_then(|id| id.parse().ok());
        if let Some((from, to)) = id.and_then(points) {
            anchor_edits(control, from, to, &mut edits);
        }
        let Some(place) = id.and_then(|id| places.get(&id)) else { continue };
        if let Some(edit_as) = &place.edit_as {
            let flags = follow_flags(edit_as.as_deref());
            edits.extend(all(control, "anchor").into_iter().map(|anchor| retag(part.bytes(), anchor, &flags)));
        }
        let text = |held: &Option<ControlCells>| held.as_ref().map(|held| Some(held.text.clone()).filter(|held| !held.is_empty()));
        // The file leaves out what is so without being said.
        let changes = [
            ("print", place.prints.map(|prints| (!prints).then(|| "0".to_owned()))),
            ("autoLoad", place.auto_load.map(|loads| loads.then(|| "1".to_owned()))),
            ("linkedCell", text(&place.linked_cell)),
            ("listFillRange", text(&place.list_fill_range)),
        ];
        let changes: Vec<_> = changes.iter().filter_map(|(name, value)| Some((*name, value.as_ref()?.as_deref()))).collect();
        if control.children.iter().all(|own| own.element.name.local != "controlPr") {
            // Excel 2007 keeps these in the legacy drawing, and starting a control with the sheet nowhere.
            if place.auto_load == Some(true) {
                return Err(refuse(sheet, "AutoLoad of a control in a file that Excel 2007 wrote can't be saved"));
            }
            legacy.extend(id);
        } else if !changes.is_empty() {
            edits.extend(control.children.iter().filter(|own| own.element.name.local == "controlPr").map(|own| retag(part.bytes(), own, &changes)));
        }
    }
    if !edits.is_empty() {
        parts::put_part(package, out, sheet, apply(part.bytes(), edits));
    }

    if let Some((_, vml)) = relationship_target(package, sheet, "/vmlDrawing") {
        let part = parts::current_part(package, out, &vml, b"")?;
        let root = parse(&vml, &part)?;
        let mut edits = Vec::new();
        for shape in all(&root, "shape") {
            let Some(id) = shape_id(shape) else { continue };
            if let Some(hidden) = places.get(&id).and_then(|place| place.hidden) {
                edits.push(retag(part.bytes(), shape, &[("style", Some(&style_with(shape, hidden)))]));
            }
            if let Some((from, to)) = points(id) {
                edits.extend(all(shape, "Anchor").into_iter().map(|anchor| (inner(anchor), vml_points(from, to).into_bytes())));
            }
            let (Some(place), [data]) = (places.get(&id), &all(shape, "ClientData")[..]) else { continue };
            if let Some(edit_as) = &place.edit_as {
                let flag = |on: bool| on.then(String::new);
                let changes = vec![("MoveWithCells", flag(edit_as.as_deref() == Some("absolute"))), ("SizeWithCells", flag(edit_as.is_some()))];
                data_edits(data, &data_prefix(part.bytes(), data), changes, &mut edits);
            }
            if !legacy.contains(&id) {
                continue;
            }
            let cell = |held: &Option<ControlCells>| held.as_ref().map(|held| Some(escape(&held.text)).filter(|held| !held.is_empty()));
            let changes = [
                ("PrintObject", place.prints.map(|prints| (!prints).then(|| "False".to_owned()))),
                ("FmlaLink", cell(&place.linked_cell)),
                ("FmlaRange", cell(&place.list_fill_range)),
            ];
            let changes = changes.into_iter().filter_map(|(name, value)| Some((name, value?))).collect();
            data_edits(data, &data_prefix(part.bytes(), data), changes, &mut edits);
        }
        if !edits.is_empty() {
            parts::put_part(package, out, &vml, apply(part.bytes(), edits));
        }
    }

    if let Some((_, drawing)) = relationship_target(package, sheet, "/drawing") {
        let part = parts::current_part(package, out, &drawing, b"")?;
        let root = parse(&drawing, &part)?;
        let mut edits = Vec::new();
        for unit in &root.children {
            let [shape] = all(unit, "cNvPr")[..] else { continue };
            let id = shape.element.attribute("id").and_then(|id| id.parse().ok());
            if shape.element.attribute("hidden") != Some("1") {
                continue;
            }
            if let Some((from, to)) = id.and_then(points) {
                anchor_edits(unit, from, to, &mut edits);
            }
            if let Some(edit_as) = id.and_then(|id| places.get(&id)?.edit_as.as_ref()) {
                edits.extend(all(unit, "twoCellAnchor").into_iter().map(|anchor| retag(part.bytes(), anchor, &[("editAs", edit_as.as_deref())])));
            }
        }
        if !edits.is_empty() {
            parts::put_part(package, out, &drawing, apply(part.bytes(), edits));
        }
    }
    Ok(())
}

/// Write `after` as the form controls of `sheet`, whose stored controls are `before`.
pub(super) fn edit(
    package: &Package,
    workbook: &str,
    sheet: &str,
    before: &[FormControl],
    after: &[FormControl],
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    change(package, workbook, sheet, before, after, &BTreeSet::new(), out)
}

/// Take the ActiveX controls `gone` out of `sheet`, by the identifiers of their shapes, with the parts that hold them.
pub(super) fn drop_active_x(
    package: &Package,
    workbook: &str,
    sheet: &str,
    gone: &BTreeSet<u32>,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    change(package, workbook, sheet, &[], &[], gone, out)
}

fn change(
    package: &Package,
    workbook: &str,
    sheet: &str,
    before: &[FormControl],
    after: &[FormControl],
    active_x_gone: &BTreeSet<u32>,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    // A control whose kind changed is the old one removed and the new one added under the same id.
    let kind_changed = |a: &FormControl| before.iter().any(|b| b.id == a.id && b.kind != a.kind);
    let added: Vec<&FormControl> = after.iter().filter(|a| kind_changed(a) || !before.iter().any(|b| b.id == a.id)).collect();
    for (index, control) in added.iter().enumerate() {
        check(sheet, control, None)?;
        if added[..index].iter().any(|c| c.id == control.id) {
            return Err(refuse(sheet, "Two form controls share a shape id"));
        }
    }
    if !added.is_empty() {
        // An added option button must not move which stored buttons start a group.
        let stored_firsts = |list: &[FormControl]| first_buttons(list).into_iter().filter(|id| before.iter().any(|b| b.id == *id)).collect::<BTreeSet<_>>();
        if stored_firsts(before) != stored_firsts(after) {
            return Err(refuse(sheet, "An added option button changes which stored option button starts a group"));
        }
    }
    let removed: Vec<&FormControl> = before.iter().filter(|b| !after.iter().any(|a| a.id == b.id && a.kind == b.kind)).collect();
    let mut changed: Vec<(&FormControl, &FormControl)> = Vec::new();
    for new in after.iter().filter(|a| before.iter().any(|b| b.id == a.id)) {
        let old = before.iter().find(|b| b.id == new.id).expect("checked");
        if old == new {
            continue;
        }
        if old.kind != new.kind {
            continue;
        }
        check(sheet, new, Some(old))?;
        changed.push((old, new));
    }
    if changed.is_empty() && removed.is_empty() && added.is_empty() && active_x_gone.is_empty() {
        return Ok(());
    }
    let ids = |list: &[&FormControl]| list.iter().map(|c| c.id).collect::<BTreeSet<_>>();
    let removed_ids: BTreeSet<u32> = ids(&removed).union(active_x_gone).copied().collect();

    // The worksheet.
    let original = super::sheets::read_sheet(package, sheet)?;
    let xml = parts::current_part(package, out, sheet, original.bytes())?;
    let root = parse(sheet, &xml)?;
    let source = xml.bytes();
    let mut edits: Vec<Edit> = Vec::new();
    let mut relationships: BTreeSet<String> = BTreeSet::new();
    let mut property_parts: Vec<(String, &FormControl, &FormControl)> = Vec::new();
    // Absent when every control stands only in the legacy drawing, as Excel 2007 and XlsxWriter write them.
    let controls = root.children.iter().find(|c| c.element.name.local == "controls");
    let resolve = |rid: &str| {
        package
            .relationships_of(Some(sheet))
            .and_then(|r| r.items().iter().find(|i| i.id == rid))
            .and_then(|i| i.resolved.clone())
    };
    let mut units_removed = 0;
    let mut stated: BTreeSet<u32> = BTreeSet::new();
    for unit in controls.iter().flat_map(|controls| &controls.children) {
        let cells = if unit.element.name.local == "control" { vec![unit] } else { all(unit, "control") };
        let Some(id) = cells.iter().find_map(|c| c.element.attribute("shapeId").and_then(|v| v.parse::<u32>().ok())) else {
            continue;
        };
        stated.insert(id);
        let rid = cells
            .iter()
            .find_map(|c| c.element.attributes.iter().find(|a| a.name.local == "id" && a.name.namespace.is_some()))
            .map(|a| a.value.clone());
        if removed_ids.contains(&id) {
            edits.push((unit_range(unit), Vec::new()));
            units_removed += 1;
            if let Some(rid) = rid {
                relationships.insert(rid);
            }
            continue;
        }
        let Some((old, new)) = changed.iter().find(|(o, _)| o.id == id) else { continue };
        for cell in &cells {
            if old.name != new.name {
                edits.push(retag(source, cell, &[("name", Some(&new.name))]));
            }
            for properties in all(cell, "controlPr") {
                let stated = new.macro_name.as_deref().map(file_macro);
                let mut changes: Vec<(&str, Option<&str>)> = Vec::new();
                if old.macro_name != new.macro_name {
                    changes.push(("macro", stated.as_deref()));
                }
                if old.prints != new.prints {
                    changes.push(("print", (!new.prints).then_some("0")));
                }
                if old.locked != new.locked {
                    changes.push(("locked", (!new.locked).then_some("0")));
                }
                if old.disabled != new.disabled {
                    changes.push(("disabled", new.disabled.then_some("1")));
                }
                if old.description != new.description {
                    changes.push(("altText", new.description.as_deref()));
                }
                if !changes.is_empty() {
                    edits.push(retag(source, properties, &changes));
                }
                if old.anchor != new.anchor {
                    let ChartAnchor::TwoCell { from, to } = &new.anchor else { unreachable!("checked") };
                    anchor_edits(properties, from, to, &mut edits);
                }
                if old.edit_as != new.edit_as {
                    let flags = follow_flags(new.edit_as.as_deref());
                    edits.extend(all(properties, "anchor").into_iter().map(|anchor| retag(source, anchor, &flags)));
                }
            }
        }
        if let Some(path) = rid.as_deref().and_then(resolve) {
            property_parts.push((path, old, new));
        }
    }
    // A control that stood only in the legacy drawing is stated in the worksheet too from the first change on, as Excel
    // does when it saves such a file: a reader takes the worksheet's `controls` first.
    let unstated: Vec<&FormControl> =
        after.iter().filter(|a| !stated.contains(&a.id) && before.iter().any(|b| b.id == a.id && b.kind == a.kind)).collect();
    let all_gone = added.is_empty()
        && unstated.is_empty()
        && controls.is_none_or(|controls| !controls.children.is_empty() && units_removed == controls.children.len());
    let firsts = first_buttons(after);
    let mut units = String::new();
    for control in unstated.iter().chain(&added) {
        units.push_str(&control_unit(package, workbook, sheet, control, firsts.contains(&control.id), out)?);
    }
    if let Some(controls) = controls
        && !units.is_empty()
    {
        edits.push(((controls.end_tag.0, controls.end_tag.0), std::mem::take(&mut units).into_bytes()));
    }
    if let Some(controls) = controls
        && all_gone
    {
        // Every stored control went: the `controls` element goes, not its entries one by one.
        edits.retain(|(range, _)| !(controls.start_tag.0 <= range.0 && range.1 <= controls.end_tag.1));
        edits.push(((controls.start_tag.0, controls.end_tag.1), Vec::new()));
    }

    // The legacy drawing.
    let vml = relationship_target(package, sheet, "/vmlDrawing");
    let mut drop_vml = false;
    let mut caption_carried: BTreeSet<u32> = BTreeSet::new();
    let mut font_carried: BTreeSet<u32> = BTreeSet::new();
    if let Some((vml_id, vml_name)) = &vml {
        let part = parts::current_part(package, out, vml_name, b"")?;
        let vml_root = parse(vml_name, &part)?;
        let vml_source = part.bytes();
        let mut vml_edits: Vec<Edit> = Vec::new();
        let shapes = all(&vml_root, "shape");
        let mut kept = 0;
        if !added.is_empty() {
            let blocks = all(&vml_root, "idmap").into_iter().find_map(|n| n.element.attribute("data").map(str::to_owned));
            for control in &added {
                let shape_id = format!("_x0000_s{}", control.id);
                if !removed.iter().any(|r| r.id == control.id) && shapes.iter().any(|shape| shape.element.attribute("id") == Some(shape_id.as_str())) {
                    return Err(refuse(vml_name, "An added form control's shape id is already in the legacy drawing"));
                }
                if let Some(blocks) = &blocks
                    && !blocks.split(',').filter_map(|b| b.trim().parse::<u32>().ok()).any(|b| b == control.id / 1024)
                {
                    return Err(refuse(vml_name, "An added form control's shape id is outside the legacy drawing's id blocks"));
                }
                vml_edits.push(((vml_root.end_tag.0, vml_root.end_tag.0), vml_shape(control, firsts.contains(&control.id)).into_bytes()));
            }
        }
        for shape in &shapes {
            let Some(id) = shape_id(shape) else {
                kept += 1;
                continue;
            };
            if removed_ids.contains(&id) {
                vml_edits.push((unit_range(shape), Vec::new()));
                continue;
            }
            kept += 1;
            let Some((old, new)) = changed.iter().find(|(o, _)| o.id == id) else { continue };
            let style = (old.hidden != new.hidden).then(|| style_with(shape, new.hidden));
            let changes = [("style", style.as_deref().map(Some)), ("alt", (old.description != new.description).then_some(new.description.as_deref()))];
            let changes: Vec<_> = changes.into_iter().filter_map(|(name, value)| Some((name, value?))).collect();
            if !changes.is_empty() {
                vml_edits.push(retag(vml_source, shape, &changes));
            }
            let Some(data) = all(shape, "ClientData").into_iter().next() else { continue };
            if old.lock_aspect != new.lock_aspect {
                match all(shape, "lock").first() {
                    Some(lock) => vml_edits.push(retag(vml_source, lock, &[("aspectratio", new.lock_aspect.then_some("t"))])),
                    None => vml_edits.push(((data.start_tag.0, data.start_tag.0), b"<o:lock v:ext=\"edit\" aspectratio=\"t\"/>".to_vec())),
                }
            }
            let prefix = data_prefix(vml_source, data);
            let changes = vml_changes(old, new);
            if (!changes.is_empty() || old.list.items != new.list.items) && RawTag::parse(&vml_source[data.start_tag.0..data.start_tag.1]).is_empty() {
                return Err(refuse(vml_name, "A stored control's client data is empty"));
            }
            if old.list.items != new.list.items {
                vml_edits.extend(data.children.iter().filter(|c| c.element.name.local == "ListItem").map(|item| (unit_range(item), Vec::new())));
                let items: String = new.list.items.iter().map(|item| format!("<{prefix}ListItem>{}</{prefix}ListItem>", escape(item))).collect();
                vml_edits.push(((data.end_tag.0, data.end_tag.0), items.into_bytes()));
            }
            data_edits(data, &prefix, changes, &mut vml_edits);
            let textbox = all(shape, "textbox").into_iter().next();
            if old.look.font != new.look.font {
                // The whole caption takes one font, whatever parts it had.
                if let Some(textbox) = textbox {
                    vml_edits.push((inner(textbox), vml_text(new).into_bytes()));
                    caption_carried.insert(id);
                    font_carried.insert(id);
                }
            } else if old.look.across != new.look.across
                && let Some(textbox) = textbox
            {
                for div in all(textbox, "div") {
                    vml_edits.push(retag(vml_source, div, &[("style", Some(&format!("text-align:{}", div_side(new))))]));
                }
            }
            if old.caption != new.caption
                && old.look.font == new.look.font
                && let Some(textbox) = textbox
            {
                let fonts: Vec<&Node> = all(textbox, "font").into_iter().filter(|f| f.children.is_empty()).collect();
                if let [font] = fonts[..] {
                    vml_edits.push((inner(font), vml_caption(new).into_bytes()));
                } else {
                    // Several fonts or lines: the new caption takes the font that the old one starts in.
                    vml_edits.push((inner(textbox), vml_text(new).into_bytes()));
                }
                caption_carried.insert(id);
            }
        }
        if !vml_edits.is_empty() {
            let bytes = apply(vml_source, vml_edits);
            if kept == 0 && all_gone {
                drop_vml = true;
            } else {
                parts::put_part(package, out, vml_name, bytes);
            }
        }
        if drop_vml {
            relationships.insert(vml_id.clone());
            edits.extend(root.children.iter().filter(|c| c.element.name.local == "legacyDrawing").map(|n| (unit_range(n), Vec::new())));
            remove_part(package, out, vml_name)?;
        }
    } else {
        return Err(refuse(sheet, "The sheet's stored controls have no legacy drawing"));
    }

    // The hidden shapes of the DrawingML drawing.
    if let Some((_, drawing)) = relationship_target(package, sheet, "/drawing") {
        let part = parts::current_part(package, out, &drawing, b"")?;
        if let Ok(drawing_root) = tree(&part) {
            let drawing_source = part.bytes();
            let mut drawing_edits: Vec<Edit> = Vec::new();
            for unit in &drawing_root.children {
                let props = all(unit, "cNvPr");
                let [prop] = props[..] else { continue };
                let Some(id) = prop.element.attribute("id").and_then(|i| i.parse::<u32>().ok()) else { continue };
                if prop.element.attribute("hidden") != Some("1") {
                    continue;
                }
                if removed_ids.contains(&id) {
                    drawing_edits.push((unit_range(unit), Vec::new()));
                } else if let Some((old, new)) = changed.iter().find(|(o, _)| o.id == id) {
                    if old.name != new.name {
                        drawing_edits.push(retag(drawing_source, prop, &[("name", Some(&new.name))]));
                    }
                    if drawing_look(drawing_source, unit, old, new, &mut drawing_edits) {
                        font_carried.insert(id);
                    }
                    if old.caption != new.caption {
                        let holds_text = |node: &&Node| !all(node, "t").is_empty();
                        let paragraphs = all(unit, "p");
                        if let Some(paragraph) = paragraphs.iter().copied().find(|paragraph| holds_text(paragraph))
                            && let Some(run) = paragraph.children.iter().find(|run| holds_text(run))
                        {
                            drawing_edits.push((inner(all(run, "t")[0]), escape(new.caption.as_deref().unwrap_or_default()).into_bytes()));
                            // Several fonts or lines: the whole caption stands in the first run.
                            let others = paragraphs.iter().filter(|other| other.start_tag != paragraph.start_tag).copied();
                            let runs = paragraph.children.iter().filter(|other| {
                                other.start_tag != run.start_tag && matches!(other.element.name.local.as_str(), "r" | "br" | "fld")
                            });
                            drawing_edits.extend(others.chain(runs).map(|node| (unit_range(node), Vec::new())));
                            caption_carried.insert(id);
                        } else {
                            return Err(refuse(&drawing, "A stored control's caption has no text in the drawing"));
                        }
                    }
                }
            }
            if !drawing_edits.is_empty() {
                parts::put_part(package, out, &drawing, apply(drawing_source, drawing_edits));
            }
        }
    }
    for (old, new) in &changed {
        if old.look.font != new.look.font && !font_carried.contains(&new.id) {
            return Err(refuse(sheet, "A stored control's font is held nowhere this save can edit"));
        }
        if old.caption != new.caption && !caption_carried.contains(&new.id) {
            return Err(refuse(sheet, "A stored control's caption is held nowhere this save can edit"));
        }
    }

    // The ctrlProp parts.
    for (path, old, new) in property_parts {
        let changes = property_changes(old, new);
        let relisted = old.list.items != new.list.items;
        if changes.is_empty() && !relisted {
            continue;
        }
        let part = parts::current_part(package, out, &path, b"")?;
        let mut reader = Reader::new(&part);
        let Some((XmlEvent::Start(_), span)) = reader.next()? else {
            return Err(refuse(&path, "A stored control's properties part has no document element"));
        };
        let tag = RawTag::parse(&part.bytes()[span.0..span.1]);
        let refs: Vec<(&str, Option<&str>)> = changes.iter().map(|(n, v)| (*n, v.as_deref())).collect();
        let mut part_edits = Vec::new();
        if relisted {
            let items = item_list(new);
            let root = tree(&part).map_err(|_| refuse(&path, "A stored control's properties part is not read"))?;
            part_edits.extend(root.children.iter().filter(|child| child.element.name.local == "itemLst").map(|list| (unit_range(list), Vec::new())));
            if tag.is_empty() {
                let name = String::from_utf8_lossy(tag.qualified_name()).into_owned();
                let whole = [tag.rebuilt(&refs, false), items.into_bytes(), format!("</{name}>").into_bytes()].concat();
                part_edits.push((span, whole));
            } else {
                part_edits.push((span, tag.rebuilt(&refs, false)));
                part_edits.push(((root.end_tag.0, root.end_tag.0), items.into_bytes()));
            }
        } else {
            part_edits.push((span, tag.rebuilt(&refs, tag.is_empty())));
        }
        let bytes = apply(part.bytes(), part_edits);
        parts::put_part(package, out, &path, bytes);
    }

    // The sheet, its relationships and the parts of removed controls.
    let target_of = |rid: &str| resolve(rid);
    let gone: Vec<String> = relationships.iter().filter_map(|rid| target_of(rid)).collect();
    let mut bytes = apply(source, edits);
    if !units.is_empty() {
        bytes = with_units(sheet, &xml.with_bytes(bytes), &units)?;
    }
    parts::put_part(package, out, sheet, bytes);
    parts::remove_relationship_ids(package, out, sheet, &relationships)?;
    for name in gone {
        // An ActiveX control's own state is a part of its part.
        let state = package.relationships_of(Some(&name)).into_iter().flat_map(|held| held.items()).filter_map(|held| held.resolved.clone());
        for state in state.filter(|_| !active_x_gone.is_empty()).filter(|state| package.part(state).is_some()) {
            remove_part(package, out, &state)?;
        }
        remove_part(package, out, &name)?;
        let links = name.rsplit_once('/').map(|(folder, file)| format!("{folder}/_rels/{file}.rels"));
        if let Some(links) = links.filter(|links| package.part(links).is_some() && !out.removed.contains(links)) {
            out.removed.push(links);
        }
    }
    Ok(())
}

/// The range of `node` and the whitespace-free run of its element.
fn unit_range(node: &Node) -> (usize, usize) {
    node.whole()
}
