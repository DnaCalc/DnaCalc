//! Workbooks that other programs write against the format's rules and that Excel opens without a word, rewritten as the
//! workbook Excel reads in them (16.0.20729.20116, 26 Dec 2026). Loading tries this only after it has refused a
//! package, so an ordinary workbook is never searched for these forms:
//!
//! - an XML part in ISO-8859-1;
//! - a relationship to a styles part that isn't in the package: the workbook has the default formats;
//! - a sheet whose state is `show`: it is visible;
//! - a cell address without a row (`B`) or in numbers (`2_1`): the cell follows the one before it;
//! - a formula element without text beside a value (LibreOffice 6.0 before `#N/A`), outside arrays: the cell holds the
//!   value;
//! - an inline text beside a `<v>`: the cell shows the inline text.
//!
//! What Excel opens only after a repair, or not at all, stays refused: logical cells holding `FALSE`, a style number that
//! is empty or past the list, an unknown error name, a cell given twice or past column XFD, an inline text beside a
//! formula, a shared formula numbered past 32 bits.

use crate::OpenError;
use crate::load::{MAIN_NAMESPACE, address};
use crate::opc::{Package, TargetMode};
use crate::save::text::{RawTag, a1};
use crate::xml::{XmlError, XmlEvent, XmlPart};
use std::collections::BTreeMap;

const STYLES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const WORKSHEET: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";

type Edits = Vec<((usize, usize), Vec<u8>)>;

/// The bytes of the package with those forms rewritten; `None` when it has none.
pub(crate) fn of(package: &Package, workbook: &str) -> Result<Option<Vec<u8>>, OpenError> {
    let mut changed: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for part in package.parts() {
        if let Ok(bytes) = package.read_part(part.name())
            && let Some(text) = from_latin_1(&bytes)
        {
            changed.insert(part.name().to_owned(), text);
        }
    }
    let relationships = package.relationships_of(Some(workbook));
    let of_kind = |kind: &'static str| {
        relationships
            .into_iter()
            .flat_map(|relationships| relationships.items())
            .filter(move |item| item.kind == kind && item.mode == TargetMode::Internal)
    };
    let absent: Vec<&str> = of_kind(STYLES)
        .filter(|item| item.resolved.as_deref().is_some_and(|part| package.part(part).is_none()))
        .map(|item| item.id.as_str())
        .collect();
    let mut rewrite = |part: &str, edits: &dyn Fn(&XmlPart) -> Result<Edits, XmlError>| {
        let Some(name) = package.part(part).map(crate::Part::name) else {
            return;
        };
        let xml = match changed.get(name) {
            Some(bytes) => XmlPart::from_bytes(name, bytes.clone()),
            None => match package.read_xml(name) {
                Ok(xml) => xml,
                Err(_) => return,
            },
        };
        // A part that can't be read is the loader's to refuse.
        if let Ok(edits) = edits(&xml)
            && !edits.is_empty()
        {
            changed.insert(name.to_owned(), edited(xml.bytes(), edits));
        }
    };
    rewrite(workbook, &shown_sheets);
    for sheet in of_kind(WORKSHEET) {
        if let Some(part) = sheet.resolved.as_deref() {
            rewrite(part, &cells);
        }
    }
    if let Some(relationships) = relationships.filter(|_| !absent.is_empty()) {
        rewrite(relationships.part(), &|xml| without_relationships(xml, &absent));
    }
    if changed.is_empty() {
        return Ok(None);
    }
    package.with_parts(changed)
}

fn edited(bytes: &[u8], edits: Edits) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    for ((start, end), replacement) in edits {
        out.extend_from_slice(&bytes[at..start]);
        out.extend_from_slice(&replacement);
        at = end;
    }
    out.extend_from_slice(&bytes[at..]);
    out
}

/// The XML part `bytes` in UTF-8; `None` when its declaration doesn't say ISO-8859-1.
fn from_latin_1(bytes: &[u8]) -> Option<Vec<u8>> {
    const NAME: &str = "iso-8859-1";
    let end = bytes.strip_prefix(b"<?xml").and_then(|rest| rest.windows(2).position(|pair| pair == b"?>"))? + 5;
    let declaration = std::str::from_utf8(&bytes[..end]).ok()?.to_ascii_lowercase();
    let at = declaration.find("encoding").and_then(|from| Some(from + declaration[from..].find(NAME)?))?;
    let content: String = bytes[at + NAME.len()..].iter().map(|byte| char::from(*byte)).collect();
    let mut out = bytes[..at].to_vec();
    out.extend_from_slice(b"UTF-8");
    out.extend_from_slice(content.as_bytes());
    Some(out)
}

