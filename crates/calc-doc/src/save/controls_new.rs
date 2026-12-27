//! New ActiveX controls (`OLEObjects.Add` by a macro, dc-m2mm5): the worksheet's `controls`, an ActiveX part with the
//! control's own state beside it, and its shape in the legacy drawing. The picture that Excel keeps of a control is not
//! written: Excel draws a control itself once it runs.

use super::controls::{AFTER_CONTROLS, MC, REL_ATTR, SHAPETYPE, VML_REL, X14, controls_element, escape, quoted, sheet_anchor, vml_points};
use super::controls_edit::{all, parse};
use super::{SaveRefusal, author, author::Changes, parts};
use crate::{SheetActiveXControl, load::MAIN_NAMESPACE, opc::Package};
use calc_doc_model::ChartAnchor;

const CONTROL_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/control";
const STATE_REL: &str = "http://schemas.microsoft.com/office/2006/relationships/activeXControlBinary";
const ACTIVE_X: &str = "http://schemas.microsoft.com/office/2006/activeX";

fn refuse(sheet: &str, detail: &str) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: sheet.into(), detail: detail.into(), owner: "dc-m2mm5" }
}

/// Write `new` as controls of `sheet` beside those it has.
pub(super) fn add(package: &Package, workbook: &str, sheet: &str, new: &[SheetActiveXControl], out: &mut Changes) -> Result<(), SaveRefusal> {
    let (mut units, mut shapes) = (String::new(), String::new());
    for control in new {
        let (Some(class), Some(ChartAnchor::TwoCell { from, to })) = (&control.class_id, &control.anchor) else {
            return Err(refuse(sheet, "A new control has no class or no place"));
        };
        let id = control_part(package, workbook, sheet, class, control.data.as_deref().unwrap_or_default(), out)?;
        let mut properties = String::new();
        for (name, value) in [
            ("print", (!control.prints).then_some("0")),
            ("autoLoad", control.auto_load.then_some("1")),
            ("linkedCell", Some(control.linked_cell.as_str()).filter(|cell| !cell.is_empty())),
            ("listFillRange", Some(control.list_fill_range.as_str()).filter(|cells| !cells.is_empty())),
        ] {
            if let Some(value) = value {
                properties.push_str(&format!(" {name}={}", quoted(value)));
            }
        }
        units.push_str(&format!(
            "<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:x14=\"{X14}\" Requires=\"x14\"><control xmlns:r=\"{REL_ATTR}\" shapeId=\"{}\" r:id=\"{id}\" name={}><controlPr defaultSize=\"0\" autoLine=\"0\"{properties}>{}</controlPr></control></mc:Choice></mc:AlternateContent>",
            control.id,
            quoted(&control.name),
            sheet_anchor(from, to, Some("oneCell")),
        ));
        shapes.push_str(&shape(control, &vml_points(from, to)));
    }
    let original = super::sheets::read_sheet(package, sheet)?;
    let legacy = legacy_drawing(package, workbook, sheet, new, &shapes, out)?;
    let mut xml = parts::current_part(package, out, sheet, original.bytes())?;
    if let Some(legacy) = legacy {
        let element = format!("<legacyDrawing xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\" r:id=\"{legacy}\"/>");
        let after = ["legacyDrawingHF", "drawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst"];
        let bytes = parts::worksheet_child(&xml, "legacyDrawing", element.as_bytes(), &after)?;
        xml = xml.with_bytes(bytes);
    }
    let root = parse(sheet, &xml)?;
    let bytes = match root.children.iter().find(|child| child.element.name.is(MAIN_NAMESPACE, "controls")) {
        Some(controls) if !controls.children.is_empty() => {
            let mut splice = super::text::Splice::new(xml.bytes());
            splice.replace((controls.end_tag.0, controls.end_tag.0), units.as_bytes());
            splice.finish()
        }
        _ => parts::worksheet_child(&xml, "controls", &controls_element(&units), AFTER_CONTROLS)?,
    };
    parts::put_part(package, out, sheet, bytes);
    Ok(())
}

/// The ActiveX part of a control of the class `class` and the part with its `state`; gives the worksheet's relationship.
fn control_part(package: &Package, workbook: &str, sheet: &str, class: &str, state: &[u8], out: &mut Changes) -> Result<String, SaveRefusal> {
    let taken: Vec<String> = out.added.iter().map(|(name, _)| name.clone()).collect();
    let name = author::available_part_name(package, workbook, "activeX/activeX", "xml", &taken);
    let kept = author::available_part_name(package, workbook, "activeX/activeX", "bin", &taken);
    parts::put_part(package, out, &kept, state.to_vec());
    parts::ensure_content_type(package, out, &kept, "application/vnd.ms-office.activeX")?;
    let state = parts::ensure_relationship(package, out, &name, STATE_REL, &kept)?;
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<ax:ocx ax:classid={} ax:persistence=\"persistStreamInit\" r:id=\"{state}\" xmlns:ax=\"{ACTIVE_X}\" xmlns:r=\"{REL_ATTR}\"/>",
        quoted(class),
    );
    parts::put_part(package, out, &name, xml.into_bytes());
    parts::ensure_content_type(package, out, &name, "application/vnd.ms-office.activeX+xml")?;
    parts::ensure_relationship(package, out, sheet, CONTROL_REL, &name)
}

