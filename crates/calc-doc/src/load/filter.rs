//! Read the supported filter forms; unknown source is retained and makes editing unavailable.
use super::conditional::X14_NAMESPACE;
use super::{Events, LoadError, MAIN_NAMESPACE, address};
use crate::xml::{XmlElement, XmlEvent};
use calc_doc_model::value::{CellKey, GridArea, SheetId};
use calc_doc_model::{AutoFilter, FilterCriteria, FilterOperator, FilterPredicate, SortedKey, SortedLook};
use std::collections::BTreeSet;
pub(crate) const VISIBILITY: &str = "urn:dnacalc:autofilter-visibility:v1";
/// The markup-compatibility namespace.
pub(crate) const COMPATIBILITY: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
fn known(e: &XmlElement, names: &[&str]) -> bool {
    e.attributes
        .iter()
        .all(|a| a.name.namespace.is_none() && names.contains(&a.name.local.as_ref()))
}
fn boolean(e: &XmlElement, name: &str, default: bool, unsupported: &mut bool) -> bool {
    match e.attribute(name) {
        None => default,
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => {
            *unsupported = true;
            default
        }
    }
}
fn rows(s: Option<&str>) -> Option<BTreeSet<u32>> {
    s?.split_whitespace().map(|s| s.parse().ok()).collect()
}

fn value(text: &str, unsupported: &mut bool) -> String {
    let units = super::strings::decode(text);
    match String::from_utf16(&units) {
        Ok(s) => s,
        Err(_) => {
            *unsupported = true;
            String::from_utf16_lossy(&units)
        }
    }
}
fn leaf(events: &mut Events<'_>, unsupported: &mut bool) -> Result<(), LoadError> {
    loop {
        match events.next()? {
            Some(XmlEvent::End(_)) => return Ok(()),
            Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
            Some(XmlEvent::Start(_)) => {
                *unsupported = true;
                events.skip()?;
            }
            Some(XmlEvent::Text(_)) => *unsupported = true,
            _ => return Err(events.invalid("the filter leaf ends unexpectedly")),
        }
    }
}
fn content(events: &mut Events<'_>) -> Result<Option<XmlEvent>, LoadError> {
    loop {
        match events.next()? {
            Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
            event => return Ok(event),
        }
    }
}

/// The filter by an icon of a set that Excel 2010 added: `x14:iconFilter` as the only content of the `mc:Choice`
/// ([MS-XLSX] 2.2.4.5). The `mc:Fallback` is for older readers. Any other content gives `None`.
fn extension_icon(events: &mut Events<'_>) -> Result<Option<FilterCriteria>, LoadError> {
    let mut found = None;
    let mut unread = false;
    loop {
        match content(events)? {
            Some(XmlEvent::Start(e)) if e.name.is(COMPATIBILITY, "Choice") => loop {
                match content(events)? {
                    Some(XmlEvent::Start(e)) if e.name.is(X14_NAMESPACE, "iconFilter") => {
                        let index = e.attribute("iconId").and_then(|v| v.parse::<u32>().ok());
                        unread |= !known(&e, &["iconSet", "iconId"]) || found.is_some();
                        match (e.attribute("iconSet"), index) {
                            (Some(set), Some(index @ 0..5)) if set != "NoIcons" => {
                                found = Some(FilterCriteria::Icon {
                                    set: set.to_owned(),
                                    index: Some(index),
                                });
                            }
                            _ => unread = true,
                        }
                        leaf(events, &mut unread)?;
                    }
                    Some(XmlEvent::Start(_)) => {
                        unread = true;
                        events.skip()?;
                    }
                    Some(XmlEvent::End(_)) => break,
                    Some(XmlEvent::Text(_)) => unread = true,
                    None => return Err(events.invalid("the filter choice ends unexpectedly")),
                }
            },
            Some(XmlEvent::Start(e)) => {
                unread |= !e.name.is(COMPATIBILITY, "Fallback");
                events.skip()?;
            }
            Some(XmlEvent::End(_)) => break,
            Some(XmlEvent::Text(_)) => unread = true,
            None => return Err(events.invalid("the filter alternatives end unexpectedly")),
        }
    }
    Ok(found.filter(|_| !unread))
}