fn without_relationships(xml: &XmlPart, ids: &[&str]) -> Result<Edits, XmlError> {
    let mut edits = Edits::new();
    let mut reader = xml.reader();
    while let Some(event) = reader.next_event()? {
        let start = reader.span().0;
        if let XmlEvent::Start(element) = event
            && element.name.local == "Relationship"
            && element.attribute("Id").is_some_and(|id| ids.contains(&id))
        {
            edits.push(((start, reader.skip_element()?), Vec::new()));
        }
    }
    Ok(edits)
}

fn shown_sheets(xml: &XmlPart) -> Result<Edits, XmlError> {
    let mut edits = Edits::new();
    let mut reader = xml.reader();
    while let Some(event) = reader.next_event()? {
        let (start, end) = reader.span();
        if let XmlEvent::Start(element) = event
            && element.name.is(MAIN_NAMESPACE, "sheet")
            && element.attribute("state") == Some("show")
        {
            let tag = RawTag::parse(&xml.bytes()[start..end]);
            edits.push(((start, end), tag.rebuilt(&[("state", None)], tag.is_empty())));
        }
    }
    Ok(edits)
}

/// Whether Excel takes the cell address `text` for none, so that the cell follows the one before it: letters alone, or
/// two numbers. `4_2` after A2 is B2. An address outside the sheet (`XFE1`) is another matter: Excel refuses the file.
fn says_no_cell(text: &str) -> bool {
    let number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    match text.split_once('_') {
        Some((first, second)) => number(first) && number(second),
        None => !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphabetic()),
    }
}

fn cells(xml: &XmlPart) -> Result<Edits, XmlError> {
    let bytes = xml.bytes();
    let mut edits = Edits::new();
    let mut reader = xml.reader();
    let (mut row, mut column) = (0, 0);
    // The children of the open cell: its empty formula, its value and whether it has an inline text.
    let mut formula: Option<(usize, usize)> = None;
    let mut value: Option<(usize, usize)> = None;
    let (mut inline, mut calculated) = (false, false);
    // The areas that array formulas and data tables fill, where an empty formula stands for something else.
    let mut filled: Vec<(u32, u32, u32, u32)> = Vec::new();
    while let Some(event) = reader.next_event()? {
        let (start, end) = reader.span();
        let element = match event {
            XmlEvent::Start(element) => element,
            XmlEvent::End(name) if name.is(MAIN_NAMESPACE, "c") => {
                let in_array = filled.iter().any(|(top, left, bottom, right)| {
                    (*top..=*bottom).contains(&row) && (*left..=*right).contains(&column)
                });
                if let Some(span) = formula.filter(|_| value.is_some() && !in_array) {
                    edits.push((span, Vec::new()));
                }
                if let Some(span) = value.filter(|_| inline && !calculated) {
                    edits.push((span, Vec::new()));
                }
                continue;
            }
            _ => continue,
        };
        let is = |local| element.name.is(MAIN_NAMESPACE, local);
        if is("row") {
            row = match element.attribute("r") {
                Some(text) => address::row_number(text.trim()).unwrap_or(0),
                None => row + 1,
            };
            column = 0;
        } else if is("c") {
            column += 1;
            (formula, value, inline, calculated) = (None, None, false, false);
            if let Some(text) = element.attribute("r") {
                match address::cell(text) {
                    Some((_, at)) => column = at,
                    None if says_no_cell(text) => {
                        let tag = RawTag::parse(&bytes[start..end]);
                        edits.push(((start, end), tag.rebuilt(&[("r", Some(&a1(row, column)))], tag.is_empty())));
                    }
                    None => {}
                }
            }
        } else if is("f") {
            let close = reader.skip_element()?;
            let plain = element.attributes.iter().all(|a| matches!(a.name.local.as_str(), "aca" | "ca") && matches!(a.value.as_str(), "0" | "false"));
            let empty = bytes[start..end].ends_with(b"/>") || bytes[end..close].starts_with(b"</");
            if plain && empty {
                formula = Some((start, close));
            } else {
                calculated = true;
                if matches!(element.attribute("t"), Some("array" | "dataTable")) {
                    filled.extend(element.attribute("ref").and_then(address::area));
                }
            }
        } else if is("v") {
            value = Some((start, reader.skip_element()?));
        } else if is("is") {
            inline = true;
            reader.skip_element()?;
        } else if is("extLst") {
            reader.skip_element()?;
        }
    }
    Ok(edits)
}