/// The shape of a control in the legacy drawing, as Excel writes it, without a picture.
fn shape(control: &SheetActiveXControl, anchor: &str) -> String {
    let visibility = if control.hidden { ";visibility:hidden" } else { "" };
    let mut cells = String::new();
    for (tag, value) in [("FmlaLink", &control.linked_cell), ("FmlaRange", &control.list_fill_range)] {
        if !value.is_empty() {
            cells.push_str(&format!("<x:{tag}>{}</x:{tag}>", escape(value)));
        }
    }
    format!(
        "<v:shape id={name} o:spid=\"_x0000_s{id}\" type=\"#_x0000_t201\" style=\"position:absolute;margin-left:0;margin-top:0;width:72pt;height:18pt;z-index:1;mso-wrap-style:tight{visibility}\" stroked=\"f\" strokecolor=\"windowText [64]\" o:insetmode=\"auto\"><x:ClientData ObjectType=\"Pict\"><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:AutoLine>False</x:AutoLine>{cells}<x:CF>Pict</x:CF><x:AutoPict/><x:MapOCX/></x:ClientData></v:shape>",
        name = quoted(&control.name),
        id = control.id,
    )
}

/// Put `shapes` into the legacy drawing of `sheet`, or into a new one, of which it gives the relationship.
fn legacy_drawing(
    package: &Package,
    workbook: &str,
    sheet: &str,
    new: &[SheetActiveXControl],
    shapes: &str,
    out: &mut Changes,
) -> Result<Option<String>, SaveRefusal> {
    let mut blocks: Vec<u32> = new.iter().map(|control| control.id / 1024).collect();
    blocks.dedup();
    let Some(name) = current_drawing(package, sheet, out)? else {
        let taken: Vec<String> = out.added.iter().map(|(name, _)| name.clone()).collect();
        let name = author::available_part_name(package, workbook, "drawings/vmlDrawing", "vml", &taken);
        let vml = format!(
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout>{SHAPETYPE}{shapes}</xml>",
            block_list(&blocks),
        );
        parts::put_part(package, out, &name, vml.into_bytes());
        parts::ensure_content_type(package, out, &name, "application/vnd.openxmlformats-officedocument.vmlDrawing")?;
        return parts::ensure_relationship(package, out, sheet, VML_REL, &name).map(Some);
    };
    let part = parts::current_part(package, out, &name, b"")?;
    let root = parse(&name, &part)?;
    let mut splice = super::text::Splice::new(part.bytes());
    hold_blocks(&root, part.bytes(), &blocks, &mut splice);
    let shapetype = if all(&root, "shapetype").iter().any(|node| node.element.attribute("id") == Some("_x0000_t201")) { "" } else { SHAPETYPE };
    splice.replace((root.end_tag.0, root.end_tag.0), format!("{shapetype}{shapes}").as_bytes());
    parts::put_part(package, out, &name, splice.finish());
    Ok(None)
}

pub(super) fn block_list(blocks: &[u32]) -> String {
    blocks.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

/// Let the legacy drawing `root` have shapes of these blocks of 1,024 identifiers.
pub(super) fn hold_blocks(root: &crate::load::manifest::Node, source: &[u8], blocks: &[u32], splice: &mut super::text::Splice<'_>) {
    let Some(map) = all(root, "idmap").into_iter().find(|node| node.element.attribute("data").is_some()) else { return };
    let mut held: Vec<u32> = map.element.attribute("data").unwrap_or_default().split(',').filter_map(|block| block.trim().parse().ok()).collect();
    let before = held.len();
    for block in blocks {
        if !held.contains(block) {
            held.push(*block);
        }
    }
    if held.len() != before {
        let tag = super::text::RawTag::parse(&source[map.start_tag.0..map.start_tag.1]);
        splice.replace(map.start_tag, &tag.rebuilt(&[("data", Some(&block_list(&held)))], tag.is_empty()));
    }
}

/// The part of the legacy drawing that `sheet` has by now.
pub(super) fn current_drawing(package: &Package, sheet: &str, out: &Changes) -> Result<Option<String>, SaveRefusal> {
    let original = super::sheets::read_sheet(package, sheet)?;
    let xml = parts::current_part(package, out, sheet, original.bytes())?;
    let root = parse(sheet, &xml)?;
    let Some(id) = root.children.iter()
        .find(|child| child.element.name.is(MAIN_NAMESPACE, "legacyDrawing"))
        .and_then(|child| child.element.attributes.iter().find(|own| own.name.is(REL_ATTR, "id")))
        .map(|own| own.value.clone())
    else {
        return Ok(None);
    };
    let (folder, file) = sheet.rsplit_once('/').unwrap_or(("", sheet));
    let links = parts::current_part(package, out, &format!("{folder}/_rels/{file}.rels"), b"")?;
    let links = parse(sheet, &links)?;
    let target = links.children.iter()
        .find(|link| link.element.attribute("Id") == Some(&id))
        .and_then(|link| link.element.attribute("Target"))
        .ok_or_else(|| refuse(sheet, "The sheet's legacy drawing has no relationship"))?;
    let mut at: Vec<&str> = if target.starts_with('/') { Vec::new() } else { folder.split('/').collect() };
    for step in target.split('/').filter(|step| !step.is_empty() && *step != ".") {
        if step == ".." { at.pop(); } else { at.push(step); }
    }
    Ok(Some(at.join("/")))
}
