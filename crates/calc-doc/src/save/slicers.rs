//! The slicers of tables and PivotTables in the package (MS-XLSX 2.3.2): a sheet's slicers parts, the workbook's slicer
//! caches and the lists that name both. What the session did not change stays as the file has it, and so do slicers that
//! are not read.

use super::author::Changes;
use super::controls_edit::remove_part;
use super::reader::Reader;
use super::text::{RawTag, Splice, attribute_value};
use super::{SaveRefusal, parts};
use crate::load::LoadedSheet;
use crate::load::slicers::{CACHE_REL, SLICER_REL};
use crate::opc::{Package, TargetMode};
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{CrossFilter, ModelRoot, Slicer};
use calc_doc_model::value::SheetId;
use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};

const M: &str = crate::load::MAIN_NAMESPACE;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const X15: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";
/// The worksheet's and the workbook's extensions that list the slicers and the caches of tables, and those of PivotTables.
const SHEET_LISTS: [&str; 2] = ["{3A4CF648-6AED-40f4-86FF-DC5316D8AED3}", "{A8765BA9-456A-4dab-B4F3-ACF838C121DE}"];
const CACHE_LISTS: [(&str, &str); 2] = [("{46BE6895-7355-4a93-B00E-2C351335B9C9}", X15), ("{BBE1A952-AA13-448e-AADC-164F8A28A991}", X14)];
const TABLE_CACHE: &str = "{2F2917AC-EB37-4324-AD4E-5DD8C200BD13}";
const HIDE: &str = "{470722E0-AACD-4C17-9CDC-17EF765DBC7E}";

fn quoted(value: &str) -> String {
    let mut out = Vec::new();
    attribute_value(value, &mut out);
    String::from_utf8(out).expect("attributes are UTF-8")
}

fn of_sheet(model: &ModelRoot, sheet: SheetId) -> impl Iterator<Item = &Slicer> {
    model.definitions().shapes(sheet).iter().filter_map(|shape| shape.slicer.as_deref())
}

/// The first free name of a numbered part.
fn free_part(package: &Package, out: &Changes, stem: &str) -> String {
    (1..).map(|n| format!("{stem}{n}.xml"))
        .find(|name| package.part(name).is_none() && !out.added.iter().any(|(held, _)| held == name)).expect("a free part name")
}

/// The attributes of an `x14:slicer`; one that states what the schema takes for granted is left out.
fn attributes(slicer: &Slicer) -> [(&'static str, Option<String>); 7] {
    [
        ("cache", Some(slicer.cache.clone())),
        ("caption", slicer.caption.clone()),
        ("columnCount", (slicer.columns != 1).then(|| slicer.columns.to_string())),
        ("showCaption", (!slicer.show_caption).then(|| "0".to_owned())),
        ("style", slicer.style.clone()),
        ("lockedPosition", slicer.locked.then(|| "1".to_owned())),
        ("rowHeight", Some(slicer.row_height.to_string())),
    ]
}

fn cache_attributes(slicer: &Slicer) -> [(&'static str, Option<String>); 7] {
    let of_table = |number: u32| slicer.pivot.is_none().then(|| number.to_string());
    [
        ("tableId", of_table(slicer.table)),
        ("column", of_table(slicer.column)),
        ("pivotCacheId", slicer.pivot.as_ref().map(|pivot| pivot.cache.to_string())),
        ("showMissing", slicer.pivot.as_ref().filter(|pivot| !pivot.show_missing).map(|_| "0".to_owned())),
        ("sortOrder", slicer.descending.then(|| "descending".to_owned())),
        ("customListSort", (!slicer.custom_lists).then(|| "0".to_owned())),
        ("crossFilter", match slicer.cross_filter {
            CrossFilter::None => Some("none".to_owned()),
            CrossFilter::InPlace => Some("showItemsWithNoData".to_owned()),
            CrossFilter::DataFirst => None,
        }),
    ]
}

fn stated(attributes: &[(&'static str, Option<String>)]) -> String {
    attributes.iter().filter_map(|(name, value)| Some(format!(" {name}={}", quoted(value.as_deref()?)))).collect()
}

/// What of `now` differs from `was`: an attribute that both mean alike stays as the file writes it.
fn changed<'a>(was: &[(&'static str, Option<String>)], now: &'a [(&'static str, Option<String>)]) -> Vec<(&'static str, Option<&'a str>)> {
    was.iter().zip(now).filter(|(was, now)| was.1 != now.1).map(|(_, (name, value))| (*name, value.as_deref())).collect()
}

