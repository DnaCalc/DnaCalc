//! Writing the pictures of a sheet's headers and footers: a VML drawing with one shape for each, and `legacyDrawingHF`.
use super::{SaveRefusal, author::Changes, parts};
use crate::{
    load::MAIN_NAMESPACE,
    opc::{Package, TargetMode},
    xml::XmlEvent,
};
use calc_doc_model::{HeaderPicture, VML_ONE};
use std::collections::{BTreeMap, BTreeSet};

const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const VML_TYPE: &str = "application/vnd.openxmlformats-officedocument.vmlDrawing";
/// What follows `legacyDrawingHF` in a worksheet.
const AFTER: &[&str] = &["drawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst"];
const PICTURE_TYPE: &str = "<v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" \
path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:stroke joinstyle=\"miter\"/><v:formulas>\
<v:f eqn=\"if lineDrawn pixelLineWidth 0\"/><v:f eqn=\"sum @0 1 0\"/><v:f eqn=\"sum 0 0 @1\"/><v:f eqn=\"prod @2 1 2\"/>\
<v:f eqn=\"prod @3 21600 pixelWidth\"/><v:f eqn=\"prod @3 21600 pixelHeight\"/><v:f eqn=\"sum @0 0 1\"/>\
<v:f eqn=\"prod @6 1 2\"/><v:f eqn=\"prod @7 21600 pixelWidth\"/><v:f eqn=\"sum @8 21600 0\"/>\
<v:f eqn=\"prod @7 21600 pixelHeight\"/><v:f eqn=\"sum @10 21600 0\"/></v:formulas>\
<v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype>";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn refuse(sheet: &str, detail: &str) -> SaveRefusal {
    SaveRefusal::InvalidPart { part: sheet.into(), detail: detail.into() }
}

/// Whether every picture can be written.
pub(crate) fn check(sheet: &str, pictures: &BTreeMap<String, HeaderPicture>) -> Result<(), SaveRefusal> {
    for (place, picture) in pictures {
        if !calc_doc_model::is_header_picture_place(place) {
            return Err(refuse(sheet, "A header or footer has no such place for a picture (dc-3zb90)"));
        }
        if super::shapes::media_extension(&picture.image.content_type).is_none() {
            return Err(refuse(sheet, "The media type of a header or footer picture is not one Excel stores (dc-3zb90)"));
        }
        if picture.width <= 0 || picture.height <= 0 {
            return Err(refuse(sheet, "A header or footer picture has no size (dc-3zb90)"));
        }
    }
    Ok(())
}

fn shape(place: &str, picture: &HeaderPicture, number: usize, id: &str) -> String {
    let points = |emu: i64| emu as f64 / 12_700.;
    let mut look = String::new();
    for (side, part) in ["cropleft", "croptop", "cropright", "cropbottom"].iter().zip(picture.crop) {
        if part != 0 {
            look += &format!(" {side}=\"{part}f\"");
        }
    }
    if picture.gain != VML_ONE {
        look += &format!(" gain=\"{}f\"", picture.gain);
    }
    if picture.black_level != 0 {
        look += &format!(" blacklevel=\"{}f\"", picture.black_level);
    }
    if picture.grayscale {
        look += " grayscale=\"t\"";
    }
    if picture.bilevel {
        look += " bilevel=\"t\"";
    }
    let shape = if picture.keeps_shape { "" } else { " aspectratio=\"f\"" };
    format!(
        "<v:shape id=\"{place}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t75\" style='position:absolute;margin-left:0;margin-top:0;\
         width:{}pt;height:{}pt;z-index:{}'><v:imagedata o:relid=\"{id}\" o:title=\"{}\"{look}/>\
         <o:lock v:ext=\"edit\" rotation=\"t\"{shape}/></v:shape>",
        1025 + number, points(picture.width), points(picture.height), number + 1, escape(&picture.title),
    )
}

pub(super) fn write(
    package: &Package,
    workbook: &str,
    sheet: &str,
    pictures: &BTreeMap<String, HeaderPicture>,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    check(sheet, pictures)?;
    let held = crate::load::header_pictures::header_drawing(package, sheet);
    let original = super::sheets::read_sheet(package, sheet)?;
    let xml = parts::current_part(package, out, sheet, original.bytes())?;
    if pictures.is_empty() {
        let Some((id, drawing)) = held else { return Ok(()) };
        let mut reader = super::reader::Reader::new(&xml);
        let mut splice = super::text::Splice::new(xml.bytes());
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(element) = event
                && element.name.is(MAIN_NAMESPACE, "legacyDrawingHF")
            {
                splice.keep_to(span.0);
                splice.skip_to(reader.element_end()?);
            }
        }
        let bytes = splice.finish();
        parts::put_part(package, out, sheet, bytes);
        parts::remove_relationship_ids(package, out, sheet, &BTreeSet::from([id]))?;
        return super::controls_edit::remove_part(package, out, &drawing);
    }
    let reserved = |out: &Changes| out.added.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
    // A drawing of its own: the sheet may be a copy that still names the drawing of the sheet it was made from.
    let drawing = match &held {
        Some((_, part)) => part.clone(),
        None => super::author::available_part_name(package, workbook, "drawings/vmlDrawing", "vml", &reserved(out)),
    };
    let mut written: Vec<(std::sync::Arc<[u8]>, String)> = Vec::new();
    let mut shapes = String::new();
    // The part's name is taken before its pictures are, so that relationships have somewhere to stand.
    parts::put_part(package, out, &drawing, Vec::new());
    for (number, (place, picture)) in pictures.iter().enumerate() {
        let image = &picture.image;
        let same = |part: &&crate::opc::Part| part.size() == image.size
            && (image.bytes.is_empty() || package.read_part(&image.part).is_ok_and(|held| held[..] == image.bytes[..]));
        let part = if package.part(&image.part).filter(same).is_some() {
            image.part.clone()
        } else if let Some((_, part)) = written.iter().find(|(bytes, _)| *bytes == image.bytes) {
            part.clone()
        } else if image.bytes.is_empty() {
            return Err(refuse(sheet, "The image of a header or footer picture is not held (dc-3zb90)"));
        } else {
            let extension = super::shapes::media_extension(&image.content_type).unwrap_or("png");
            let part = super::author::available_part_name(package, workbook, "media/image", extension, &reserved(out));
            parts::put_part(package, out, &part, image.bytes.to_vec());
            parts::ensure_content_type(package, out, &part, &image.content_type)?;
            written.push((image.bytes.clone(), part.clone()));
            part
        };
        let id = parts::ensure_relationship_target(
            package, out, &drawing, &format!("{RELATIONSHIPS}/image"), &super::author::relative_target(&drawing, &part), TargetMode::Internal,
        )?;
        shapes += &shape(place, picture, number, &id);
    }
    let vml = format!(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
         xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/>\
         </o:shapelayout>{PICTURE_TYPE}{shapes}</xml>"
    );
    parts::put_part(package, out, &drawing, vml.into_bytes());
    if held.is_some() {
        return Ok(());
    }
    parts::ensure_content_type(package, out, &drawing, VML_TYPE)?;
    let id = parts::ensure_relationship(package, out, sheet, &format!("{RELATIONSHIPS}/vmlDrawing"), &drawing)?;
    let element = format!("<legacyDrawingHF xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{RELATIONSHIPS}\" r:id=\"{id}\"/>");
    let bytes = parts::worksheet_child(&xml, "legacyDrawingHF", element.as_bytes(), AFTER)?;
    parts::put_part(package, out, sheet, bytes);
    Ok(())
}
