//! Worksheet lifecycle on the existing package writer. Existing sheet parts keep their identity.
use super::{
    SaveRefusal,
    author::Changes,
    parts::{self, NewRelationship},
    reader::Reader,
    strings::read_part,
    text::{RawTag, Splice, attribute_value, xstring_attribute},
};
use crate::{
    load::{LoadedSheet, MAIN_NAMESPACE},
    opc::Package,
    xml::{XmlEvent, XmlLimits, XmlPart},
};
use calc_doc_model::{ModelRoot, SheetVisibility};
use std::borrow::Cow;

const WORKSHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
const CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
const CHART_SHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet";
const CHART_SHEET_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml";
/// A chart sheet's part before its drawing is added (dc-oxh8w.23).
const EMPTY_CHART_SHEET: &[u8] = b"<chartsheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView zoomToFit=\"1\" workbookViewId=\"0\"/></sheetViews><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/></chartsheet>";

/// Whether a part is a chart sheet's (the saver names the ones it makes `xl/chartsheets/dnaChart<n>.xml`).
pub(crate) fn is_chart_sheet_part(name: &str) -> bool {
    name.contains("/chartsheets/")
}
const EMPTY: &[u8] = b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>";

pub(crate) fn expanded<'a>(
    package: &Package,
    workbook: &str,
    loaded: &'a [LoadedSheet],
    model: &ModelRoot,
) -> Vec<Cow<'a, LoadedSheet>> {
    let mut sheets: Vec<_> = loaded.iter().map(Cow::Borrowed).collect();
    let parent = workbook
        .rsplit_once('/')
        .map_or(String::new(), |(parent, _)| format!("{parent}/"));
    for entry in model.sheets() {
        if sheets.iter().any(|s| s.id() == entry.id()) {
            continue;
        }
        let chart = entry.kind() == calc_doc_model::SheetKind::Chart;
        let part = (1u32..)
            .map(|n| {
                if chart {
                    format!("{parent}chartsheets/dnaChart{n}.xml")
                } else {
                    format!("{parent}worksheets/dnaSheet{n}.xml")
                }
            })
            .find(|name| {
                package.part(name).is_none() && sheets.iter().all(|s| s.part().name() != name)
            })
            .expect("a free part");
        let relationship = (1u32..)
            .map(|n| if chart { format!("dnaChartsheet{n}") } else { format!("dnaWorksheet{n}") })
            .find(|id| {
                package
                    .relationships_of(Some(workbook))
                    .is_none_or(|rels| rels.items().iter().all(|r| &r.id != id))
                    && sheets.iter().all(|s| s.relationship() != id)
            })
            .expect("a free relationship");
        sheets.push(Cow::Owned(LoadedSheet::empty(
            entry.id(),
            relationship,
            part,
        )));
    }
    sheets
}

/// `sheets` with each sheet of `dangling` (its `r:id` named no relationship) given a part and a
/// relationship of its own, as Excel's save writes the repaired sheet.
pub(super) fn with_parts<'a>(
    package: &Package,
    workbook: &str,
    sheets: &[Cow<'a, LoadedSheet>],
    dangling: &[calc_doc_model::value::SheetId],
) -> Vec<Cow<'a, LoadedSheet>> {
    let mut out: Vec<Cow<'a, LoadedSheet>> = sheets.to_vec();
    let parent = workbook
        .rsplit_once('/')
        .map_or(String::new(), |(parent, _)| format!("{parent}/"));
    for id in dangling {
        let Some(at) = out.iter().position(|s| s.id() == *id) else {
            continue;
        };
        let part = (1u32..)
            .map(|n| format!("{parent}worksheets/dnaSheet{n}.xml"))
            .find(|name| {
                package.part(name).is_none() && out.iter().all(|s| s.part().name() != name)
            })
            .expect("a free part");
        let relationship = (1u32..)
            .map(|n| format!("dnaWorksheet{n}"))
            .find(|id| {
                package
                    .relationships_of(Some(workbook))
                    .is_none_or(|rels| rels.items().iter().all(|r| &r.id != id))
                    && out.iter().all(|s| s.relationship() != id)
            })
            .expect("a free relationship");
        out[at] = Cow::Owned(LoadedSheet::empty(*id, relationship, part));
    }
    out
}