/// The PivotTables that `slicer` filters, as its cache names them; empty without any.
fn pivot_tables(model: &ModelRoot, slicer: &Slicer) -> String {
    let named: String = model.sheets().iter().flat_map(|sheet| {
        let tables = model.definitions().pivots().sheet(sheet.id()).map_or(&[][..], |held| &held.tables);
        tables.iter().filter(|table| table.slicers.iter().any(|(_, held)| *held == slicer.cache))
            .map(|table| format!("<pivotTable tabId=\"{}\" name={}/>", sheet.key().get(), quoted(&table.name)))
    }).collect();
    if named.is_empty() { named } else { format!("<pivotTables>{named}</pivotTables>") }
}

/// The buttons of a slicer of PivotTables.
fn pivot_items(slicer: &Slicer) -> String {
    let Some(pivot) = &slicer.pivot else { return String::new() };
    let marks = slicer.cross_filter != CrossFilter::None;
    let items: String = pivot.items.iter().map(|item| {
        format!("<i x=\"{}\"{}{}/>", item.item, if item.chosen { " s=\"1\"" } else { "" }, if marks && !item.has_data { " nd=\"1\"" } else { "" })
    }).collect();
    format!("<items count=\"{}\">{items}</items>", pivot.items.len())
}

/// The header of the column that `slicer` filters, or the name of its field.
fn column_name(model: &ModelRoot, slicer: &Slicer) -> Option<String> {
    if let Some(pivot) = &slicer.pivot {
        return Some(pivot.field.clone());
    }
    let table = model.definitions().tables().iter().find(|table| table.id == slicer.table)?;
    let place = table.column_ids.iter().position(|id| *id == slicer.column)?;
    table.columns.get(place).cloned()
}

