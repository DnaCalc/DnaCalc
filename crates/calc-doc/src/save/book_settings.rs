//! Saving the settings of [`crate::BookSettings`] (dc-3zb90).
use super::author::Changes;
use super::reader::Reader;
use super::text::{RawTag, Splice, attribute_value};
use super::{SaveRefusal, controls_edit, panes, parts};
use crate::load::MAIN_NAMESPACE;
use crate::opc::Package;
use crate::xml::{XmlEvent, XmlPart};
use crate::BookSettings;
use crate::book_settings::book_numbers;
use calc_doc_model::ModelRoot;
use std::collections::BTreeSet;

const CUSTOM_PROPERTY: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customProperty";
const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.customProperty";
const RELATIONSHIP_IDS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What follows `customProperties` in a worksheet (ECMA-376 18.3.1.99).
const AFTER: [&str; 13] = [
    "cellWatches", "ignoredErrors", "smartTags", "drawing", "legacyDrawing", "legacyDrawingHF", "drawingHF", "picture", "oleObjects",
    "controls", "webPublishItems", "tableParts", "extLst",
];

/// What follows `customWorkbookViews` in the workbook, and `customSheetViews` in a sheet.
const AFTER_VIEWS: [&str; 8] =
    ["pivotCaches", "smartTagPr", "smartTagTypes", "webPublishing", "fileRecoveryPr", "webPublishObjects", "extLst", "AlternateContent"];
const AFTER_LOOKS: [&str; 26] = [
    "mergeCells", "phoneticPr", "conditionalFormatting", "dataValidations", "hyperlinks", "printOptions", "pageMargins", "pageSetup",
    "headerFooter", "rowBreaks", "colBreaks", "customProperties", "cellWatches", "ignoredErrors", "smartTags", "drawing", "legacyDrawing",
    "legacyDrawingHF", "drawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst", "AlternateContent",
];

/// The elements whose text is a formula.
const FORMULAS: [&str; 7] =
    ["f", "formula", "formula1", "formula2", "definedName", "calculatedColumnFormula", "totalsRowFormula"];

/// Where a part names other workbooks in its formulas: the digits' places, and the numbers.
type Named = Vec<((usize, usize), u32)>;

/// Writes `settings` after everything else; `sheets` gives the part of every sheet that is saved.
pub(super) fn write(
    package: &Package, workbook: &str, settings: &BookSettings, sheets: &[std::borrow::Cow<'_, crate::LoadedSheet>], model: Option<&ModelRoot>,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    if !settings.attributes.is_empty() {
        let changes: Vec<_> = settings.attributes.iter().map(|(name, value)| (*name, value.as_deref())).collect();
        let xml = parts::current_part(package, out, workbook, b"")?;
        let bytes = root_element(&xml, "workbook", "workbookPr", &changes, &["bookViews", "sheets", "workbookProtection", "AlternateContent"])?;
        parts::put_part(package, out, workbook, bytes);
    }
    if let Some(advised) = settings.read_only_recommended {
        let xml = parts::current_part(package, out, workbook, b"")?;
        let changes = [("readOnlyRecommended", advised.then_some("1"))];
        let after = ["workbookPr", "AlternateContent", "workbookProtection", "bookViews", "sheets"];
        let bytes = root_element(&xml, "workbook", "fileSharing", &changes, &after)?;
        parts::put_part(package, out, workbook, bytes);
    }
    for (id, properties) in &settings.sheets {
        // A sheet that was deleted again has no part.
        let Some(sheet) = sheets.iter().find(|sheet| sheet.id() == *id) else { continue };
        custom_properties(package, sheet.part().name(), properties, out)?;
    }
    for (id, name) in &settings.code_names {
        let Some(sheet) = sheets.iter().find(|sheet| sheet.id() == *id) else { continue };
        let part = sheet.part().name();
        let xml = parts::current_part(package, out, part, b"")?;
        let Some((XmlEvent::Start(root), _)) = Reader::new(&xml).next()? else { continue };
        let root = root.name.local.clone();
        let before = ["dimension", "sheetViews", "sheetFormatPr", "cols", "sheetData"];
        let bytes = root_element(&xml, &root, "sheetPr", &[("codeName", Some(name))], &before)?;
        parts::put_part(package, out, part, bytes);
    }
    if let Some(queries) = &settings.queries {
        super::queries::write(package, workbook, sheets, queries, out)?;
    }
    if let Some(views) = &settings.custom_views
        && let Some(model) = model
    {
        custom_views(package, workbook, views, sheets, model, out)?;
    }
    if !settings.broken_links.is_empty() {
        leave_links_out(package, workbook, &settings.broken_links, out)?;
    }
    Ok(())
}