pub(crate) fn read_sheet(package: &Package, name: &str) -> Result<XmlPart, SaveRefusal> {
    if package.part(name).is_some() {
        read_part(package, name)
    } else if is_chart_sheet_part(name) {
        Ok(XmlPart::new(name.to_owned(), EMPTY_CHART_SHEET.to_vec(), XmlLimits::default()))
    } else {
        Ok(XmlPart::new(
            name.to_owned(),
            EMPTY.to_vec(),
            XmlLimits::default(),
        ))
    }
}

pub(super) fn workbook(
    xml: &XmlPart,
    base: &ModelRoot,
    model: &ModelRoot,
    sheets: &[Cow<'_, LoadedSheet>],
) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut splice = Splice::new(xml.bytes());
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(element) = event else {
            continue;
        };
        if element.name.is(MAIN_NAMESPACE, "sheets") {
            let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
            let prefix = String::from_utf8_lossy(tag.prefix());
            let mut bytes = tag.rebuilt(&[], false);
            let mut originals = std::collections::BTreeMap::new();
            let end = loop {
                match reader.expect()? {
                    (XmlEvent::Start(child), child_span) => {
                        if child.name.is(MAIN_NAMESPACE, "sheet") {
                            if let Some(id) = crate::load::relationship_attribute(&child, "id") {
                                let declared = child.attribute("sheetId").map(str::to_owned);
                                originals.insert(id.to_owned(), (child_span, declared));
                            }
                        }
                        reader.element_end()?;
                    }
                    (XmlEvent::End(_), (_, end)) => break end,
                    _ => {}
                }
            };
            for entry in model.sheets() {
                let loaded = sheets
                    .iter()
                    .find(|s| s.id() == entry.id())
                    .expect("expanded sheet");
                let state = match entry.visibility() {
                    SheetVisibility::Visible => "visible",
                    SheetVisibility::Hidden => "hidden",
                    SheetVisibility::VeryHidden => "veryHidden",
                };
                if let Some(&((start, end), ref declared)) = originals.get(loaded.relationship()) {
                    let tag = RawTag::parse(&xml.bytes()[start..end]);
                    // A repeated `sheetId` is written as the new id the load gave the sheet.
                    let key = entry.key().get().to_string();
                    let changed = if declared.as_deref() == Some(key.as_str()) {
                        tag.rebuilt(&[("state", Some(state))], true)
                    } else {
                        tag.rebuilt(&[("state", Some(state)), ("sheetId", Some(&key))], true)
                    };
                    bytes.extend_from_slice(&RawTag::parse(&changed).rebuilt_xstring(
                        "name",
                        entry.name().text().utf16_code_units(),
                        true,
                    ));
                    continue;
                }
                bytes.extend_from_slice(format!("<{prefix}sheet name=").as_bytes());
                xstring_attribute(entry.name().text().utf16_code_units(), &mut bytes);
                bytes.extend_from_slice(format!(" sheetId=\"{}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=", entry.key().get()).as_bytes());
                attribute_value(loaded.relationship(), &mut bytes);
                let state = match entry.visibility() {
                    SheetVisibility::Visible => "visible",
                    SheetVisibility::Hidden => "hidden",
                    SheetVisibility::VeryHidden => "veryHidden",
                };
                bytes.extend_from_slice(format!(" state=\"{state}\"/>").as_bytes());
            }
            bytes.extend_from_slice(format!("</{prefix}sheets>").as_bytes());
            splice.replace((span.0, end), &bytes);
        } else if element.name.is(MAIN_NAMESPACE, "definedName") {
            if let Some(index) = element
                .attribute("localSheetId")
                .and_then(|s| crate::load::sheet::collapsed(s).parse::<usize>().ok())
            {
                let destination = base
                    .sheets()
                    .get(index)
                    .and_then(|old| model.sheets().iter().position(|s| s.id() == old.id()));
                if let Some(index) = destination {
                    let value = index.to_string();
                    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                    splice.replace(
                        span,
                        &tag.rebuilt(&[("localSheetId", Some(&value))], tag.is_empty()),
                    );
                } else {
                    let end = reader.element_end()?;
                    splice.replace((span.0, end), &[]);
                }
            }
        } else if element.name.is(MAIN_NAMESPACE, "workbookView") {
            // The view stays on its sheets, wherever they stand now. An index may point past the list or at a sheet
            // that is gone or hidden: then the first visible sheet is active, and the tabs start at the first.
            let place = |name: &str| {
                let index = match element.attribute(name) {
                    Some(text) => crate::load::sheet::collapsed(text).parse::<usize>().ok()?,
                    None => 0,
                };
                let id = base.sheets().get(index)?.id();
                model
                    .sheets()
                    .iter()
                    .position(|s| s.id() == id && s.visibility() == SheetVisibility::Visible)
            };
            let visible = || model.sheets().iter().position(|s| s.visibility() == SheetVisibility::Visible);
            let active = place("activeTab").or_else(visible).unwrap_or(0).to_string();
            let first = place("firstSheet").filter(|_| element.attribute("firstSheet").is_some()).unwrap_or(0).to_string();
            let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
            splice.replace(
                span,
                &tag.rebuilt(
                    &[("activeTab", Some(&active)), ("firstSheet", Some(&first))],
                    tag.is_empty(),
                ),
            );
        }
    }
    Ok(splice.finish())
}

