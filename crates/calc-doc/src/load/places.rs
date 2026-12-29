//! What stands on the cells of a worksheet and does not follow a sort of them: drawings, controls and the settings of
//! the extension list.
use super::{MAIN_NAMESPACE, address};
use crate::opc::Package;
use crate::xml::XmlEvent;

const SPREADSHEET_DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const EXCEL_VML: &str = "urn:schemas-microsoft-com:office:excel";

/// The places of a worksheet's objects and extension settings, each as its first row and column and its last ones.
#[derive(Clone, Debug, Default)]
pub struct SheetPlaces {
    /// The cells under each drawing or control that moves with its cells.
    pub objects: Vec<(u32, u32, u32, u32)>,
    /// The ranges of extension settings, such as sparklines. Excel 2010's validation rules are in the model.
    pub settings: Vec<(u32, u32, u32, u32)>,
}

pub(super) fn read(package: &Package, part: &str) -> Option<SheetPlaces> {
    let mut places = SheetPlaces::default();
    let xml = package.read_xml(part).ok()?;
    let mut reader = xml.reader();
    let mut depth = 0usize;
    let mut extensions = None;
    let mut validations = None;
    let mut ranges = false;
    let mut text = String::new();
    while let Some(event) = reader.next_event().ok()? {
        match event {
            XmlEvent::Start(e) => {
                depth += 1;
                let local = e.name.local.as_str();
                // Nothing is known of an element that only looks like one of the format's.
                if depth == 2 && e.name.namespace.as_deref() != Some(MAIN_NAMESPACE) && !matches!(local, "AlternateContent") {
                    return None;
                }
                match local {
                    "smartTags" if depth == 2 => return None,
                    "extLst" if depth == 2 => extensions = Some(depth),
                    "dataValidations" if extensions.is_some() => validations = Some(depth),
                    "sqref" if extensions.is_some() && validations.is_none() => {
                        ranges = true;
                        text.clear();
                    }
                    _ => {}
                }
            }
            XmlEvent::Text(piece) if ranges => text.push_str(&piece),
            XmlEvent::Text(_) => {}
            XmlEvent::End(_) => {
                if ranges {
                    for range in text.split_whitespace() {
                        places.settings.push(address::area(range)?);
                    }
                    ranges = false;
                }
                if extensions == Some(depth) {
                    extensions = None;
                }
                if validations == Some(depth) {
                    validations = None;
                }
                depth -= 1;
            }
        }
    }
    for relationship in package.relationships_of(Some(part)).into_iter().flat_map(|rels| rels.items()) {
        let kind = relationship.kind.rsplit('/').next().unwrap_or("");
        if kind == "drawing" {
            drawing(package, relationship.resolved.as_deref()?, &mut places)?;
        } else if kind == "vmlDrawing" {
            controls(package, relationship.resolved.as_deref()?, &mut places)?;
        }
    }
    Some(places)
}

/// The texts of all `f` elements in the extension lists of the worksheets `parts`.
pub(super) fn extension_references<'a>(package: &Package, parts: impl Iterator<Item = &'a str>) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for part in parts {
        let xml = package.read_xml(part).ok()?;
        // Most worksheets have none, and are large.
        if !xml.bytes().windows(7).any(|piece| piece == b":extLst" || piece == b"<extLst") {
            continue;
        }
        let mut reader = xml.reader();
        let (mut extensions, mut depth, mut inside) = (0usize, 0usize, false);
        while let Some(event) = reader.next_event().ok()? {
            match event {
                XmlEvent::Start(e) => {
                    depth += 1;
                    if extensions == 0 && e.name.is(MAIN_NAMESPACE, "extLst") {
                        extensions = depth;
                    }
                    inside = extensions > 0 && e.name.local == "f";
                }
                XmlEvent::Text(text) if inside && !text.trim().is_empty() => out.push(text.trim().to_owned()),
                XmlEvent::Text(_) => {}
                XmlEvent::End(_) => {
                    inside = false;
                    if extensions == depth {
                        extensions = 0;
                    }
                    depth -= 1;
                }
            }
        }
    }
    Some(out)
}