/// The keys of a `sortState`, each with its column of the worksheet; nothing where it sorts across
/// columns or in a way that isn't known.
pub(super) fn sort_state(events: &mut Events<'_>, root: &XmlElement) -> Result<Option<Vec<SortedKey>>, LoadError> {
    let off = |e: &XmlElement, name| matches!(e.attribute(name), None | Some("0" | "false"));
    let mut keys = Some(Vec::new());
    let case_sensitive = !off(root, "caseSensitive");
    if !off(root, "columnSort") {
        keys = None;
    }
    loop {
        match events.next()? {
            Some(XmlEvent::Start(e)) => {
                let column = e.attribute("ref").and_then(address::area).filter(|(_, first, _, last)| first == last);
                let number = |name| e.attribute(name).map(|value| value.parse::<u32>().ok());
                let look = match (e.attribute("sortBy"), number("dxfId"), e.attribute("iconSet"), number("iconId")) {
                    (None | Some("value"), None, None, None) => Some(None),
                    (Some(by @ ("cellColor" | "fontColor")), Some(Some(dxf_id)), None, None) => {
                        Some(Some(SortedLook::Color { dxf_id, cell_color: by == "cellColor" }))
                    }
                    (Some("icon"), None, Some(set), index @ (None | Some(Some(0..5)))) => {
                        Some(Some(SortedLook::Icon { set: set.to_owned(), index: index.flatten() }))
                    }
                    _ => None,
                }.filter(|_| e.name.is(MAIN_NAMESPACE, "sortCondition"));
                match (&mut keys, column, look) {
                    (Some(keys), Some((_, column, _, _)), Some(look)) => keys.push(SortedKey {
                        case_sensitive,
                        look,
                        list: e.attribute("customList").map_or_else(Vec::new, |list| list.split(',').map(|item| String::from_utf16_lossy(&super::strings::decode(item.trim()))).collect()),
                        ..SortedKey::values(column, !off(&e, "descending"))
                    }),
                    _ => keys = None,
                }
                events.skip()?;
            }
            Some(XmlEvent::End(_)) => return Ok(keys),
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("the sort order ends unexpectedly")),
        }
    }
}