/// Bring the package's slicers from `before` to `after`.
pub(super) fn finish<S: Borrow<LoadedSheet>>(
    package: &Package, workbook: &str, sheets: &[S], before: &ModelRoot, after: &ModelRoot, out: &mut Changes,
) -> Result<(), SaveRefusal> {
    // The slicers of one cache share its settings: any of them stands for it.
    let caches = |model: &ModelRoot| -> BTreeMap<String, Slicer> {
        model.sheets().iter().flat_map(|sheet| of_sheet(model, sheet.id())).map(|slicer| (slicer.cache.clone(), slicer.clone())).collect()
    };
    let (held, wanted) = (caches(before), caches(after));
    if held.is_empty() && wanted.is_empty() {
        return Ok(());
    }
    for sheet in sheets.iter().map(Borrow::borrow).filter(|sheet| after.sheet_by_id(sheet.id()).is_some()) {
        let (was, now): (Vec<_>, Vec<_>) = (of_sheet(before, sheet.id()).collect(), of_sheet(after, sheet.id()).collect());
        if was != now {
            for pivot in [false, true] {
                let of_kind = |slicers: &[&'_ Slicer]| -> Vec<Slicer> {
                    slicers.iter().filter(|slicer| slicer.pivot.is_some() == pivot).map(|slicer| (*slicer).clone()).collect()
                };
                let (was, now) = (of_kind(&was), of_kind(&now));
                if was != now {
                    sheet_slicers(package, sheet, pivot, &was, &now, out)?;
                }
            }
        }
    }
    let links: Vec<_> = package.relationships_of(Some(workbook)).into_iter().flat_map(|links| links.items())
        .filter(|link| link.kind == CACHE_REL && link.mode == TargetMode::Internal)
        .filter_map(|link| Some((link.id.clone(), link.resolved.clone()?))).collect();
    let (mut gone, mut written) = ([BTreeSet::new(), BTreeSet::new()], BTreeSet::new());
    for (link, part) in links {
        let xml = parts::current_part(package, out, &part, b"")?;
        let mut reader = Reader::new(&xml);
        let Some((XmlEvent::Start(root), span)) = reader.next()? else { continue };
        let Some((name, was)) = root.attribute("name").and_then(|name| held.get_key_value(name)) else { continue };
        written.insert(name.clone());
        let Some(now) = wanted.get(name) else {
            if let Some(own) = package.relationships_of(Some(&part)) {
                out.removed.push(own.part().to_owned());
                out.rewritten.remove(own.part());
            }
            remove_part(package, out, &part)?;
            gone[usize::from(was.pivot.is_some())].insert(link);
            continue;
        };
        let mut splice = Splice::new(xml.bytes());
        let source = column_name(after, now).filter(|source| root.attribute("sourceName") != Some(source));
        if let Some(source) = &source {
            let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
            splice.replace(span, &tag.rebuilt(&[("sourceName", Some(source))], tag.is_empty()));
        }
        // The PivotTables and the buttons are written again where they differ.
        let tables = Some((pivot_tables(before, was), pivot_tables(after, now))).filter(|(was, now)| was != now).map(|(_, now)| now);
        let items = Some((pivot_items(was), pivot_items(now))).filter(|(was, now)| was != now).map(|(_, now)| now);
        let (was, now) = (cache_attributes(was), cache_attributes(now));
        let changes = changed(&was, &now);
        let any = !changes.is_empty() || tables.is_some() || items.is_some();
        let own = |text: &str, element: &str| text.replacen(&format!("<{element}"), &format!("<{element} xmlns=\"{X14}\""), 1);
        while let (true, Some((event, span))) = (any, reader.next()?) {
            let XmlEvent::Start(e) = event else { continue };
            if (e.name.is(X15, "tableSlicerCache") || e.name.is(X14, "tabular")) && !changes.is_empty() {
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                splice.replace(span, &tag.rebuilt(&changes, tag.is_empty()));
            } else if e.name.is(X14, "pivotTables") && tables.is_some() {
                splice.replace((span.0, reader.element_end()?), &[]);
            } else if e.name.is(X14, "data") && let Some(tables) = &tables {
                splice.replace((span.0, span.0), own(tables, "pivotTables").as_bytes());
            } else if e.name.is(X14, "items") && let Some(items) = &items {
                splice.replace((span.0, reader.element_end()?), own(items, "items").as_bytes());
            }
        }
        if source.is_some() || any {
            parts::put_part(package, out, &part, splice.finish());
        }
    }
    let mut added = [Vec::new(), Vec::new()];
    for (name, slicer) in wanted.iter().filter(|(name, _)| !written.contains(*name)) {
        let part = free_part(package, out, "xl/slicerCaches/slicerCache");
        let source = column_name(after, slicer).unwrap_or_default();
        let hide = if slicer.hide_without_data {
            format!("<x:ext uri=\"{HIDE}\" xmlns:x15=\"{X15}\"><x15:slicerCacheHideItemsWithNoData/></x:ext>")
        } else {
            String::new()
        };
        let settings = stated(&cache_attributes(slicer));
        let (content, extensions) = if slicer.pivot.is_some() {
            (format!("{}<data><tabular{settings}>{}</tabular></data>", pivot_tables(after, slicer), pivot_items(slicer)), hide)
        } else {
            (String::new(), format!("<x:ext uri=\"{TABLE_CACHE}\" xmlns:x15=\"{X15}\"><x15:tableSlicerCache{settings}/></x:ext>{hide}"))
        };
        let extensions = if extensions.is_empty() { extensions } else { format!("<extLst>{extensions}</extLst>") };
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<slicerCacheDefinition xmlns=\"{X14}\" xmlns:x=\"{M}\" name={} sourceName={}>\
             {content}{extensions}</slicerCacheDefinition>",
            quoted(name), quoted(&source),
        );
        parts::put_part(package, out, &part, body.into_bytes());
        parts::ensure_content_type(package, out, &part, "application/vnd.ms-excel.slicerCache+xml")?;
        added[usize::from(slicer.pivot.is_some())].push(parts::ensure_relationship(package, out, workbook, CACHE_REL, &part)?);
    }
    for (kind, (uri, namespace)) in CACHE_LISTS.into_iter().enumerate() {
        if !gone[kind].is_empty() || !added[kind].is_empty() {
            list(package, workbook, "workbook", uri, ("slicerCaches", namespace, "slicerCache"), &gone[kind], &added[kind], out)?;
            parts::remove_relationship_ids(package, out, workbook, &gone[kind])?;
        }
    }
    Ok(())
}

