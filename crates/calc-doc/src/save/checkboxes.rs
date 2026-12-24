//! Checkboxes in cells: the workbook's feature property bags, which a cell format names by an index.
//!
//! A cell format with a checkbox points at a bag of the type `XFComplement`, that at one of the type `XFControls`,
//! and that at one of the type `Checkbox` (MS-XLSX 2.3.9). [`crate::load::checkboxes`] reads them.

use super::{SaveRefusal, reader::Reader, text::RawTag};
use crate::load::checkboxes::{COMPLEMENTS, Complements, DIFFERENTIAL, MAPPED, NAMESPACE};
use crate::xml::{XmlEvent, XmlPart};

pub(super) const CONTENT_TYPE: &str = "application/vnd.ms-excel.featurepropertybag+xml";
/// The extension of an `xf` that names its complement (MS-XLSX 2.4.102).
const EXTENSION: &str = "{C7286773-470A-42A8-94C5-96B5CB345126}";

/// The same of a `dxf` (MS-XLSX 2.4.103).
const DIFFERENTIAL_EXTENSION: &str = "{0417FA29-78FA-4A13-93AC-8FF0FAFDF519}";

/// The bags of a workbook that has none yet.
pub(super) fn new_part() -> Vec<u8> {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<FeaturePropertyBags xmlns=\"{NAMESPACE}\"></FeaturePropertyBags>").into_bytes()
}

/// A checkbox, the controls that hold it and the complement that holds those, as the bags from `first` on.
fn bags(prefix: &str, first: usize) -> String {
    format!(
        "<{prefix}bag type=\"Checkbox\"/>\
         <{prefix}bag type=\"XFControls\"><{prefix}bagId k=\"CellControl\">{first}</{prefix}bagId></{prefix}bag>\
         <{prefix}bag type=\"XFComplement\"><{prefix}bagId k=\"XFControls\">{}</{prefix}bagId></{prefix}bag>",
        first + 1
    )
}

/// The attribute without which Excel refuses the whole workbook (16.0.20625, 24 Dec 2026, dc-sdceu), although
/// MS-XLSX 2.6.233 calls it unused.
const REFERENCE: &str = "extRef";

/// What Excel writes there in the list of complements of the kind `list`.
fn reference(list: &str) -> Option<String> {
    [COMPLEMENTS, DIFFERENTIAL].contains(&list).then(|| format!("{list}MapperExtRef"))
}

