//! Strict Open XML workbooks (ISO/IEC 29500-1 and -3 conformance class "strict") as the
//! transitional package they stand for.
//!
//! A strict package names its vocabularies by `http://purl.oclc.org/ooxml/...` where a transitional
//! one uses `http://schemas.openxmlformats.org/...` (ISO/IEC 29500-1 and -4 give the two names of
//! each). It also writes a date cell as ISO 8601 text (`t="d"`) and DrawingML percentages as
//! `50%`. [`convert`] rewrites those, and nothing else, in every part that names a strict
//! namespace, so a save writes one consistent transitional package.

use crate::OpenError;
use crate::load::iso_date;
use crate::opc::Package;
use crate::save::text::RawTag;
use crate::xml::{XmlElement, XmlError, XmlEvent, XmlPart};
use std::collections::BTreeMap;

const STRICT: &str = "http://purl.oclc.org/ooxml/";
const TRANSITIONAL: &str = "http://schemas.openxmlformats.org/";
const OFFICE_DOCUMENT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";
const STRICT_MAIN: &str = "http://purl.oclc.org/ooxml/spreadsheetml/main";
const STRICT_DRAWING: &str = "http://purl.oclc.org/ooxml/drawingml/main";
const STRICT_CHART: &str = "http://purl.oclc.org/ooxml/drawingml/chart";

/// The transitional name of a strict namespace or relationship type; `None` for any other name.
fn transitional(name: &str) -> Option<String> {
    let (vocabulary, rest) = name.strip_prefix(STRICT)?.split_once('/')?;
    if !matches!(vocabulary, "spreadsheetml" | "drawingml" | "officeDocument" | "presentationml" | "wordprocessingml") {
        return None;
    }
    let rest = rest
        .replace("extendedProperties", "extended-properties")
        .replace("customProperties", "custom-properties");
    Some(format!("{TRANSITIONAL}{vocabulary}/2006/{rest}"))
}

/// The bytes of the transitional package the strict package `package` stands for; `None` when it is
/// not strict. A part that names no strict namespace is copied as it is.
pub(crate) fn convert(package: &Package) -> Result<Option<Vec<u8>>, OpenError> {
    let Some(workbook) = package.relationships_of(None).and_then(|relationships| {
        relationships.items().iter().find(|item| item.kind == OFFICE_DOCUMENT)
    }) else {
        return Ok(None);
    };
    let date1904 = match workbook.resolved.as_deref() {
        Some(part) if package.part(part).is_some() => counts_from_1904(&part_xml(package, part)?)?,
        _ => false,
    };
    let types = package
        .content_types_xml()
        .map_err(|error| part_error(crate::CONTENT_TYPES_ENTRY, error))?;
    let types = std::iter::once(Ok((crate::CONTENT_TYPES_ENTRY.to_owned(), types.bytes().to_vec())));
    let parts = package.parts().iter().map(|part| {
        let xml = part_xml(package, part.name())?;
        // A custom XML item is the user's own document: its content is not Office's vocabulary.
        let own = part.content_type() == Some("application/xml");
        let content = if !own && names_strict(xml.bytes()) {
            rewritten(&xml, date1904).map_err(|error| OpenError::Xml {
                part: part.name().to_owned(),
                error,
            })?
        } else {
            xml.bytes().to_vec()
        };
        Ok((part.name().to_owned(), content))
    });
    match crate::save::new_archive_from(types.chain(parts))? {
        Some(archive) => Ok(Some(archive)),
        None => Err(OpenError::PackageTooLarge {
            length: package.parts().iter().map(crate::Part::size).sum(),
            limit: u64::from(u32::MAX),
        }),
    }
}

fn part_error(part: &str, error: crate::PartReadError) -> OpenError {
    OpenError::Part {
        part: part.to_owned(),
        error,
    }
}

fn part_xml(package: &Package, part: &str) -> Result<XmlPart, OpenError> {
    package.read_xml(part).map_err(|error| part_error(part, error))
}

fn names_strict(bytes: &[u8]) -> bool {
    bytes.windows(STRICT.len()).any(|window| window == STRICT.as_bytes())
}

