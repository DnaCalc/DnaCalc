//! An autoFilter and its criteria: the inverse of [`crate::xlsb::filter`].

use super::super::filter::{self as records, COMPARISONS, DATE_FIELDS, PERIODS};
use super::super::sheet::ICON_SETS;
use super::super::write::Span;
use super::sections::area;
use super::{Body, Node, Written, units};
use std::ops::Range;

/// The records the filter has, from its first to its last; none of a new filter.
pub(super) struct Held<'a> {
    pub(super) part: &'a [u8],
    pub(super) spans: &'a [Span],
    pub(super) records: Range<usize>,
}

/// Writes the filter `node`, which was `old`. `from` gives the column of the old filter that a column was. A column
/// whose criteria are the same keeps their records.
pub(super) fn write(
    out: &mut Vec<u8>,
    node: &Node,
    old: Option<&Node>,
    held: &Held<'_>,
    from: &dyn Fn(u32) -> Option<u32>,
) -> Written<()> {
    let (node, old) = (tidy(node.clone()), old.cloned().map(tidy));
    node.only(&["ref"], &["filterColumn"])?;
    let body_of = |record: usize| &held.part[held.spans[record].body..held.spans[record].end];
    let raw = |out: &mut Vec<u8>, records: Range<usize>| {
        if !records.is_empty() {
            out.extend_from_slice(&held.part[held.spans[records.start].start..held.spans[records.end - 1].end]);
        }
    };
    let mut body = Body::default();
    body.0 = place(&node)?;
    if !held.records.is_empty() {
        body.0.extend_from_slice(body_of(held.records.start).get(16..).unwrap_or_default());
    }
    out.extend(body.record(records::BEGIN));
    // The records of each column's criteria.
    let mut columns = Vec::new();
    let mut open = None;
    let mut last = held.records.start;
    for at in held.records.clone() {
        match held.spans[at].kind {
            records::BEGIN_COLUMN => open = Some(at),
            records::END_COLUMN => {
                let start = open.take().ok_or("the end of a filter's column alone")?;
                let column = body_of(start).get(..4).ok_or("a short record")?;
                columns.push((u32::from_le_bytes(column.try_into().expect("four bytes")), start..at + 1));
                last = at;
            }
            _ => {}
        }
    }
    let column_of = |node: &Node| -> Written<u32> { node.number("colId")?.ok_or_else(|| "a filter of no column".to_owned()) };
    let said = |node: &Node| {
        let mut said = node.clone();
        said.attributes.remove("colId");
        said
    };
    for criteria in &node.children {
        let column = column_of(criteria)?;
        let was = from(column);
        let same = was.is_some_and(|was| {
            old.iter().flat_map(|old| &old.children).any(|old| column_of(old) == Ok(was) && said(old) == said(criteria))
        });
        match columns.iter().find(|held| Some(held.0) == was).filter(|_| same) {
            Some((_, records)) => {
                let mut body = Body::default();
                body.u32(column).0.extend_from_slice(&body_of(records.start)[4..]);
                out.extend(body.record(records::BEGIN_COLUMN));
                raw(out, records.start + 1..records.end);
            }
            None => write_column(out, column, criteria)?,
        }
    }
    // A sort state after the columns holds for the area that was sorted.
    if held.records.is_empty() {
        out.extend(Body::default().record(records::END));
    } else if old.is_some_and(|old| old.attributes == node.attributes) {
        raw(out, last + 1..held.records.end);
    } else {
        raw(out, held.records.end - 1..held.records.end);
    }
    Ok(())
}

fn place(node: &Node) -> Written<Vec<u8>> {
    let mut body = Body::default();
    area(node.get("ref").unwrap_or_default())?.put(&mut body);
    Ok(body.0)
}