pub(crate) fn read(
    events: &mut Events<'_>,
    root: &XmlElement,
    sheet: SheetId,
) -> Result<(Option<AutoFilter>, Option<BTreeSet<u32>>), LoadError> {
    // Some programs write the range with `$`.
    let Some((r, c, b, d)) = root.attribute("ref").and_then(|text| address::area(&text.replace('$', ""))) else {
        return Err(events.invalid("the AutoFilter range is invalid"));
    };
    let area = GridArea::new(
        CellKey::new(sheet, r, c).unwrap(),
        CellKey::new(sheet, b, d).unwrap(),
    )
    .unwrap();
    let mut filter = AutoFilter::new(area);
    filter.unsupported = !root.attributes.iter().all(|a| {
        (a.name.namespace.is_none() && a.name.local.as_str() == "ref")
            || a.name.is(
                "http://schemas.microsoft.com/office/spreadsheetml/2014/revision",
                "uid",
            )
    });
    let mut manual = None;
    let mut seen_columns = BTreeSet::new();
    loop {
        match events.next()? {
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "filterColumn") => {
                let col = e
                    .attribute("colId")
                    .and_then(|s| s.parse::<u32>().ok())
                    .and_then(|n| c.checked_add(n))
                    .filter(|n| *n <= d);
                filter.unsupported |= !known(&e, &["colId", "hiddenButton", "showButton"]);
                let hidden = boolean(&e, "hiddenButton", false, &mut filter.unsupported);
                let shown = boolean(&e, "showButton", true, &mut filter.unsupported);
                if let Some(col) = col {
                    if hidden {
                        filter.hidden_buttons.insert(col);
                    }
                    if !shown {
                        filter.merged_buttons.insert(col);
                    }
                    filter.unsupported |= !seen_columns.insert(col);
                }
                let mut criteria = None;
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "filters") => {
                            filter.unsupported |= !known(&e, &["blank"]);
                            let blank = boolean(&e, "blank", false, &mut filter.unsupported);
                            let mut values = Vec::new();
                            let mut groups = Vec::new();
                            loop {
                                match events.next()? {
                                    Some(XmlEvent::Start(e))
                                        if e.name.is(MAIN_NAMESPACE, "filter") =>
                                    {
                                        filter.unsupported |= !known(&e, &["val"]);
                                        if let Some(v) = e.attribute("val") {
                                            values.push(value(v, &mut filter.unsupported));
                                        } else {
                                            filter.unsupported = true;
                                        }
                                        leaf(events, &mut filter.unsupported)?;
                                    }
                                    Some(XmlEvent::Start(e))
                                        if e.name.is(MAIN_NAMESPACE, "dateGroupItem") =>
                                    {
                                        let fields =
                                            ["year", "month", "day", "hour", "minute", "second"];
                                        let grouping =
                                            ["year", "month", "day", "hour", "minute", "second"]
                                                .iter()
                                                .position(|n| {
                                                    Some(*n) == e.attribute("dateTimeGrouping")
                                                });
                                        filter.unsupported |= !known(
                                            &e,
                                            &[
                                                "dateTimeGrouping",
                                                "year",
                                                "month",
                                                "day",
                                                "hour",
                                                "minute",
                                                "second",
                                            ],
                                        );
                                        if let Some(last) = grouping {
                                            let group = fields[..=last]
                                                .iter()
                                                .map(|f| {
                                                    e.attribute(f)
                                                        .and_then(|s| s.parse::<u16>().ok())
                                                })
                                                .collect::<Option<Vec<_>>>();
                                            if let Some(group) = group {
                                                groups.push(group);
                                            } else {
                                                filter.unsupported = true;
                                            }
                                            filter.unsupported |= fields[last + 1..]
                                                .iter()
                                                .any(|f| e.attribute(f).is_some());
                                        } else {
                                            filter.unsupported = true;
                                        }
                                        leaf(events, &mut filter.unsupported)?;
                                    }
                                    Some(XmlEvent::Start(_)) => {
                                        filter.unsupported = true;
                                        events.skip()?;
                                    }
                                    Some(XmlEvent::End(_)) => break,
                                    Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
                                    _ => {
                                        return Err(
                                            events.invalid("the filter values end unexpectedly")
                                        );
                                    }
                                }
                            }
                            if criteria
                                .replace(if groups.is_empty() {
                                    FilterCriteria::Values { values, blank }
                                } else {
                                    FilterCriteria::Dates {
                                        groups,
                                        values,
                                        blank,
                                    }
                                })
                                .is_some()
                            {
                                filter.unsupported = true;
                            }
                        }
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "colorFilter") => {
                            filter.unsupported |= !known(&e, &["dxfId", "cellColor"]);
                            let cell_color = match e.attribute("cellColor") {
                                None | Some("1" | "true") => Some(true),
                                Some("0" | "false") => Some(false),
                                _ => None,
                            };
                            if let (Some(dxf_id), Some(cell_color)) = (
                                e.attribute("dxfId").and_then(|v| v.parse::<u32>().ok()),
                                cell_color,
                            ) {
                                filter.unsupported |= criteria
                                    .replace(FilterCriteria::Color { dxf_id, cell_color })
                                    .is_some();
                            } else {
                                filter.unsupported = true;
                            }
                            leaf(events, &mut filter.unsupported)?;
                        }
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "iconFilter") => {
                            filter.unsupported |= !known(&e, &["iconSet", "iconId"]);
                            let index = e.attribute("iconId").map(|v| v.parse::<u32>());
                            if let (Some(set), None | Some(Ok(0..5))) =
                                (e.attribute("iconSet"), &index)
                            {
                                filter.unsupported |= criteria
                                    .replace(FilterCriteria::Icon {
                                        set: set.to_owned(),
                                        index: index.and_then(Result::ok),
                                    })
                                    .is_some();
                            } else {
                                filter.unsupported = true;
                            }
                            leaf(events, &mut filter.unsupported)?;
                        }
                        Some(XmlEvent::Start(e)) if e.name.is(COMPATIBILITY, "AlternateContent") => {
                            match extension_icon(events)? {
                                Some(icon) => {
                                    filter.unsupported |= criteria.replace(icon).is_some();
                                }
                                None => filter.unsupported = true,
                            }
                        }
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "top10") => {
                            filter.unsupported |=
                                !known(&e, &["top", "percent", "val", "filterVal"]);
                            let boolean = |name, default| match e.attribute(name) {
                                None => Some(default),
                                Some("1" | "true") => Some(true),
                                Some("0" | "false") => Some(false),
                                _ => None,
                            };
                            if let (Some(top), Some(percent), Some(value)) = (
                                boolean("top", true),
                                boolean("percent", false),
                                e.attribute("val"),
                            ) {
                                filter.unsupported |= criteria
                                    .replace(FilterCriteria::Top {
                                        top,
                                        percent,
                                        value: value.to_owned(),
                                    })
                                    .is_some();
                            } else {
                                filter.unsupported = true;
                            }
                            filter.unsupported |= e
                                .attribute("filterVal")
                                .is_some_and(|v| !v.parse::<f64>().is_ok_and(f64::is_finite));
                            leaf(events, &mut filter.unsupported)?;
                        }
                        Some(XmlEvent::Start(e))
                            if e.name.is(MAIN_NAMESPACE, "dynamicFilter") =>
                        {
                            // Only the clock-free types are modelled; date periods stay unread.
                            filter.unsupported |= !known(&e, &["type", "val", "maxVal"]);
                            let val = e.attribute("val").map(str::to_owned);
                            let max_val = e.attribute("maxVal").map(str::to_owned);
                            let kind = e.attribute("type").unwrap_or_default();
                            let parsed = match kind {
                                "aboveAverage" | "belowAverage" => Some(FilterCriteria::Average {
                                    above: kind == "aboveAverage",
                                    val: val.clone(),
                                }),
                                _ if calc_doc_model::CALENDAR_PERIODS.contains(&kind) => {
                                    Some(FilterCriteria::Calendar {
                                        period: kind.to_owned(),
                                        val: val.clone(),
                                        max_val: max_val.clone(),
                                    })
                                }
                                _ => None,
                            };
                            // The average types state no `maxVal`.
                            filter.unsupported |= matches!(kind, "aboveAverage" | "belowAverage")
                                && max_val.is_some();
                            if let Some(parsed) = parsed {
                                filter.unsupported |= criteria.replace(parsed).is_some();
                            } else {
                                filter.unsupported = true;
                            }
                            leaf(events, &mut filter.unsupported)?;
                        }
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "customFilters") => {
                            filter.unsupported |= !known(&e, &["and"]);
                            let and = boolean(&e, "and", false, &mut filter.unsupported);
                            let mut predicates = Vec::new();
                            loop {
                                match events.next()? {
                                    Some(XmlEvent::Start(e))
                                        if e.name.is(MAIN_NAMESPACE, "customFilter") =>
                                    {
                                        filter.unsupported |= !known(&e, &["operator", "val"]);
                                        match (
                                            FilterOperator::from_xml(
                                                e.attribute("operator").unwrap_or("equal"),
                                            ),
                                            e.attribute("val"),
                                        ) {
                                            (Some(operator), Some(value)) => {
                                                predicates.push(FilterPredicate {
                                                    operator,
                                                    value: self::value(
                                                        value,
                                                        &mut filter.unsupported,
                                                    ),
                                                })
                                            }
                                            _ => filter.unsupported = true,
                                        }
                                        leaf(events, &mut filter.unsupported)?;
                                    }
                                    Some(XmlEvent::Start(_)) => {
                                        filter.unsupported = true;
                                        events.skip()?;
                                    }
                                    Some(XmlEvent::End(_)) => break,
                                    Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
                                    _ => {
                                        return Err(
                                            events.invalid("the custom filters end unexpectedly")
                                        );
                                    }
                                }
                            }
                            if criteria
                                .replace(FilterCriteria::Custom { and, predicates })
                                .is_some()
                            {
                                filter.unsupported = true;
                            }
                        }
                        Some(XmlEvent::Start(_)) => {
                            filter.unsupported = true;
                            events.skip()?;
                        }
                        Some(XmlEvent::End(_)) => break,
                        Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
                        _ => return Err(events.invalid("the filter column ends unexpectedly")),
                    }
                }
                if let Some(col) = col {
                    if let Some(criteria) = criteria {
                        if filter.columns.insert(col, criteria).is_some() {
                            filter.unsupported = true;
                        }
                    }
                } else {
                    filter.unsupported = true;
                }
            }
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "sortState") => {
                match sort_state(events, &e)? {
                    Some(keys) if keys.iter().all(|key| (c..=d).contains(&key.column)) => filter.sorted = keys,
                    _ => filter.unsupported = true,
                }
            }
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "extLst") => {
                filter.unsupported |= !known(&e, &[]);
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(e))
                            if e.name.is(MAIN_NAMESPACE, "ext")
                                && e.attribute("uri") == Some(VISIBILITY) =>
                        {
                            filter.unsupported |= !known(&e, &["uri"]);
                            match content(events)? {
                                Some(XmlEvent::Start(e)) if e.name.is(VISIBILITY, "visibility") => {
                                    filter.unsupported |=
                                        !known(&e, &["manual", "filtered", "taken"]) || manual.is_some();
                                    manual = rows(e.attribute("manual"));
                                    filter.unsupported |= manual.is_none();
                                    if let Some(rows) = rows(e.attribute("filtered")) {
                                        filter.filtered_rows = rows;
                                    } else {
                                        filter.unsupported = true;
                                    }
                                    match e.attribute("taken").map(str::parse::<u32>) {
                                        None => {}
                                        Some(Ok(taken)) if taken < area.row_count() => filter.taken_in = taken,
                                        Some(_) => filter.unsupported = true,
                                    }
                                    leaf(events, &mut filter.unsupported)?;
                                }
                                _ => {
                                    return Err(
                                        events.invalid("the filter visibility record is invalid")
                                    );
                                }
                            }
                            filter.unsupported |= !known(&e, &["uri"]);
                            match content(events)? {
                                Some(XmlEvent::End(_)) => {}
                                _ => return Err(events.invalid("the filter extension is invalid")),
                            }
                        }
                        Some(XmlEvent::Start(_)) => {
                            filter.unsupported = true;
                            events.skip()?;
                        }
                        Some(XmlEvent::End(_)) => break,
                        Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
                        _ => return Err(events.invalid("the filter extensions end unexpectedly")),
                    }
                }
            }
            Some(XmlEvent::Start(_)) => {
                filter.unsupported = true;
                events.skip()?;
            }
            Some(XmlEvent::End(_)) => break,
            Some(XmlEvent::Text(t)) if t.trim().is_empty() => {}
            _ => return Err(events.invalid("the AutoFilter ends unexpectedly")),
        }
    }
    filter.unsupported |= !filter.valid();
    Ok((Some(filter), manual))
}

