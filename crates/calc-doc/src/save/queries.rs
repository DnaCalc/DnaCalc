//! Saving the connections and query tables a macro added, changed or deleted (dc-3zb90).
use super::author::Changes;
use super::reader::Reader;
use super::text::{RawTag, Splice, attribute_value};
use super::{SaveRefusal, controls_edit, parts};
use crate::load::MAIN_NAMESPACE;
use crate::opc::Package;
use crate::queries::{Attributes, Connection, Queries, QueryTable, connections_part, held, is_query};
use crate::xml::XmlEvent;
use std::collections::BTreeSet;

const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.";

/// Writes what differs between the file's and `after`; `sheets` are those that are saved, new ones among them.
pub(super) fn write(
    package: &Package, workbook: &str, sheets: &[std::borrow::Cow<'_, crate::LoadedSheet>],
    after: &Queries, out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let before = held(package, workbook, sheets).map_err(|error| SaveRefusal::Part { part: "xl/connections.xml".into(), error })?;
    if before.connections != after.connections {
        connections(package, workbook, &before.connections, &after.connections, out)?;
    }
    for old in &before.tables {
        let Some(part) = &old.part else { continue };
        match after.tables.iter().find(|new| new.part.as_ref() == Some(part)) {
            Some(new) if new == old => {}
            Some(new) => {
                let xml = parts::current_part(package, out, part, b"")?;
                let (_, root) = Reader::new(&xml).root("queryTable")?;
                let tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
                let mut splice = Splice::new(xml.bytes());
                splice.replace(root, &tag.rebuilt(&differences(&old.attributes, &new.attributes), tag.is_empty()));
                let bytes = splice.finish();
                parts::put_part(package, out, part, bytes);
            }
            None => {
                // A deleted sheet took its parts along.
                let Some(sheet) = sheets.iter().find(|sheet| sheet.id() == old.sheet).map(|sheet| sheet.part().name()) else { continue };
                let ids: BTreeSet<String> = package.relationships_of(Some(sheet)).into_iter().flat_map(|links| links.items())
                    .filter(|link| is_query(link) && link.resolved.as_ref() == Some(part)).map(|link| link.id.clone()).collect();
                parts::remove_relationship_ids(package, out, sheet, &ids)?;
                controls_edit::remove_part(package, out, part)?;
            }
        }
    }
    for new in after.tables.iter().filter(|new| new.part.is_none()) {
        let Some(sheet) = sheets.iter().find(|sheet| sheet.id() == new.sheet) else { continue };
        add(package, sheet.part().name(), new, out)?;
    }
    Ok(())
}

fn add(package: &Package, sheet: &str, new: &QueryTable, out: &mut Changes) -> Result<(), SaveRefusal> {
    let part = (1u32..).map(|number| format!("xl/queryTables/queryTable{number}.xml"))
        .find(|name| package.part(name).is_none() && !out.added.iter().any(|(added, _)| added.eq_ignore_ascii_case(name)))
        .expect("a free number");
    let mut attributes = new.attributes.clone();
    attributes.insert("connectionId".into(), new.connection.to_string());
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<queryTable xmlns=\"{MAIN_NAMESPACE}\"").into_bytes();
    written(&attributes, &mut xml);
    xml.extend_from_slice(b"/>");
    out.added.push((part.clone(), xml));
    parts::ensure_content_type(package, out, &part, &format!("{CONTENT_TYPE}queryTable+xml"))?;
    parts::ensure_relationship(package, out, sheet, &format!("{RELATIONSHIP}queryTable"), &part)?;
    Ok(())
}