/// Leaves out the links to other workbooks that were broken and that no formula names, with their parts, and gives the
/// links after them their new numbers in every formula.
fn leave_links_out(package: &Package, workbook: &str, broken: &BTreeSet<u32>, out: &mut Changes) -> Result<(), SaveRefusal> {
    let mut formulas = Vec::new();
    let names = package.parts().iter().map(|part| part.name()).chain(out.added.iter().map(|(name, _)| name.as_str()));
    let names: BTreeSet<String> = names
        .filter(|name| name.ends_with(".xml") && (*name == workbook || ["/worksheets/", "/chartsheets/", "/charts/", "/tables/", "/drawings/", "/macrosheets/"].iter().any(|folder| name.contains(folder))))
        .filter(|name| !out.removed.iter().any(|gone| gone == name))
        .map(str::to_owned).collect();
    for name in names {
        let xml = parts::current_part(package, out, &name, b"")?;
        // Reading each part is only worth it where a number in brackets stands somewhere.
        if !xml.bytes().windows(2).any(|pair| pair[0] == b'[' && pair[1].is_ascii_digit()) {
            continue;
        }
        let found = books_in(&xml)?;
        if !found.is_empty() {
            formulas.push((name, xml, found));
        }
    }
    let gone: BTreeSet<u32> = broken.iter().copied()
        .filter(|number| !formulas.iter().flat_map(|(.., found)| found).any(|(_, own)| own == number)).collect();
    let moved = |number: u32| number - gone.iter().filter(|own| **own < number).count() as u32;
    for (part, xml, found) in &formulas {
        if found.iter().any(|(_, number)| moved(*number) != *number) {
            let mut splice = Splice::new(xml.bytes());
            for (span, number) in found {
                splice.replace(*span, moved(*number).to_string().as_bytes());
            }
            parts::put_part(package, out, part, splice.finish());
        }
    }
    let xml = parts::current_part(package, out, workbook, b"")?;
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    let (mut number, mut kept, mut ids) = (0, 0, BTreeSet::new());
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(element) = event else { continue };
        if element.name.is(MAIN_NAMESPACE, "externalReference") {
            number += 1;
            let end = reader.element_end()?;
            if gone.contains(&number) {
                ids.extend(element.attributes.iter().find(|own| own.name.local == "id").map(|own| own.value.clone()));
                splice.replace((span.0, end), &[]);
            } else {
                kept += 1;
            }
        }
    }
    let mut bytes = splice.finish();
    if kept == 0 && number > 0 {
        // An empty list is no valid one.
        bytes = parts::root_child(&xml, "workbook", "externalReferences", &[], &[])?;
    }
    if !ids.is_empty() {
        for (_, part) in parts::relationship_targets(package, out, workbook, "")?.into_iter().filter(|(id, _)| ids.contains(id)) {
            let links = part.rsplit_once('/').map(|(folder, file)| format!("{folder}/_rels/{file}.rels"));
            for name in links.into_iter().chain([part]) {
                // This save may have added it, for a link made since the last one.
                let count = out.added.len();
                out.added.retain(|(added, _)| *added != name);
                let added = out.added.len() < count;
                if added || package.part(&name).is_some() {
                    controls_edit::remove_part(package, out, &name)?;
                }
                if added {
                    out.removed.retain(|removed| *removed != name);
                }
            }
        }
        parts::remove_relationship_ids(package, out, workbook, &ids)?;
    }
    parts::put_part(package, out, workbook, bytes);
    Ok(())
}

