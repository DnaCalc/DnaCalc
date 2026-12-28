//! Saving the document properties a macro set: the core, extended and custom property parts.
use super::author::Changes;
use super::controls::escape;
use super::reader::Reader;
use super::text::{RawTag, Splice};
use super::{SaveRefusal, parts};
use crate::load::{CustomProperty, DocumentProperties, PropertyKind};
use crate::opc::Package;
use crate::xml::{XmlEvent, XmlPart};

/// A part of properties: its name in a new file, its type, its relationship, and the part without properties.
struct Kind {
    ends: [&'static str; 2],
    name: &'static str,
    content_type: &'static str,
    relationship: &'static str,
    empty: &'static str,
}

const CORE: Kind = Kind {
    ends: ["core-properties", "coreProperties"],
    name: "docProps/core.xml",
    content_type: "application/vnd.openxmlformats-package.core-properties+xml",
    relationship: "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
    empty: "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\"></cp:coreProperties>",
};
const EXTENDED: Kind = Kind {
    ends: ["extended-properties", "extendedProperties"],
    name: "docProps/app.xml",
    content_type: "application/vnd.openxmlformats-officedocument.extended-properties+xml",
    relationship: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties",
    empty: "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"></Properties>",
};
const CUSTOM: Kind = Kind {
    ends: ["custom-properties", "customProperties"],
    name: "docProps/custom.xml",
    content_type: "application/vnd.openxmlformats-officedocument.custom-properties+xml",
    relationship: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties",
    empty: "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\"></Properties>",
};

const DC: &str = "http://purl.org/dc/elements/1.1/";
const CP: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";

/// Writes what differs between the file's properties and `after`. The other properties keep their bytes.
pub(super) fn write(package: &Package, before: &DocumentProperties, after: &DocumentProperties, out: &mut Changes) -> Result<(), SaveRefusal> {
    let core = [
        ("title", "dc", DC, &before.title, &after.title),
        ("subject", "dc", DC, &before.subject, &after.subject),
        ("creator", "dc", DC, &before.author, &after.author),
        ("description", "dc", DC, &before.description, &after.description),
        ("keywords", "cp", CP, &before.keywords, &after.keywords),
        ("category", "cp", CP, &before.category, &after.category),
        ("contentStatus", "cp", CP, &before.status, &after.status),
        ("lastModifiedBy", "cp", CP, &before.last_modified_by, &after.last_modified_by),
        ("revision", "cp", CP, &before.revision, &after.revision),
        ("contentType", "cp", CP, &before.content_type, &after.content_type),
        ("language", "dc", DC, &before.language, &after.language),
        ("version", "cp", CP, &before.version, &after.version),
    ];
    for (local, prefix, namespace, _, value) in core.into_iter().filter(|(.., old, new)| old != new) {
        let element = value.as_ref().map(|value| {
            format!("<{prefix}:{local} xmlns:{prefix}=\"{namespace}\">{}</{prefix}:{local}>", escape(value))
        });
        change(package, &CORE, local, element, out)?;
    }
    let extended = [
        ("Manager", &before.manager, &after.manager),
        ("Company", &before.company, &after.company),
        ("Template", &before.template, &after.template),
        ("PresentationFormat", &before.presentation_format, &after.presentation_format),
        ("HyperlinkBase", &before.hyperlink_base, &after.hyperlink_base),
    ];
    for (local, _, value) in extended.into_iter().filter(|(_, old, new)| old != new) {
        let element = value.as_ref().map(|value| {
            format!("<{local} xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">{}</{local}>", escape(value))
        });
        change(package, &EXTENDED, local, element, out)?;
    }
    if before.custom != after.custom {
        custom(package, after, out)?;
    }
    Ok(())
}

/// Writes the custom properties that differ from the part's. What is not changed keeps its number, its type and its link
/// to a name of the workbook.
fn custom(package: &Package, after: &DocumentProperties, out: &mut Changes) -> Result<(), SaveRefusal> {
    let part_name = part(package, &CUSTOM, out)?;
    let xml = parts::current_part(package, out, &part_name, CUSTOM.empty.as_bytes())?;
    let held = if package.part(&part_name).is_some() {
        crate::load::custom_properties(package, &part_name).map_err(|error| SaveRefusal::InvalidPart {
            part: part_name.clone(),
            detail: error.to_string(),
        })?
    } else {
        Vec::new()
    };
    let elements = properties(&xml)?;
    if held.len() != elements.len() {
        return Err(SaveRefusal::InvalidPart { part: part_name, detail: "the properties changed while they were read".into() });
    }
    // Each property of the file with the one that stands for it now: the one of its name, else the one in its place
    // when none came or went (it was renamed).
    let mut left: Vec<Option<&CustomProperty>> = after.custom.iter().map(Some).collect();
    let mut now: Vec<Option<&CustomProperty>> = held
        .iter()
        .map(|held| {
            let name = &held.as_ref()?.name;
            left.iter_mut().find(|property| property.is_some_and(|property| property.name == *name))?.take()
        })
        .collect();
    let named: Vec<usize> = (0..held.len()).filter(|&index| held[index].is_some()).collect();
    if named.len() == after.custom.len() {
        for (&index, property) in named.iter().zip(&mut left) {
            if now[index].is_none() {
                now[index] = property.take();
            }
        }
    }
    let source = xml.bytes();
    let mut splice = Splice::new(source);
    for ((element, held), now) in elements.iter().zip(&held).zip(&now) {
        let Some(held) = held else { continue };
        let Some(now) = now else {
            splice.replace(element.span, b"");
            continue;
        };
        if held == *now {
            continue;
        }
        let Some(value) = element.value else {
            // A property without a value is written anew under its number.
            let pid = element.pid.unwrap_or_default().to_string();
            splice.replace(element.span, property_element(now, &pid).as_bytes());
            continue;
        };
        if held.name != now.name {
            let tag = RawTag::parse(&source[element.start.0..element.start.1]);
            splice.replace(element.start, &tag.rebuilt(&[("name", Some(&now.name))], tag.is_empty()));
        }
        if (held.kind, &held.value) != (now.kind, &now.value) {
            let tag = RawTag::parse(&source[value.0.0..value.0.1]);
            // The type stays while it can hold the value.
            let same = held.kind == now.kind && !tag.is_empty() && (now.kind != PropertyKind::Number || variant(held) == variant(now));
            if same {
                splice.replace((value.0.1, value.1.0), escape(&now.value).as_bytes());
            } else {
                splice.replace((value.0.0, value.1.1), value_element(now).as_bytes());
            }
        }
    }
    let mut free = elements.iter().filter_map(|element| element.pid).max().unwrap_or(1).max(1);
    let mut added = String::new();
    for property in left.into_iter().flatten() {
        free += 1;
        added += &property_element(property, &free.to_string());
    }
    let mut bytes = splice.finish();
    if !added.is_empty() {
        bytes = parts::append_root(&xml.with_bytes(bytes), added.as_bytes())?;
    }
    parts::put_part(package, out, &part_name, bytes);
    Ok(())
}

fn property_element(property: &CustomProperty, pid: &str) -> String {
    // The format identifier of properties people add; the first two numbers are taken.
    format!(
        "<property xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\" fmtid=\"{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}\" pid=\"{pid}\" name=\"{}\">{}</property>",
        escape(&property.name).replace('"', "&quot;"),
        value_element(property)
    )
}

/// The type a new value of a property is written with.
fn variant(property: &CustomProperty) -> &'static str {
    match property.kind {
        PropertyKind::Text => "lpwstr",
        PropertyKind::Number if property.value.parse::<i32>().is_ok() => "i4",
        PropertyKind::Number => "r8",
        PropertyKind::Date => "filetime",
        PropertyKind::YesNo => "bool",
    }
}

fn value_element(property: &CustomProperty) -> String {
    let kind = variant(property);
    format!(
        "<vt:{kind} xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">{}</vt:{kind}>",
        escape(&property.value)
    )
}

type Span = (usize, usize);

/// Where a child of a properties part stands.
struct Element {
    span: Span,
    start: Span,
    pid: Option<u32>,
    /// The spans of the start and end tags of the element inside it, equal for one that closes itself.
    value: Option<(Span, Span)>,
}

fn properties(xml: &XmlPart) -> Result<Vec<Element>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut found: Vec<Element> = Vec::new();
    let mut depth = 0;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(element) => {
                depth += 1;
                match (depth, found.last_mut()) {
                    (2, _) => found.push(Element {
                        span,
                        start: span,
                        pid: element.attribute("pid").and_then(|pid| pid.trim().parse().ok()),
                        value: None,
                    }),
                    (3, Some(held)) if held.value.is_none() => held.value = Some((span, span)),
                    _ => {}
                }
            }
            XmlEvent::End(_) => {
                if let Some(held) = found.last_mut() {
                    match depth {
                        2 => held.span.1 = held.span.1.max(span.1),
                        // The first element inside is the value.
                        3 if held.value.is_some_and(|(start, end)| start == end) && span.1 > held.start.1 => {
                            held.value = held.value.map(|(start, _)| (start, span));
                        }
                        _ => {}
                    }
                }
                depth -= 1;
            }
            XmlEvent::Text(_) => {}
        }
    }
    Ok(found)
}