fn write_column(out: &mut Vec<u8>, column: u32, node: &Node) -> Written<()> {
    node.only(
        &["colId", "hiddenButton", "showButton"],
        &["filters", "customFilters", "top10", "dynamicFilter", "colorFilter", "iconFilter"],
    )?;
    let mut body = Body::default();
    body.u32(column).u16(u16::from(node.flag("hiddenButton", false)) | u16::from(!node.flag("showButton", true)) << 1);
    out.extend(body.record(records::BEGIN_COLUMN));
    for criterion in &node.children {
        let mut body = Body::default();
        match criterion.name.as_str() {
            "filters" => {
                criterion.only(&["blank"], &["filter", "dateGroupItem"])?;
                body.u32(u32::from(criterion.flag("blank", false))).u32(0);
                out.extend(body.record(records::BEGIN_VALUES));
                for value in &criterion.children {
                    out.extend(if value.name == "filter" {
                        value.only(&["val"], &[])?;
                        Body::default().wide(value.get("val").ok_or("a filter without its value")?).record(records::VALUE)
                    } else {
                        date(value)?
                    });
                }
                out.extend(Body::default().record(records::END_VALUES));
                continue;
            }
            "customFilters" => {
                criterion.only(&["and"], &["customFilter"])?;
                // MS-XLSB 2.4.40: 0 is AND and 1 is OR. One condition alone is written as Excel writes it, with 0.
                let or = !criterion.flag("and", false) && criterion.children.len() > 1;
                out.extend(body.u32(u32::from(or)).record(records::BEGIN_CUSTOM));
                for condition in &criterion.children {
                    out.extend(custom(condition)?);
                }
                out.extend(Body::default().record(records::END_CUSTOM));
                continue;
            }
            "top10" => {
                criterion.only(&["top", "percent", "val", "filterVal"], &[])?;
                let applied: Option<f64> = criterion.number("filterVal")?;
                body.u8(
                    u8::from(criterion.flag("top", true))
                        | u8::from(criterion.flag("percent", false)) << 1
                        | u8::from(applied.is_some()) << 2,
                );
                body.f64(criterion.number("val")?.ok_or("a top filter without its number")?).f64(applied.unwrap_or(0.0));
                out.extend(body.record(records::TOP));
            }
            "dynamicFilter" => {
                criterion.only(&["type", "val", "maxVal"], &[])?;
                let kind = match criterion.get("type").unwrap_or_default() {
                    "null" => 0,
                    "aboveAverage" => 1,
                    "belowAverage" => 2,
                    name => {
                        let place = PERIODS.iter().position(|period| *period == name);
                        8 + place.ok_or_else(|| format!("the dynamic filter {name}"))? as u32
                    }
                };
                let value: Option<f64> = criterion.number("val")?.filter(|_| (1..=0x17).contains(&kind));
                let most: Option<f64> = criterion.number("maxVal")?.filter(|_| (8..=0x17).contains(&kind));
                body.u32(kind).u8(u8::from(value.is_some())).f64(value.unwrap_or(0.0)).f64(most.unwrap_or(0.0));
                out.extend(body.record(records::DYNAMIC));
            }
            "colorFilter" => {
                criterion.only(&["dxfId", "cellColor"], &[])?;
                body.u32(criterion.number("dxfId")?.ok_or("a color filter without its color")?);
                out.extend(body.u32(u32::from(criterion.flag("cellColor", true))).record(records::COLOR));
            }
            _ => {
                criterion.only(&["iconSet", "iconId"], &[])?;
                let set = match criterion.get("iconSet") {
                    Some("NoIcons") => u32::MAX,
                    _ => criterion.one_of("iconSet", &ICON_SETS)?.ok_or("an icon filter without its set")? as u32,
                };
                body.u32(set).u32(criterion.number("iconId")?.unwrap_or(u32::MAX));
                out.extend(body.record(records::ICON));
            }
        }
    }
    out.extend(Body::default().record(records::END_COLUMN));
    Ok(())
}

fn date(node: &Node) -> Written<Vec<u8>> {
    let mut known = vec!["dateTimeGrouping"];
    known.extend(DATE_FIELDS);
    node.only(&known, &[])?;
    let last = node.one_of("dateTimeGrouping", &DATE_FIELDS)?.ok_or("a date group without its kind")?;
    let mut fields = [0u16; 6];
    for (at, (field, name)) in fields.iter_mut().zip(DATE_FIELDS).enumerate() {
        match node.number(name)? {
            Some(value) => *field = value,
            None if at <= last => return Err(format!("a date group without its {name}")),
            None => {}
        }
    }
    let [year, month, day, hour, minute, second] = fields;
    let mut body = Body::default();
    body.u16(year).u16(month).u32(day.into()).u16(hour).u16(minute).u16(second).u16(0).u32(0).u32(last as u32);
    Ok(body.record(records::DATE))
}

fn custom(node: &Node) -> Written<Vec<u8>> {
    node.only(&["operator", "val"], &[])?;
    let comparison = node.one_of("operator", &COMPARISONS)?.unwrap_or(1) as u8 + 1;
    let value = node.get("val").ok_or("a custom filter without its value")?;
    let text = units(value);
    let number = value.trim().parse::<f64>().ok().filter(|number| number.is_finite());
    let mut body = Body::default();
    match (value, number) {
        // Compared with a space, a cell is blank or not.
        (" ", _) if matches!(comparison, 2 | 5) => _ = body.u8(if comparison == 2 { 12 } else { 14 }).u8(comparison).f64(0.0),
        (_, Some(number)) => _ = body.u8(4).u8(comparison).f64(number),
        _ => _ = body.u8(6).u8(comparison).f64(0.0).units(&text),
    }
    Ok(body.record(records::CUSTOM))
}

/// A filter as the conversion says it, without the save's own note of which rows the filter hides: a binary file has
/// no place for it, and on opening every hidden row of a filtered area counts as filtered, as in Excel.
pub(super) fn tidy(mut node: Node) -> Node {
    let defaults: &[(&str, &str)] = match node.name.as_str() {
        "filterColumn" => &[("hiddenButton", "0"), ("showButton", "1")],
        "filters" => &[("blank", "0")],
        "customFilters" => &[("and", "0")],
        "customFilter" => &[("operator", "equal")],
        "colorFilter" => &[("cellColor", "1")],
        "top10" => &[("top", "1"), ("percent", "0")],
        _ => &[],
    };
    node.attributes.retain(|name, value| !defaults.contains(&(name.as_str(), value.as_str())));
    node.attributes.remove("xr:uid");
    if node.name == "customFilters" && node.children.len() < 2 {
        node.attributes.remove("and");
    }
    for name in ["val", "maxVal", "filterVal"] {
        if node.name != "filter"
            && let Some(value) = node.attributes.get_mut(name)
            && let Ok(number) = value.trim().parse::<f64>()
        {
            *value = format!("{number:e}");
        }
    }
    if node.name == "autoFilter" {
        node.children.retain(|child| child.name != "extLst");
        if let Some(value) = node.attributes.get_mut("ref")
            && let Ok(area) = area(value)
        {
            *value = area.address();
        }
    }
    node.children = node.children.into_iter().map(tidy).collect();
    node
}