fn books_in(xml: &XmlPart) -> Result<Named, SaveRefusal> {
    let mut found = Vec::new();
    let mut reader = Reader::new(xml);
    let mut inside = Vec::new();
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(element) => inside.push(FORMULAS.contains(&element.name.local.as_str())),
            XmlEvent::End(_) => {
                inside.pop();
            }
            XmlEvent::Text(_) if inside.last() == Some(&true) => {
                let text = std::str::from_utf8(&xml.bytes()[span.0..span.1]).map_err(|_| reader.invalid("text that is not UTF-8"))?;
                found.extend(book_numbers(text).into_iter().map(|(at, number)| ((span.0 + at.start, span.0 + at.end), number)));
            }
            XmlEvent::Text(_) => {}
        }
    }
    Ok(found)
}

/// Sets attributes of a child of the part's root, adding the element before the first of `before` where there is none.
fn root_element(xml: &XmlPart, root: &str, name: &str, changes: &[(&str, Option<&str>)], before: &[&str]) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let (_, root) = reader.root(root)?;
    let prefix = String::from_utf8_lossy(RawTag::parse(&xml.bytes()[root.0..root.1]).prefix()).into_owned();
    let mut splice = Splice::new(xml.bytes());
    let mut place = None;
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) if e.name.is(MAIN_NAMESPACE, name) => {
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                splice.replace(span, &tag.rebuilt(changes, tag.is_empty()));
                return Ok(splice.finish());
            }
            (XmlEvent::Start(e), span) => {
                if place.is_none() && before.contains(&e.name.local.as_str()) {
                    place = Some(span.0);
                }
                reader.element_end()?;
            }
            (XmlEvent::Text(_), _) => {}
            (XmlEvent::End(_), _) => break,
        }
    }
    let at = place.ok_or_else(|| panes::refusal("A part lacks what follows its settings"))?;
    if changes.iter().any(|(_, value)| value.is_some()) {
        let empty = format!("<{prefix}{name}/>");
        splice.replace((at, at), &RawTag::parse(empty.as_bytes()).rebuilt(changes, true));
    }
    Ok(splice.finish())
}

