//! Preserve the link parts and relationship identities while rewriting their saved targets.

use super::{
    SaveRefusal,
    reader::Reader,
    strings::read_part,
    text::{self, RawTag, Splice},
};
use crate::{
    load,
    opc::{Package, TargetMode},
    xml::{XmlEvent, XmlPart},
};
use calc_doc_model::{CachedValue, ExternalBook, ModelRoot};
use std::collections::BTreeMap;

const LINK_PATH: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CONTENT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml";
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
            ((&old.target, &old.absolute_target, &old.sheets) != (&new.target, &new.absolute_target, &new.sheets)).then_some((number, old, new))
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
        if (&old.target, &old.absolute_target) == (&new.target, &new.absolute_target) {
            let xml = with_names(read_part(package, part)?, part, new)?;
            parts.insert(part.into(), with_values(&xml, part, new)?);
            continue;
        }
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
        let xml = with_names(read_part(package, part)?, part, new)?;
        if new.sheets.iter().any(|sheet| sheet.cached) {
            parts.insert(part.into(), with_values(&xml, part, new)?);
        } else if old.sheets.iter().any(|sheet| sheet.cached) {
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
        } else if old.sheets != new.sheets {
            parts.insert(part.into(), xml.bytes().to_vec());
        }
    }
    Ok(())
}

/// The names of the sheets that a link knows. The values are listed by the places of these names.
fn sheet_names(book: &ExternalBook) -> String {
    let mut names = String::from("<sheetNames>");
    for sheet in &book.sheets {
        names.push_str("<sheetName val=");
        let mut value = Vec::new();
        text::attribute_value(&sheet.name, &mut value);
        names.push_str(&String::from_utf8(value).expect("escaped text"));
        names.push_str("/>");
    }
    names.push_str("</sheetNames>");
    names
}

/// The link's part with the names that the sheets of `book` have now, and with those that came since; as it was where
/// these are the ones it has.
fn with_names(xml: XmlPart, part: &str, book: &ExternalBook) -> Result<XmlPart, SaveRefusal> {
    let mut reader = Reader::new(&xml);
    let mut held = Vec::new();
    let mut place = None;
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(element) = event else { continue };
        if element.name.is(load::MAIN_NAMESPACE, "sheetName") {
            held.push(element.attribute("val").unwrap_or_default().to_owned());
        } else if element.name.is(load::MAIN_NAMESPACE, "sheetNames") {
            place = Some(span.0);
        } else if place.is_some() {
            break;
        }
    }
    let Some(start) = place.filter(|_| !held.iter().eq(book.sheets.iter().map(|sheet| &sheet.name))) else { return Ok(xml) };
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    while let Some((_, span)) = reader.next()? {
        if span.0 == start {
            splice.replace((start, reader.element_end()?), sheet_names(book).as_bytes());
            break;
        }
    }
    let bytes = splice.finish();
    Ok(XmlPart::new(part.into(), bytes, crate::xml::XmlLimits::default()))
}