/// The parts that `sheet`'s relationships reach and nothing else does once the sheets `removed` are gone.
fn only_used_by(package: &Package, sheet: &str, removed: &[&Cow<'_, LoadedSheet>], out: &Changes) -> Vec<String> {
    let reach = |from: Option<&str>, blocked: &dyn Fn(&str) -> bool| {
        let mut seen = std::collections::BTreeSet::new();
        let mut open = vec![from.map(str::to_owned)];
        while let Some(source) = open.pop() {
            let Some(rels) = package.relationships_of(source.as_deref()) else {
                continue;
            };
            // A target may spell its part's name with other letter cases.
            for part in rels.items().iter().filter_map(|r| r.resolved.as_deref()) {
                let part = package.part(part).map_or(part, |part| part.name());
                if !blocked(part) && seen.insert(part.to_owned()) {
                    open.push(Some(part.to_owned()));
                }
            }
        }
        seen
    };
    let gone = |part: &str| removed.iter().any(|sheet| sheet.part().name().eq_ignore_ascii_case(part));
    let kept = reach(None, &gone);
    // A relationship this save writes, such as that of a chart moved to another sheet, keeps its part too.
    let written = |part: &str| {
        let file = part.rsplit('/').next().unwrap_or(part).as_bytes();
        let added = out.added.iter().map(|(name, bytes)| (name, bytes));
        out.rewritten.iter().chain(added).any(|(name, bytes)| {
            name.ends_with(".rels")
                && package.relationships_of(Some(sheet)).is_none_or(|own| own.part() != name)
                && bytes.windows(file.len()).any(|held| held.eq_ignore_ascii_case(file))
                && !package.relationships().iter().any(|rels| {
                    rels.part() == name && rels.source().is_some_and(|source| !kept.contains(source))
                })
        })
    };
    reach(Some(sheet), &|part| kept.contains(part) || gone(part))
        .into_iter()
        .filter(|part| !written(part) && package.part(part).is_some())
        .collect()
}

pub(super) fn finish(
    package: &Package,
    workbook: &str,
    base: &ModelRoot,
    model: &ModelRoot,
    sheets: &[Cow<'_, LoadedSheet>],
    dangling: &[calc_doc_model::value::SheetId],
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let added: Vec<_> = sheets
        .iter()
        .filter(|s| base.sheet_by_id(s.id()).is_none() || dangling.contains(&s.id()))
        .collect();
    let removed: Vec<_> = sheets
        .iter()
        .filter(|s| model.sheet_by_id(s.id()).is_none())
        .collect();
    let mut gone_parts: Vec<String> = Vec::new();
    for sheet in &added {
        let bytes = out
            .rewritten
            .remove(sheet.part().name())
            .or_else(|| {
                out.added
                    .iter()
                    .find(|(name, _)| name == sheet.part().name())
                    .map(|(_, bytes)| bytes.clone())
            })
            .unwrap_or_else(|| if is_chart_sheet_part(sheet.part().name()) { EMPTY_CHART_SHEET.to_vec() } else { EMPTY.to_vec() });
        if let Some((_, current)) = out
            .added
            .iter_mut()
            .find(|(name, _)| name == sheet.part().name())
        {
            *current = bytes;
        } else {
            out.added.push((sheet.part().name().to_owned(), bytes));
        }
    }
    for sheet in &removed {
        // A dialog sheet goes with its controls. A chart sheet goes with its drawing; its chart, when the session moved it to another sheet, stays.
        if let Some(kind) = sheet.preserved_kind().filter(|kind| !matches!(*kind, "chart sheet" | crate::load::DIALOG_SHEET_KIND)) {
            return Err(SaveRefusal::PreservedSheetChanged {
                part: sheet.part().name().to_owned(),
                kind,
            });
        }
        out.rewritten.remove(sheet.part().name());
        out.removed.push(sheet.part().name().to_owned());
        if sheet.preserved_kind().is_none() {
            // What only a worksheet used goes with it: its drawings, tables, notes and controls.
            for part in only_used_by(package, sheet.part().name(), &removed, out) {
                out.rewritten.remove(&part);
                if let Some(rels) = package.relationships_of(Some(&part)) {
                    out.rewritten.remove(rels.part());
                    out.removed.push(rels.part().to_owned());
                }
                out.removed.push(part.clone());
                gone_parts.push(part);
            }
            if let Some(own) = package.relationships_of(Some(sheet.part().name())) {
                out.rewritten.remove(own.part());
                out.removed.push(own.part().to_owned());
            }
        } else {
            // The sheet's relationships go, and the drawing and controls only it used with them (its chart part stays: the
            // chart may have moved to another sheet, which then refers to it).
            if let Some(own) = package.relationships_of(Some(sheet.part().name())) {
                for r in own.items().iter().filter(|r| {
                    ["/drawing", "/vmlDrawing", "/ctrlProp"].iter().any(|kind| r.kind.ends_with(kind))
                }) {
                    let Some(drawing) = r.resolved.as_deref() else { continue };
                    let shared = package.parts().iter().any(|p| {
                        p.name() != sheet.part().name()
                            && package.relationships_of(Some(p.name())).is_some_and(|rels| {
                                rels.items().iter().any(|o| o.resolved.as_deref() == Some(drawing))
                            })
                    });
                    if !shared {
                        if let Some(rels) = package.relationships_of(Some(drawing)) {
                            out.removed.push(rels.part().to_owned());
                        }
                        out.rewritten.remove(drawing);
                        out.removed.push(drawing.to_owned());
                        gone_parts.push(drawing.to_owned());
                    }
                }
                out.removed.push(own.part().to_owned());
            }
        }
    }
    let rels =
        package
            .relationships_of(Some(workbook))
            .ok_or_else(|| SaveRefusal::InvalidPart {
                part: workbook.to_owned(),
                detail: "missing workbook relationships".to_owned(),
            })?;
    let original = read_part(package, rels.part())?;
    let current = out
        .rewritten
        .remove(rels.part())
        .map(|bytes| original.with_bytes(bytes));
    let xml = current.as_ref().unwrap_or(&original);
    let targets: Vec<_> = added
        .iter()
        .map(|s| super::author::relative_target(workbook, s.part().name()))
        .collect();
    let add: Vec<_> = added
        .iter()
        .zip(&targets)
        .map(|(s, target)| NewRelationship {
            mode: crate::opc::TargetMode::Internal,
            id: s.relationship(),
            kind: if is_chart_sheet_part(s.part().name()) { CHART_SHEET } else { WORKSHEET },
            target,
        })
        .collect();
    let bytes = parts::relationships(xml, None, &add)?;
    let xml = xml.with_bytes(bytes);
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    while let Some((event, span)) = reader.next()? {
        if let XmlEvent::Start(e) = event {
            if e.name.local == "Relationship"
                && removed
                    .iter()
                    .any(|s| e.attribute("Id") == Some(s.relationship()))
            {
                let end = reader.element_end()?;
                splice.replace((span.0, end), &[]);
            }
        }
    }
    out.rewritten
        .insert(rels.part().to_owned(), splice.finish());
    let original = package
        .content_types_xml()
        .map_err(|error| SaveRefusal::Part {
            part: "[Content_Types].xml".to_owned(),
            error,
        })?;
    let mut xml = out
        .content_types
        .take()
        .map(|bytes| original.with_bytes(bytes))
        .unwrap_or(original);
    let overrides: Vec<_> = added
        .iter()
        .map(|s| {
            (s.part().name(), if is_chart_sheet_part(s.part().name()) { CHART_SHEET_CONTENT_TYPE } else { CONTENT_TYPE })
        })
        .collect();
    let bytes = parts::content_types(&xml, None, &overrides)?;
    xml = xml.with_bytes(bytes);
    for sheet in removed {
        xml = xml.with_bytes(parts::content_types(&xml, Some(sheet.part().name()), &[])?);
    }
    for part in &gone_parts {
        xml = xml.with_bytes(parts::content_types(&xml, Some(part), &[])?);
    }
    out.content_types = Some(xml.bytes().to_vec());
    Ok(())
}