/// Restore authored manual hiding separately from the rows a filter excludes.
pub(super) fn visibility(
    filter: &mut AutoFilter,
    manual: Option<BTreeSet<u32>>,
    hidden: &[u32],
    geometry: &super::SheetGeometry,
    peer_rows: &BTreeSet<u32>,
) -> Option<BTreeSet<u32>> {
    let physically_hidden = hidden
        .iter()
        .copied()
        .filter(|r| *r > filter.area.first().row() && *r <= filter.area.last().row())
        .collect::<BTreeSet<_>>();
    let mut layout = calc_doc_model::AxisLayouts::default();
    geometry.add_to_model(filter.area.sheet(), &mut layout);
    let outlined = layout
        .outline_groups(filter.area.sheet(), calc_doc_model::Axis::Rows)
        .into_iter()
        .filter(|g| g.collapsed)
        .flat_map(|g| g.first..=g.last)
        .filter(|r| *r > filter.area.first().row() && *r <= filter.area.last().row())
        .collect::<BTreeSet<_>>();
    let manual = manual.filter(|m| {
        m.union(&filter.filtered_rows)
            .copied()
            .chain(
                peer_rows
                    .iter()
                    .copied()
                    .filter(|r| *r > filter.area.first().row() && *r <= filter.area.last().row()),
            )
            .chain(outlined.iter().copied())
            .collect::<BTreeSet<_>>()
            == physically_hidden
            && m.iter()
                .all(|r| *r > filter.area.first().row() && *r <= filter.area.last().row())
    });
    if manual.is_none() {
        filter.filtered_rows = if filter.columns.is_empty() && !filter.unsupported {
            Default::default()
        } else {
            physically_hidden
        };
    }
    manual
}
