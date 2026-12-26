//! Rewrite refreshed caches and table indexes, retaining unrelated XML and relationships.
use super::{
    SaveRefusal,
    author::Changes,
    reader::Reader,
    strings::read_part,
    text::{self, RawTag, Splice},
};
use crate::{
    opc::Package,
    xml::{XmlEvent, XmlPart},
};
use calc_doc_model::pivot::*;
use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};
const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub(crate) fn missing_output(detail: &str) -> SaveRefusal {
    bad("pivot outputs", detail)
}
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const X15: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";
const SHOW_AS_URI: &str = "{E15A36E0-9728-4e99-A89B-3F7291B0FE68}";
const FILL_DOWN_URI: &str = "{2946ED86-A175-432a-8AC1-64E0C546D7DE}";
fn bad(part: &str, detail: impl Into<String>) -> SaveRefusal {
    SaveRefusal::PivotNotModelled {
        part: part.into(),
        detail: detail.into(),
        owner: "dc-8wp",
    }
}
fn attr(name: &str, value: &str, out: &mut Vec<u8>) {
    out.push(b' ');
    out.extend_from_slice(name.as_bytes());
    out.push(b'=');
    text::attribute_value(value, out);
}
fn string_attr(name: &str, value: &str, out: &mut Vec<u8>) {
    out.push(b' ');
    out.extend_from_slice(name.as_bytes());
    out.push(b'=');
    text::xstring_attribute(&value.encode_utf16().collect::<Vec<_>>(), out);
}
fn attrs(values: &BTreeMap<String, String>, out: &mut Vec<u8>) {
    for (k, v) in values {
        if crate::load::pivot::is_text(k) {
            string_attr(k, v, out);
            continue;
        }
        attr(k, v, out);
    }
}
fn item(
    item: &PivotItem,
    unused: bool,
    calculated: bool,
    out: &mut Vec<u8>,
) -> Result<(), SaveRefusal> {
    let (kind, value) = match item {
        PivotItem::Missing => ("m", None),
        PivotItem::Number(v) => ("n", Some(v.clone())),
        PivotItem::Text(v) => ("s", Some(v.clone())),
        PivotItem::Boolean(v) => ("b", Some(u8::from(*v).to_string())),
        PivotItem::Date(v) => ("d", Some(v.clone())),
        PivotItem::Error(v) => ("e", Some(v.clone())),
        PivotItem::Index(v) => ("x", Some(v.to_string())),
        _ => {
            return Err(bad(
                "pivot cache",
                "Unknown cache items cannot be rewritten",
            ));
        }
    };
    out.push(b'<');
    out.extend_from_slice(kind.as_bytes());
    if let Some(value) = value {
        if kind == "s" {
            string_attr("v", &value, out);
        } else {
            attr("v", &value, out);
        }
    }
    if unused {
        attr("u", "1", out);
    }
    if calculated {
        attr("f", "1", out);
    }
    out.extend_from_slice(b"/>");
    Ok(())
}
fn cache_group(field: &PivotCacheField, out: &mut Vec<u8>) -> Result<(), SaveRefusal> {
    let Some(group) = &field.group else {
        return Ok(());
    };
    out.extend_from_slice(b"<fieldGroup");
    attrs(&group.attributes, out);
    if group.range.is_some() || group.discrete.is_some() {
        out.push(b'>');
        if let Some(range) = &group.range {
            out.extend_from_slice(b"<rangePr");
            attrs(range, out);
            out.extend_from_slice(b"/>");
        }
        if let Some(discrete) = &group.discrete {
            out.extend_from_slice(b"<discretePr");
            attr("count", &discrete.len().to_string(), out);
            out.push(b'>');
            for index in discrete {
                out.extend_from_slice(format!("<x v=\"{index}\"/>").as_bytes());
            }
            out.extend_from_slice(b"</discretePr>");
        }
        let items = group.numeric_items.as_deref().unwrap_or(&field.items);
        out.extend_from_slice(b"<groupItems");
        attr("count", &items.len().to_string(), out);
        out.push(b'>');
        for value in items {
            item(value, false, false, out)?;
        }
        out.extend_from_slice(b"</groupItems></fieldGroup>");
    } else {
        out.extend_from_slice(b"/>");
    }
    Ok(())
}
fn cache_fields(cache: &PivotCache) -> Result<Vec<u8>, SaveRefusal> {
    let mut out = format!(
        "<cacheFields xmlns=\"{M}\" count=\"{}\">",
        cache.fields.len()
    )
    .into_bytes();
    for field in &cache.fields {
        out.extend_from_slice(b"<cacheField");
        let mut a = field.attributes.clone();
        a.remove("name");
        attrs(&a, &mut out);
        string_attr("name", &field.name, &mut out);
        out.push(b'>');
        if matches!(
            field.attributes.get("databaseField").map(String::as_str),
            Some("0" | "false")
        ) {
            cache_group(field, &mut out)?;
            out.extend_from_slice(b"</cacheField>");
            continue;
        }
        out.extend_from_slice(b"<sharedItems");
        attr("count", &field.items.len().to_string(), &mut out);
        let missing = field.items.iter().any(|i| matches!(i, PivotItem::Missing));
        let text = field.items.iter().any(|i| matches!(i, PivotItem::Text(_)));
        let number = field
            .items
            .iter()
            .any(|i| matches!(i, PivotItem::Number(_)));
        // ISO/IEC 29500 sharedItems flags describe every retained and newly captured item.
        // https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.spreadsheet.shareditems
        let logical = field
            .items
            .iter()
            .any(|i| matches!(i, PivotItem::Boolean(_)));
        let error = field.items.iter().any(|i| matches!(i, PivotItem::Error(_)));
        let dates = field
            .items
            .iter()
            .filter_map(|i| {
                if let PivotItem::Date(d) = i {
                    Some(d.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        let date = !dates.is_empty();
        // Excel refuses (through automation) a cache whose date items are flagged as non-dates:
        // date items carry containsDate, with minDate and maxDate.
        let non_date = missing || text || number || logical || error || !date;
        let mixed = u8::from(text)
            + u8::from(number)
            + u8::from(logical)
            + u8::from(error)
            + u8::from(date)
            > 1;
        attr(
            "containsInteger",
            if number
                && !mixed
                && field
                    .items
                    .iter()
                    .filter_map(|i| {
                        if let PivotItem::Number(n) = i {
                            n.parse::<f64>().ok()
                        } else {
                            None
                        }
                    })
                    .all(|n| n.fract() == 0.)
            {
                "1"
            } else {
                "0"
            },
            &mut out,
        );
        attr("containsBlank", if missing { "1" } else { "0" }, &mut out);
        attr("containsString", if text { "1" } else { "0" }, &mut out);
        attr("containsNumber", if number { "1" } else { "0" }, &mut out);
        attr(
            "containsNonDate",
            if non_date { "1" } else { "0" },
            &mut out,
        );
        attr("containsDate", if date { "1" } else { "0" }, &mut out);
        attr(
            "containsMixedTypes",
            if mixed { "1" } else { "0" },
            &mut out,
        );
        // Text or blank (ISO/IEC 29500): Excel refuses (Workbooks.Open 0x800A03EC) a numeric field
        // with a blank item that says 0 here (measured, dc-8wp.16 replay of a source row insert).
        attr(
            "containsSemiMixedTypes",
            if text || missing { "1" } else { "0" },
            &mut out,
        );
        attr(
            "longText",
            if field
                .items
                .iter()
                .any(|i| matches!(i,PivotItem::Text(t) if t.encode_utf16().count()>255))
            {
                "1"
            } else {
                "0"
            },
            &mut out,
        );
        let numbers = field
            .items
            .iter()
            .filter_map(|i| {
                if let PivotItem::Number(n) = i {
                    n.parse::<f64>().ok()
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if let Some(min) = numbers.iter().copied().reduce(f64::min) {
            attr("minValue", &min.to_string(), &mut out);
        }
        if let Some(max) = numbers.iter().copied().reduce(f64::max) {
            attr("maxValue", &max.to_string(), &mut out);
        }
        if let (Some(min), Some(max)) = (dates.iter().min(), dates.iter().max()) {
            attr("minDate", min, &mut out);
            // Excel states the day after the last one, or the last date itself where it has a time.
            let end = PivotItem::Date((*max).into()).date_serial().filter(|serial| serial.fract() == 0.)
                .and_then(|serial| PivotItem::of_date_serial(serial + 1.));
            attr("maxDate", match &end { Some(PivotItem::Date(end)) => end, _ => max }, &mut out);
        }
        out.push(b'>');
        for (index, value) in field.items.iter().enumerate() {
            item(
                value,
                field.unused_items.contains(&(index as u32)),
                field.formula_items.contains(&(index as u32)),
                &mut out,
            )?;
        }
        out.extend_from_slice(b"</sharedItems>");
        cache_group(field, &mut out)?;
        out.extend_from_slice(b"</cacheField>");
    }
    out.extend_from_slice(b"</cacheFields>");
    Ok(out)
}
/// The cache's calculated items as Excel saves them: each names its field and shared item, and an item with no formula
/// (Excel's empty item from inserting cells inside a pivot) has no `formula` attribute. No items gives no element.
fn calculated_items(cache: &PivotCache) -> Vec<u8> {
    if cache.calculated_items.is_empty() {
        return Vec::new();
    }
    let mut out = format!(
        "<calculatedItems xmlns=\"{M}\" count=\"{}\">",
        cache.calculated_items.len()
    )
    .into_bytes();
    for item in &cache.calculated_items {
        out.extend_from_slice(b"<calculatedItem");
        if !item.formula.is_empty() {
            string_attr("formula", &item.formula, &mut out);
        }
        out.extend_from_slice(
            format!(
                "><pivotArea cacheIndex=\"1\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\">\
                 <reference field=\"{}\" count=\"1\"><x v=\"{}\"/></reference></references></pivotArea></calculatedItem>",
                item.field, item.item
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(b"</calculatedItems>");
    out
}
fn fields(table: &PivotTable) -> Vec<u8> {
    let mut out = format!(
        "<pivotFields xmlns=\"{M}\" count=\"{}\">",
        table.fields.len()
    )
    .into_bytes();
    for field in &table.fields {
        out.extend_from_slice(b"<pivotField");
        let mut a = field.attributes.clone();
        let fill_down = a.remove("fillDownLabels");
        attrs(&a, &mut out);
        let extension = fill_down.map(|v| {
            let mut ext =
                format!("<extLst><ext uri=\"{FILL_DOWN_URI}\" xmlns:x14=\"{X14}\"><x14:pivotField")
                    .into_bytes();
            attr("fillDownLabels", &v, &mut ext);
            ext.extend_from_slice(b"/></ext></extLst>");
            ext
        });
        if field.items.is_empty() && field.sort_measure.is_none() {
            match extension {
                Some(ext) => {
                    out.push(b'>');
                    out.extend_from_slice(&ext);
                    out.extend_from_slice(b"</pivotField>");
                }
                None => out.extend_from_slice(b"/>"),
            }
            continue;
        }
        out.push(b'>');
        if !field.items.is_empty() {
            out.extend_from_slice(format!("<items count=\"{}\">", field.items.len()).as_bytes());
        }
        for item in &field.items {
            out.extend_from_slice(b"<item");
            if let Some(i) = item.index {
                attr("x", &i.to_string(), &mut out);
            }
            if item.kind != "data" {
                attr("t", &item.kind, &mut out);
            }
            if item.hidden {
                attr("h", "1", &mut out);
            }
            if item.collapsed {
                attr("sd", "0", &mut out);
            }
            if item.missing {
                attr("m", "1", &mut out);
            }
            if item.calculated {
                attr("f", "1", &mut out);
            }
            if let Some(caption) = &item.caption {
                string_attr("n", caption, &mut out);
            }
            out.extend_from_slice(b"/>");
        }
        if !field.items.is_empty() {
            out.extend_from_slice(b"</items>");
        }
        if let Some(measure) = field.sort_measure {
            // An item is named by its place in its field's list. A sort by one that is gone is not written at all.
            let others: Option<Vec<(u32, usize)>> = field.sort_at.iter().map(|&(other, item)| {
                let place = table.fields.get(other as usize)?.items.iter().position(|saved| saved.kind == "data" && saved.index == Some(item))?;
                Some((other, place))
            }).collect();
            if let Some(others) = others {
                out.extend_from_slice(format!("<autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"{}\">", others.len() + 1).as_bytes());
                for (field, item) in std::iter::once((4_294_967_294, measure as usize)).chain(others) {
                    out.extend_from_slice(format!("<reference field=\"{field}\" count=\"1\" selected=\"0\"><x v=\"{item}\"/></reference>").as_bytes());
                }
                out.extend_from_slice(b"</references></pivotArea></autoSortScope>");
            }
        }
        if let Some(ext) = extension {
            out.extend_from_slice(&ext);
        }
        out.extend_from_slice(b"</pivotField>");
    }
    out.extend_from_slice(b"</pivotFields>");
    out
}
/// The `dataFields` container from the model (a refresh that dropped a source column drops its value fields).
fn data_fields(table: &PivotTable) -> Vec<u8> {
    // A container with no entry is not written: Excel's own file for a pivot with no field has none.
    if table.data_fields.is_empty() {
        return Vec::new();
    }
    let mut out = format!(
        "<dataFields xmlns=\"{M}\" count=\"{}\">",
        table.data_fields.len()
    )
    .into_bytes();
    for data in &table.data_fields {
        out.extend_from_slice(b"<dataField");
        let mut a = data.attributes.clone();
        a.remove("name");
        attrs(&a, &mut out);
        if let Some(name) = &data.name {
            string_attr("name", name, &mut out);
        }
        match &data.extended_show {
            Some(show) => {
                out.extend_from_slice(format!("><extLst><ext uri=\"{SHOW_AS_URI}\" xmlns:x14=\"{X14}\"><x14:dataField").as_bytes());
                attr("pivotShowAs", show, &mut out);
                out.extend_from_slice(b"/></ext></extLst></dataField>");
            }
            None => out.extend_from_slice(b"/>"),
        }
    }
    out.extend_from_slice(b"</dataFields>");
    out
}
fn axis_fields(name: &str, fields: &[i32]) -> Vec<u8> {
    if fields.is_empty() {
        return Vec::new();
    }
    let mut out = format!("<{name} xmlns=\"{M}\" count=\"{}\">", fields.len()).into_bytes();
    for field in fields {
        out.extend_from_slice(format!("<field x=\"{field}\"/>").as_bytes());
    }
    out.extend_from_slice(format!("</{name}>").as_bytes());
    out
}
/// `<pageFields>` as Excel writes a report filter showing (All): `<pageField fld="1" hier="-1"/>`.
fn page_fields(pages: &[PivotPageField]) -> Vec<u8> {
    if pages.is_empty() {
        return Vec::new();
    }
    let mut out = format!("<pageFields xmlns=\"{M}\" count=\"{}\">", pages.len()).into_bytes();
    for page in pages {
        out.extend_from_slice(format!("<pageField fld=\"{}\"", page.field).as_bytes());
        if let Some(item) = page.selected_item {
            out.extend_from_slice(format!(" item=\"{item}\"").as_bytes());
        }
        out.extend_from_slice(b" hier=\"-1\"/>");
    }
    out.extend_from_slice(b"</pageFields>");
    out
}
/// The `filters` container as Excel 16.0.20625 writes it (28 workbooks of 23 December 2026, dc-2y7n7); nothing for a
/// table without filters.
fn filters(table: &PivotTable) -> Vec<u8> {
    if table.filters.is_empty() {
        return Vec::new();
    }
    let mut out = format!("<filters xmlns=\"{M}\" count=\"{}\">", table.filters.len()).into_bytes();
    for filter in &table.filters {
        out.extend(b"<filter");
        attr("fld", &filter.field.to_string(), &mut out);
        let kind = match &filter.kind {
            PivotFilterKind::Label(condition) => format!("caption{}", condition.test.name()),
            PivotFilterKind::Date(condition) => format!("date{}", condition.test.date_name()),
            PivotFilterKind::Period { period, .. } => period.clone(),
            PivotFilterKind::Value(condition) => format!("value{}", condition.test.name()),
            PivotFilterKind::Top { by, .. } => match by {
                PivotTop::Items => "count",
                PivotTop::Percent => "percent",
                PivotTop::Sum => "sum",
            }.into(),
            PivotFilterKind::Unsupported => "unknown".into(),
        };
        attr("type", &kind, &mut out);
        attr("evalOrder", "-1", &mut out);
        attr("id", &filter.id.to_string(), &mut out);
        if let Some(measure) = filter.measure {
            attr("iMeasureFld", &measure.to_string(), &mut out);
        }
        if let PivotFilterKind::Label(condition) = &filter.kind {
            string_attr("stringValue1", &condition.operand, &mut out);
            if let Some(upper) = &condition.upper {
                string_attr("stringValue2", upper, &mut out);
            }
        }
        out.extend(b"><autoFilter ref=\"A1\"><filterColumn colId=\"0\">");
        match &filter.kind {
            PivotFilterKind::Label(condition) | PivotFilterKind::Date(condition) | PivotFilterKind::Value(condition) => {
                let label = matches!(filter.kind, PivotFilterKind::Label(_));
                criteria(condition, label, &mut out);
            }
            PivotFilterKind::Period { period, days } => {
                out.extend(b"<dynamicFilter");
                attr("type", period, &mut out);
                if let Some((first, end)) = days {
                    attr("val", &first.to_string(), &mut out);
                    attr("maxVal", &end.to_string(), &mut out);
                }
                out.extend(b"/>");
            }
            PivotFilterKind::Top { by, smallest, amount } => {
                out.extend(b"<top10");
                if *smallest {
                    attr("top", "0", &mut out);
                }
                if *by == PivotTop::Percent {
                    attr("percent", "1", &mut out);
                }
                attr("val", amount, &mut out);
                attr("filterVal", amount, &mut out);
                out.extend(b"/>");
            }
            PivotFilterKind::Unsupported => {}
        }
        out.extend(b"</filterColumn></autoFilter>");
        if matches!(&filter.kind, PivotFilterKind::Date(condition) if condition.whole_days) {
            out.extend(format!("<extLst><ext uri=\"{{0605FD5F-26C8-4aeb-8148-2DB25E43C511}}\" xmlns:x15=\"{X15}\"><x15:pivotFilter useWholeDay=\"1\"/></ext></extLst>").into_bytes());
        }
        out.extend(b"</filter>");
    }
    out.extend(b"</filters>");
    out
}

fn criteria(condition: &PivotCondition, label: bool, out: &mut Vec<u8>) {
    let text = &condition.operand;
    if label && condition.test == PivotTest::Equal && !text.contains(['*', '?', '~']) {
        out.extend(b"<filters><filter");
        string_attr("val", text, out);
        out.extend(b"/></filters>");
        return;
    }
    let own = |text: &str| text.to_owned();
    let (first, second) = match condition.test {
        PivotTest::Equal => ((None, own(text)), None),
        PivotTest::NotEqual => ((Some("notEqual"), own(text)), None),
        PivotTest::Begins => ((None, format!("{text}*")), None),
        PivotTest::NotBegins => ((Some("notEqual"), format!("{text}*")), None),
        PivotTest::Ends => ((None, format!("*{text}")), None),
        PivotTest::NotEnds => ((Some("notEqual"), format!("*{text}")), None),
        PivotTest::Contains => ((None, format!("*{text}*")), None),
        PivotTest::NotContains => ((Some("notEqual"), format!("*{text}*")), None),
        PivotTest::Greater => ((Some("greaterThan"), own(text)), None),
        PivotTest::GreaterOrEqual => ((Some("greaterThanOrEqual"), own(text)), None),
        PivotTest::Less => ((Some("lessThan"), own(text)), None),
        PivotTest::LessOrEqual => ((Some("lessThanOrEqual"), own(text)), None),
        PivotTest::Between => ((Some("greaterThanOrEqual"), own(text)), Some("lessThanOrEqual")),
        PivotTest::NotBetween => ((Some("lessThan"), own(text)), Some("greaterThan")),
    };
    out.extend(b"<customFilters");
    if condition.test == PivotTest::Between {
        attr("and", "1", out);
    }
    out.push(b'>');
    let second = second.zip(condition.upper.clone()).map(|(operator, text)| (Some(operator), text));
    for (operator, text) in std::iter::once(first).chain(second) {
        out.extend(b"<customFilter");
        if let Some(operator) = operator {
            attr("operator", operator, out);
        }
        string_attr("val", &text, out);
        out.extend(b"/>");
    }
    out.extend(b"</customFilters>");
}

fn col_items(table: &PivotTable) -> Vec<u8> {
    if table.col_items.is_empty() {
        return Vec::new();
    }
    let mut out = format!(
        "<colItems xmlns=\"{M}\" count=\"{}\">",
        table.col_items.len()
    )
    .into_bytes();
    for item in &table.col_items {
        out.extend_from_slice(b"<i");
        if item.kind != "data" {
            attr("t", &item.kind, &mut out);
        }
        if item.repeat != 0 {
            attr("r", &item.repeat.to_string(), &mut out);
        }
        if item.data_index != 0 {
            attr("i", &item.data_index.to_string(), &mut out);
        }
        if item.indexes.is_empty() {
            out.extend_from_slice(b"/>");
            continue;
        }
        out.push(b'>');
        for x in &item.indexes {
            out.extend_from_slice(format!("<x v=\"{x}\"/>").as_bytes());
        }
        out.extend_from_slice(b"</i>");
    }
    out.extend_from_slice(b"</colItems>");
    out
}
fn row_items(table: &PivotTable) -> Vec<u8> {
    if table.row_items.is_empty() {
        return Vec::new();
    }
    let mut out = format!(
        "<rowItems xmlns=\"{M}\" count=\"{}\">",
        table.row_items.len()
    )
    .into_bytes();
    for item in &table.row_items {
        out.extend_from_slice(b"<i");
        if item.kind != "data" {
            attr("t", &item.kind, &mut out);
        }
        if item.repeat != 0 {
            attr("r", &item.repeat.to_string(), &mut out);
        }
        if item.data_index != 0 {
            attr("i", &item.data_index.to_string(), &mut out);
        }
        out.push(b'>');
        for x in &item.indexes {
            out.extend_from_slice(format!("<x v=\"{x}\"/>").as_bytes());
        }
        out.extend_from_slice(b"</i>");
    }
    out.extend_from_slice(b"</rowItems>");
    out
}
fn location(table: &PivotTable) -> Vec<u8> {
    let mut out = format!("<location xmlns=\"{M}\"").into_bytes();
    let mut a = table.location.clone();
    if table.collapsed {
        // Excel's file for a pivot that took one cell for lack of room (m7-names col-*, 16.0.20527): the
        // location is that cell with no header, data row or data column; the fields and items stay.
        for name in ["firstHeaderRow", "firstDataRow", "firstDataCol"] {
            a.insert(name.into(), "0".into());
        }
    }
    let area = table.area;
    // One cell is written as Excel writes it, `C4`, not `C4:C4`.
    a.insert(
        "ref".into(),
        if area.first() == area.last() {
            text::a1(area.first().row(), area.first().column())
        } else {
            format!(
                "{}:{}",
                text::a1(area.first().row(), area.first().column()),
                text::a1(area.last().row(), area.last().column())
            )
        },
    );
    attrs(&a, &mut out);
    out.extend_from_slice(b"/>");
    out
}
/// Refuse nested metadata the replacement containers cannot conserve. Root siblings stay raw.
fn preflight(xml: &XmlPart, containers: &[&str]) -> Result<(), SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut path = Vec::<String>::new();
    let mut active = false;
    while let Some((event, _)) = reader.next()? {
        match event {
            XmlEvent::Start(e) => {
                if path.len() == 1 {
                    active = e.name.namespace.as_deref() == Some(M)
                        && containers.contains(&e.name.local.as_str());
                }
                let in_field_ext = active
                    && path.len() >= 3
                    && path[path.len() - 1] == "ext"
                    && path[path.len() - 2] == "extLst"
                    && path[path.len() - 3] == "pivotField"
                    && e.name.namespace.as_deref() == Some(X14)
                    && e.name.local == "pivotField"
                    && e.attributes
                        .iter()
                        .all(|a| a.name.local == "fillDownLabels");
                // The calculation of a value field that came with Excel 2010, which the model holds.
                let in_data_ext = active
                    && path.ends_with(&["dataField".to_owned(), "extLst".to_owned(), "ext".to_owned()])
                    && e.name.namespace.as_deref() == Some(X14)
                    && e.name.local == "dataField"
                    && e.attributes.iter().all(|a| a.name.local == "pivotShowAs");
                if active && !in_field_ext && !in_data_ext {
                    let local = e.name.local.as_str();
                    let parent = path.last().map(String::as_str).unwrap_or("");
                    let allowed = match parent {
                        "pivotTableDefinition" => {
                            local == "location"
                                || local == "pivotFields"
                                || local == "rowItems"
                                || local == "colItems"
                                || local == "rowFields"
                                || local == "colFields"
                                || local == "pageFields"
                                || local == "dataFields"
                                || local == "pivotTableStyleInfo"
                        }
                        "dataField" => local == "extLst",
                        "dataFields" => local == "dataField",
                        "pageFields" => local == "pageField",
                        "pivotFields" => local == "pivotField",
                        "pivotField" => matches!(local, "items" | "extLst" | "autoSortScope"),
                        "autoSortScope" => local == "pivotArea",
                        "pivotArea" => local == "references",
                        "references" => local == "reference",
                        "reference" => local == "x",
                        "extLst" => local == "ext",
                        "items" => local == "item",
                        "rowFields" | "colFields" => local == "field",
                        "rowItems" | "colItems" => local == "i",
                        "i" => local == "x",
                        "pivotCacheDefinition" => local == "cacheFields" || local == "cacheSource",
                        "cacheSource" => local == "worksheetSource",
                        "cacheFields" => local == "cacheField",
                        "cacheField" => matches!(local, "sharedItems" | "fieldGroup"),
                        "fieldGroup" => matches!(local, "rangePr" | "groupItems" | "discretePr"),
                        "discretePr" => local == "x",
                        "sharedItems" | "groupItems" => {
                            matches!(local, "n" | "s" | "b" | "e" | "m" | "d")
                        }
                        "pivotCacheRecords" => local == "r",
                        "r" => matches!(local, "x" | "n" | "s" | "b" | "e" | "m" | "d"),
                        _ => false,
                    };
                    if !allowed || e.name.namespace.as_deref() != Some(M) {
                        return Err(bad(
                            xml.name(),
                            "Nested pivot extensions need a preserving writer before refresh",
                        ));
                    }
                    for a in &e.attributes {
                        let allowed = match local {
                            "location" | "pivotField" | "cacheField" => true,
                            "pivotFields" | "rowFields" | "colFields" | "rowItems" | "colItems"
                            | "items" | "cacheFields" | "dataFields" | "pageFields" => {
                                a.name.local.as_str() == "count"
                            }
                            // The moved-source rewrite writes these back; a named or external source is not rewritten.
                            "cacheSource" => a.name.local.as_str() == "type",
                            "worksheetSource" => matches!(a.name.local.as_str(), "ref" | "sheet" | "name"),
                            // The page field model holds these three; a name or caption would be lost.
                            "pageField" => matches!(a.name.local.as_str(), "fld" | "item" | "hier"),
                            "dataField" | "pivotTableStyleInfo" => true,
                            "sharedItems" => matches!(
                                a.name.local.as_str(),
                                "count"
                                    | "containsBlank"
                                    | "containsString"
                                    | "containsNumber"
                                    | "containsNonDate"
                                    | "containsDate"
                                    | "containsMixedTypes"
                                    | "containsSemiMixedTypes"
                                    | "containsInteger"
                                    | "minValue"
                                    | "maxValue"
                                    | "minDate"
                                    | "maxDate"
                                    | "longText"
                            ),
                            "autoSortScope" => false,
                            "pivotArea" => matches!(
                                a.name.local.as_str(),
                                "dataOnly" | "outline" | "fieldPosition"
                            ),
                            "references" => a.name.local.as_str() == "count",
                            "reference" => {
                                matches!(a.name.local.as_str(), "field" | "count" | "selected")
                            }
                            "fieldGroup" => matches!(a.name.local.as_str(), "base" | "par"),
                            "rangePr" => matches!(
                                a.name.local.as_str(),
                                "groupBy"
                                    | "startDate"
                                    | "endDate"
                                    | "autoStart"
                                    | "autoEnd"
                                    | "groupInterval"
                                    | "startNum"
                                    | "endNum"
                            ),
                            "groupItems" | "discretePr" => a.name.local.as_str() == "count",
                            "ext" => a.name.local.as_str() == "uri" && (a.value == FILL_DOWN_URI || a.value == SHOW_AS_URI),
                            "extLst" => false,
                            "field" => a.name.local.as_str() == "x",
                            "item" => {
                                matches!(a.name.local.as_str(), "x" | "t" | "h" | "sd" | "m" | "f" | "n")
                            }
                            "i" => matches!(a.name.local.as_str(), "t" | "r" | "i"),
                            "x" | "n" | "s" | "b" | "e" | "d" => {
                                a.name.local.as_str() == "v"
                                    || (parent == "sharedItems"
                                        && matches!(a.name.local.as_str(), "u" | "f"))
                            }
                            _ => false,
                        };
                        if !allowed || a.name.namespace.is_some() {
                            return Err(bad(
                                xml.name(),
                                &format!(
                                    "Nested pivot attribute {}@{} cannot be discarded during refresh",
                                    local, a.name.local
                                ),
                            ));
                        }
                    }
                }
                path.push(e.name.local.to_string());
            }
            XmlEvent::End(_) => {
                path.pop();
                if path.len() == 1 {
                    active = false;
                }
            }
            XmlEvent::Text(t) if active && !t.trim().is_empty() => {
                return Err(bad(
                    xml.name(),
                    "Nested pivot text cannot be discarded during refresh",
                ));
            }
            _ => {}
        }
    }
    Ok(())
}
/// The children of CT_pivotTableDefinition, in their order (ECMA-376 Part 1, 18.10.1.73).
const TABLE_CHILDREN: [&str; 17] = [
    "location", "pivotFields", "rowFields", "rowItems", "colFields", "colItems", "pageFields", "dataFields", "formats", "conditionalFormats",
    "chartFormats", "pivotHierarchies", "pivotTableStyleInfo", "filters", "rowHierarchiesUsage", "colHierarchiesUsage", "extLst",
];
/// Replace named direct children and root attributes. Unknown siblings retain their exact bytes.
fn rewrite(
    xml: &XmlPart,
    root_name: &str,
    attributes: &[(&str, Option<&str>)],
    children: &BTreeMap<&str, Vec<u8>>,
) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let (_, root_span) = reader.root(root_name)?;
    let mut splice = Splice::new(xml.bytes());
    let root = RawTag::parse(&xml.bytes()[root_span.0..root_span.1]);
    if root.is_empty() {
        return Err(bad(
            xml.name(),
            "An empty pivot definition cannot be rewritten",
        ));
    }
    splice.replace(root_span, &root.rebuilt(attributes, false));
    let mut seen = BTreeSet::new();
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) => {
                let end = reader.element_end()?;
                if root_name == "pivotTableDefinition" && e.name.namespace.as_deref() == Some(M) {
                    // What the part lacks goes to its place in the sequence of CT_pivotTableDefinition.
                    let here = TABLE_CHILDREN.iter().position(|name| *name == e.name.local.as_str());
                    for missing in &TABLE_CHILDREN[..here.unwrap_or(0)] {
                        if !seen.contains(*missing)
                            && let Some(bytes) = children.get(missing)
                        {
                            splice.replace((span.0, span.0), bytes);
                            seen.insert((*missing).to_owned());
                        }
                    }
                }
                // CT_PivotCacheDefinition: calculatedItems comes before these siblings.
                if root_name == "pivotCacheDefinition"
                    && !seen.contains("calculatedItems")
                    && e.name.namespace.as_deref() == Some(M)
                    && matches!(
                        e.name.local.as_str(),
                        "calculatedMembers" | "dimensions" | "measureGroups" | "maps" | "extLst"
                    )
                    && let Some(bytes) = children.get("calculatedItems")
                {
                    splice.replace((span.0, span.0), bytes);
                    seen.insert("calculatedItems".to_owned());
                }
                if e.name.namespace.as_deref() == Some(M)
                    && let Some(bytes) = children.get(e.name.local.as_str())
                {
                    if !seen.insert(e.name.local.to_string()) {
                        return Err(bad(xml.name(), "Duplicate pivot metadata containers"));
                    }
                    splice.replace((span.0, end), bytes);
                }
            }
            (XmlEvent::End(_), span) => {
                for missing in TABLE_CHILDREN.iter().filter(|_| root_name == "pivotTableDefinition") {
                    if !seen.contains(*missing)
                        && let Some(bytes) = children.get(missing)
                    {
                        splice.replace((span.0, span.0), bytes);
                        seen.insert((*missing).to_owned());
                    }
                }
                if root_name == "pivotCacheDefinition"
                    && !seen.contains("calculatedItems")
                    && let Some(bytes) = children.get("calculatedItems")
                {
                    splice.replace((span.0, span.0), bytes);
                    seen.insert("calculatedItems".to_owned());
                }
                break;
            }
            _ => {}
        }
    }
    reader.end()?;
    if children.keys().any(|k| !seen.contains(*k)) {
        return Err(bad(
            xml.name(),
            "A required pivot metadata container is missing",
        ));
    }
    Ok(splice.finish())
}
fn records(xml: &XmlPart, cache: &PivotCache) -> Result<Vec<u8>, SaveRefusal> {
    let snapshot = cache
        .snapshot
        .as_ref()
        .ok_or_else(|| bad(&cache.part, "No refreshed source records"))?;
    let mut body = format!("<pivotCacheRecords xmlns=\"{M}\"").into_bytes();
    attr("count", &snapshot.records.len().to_string(), &mut body);
    body.push(b'>');
    for row in &snapshot.records {
        if row.len() != cache.fields.len() {
            return Err(bad(&cache.part, "A record has an invalid field count"));
        }
        body.extend_from_slice(format!("<r xmlns=\"{M}\">").as_bytes());
        for (i, value) in row.iter().enumerate() {
            let field = cache
                .fields
                .get(i)
                .ok_or_else(|| bad(&cache.part, "A record has an invalid field count"))?;
            if !matches!(
                field.attributes.get("databaseField").map(String::as_str),
                Some("0" | "false")
            ) {
                item(value, false, false, &mut body)?;
            }
        }
        body.extend_from_slice(b"</r>");
    }
    body.extend_from_slice(b"</pivotCacheRecords>");
    // Retain unknown direct children, root attributes and namespace declarations. Records are
    // the only replaced content; the old source never supplies an aggregate answer.
    let mut reader = Reader::new(xml);
    let (_, span) = reader.root("pivotCacheRecords")?;
    let raw = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let count = snapshot.records.len().to_string();
    let mut splice = Splice::new(xml.bytes());
    splice.replace(span, &raw.rebuilt(&[("count", Some(&count))], false));
    let mut inserted = false;
    let start = body.iter().position(|&b| b == b'>').unwrap() + 1;
    let end = body.len() - "</pivotCacheRecords>".len();
    let body = &body[start..end];
    if raw.is_empty() {
        splice.put(body);
        splice.put(b"</");
        splice.put(raw.qualified_name());
        splice.put(b">");
        return Ok(splice.finish());
    }
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) => {
                let end = reader.element_end()?;
                if e.name.is(M, "r") {
                    splice.replace(
                        (span.0, end),
                        if inserted {
                            b""
                        } else {
                            inserted = true;
                            body
                        },
                    );
                } else if !inserted {
                    splice.replace((span.0, span.0), body);
                    inserted = true;
                }
            }
            (XmlEvent::End(_), span) => {
                if !inserted {
                    splice.replace((span.0, span.0), body);
                }
                break;
            }
            _ => {}
        }
    }
    reader.end()?;
    Ok(splice.finish())
}
pub(super) fn finish<S: Borrow<crate::load::LoadedSheet>>(
    package: &Package,
    before: &PivotState,
    after: &PivotState,
    out: &mut Changes,
    workbook: &str,
    sheets: &[S],
    sliced: &BTreeSet<u32>,
) -> Result<(), SaveRefusal> {
    if before == after {
        return Ok(());
    }
    if before
        .caches
        .caches
        .keys()
        .any(|id| !after.caches.caches.contains_key(id))
    {
        return Err(bad(
            "pivot tables",
            "Removing imported pivot caches is not modelled",
        ));
    }
    remove_tables(package, before, after, out, sheets)?;
    for cache in after
        .caches
        .caches
        .values()
        .filter(|c| c.snapshot.is_some())
    {
        if after.caches.caches.values().any(|other| {
            other.id != cache.id
                && (other.part == cache.part
                    || cache
                        .records_part
                        .as_ref()
                        .is_some_and(|p| other.records_part.as_ref() == Some(p)))
        }) {
            return Err(bad(
                &cache.part,
                "Aliased cache definition or records parts cannot be refreshed independently",
            ));
        }
    }
    for table in after
        .tables()
        .filter(|t| before.tables().any(|old| old.part == t.part))
    {
        if let Some(cache) = after
            .caches
            .caches
            .get(&table.cache_id)
            .filter(|c| c.snapshot.is_some())
        {
            if after.tables().filter(|t| t.part == table.part).count() != 1 {
                return Err(bad(
                    &table.part,
                    "A pivot definition is shared between worksheets",
                ));
            }
            let links=package.relationships_of(Some(&table.part)).into_iter().flat_map(|r|r.items()).filter(|r|r.kind=="http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition").collect::<Vec<_>>();
            // The cache that the file links; a change of the source can have given the table a new one.
            let linked = before.tables().find(|old| old.part == table.part)
                .filter(|old| old.cache_id != table.cache_id && !before.caches.caches.contains_key(&table.cache_id))
                .map_or(Some(cache), |old| before.caches.caches.get(&old.cache_id));
            if links.len() != 1
                || links[0].mode != crate::opc::TargetMode::Internal
                || linked.is_none_or(|linked| links[0].resolved.as_deref() != Some(linked.part.as_str()))
            {
                return Err(bad(
                    &table.part,
                    "The pivot cache ID and definition relationship disagree",
                ));
            }
            if linked.is_some_and(|linked| linked.part != cache.part) {
                let ids = BTreeSet::from([links[0].id.clone()]);
                super::parts::remove_relationship_ids(package, out, &table.part, &ids)?;
                super::parts::ensure_relationship(package, out, &table.part, &format!("{REL}/pivotCacheDefinition"), &cache.part)?;
            }
        }

        let old = before
            .tables()
            .find(|old| old.part == table.part)
            .ok_or_else(|| {
                bad(
                    &table.part,
                    "A pivot was added without a package relationship",
                )
            })?;
        if after
            .caches
            .caches
            .get(&table.cache_id)
            .is_some_and(|c| c.snapshot.is_some())
        {
            preflight(
                &read_part(package, &table.part)?,
                &["location", "pivotFields", "rowItems", "colItems"],
            )?;
        }
        if old == table {
            continue;
        }
        let mut retained = table.clone();
        retained.area = old.area;
        retained.collapsed = old.collapsed;
        retained.location = old.location.clone();
        retained.fields = old.fields.clone();
        retained.row_items = old.row_items.clone();
        retained.col_items = old.col_items.clone();
        retained.row_fields = old.row_fields.clone();
        retained.column_fields = old.column_fields.clone();
        // A layout change moves fields to and from the report filter (dc-8wp.15), and a choice in a report filter's
        // list selects an item (dc-5m6h8).
        let pages_changed = old.page_fields != table.page_fields;
        retained.page_fields = old.page_fields.clone();
        let filters_changed = old.filters != table.filters;
        retained.filters = old.filters.clone();
        let data_changed = old.data_fields != table.data_fields;
        if data_changed {
            retained.data_fields = old.data_fields.clone();
        }
        // The name, the settings and the style (dc-2y7n7).
        retained.name = old.name.clone();
        retained.attributes = old.attributes.clone();
        retained.style = old.style.clone();
        // The slicers' own parts name the tables.
        retained.slicers = old.slicers.clone();
        let own_cache = !before.caches.caches.contains_key(&table.cache_id);
        if own_cache {
            retained.cache_id = old.cache_id;
        }
        if &retained != old || (!own_cache && old.attributes.get("cacheId") != table.attributes.get("cacheId")) {
            return Err(bad(
                &table.part,
                "Changing these pivot properties is not modelled",
            ));
        }
        if old
            .unsupported
            .iter()
            .any(|item| item == "unsupported value sort")
        {
            return Err(bad(
                &table.part,
                "An unsupported value-sort scope cannot be rewritten",
            ));
        }
        let xml = read_part(package, &table.part)?;
        let mut containers = vec!["location", "pivotFields", "rowItems", "colItems"];
        if data_changed {
            containers.push("dataFields");
        }
        if old.row_fields != table.row_fields {
            containers.push("rowFields");
        }
        if old.column_fields != table.column_fields {
            containers.push("colFields");
        }
        if pages_changed {
            containers.push("pageFields");
        }
        if filters_changed && old.unsupported.iter().any(|item| item.starts_with("unsupported pivot filter")) {
            return Err(bad(&table.part, "A filter that is not modelled cannot be rewritten"));
        }
        preflight(&xml, &containers)?;
        let mut replacements = BTreeMap::from([
            ("location", location(table)),
            ("pivotFields", fields(table)),
            ("rowItems", row_items(table)),
        ]);
        // Older and synthetic definitions can lack the container; leave such a part alone.
        if !old.col_items.is_empty() || !table.col_items.is_empty() {
            replacements.insert("colItems", col_items(table));
        }
        if data_changed {
            replacements.insert("dataFields", data_fields(table));
        }
        if old.row_fields != table.row_fields {
            replacements.insert("rowFields", axis_fields("rowFields", &table.row_fields));
        }
        if old.column_fields != table.column_fields {
            replacements.insert("colFields", axis_fields("colFields", &table.column_fields));
        }
        if pages_changed {
            replacements.insert("pageFields", page_fields(&table.page_fields));
        }
        if filters_changed {
            replacements.insert("filters", filters(table));
        }
        if old.style != table.style {
            replacements.insert("pivotTableStyleInfo", style_info(table));
        }
        let settings: Vec<(&str, Option<&str>)> = old.attributes.keys().chain(table.attributes.keys()).collect::<BTreeSet<_>>().into_iter()
            .filter(|name| old.attributes.get(*name) != table.attributes.get(*name))
            .map(|name| (name.as_str(), table.attributes.get(name).map(String::as_str)))
            .collect();
        out.rewritten.insert(
            table.part.clone(),
            rewrite(&xml, "pivotTableDefinition", &settings, &replacements)?,
        );
    }
    for (id, cache) in after
        .caches
        .caches
        .iter()
        .filter(|(id, _)| before.caches.caches.contains_key(id))
    {
        let old = before.caches.caches.get(id).ok_or_else(|| {
            bad(
                &cache.part,
                "A pivot cache was added without a package relationship",
            )
        })?;
        if old == cache {
            continue;
        }
        // A worksheet source that a row or column edit moved (dc-8wp.16), or a table that got another name or became a
        // range (dc-p1ef1.10): only `cacheSource` is rewritten.
        let source_changed =
            cache.source_range != old.source_range || cache.source_sheet != old.source_sheet || cache.source_name != old.source_name;
        let cache_source = if source_changed {
            if cache.source_sheet.is_none() && cache.source_name.is_none() {
                return Err(bad(&cache.part, "A changed cache source needs a worksheet or a name"));
            }
            let mut source = format!(
                "<cacheSource xmlns=\"{M}\" type=\"{}\"><worksheetSource",
                cache.source_type
            )
            .into_bytes();
            if let Some(sheet) = &cache.source_sheet { string_attr("sheet", sheet, &mut source); }
            if let Some(range) = &cache.source_range { attr("ref", range, &mut source); }
            if let Some(name) = &cache.source_name { string_attr("name", name, &mut source); }
            source.extend_from_slice(b"/></cacheSource>");
            Some(source)
        } else {
            None
        };
        // Settings that a person or a program sets without reading the records again.
        const SETTINGS: [&str; 3] = ["refreshOnLoad", "enableRefresh", "missingItemsLimit"];
        let mut settled = (**cache).clone();
        for name in SETTINGS {
            match old.attributes.get(name) {
                Some(value) => settled.attributes.insert(name.into(), value.clone()),
                None => settled.attributes.remove(name),
            };
        }
        let settings: Vec<(&str, Option<&str>)> = SETTINGS.into_iter().filter(|name| cache.attributes.get(*name) != old.attributes.get(*name))
            .map(|name| (name, cache.attributes.get(name).map(String::as_str))).collect();
        settled.slicer_id = old.slicer_id;
        settled.source_range = old.source_range.clone();
        settled.source_sheet = old.source_sheet.clone();
        settled.source_name = old.source_name.clone();
        if settled == **old {
            let xml = read_part(package, &cache.part)?;
            let children: BTreeMap<_, _> = cache_source.iter().map(|source| ("cacheSource", source.clone())).collect();
            if !children.is_empty() {
                preflight(&xml, &["cacheSource"])?;
            }
            out.rewritten.insert(cache.part.clone(), rewrite(&xml, "pivotCacheDefinition", &settings, &children)?);
            continue;
        }
        let Some(snapshot) = cache.snapshot.as_ref() else {
            return Err(bad(
                &cache.part,
                "Discarding refreshed cache records is not modelled",
            ));
        };
        if matches!(&snapshot.origin, PivotSnapshotOrigin::DataModel { .. }) {
            let mut retained = (**cache).clone();
            retained.snapshot = old.snapshot.clone();
            if &retained != old.as_ref() {
                return Err(bad(
                    &cache.part,
                    "Changing this model-pivot cache is not modelled",
                ));
            }
            continue;
        }
        let mut retained = (**cache).clone();
        retained.record_count = old.record_count;
        retained.fields = old.fields.clone();
        retained.snapshot = old.snapshot.clone();
        retained.slicer_id = old.slicer_id;
        retained.source_range = old.source_range.clone();
        retained.source_sheet = old.source_sheet.clone();
        retained.source_name = old.source_name.clone();
        retained.calculated_items = old.calculated_items.clone();
        for name in ["refreshOnLoad", "enableRefresh"] {
            match old.attributes.get(name) {
                Some(value) => retained.attributes.insert(name.into(), value.clone()),
                None => retained.attributes.remove(name),
            };
        }
        if retained.attributes.get("missingItemsLimit") != old.attributes.get("missingItemsLimit") {
            if !matches!(
                retained
                    .attributes
                    .get("missingItemsLimit")
                    .map(String::as_str),
                None | Some("0" | "32500")
            ) {
                return Err(bad(
                    &cache.part,
                    "This item retention setting is not modelled",
                ));
            }
            match old.attributes.get("missingItemsLimit") {
                Some(value) => {
                    retained
                        .attributes
                        .insert("missingItemsLimit".into(), value.clone());
                }
                None => {
                    retained.attributes.remove("missingItemsLimit");
                }
            }
        }
        if &retained != old.as_ref() {
            return Err(bad(
                &cache.part,
                "Changing this cache source is not modelled",
            ));
        }
        let xml = read_part(package, &cache.part)?;
        preflight(&xml, if cache_source.is_some() { &["cacheFields", "cacheSource"] } else { &["cacheFields"] })?;
        let count = snapshot.records.len().to_string();
        let mut children = BTreeMap::from([("cacheFields", cache_fields(cache)?)]);
        if let Some(source) = cache_source {
            children.insert("cacheSource", source);
        }
        // The loader reads only calculated items of the exact form written here, so nothing else is replaced.
        if cache.calculated_items != old.calculated_items {
            children.insert("calculatedItems", calculated_items(cache));
        }
        let bytes = rewrite(
            &xml,
            "pivotCacheDefinition",
            &[
                ("recordCount", Some(&count)),
                (
                    "missingItemsLimit",
                    cache
                        .attributes
                        .get("missingItemsLimit")
                        .map(String::as_str),
                ),
                // Whether to refresh at each opening is the workbook's choice; a refresh doesn't change it.
                ("refreshOnLoad", Some(cache.attributes.get("refreshOnLoad").map_or("0", String::as_str))),
                ("enableRefresh", cache.attributes.get("enableRefresh").map(String::as_str)),
                ("invalid", Some("0")),
                ("refreshedBy", None),
                ("refreshedDate", None),
                ("refreshedDateIso", None),
            ],
            &children,
        )?;
        out.rewritten.insert(cache.part.clone(), bytes);
        let part = cache.records_part.as_deref().ok_or_else(|| {
            bad(
                &cache.part,
                "Creating a missing records relationship is not modelled",
            )
        })?;
        let xml = read_part(package, part)?;
        preflight(&xml, &["r"])?;
        out.rewritten.insert(part.into(), records(&xml, cache)?);
    }
    let used = |cache: &PivotCache| after.tables().any(|table| table.cache_id == cache.id) || cache.slicer_id.is_some_and(|id| sliced.contains(&id));
    add_new(package, before, after, out, workbook, sheets, &used)?;
    // The number by which slicers name the data.
    for (id, cache) in &after.caches.caches {
        let known = before.caches.caches.get(id).and_then(|old| old.slicer_id);
        if let Some(number) = cache.slicer_id.filter(|number| known != Some(*number) && used(cache)) {
            let xml = super::parts::current_part(package, out, &cache.part, b"")?;
            let body = format!("<x14:pivotCacheDefinition pivotCacheId=\"{number}\"/>").into_bytes();
            let bytes = super::sparkline::extension(&xml, "pivotCacheDefinition", CACHE_NUMBER, &format!("xmlns:x14=\"{X14}\""), Some(body))?;
            super::parts::put_part(package, out, &cache.part, bytes);
        }
    }
    drop_unused_caches(package, before, after, out, workbook, &used)
}

const CACHE_NUMBER: &str = "{725AE2AE-9491-48be-B2B4-4EB974FC3084}";

/// The shared data of PivotTables goes from the file with the last table that reads it, as Excel leaves it out (Excel
/// 16.0.20625, dc-2y7n7). Data that no table read when the file was opened stays, and so does all of it in a workbook
/// with slicers or timelines, which read it too.
fn drop_unused_caches(
    package: &Package,
    before: &PivotState,
    after: &PivotState,
    out: &mut Changes,
    workbook: &str,
    used: &dyn Fn(&PivotCache) -> bool,
) -> Result<(), SaveRefusal> {
    use super::controls_edit::remove_part;
    use super::parts;
    let read_by = |state: &PivotState, id: &u32| state.tables().any(|table| table.cache_id == *id);
    let unused: Vec<_> = before.caches.caches.iter().filter(|(id, _)| read_by(before, id) && !after.caches.caches.get(*id).is_some_and(|cache| used(cache))).collect();
    let filtered = |name: &str| ["/slicercaches/", "/timelinecaches/"].iter().any(|folder| name.to_ascii_lowercase().contains(folder));
    if unused.is_empty() || package.parts().iter().any(|part| filtered(part.name())) {
        return Ok(());
    }
    for (id, cache) in unused {
        let shares = |other: &PivotCache| other.part == cache.part || cache.records_part.is_some() && other.records_part == cache.records_part;
        if before.caches.caches.iter().any(|(other, held)| other != id && shares(held)) {
            continue;
        }
        let links: std::collections::BTreeSet<String> = package.relationships_of(Some(workbook)).into_iter().flat_map(|links| links.items())
            .filter(|link| link.resolved.as_deref() == Some(cache.part.as_str())).map(|link| link.id.clone()).collect();
        let xml = parts::current_part(package, out, workbook, b"")?;
        let mut reader = Reader::new(&xml);
        let mut splice = Splice::new(xml.bytes());
        let (mut list, mut entries, mut gone) = (None, 0, Vec::new());
        while let Some((event, span)) = reader.next()? {
            let XmlEvent::Start(e) = event else { continue };
            if e.name.is(M, "pivotCaches") {
                list = Some(span.0);
            } else if e.name.is(M, "pivotCache") {
                let ours = e.attributes.iter().any(|a| a.name.is(REL, "id") && links.contains(&a.value));
                let end = reader.element_end()?;
                entries += 1;
                if ours {
                    gone.push((span.0, end));
                }
            }
        }
        let (Some(start), false) = (list, gone.is_empty()) else { continue };
        if entries == gone.len() {
            // The list may not be empty.
            let mut reader = Reader::new(&xml);
            while let Some((event, span)) = reader.next()? {
                // The end of an empty element before the list has the same place.
                if span.0 == start && matches!(event, XmlEvent::Start(_)) {
                    splice.replace((start, reader.element_end()?), &[]);
                    break;
                }
            }
        } else {
            for span in gone {
                splice.replace(span, &[]);
            }
        }
        parts::put_part(package, out, workbook, splice.finish());
        parts::remove_relationship_ids(package, out, workbook, &links)?;
        for part in [Some(&cache.part), cache.records_part.as_ref()].into_iter().flatten() {
            if let Some(own) = package.relationships_of(Some(part)) {
                out.removed.push(own.part().to_owned());
                out.rewritten.remove(own.part());
            }
            remove_part(package, out, part)?;
        }
    }
    Ok(())
}

/// A pivot table the model no longer holds (all of its output was deleted, as Excel removes it): its part, its
/// own relationships, the worksheet's relationship to it and its content type go.
fn remove_tables<S: Borrow<crate::load::LoadedSheet>>(
    package: &Package,
    before: &PivotState,
    after: &PivotState,
    out: &mut Changes,
    sheets: &[S],
) -> Result<(), SaveRefusal> {
    use super::parts;
    for old in before
        .tables()
        .filter(|old| !after.tables().any(|t| t.part == old.part))
    {
        if before.tables().filter(|t| t.part == old.part).count() != 1 {
            return Err(bad(
                &old.part,
                "A pivot definition shared between worksheets cannot be removed",
            ));
        }
        // It went with its worksheet (dc-p1ef1).
        if out.removed.contains(&old.part) {
            continue;
        }
        let sheet = sheets
            .iter()
            .map(Borrow::borrow)
            .find(|s| s.id() == old.area.sheet())
            .ok_or_else(|| bad(&old.part, "The removed pivot's worksheet is unavailable"))?;
        let sheet_part = sheet.part().name().to_owned();
        let (parent, file) = sheet_part
            .rsplit_once('/')
            .unwrap_or(("", sheet_part.as_str()));
        let rels = if parent.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{parent}/_rels/{file}.rels")
        };
        let empty = format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>"
        );
        let xml = parts::current_part(package, out, &rels, empty.as_bytes())?;
        let mut reader = Reader::new(&xml);
        let mut splice = Splice::new(xml.bytes());
        let mut found = false;
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(e) = event
                && e.name.local == "Relationship"
                && e.attribute("TargetMode") != Some("External")
                && e.attribute("Type")
                    .is_some_and(|t| t.ends_with("/pivotTable"))
                && e.attribute("Target").is_some_and(|target| {
                    package
                        .relationships_of(Some(&sheet_part))
                        .into_iter()
                        .flat_map(|r| r.items())
                        .any(|r| {
                            r.target == target && r.resolved.as_deref() == Some(old.part.as_str())
                        })
                })
            {
                let end = reader.element_end()?;
                splice.replace((span.0, end), &[]);
                found = true;
            }
        }
        if !found {
            return Err(bad(
                &old.part,
                "The worksheet has no relationship to the removed pivot",
            ));
        }
        parts::put_part(package, out, &rels, splice.finish());
        let content = match &out.content_types {
            Some(bytes) => XmlPart::new(
                crate::opc::CONTENT_TYPES_ENTRY.into(),
                bytes.clone(),
                crate::xml::XmlLimits::default(),
            ),
            None => package
                .content_types_xml()
                .map_err(|error| SaveRefusal::Part {
                    part: crate::opc::CONTENT_TYPES_ENTRY.into(),
                    error,
                })?,
        };
        out.content_types = Some(parts::content_types(&content, Some(&old.part), &[])?);
        if let Some(own) = package.relationships_of(Some(&old.part)) {
            out.removed.push(own.part().to_owned());
        }
        out.rewritten.remove(&old.part);
        out.removed.push(old.part.clone());
    }
    Ok(())
}
pub(crate) fn check(
    package: &Package,
    before: &PivotState,
    after: &PivotState,
    workbook: &str,
    sheets: &[crate::load::LoadedSheet],
) -> Result<(), SaveRefusal> {
    // A worksheet added since the workbook was opened gets its part at Save, which checks its new pivots.
    let mut known = after.clone();
    known.sheets.retain(|sheet, tables| {
        before.sheets.contains_key(sheet) || tables.tables.is_empty() || sheets.iter().any(|loaded| loaded.id() == *sheet)
    });
    finish(
        package,
        before,
        &known,
        &mut Changes::default(),
        workbook,
        sheets,
        &BTreeSet::new(),
    )
}

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Extend the existing collection through the shared child writer, preserving every old entry.
fn append_collection(
    package: &Package,
    out: &mut Changes,
    part: &str,
    root: &str,
    name: &str,
    entry: &[u8],
    before: &[&str],
) -> Result<(), SaveRefusal> {
    let xml = super::parts::current_part(package, out, part, b"")?;
    let mut reader = Reader::new(&xml);
    let (_, root_span) = reader.root(root)?;
    let root_tag = RawTag::parse(&xml.bytes()[root_span.0..root_span.1]);
    let mut children = Vec::new();
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) => {
                let end = reader.element_end()?;
                if e.name.is(M, name) {
                    let mut child = RawTag::parse(&xml.bytes()[span.0..span.1])
                        .with_inherited_namespaces(&root_tag);
                    child.extend_from_slice(&xml.bytes()[span.1..end]);
                    children.push(child);
                }
            }
            (XmlEvent::End(_), _) => break,
            _ => {}
        }
    }
    reader.end()?;
    if children.len() > 1 {
        return Err(bad(part, "Duplicate pivot collections cannot be extended"));
    }
    let bytes = if let Some(bytes) = children.first() {
        let container = XmlPart::new(part.into(), bytes.clone(), crate::xml::XmlLimits::default());
        super::parts::append_root(&container, entry)?
    } else {
        let mut bytes = format!("<{name} xmlns=\"{M}\">").into_bytes();
        bytes.extend(entry);
        bytes.extend(format!("</{name}>").as_bytes());
        bytes
    };
    let bytes = super::parts::root_child(&xml, root, name, &bytes, before)?;
    super::parts::put_part(package, out, part, bytes);
    Ok(())
}
fn fresh_cache(cache: &PivotCache, records_id: Option<&str>) -> Result<Vec<u8>, SaveRefusal> {
    let mut out = format!("<pivotCacheDefinition xmlns=\"{M}\" xmlns:r=\"{REL}\"").into_bytes();
    if let Some(records_id) = records_id {
        let snapshot = cache
            .snapshot
            .as_ref()
            .ok_or_else(|| bad(&cache.part, "A new cache needs actual source records"))?;
        attr("r:id", records_id, &mut out);
        attr("recordCount", &snapshot.records.len().to_string(), &mut out);
    }
    attrs(
        &BTreeMap::from([
            ("saveData".into(), u8::from(records_id.is_some()).to_string()),
            ("refreshOnLoad".into(), if matches!(cache.attributes.get("refreshOnLoad").map(String::as_str),
                Some("1" | "true")) { "1" } else { "0" }.into()),
            ("createdVersion".into(), "6".into()),
            ("refreshedVersion".into(), "6".into()),
            ("minRefreshableVersion".into(), "3".into()),
        ]),
        &mut out,
    );
    if let Some(user) = cache.attributes.get("refreshedBy") { string_attr("refreshedBy", user, &mut out); }
    if let Some(date) = cache.attributes.get("refreshedDate") { attr("refreshedDate", date, &mut out); }
    if matches!(cache.attributes.get("enableRefresh").map(String::as_str), Some("0" | "false")) {
        attr("enableRefresh", "0", &mut out);
    }
    if let Some(limit) = cache.attributes.get("missingItemsLimit") { attr("missingItemsLimit", limit, &mut out); }
    out.extend(b"><cacheSource type=\"worksheet\"><worksheetSource");
    if let (Some(sheet), Some(range)) = (&cache.source_sheet, &cache.source_range) {
        string_attr("sheet", sheet, &mut out);
        attr("ref", range, &mut out);
    } else if let Some(name) = &cache.source_name {
        string_attr("name", name, &mut out);
        if let Some(sheet) = &cache.source_sheet { string_attr("sheet", sheet, &mut out); }
    } else {
        return Err(bad(&cache.part, "New pivots need an explicit worksheet source"));
    }
    out.extend(b"/></cacheSource>");
    out.extend(cache_fields(cache)?);
    out.extend(calculated_items(cache));
    out.extend(b"</pivotCacheDefinition>");
    Ok(out)
}