fn connections(
    package: &Package, workbook: &str, before: &[Connection], after: &[Connection], out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let part = connections_part(package, workbook);
    if after.is_empty() {
        let Some(part) = part else { return Ok(()) };
        let ids: BTreeSet<String> = package.relationships_of(Some(workbook)).into_iter().flat_map(|links| links.items())
            .filter(|link| link.resolved.as_ref() == Some(&part)).map(|link| link.id.clone()).collect();
        parts::remove_relationship_ids(package, out, workbook, &ids)?;
        return controls_edit::remove_part(package, out, &part);
    }
    let name = part.unwrap_or_else(|| "xl/connections.xml".to_owned());
    let empty = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<connections xmlns=\"{MAIN_NAMESPACE}\"></connections>");
    let xml = parts::current_part(package, out, &name, empty.as_bytes())?;
    let mut splice = Splice::new(xml.bytes());
    let mut reader = Reader::new(&xml);
    let mut inside = false;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(element) if element.name.is(MAIN_NAMESPACE, "connection") => {
                let id = element.attribute("id").and_then(|id| id.parse::<u32>().ok()).unwrap_or_default();
                let old = before.iter().find(|own| own.id == id);
                match after.iter().find(|own| own.id == id) {
                    None => {
                        let end = reader.element_end()?;
                        splice.replace((span.0, end), &[]);
                    }
                    Some(new) if Some(new) == old => {
                        reader.element_end()?;
                    }
                    Some(new) if new.element == "textPr" => {
                        let end = reader.element_end()?;
                        splice.replace((span.0, end), &connection(new));
                    }
                    Some(new) => {
                        // What a connection with a database has beside its attributes stays as it is.
                        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                        let none = Attributes::new();
                        splice.replace(span, &tag.rebuilt(&differences(old.map_or(&none, |old| &old.attributes), &new.attributes), tag.is_empty()));
                        reader.element_end()?;
                    }
                }
            }
            XmlEvent::Start(_) => inside = true,
            XmlEvent::End(ending) if inside && ending.is(MAIN_NAMESPACE, "connections") => {
                let new: Vec<u8> = after.iter().filter(|new| !before.iter().any(|old| old.id == new.id)).flat_map(connection).collect();
                splice.replace((span.0, span.0), &new);
            }
            _ => {}
        }
    }
    let bytes = splice.finish();
    parts::put_part(package, out, &name, bytes);
    parts::ensure_content_type(package, out, &name, &format!("{CONTENT_TYPE}connections+xml"))?;
    parts::ensure_relationship(package, out, workbook, &format!("{RELATIONSHIP}connections"), &name)?;
    Ok(())
}

/// A connection with a text file.
fn connection(own: &Connection) -> Vec<u8> {
    let mut attributes = own.attributes.clone();
    attributes.insert("id".into(), own.id.to_string());
    let mut xml = format!("<connection xmlns=\"{MAIN_NAMESPACE}\"").into_bytes();
    written(&attributes, &mut xml);
    xml.extend_from_slice(b"><textPr");
    written(&own.source, &mut xml);
    if own.columns.is_empty() {
        xml.extend_from_slice(b"/></connection>");
        return xml;
    }
    xml.extend_from_slice(format!("><textFields count=\"{}\">", own.columns.len()).as_bytes());
    for column in &own.columns {
        xml.extend_from_slice(b"<textField");
        if column.kind != "general" {
            xml.extend_from_slice(b" type=");
            attribute_value(&column.kind, &mut xml);
        }
        if column.position > 0 {
            xml.extend_from_slice(format!(" position=\"{}\"", column.position).as_bytes());
        }
        xml.extend_from_slice(b"/>");
    }
    xml.extend_from_slice(b"</textFields></textPr></connection>");
    xml
}

fn written(attributes: &Attributes, out: &mut Vec<u8>) {
    for (name, value) in attributes.iter().filter(|(name, _)| in_file(name)) {
        out.extend_from_slice(format!(" {name}=").as_bytes());
        attribute_value(value, out);
    }
}

/// A setting whose name begins with `:` is only kept while the workbook is open.
fn in_file(name: &str) -> bool {
    !name.starts_with(':')
}

fn differences<'a>(before: &'a Attributes, after: &'a Attributes) -> Vec<(&'a str, Option<&'a str>)> {
    let changed = after.iter().filter(|(name, value)| in_file(name) && before.get(*name) != Some(*value)).map(|(name, value)| (name.as_str(), Some(value.as_str())));
    changed.chain(before.keys().filter(|name| !after.contains_key(*name)).map(|name| (name.as_str(), None))).collect()
}
