//! Saving the theme's colors and typefaces that took the place of the file's (dc-3zb90). The rest of the part keeps its bytes.
use super::author::Changes;
use super::controls::escape;
use super::reader::Reader;
use super::text::{RawTag, Splice};
use super::{SaveRefusal, parts};
use crate::load::{THEME, theme::SCHEME, workbook_part_of};
use crate::opc::Package;
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::ThemeLooks;

const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NAME: &str = "xl/theme/theme1.xml";
const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.theme+xml";

pub(super) fn write(package: &Package, workbook: &str, after: &ThemeLooks, out: &mut Changes) -> Result<(), SaveRefusal> {
    let held = workbook_part_of(package, workbook, THEME).map_err(|error| SaveRefusal::InvalidPart {
        part: workbook.into(),
        detail: error.to_string(),
    })?;
    let name = held.clone().unwrap_or_else(|| NAME.into());
    let xml = parts::current_part(package, out, &name, new_theme().as_bytes())?;
    let bytes = rewritten(&xml, after)?;
    if held.is_none() {
        parts::ensure_content_type(package, out, &name, CONTENT_TYPE)?;
        parts::ensure_relationship(package, out, workbook, THEME, &name)?;
    }
    parts::put_part(package, out, &name, bytes);
    Ok(())
}

/// What an element is the place of.
enum Place {
    Color(usize),
    Font(usize),
}

fn rewritten(xml: &XmlPart, after: &ThemeLooks) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let source = xml.bytes();
    let mut splice = Splice::new(source);
    let (mut in_scheme, mut font) = (false, None);
    let mut open: Option<(Place, (usize, usize), String)> = None;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(element) if element.name.namespace.as_deref() == Some(DRAWING) && open.is_none() => {
                let local = element.name.local.as_str();
                let place = match local {
                    "clrScheme" => {
                        in_scheme = true;
                        None
                    }
                    "majorFont" | "minorFont" => {
                        font = Some(usize::from(local == "minorFont"));
                        None
                    }
                    "latin" => font.map(Place::Font),
                    _ if in_scheme => SCHEME.iter().position(|name| *name == local).map(Place::Color),
                    _ => None,
                };
                if let Some(place) = place {
                    let prefix = String::from_utf8_lossy(RawTag::parse(&source[span.0..span.1]).prefix()).into_owned();
                    open = Some((place, span, prefix));
                }
            }
            XmlEvent::End(name) if name.namespace.as_deref() == Some(DRAWING) => {
                let local = name.local.as_str();
                let ends = match &open {
                    Some((Place::Color(index), ..)) => SCHEME[*index] == local,
                    Some((Place::Font(_), ..)) => local == "latin",
                    None => false,
                };
                if ends && let Some((place, start, a)) = open.take() {
                    let new = match place {
                        Place::Color(index) => after.colors.get(index).filter(|rgb| rgb.len() == 6)
                            .map(|rgb| format!("<{a}{local}><{a}srgbClr val=\"{rgb}\"/></{a}{local}>")),
                        Place::Font(index) => Some(&after.fonts[index]).filter(|face| !face.is_empty())
                            .map(|face| format!("<{a}latin typeface=\"{}\"/>", escape(face).replace('"', "&quot;"))),
                    };
                    let place = (start.0, start.1.max(span.1));
                    if let Some(new) = new.filter(|new| !same(&source[place.0..place.1], new, &a)) {
                        splice.replace(place, new.as_bytes());
                    }
                }
                match local {
                    "clrScheme" => in_scheme = false,
                    "majorFont" | "minorFont" => font = None,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(splice.finish())
}

/// Whether what the file has says the same: the color of a system color, a typeface with its details.
fn same(held: &[u8], new: &str, prefix: &str) -> bool {
    let held = String::from_utf8_lossy(held);
    let value = |text: &str, key: &str| {
        let start = text.find(&format!(" {key}=\""))? + key.len() + 3;
        Some(text[start..].split('"').next()?.to_ascii_uppercase())
    };
    if held.starts_with(&format!("<{prefix}latin")) {
        value(&held, "typeface") == value(new, "typeface")
    } else {
        // A color with a change of its own (`a:lumMod` and the like) is not one of these.
        value(&held, "lastClr").or_else(|| value(&held, "val")) == value(new, "val")
    }
}

/// The Office theme of current Excel, for a workbook without one.
fn new_theme() -> String {
    let colors: String = SCHEME.iter().map(|name| format!("<a:{name}><a:srgbClr val=\"000000\"/></a:{name}>")).collect();
    let font = |name: &str, face: &str| format!("<a:{name}><a:latin typeface=\"{face}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:{name}>");
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = |width: u32| format!("<a:ln w=\"{width}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\">{fill}<a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>");
    let plain = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "<a:theme xmlns:a=\"{DRAWING}\" name=\"Office Theme\"><a:themeElements><a:clrScheme name=\"Office\">{colors}</a:clrScheme>\
         <a:fontScheme name=\"Office\">{}{}</a:fontScheme><a:fmtScheme name=\"Office\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst>\
         <a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{plain}{plain}{plain}</a:effectStyleLst>\
         <a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        font("majorFont", "Aptos Display"), font("minorFont", "Aptos Narrow"), line(12700), line(19050), line(25400),
    )
}