/// Serialize a legacy source cache through the same definition and record writers used on save.
pub(crate) fn legacy_cache_parts(cache: &PivotCache) -> Result<(Vec<u8>, Option<Vec<u8>>), SaveRefusal> {
    let Some(part) = cache.records_part.as_deref() else {
        return Ok((fresh_cache(cache, None)?, None));
    };
    let definition = fresh_cache(cache, Some("rId1"))?;
    let empty = XmlPart::new(part.into(), format!("<pivotCacheRecords xmlns=\"{M}\" count=\"0\"/>").into_bytes(), crate::xml::XmlLimits::default());
    Ok((definition, Some(records(&empty, cache)?)))
}
fn style_info(table: &PivotTable) -> Vec<u8> {
    let Some(style) = &table.style else { return Vec::new() };
    let mut out = format!("<pivotTableStyleInfo xmlns=\"{M}\"").into_bytes();
    let mut settings = style.attributes.clone();
    let name = settings.remove("name");
    attrs(&settings, &mut out);
    if let Some(name) = name {
        string_attr("name", &name, &mut out);
    }
    out.extend_from_slice(b"/>");
    out
}
fn fresh_table(table: &PivotTable) -> Vec<u8> {
    let mut out = format!("<pivotTableDefinition xmlns=\"{M}\"").into_bytes();
    let mut a = table.attributes.clone();
    a.remove("name");
    attrs(&a, &mut out);
    string_attr("name", &table.name, &mut out);
    out.push(b'>');
    out.extend(location(table));
    out.extend(fields(table));
    if !table.row_fields.is_empty() {
        out.extend(axis_fields("rowFields", &table.row_fields));
    }
    out.extend(row_items(table));
    if !table.column_fields.is_empty() {
        out.extend(axis_fields("colFields", &table.column_fields));
    }
    if !table.col_items.is_empty() {
        out.extend(col_items(table));
    }
    out.extend(page_fields(&table.page_fields));
    out.extend(data_fields(table));
    out.extend(style_info(table));
    out.extend(filters(table));
    out.extend(b"</pivotTableDefinition>");
    out
}
fn add_new<S: Borrow<crate::load::LoadedSheet>>(
    package: &Package,
    before: &PivotState,
    after: &PivotState,
    out: &mut Changes,
    workbook: &str,
    sheets: &[S],
    used: &dyn Fn(&PivotCache) -> bool,
) -> Result<(), SaveRefusal> {
    use super::parts;
    for (id, cache) in after
        .caches
        .caches
        .iter()
        .filter(|(id, cache)| !before.caches.caches.contains_key(id) && used(cache))
    {
        if package.part(&cache.part).is_some() {
            return Err(bad(&cache.part, "The new cache part name is already used"));
        }
        let records_part = cache
            .records_part
            .as_deref()
            .ok_or_else(|| bad(&cache.part, "A new cache needs a records part"))?;
        if package.part(records_part).is_some() {
            return Err(bad(
                records_part,
                "The new records part name is already used",
            ));
        }
        let record_id = parts::ensure_relationship(
            package,
            out,
            &cache.part,
            &format!("{REL}/pivotCacheRecords"),
            records_part,
        )?;
        parts::put_part(package, out, &cache.part, fresh_cache(cache, Some(&record_id))?);
        let empty = XmlPart::new(
            records_part.into(),
            format!("<pivotCacheRecords xmlns=\"{M}\" count=\"0\"/>").into_bytes(),
            crate::xml::XmlLimits::default(),
        );
        parts::put_part(package, out, records_part, records(&empty, cache)?);
        parts::ensure_content_type(
            package,
            out,
            &cache.part,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml",
        )?;
        parts::ensure_content_type(
            package,
            out,
            records_part,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml",
        )?;
        let rel = parts::ensure_relationship(
            package,
            out,
            workbook,
            &format!("{REL}/pivotCacheDefinition"),
            &cache.part,
        )?;
        let mut entry =
            format!("<pivotCache xmlns=\"{M}\" xmlns:r=\"{REL}\" cacheId=\"{id}\"").into_bytes();
        attr("r:id", &rel, &mut entry);
        entry.extend(b"/>");
        append_collection(
            package,
            out,
            workbook,
            "workbook",
            "pivotCaches",
            &entry,
            &[
                "smartTagPr",
                "smartTagTypes",
                "webPublishing",
                "fileRecoveryPr",
                "webPublishObjects",
                "extLst",
            ],
        )?;
    }
    for table in after
        .tables()
        .filter(|table| !before.tables().any(|old| old.part == table.part))
    {
        let source = sheets
            .iter()
            .map(Borrow::borrow)
            .find(|s| s.id() == table.area.sheet())
            .ok_or_else(|| bad(&table.part, "The destination worksheet is unavailable"))?;
        if sheets
            .iter()
            .map(Borrow::borrow)
            .filter(|s| s.part().name() == source.part().name())
            .count()
            != 1
            || package.part(&table.part).is_some()
        {
            return Err(bad(
                &table.part,
                "A pivot definition or destination part is shared",
            ));
        }
        let cache = after
            .caches
            .caches
            .get(&table.cache_id)
            .ok_or_else(|| bad(&table.part, "The new pivot cache is unavailable"))?;
        // Use the engine's same layout validation; the codec only writes neutral definitions.
        // Host/engine already validated the layout and the actual source snapshot.
        if cache.snapshot.is_none() {
            return Err(bad(&table.part, "The new pivot cache has no records"));
        }
        parts::put_part(package, out, &table.part, fresh_table(table));
        parts::ensure_relationship(
            package,
            out,
            &table.part,
            &format!("{REL}/pivotCacheDefinition"),
            &cache.part,
        )?;
        parts::ensure_content_type(
            package,
            out,
            &table.part,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml",
        )?;
        let sheet = source.part().name();
        let rel = parts::ensure_relationship(
            package,
            out,
            sheet,
            &format!("{REL}/pivotTable"),
            &table.part,
        )?;
        // Worksheet-to-pivot links are implicit relationships; SpreadsheetML has no pivotParts child.
        let _ = rel;
    }
    Ok(())
}

