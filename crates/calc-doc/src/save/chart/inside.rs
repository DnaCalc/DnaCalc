//! The shapes that lie in a chart (`c:userShapes`, dc-3zb90): new ones are added to the drawing that the chart's part
//! leads to, or to one made for them, and removed ones leave it. The others stay byte for byte.

use super::super::{author::Changes, parts, reader::Reader, shapes, text::Splice};
use super::SaveRefusal;
use crate::load::drawing::CHART_SHAPES;
use crate::opc::{Package, TargetMode};
use crate::xml::XmlEvent;
use calc_doc_model::{Chart, ChartShape, ChartShapeEnd, ModelRoot, ShapeFill, ShapeKind};
use std::collections::BTreeSet;

const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const CHART_DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/chartDrawing";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chartshapes+xml";

fn refused(part: &str, detail: &str) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: part.to_owned(), detail: detail.into(), owner: "dc-3zb90" }
}

/// Whether the shapes of a chart that had `before` can be saved as `after`: some removed, others added over them.
pub(crate) fn check(part: &str, before: &[ChartShape], after: &[ChartShape]) -> Result<(), SaveRefusal> {
    let stays = after.iter().take_while(|shape| !shape.made).count();
    let mut held = before.iter();
    if !after[..stays].iter().all(|shape| held.any(|was| was == shape)) || !after[stays..].iter().all(|shape| shape.made) {
        return Err(refused(part, "Changing or reordering the shapes that a chart in the file holds is not modelled"));
    }
    after[stays..].iter().try_for_each(|new| {
        let known = matches!(new.shape.kind, ShapeKind::Shape | ShapeKind::TextBox | ShapeKind::Connector | ShapeKind::Picture);
        if known { Ok(()) } else { Err(refused(part, "A new object of this kind in a chart is not modelled")) }
    })
}

/// Writes what changed among the shapes in the charts of `after`, whose parts are written already.
pub(super) fn finish(package: &Package, before: &ModelRoot, after: &ModelRoot, out: &mut Changes) -> Result<(), SaveRefusal> {
    for chart in after.definitions().all_charts().flat_map(|(_, held)| held) {
        let source = chart.copy_of.as_ref().unwrap_or(&chart.part);
        let was = before.definitions().all_charts().flat_map(|(_, held)| held).find(|held| held.part == *source);
        let was = was.map_or(&[][..], |was| was.shapes.as_slice());
        if was != chart.shapes {
            check(&chart.part, was, &chart.shapes)?;
            write(package, chart, was, out)?;
        }
    }
    Ok(())
}

/// The drawing that the chart leads to, as the plan has it so far.
fn drawing_of(package: &Package, out: &Changes, chart: &str) -> Result<Option<String>, SaveRefusal> {
    let (folder, file) = chart.rsplit_once('/').unwrap_or(("", chart));
    let xml = parts::current_part(package, out, &format!("{folder}/_rels/{file}.rels"), b"<Relationships/>")?;
    let mut reader = Reader::new(&xml);
    while let Some((event, _)) = reader.next()? {
        if let XmlEvent::Start(element) = event
            && element.attribute("Type") == Some(CHART_SHAPES)
            && element.attribute("TargetMode") != Some("External")
            && let Some(target) = element.attribute("Target")
        {
            if let Some(whole) = target.strip_prefix('/') {
                return Ok(Some(whole.to_owned()));
            }
            let mut path: Vec<&str> = folder.split('/').filter(|step| !step.is_empty()).collect();
            for step in target.split('/') {
                match step {
                    "." => {}
                    ".." => drop(path.pop()),
                    step => path.push(step),
                }
            }
            return Ok(Some(path.join("/")));
        }
    }
    Ok(None)
}

