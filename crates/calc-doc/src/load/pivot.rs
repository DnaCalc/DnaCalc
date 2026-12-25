//! Saved pivot metadata. Cache records and unknown fields remain in the retained OPC package;
//! reading a definition neither refreshes it nor promotes saved output to calculated values.
use super::{Events, LoadError, MAIN_NAMESPACE as M, read_xml};
use crate::{
    opc::{Package, TargetMode},
    xml::{XmlElement, XmlEvent},
};
use calc_doc_model::value::{CellKey, GridArea, SheetId};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub use calc_doc_model::pivot::*;
fn decoded(value: &str, events: &Events<'_>) -> Result<String, LoadError> {
    String::from_utf16(&super::strings::decode(value))
        .map_err(|_| events.invalid("A pivot string has an unpaired UTF-16 code unit"))
}
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const X15: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";
const FILL_DOWN_URI: &str = "{2946ED86-A175-432a-8AC1-64E0C546D7DE}";
fn attrs(e: &XmlElement) -> BTreeMap<String, String> {
    e.attributes
        .iter()
        .filter(|a| a.name.namespace.is_none())
        .map(|a| {
            let name = a.name.local.to_string();
            let text = is_text(&name).then(|| String::from_utf16(&super::strings::decode(&a.value)).ok()).flatten();
            (name, text.unwrap_or_else(|| a.value.clone()))
        })
        .collect()
}
/// The attributes of a PivotTable and its cache that hold a text (ST_Xstring), in which `_x0041_` stands for a character.
pub(crate) fn is_text(attribute: &str) -> bool {
    matches!(attribute, "name" | "caption" | "formula" | "tag" | "subtotalCaption" | "dataCaption" | "grandTotalCaption" | "errorCaption"
        | "missingCaption" | "rowHeaderCaption" | "colHeaderCaption" | "pageStyle" | "pivotTableStyle" | "vacatedStyle" | "propertyName")
}
fn rid(e: &XmlElement) -> Option<&str> {
    e.attributes
        .iter()
        .find(|a| a.name.is(R, "id"))
        .map(|a| a.value.as_str())
}
fn required<'a>(e: &'a XmlElement, key: &str, events: &Events<'_>) -> Result<&'a str, LoadError> {
    e.attribute(key)
        .ok_or_else(|| events.invalid("A required pivot attribute is missing"))
}
fn integer<T: std::str::FromStr>(
    e: &XmlElement,
    key: &str,
    events: &Events<'_>,
) -> Result<T, LoadError> {
    required(e, key, events)?
        .parse()
        .map_err(|_| events.invalid("A pivot index is invalid"))
}
fn optional_integer<T: std::str::FromStr>(
    e: &XmlElement,
    key: &str,
    events: &Events<'_>,
) -> Result<Option<T>, LoadError> {
    e.attribute(key)
        .map(|s| {
            s.parse()
                .map_err(|_| events.invalid("A pivot count is invalid"))
        })
        .transpose()
}
fn related(package: &Package, part: &str, id: &str, kind: &str) -> Option<String> {
    package
        .relationships_of(Some(part))?
        .items()
        .iter()
        .find(|r| r.id == id && r.kind == format!("{R}/{kind}") && r.mode == TargetMode::Internal)?
        .resolved
        .clone()
}
fn issue(part: &str, error: impl std::fmt::Display) -> PivotIssue {
    PivotIssue {
        part: part.into(),
        detail: error.to_string(),
        owner: "dc-8wp",
    }
}