/// The texts of all formulas (`f`, and the `sqref` of a filtered source) in the parts that a chart relationship leads to.
pub(super) fn chart_references(package: &Package) -> Option<Vec<String>> {
    let mut parts = std::collections::BTreeSet::new();
    for relationship in package.relationships().iter().flat_map(|rels| rels.items()) {
        if ["/chart", "/chartEx"].iter().any(|end| relationship.kind.ends_with(end)) {
            parts.insert(relationship.resolved.as_deref()?.to_owned());
        }
    }
    let mut out = Vec::new();
    for part in parts {
        let xml = package.read_xml(&part).ok()?;
        let mut reader = xml.reader();
        let mut inside = false;
        while let Some(event) = reader.next_event().ok()? {
            match event {
                XmlEvent::Start(e) => inside = matches!(e.name.local.as_str(), "f" | "sqref"),
                XmlEvent::Text(text) if inside && !text.trim().is_empty() => out.push(text.trim().to_owned()),
                XmlEvent::Text(_) => {}
                XmlEvent::End(_) => inside = false,
            }
        }
    }
    Some(out)
}

/// The anchors of a drawing part (ECMA-376 20.5): from a cell to a cell, or from a cell alone.
fn drawing(package: &Package, part: &str, places: &mut SheetPlaces) -> Option<()> {
    let xml = package.read_xml(part).ok()?;
    let mut reader = xml.reader();
    let mut field = "";
    let mut ends: [Option<u32>; 4] = [None; 4];
    let mut end = 0;
    let mut moves = false;
    while let Some(event) = reader.next_event().ok()? {
        match event {
            XmlEvent::Start(e) if e.name.namespace.as_deref() == Some(SPREADSHEET_DRAWING) => match e.name.local.as_str() {
                "twoCellAnchor" | "oneCellAnchor" => {
                    ends = [None; 4];
                    moves = e.attribute("editAs") != Some("absolute");
                }
                "from" => end = 0,
                "to" => end = 2,
                "row" => field = "row",
                "col" => field = "col",
                _ => field = "",
            },
            XmlEvent::Text(text) if !field.is_empty() => {
                let at = end + usize::from(field == "col");
                ends[at] = Some(text.trim().parse::<u32>().ok()?.checked_add(1)?);
            }
            XmlEvent::End(name) => {
                field = "";
                if name.namespace.as_deref() == Some(SPREADSHEET_DRAWING) && matches!(name.local.as_str(), "twoCellAnchor" | "oneCellAnchor") {
                    let (top, left) = (ends[0]?, ends[1]?);
                    if moves {
                        places.objects.push((top, left, ends[2].unwrap_or(top).max(top), ends[3].unwrap_or(left).max(left)));
                    }
                }
            }
            _ => {}
        }
    }
    Some(())
}

/// The anchors of the controls of a VML part; a note's box follows its cell in another way.
fn controls(package: &Package, part: &str, places: &mut SheetPlaces) -> Option<()> {
    let xml = package.read_xml(part).ok()?;
    let mut reader = xml.reader();
    let (mut control, mut anchor) = (false, false);
    while let Some(event) = reader.next_event().ok()? {
        match event {
            XmlEvent::Start(e) if e.name.namespace.as_deref() == Some(EXCEL_VML) => match e.name.local.as_str() {
                "ClientData" => control = e.attribute("ObjectType") != Some("Note"),
                "Anchor" => anchor = control,
                _ => {}
            },
            XmlEvent::Text(text) if anchor => {
                let [left, _, top, _, right, _, bottom, _] =
                    super::drawing::vml_anchor(&text)?.map(|number| u32::try_from(number.max(0)).unwrap_or(u32::MAX));
                places.objects.push((
                    top.saturating_add(1), left.saturating_add(1), bottom.max(top).saturating_add(1), right.max(left).saturating_add(1),
                ));
                anchor = false;
            }
            XmlEvent::End(_) => anchor = false,
            _ => {}
        }
    }
    Some(())
}
