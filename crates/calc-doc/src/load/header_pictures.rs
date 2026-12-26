//! The pictures of a sheet's headers and footers: shapes named after their place (`LH`, `CFEVEN`) in a VML drawing of
//! their own, beside the one that notes and controls have.
use super::drawing::{Node, part_tree};
use crate::opc::{Package, TargetMode};
use calc_doc_model::{HeaderPicture, PictureMedia, VML_ONE, is_header_picture_place};
use std::collections::BTreeMap;

const MEDIA_LIMIT: u64 = 32 * 1024 * 1024;

/// The worksheet's VML drawings: the relationship and the part, and whether it holds header and footer pictures.
fn drawings(package: &Package, sheet: &str) -> Vec<(String, String, bool)> {
    let relationships = package.relationships_of(Some(sheet)).into_iter().flat_map(|held| held.items());
    relationships
        .filter(|held| held.kind.ends_with("/vmlDrawing") && held.mode == TargetMode::Internal)
        .filter_map(|held| {
            let part = held.resolved.clone()?;
            let pictures = part_tree(package, &part).is_some_and(|root| !shapes(&root).is_empty());
            Some((held.id.clone(), part, pictures))
        })
        .collect()
}

/// The drawing of the sheet's notes and controls.
pub(crate) fn sheet_drawing(package: &Package, sheet: &str) -> Option<(String, String)> {
    drawings(package, sheet).into_iter().find(|(_, _, pictures)| !pictures).map(|(id, part, _)| (id, part))
}

/// The drawing of the pictures in its headers and footers.
pub(crate) fn header_drawing(package: &Package, sheet: &str) -> Option<(String, String)> {
    drawings(package, sheet).into_iter().find(|(_, _, pictures)| *pictures).map(|(id, part, _)| (id, part))
}

fn shapes(root: &Node) -> Vec<&Node> {
    root.children.iter()
        .filter(|shape| shape.local == "shape" && shape.child("ClientData").is_none())
        .filter(|shape| shape.attribute("id").is_some_and(is_header_picture_place) && shape.child("imagedata").is_some())
        .collect()
}

/// A VML fraction: `19661f`, or a decimal number.
fn fraction(text: Option<&str>, absent: i64) -> i64 {
    let Some(text) = text.map(str::trim) else { return absent };
    let read = match text.strip_suffix('f') {
        Some(units) => units.parse::<f64>().ok(),
        None => text.parse::<f64>().ok().map(|value| value * VML_ONE as f64),
    };
    read.filter(|value| value.abs() < 1e9).map_or(absent, |value| value.round() as i64)
}

/// A length of a CSS style, in EMU.
fn length(style: &str, name: &str) -> Option<i64> {
    let text = style.split(';').filter_map(|part| part.split_once(':')).find(|(key, _)| key.trim() == name)?.1.trim();
    let at = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let unit = match &text[at..] {
        "in" => 914_400.,
        "cm" => 360_000.,
        "mm" => 36_000.,
        "px" | "" => 9_525.,
        "pt" => 12_700.,
        _ => return None,
    };
    text[..at].trim().parse::<f64>().ok().map(|value| (value * unit).round() as i64)
}

fn is_true(text: Option<&str>) -> bool {
    matches!(text, Some("t" | "true" | "1"))
}

pub(crate) fn read(package: &Package, sheet: &str) -> BTreeMap<String, HeaderPicture> {
    let mut out = BTreeMap::new();
    let Some((_, drawing)) = header_drawing(package, sheet) else { return out };
    let Some(root) = part_tree(package, &drawing) else { return out };
    let relationships = package.relationships_of(Some(&drawing));
    for shape in shapes(&root) {
        let (Some(place), Some(data)) = (shape.attribute("id"), shape.child("imagedata")) else { continue };
        let id = data.attribute("o:relid").or_else(|| data.attribute("r:id"));
        let part = relationships.and_then(|held| {
            held.items().iter().find(|held| Some(held.id.as_str()) == id && held.mode == TargetMode::Internal)?.resolved.clone()
        });
        let Some((part, held)) = part.and_then(|part| package.part(&part).map(|held| (part.clone(), held))) else { continue };
        let size = held.size();
        let bytes = if size <= MEDIA_LIMIT { package.read_part(&part).unwrap_or_default() } else { Vec::new() };
        let content_type = package.content_types().of(&part).unwrap_or("application/octet-stream").to_owned();
        let style = shape.attribute("style").unwrap_or_default();
        let (Some(width), Some(height)) = (length(style, "width"), length(style, "height")) else { continue };
        out.insert(place.to_owned(), HeaderPicture {
            crop: ["cropleft", "croptop", "cropright", "cropbottom"].map(|side| fraction(data.attribute(side), 0)),
            gain: fraction(data.attribute("gain"), VML_ONE),
            black_level: fraction(data.attribute("blacklevel"), 0),
            grayscale: is_true(data.attribute("grayscale")),
            bilevel: is_true(data.attribute("bilevel")),
            keeps_shape: shape.child("lock").is_none_or(|lock| lock.attribute("aspectratio") != Some("f")),
            ..HeaderPicture::new(
                PictureMedia { part, content_type, size, bytes: bytes.into() },
                data.attribute("o:title").unwrap_or_default().to_owned(), width, height,
            )
        });
    }
    out
}
