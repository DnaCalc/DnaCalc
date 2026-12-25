//! Saving the custom XML items a macro added, changed or deleted (`Workbook.CustomXMLParts`, dc-3zb90).
use super::author::Changes;
use super::{SaveRefusal, controls_edit, manifest, parts};
use crate::custom_xml::{CustomXmlPart, HeldPart, held_parts};
use crate::load::manifest::CUSTOM_XML;
use crate::opc::Package;
use std::collections::BTreeSet;

/// Writes what differs between the file's items and `after`, by their IDs. An item that did not change keeps its bytes; one
/// that a macro added and never loaded has no XML and is left out.
pub(super) fn write(package: &Package, workbook: &str, after: &[CustomXmlPart], out: &mut Changes) -> Result<(), SaveRefusal> {
    let held = held_parts(package)
        .map_err(|error| SaveRefusal::Part { part: "customXml".into(), error })?;
    for old in &held {
        match after.iter().find(|new| new.id == old.part.id && !new.content.is_empty()) {
            None => remove(package, workbook, old, out)?,
            Some(new) => {
                if new.content != old.part.content {
                    parts::put_part(package, out, &old.item, new.content.clone());
                }
                if new.schemas != old.part.schemas && let Some(props) = &old.props {
                    parts::put_part(package, out, props, manifest::item_properties(&new.id, &new.schemas));
                }
            }
        }
    }
    let mut used: Vec<u32> = out.added.iter()
        .filter_map(|(name, _)| name.strip_prefix("customXml/item")?.strip_suffix(".xml")?.parse().ok())
        .collect();
    for new in after.iter().filter(|new| !new.content.is_empty() && !held.iter().any(|old| old.part.id == new.id)) {
        let n = manifest::free_number_beyond(package, &used);
        used.push(n);
        let files = manifest::new_parts_for(n, new.content.clone(), &new.schemas, &new.id);
        parts::ensure_content_type(package, out, &files.item.0, manifest::ITEM_CONTENT_TYPE)?;
        parts::ensure_content_type(package, out, &files.props.0, manifest::PROPS_CONTENT_TYPE)?;
        parts::ensure_content_type(package, out, &files.relationships.0, manifest::RELATIONSHIPS_CONTENT_TYPE)?;
        parts::ensure_relationship(package, out, workbook, CUSTOM_XML, &files.item.0)?;
        out.added.extend([files.item, files.props, files.relationships]);
    }
    Ok(())
}

fn remove(package: &Package, workbook: &str, old: &HeldPart, out: &mut Changes) -> Result<(), SaveRefusal> {
    for from in [Some(workbook), None] {
        let ids: BTreeSet<String> = package.relationships_of(from).into_iter().flat_map(|links| links.items())
            .filter(|link| link.resolved.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(&old.item)))
            .map(|link| link.id.clone())
            .collect();
        parts::remove_relationship_ids(package, out, from.unwrap_or(""), &ids)?;
    }
    let (folder, file) = old.item.rsplit_once('/').unwrap_or(("", &old.item));
    let links = if folder.is_empty() { format!("_rels/{file}.rels") } else { format!("{folder}/_rels/{file}.rels") };
    let links = Some(links).filter(|name| package.part(name).is_some());
    for name in old.props.iter().chain(&links).chain([&old.item]) {
        controls_edit::remove_part(package, out, name)?;
    }
    Ok(())
}
