//! A chart copied from one the file holds: written from that chart's part, with copies of the parts it uses.

use super::super::{author::Changes, parts, text};
use super::{SaveRefusal, content_changed, source};
use crate::opc::{Package, TargetMode};
use calc_doc_model::{Chart, ModelRoot};

fn refused(part: &str, detail: &str) -> SaveRefusal {
    SaveRefusal::ChartNotModelled { part: part.to_owned(), detail: detail.into(), owner: "dc-sei2d" }
}

/// The copy's part: the source's bytes, with what the copy states otherwise.
pub(super) fn render(package: &Package, base: &ModelRoot, chart: &Chart) -> Result<Vec<u8>, SaveRefusal> {
    let part = chart.copy_of.as_deref().unwrap_or_default();
    let held = base.definitions().all_charts().flat_map(|(_, held)| held).find(|held| held.part == part)
        .ok_or_else(|| refused(part, "The chart this one was copied from is not in the file"))?;
    // What belongs to the frame or tells where the chart comes from is not in the chart's part.
    let mut same = chart.clone();
    (same.part, same.copy_of, same.made) = (held.part.clone(), held.copy_of.clone(), held.made);
    (same.drawing_id, same.edit_as) = (held.drawing_id, held.edit_as.clone());
    if content_changed(held, &same) {
        if super::modern::is_modern(held) {
            return Err(refused(part, "A chart of this kind is copied as it is in the file only"));
        }
        same.anchor = held.anchor;
        return source(package, base, held, &same);
    }
    Ok(super::super::strings::read_part(package, part)?.bytes().to_vec())
}

/// The parts the source chart uses (its style, its colors, the workbook it embeds, the shapes drawn in it), each once
/// more for the copy, under the relationship ids that the chart's part names.
pub(super) fn companions(package: &Package, chart: &Chart, out: &mut Changes) -> Result<(), SaveRefusal> {
    let source = chart.copy_of.as_deref().unwrap_or_default();
    let Some(own) = package.relationships_of(Some(source)) else { return Ok(()) };
    let rels_of = |part: &str| {
        let (folder, file) = part.rsplit_once('/').map_or(("", part), |(folder, file)| (folder, file));
        if folder.is_empty() { format!("_rels/{file}.rels") } else { format!("{folder}/_rels/{file}.rels") }
    };
    let mut rels = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">".to_vec();
    for used in own.items() {
        let target = match (used.mode, used.resolved.as_deref()) {
            (TargetMode::Internal, Some(part)) if package.part(part).is_some() => {
                let (stem, extension) = part.rsplit_once('.').unwrap_or((part, "xml"));
                let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
                let reserved = out.added.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
                let copy = super::super::available_part_name(package, "", stem, extension, &reserved);
                parts::put_part(package, out, &copy, part_bytes(package, part)?);
                if let Some(kind) = package.content_types().of(part) {
                    parts::ensure_content_type(package, out, &copy, kind)?;
                }
                // What such a part uses in turn, the pictures of a drawing, both may use: they lie in one folder.
                if let Some(inner) = package.relationships_of(Some(part)) {
                    parts::put_part(package, out, &rels_of(&copy), part_bytes(package, inner.part())?);
                }
                super::super::author::relative_target(&chart.part, &copy)
            }
            (TargetMode::Internal, _) => return Err(refused(source, "The chart uses a part that is not in the file")),
            (TargetMode::External, _) => used.target.clone(),
        };
        rels.extend(b"<Relationship");
        for (name, value) in [("Id", used.id.as_str()), ("Type", used.kind.as_str()), ("Target", target.as_str())] {
            rels.extend(format!(" {name}=").as_bytes());
            text::attribute_value(value, &mut rels);
        }
        if used.mode == TargetMode::External {
            rels.extend(b" TargetMode=\"External\"");
        }
        rels.extend(b"/>");
    }
    rels.extend(b"</Relationships>");
    parts::put_part(package, out, &rels_of(&chart.part), rels);
    Ok(())
}

fn part_bytes(package: &Package, name: &str) -> Result<Vec<u8>, SaveRefusal> {
    package.read_part(name).map_err(|error| SaveRefusal::Part { part: name.to_owned(), error })
}