/// The part `xml` with [`REFERENCE`] in each list of complements that lacks it, as DNA Calc wrote them on 23 and 24
/// December 2026. None where nothing is missing.
pub(super) fn repaired(xml: &XmlPart) -> Result<Option<Vec<u8>>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut depth = 0;
    let mut missing = Vec::new();
    loop {
        match reader.expect()? {
            (XmlEvent::Start(element), span) => {
                if depth == 1 && element.name.is(NAMESPACE, "bag") && element.attribute(REFERENCE).is_none() {
                    missing.extend(element.attribute("type").and_then(reference).map(|reference| (span, reference)));
                }
                depth += 1;
            }
            (XmlEvent::End(_), _) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    if missing.is_empty() {
        return Ok(None);
    }
    let (bytes, mut out, mut from) = (xml.bytes(), Vec::new(), 0);
    for (span, reference) in missing {
        let name = span.0 + 1 + RawTag::parse(&bytes[span.0..span.1]).qualified_name().len();
        out.extend_from_slice(&bytes[from..name]);
        out.extend_from_slice(format!(" {REFERENCE}=\"{reference}\"").as_bytes());
        from = name;
    }
    out.extend_from_slice(&bytes[from..]);
    Ok(Some(out))
}

/// The part `xml`, whose bags are `held`, with a checkbox added to the complements of the kind `list`, and that
/// complement's index.
pub(super) fn with_checkbox(xml: &XmlPart, held: &Complements, list: &str) -> Result<(Vec<u8>, u32), SaveRefusal> {
    let mut reader = Reader::new(xml);
    let root = match reader.expect()? {
        (XmlEvent::Start(element), span) if element.name.is(NAMESPACE, "FeaturePropertyBags") => span,
        _ => return Err(reader.invalid("the document element is not a list of feature property bags")),
    };
    let tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
    if tag.is_empty() {
        return Err(reader.invalid("the feature property bags are empty"));
    }
    let prefix = String::from_utf8_lossy(tag.prefix()).into_owned();
    let mut depth = 0;
    // Where the list of complements ends, and where the document element does.
    let (mut list_end, mut in_mapper, mut in_list) = (None, false, false);
    let root_end = loop {
        match reader.expect()? {
            (XmlEvent::Start(element), _) => {
                depth += 1;
                let local = element.name.local.as_str();
                match depth {
                    1 => in_mapper = local == "bag" && element.attribute("type") == Some(list),
                    2 => in_list = in_mapper && local == "a" && element.attribute("k") == Some(MAPPED),
                    _ => {}
                }
            }
            (XmlEvent::End(_), span) => {
                if depth == 0 {
                    break span.0;
                }
                if depth == 2 && in_list {
                    list_end = Some(span.0);
                }
                depth -= 1;
            }
            _ => {}
        }
    };
    // One checkbox serves the formats of both kinds.
    let complement = held.checkbox.unwrap_or(held.bags + 2);
    let mut added = if held.checkbox.is_some() { String::new() } else { bags(&prefix, held.bags) };
    let bytes = xml.bytes();
    let mut out = Vec::with_capacity(bytes.len() + 512);
    let id = format!("<{prefix}bagId>{complement}</{prefix}bagId>");
    let from = match list_end {
        Some(end) if bytes[end..].starts_with(b"</") => {
            out.extend_from_slice(&bytes[..end]);
            out.extend_from_slice(id.as_bytes());
            end
        }
        Some(_) => return Err(reader.invalid("the list of format complements is empty")),
        None => {
            let reference = reference(list).unwrap_or_default();
            added.push_str(&format!(
                "<{prefix}bag type=\"{list}\" {REFERENCE}=\"{reference}\"><{prefix}a k=\"{MAPPED}\">{id}</{prefix}a></{prefix}bag>"
            ));
            0
        }
    };
    out.extend_from_slice(&bytes[from..root_end]);
    out.extend_from_slice(added.as_bytes());
    out.extend_from_slice(&bytes[root_end..]);
    let complements = if list == COMPLEMENTS { &held.cells } else { &held.differential };
    Ok((out, complements.len() as u32))
}

/// The `ext` element of an `xf` that names the complement `index`, with the prefix `prefix` for its own namespace.
pub(super) fn extension(prefix: &str, index: u32) -> String {
    format!(
        "<{prefix}ext xmlns:xfpb=\"{NAMESPACE}\" uri=\"{EXTENSION}\"><xfpb:xfComplement i=\"{index}\"/></{prefix}ext>"
    )
}

/// [`extension`] of a `dxf`.
pub(super) fn differential_extension(prefix: &str, index: u32) -> String {
    format!(
        "<{prefix}ext xmlns:xfpb=\"{NAMESPACE}\" uri=\"{DIFFERENTIAL_EXTENSION}\"><xfpb:DXFComplement i=\"{index}\"/></{prefix}ext>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(bytes: Vec<u8>) -> XmlPart {
        XmlPart::new("xl/featurePropertyBag/featurePropertyBag.xml".into(), bytes, Default::default())
    }

    #[test]
    fn a_workbook_with_other_bags_gets_a_checkbox_after_them() {
        let held = format!(
            "<x:FeaturePropertyBags xmlns:x=\"{NAMESPACE}\"><x:bag type=\"Other\"/><x:bag type=\"XFComplement\"/>\
             <x:bag type=\"{COMPLEMENTS}\"><x:a k=\"{MAPPED}\"><x:bagId>1</x:bagId></x:a></x:bag></x:FeaturePropertyBags>"
        );
        let bags = Complements { bags: 3, cells: vec![false], ..Default::default() };
        let (bytes, index) = with_checkbox(&part(held.into_bytes()), &bags, COMPLEMENTS).unwrap();
        assert_eq!(index, 1);
        let written = String::from_utf8(bytes).unwrap();
        assert!(written.contains("<x:bagId>1</x:bagId><x:bagId>5</x:bagId></x:a>"), "{written}");
        assert!(written.ends_with(
            "<x:bag type=\"Checkbox\"/><x:bag type=\"XFControls\"><x:bagId k=\"CellControl\">3</x:bagId></x:bag>\
             <x:bag type=\"XFComplement\"><x:bagId k=\"XFControls\">4</x:bagId></x:bag></x:FeaturePropertyBags>"
        ), "{written}");
    }

    #[test]
    fn a_workbook_whose_bags_name_no_format_gets_the_list_too() {
        let held = format!("<FeaturePropertyBags xmlns=\"{NAMESPACE}\"><bag type=\"Other\"/></FeaturePropertyBags>");
        let (bytes, index) = with_checkbox(&part(held.into_bytes()), &Complements { bags: 1, ..Default::default() }, COMPLEMENTS).unwrap();
        assert_eq!(index, 0);
        let written = String::from_utf8(bytes).unwrap();
        assert!(written.ends_with(&format!(
            "<bag type=\"{COMPLEMENTS}\" extRef=\"XFComplementsMapperExtRef\"><a k=\"{MAPPED}\"><bagId>3</bagId></a></bag></FeaturePropertyBags>"
        )), "{written}");
    }

    /// dc-sdceu: the lists of a file that Excel refuses get what they lack, and one that has it stays as it is.
    #[test]
    fn lists_without_a_reference_get_the_one_that_excel_writes() {
        let list = |kind: &str, more: &str| format!("<x:bag type=\"{kind}\"{more}><x:a k=\"{MAPPED}\"/></x:bag>");
        let part_of = |first: &str, second: &str| part(format!(
            "<x:FeaturePropertyBags xmlns:x=\"{NAMESPACE}\"><x:bag type=\"Checkbox\"/>{first}{second}</x:FeaturePropertyBags>"
        ).into_bytes());
        let whole = part_of(
            &list(COMPLEMENTS, " extRef=\"XFComplementsMapperExtRef\""), &list(DIFFERENTIAL, " extRef=\"DXFComplementsMapperExtRef\""));
        assert_eq!(repaired(&whole).unwrap(), None);
        let bytes = repaired(&part_of(&list(COMPLEMENTS, ""), &list(DIFFERENTIAL, ""))).unwrap().unwrap();
        let written = String::from_utf8(bytes.clone()).unwrap();
        assert!(written.contains("<x:bag extRef=\"XFComplementsMapperExtRef\" type=\"XFComplements\">"), "{written}");
        assert!(written.contains("<x:bag extRef=\"DXFComplementsMapperExtRef\" type=\"DXFComplements\">"), "{written}");
        assert_eq!(repaired(&part(bytes)).unwrap(), None);
    }
}