#[cfg(test)]
mod date_flags {
    use super::*;
    /// UI30 P11: Excel refused a refreshed cache whose date items were flagged as non-dates
    /// (it opened once the flags were Excel's: containsDate with minDate and maxDate).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn date_items_are_flagged_as_dates() {
        let field = PivotCacheField {
            name: "Month".into(),
            shared_items: None,
            group: None,
            unused_items: Vec::new(),
            formula_items: Vec::new(),
            items: vec![
                PivotItem::Date("2024-02-15T00:00:00".into()),
                PivotItem::Date("2024-01-15T00:00:00".into()),
            ],
            attributes: BTreeMap::new(),
        };
        let cache = PivotCache {
            id: 1,
            part: String::new(),
            records_part: None,
            record_count: None,
            source_type: "worksheet".into(),
            source_connection_id: None,
            source_sheet: None,
            source_range: None,
            source_name: None,
            source_part: None,
            fields: vec![field],
            calculated_items: Vec::new(),
            attributes: BTreeMap::new(),
            unsupported: Vec::new(),
            slicer_id: None,
            snapshot: None,
        };
        let xml = String::from_utf8(cache_fields(&cache).unwrap()).unwrap();
        assert!(xml.contains(r#"containsDate="1""#), "{xml}");
        assert!(xml.contains(r#"containsNonDate="0""#), "{xml}");
        assert!(xml.contains(r#"containsNumber="0""#), "{xml}");
        assert!(xml.contains(r#"containsMixedTypes="0""#), "{xml}");
        assert!(xml.contains(r#"minDate="2024-01-15T00:00:00""#), "{xml}");
        // Excel writes the day after the last whole date (calc-host tests/fixtures/pivot/filters).
        assert!(xml.contains(r#"maxDate="2024-02-16T00:00:00""#), "{xml}");
    }
}