/// Whether the workbook part counts its dates from 1904.
fn counts_from_1904(workbook: &XmlPart) -> Result<bool, OpenError> {
    let mut reader = workbook.reader();
    loop {
        let event = reader.next_event().map_err(|error| OpenError::Xml {
            part: workbook.name().to_owned(),
            error,
        })?;
        match event {
            Some(XmlEvent::Start(element)) if element.name.is(STRICT_MAIN, "workbookPr") => {
                return Ok(matches!(element.attribute("date1904"), Some("1" | "true")));
            }
            Some(_) => {}
            None => return Ok(false),
        }
    }
}

/// The number of a percentage written as `12.5%`.
fn percentage(text: &str) -> Option<f64> {
    let number = text.strip_suffix('%')?;
    number
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'.'))
        .then(|| number.parse().ok())?
}

/// What a transitional part writes for the attribute `local` of `element`, whose strict value is
/// `value`: DrawingML counts thousandths of a percent, a chart whole percents.
fn percent_value(element: &XmlElement, local: &str, value: &str) -> Option<String> {
    let number = percentage(value)?;
    let namespace = element.name.namespace.as_deref()?;
    let text = matches!(
        local,
        "name" | "descr" | "title" | "typeface" | "styleName" | "tooltip" | "uri" | "invalidUrl"
    );
    if namespace == STRICT_DRAWING && !text {
        return Some(format!("{}", (number * 1000.0).round()));
    }
    let chart = matches!(
        element.name.local.as_str(),
        "gapWidth" | "overlap" | "bubbleScale" | "secondPieSize" | "holeSize" | "depthPercent" | "hPercent" | "lblOffset"
    );
    (namespace == STRICT_CHART && chart && local == "val").then(|| format!("{}", number.round()))
}