/// Read the declared cache identities, not every part whose name resembles a cache.
pub(crate) fn read_caches(package: &Package, workbook: &str) -> PivotCaches {
    let mut out = PivotCaches::default();
    let mut seen = BTreeSet::new();
    let result = (|| -> Result<(), LoadError> {
        let xml = read_xml(package, workbook)?;
        let mut events = Events::new(&xml);
        events.root(M, "workbook", "The pivot owner is not a workbook")?;
        loop {
            match events.next()? {
                Some(XmlEvent::Start(e)) if e.name.is(M, "pivotCaches") => {
                    loop {
                        match events.next()? {
                            Some(XmlEvent::Start(e)) if e.name.is(M, "pivotCache") => {
                                let id = integer::<u32>(&e, "cacheId", &events)?;
                                let part = rid(&e).and_then(|id| {
                                    related(package, workbook, id, "pivotCacheDefinition")
                                });
                                events.skip()?;
                                if !seen.insert(id) {
                                    out.caches.remove(&id);
                                    out.issues.push(issue(workbook, "Duplicate pivot cache ID"));
                                    continue;
                                }
                                match part{
                        Some(part)=>match read_cache(package,&part,id){Ok(cache)=>{if out.caches.insert(id,Arc::new(cache)).is_some(){out.issues.push(issue(&part,"Duplicate pivot cache ID"));out.caches.remove(&id);}},Err(e)=>out.issues.push(issue(&part,e))},
                        None=>out.issues.push(issue(workbook,format!("Pivot cache {id} has no internal definition relationship"))),
                    }
                            }
                            Some(XmlEvent::Start(_)) => events.skip()?,
                            Some(XmlEvent::End(_)) => break,
                            Some(XmlEvent::Text(_)) => {}
                            None => {
                                return Err(events.invalid("The workbook ends inside pivotCaches"));
                            }
                        }
                    }
                }
                Some(XmlEvent::Start(_)) => events.skip()?,
                Some(XmlEvent::End(_)) => break,
                Some(XmlEvent::Text(_)) => {}
                None => return Err(events.invalid("The workbook ends before its close")),
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        out.issues.push(issue(workbook, e));
    }
    out
}
fn read_cache(package: &Package, part: &str, id: u32) -> Result<PivotCache, LoadError> {
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    let root = events.root(
        M,
        "pivotCacheDefinition",
        "The cache part has no pivotCacheDefinition root",
    )?;
    let records_part = rid(&root).and_then(|id| related(package, part, id, "pivotCacheRecords"));
    if rid(&root).is_some() && records_part.is_none() {
        return Err(events.invalid("The pivot cache records relationship is unavailable"));
    }
    let mut cache = PivotCache {
        id,
        part: part.into(),
        records_part,
        record_count: optional_integer(&root, "recordCount", &events)?,
        source_type: String::new(),
        source_connection_id: None,
        source_sheet: None,
        source_range: None,
        source_name: None,
        source_part: None,
        fields: Vec::new(),
        calculated_items: Vec::new(),
        attributes: attrs(&root),
        unsupported: Vec::new(),
        snapshot: None,
    };
    if let Some(user) = root.attribute("refreshedBy") {
        cache.attributes.insert("refreshedBy".into(), decoded(user, &events)?);
    }
    let mut path = Vec::<String>::new();
    let mut cache_source_seen = false;
    let mut item_count = 0usize;
    let mut group_items_seen = false;
    let mut discrete_count = None;
    let mut item_scope: Option<(usize, bool, Option<String>, Option<u32>, Option<u32>)> = None;
    while let Some(event) = events.next()? {
        match event {
            XmlEvent::Start(e) => {
                if let Some((step, invalid, formula, field, item)) = item_scope.as_mut() {
                    let names: Vec<_> = path.iter().map(String::as_str).collect();
                    let known = match (*step, names.as_slice(), e.name.local.as_str()) {
                        (0, ["calculatedItems"], "calculatedItem") => {
                            // No formula attribute: Excel's empty item from inserting cells inside a pivot.
                            *formula = match e.attribute("formula") {
                                None if e.attributes.is_empty() => Some(String::new()),
                                value => value.filter(|value| !value.is_empty()).map(str::to_owned),
                            };
                            e.attributes.len() <= 1 && formula.is_some()
                        }
                        (1, ["calculatedItems", "calculatedItem"], "pivotArea") => {
                            e.attributes.len() == 3
                                && e.attribute("cacheIndex") == Some("1")
                                && e.attribute("outline") == Some("0")
                                && e.attribute("fieldPosition") == Some("0")
                        }
                        (2, ["calculatedItems", "calculatedItem", "pivotArea"], "references") => {
                            e.attributes.len() == 1 && e.attribute("count") == Some("1")
                        }
                        (
                            3,
                            [
                                "calculatedItems",
                                "calculatedItem",
                                "pivotArea",
                                "references",
                            ],
                            "reference",
                        ) => {
                            *field = e.attribute("field").and_then(|value| value.parse().ok());
                            e.attributes.len() == 2
                                && e.attribute("count") == Some("1")
                                && field.is_some()
                        }
                        (
                            4,
                            [
                                "calculatedItems",
                                "calculatedItem",
                                "pivotArea",
                                "references",
                                "reference",
                            ],
                            "x",
                        ) => {
                            *item = e.attribute("v").and_then(|value| value.parse().ok());
                            e.attributes.len() == 1 && item.is_some()
                        }
                        _ => false,
                    };
                    *invalid |= !known
                        || e.name.namespace.as_deref() != Some(M)
                        || e.attributes
                            .iter()
                            .any(|attr| attr.name.namespace.is_some());
                    *step += 1;
                }
                if e.name.namespace.as_deref() == Some(M) {
                    match (
                        path.iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .as_slice(),
                        e.name.local.as_str(),
                    ) {
                        (
                            [],
                            "calculatedMembers" | "cacheHierarchies" | "dimensions"
                            | "measureGroups" | "maps",
                        )
                        | (["cacheFields", "cacheField"], "mpMap" | "extLst") => {
                            cache.unsupported.push(e.name.local.to_string())
                        }
                        ([], "calculatedItems") => {
                            if item_scope.is_some()
                                || !cache.calculated_items.is_empty()
                                || e.attributes.len() != 1
                                || e.attribute("count") != Some("1")
                                || e.attributes
                                    .iter()
                                    .any(|attr| attr.name.namespace.is_some())
                            {
                                cache
                                    .unsupported
                                    .push("unsupported calculated items".into());
                            }
                            item_scope = Some((0, false, None, None, None));
                        }
                        ([], "cacheSource") => {
                            if cache_source_seen {
                                return Err(events.invalid("Duplicate pivot cache sources"));
                            }
                            cache_source_seen = true;
                            cache.source_type = required(&e, "type", &events)?.into();
                            cache.source_connection_id =
                                optional_integer::<u32>(&e, "connectionId", &events)?
                                    .filter(|id| *id != 0);
                        }
                        (["cacheSource"], "worksheetSource") => {
                            cache.source_sheet = e.attribute("sheet").map(|text| decoded(text, &events)).transpose()?;
                            cache.source_range = e.attribute("ref").map(str::to_owned);
                            cache.source_name = e.attribute("name").map(|text| decoded(text, &events)).transpose()?;
                            cache.source_part = rid(&e).map(|id| {
                                let target = package.relationships_of(Some(part)).into_iter().flat_map(|rels| rels.items())
                                    .find(|rel| rel.id == id).map(|rel| rel.target.clone());
                                target.unwrap_or_else(|| id.to_owned())
                            });
                        }
                        (["cacheFields"], "cacheField") => {
                            group_items_seen = false;
                            discrete_count = None;
                            cache.fields.push(PivotCacheField {
                                name: decoded(required(&e, "name", &events)?, &events)?,
                                shared_items: None,
                                group: None,
                                items: Vec::new(),
                                unused_items: Vec::new(),
                                formula_items: Vec::new(),
                                attributes: attrs(&e),
                            });
                        }
                        (["cacheFields", "cacheField"], "fieldGroup") => {
                            if cache
                                .fields
                                .last()
                                .is_some_and(|field| field.group.is_some())
                            {
                                cache.unsupported.push("duplicate field group".into());
                            }
                            if let Some(field) = cache.fields.last_mut() {
                                field.group = Some(PivotCacheGroup {
                                    attributes: attrs(&e),
                                    range: None,
                                    discrete: None,
                                    numeric_items: None,
                                });
                            }
                        }
                        (["cacheFields", "cacheField", "fieldGroup"], "rangePr") => {
                            if cache
                                .fields
                                .last()
                                .and_then(|field| field.group.as_ref())
                                .is_some_and(|group| group.range.is_some())
                            {
                                cache.unsupported.push("duplicate grouping range".into());
                            }
                            if let Some(group) = cache
                                .fields
                                .last_mut()
                                .and_then(|field| field.group.as_mut())
                            {
                                group.range = Some(attrs(&e));
                            }
                        }
                        (["cacheFields", "cacheField", "fieldGroup"], "discretePr") => {
                            if e.attributes.iter().any(|attr| {
                                attr.name.local != "count" || attr.name.namespace.is_some()
                            }) || cache
                                .fields
                                .last()
                                .and_then(|field| field.group.as_ref())
                                .is_none_or(|group| group.discrete.is_some())
                            {
                                cache
                                    .unsupported
                                    .push("unsupported discrete grouping".into());
                            }
                            discrete_count = optional_integer::<u32>(&e, "count", &events)?
                                .map(|count| count as usize);
                            if let Some(group) = cache
                                .fields
                                .last_mut()
                                .and_then(|field| field.group.as_mut())
                            {
                                group.discrete = Some(Vec::new());
                            }
                        }
                        (["cacheFields", "cacheField", "fieldGroup", "discretePr"], "x") => {
                            if e.attributes
                                .iter()
                                .any(|attr| attr.name.local != "v" || attr.name.namespace.is_some())
                            {
                                cache
                                    .unsupported
                                    .push("unsupported discrete grouping item".into());
                            }
                            let index = integer(&e, "v", &events)?;
                            if let Some(discrete) = cache
                                .fields
                                .last_mut()
                                .and_then(|field| field.group.as_mut())
                                .and_then(|group| group.discrete.as_mut())
                            {
                                if discrete.len() >= 100_000 {
                                    return Err(events
                                        .invalid("Pivot grouping exceeds 100,000 items (dc-8wp)"));
                                }
                                discrete.push(index);
                            }
                        }
                        (["cacheFields", "cacheField", "fieldGroup"], "groupItems") => {
                            if group_items_seen {
                                cache.unsupported.push("duplicate group items".into());
                            }
                            if let Some(field) = cache.fields.last_mut() {
                                if !matches!(
                                    field.attributes.get("databaseField").map(String::as_str),
                                    Some("0" | "false")
                                ) {
                                    if let Some(group) = field.group.as_mut() {
                                        group.numeric_items = Some(Vec::new());
                                    }
                                }
                            }
                            group_items_seen = true;
                        }
                        (["cacheFields", "cacheField", "fieldGroup", "groupItems"], _) => {
                            if item_count >= 100_000 {
                                return Err(events.invalid(
                                    "Pivot group item reading exceeds 100,000 items (dc-8wp)",
                                ));
                            }
                            item_count += 1;
                            let value = item(&e, &events)?;
                            if let Some(field) = cache.fields.last_mut() {
                                if let Some(items) = field
                                    .group
                                    .as_mut()
                                    .and_then(|group| group.numeric_items.as_mut())
                                {
                                    items.push(value);
                                } else {
                                    field.items.push(value);
                                }
                            }
                            events.skip()?;
                            continue;
                        }
                        (["cacheFields", "cacheField", "fieldGroup"], child)
                            if child != "groupItems" =>
                        {
                            cache
                                .unsupported
                                .push(format!("unsupported field group {child}"));
                        }
                        (["cacheFields", "cacheField"], "sharedItems") => {
                            if cache.fields.last().is_some_and(|field| {
                                matches!(
                                    field.attributes.get("databaseField").map(String::as_str),
                                    Some("0" | "false")
                                )
                            }) {
                                cache
                                    .unsupported
                                    .push("shared items on a grouped field".into());
                            }
                            if let Some(field) = cache.fields.last_mut() {
                                field.shared_items = optional_integer(&e, "count", &events)?;
                            }
                        }
                        (["cacheFields", "cacheField", "sharedItems"], _) => {
                            if item_count >= 100_000 {
                                return Err(events.invalid(
                                    "Pivot shared item reading exceeds 100,000 items (dc-8wp)",
                                ));
                            }
                            item_count += 1;
                            if e.attribute("f")
                                .is_some_and(|value| !matches!(value, "0" | "1" | "false" | "true"))
                            {
                                cache
                                    .unsupported
                                    .push("invalid calculated-item cache flag".into());
                            }
                            if e.attribute("u")
                                .is_some_and(|value| !matches!(value, "0" | "1" | "false" | "true"))
                            {
                                cache.unsupported.push("invalid unused-item flag".into());
                            }
                            if let Some(field) = cache.fields.last_mut() {
                                if matches!(e.attribute("u"), Some("1" | "true")) {
                                    field.unused_items.push(field.items.len() as u32);
                                }
                                if matches!(e.attribute("f"), Some("1" | "true")) {
                                    field.formula_items.push(field.items.len() as u32);
                                }
                                field.items.push(item(&e, &events)?);
                            }
                            events.skip()?;
                            continue;
                        }
                        _ => {}
                    }
                }
                path.push(if e.name.namespace.as_deref() == Some(M) {
                    e.name.local.to_string()
                } else {
                    "#other-namespace".into()
                });
            }
            XmlEvent::End(_) => {
                if path.iter().map(String::as_str).collect::<Vec<_>>() == ["calculatedItems"] {
                    match item_scope.take() {
                        Some((5, false, Some(formula), Some(field), Some(item))) => {
                            cache.calculated_items.push(PivotCalculatedItem {
                                formula,
                                field,
                                item,
                            })
                        }
                        _ => cache
                            .unsupported
                            .push("unsupported calculated items".into()),
                    }
                }
                if path.iter().map(String::as_str).collect::<Vec<_>>()
                    == ["cacheFields", "cacheField", "fieldGroup", "discretePr"]
                {
                    let actual = cache
                        .fields
                        .last()
                        .and_then(|field| field.group.as_ref())
                        .and_then(|group| group.discrete.as_ref())
                        .map(Vec::len);
                    if discrete_count.is_none() || discrete_count != actual {
                        cache
                            .unsupported
                            .push("invalid discrete grouping count".into());
                    }
                }
                if path.pop().is_none() {
                    break;
                }
            }
            XmlEvent::Text(_) => {}
        }
    }
    if cache.calculated_items.len() == 1 {
        let item = &cache.calculated_items[0];
        if cache.fields.get(item.field as usize).is_none_or(|field| {
            field.formula_items.as_slice() != [item.item]
                || !matches!(
                    field.items.get(item.item as usize),
                    Some(PivotItem::Text(_))
                )
        }) || cache
            .fields
            .iter()
            .enumerate()
            .any(|(index, field)| index != item.field as usize && !field.formula_items.is_empty())
        {
            cache
                .unsupported
                .push("invalid calculated item mapping".into());
        }
    } else if cache
        .fields
        .iter()
        .any(|field| !field.formula_items.is_empty())
    {
        cache.unsupported.push("unmapped calculated item".into());
    }
    for (field_index, field) in cache.fields.iter().enumerate() {
        let virtual_field = matches!(
            field.attributes.get("databaseField").map(String::as_str),
            Some("0" | "false")
        );
        if field.attributes.contains_key("formula") && (!virtual_field || field.group.is_some()) {
            cache
                .unsupported
                .push("unsupported calculated cache field".into());
        }
        if let Some(group) = &field.group {
            if group
                .attributes
                .keys()
                .any(|name| name != "base" && name != "par")
            {
                cache
                    .unsupported
                    .push("unsupported field-group attributes".into());
            }
            if virtual_field {
                let supported = !group.attributes.contains_key("par")
                    && group.discrete.is_none()
                    && group.numeric_items.is_none()
                    && group
                        .attributes
                        .get("base")
                        .and_then(|v| v.parse::<usize>().ok())
                        .is_some()
                    && group.range.as_ref().is_some_and(|range| {
                        matches!(
                            range.get("groupBy").map(String::as_str),
                            Some("days" | "months" | "quarters" | "years")
                        ) && range.contains_key("startDate")
                            && range.contains_key("endDate")
                            && ["autoStart", "autoEnd"].iter().all(|key| {
                                range.get(*key).is_none_or(|v| {
                                    matches!(v.as_str(), "0" | "1" | "false" | "true")
                                })
                            })
                            && range.keys().all(|k| {
                                matches!(
                                    k.as_str(),
                                    "groupBy"
                                        | "startDate"
                                        | "endDate"
                                        | "autoStart"
                                        | "autoEnd"
                                        | "groupInterval"
                                )
                            })
                    })
                    && field
                        .items
                        .iter()
                        .all(|item| matches!(item, PivotItem::Text(_)))
                    && group.range.as_ref().is_some_and(|range| {
                        match range.get("groupBy").map(String::as_str) {
                            Some("days") if !range.contains_key("groupInterval") => {
                                field.items.len() == 368
                            }
                            Some("days") => {
                                let fixed = |key: &str| {
                                    matches!(
                                        range.get(key).map(String::as_str),
                                        Some("0" | "false")
                                    )
                                };
                                let bound = |key: &str| {
                                    range.get(key).and_then(|value| {
                                        PivotItem::Date(value.clone()).date_serial()
                                    })
                                };
                                match (bound("startDate"), bound("endDate")) {
                                    (Some(start), Some(end))
                                        if range.get("groupInterval").is_some_and(|v| v == "7")
                                            && fixed("autoStart")
                                            && fixed("autoEnd")
                                            && start.fract() == 0.0
                                            && end.fract() == 0.0
                                            && end >= start =>
                                    {
                                        (((end - start) / 7.0).floor() as usize).checked_add(3)
                                            == Some(field.items.len())
                                    }
                                    _ => false,
                                }
                            }
                            Some("months") => {
                                !range.contains_key("groupInterval") && field.items.len() == 14
                            }
                            Some("quarters") => {
                                !range.contains_key("groupInterval") && field.items.len() == 6
                            }
                            Some("years") if !range.contains_key("groupInterval") => {
                                let year = |key: &str| {
                                    range
                                        .get(key)
                                        .and_then(|s| s.split('-').next())
                                        .and_then(|s| s.parse::<i64>().ok())
                                };
                                match (year("startDate"), year("endDate")) {
                                    (Some(first), Some(last))
                                        if (1900..=9999).contains(&first)
                                            && (first..=9999).contains(&last) =>
                                    {
                                        usize::try_from(last - first + 3).ok()
                                            == Some(field.items.len())
                                    }
                                    _ => false,
                                }
                            }
                            _ => false,
                        }
                    });
                let discrete_supported = !group.attributes.contains_key("par")
                    && group.range.is_none()
                    && group.numeric_items.is_none()
                    && group
                        .attributes
                        .get("base")
                        .and_then(|value| value.parse::<usize>().ok())
                        .and_then(|base| cache.fields.get(base))
                        .is_some_and(|base| {
                            base.group
                                .as_ref()
                                .and_then(|parent| parent.attributes.get("par"))
                                .and_then(|value| value.parse::<usize>().ok())
                                == Some(field_index)
                                && base.items.iter().all(|item| {
                                    matches!(item, PivotItem::Text(_) | PivotItem::Missing)
                                })
                                && group.discrete.as_ref().is_some_and(|mapping| {
                                    mapping.len() == base.items.len()
                                        && mapping
                                            .iter()
                                            .all(|&index| (index as usize) < field.items.len())
                                })
                        })
                    && field
                        .items
                        .iter()
                        .all(|item| matches!(item, PivotItem::Text(_) | PivotItem::Missing));
                if !supported && !discrete_supported {
                    cache.unsupported.push("unsupported grouping".into());
                }
            } else {
                let numeric = group.discrete.is_none()
                    && !group.attributes.contains_key("par")
                    && group
                        .attributes
                        .get("base")
                        .and_then(|v| v.parse::<usize>().ok())
                        == Some(field_index)
                    && group.range.as_ref().is_some_and(|range| {
                        let fixed = |key: &str| {
                            matches!(range.get(key).map(String::as_str), Some("0" | "false"))
                        };
                        let number = |key: &str| {
                            range
                                .get(key)
                                .and_then(|v| v.parse::<f64>().ok())
                                .filter(|n| {
                                    n.is_finite()
                                        && n.fract() == 0.0
                                        && n.abs() <= 4_503_599_627_370_496.0
                                })
                        };
                        match (
                            number("startNum"),
                            number("endNum"),
                            number("groupInterval"),
                        ) {
                            (Some(start), Some(end), Some(step))
                                if fixed("autoStart")
                                    && fixed("autoEnd")
                                    && end > start
                                    && step > 0.0
                                    && ((end - start) / step).fract() == 0.0
                                    && range.keys().all(|key| {
                                        matches!(
                                            key.as_str(),
                                            "autoStart"
                                                | "autoEnd"
                                                | "startNum"
                                                | "endNum"
                                                | "groupInterval"
                                        )
                                    }) =>
                            {
                                let count = ((end - start) / step) as usize;
                                count <= 100_000
                                    && group.numeric_items.as_ref().is_some_and(|items| {
                                        items.len() == count + 2
                                            && items
                                                .iter()
                                                .all(|item| matches!(item, PivotItem::Text(_)))
                                    })
                            }
                            _ => false,
                        }
                    });
                let parent = group.range.is_none()
                    && group.discrete.is_none()
                    && group.numeric_items.is_none()
                    && !group.attributes.contains_key("base")
                    && group
                        .attributes
                        .get("par")
                        .and_then(|v| v.parse::<usize>().ok())
                        .is_some_and(|i| i < cache.fields.len());
                if !numeric && !parent {
                    cache
                        .unsupported
                        .push("unsupported source-field grouping".into());
                }
            }
        } else if virtual_field
            && field
                .attributes
                .get("formula")
                .is_none_or(|formula| formula.is_empty())
        {
            cache
                .unsupported
                .push("unsupported virtual cache field".into());
        }
    }
    Ok(cache)
}

/// Read the pivotParts collection in the worksheet's existing event stream.
pub(crate) fn read_parts(
    package: &Package,
    sheet_part: &str,
    sheet: SheetId,
    events: &mut Events<'_>,
    out: &mut SheetPivots,
) -> Result<(), LoadError> {
    let mut seen = out
        .tables
        .iter()
        .map(|t| t.part.clone())
        .collect::<BTreeSet<_>>();
    loop {
        match events.next()? {
            Some(XmlEvent::Start(e)) if e.name.is(M, "pivotPart") => {
                let part = rid(&e).and_then(|id| related(package, sheet_part, id, "pivotTable"));
                events.skip()?;
                match part {
                    Some(part) if !seen.insert(part.clone()) => out
                        .issues
                        .push(issue(&part, "Duplicate pivot part reference")),
                    Some(part) => match read_table(package, &part, sheet) {
                        Ok(table) => out.tables.push(table),
                        Err(e) => out.issues.push(issue(&part, e)),
                    },
                    None => out.issues.push(issue(
                        sheet_part,
                        "The saved pivot has no internal definition relationship",
                    )),
                }
            }
            Some(XmlEvent::Start(_)) => events.skip()?,
            Some(XmlEvent::End(_)) => return Ok(()),
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("The worksheet ends inside pivotParts")),
        }
    }
}

/// Worksheet pivots are implicit relationship targets in SpreadsheetML. Retain support for
/// the older synthetic fixture's explicit list, without reading any definition twice.
/// https://learn.microsoft.com/en-us/office/open-xml/spreadsheet/working-with-pivottables
pub(crate) fn read_related(
    package: &Package,
    sheet_part: &str,
    sheet: SheetId,
    out: &mut SheetPivots,
) {
    let mut seen = out
        .tables
        .iter()
        .map(|t| t.part.clone())
        .chain(out.issues.iter().map(|i| i.part.clone()))
        .collect::<BTreeSet<_>>();
    for rel in package
        .relationships_of(Some(sheet_part))
        .into_iter()
        .flat_map(|r| r.items())
        .filter(|r| r.kind == format!("{R}/pivotTable"))
    {
        let Some(part) = rel
            .resolved
            .as_deref()
            .filter(|_| rel.mode == TargetMode::Internal)
        else {
            out.issues.push(issue(
                sheet_part,
                "A pivot relationship has no internal definition target",
            ));
            continue;
        };
        if seen.insert(part.to_owned()) {
            match read_table(package, part, sheet) {
                Ok(table) => out.tables.push(table),
                Err(e) => out.issues.push(issue(part, e)),
            }
        }
    }
}

fn read_table(package: &Package, part: &str, sheet: SheetId) -> Result<PivotTable, LoadError> {
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    let root = events.root(
        M,
        "pivotTableDefinition",
        "The table part has no pivotTableDefinition root",
    )?;
    let name = decoded(required(&root, "name", &events)?, &events)?;
    let cache_id = integer(&root, "cacheId", &events)?;
    let mut location = None;
    let mut location_attrs = BTreeMap::new();
    let mut fields = Vec::<PivotField>::new();
    let mut row_items = Vec::<PivotAxisItem>::new();
    let mut col_items = Vec::<PivotAxisItem>::new();
    let mut style = None;
    let mut formats = Vec::<PivotFormat>::new();
    let mut unsupported = Vec::new();
    let mut row_fields = Vec::new();
    let mut column_fields = Vec::new();
    let mut page_fields = Vec::new();
    let mut filters = Vec::<PivotFilter>::new();
    let mut invalid_filters = Vec::<bool>::new();
    let mut reading = SavedFilter::default();
    let mut data_fields = Vec::new();
    let mut path = Vec::<String>::new();
    // The supported scope selects a single data field over the whole opposite axis.
    let mut sort_scope: Option<SortScope> = None;
    let mut data_extension: Option<(usize, bool, Option<String>)> = None;
    while let Some(event) = events.next()? {
        match event {
            XmlEvent::Start(e) => {
                let filter_path: Vec<_> = path.iter().map(String::as_str).collect();
                if let Some(scope) = sort_scope.as_mut() {
                    scope.read(&filter_path, &e);
                }
                if let Some((step, invalid, show)) = data_extension.as_mut() {
                    let known = match (*step, filter_path.as_slice(), e.name.local.as_str()) {
                        (0, ["dataFields", "dataField", "extLst"], "ext") => {
                            e.name.namespace.as_deref() == Some(M)
                                && e.attributes.len() == 1
                                && e.attribute("uri")
                                    == Some("{E15A36E0-9728-4e99-A89B-3F7291B0FE68}")
                        }
                        (1, ["dataFields", "dataField", "extLst", "ext"], "dataField") => {
                            *show = e
                                .attribute("pivotShowAs")
                                .filter(|v| {
                                    matches!(
                                        *v,
                                        "percentOfParentRow"
                                            | "percentOfParentCol"
                                            | "percentOfParent"
                                            | "percentOfRunningTotal"
                                            | "rankAscending"
                                            | "rankDescending"
                                    )
                                })
                                .map(str::to_owned);
                            e.name.namespace.as_deref() == Some(X14)
                                && e.attributes.len() == 1
                                && show.is_some()
                        }
                        _ => false,
                    };
                    *invalid |= !known || e.attributes.iter().any(|a| a.name.namespace.is_some());
                    *step += 1;
                }
                if filter_path.starts_with(&["filters", "filter"]) {
                    let extended = filter_path == ["filters", "filter", "extLst", "ext"]
                        && e.name.namespace.as_deref() == Some(X15)
                        && e.name.local == "pivotFilter"
                        && e.attributes.iter().all(|a| a.name.local == "useWholeDay");
                    if extended {
                        reading.whole_days = matches!(e.attribute("useWholeDay"), Some("1" | "true"));
                    }
                    let known = extended || e.name.namespace.as_deref() == Some(M)
                        && matches!(
                            (filter_path.as_slice(), e.name.local.as_str()),
                            (["filters", "filter"], "autoFilter" | "extLst")
                                | (["filters", "filter", "extLst"], "ext")
                                | (["filters", "filter", "autoFilter"], "filterColumn")
                                | (
                                    ["filters", "filter", "autoFilter", "filterColumn"],
                                    "top10" | "customFilters" | "filters" | "dynamicFilter"
                                )
                                | (
                                    ["filters", "filter", "autoFilter", "filterColumn", "filters"],
                                    "filter"
                                )
                                | (
                                    [
                                        "filters",
                                        "filter",
                                        "autoFilter",
                                        "filterColumn",
                                        "customFilters"
                                    ],
                                    "customFilter"
                                )
                        );
                    if !known {
                        if let Some(invalid) = invalid_filters.last_mut() {
                            *invalid = true;
                        }
                    }
                }
                if e.name.namespace.as_deref() == Some(X14)
                    && e.name.local == "pivotField"
                    && path.iter().map(String::as_str).collect::<Vec<_>>()
                        == ["pivotFields", "pivotField", "extLst", "ext"]
                {
                    // x14:pivotField carries Repeat All Item Labels as fillDownLabels.
                    let known = e
                        .attributes
                        .iter()
                        .all(|a| a.name.local == "fillDownLabels");
                    match (known, e.attribute("fillDownLabels"), fields.last_mut()) {
                        (true, Some(v), Some(field)) => {
                            field.attributes.insert("fillDownLabels".into(), v.into());
                        }
                        (true, None, Some(_)) => {}
                        _ => unsupported.push("extLst".into()),
                    }
                }
                if e.name.namespace.as_deref() == Some(M) {
                    match (
                        path.iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .as_slice(),
                        e.name.local.as_str(),
                    ) {
                        ([], "location") => {
                            location_attrs = attrs(&e);
                            if location.is_some() {
                                return Err(events.invalid("Duplicate pivot locations"));
                            }
                            location = Some({
                                let (r, c, rr, cc) =
                                    super::address::area(required(&e, "ref", &events)?)
                                        .ok_or_else(|| {
                                            events.invalid("The pivot location is invalid")
                                        })?;
                                let a = CellKey::new(sheet, r, c).map_err(|_| {
                                    events.invalid("The pivot location is outside the worksheet")
                                })?;
                                let b = CellKey::new(sheet, rr, cc).map_err(|_| {
                                    events.invalid("The pivot location is outside the worksheet")
                                })?;
                                GridArea::new(a, b)
                                    .map_err(|_| events.invalid("The pivot location is invalid"))?
                            });
                        }
                        (["pivotFields"], "pivotField") => fields.push(PivotField {
                            attributes: attrs(&e),
                            items: Vec::new(),
                            sort_measure: None,
                            sort_at: Vec::new(),
                            date_texts: Default::default(),
                        }),
                        (["pivotFields", "pivotField", "items"], "item") => {
                            if e.attribute("f")
                                .is_some_and(|value| !matches!(value, "0" | "1" | "false" | "true"))
                            {
                                unsupported.push("invalid calculated-item flag".into());
                            }
                            if e.attribute("m")
                                .is_some_and(|value| !matches!(value, "0" | "1" | "false" | "true"))
                            {
                                unsupported.push("invalid missing-item flag".into());
                            }
                            if let Some(field) = fields.last_mut() {
                                field.items.push(PivotFieldItem {
                                    index: optional_integer(&e, "x", &events)?,
                                    kind: e.attribute("t").unwrap_or("data").into(),
                                    hidden: matches!(e.attribute("h"), Some("1" | "true")),
                                    missing: matches!(e.attribute("m"), Some("1" | "true")),
                                    calculated: matches!(e.attribute("f"), Some("1" | "true")),
                                    collapsed: matches!(e.attribute("sd"), Some("0" | "false")),
                                    caption: e.attribute("n").map(|text| decoded(text, &events)).transpose()?,
                                });
                            }
                        }
                        (["rowItems"], "i") => row_items.push(PivotAxisItem {
                            kind: e.attribute("t").unwrap_or("data").into(),
                            repeat: optional_integer(&e, "r", &events)?.unwrap_or(0),
                            data_index: optional_integer(&e, "i", &events)?.unwrap_or(0),
                            indexes: Vec::new(),
                        }),
                        (["colItems"], "i") => col_items.push(PivotAxisItem {
                            kind: e.attribute("t").unwrap_or("data").into(),
                            repeat: optional_integer(&e, "r", &events)?.unwrap_or(0),
                            data_index: optional_integer(&e, "i", &events)?.unwrap_or(0),
                            indexes: Vec::new(),
                        }),
                        (["colItems", "i"], "x") => {
                            if let Some(item) = col_items.last_mut() {
                                item.indexes
                                    .push(optional_integer(&e, "v", &events)?.unwrap_or(0));
                            }
                        }
                        (["rowItems", "i"], "x") => {
                            if let Some(item) = row_items.last_mut() {
                                item.indexes
                                    .push(optional_integer(&e, "v", &events)?.unwrap_or(0));
                            }
                        }
                        ([], "pivotTableStyleInfo") => {
                            style = Some(PivotStyle {
                                attributes: attrs(&e),
                            })
                        }
                        (["formats"], "format") => formats.push(PivotFormat {
                            attributes: attrs(&e),
                            area: None,
                        }),
                        (["formats", "format"], "pivotArea") => {
                            if let Some(format) = formats.last_mut() {
                                format.area = Some(PivotFormatArea {
                                    attributes: attrs(&e),
                                    references: Vec::new(),
                                });
                            }
                        }
                        (["formats", "format", "pivotArea", "references"], "reference") => {
                            if let Some(area) =
                                formats.last_mut().and_then(|format| format.area.as_mut())
                            {
                                area.references.push(PivotFormatReference {
                                    attributes: attrs(&e),
                                    items: Vec::new(),
                                });
                            }
                        }
                        (["formats", "format", "pivotArea", "references", "reference"], "x") => {
                            if let Some(reference) = formats
                                .last_mut()
                                .and_then(|format| format.area.as_mut())
                                .and_then(|area| area.references.last_mut())
                            {
                                reference
                                    .items
                                    .push(optional_integer(&e, "v", &events)?.unwrap_or(0));
                            }
                        }
                        (
                            [],
                            "conditionalFormats" | "rowHierarchies" | "colHierarchies"
                            | "calculatedMembers",
                        )
                        | (["pivotFields", "pivotField"], "memberProperties") => {
                            unsupported.push(e.name.local.to_string())
                        }
                        (["pivotFields", "pivotField"], "autoSortScope") => {
                            if sort_scope.is_some()
                                || !e.attributes.is_empty()
                                || fields
                                    .last()
                                    .is_none_or(|field| field.sort_measure.is_some())
                            {
                                unsupported.push("unsupported value sort".into());
                            }
                            sort_scope = Some(SortScope::default());
                        }
                        (["pivotFields", "pivotField"], "extLst") => {}
                        (["pivotFields", "pivotField", "extLst"], "ext") => {
                            if e.attribute("uri") != Some(FILL_DOWN_URI) {
                                unsupported.push("extLst".into());
                            }
                        }
                        (["rowFields"], "field") => row_fields.push(integer(&e, "x", &events)?),
                        (["colFields"], "field") => column_fields.push(integer(&e, "x", &events)?),
                        (["pageFields"], "pageField") => {
                            if e.attribute("hier").is_some_and(|h| h != "-1") {
                                unsupported.push("hierarchical page field".into());
                            }
                            page_fields.push(PivotPageField {
                                field: integer(&e, "fld", &events)?,
                                selected_item: optional_integer(&e, "item", &events)?,
                            })
                        }
                        (["filters"], "filter") => {
                            invalid_filters.push(
                                e.attributes.iter().any(|a| {
                                    !matches!(
                                        a.name.local.as_str(),
                                        "fld" | "type" | "evalOrder" | "id" | "iMeasureFld"
                                            | "stringValue1" | "stringValue2"
                                    )
                                }) || e.attribute("evalOrder").is_some_and(|v| v != "-1"),
                            );
                            let text = |name| e.attribute(name).map(|text| decoded(text, &events)).transpose();
                            reading = SavedFilter {
                                kind: e.attribute("type").unwrap_or("").into(),
                                texts: (text("stringValue1")?, text("stringValue2")?),
                                ..SavedFilter::default()
                            };
                            filters.push(PivotFilter {
                                field: integer(&e, "fld", &events)?,
                                measure: optional_integer(&e, "iMeasureFld", &events)?,
                                id: optional_integer(&e, "id", &events)?.unwrap_or_default(),
                                kind: PivotFilterKind::Unsupported,
                            });
                        }
                        (["filters"], _) => {
                            unsupported.push("unsupported pivot filter element".into())
                        }
                        (["filters", "filter"], "autoFilter") => {
                            reading.auto_filters += 1;
                            reading.odd |= e.attributes.iter().any(|a| a.name.local != "ref");
                        }
                        (["filters", "filter", "autoFilter"], "filterColumn") => {
                            reading.columns += 1;
                            reading.odd |= e.attribute("colId") != Some("0")
                                || e.attributes.iter().any(|a| a.name.local != "colId");
                        }
                        (["filters", "filter", "autoFilter", "filterColumn"], "customFilters") => {
                            reading.both = matches!(e.attribute("and"), Some("1" | "true"));
                            reading.odd |= e.attributes.iter().any(|a| a.name.local != "and");
                        }
                        (["filters", "filter", "autoFilter", "filterColumn"], "filters") => {
                            reading.odd |= !e.attributes.is_empty();
                        }
                        (["filters", "filter", "autoFilter", "filterColumn"], "dynamicFilter") => {
                            let day = |name| e.attribute(name).map(|day| day.parse::<i64>()).transpose();
                            let days = (day("val"), day("maxVal"));
                            reading.odd |= reading.period.is_some()
                                || days.0.is_err() || days.1.is_err()
                                || e.attributes.iter().any(|a| {
                                    !matches!(a.name.local.as_str(), "type" | "val" | "maxVal")
                                });
                            reading.period = Some((
                                e.attribute("type").unwrap_or("").into(),
                                days.0.unwrap_or(None),
                                days.1.unwrap_or(None),
                            ));
                        }
                        (["filters", "filter", "autoFilter", "filterColumn"], "top10") => {
                            let on = |name, default| e.attribute(name).map_or(default, |v| matches!(v, "1" | "true"));
                            reading.odd |= reading.top.is_some()
                                || e.attributes.iter().any(|a| {
                                    !matches!(a.name.local.as_str(), "val" | "filterVal" | "top" | "percent")
                                });
                            reading.top = Some((
                                e.attribute("val").unwrap_or("").into(),
                                on("top", true),
                                on("percent", false),
                            ));
                        }
                        (
                            ["filters", "filter", "autoFilter", "filterColumn", "customFilters"],
                            "customFilter",
                        ) => {
                            reading.odd |= e.attributes.iter()
                                .any(|a| !matches!(a.name.local.as_str(), "operator" | "val"));
                            reading.criteria.push((
                                e.attribute("operator").unwrap_or("equal").into(),
                                e.attribute("val").unwrap_or("").into(),
                            ));
                        }
                        (
                            ["filters", "filter", "autoFilter", "filterColumn", "filters"],
                            "filter",
                        ) => {
                            reading.odd |= e.attributes.iter().any(|a| a.name.local != "val");
                        }
                        (["dataFields", "dataField"], "extLst") => {
                            if data_extension.is_some()
                                || !e.attributes.is_empty()
                                || data_fields.last().is_none_or(|field: &PivotDataField| {
                                    field.extended_show.is_some()
                                        || field
                                            .attributes
                                            .get("showDataAs")
                                            .is_some_and(|v| v != "normal")
                                })
                            {
                                unsupported.push("data field extension".into());
                            }
                            data_extension = Some((0, false, None));
                        }
                        (["dataFields"], "dataField") => data_fields.push(PivotDataField {
                            name: e
                                .attribute("name")
                                .map(|s| decoded(s, &events))
                                .transpose()?,
                            field: integer(&e, "fld", &events)?,
                            subtotal: e.attribute("subtotal").unwrap_or("sum").into(),
                            attributes: attrs(&e),
                            extended_show: None,
                        }),
                        _ => {}
                    }
                }
                path.push(if e.name.namespace.as_deref() == Some(M) {
                    e.name.local.to_string()
                } else {
                    "#other-namespace".into()
                });
            }
            XmlEvent::End(_) => {
                if path.iter().map(String::as_str).collect::<Vec<_>>()
                    == ["dataFields", "dataField", "extLst"]
                {
                    match (data_extension.take(), data_fields.last_mut()) {
                        (Some((2, false, Some(show))), Some(field)) => {
                            field.extended_show = Some(show)
                        }
                        _ => unsupported.push("data field extension".into()),
                    }
                }
                if path.iter().map(String::as_str).collect::<Vec<_>>()
                    == ["pivotFields", "pivotField", "autoSortScope"]
                {
                    match (sort_scope.take(), fields.last_mut()) {
                        (Some(scope), Some(field)) if scope.complete() => {
                            field.sort_measure = Some(scope.references[0].1);
                            field.sort_at = scope.references[1..].to_vec();
                        }
                        _ => unsupported.push("unsupported value sort".into()),
                    }
                }
                if path.iter().map(String::as_str).eq(["filters", "filter"])
                    && let Some(filter) = filters.last_mut()
                {
                    filter.kind = std::mem::take(&mut reading).read(filter.measure.is_some());
                }
                if path.pop().is_none() {
                    break;
                }
            }
            XmlEvent::Text(_) => {}
        }
    }
    if invalid_filters.iter().any(|invalid| *invalid)
        || filters
            .iter()
            .any(|f| matches!(f.kind, PivotFilterKind::Unsupported))
    {
        unsupported.push("unsupported pivot filter".into());
    }
    // A value sort names an item by its place in the field's list, which a refresh may change.
    for at in 0..fields.len() {
        let places = std::mem::take(&mut fields[at].sort_at);
        let found: Option<Vec<_>> = places.into_iter().map(|(field, place)| {
            let item = fields.get(field as usize)?.items.get(place as usize)?;
            Some((field, item.index.filter(|_| item.kind == "data")?))
        }).collect();
        match found {
            Some(found) => fields[at].sort_at = found,
            None => unsupported.push("unsupported value sort".into()),
        }
    }
    let area = location.ok_or_else(|| events.invalid("The pivot has no saved location"))?;
    // A pivot with fields whose location is one cell is the file Excel writes for a pivot that took its top-left
    // cell for lack of room (m7-names col-*): its output cell holds an error.
    // With report filters alone it is one cell too, but an empty one, and it states the size of their block (dc-2y7n7).
    let filters_alone = row_fields.is_empty() && column_fields.is_empty() && data_fields.is_empty()
        && !page_fields.is_empty() && location_attrs.contains_key("rowPageCount");
    let collapsed = area.cell_count() == 1 && !filters_alone;
    Ok(PivotTable {
        name,
        part: part.into(),
        cache_id,
        area,
        collapsed,
        row_fields,
        column_fields,
        page_fields,
        filters,
        data_fields,
        attributes: attrs(&root),
        location: location_attrs,
        fields,
        row_items,
        col_items,
        style,
        formats,
        unsupported,
    })
}

/// The `autoSortScope` of a field as it is read: a value field, then the items of the other axis whose totals it takes
/// (Excel 16.0.20625, dc-2y7n7).
#[derive(Default)]
struct SortScope {
    areas: usize,
    /// How many references the file announces.
    count: Option<usize>,
    /// The field and the item of each reference, the value field first.
    references: Vec<(u32, u32)>,
    /// The field of a reference whose item has not come yet.
    waiting: Option<u32>,
    /// It holds something else that is not understood.
    odd: bool,
}

impl SortScope {
    /// The number that stands for the value fields in a reference.
    const VALUES: u32 = 4_294_967_294;

    fn read(&mut self, path: &[&str], e: &XmlElement) {
        let known = match (path.get(3..), e.name.local.as_str()) {
            (Some([]), "pivotArea") => {
                self.areas += 1;
                e.attributes.len() == 3
                    && e.attribute("dataOnly") == Some("0")
                    && e.attribute("outline") == Some("0")
                    && e.attribute("fieldPosition") == Some("0")
            }
            (Some(["pivotArea"]), "references") => {
                let first = self.count.is_none();
                self.count = e.attribute("count").and_then(|count| count.parse().ok());
                first && e.attributes.len() == 1 && self.count.is_some()
            }
            (Some(["pivotArea", "references"]), "reference") => {
                let before = self.waiting.take();
                self.waiting = e.attribute("field").and_then(|field| field.parse().ok());
                before.is_none()
                    && self.waiting.is_some_and(|field| (field == Self::VALUES) == self.references.is_empty())
                    && e.attributes.len() == 3
                    && e.attribute("count") == Some("1")
                    && e.attribute("selected") == Some("0")
            }
            (Some(["pivotArea", "references", "reference"]), "x") => {
                match (self.waiting.take(), e.attribute("v").and_then(|item| item.parse().ok())) {
                    (Some(field), Some(item)) => {
                        self.references.push((field, item));
                        e.attributes.len() == 1
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        self.odd |= !known || e.name.namespace.as_deref() != Some(M) || e.attributes.iter().any(|a| a.name.namespace.is_some());
    }

    fn complete(&self) -> bool {
        !self.odd && self.areas == 1 && self.waiting.is_none() && !self.references.is_empty() && self.count == Some(self.references.len())
    }
}

/// A `filter` element of a PivotTable as it is read. What it filters by stands in its small autoFilter, and a label
/// filter's operands in `stringValue1` and `stringValue2` too (Excel 16.0.20625, dc-2y7n7).
#[derive(Default)]
struct SavedFilter {
    kind: String,
    texts: (Option<String>, Option<String>),
    auto_filters: usize,
    columns: usize,
    /// `and` of the custom filters.
    both: bool,
    /// Each custom filter's operator and value.
    criteria: Vec<(String, String)>,
    /// `val`, `top` and `percent` of the Top 10 filter.
    top: Option<(String, bool, bool)>,
    /// `type`, `val` and `maxVal` of a filter by a period of dates.
    period: Option<(String, Option<i64>, Option<i64>)>,
    /// `useWholeDay` of its extension.
    whole_days: bool,
    /// It holds something else that is not understood.
    odd: bool,
}

impl SavedFilter {
    fn read(self, has_measure: bool) -> PivotFilterKind {
        self.understood(has_measure).unwrap_or(PivotFilterKind::Unsupported)
    }

    fn understood(self, has_measure: bool) -> Option<PivotFilterKind> {
        if self.odd || self.auto_filters != 1 || self.columns != 1 {
            return None;
        }
        let number = |text: &str| text.parse::<f64>().is_ok_and(f64::is_finite);
        if let Some((period, first, end)) = self.period {
            let days = first.zip(end);
            let known = if calc_doc_model::pivot::period_months(&period).is_some() {
                first.is_none() && end.is_none()
            } else {
                calc_doc_model::pivot::period_days(&period, 46_000).is_some() && days.is_some()
            };
            return (known && period == self.kind && !has_measure && self.criteria.is_empty() && self.top.is_none())
                .then_some(PivotFilterKind::Period { period, days });
        }
        if let Some(by) = [("count", PivotTop::Items), ("percent", PivotTop::Percent), ("sum", PivotTop::Sum)]
            .iter().find(|(name, _)| *name == self.kind).map(|(_, by)| *by)
        {
            let (amount, top, percent) = self.top?;
            return (has_measure && self.criteria.is_empty() && number(&amount) && percent == (by == PivotTop::Percent))
                .then_some(PivotFilterKind::Top { by, smallest: !top, amount });
        }
        if self.top.is_some() {
            return None;
        }
        let test = |name: &str| PivotTest::NAMES.iter().find(|(_, known)| *known == name).map(|(test, _)| *test);
        if let Some(name) = self.kind.strip_prefix("caption") {
            let test = test(name)?;
            let (operand, upper) = (self.texts.0?, self.texts.1);
            return (!has_measure && test.is_range() == upper.is_some())
                .then_some(PivotFilterKind::Label(PivotCondition { test, operand, upper, whole_days: false }));
        }
        let dated = self.kind.strip_prefix("date");
        let test = match dated {
            Some(name) => PivotTest::DATE_NAMES.iter().find(|(_, known)| *known == name)?.0,
            None => test(self.kind.strip_prefix("value")?)?,
        };
        let criteria: Vec<_> = self.criteria.iter().map(|(operator, value)| (operator.as_str(), value.as_str())).collect();
        let (operand, upper) = match (test, self.both, criteria.as_slice()) {
            (PivotTest::Equal, false, [("equal", value)])
            | (PivotTest::NotEqual, false, [("notEqual", value)])
            | (PivotTest::Greater, false, [("greaterThan", value)])
            | (PivotTest::GreaterOrEqual, false, [("greaterThanOrEqual", value)])
            | (PivotTest::Less, false, [("lessThan", value)])
            | (PivotTest::LessOrEqual, false, [("lessThanOrEqual", value)]) => (*value, None),
            (PivotTest::Between, true, [("greaterThanOrEqual", low), ("lessThanOrEqual", high)])
            | (PivotTest::NotBetween, false, [("lessThan", low), ("greaterThan", high)]) => (*low, Some(*high)),
            _ => return None,
        };
        (has_measure == dated.is_none() && number(operand) && upper.is_none_or(number)).then(|| {
            let condition = PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned), whole_days: self.whole_days };
            if dated.is_some() { PivotFilterKind::Date(condition) } else { PivotFilterKind::Value(condition) }
        })
    }
}

fn item(e: &XmlElement, events: &Events<'_>) -> Result<PivotItem, LoadError> {
    Ok(match e.name.local.as_str() {
        "m" => PivotItem::Missing,
        "n" => PivotItem::Number(required(e, "v", events)?.into()),
        "s" => PivotItem::Text(decoded(required(e, "v", events)?, events)?),
        "d" => PivotItem::Date(required(e, "v", events)?.into()),
        "e" => PivotItem::Error(required(e, "v", events)?.into()),
        "x" => PivotItem::Index(integer(e, "v", events)?),
        "b" => PivotItem::Boolean(match required(e, "v", events)? {
            "1" | "true" => true,
            "0" | "false" => false,
            _ => return Err(events.invalid("A pivot Boolean is invalid")),
        }),
        _ => PivotItem::Other {
            namespace: e.name.namespace.as_deref().map(str::to_owned),
            element: e.name.local.to_string(),
            attributes: attrs(e),
        },
    })
}
/// Decoded entries from a pivot cache records part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotRecords {
    /// Record count declared by the part, when present.
    pub declared_count: Option<u64>,
    /// Decoded records in source order, with their fields in cache order.
    pub records: Vec<Vec<PivotItem>>,
    /// Whether record decoding stopped at the configured limit.
    pub truncated: bool,
}
/// Bounded inspection of records; opening a workbook never expands the records part.
pub(crate) fn read_records(
    package: &Package,
    cache: &PivotCache,
    max_records: usize,
) -> Result<PivotRecords, PivotIssue> {
    let part = cache
        .records_part
        .as_deref()
        .ok_or_else(|| issue(&cache.part, "This cache has no saved records part"))?;
    let read = (|| -> Result<PivotRecords, LoadError> {
        let xml = read_xml(package, part)?;
        let mut events = Events::new(&xml);
        let root = events.root(
            M,
            "pivotCacheRecords",
            "The records part has no pivotCacheRecords root",
        )?;
        let mut result = PivotRecords {
            declared_count: optional_integer(&root, "count", &events)?,
            records: Vec::new(),
            truncated: false,
        };
        let mut items = 0usize;
        loop {
            match events.next()? {
                Some(XmlEvent::Start(e)) if e.name.is(M, "r") => {
                    if result.records.len() >= max_records.min(100_000) {
                        result.truncated = true;
                        return Ok(result);
                    }
                    let mut row = Vec::new();
                    loop {
                        match events.next()? {
                            Some(XmlEvent::Start(e)) => {
                                if items >= 1_000_000 {
                                    return Err(events.invalid("Pivot records exceed the 1,000,000-item reading budget (dc-8wp)"));
                                }
                                items += 1;
                                row.push(if e.name.namespace.as_deref() == Some(M) {
                                    item(&e, &events)?
                                } else {
                                    PivotItem::Other {
                                        namespace: e.name.namespace.as_deref().map(str::to_owned),
                                        element: e.name.local.to_string(),
                                        attributes: attrs(&e),
                                    }
                                });
                                events.skip()?;
                            }
                            Some(XmlEvent::End(_)) => break,
                            Some(XmlEvent::Text(_)) => {}
                            None => return Err(events.invalid("The records end inside a row")),
                        }
                    }
                    result.records.push(row);
                }
                Some(XmlEvent::Start(_)) => events.skip()?,
                Some(XmlEvent::End(_)) => break,
                Some(XmlEvent::Text(_)) => {}
                None => return Err(events.invalid("The records end before their close")),
            }
        }
        Ok(result)
    })();
    read.map_err(|e| issue(part, e))
}