/// Writes the custom views anew: the list in the workbook, and in each sheet how they show it.
fn custom_views(
    package: &Package, workbook: &str, views: &[crate::CustomView], sheets: &[std::borrow::Cow<'_, crate::LoadedSheet>], model: &ModelRoot,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let xml = parts::current_part(package, out, workbook, b"")?;
    let mut reader = Reader::new(&xml);
    let (_, root) = reader.root("workbook")?;
    let prefix = String::from_utf8_lossy(RawTag::parse(&xml.bytes()[root.0..root.1]).prefix()).into_owned();
    // The numbers that the file has for its sheets, by their relationships.
    let mut numbers = Vec::new();
    while let Some((event, _)) = reader.next()? {
        if let XmlEvent::Start(element) = event
            && element.name.is(MAIN_NAMESPACE, "sheet")
            && let Some(number) = element.attribute("sheetId")
            && let Some(link) = element.attributes.iter().find(|own| own.name.local == "id" && own.name.namespace.is_some())
        {
            numbers.push((link.value.clone(), number.to_owned()));
        }
    }
    let number_of = |id| {
        let sheet = sheets.iter().find(|sheet| Some(sheet.id()) == id)?;
        numbers.iter().find(|(link, _)| link == sheet.relationship()).map(|(_, number)| number.as_str())
    };
    let first = numbers.first().map_or("1", |(_, number)| number.as_str());
    let mut list = Vec::new();
    // Excel writes the newest first.
    for view in views.iter().rev() {
        crate::custom_views::view_xml(&prefix, view, number_of(view.active).unwrap_or(first), &mut list);
    }
    let around = |prefix: &str, name: &str, list: Vec<u8>| {
        if list.is_empty() { list } else { [format!("<{prefix}{name}>").into_bytes(), list, format!("</{prefix}{name}>").into_bytes()].concat() }
    };
    let bytes = parts::root_child(&xml, "workbook", "customWorkbookViews", &around(&prefix, "customWorkbookViews", list), &AFTER_VIEWS)?;
    parts::put_part(package, out, workbook, bytes);
    for sheet in sheets {
        let part = sheet.part().name();
        let xml = parts::current_part(package, out, part, b"")?;
        let mut reader = Reader::new(&xml);
        let Some((XmlEvent::Start(root), span)) = reader.next()? else { continue };
        let root = root.name.local.clone();
        if !matches!(root.as_str(), "worksheet" | "chartsheet") {
            continue;
        }
        let prefix = String::from_utf8_lossy(RawTag::parse(&xml.bytes()[span.0..span.1]).prefix()).into_owned();
        let mut list = Vec::new();
        for view in views.iter().rev() {
            if let Some(look) = view.sheets.get(&sheet.id()) {
                crate::custom_views::look_xml(&prefix, &view.guid, look, model.definitions(), &mut list);
            }
        }
        let after = if root == "chartsheet" { &["pageMargins", "pageSetup", "headerFooter", "drawing"] } else { &AFTER_LOOKS[..] };
        let bytes = parts::root_child(&xml, &root, "customSheetViews", &around(&prefix, "customSheetViews", list), after)?;
        parts::put_part(package, out, part, bytes);
    }
    Ok(())
}

/// Writes the custom properties of one sheet anew: the list in the sheet, and a part for each value.
fn custom_properties(package: &Package, sheet: &str, properties: &[(String, String)], out: &mut Changes) -> Result<(), SaveRefusal> {
    let mut gone = BTreeSet::new();
    for link in package.relationships_of(Some(sheet)).into_iter().flat_map(|links| links.items()) {
        if link.kind.ends_with("/customProperty") {
            gone.insert(link.id.clone());
            if let Some(part) = &link.resolved {
                controls_edit::remove_part(package, out, part)?;
            }
        }
    }
    parts::remove_relationship_ids(package, out, sheet, &gone)?;
    let xml = parts::current_part(package, out, sheet, b"")?;
    let mut reader = Reader::new(&xml);
    let root = match reader.expect()? {
        (XmlEvent::Start(root), span) if root.name.is(MAIN_NAMESPACE, "worksheet") => span,
        _ => return Err(SaveRefusal::InvalidPart { part: sheet.into(), detail: "only a worksheet has custom properties".into() }),
    };
    let prefix = String::from_utf8_lossy(RawTag::parse(&xml.bytes()[root.0..root.1]).prefix()).into_owned();
    let mut list = Vec::new();
    let mut number = 1;
    for (name, value) in properties {
        let part = loop {
            let part = format!("xl/customProperty{number}.bin");
            number += 1;
            if package.part(&part).is_none() && !out.added.iter().any(|(added, _)| added.eq_ignore_ascii_case(&part)) {
                break part;
            }
        };
        out.added.push((part.clone(), value.encode_utf16().flat_map(u16::to_le_bytes).collect()));
        parts::ensure_content_type(package, out, &part, CONTENT_TYPE)?;
        let id = parts::ensure_relationship(package, out, sheet, CUSTOM_PROPERTY, &part)?;
        list.extend_from_slice(format!("<{prefix}customPr name=").as_bytes());
        attribute_value(name, &mut list);
        list.extend_from_slice(format!(" xmlns:r=\"{RELATIONSHIP_IDS}\" r:id=\"{id}\"/>").as_bytes());
    }
    let body = if properties.is_empty() {
        Vec::new()
    } else {
        [format!("<{prefix}customProperties>").into_bytes(), list, format!("</{prefix}customProperties>").into_bytes()].concat()
    };
    let bytes = parts::worksheet_child(&xml, "customProperties", &body, &AFTER)?;
    parts::put_part(package, out, sheet, bytes);
    Ok(())
}