/// Writes the links that the package does not have yet: a part for each, named by the workbook in the order of their
/// numbers.
pub(super) fn add(
    package: &Package,
    workbook: &str,
    base: &ModelRoot,
    model: &ModelRoot,
    out: &mut super::author::Changes,
) -> Result<(), SaveRefusal> {
    let new: Vec<_> = model.definitions().external_books().filter(|(number, _)| base.definitions().external_book(*number).is_none()).collect();
    if new.is_empty() || base.definitions().has_unread_external_books() {
        return Ok(());
    }
    let folder = workbook.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
    let mut references = String::new();
    for (_, book) in new {
        let taken = |name: &String| package.part(name).is_some() || out.added.iter().any(|(added, _)| added == name);
        let file = (1..).map(|n| format!("externalLinks/externalLink{n}.xml")).find(|file| !taken(&format!("{folder}{file}"))).expect("a free name");
        let part = format!("{folder}{file}");
        let names = sheet_names(book);
        let target = book.target.as_deref().unwrap_or_default();
        out.added.push((part.clone(), Vec::new()));
        let id = super::parts::ensure_external_relationship(package, out, &part, LINK_PATH, target)?;
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<externalLink xmlns="{}"><externalBook xmlns:r="{OFFICE}" r:id="{id}">{names}</externalBook></externalLink>"#,
            load::MAIN_NAMESPACE
        );
        let xml = XmlPart::new(part.as_str().into(), xml.into_bytes(), crate::xml::XmlLimits::default());
        let content = with_values(&xml, &part, book)?;
        out.added.iter_mut().find(|(name, _)| *name == part).expect("the new part").1 = content;
        super::parts::ensure_content_type(package, out, &part, CONTENT)?;
        let id = super::parts::ensure_relationship_target(package, out, workbook, load::external::EXTERNAL_LINK, &file, TargetMode::Internal)?;
        references.push_str(&format!(r#"<externalReference xmlns:r="{OFFICE}" r:id="{id}"/>"#));
    }
    let xml = super::parts::current_part(package, out, workbook, b"")?;
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    let mut after = None;
    let mut listed = None;
    while let Some((event, _)) = reader.next()? {
        let XmlEvent::Start(element) = event else { continue };
        let is = |name| element.name.is(load::MAIN_NAMESPACE, name);
        if is("externalReferences") {
            let end = reader.element_end()?;
            // Before the end tag of the list that is there.
            listed = xml.bytes()[..end].iter().rposition(|byte| *byte == b'<');
        } else if is("sheets") || is("functionGroups") {
            after = Some(reader.element_end()?);
        }
    }
    match (listed, after) {
        (Some(at), _) => splice.replace((at, at), references.as_bytes()),
        (None, Some(at)) => splice.replace((at, at), format!("<externalReferences>{references}</externalReferences>").as_bytes()),
        _ => return Err(SaveRefusal::InvalidPart { part: workbook.into(), detail: "The workbook has no sheets".into() }),
    }
    let bytes = splice.finish();
    if let Some((_, held)) = out.added.iter_mut().find(|(name, _)| name == workbook) {
        *held = bytes;
    } else {
        out.rewritten.insert(workbook.to_owned(), bytes);
    }
    Ok(())
}

/// The link's part with the values of `book` in place of the ones it had.
fn with_values(xml: &XmlPart, part: &str, book: &ExternalBook) -> Result<Vec<u8>, SaveRefusal> {
    let mut data = String::from("<sheetDataSet>");
    for (index, sheet) in book.sheets.iter().enumerate().filter(|(_, sheet)| sheet.cached) {
        let failed = if sheet.refresh_error { r#" refreshError="1""# } else { "" };
        data.push_str(&format!(r#"<sheetData sheetId="{index}"{failed}>"#));
        let mut places: Vec<_> = sheet.cells.keys().chain(&sheet.blanks).chain(&sheet.unsupported).copied().collect();
        places.sort_unstable();
        for row in places.chunk_by(|one, other| one.0 == other.0) {
            data.push_str(&format!(r#"<row r="{}">"#, row[0].0));
            for at in row {
                let place = text::a1(at.0, at.1);
                let (kind, text) = match sheet.cells.get(at) {
                    // A file can say no more than that there is no value.
                    None if sheet.unsupported.contains(at) => (r#" t="e""#, "#N/A".to_owned()),
                    None => {
                        data.push_str(&format!(r#"<cell r="{place}"/>"#));
                        continue;
                    }
                    Some(CachedValue::Number(number)) => ("", text::number(number.get())),
                    Some(CachedValue::Text(words)) => (r#" t="str""#, {
                        let mut out = Vec::new();
                        text::xstring(words.text().utf16_code_units(), &mut out);
                        String::from_utf8(out).expect("escaped text")
                    }),
                    Some(CachedValue::Logical(on)) => (r#" t="b""#, u8::from(*on).to_string()),
                    Some(CachedValue::Error(code)) => {
                        let name = load::sheet::ERRORS.iter().find(|(_, own)| own == code).map_or("#N/A", |(name, _)| *name);
                        (r#" t="e""#, name.to_owned())
                    }
                    Some(CachedValue::Image(_)) => (r#" t="e""#, "#VALUE!".to_owned()),
                };
                data.push_str(&format!(r#"<cell r="{place}"{kind}><v>{text}</v></cell>"#));
            }
            data.push_str("</row>");
        }
        data.push_str("</sheetData>");
    }
    data.push_str("</sheetDataSet>");
    let mut reader = Reader::new(xml);
    let mut splice = Splice::new(xml.bytes());
    let mut after = None;
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(element) = event else { continue };
        if element.name.is(load::MAIN_NAMESPACE, "sheetDataSet") {
            splice.replace((span.0, reader.element_end()?), data.as_bytes());
            return Ok(splice.finish());
        }
        if ["sheetNames", "definedNames"].iter().any(|name| element.name.is(load::MAIN_NAMESPACE, name)) {
            after = Some(reader.element_end()?);
        }
    }
    let after = after.ok_or_else(|| SaveRefusal::InvalidPart { part: part.into(), detail: "External book names no sheets".into() })?;
    splice.replace((after, after), data.as_bytes());
    Ok(splice.finish())
}
