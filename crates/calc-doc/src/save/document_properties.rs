//! Saving the document properties a macro set: the core, extended and custom property parts.
use super::author::Changes;
use super::controls::escape;
use super::reader::Reader;
use super::text::Splice;
use super::{SaveRefusal, parts};
use crate::load::{DocumentProperties, PropertyKind};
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
    ];
    for (local, prefix, namespace, _, value) in core.into_iter().filter(|(.., old, new)| old != new) {
        let element = value.as_ref().map(|value| {
            format!("<{prefix}:{local} xmlns:{prefix}=\"{namespace}\">{}</{prefix}:{local}>", escape(value))
        });
        change(package, &CORE, local, element, out)?;
    }
    let extended = [("Manager", &before.manager, &after.manager), ("Company", &before.company, &after.company)];
    for (local, _, value) in extended.into_iter().filter(|(_, old, new)| old != new) {
        let element = value.as_ref().map(|value| {
            format!("<{local} xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">{}</{local}>", escape(value))
        });
        change(package, &EXTENDED, local, element, out)?;
    }
    if before.custom != after.custom {
        let mut xml = String::from(concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n",
            "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\"",
            " xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">",
        ));
        for (index, property) in after.custom.iter().enumerate() {
            let kind = match property.kind {
                PropertyKind::Text => "lpwstr",
                PropertyKind::Number if property.value.parse::<i32>().is_ok() => "i4",
                PropertyKind::Number => "r8",
                PropertyKind::Date => "filetime",
                PropertyKind::YesNo => "bool",
            };
            // The format identifier of properties people add; the first two numbers are taken.
            xml += &format!(
                "<property fmtid=\"{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}\" pid=\"{}\" name=\"{}\"><vt:{kind}>{}</vt:{kind}></property>",
                index + 2, escape(&property.name).replace('"', "&quot;"), escape(&property.value),
            );
        }
        xml += "</Properties>";
        let name = part(package, &CUSTOM, out)?;
        parts::put_part(package, out, &name, xml.into_bytes());
    }
    Ok(())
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