/// The slicers part of one sheet for tables, or the one for PivotTables, made for its first slicer and dropped with its last.
fn sheet_slicers(package: &Package, sheet: &LoadedSheet, pivot: bool, was: &[Slicer], now: &[Slicer], out: &mut Changes) -> Result<(), SaveRefusal> {
    let sheet_part = sheet.part().name();
    let links: Vec<_> = package.relationships_of(Some(sheet_part)).into_iter().flat_map(|links| links.items())
        .filter(|link| link.kind == SLICER_REL && link.mode == TargetMode::Internal)
        .filter_map(|link| Some((link.id.clone(), link.resolved.clone()?))).collect();
    let mut written = BTreeSet::new();
    let mut gone = BTreeSet::new();
    let mut open = None;
    for (link, part) in links {
        let xml = parts::current_part(package, out, &part, b"")?;
        let mut reader = Reader::new(&xml);
        let mut splice = Splice::new(xml.bytes());
        let (mut left, mut touched, mut of_kind) = (0, false, false);
        while let Some((event, span)) = reader.next()? {
            let XmlEvent::Start(e) = event else { continue };
            if !e.name.is(X14, "slicer") {
                continue;
            }
            let Some(old) = was.iter().find(|old| e.attribute("name") == Some(&old.name)) else {
                left += 1;
                reader.element_end()?;
                continue;
            };
            of_kind = true;
            let Some(new) = now.iter().find(|new| new.name == old.name) else {
                splice.replace((span.0, reader.element_end()?), &[]);
                touched = true;
                continue;
            };
            left += 1;
            written.insert(old.name.clone());
            let (old, new) = (attributes(old), attributes(new));
            let changes = changed(&old, &new);
            if !changes.is_empty() {
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                splice.replace(span, &tag.rebuilt(&changes, tag.is_empty()));
                touched = true;
            }
            reader.element_end()?;
        }
        if of_kind {
            open = Some((link.clone(), part.clone(), left));
        }
        if touched {
            parts::put_part(package, out, &part, splice.finish());
        }
    }
    let new: String = now.iter().filter(|slicer| !written.contains(&slicer.name))
        .map(|slicer| format!("<slicer xmlns=\"{X14}\" name={}{}/>", quoted(&slicer.name), stated(&attributes(slicer)))).collect();
    let mut added = Vec::new();
    match open {
        Some((link, part, 0)) if new.is_empty() => {
            remove_part(package, out, &part)?;
            gone.insert(link);
        }
        Some((_, part, _)) if !new.is_empty() => {
            let xml = parts::current_part(package, out, &part, b"")?;
            parts::put_part(package, out, &part, parts::append_root(&xml, new.as_bytes())?);
        }
        None if !new.is_empty() => {
            let part = free_part(package, out, "xl/slicers/slicer");
            let body = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<slicers xmlns=\"{X14}\">{}</slicers>",
                new.replace(&format!("<slicer xmlns=\"{X14}\""), "<slicer"));
            parts::put_part(package, out, &part, body.into_bytes());
            parts::ensure_content_type(package, out, &part, "application/vnd.ms-excel.slicer+xml")?;
            added.push(parts::ensure_relationship(package, out, sheet_part, SLICER_REL, &part)?);
        }
        _ => {}
    }
    if !gone.is_empty() || !added.is_empty() {
        list(package, sheet_part, "worksheet", SHEET_LISTS[usize::from(pivot)], ("slicerList", X14, "slicer"), &gone, &added, out)?;
        parts::remove_relationship_ids(package, out, sheet_part, &gone)?;
    }
    Ok(())
}

/// Takes the links `gone` from the list that the extension `uri` of `part` holds, and adds the links `added`. The list
/// is an element `(name, namespace)` of entries of the third name, each with an `r:id`.
#[allow(clippy::too_many_arguments)]
fn list(
    package: &Package, part: &str, root: &str, uri: &str, (name, namespace, entry): (&str, &str, &str),
    gone: &BTreeSet<String>, added: &[String], out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let source = package.part(part).map(|_| super::strings::read_part(package, part)).transpose()?;
    let xml: XmlPart = parts::current_part(package, out, part, source.as_ref().map_or(b"", |xml| xml.bytes()))?;
    let mut reader = Reader::new(&xml);
    let mut links = Vec::new();
    let mut inside = false;
    while let Some((event, _)) = reader.next()? {
        let XmlEvent::Start(e) = event else { continue };
        if e.name.local == "ext" {
            inside = e.attribute("uri").is_some_and(|held| held.eq_ignore_ascii_case(uri));
        } else if inside && e.name.is(X14, entry) {
            links.extend(e.attributes.iter().find(|a| a.name.is(REL, "id")).map(|a| a.value.as_str().to_owned()));
        }
    }
    links.retain(|link| !gone.contains(link));
    links.extend(added.iter().cloned());
    let body = (!links.is_empty()).then(|| {
        let prefix = if namespace == X14 { "x14" } else { "x15" };
        let entries: String = links.iter().map(|link| format!("<x14:{entry} r:id={}/>", quoted(link))).collect();
        format!("<{prefix}:{name} xmlns:x14=\"{X14}\" xmlns:r=\"{REL}\">{entries}</{prefix}:{name}>").into_bytes()
    });
    let bytes = super::sparkline::extension(&xml, root, uri, &format!("xmlns:x15=\"{X15}\""), body)?;
    parts::put_part(package, out, part, bytes);
    Ok(())
}
