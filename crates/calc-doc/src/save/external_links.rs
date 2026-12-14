//! Preserve the link parts and relationship identities while rewriting their saved targets.

use super::{
    SaveRefusal,
    reader::Reader,
    strings::read_part,
    text::{RawTag, Splice},
};
use crate::{
    load,
    opc::{Package, TargetMode},
    xml::XmlEvent,
};
use calc_doc_model::ModelRoot;
use std::collections::BTreeMap;

const LINK_PATH: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

pub(super) fn rewrite(
    package: &Package,
    workbook: &str,
    base: &ModelRoot,
    model: &ModelRoot,
    parts: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), SaveRefusal> {
    let changes = model
        .definitions()
        .external_books()
        .filter_map(|(number, new)| {
            let old = base.definitions().external_book(number)?;
            (old != new).then_some((number, old, new))
        })
        .collect::<Vec<_>>();
    if changes.is_empty() {
        return Ok(());
    }
    let invalid = |part: &str, message: &str| SaveRefusal::InvalidPart {
        part: part.into(),
        detail: message.to_owned(),
    };
    let link_parts = load::external_link_parts(package, workbook)
        .map_err(|error| invalid(workbook, &error.to_string()))?;
    for (number, old, new) in changes {
        let part = link_parts
            .get(number as usize - 1)
            .and_then(Option::as_deref)
            .ok_or_else(|| invalid(workbook, "External book is missing its link part"))?;
        let relationships = package
            .relationships_of(Some(part))
            .ok_or_else(|| invalid(part, "External book is missing its relationships"))?;
        let new_target = new
            .target
            .as_deref()
            .ok_or_else(|| invalid(part, "External book is missing its replacement target"))?;
        // Every externalLinkPath relationship in this part is a URL for the same source.
        let ids = relationships
            .items()
            .iter()
            .filter(|item| item.kind == LINK_PATH && item.mode == TargetMode::External)
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Err(invalid(
                part,
                "External book is missing its link-target relationship",
            ));
        }
        let xml = read_part(package, relationships.part())?;
        let mut reader = Reader::new(&xml);
        let mut splice = Splice::new(xml.bytes());
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(element) = event
                && element.name.is(RELATIONSHIPS, "Relationship")
                && element.attribute("Id").is_some_and(|id| ids.contains(&id))
            {
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                splice.replace(
                    span,
                    &tag.rebuilt(&[("Target", Some(new_target))], tag.is_empty()),
                );
            }
        }
        parts.insert(relationships.part().into(), splice.finish());
        if old.sheets.iter().any(|sheet| sheet.cached) {
            let xml = read_part(package, part)?;
            let mut reader = Reader::new(&xml);
            let mut splice = Splice::new(xml.bytes());
            while let Some((event, span)) = reader.next()? {
                if let XmlEvent::Start(element) = event
                    && element.name.is(load::MAIN_NAMESPACE, "sheetDataSet")
                {
                    splice.replace((span.0, reader.element_end()?), b"");
                }
            }
            parts.insert(part.into(), splice.finish());
        }
    }
    Ok(())
}