/// The part the file has for `kind`, or a new one with its relationship and type.
fn part(package: &Package, kind: &Kind, out: &mut Changes) -> Result<String, SaveRefusal> {
    let held = package.relationships_of(None).into_iter().flat_map(|links| links.items())
        .filter(|link| link.kind.rsplit('/').next().is_some_and(|end| kind.ends.contains(&end)))
        .find_map(|link| link.resolved.clone().filter(|name| package.part(name).is_some()));
    if let Some(name) = held {
        return Ok(name);
    }
    parts::ensure_relationship_from_package(package, out, kind.relationship, kind.name)?;
    parts::ensure_content_type(package, out, kind.name, kind.content_type)?;
    Ok(kind.name.to_owned())
}

/// Puts `element` in place of the child `local` of the part, or after the others; `None` takes the child out.
fn change(package: &Package, kind: &Kind, local: &str, element: Option<String>, out: &mut Changes) -> Result<(), SaveRefusal> {
    let name = part(package, kind, out)?;
    let xml = parts::current_part(package, out, &name, kind.empty.as_bytes())?;
    let element = element.unwrap_or_default();
    let bytes = match child(&xml, local)? {
        Some(span) => {
            let mut splice = Splice::new(xml.bytes());
            splice.replace(span, element.as_bytes());
            splice.finish()
        }
        None => parts::append_root(&xml, element.as_bytes())?,
    };
    parts::put_part(package, out, &name, bytes);
    Ok(())
}

fn child(xml: &XmlPart, local: &str) -> Result<Option<(usize, usize)>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    if !matches!(reader.expect()?, (XmlEvent::Start(_), _)) {
        return Err(reader.invalid("the part has no document element"));
    }
    loop {
        match reader.expect()? {
            (XmlEvent::Start(element), span) => {
                let end = reader.element_end()?;
                if element.name.local.as_str() == local {
                    return Ok(Some((span.0, end)));
                }
            }
            (XmlEvent::End(_), _) => return Ok(None),
            _ => {}
        }
    }
}
