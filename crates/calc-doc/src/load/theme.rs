//! The workbook's theme colours (dc-6yw): the twelve colours of the theme part's colour scheme
//! (`a:clrScheme`), in the scheme's order (dk1, lt1, dk2, lt2, accent1 to accent6, hlink,
//! folHlink), each as `RRGGBB`: an `a:srgbClr`'s value, or an `a:sysClr`'s last colour. A colour
//! that names its theme colour by index (`theme="4"`) reads it from here (calc-host maps the
//! index, which counts lt1 and dk1 first, and applies the tint).

use super::{Events, LoadError, read_xml};
use crate::opc::Package;
use crate::xml::XmlEvent;

const DRAWING_NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// The scheme's colours by their element names, in the scheme's order.
pub(crate) const SCHEME: [&str; 12] = [
    "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];

/// What a theme part gives.
#[derive(Default)]
pub(crate) struct Theme {
    pub(crate) colors: Vec<String>,
    pub(crate) line_widths: Vec<i64>,
    /// The Latin typefaces of headings and of text (`a:majorFont`, `a:minorFont`), empty where not given.
    pub(crate) fonts: [String; 2],
}

/// The colours of the theme part `part`, in [`SCHEME`]'s order (a colour the part does not give
/// is empty), and the widths in EMU of the format scheme's line styles
/// (`a:lnStyleLst` `a:ln w`, in order): what a shape's `a:lnRef idx` 1, 2 and 3 draw with (dc-zjsg.2).
pub(crate) fn read_theme_parts(package: &Package, part: &str) -> Result<Theme, LoadError> {
    parts_of(&read_xml(package, part)?)
}

/// The fills and shadows of the format scheme of the theme part `part`; those of Excel's own theme for a workbook without one.
pub(crate) fn read_formats(package: &Package, part: Option<&str>) -> calc_doc_model::ThemeFormats {
    let read = |xml: &crate::xml::XmlPart| super::drawing::theme_formats(xml).unwrap_or_default();
    match part {
        Some(part) => read_xml(package, part).map(|xml| read(&xml)).unwrap_or_default(),
        None => read(&crate::xml::XmlPart::new(
            "theme.xml".into(),
            include_bytes!("office_formats.xml").to_vec(),
            crate::xml::XmlLimits::default(),
        )),
    }
}

/// The colors and typefaces of a file that has a theme, a color scheme or a font scheme.
pub fn theme_file(bytes: &[u8]) -> Option<calc_doc_model::ThemeLooks> {
    let bytes = if bytes.starts_with(b"PK") { packed_theme(bytes)? } else { bytes.to_vec() };
    let xml = crate::xml::XmlPart::new("theme.xml".into(), bytes, crate::xml::XmlLimits::default());
    let theme = parts_of(&xml).ok()?;
    Some(calc_doc_model::ThemeLooks { colors: theme.colors, fonts: theme.fonts })
}

/// The theme of a theme file (.thmx) or of an Office document.
fn packed_theme(bytes: &[u8]) -> Option<Vec<u8>> {
    let package = crate::Package::open(std::sync::Arc::new(crate::MemorySource::new(bytes.to_vec())), &crate::OpenPolicy::default()).ok()?;
    let follow = |from: Option<&str>, kind: &str| {
        package.relationships_of(from)?.items().iter().find(|link| link.kind.ends_with(kind))?.resolved.clone()
    };
    let document = follow(None, "/officeDocument")?;
    package.read_part(&follow(Some(&document), "/theme")?).ok()
}

fn parts_of(xml: &crate::xml::XmlPart) -> Result<Theme, LoadError> {
    let mut events = Events::new(xml);
    let mut line_widths = Vec::new();
    let mut in_lines = false;
    let mut fonts = [String::new(), String::new()];
    let mut font: Option<usize> = None;
    let mut colors = vec![String::new(); SCHEME.len()];
    let mut current: Option<usize> = None;
    let mut in_scheme = false;
    let mut depth = 0u32;
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element)) => {
                depth += 1;
                let local = element.name.local.as_str();
                let drawing = element.name.namespace.as_deref() == Some(DRAWING_NAMESPACE);
                if drawing && local == "clrScheme" {
                    in_scheme = true;
                } else if drawing && local == "lnStyleLst" {
                    in_lines = true;
                } else if in_lines && drawing && local == "ln" {
                    line_widths.push(element.attribute("w").and_then(|w| w.trim().parse().ok()).unwrap_or(0));
                } else if drawing && matches!(local, "majorFont" | "minorFont") {
                    font = Some(usize::from(local == "minorFont"));
                } else if let ("latin", Some(index), true) = (local, font, drawing) {
                    // The name reaches markup, quoted there; a control character is no part of one.
                    if let Some(face) = element.attribute("typeface").map(str::trim)
                        && !face.starts_with('+')
                        && !face.chars().any(char::is_control)
                    {
                        fonts[index] = face.to_owned();
                    }
                } else if in_scheme
                    && drawing
                    && let Some(index) = SCHEME.iter().position(|n| *n == local)
                {
                    current = Some(index);
                } else if let (Some(index), true) = (current, drawing) {
                    let value = match local {
                        "srgbClr" => element.attribute("val"),
                        "sysClr" => element.attribute("lastClr"),
                        _ => None,
                    };
                    // Only `RRGGBB` is a colour; the value reaches markup as an attribute (dc-psyfa).
                    if let Some(value) = value.map(str::trim)
                        && colors[index].is_empty()
                        && value.len() == 6
                        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
                    {
                        colors[index] = value.to_ascii_uppercase();
                    }
                }
            }
            Some(XmlEvent::End(name)) => {
                depth = depth.saturating_sub(1);
                let drawing = name.namespace.as_deref() == Some(DRAWING_NAMESPACE);
                if drawing && name.local == "clrScheme" {
                    in_scheme = false;
                } else if drawing && name.local == "lnStyleLst" {
                    in_lines = false;
                } else if drawing && matches!(name.local.as_str(), "majorFont" | "minorFont") {
                    font = None;
                } else if drawing && SCHEME.contains(&name.local.as_str()) {
                    current = None;
                }
                if depth == 0 {
                    break;
                }
            }
            Some(XmlEvent::Text(_)) => {}
            None => break,
        }
    }
    Ok(Theme { colors, line_widths, fonts })
}