fn write(package: &Package, chart: &Chart, was: &[ChartShape], out: &mut Changes) -> Result<(), SaveRefusal> {
    let empty = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:userShapes xmlns:c=\"{CHART}\"></c:userShapes>");
    let drawing = match drawing_of(package, out, &chart.part)? {
        Some(drawing) => drawing,
        None => {
            let reserved: Vec<String> = out.added.iter().map(|(name, _)| name.clone()).collect();
            let drawing = super::super::available_part_name(package, "", "xl/drawings/drawing", "xml", &reserved);
            parts::put_part(package, out, &drawing, empty.clone().into_bytes());
            parts::ensure_content_type(package, out, &drawing, CONTENT_TYPE)?;
            let id = parts::ensure_relationship(package, out, &chart.part, CHART_SHAPES, &drawing)?;
            let xml = parts::current_part(package, out, &chart.part, b"")?;
            let lead = format!("<c:userShapes xmlns:c=\"{CHART}\" xmlns:r=\"{RELATIONSHIPS}\" r:id=\"{id}\"/>");
            let bytes = parts::append_root_before(&xml, lead.as_bytes(), &["extLst"])?;
            parts::put_part(package, out, &chart.part, bytes);
            drawing
        }
    };
    let stays: BTreeSet<u32> = chart.shapes.iter().filter(|held| !held.made).map(|held| held.shape.id).collect();
    let gone: BTreeSet<u32> = was.iter().map(|held| held.shape.id).filter(|id| !stays.contains(id)).collect();
    let xml = parts::current_part(package, out, &drawing, empty.as_bytes())?;
    let xml = if gone.is_empty() { xml } else { xml.with_bytes(without(&xml, &gone)?) };
    let mut added = Vec::new();
    for held in chart.shapes.iter().filter(|held| held.made) {
        added.extend(anchor(package, &drawing, held, out)?);
    }
    parts::put_part(package, out, &drawing, parts::append_root(&xml, &added)?);
    Ok(())
}

/// The drawing without the anchors of these shapes.
fn without(xml: &crate::xml::XmlPart, gone: &BTreeSet<u32>) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut splice = Splice::new(xml.bytes());
    let (mut depth, mut start, mut id) = (0u32, 0, None);
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(element) => {
                depth += 1;
                if depth == 2 {
                    (start, id) = (span.0, None);
                }
                if id.is_none() && element.name.local == "cNvPr" {
                    id = element.attribute("id").and_then(|id| id.parse::<u32>().ok());
                }
            }
            XmlEvent::End(_) => {
                if depth == 2 && id.is_some_and(|id| gone.contains(&id)) {
                    splice.keep_to(start);
                    splice.skip_to(span.1);
                }
                depth = depth.saturating_sub(1);
            }
            XmlEvent::Text(_) => {}
        }
    }
    Ok(splice.finish())
}

/// The anchor of a new shape, its picture put into the package.
fn anchor(package: &Package, drawing: &str, held: &ChartShape, out: &mut Changes) -> Result<Vec<u8>, SaveRefusal> {
    let mut media = shapes::MediaRels::new();
    let mut names = shapes::Names::default();
    let fills = matches!(held.shape.fill, ShapeFill::Picture(_));
    if (held.shape.kind == ShapeKind::Picture || fills)
        && let Some(image) = held.shape.media.as_ref().and_then(|media| media.image.as_ref())
    {
        let extension = shapes::media_extension(&image.content_type)
            .ok_or_else(|| refused(drawing, "A picture's media type is not one Excel stores"))?;
        let reserved: Vec<String> = out.added.iter().map(|(name, _)| name.clone()).collect();
        let part = super::super::available_part_name(package, "", "xl/media/image", extension, &reserved);
        parts::put_part(package, out, &part, image.bytes.to_vec());
        parts::ensure_content_type(package, out, &part, &image.content_type)?;
        let id = parts::ensure_relationship_target(
            package, out, drawing, IMAGE, &super::super::author::relative_target(drawing, &part), TargetMode::Internal,
        )?;
        if held.shape.kind == ShapeKind::Picture {
            media.insert(held.shape.id, (id, None, None));
        } else {
            names.fills.insert(held.shape.id, id);
        }
    }
    let share = |value: i64| format!("{:.5}", value as f64 / 1_000_000.0);
    let corner = |name: &str, (x, y): (i64, i64)| format!("<cdr:{name}><cdr:x>{}</cdr:x><cdr:y>{}</cdr:y></cdr:{name}>", share(x), share(y));
    let (name, end) = match held.to {
        ChartShapeEnd::Corner(x, y) => ("relSizeAnchor", corner("to", (x, y))),
        ChartShapeEnd::Size(width, height) => ("absSizeAnchor", format!("<cdr:ext cx=\"{width}\" cy=\"{height}\"/>")),
    };
    let mut bytes = format!("<cdr:{name} xmlns:cdr=\"{CHART_DRAWING}\" xmlns:a=\"{DRAWING}\" xmlns:r=\"{RELATIONSHIPS}\">{}{end}", corner("from", held.from)).into_bytes();
    bytes.extend(shapes::in_chart(&held.shape, &names, &media)?);
    bytes.extend(format!("</cdr:{name}>").as_bytes());
    Ok(bytes)
}
