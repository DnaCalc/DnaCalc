//! Saving the connections and query tables a macro added, changed or deleted (dc-3zb90).
use super::author::Changes;
use super::reader::Reader;
use super::text::{RawTag, Splice, attribute_value};
use super::{SaveRefusal, controls_edit, parts};
use crate::load::MAIN_NAMESPACE;
use crate::opc::Package;
use crate::queries::{CONNECTION_NAMESPACE, Attributes, Connection, Queries, QueryTable, connections_part, held, is_query};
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
    // A query of a database or a page that never brought anything is not kept, nor the connection made for it (Excel 16.0.20729).
    let never = |table: &QueryTable| table.part.is_none() && after.connections.iter().any(|own| own.id == table.connection && own.element != "textPr");
    let kept: Vec<Connection> = after.connections.iter().filter(|own| !after.tables.iter().any(|table| table.connection == own.id && never(table))).cloned().collect();
    if before.connections != kept {
        connections(package, workbook, &before.connections, &kept, out)?;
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
            // It went with its table, or with the table's link (tables.rs).
            None if old.list.is_some() => {}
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
    for new in after.tables.iter().filter(|new| new.part.is_none() && !never(new)) {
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
                    Some(new) if matches!(new.element.as_str(), "textPr" | "webPr") => {
                        let end = reader.element_end()?;
                        splice.replace((span.0, end), &connection(new));
                    }
                    Some(new) => {
                        // What a connection with a database has beside its attributes stays as it is.
                        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                        let none = Attributes::new();
                        splice.replace(span, &tag.rebuilt(&differences(old.map_or(&none, |old| &old.attributes), &new.attributes), tag.is_empty()));
                        let excluded = new.attributes.get(":refreshAll").map(|_| "1");
                        let mut said = false;
                        while let Some((event, span)) = reader.next()? {
                            match event {
                                XmlEvent::Start(element) if element.name.is(CONNECTION_NAMESPACE, "connection") => {
                                    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                                    splice.replace(span, &tag.rebuilt(&[("excludeFromRefreshAll", excluded)], tag.is_empty()));
                                    said = true;
                                }
                                XmlEvent::End(ending) if !said && excluded.is_some() && ending.is(MAIN_NAMESPACE, "extLst") => {
                                    splice.replace((span.0, span.0), &not_with_all());
                                    said = true;
                                }
                                XmlEvent::End(ending) if !said && excluded.is_some() && ending.is(MAIN_NAMESPACE, "connection") => {
                                    let list = [format!("<extLst xmlns=\"{MAIN_NAMESPACE}\">").as_bytes(), &not_with_all(), b"</extLst>"].concat();
                                    splice.replace((span.0, span.0), &list);
                                    break;
                                }
                                XmlEvent::Start(element) if element.name.is(MAIN_NAMESPACE, &new.element) => {
                                    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                                    splice.replace(span, &tag.rebuilt(&differences(old.map_or(&none, |old| &old.source), &new.source), tag.is_empty()));
                                }
                                XmlEvent::End(ending) if ending.is(MAIN_NAMESPACE, "connection") => break,
                                _ => {}
                            }
                        }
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

/// A connection with a text file, a page or a database.
fn connection(own: &Connection) -> Vec<u8> {
    let mut attributes = own.attributes.clone();
    attributes.insert("id".into(), own.id.to_string());
    let mut xml = format!("<connection xmlns=\"{MAIN_NAMESPACE}\"").into_bytes();
    written(&attributes, &mut xml);
    xml.extend_from_slice(format!("><{}", own.element).as_bytes());
    written(&own.source, &mut xml);
    let tail = if own.attributes.contains_key(":refreshAll") { [b"<extLst>".as_slice(), &not_with_all(), b"</extLst></connection>"].concat() } else { b"</connection>".to_vec() };
    if own.element != "textPr" {
        let tables = own.source.get(":tables").map(|text| text.split(',').map(|table| table.trim().trim_matches('"')).filter(|table| !table.is_empty()).collect::<Vec<_>>());
        match tables.filter(|tables| !tables.is_empty()) {
            None => xml.extend_from_slice(b"/>"),
            Some(tables) => {
                xml.extend_from_slice(format!("><tables count=\"{}\">", tables.len()).as_bytes());
                for table in tables {
                    // A number, or the name that the page gives a table.
                    xml.extend_from_slice(if table.parse::<u32>().is_ok() { b"<x v=" } else { b"<s v=" });
                    attribute_value(table, &mut xml);
                    xml.extend_from_slice(b"/>");
                }
                xml.extend_from_slice(format!("</tables></{}>", own.element).as_bytes());
            }
        }
        // A connection with a cube says how many rows it shows of a value.
        if own.source.get("commandType").is_some_and(|kind| kind == "1") {
            let rows = own.attributes.get(":drillRows").map_or("1000", String::as_str);
            xml.extend_from_slice(format!("<olapPr sendLocale=\"1\" rowDrillCount=\"{rows}\"/>").as_bytes());
        }
        xml.extend_from_slice(&tail);
        return xml;
    }
    if own.columns.is_empty() {
        xml.extend_from_slice(b"/>");
        xml.extend_from_slice(&tail);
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
    xml.extend_from_slice(b"</textFields></textPr>");
    xml.extend_from_slice(&tail);
    xml
}

/// What a connection says that `Workbook.RefreshAll` leaves out.
fn not_with_all() -> Vec<u8> {
    format!("<ext uri=\"{{DE250136-89BD-433C-8126-D09CA5730AF9}}\" xmlns:x15=\"{CONNECTION_NAMESPACE}\"><x15:connection id=\"\" excludeFromRefreshAll=\"1\"/></ext>").into_bytes()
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