/// `xml` with its strict names, percentages and date cells written as a transitional part writes
/// them; every other byte is as it was.
fn rewritten(xml: &XmlPart, date1904: bool) -> Result<Vec<u8>, XmlError> {
    let bytes = xml.bytes();
    let mut edits: Vec<((usize, usize), Vec<u8>)> = Vec::new();
    // What changes in each start tag, by its span. A tag is rebuilt once: a date cell loses its type, and may declare a
    // strict namespace too.
    type TagChanges = Vec<(String, Option<String>)>;
    let mut tags: BTreeMap<(usize, usize), TagChanges> = BTreeMap::new();
    let mut reader = xml.reader();
    // The span of an open date cell's start tag, and its value: where the text starts, and the text, which references,
    // comments and CDATA sections may cut into pieces.
    let mut date: Option<(usize, usize)> = None;
    let mut value: Option<(usize, String)> = None;
    while let Some(event) = reader.next_event()? {
        let span = reader.span();
        let element = match event {
            XmlEvent::Start(element) => element,
            XmlEvent::Text(text) => {
                if let Some((_, value)) = &mut value {
                    value.push_str(&text);
                }
                continue;
            }
            XmlEvent::End(name) => {
                if let Some((start, text)) = value.take()
                    && let Some(cell) = date
                    && let Some(serial) = iso_date::strict_serial(&text, date1904)
                {
                    tags.entry(cell).or_default().push(("t".to_owned(), None));
                    edits.push(((start, span.0), crate::save::text::number(serial).into_bytes()));
                }
                if name.is(STRICT_MAIN, "c") {
                    date = None;
                }
                continue;
            }
        };
        if element.name.is(STRICT_MAIN, "c") {
            date = (element.attribute("t") == Some("d")).then_some(span);
        }
        value = (date.is_some() && element.name.is(STRICT_MAIN, "v")).then(|| (span.1, String::new()));
        let raw = &bytes[span.0..span.1];
        let percents = element.attributes.iter().any(|a| a.value.ends_with('%'));
        if !names_strict(raw) && !percents {
            continue;
        }
        let tag = RawTag::parse(raw);
        let mut changes: TagChanges = Vec::new();
        for (name, value) in tag.attributes() {
            let (Ok(name), Ok(value)) = (std::str::from_utf8(name), std::str::from_utf8(value)) else {
                continue;
            };
            let declares = name == "xmlns" || name.starts_with("xmlns:");
            // A relationship's type and a graphic's kind are names too.
            let names = declares || matches!(name, "Type" | "uri" | "namespaceuri" | "minVer");
            if let Some(other) = names.then(|| transitional(value)).flatten() {
                changes.push((name.to_owned(), Some(other)));
            } else if let Some(other) = percent_value(&element, name, value) {
                changes.push((name.to_owned(), Some(other)));
            }
        }
        if element.name.is(STRICT_MAIN, "workbook") && element.attribute("conformance").is_some() {
            changes.push(("conformance".to_owned(), None));
        }
        if !changes.is_empty() {
            tags.entry(span).or_default().extend(changes);
        }
    }
    for (span, changes) in &tags {
        let tag = RawTag::parse(&bytes[span.0..span.1]);
        let changes: Vec<(&str, Option<&str>)> = changes.iter().map(|(name, value)| (name.as_str(), value.as_deref())).collect();
        edits.push((*span, tag.rebuilt(&changes, tag.is_empty())));
    }
    edits.sort_by_key(|(span, _)| span.0);
    let mut out = Vec::with_capacity(bytes.len() + 1024);
    let mut at = 0;
    for ((start, end), replacement) in edits {
        out.extend_from_slice(&bytes[at..start]);
        out.extend_from_slice(&replacement);
        at = end;
    }
    out.extend_from_slice(&bytes[at..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::MAIN_NAMESPACE;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn strict_names_have_their_transitional_ones() {
        for (strict, expected) in [
            ("spreadsheetml/main", "spreadsheetml/2006/main"),
            ("officeDocument/relationships", "officeDocument/2006/relationships"),
            ("officeDocument/relationships/styles", "officeDocument/2006/relationships/styles"),
            ("officeDocument/relationships/extendedProperties", "officeDocument/2006/relationships/extended-properties"),
            ("officeDocument/customProperties", "officeDocument/2006/custom-properties"),
            ("officeDocument/docPropsVTypes", "officeDocument/2006/docPropsVTypes"),
            ("drawingml/spreadsheetDrawing", "drawingml/2006/spreadsheetDrawing"),
        ] {
            assert_eq!(
                transitional(&format!("{STRICT}{strict}")).unwrap(),
                format!("{TRANSITIONAL}{expected}")
            );
        }
        assert_eq!(transitional("http://purl.org/dc/terms/"), None);
        assert_eq!(transitional(MAIN_NAMESPACE), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_names_percentages_and_dates_change() {
        let part = |text: &str| XmlPart::from_bytes("x.xml", text.as_bytes().to_vec());
        let drawing = part(
            r#"<a:theme xmlns:a="http://purl.oclc.org/ooxml/drawingml/main" name="50%"><a:tint val="12.5%"/> <!-- 50% --><a:t>50%</a:t></a:theme>"#,
        );
        assert_eq!(
            String::from_utf8(rewritten(&drawing, false).unwrap()).unwrap(),
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="50%"><a:tint val="12500"/> <!-- 50% --><a:t>50%</a:t></a:theme>"#
        );
        let sheet = part(
            r#"<worksheet xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main"><c r="A1" s="1" t="d"><v>2012-03-04T12:00:00</v></c><c r="B1" t="d"><v>soon</v></c><c r="C1" t="str"><v>2012-03-04</v></c></worksheet>"#,
        );
        assert_eq!(
            String::from_utf8(rewritten(&sheet, false).unwrap()).unwrap(),
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><c r="A1" s="1"><v>40972.5</v></c><c r="B1" t="d"><v>soon</v></c><c r="C1" t="str"><v>2012-03-04</v></c></worksheet>"#
        );
        // The value is one, however the part cuts it, and the cell's tag may declare a strict name itself.
        let cut = part(
            r#"<x:worksheet xmlns:x="http://purl.oclc.org/ooxml/spreadsheetml/main"><s:c xmlns:s="http://purl.oclc.org/ooxml/spreadsheetml/main" r="A1" t="d"><s:v>2012-03-04<!-- noon -->T12&#58;00:<![CDATA[00]]></s:v></s:c><x:c t="d"><x:v/></x:c></x:worksheet>"#,
        );
        assert_eq!(
            String::from_utf8(rewritten(&cut, false).unwrap()).unwrap(),
            r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><s:c xmlns:s="http://schemas.openxmlformats.org/spreadsheetml/2006/main" r="A1"><s:v>40972.5</s:v></s:c><x:c t="d"><x:v/></x:c></x:worksheet>"#
        );
        let chart = part(
            r#"<c:x xmlns:c="http://purl.oclc.org/ooxml/drawingml/chart"><c:gapWidth val="150%"/><c:numFmt formatCode="0%"/></c:x>"#,
        );
        assert_eq!(
            String::from_utf8(rewritten(&chart, false).unwrap()).unwrap(),
            r#"<c:x xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:gapWidth val="150"/><c:numFmt formatCode="0%"/></c:x>"#
        );
    }
}
