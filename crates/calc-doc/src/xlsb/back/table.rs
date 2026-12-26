//! A table's part: the inverse of [`parts::table`]. What the conversion does not carry (a filter's criteria, a column's
//! link to a query or an XML map, the alternative text) keeps its records.

use super::super::formula::{Origin, TableRef};
use super::super::parts::{self, Shared, TOTAL_FUNCTIONS};
use super::super::write::{Span, spans};
use super::filter;
use super::formulas::{Formulas, Place};
use super::sections::area;
use super::sheet::{parsed, put_formula};
use super::{Body, Node, Written};
use std::ops::Range;

const BEGIN_LIST: u16 = 343;
const END_LIST: u16 = 344;
const BEGIN_COLUMNS: u16 = 345;
const END_COLUMNS: u16 = 346;
const BEGIN_COLUMN: u16 = 347;
const END_COLUMN: u16 = 348;
const COLUMN_FORMULA: u16 = 351;
const TOTAL_FORMULA: u16 = 352;
const STYLE: u16 = 513;
const BEGIN_FILTER: u16 = 161;
const END_FILTER: u16 = 162;
const AC_BEGIN: u16 = 37;
const AC_END: u16 = 38;

const LOOKS: [&str; 3] = ["headerRowDxfId", "dataDxfId", "totalsRowDxfId"];
const BORDERS: [&str; 3] = ["tableBorderDxfId", "headerRowBorderDxfId", "totalsRowBorderDxfId"];
const STYLES: [&str; 3] = ["headerRowCellStyle", "dataCellStyle", "totalsRowCellStyle"];

struct Part<'a> {
    bytes: &'a [u8],
    spans: Vec<Span>,
}

impl<'a> Part<'a> {
    fn find(&self, kind: u16) -> Option<usize> {
        self.spans.iter().position(|span| span.kind == kind)
    }

    /// Where the alternate content that leads into the record starts, or the record itself.
    fn lead(&self, record: usize) -> usize {
        let mut first = record;
        while first > 0 && self.spans[first - 1].kind == AC_END {
            let begin = self.spans[..first].iter().rposition(|span| span.kind == AC_BEGIN);
            let Some(begin) = begin else { break };
            first = begin;
        }
        first
    }

    fn body(&self, at: usize) -> &'a [u8] {
        &self.bytes[self.spans[at].body..self.spans[at].end]
    }

    fn copy(&self, out: &mut Vec<u8>, records: Range<usize>) {
        if let (Some(first), Some(last)) = (self.spans.get(records.start), records.end.checked_sub(1)) {
            if last >= records.start {
                out.extend_from_slice(&self.bytes[first.start..self.spans[last].end]);
            }
        }
    }
}

/// What formulas name of a table: its id, its name and its columns.
pub(super) fn named(table: &Node) -> Written<(u32, TableRef)> {
    let text = |text: Option<&str>| String::from_utf16_lossy(&super::units(text.unwrap_or_default()));
    let columns = table.child("tableColumns").map_or(&[][..], |list| &list.children);
    let columns = columns.iter().map(|column| text(column.get("name"))).collect();
    let id = table.number("id")?.ok_or("a table without its id")?;
    Ok((id, TableRef { name: text(table.get("displayName")), columns, tab: None }))
}

pub(super) fn rewrite(part: &[u8], old: &[u8], new: &[u8], shared: &Shared) -> Written<Vec<u8>> {
    let held = Part { bytes: part, spans: spans(part)? };
    let (old, new) = (Node::document(old)?, Node::document(new)?);
    new.only(
        &[
            "id", "xr:uid", "name", "displayName", "comment", "ref", "tableType", "headerRowCount", "insertRow", "insertRowShift",
            "totalsRowCount", "totalsRowShown", "published", "headerRowDxfId", "dataDxfId", "totalsRowDxfId", "tableBorderDxfId",
            "headerRowBorderDxfId", "totalsRowBorderDxfId", "headerRowCellStyle", "dataCellStyle", "totalsRowCellStyle",
            "connectionId",
        ],
        &["autoFilter", "tableColumns", "tableStyleInfo"],
    )?;
    let missing = |kind: u16| format!("no record {kind}");
    let begin = held.find(BEGIN_LIST).ok_or_else(|| missing(BEGIN_LIST))?;
    let columns = held.find(BEGIN_COLUMNS).ok_or_else(|| missing(BEGIN_COLUMNS))?;
    let end_columns = held.find(END_COLUMNS).filter(|end| *end > columns).ok_or_else(|| missing(END_COLUMNS))?;
    let end = held.find(END_LIST).filter(|end| *end > end_columns).ok_or_else(|| missing(END_LIST))?;
    let formulas = Formulas { shared, sheet: None };

    let mut out = Vec::with_capacity(part.len() + 256);
    held.copy(&mut out, 0..begin);
    if old.attributes == new.attributes {
        held.copy(&mut out, begin..begin + 1);
    } else {
        out.extend(list(&new, Some(held.body(begin)))?);
    }
    let (before, after) = (ordered(&old)?, ordered(&new)?);
    let at = |id: u32| before.iter().position(|column| column.0 == id);

    // The filter, and what else is between the table's own record and its columns.
    let first_column = held.lead(columns);
    let filter_record = held.find(BEGIN_FILTER).filter(|filter| (begin..first_column).contains(filter));
    let filtered = filter_record.map(|filter| {
        let end = held.spans[filter..first_column].iter().position(|span| span.kind == END_FILTER).map(|end| filter + end);
        end.map(|end| (held.lead(filter), filter, end)).ok_or_else(|| missing(END_FILTER))
    });
    let filtered = filtered.transpose()?;
    match (new.child("autoFilter"), filtered) {
        (Some(node), Some((_, begin_filter, end_filter))) => {
            held.copy(&mut out, begin + 1..begin_filter);
            // A criterion names its column by its place.
            let moved = |place: u32| {
                let id = after.get(place as usize)?.0;
                at(id).map(|place| place as u32)
            };
            let records = filter::Held { part, spans: &held.spans, records: begin_filter..end_filter + 1 };
            filter::write(&mut out, node, old.child("autoFilter"), &records, &moved)?;
            held.copy(&mut out, end_filter + 1..first_column);
        }
        (Some(node), None) => {
            filter::write(&mut out, node, None, &filter::Held { part, spans: &held.spans, records: 0..0 }, &|_| None)?;
            held.copy(&mut out, begin + 1..first_column);
        }
        (None, Some((lead, _, end_filter))) => {
            held.copy(&mut out, begin + 1..lead);
            held.copy(&mut out, end_filter + 1..first_column);
        }
        (None, None) => held.copy(&mut out, begin + 1..first_column),
    }

    held.copy(&mut out, first_column..columns);
    out.extend(Body::default().u32(after.len() as u32).record(BEGIN_COLUMNS));
    let mut records = Vec::new();
    let mut from = columns + 1;
    for index in columns + 1..end_columns {
        if held.spans[index].kind == END_COLUMN {
            records.push(from..index + 1);
            from = index + 1;
        }
    }
    if records.len() != before.len() {
        return Err("the columns' records".to_owned());
    }
    for (id, node) in &after {
        let was = at(*id).map(|place| (before[place].1, records[place].clone()));
        match was {
            Some((was, records)) if was == *node => held.copy(&mut out, records),
            was => column(&mut out, node, &held, was.map(|was| was.1), &new, &formulas)?,
        }
    }
    let style = held.find(STYLE).filter(|style| (end_columns..end).contains(style));
    let same = old.child("tableStyleInfo") == new.child("tableStyleInfo");
    match (new.child("tableStyleInfo"), style) {
        _ if same => held.copy(&mut out, end_columns..held.spans.len()),
        (node, style) => {
            let place = style.unwrap_or(end_columns + 1);
            held.copy(&mut out, end_columns..place);
            if let Some(node) = node {
                out.extend(style_client(node, style.map(|style| held.body(style)))?);
            }
            held.copy(&mut out, place + usize::from(style.is_some())..held.spans.len());
        }
    }
    let again = parts::table("table", &out, shared).map_err(|error| error.to_string())?;
    let written = tidy(Node::document(&again)?);
    match written.difference(&tidy(new)) {
        None => Ok(out),
        Some(difference) => Err(difference),
    }
}

/// The columns with their ids.
fn ordered(table: &Node) -> Written<Vec<(u32, &Node)>> {
    let columns = table.child("tableColumns").ok_or("a table without its columns")?;
    columns.children.iter().map(|column| Ok((column.number("id")?.ok_or("a column without its id")?, column))).collect()
}

/// The BrtBeginList of the table; `held` is the one it had.
fn list(node: &Node, held: Option<&[u8]>) -> Written<Vec<u8>> {
    let mut body = Body::default();
    area(node.get("ref").unwrap_or_default())?.put(&mut body);
    body.u32(node.one_of("tableType", &["worksheet", "xml", "queryTable"])?.unwrap_or(0) as u32);
    body.u32(node.number("id")?.ok_or("a table without its id")?);
    body.u32(node.number("headerRowCount")?.unwrap_or(1)).u32(node.number("totalsRowCount")?.unwrap_or(0));
    // Of the switches, the one of a single mapped cell is not in the conversion.
    let mut flags = held.and_then(|held| held.get(32)).map_or(0, |flags| u32::from(flags & 2));
    for (name, bit, absent) in
        [("totalsRowShown", 0, true), ("insertRow", 2, false), ("insertRowShift", 3, false), ("published", 4, false)]
    {
        flags |= u32::from(node.flag(name, absent)) << bit;
    }
    body.u32(flags);
    for name in LOOKS.iter().chain(&BORDERS) {
        body.u32(node.number(name)?.unwrap_or(u32::MAX));
    }
    body.u32(node.number("connectionId")?.unwrap_or(0));
    let display = node.get("displayName").ok_or("a table without its name")?;
    body.wide(node.get("name").unwrap_or(display)).wide(display).wide(node.get("comment").unwrap_or_default());
    for name in STYLES {
        body.nullable(node.get(name));
    }
    Ok(body.record(BEGIN_LIST))
}

/// The records of a column that is new or changed; `records` are those it had.
fn column(
    out: &mut Vec<u8>,
    node: &Node,
    held: &Part<'_>,
    records: Option<Range<usize>>,
    table: &Node,
    formulas: &Formulas<'_>,
) -> Written<()> {
    let mut known = vec!["id", "name", "totalsRowFunction", "totalsRowLabel", "queryTableFieldId"];
    known.extend(LOOKS.iter().chain(&STYLES));
    node.only(&known, &["calculatedColumnFormula", "totalsRowFormula"])?;
    let records = records.unwrap_or(0..0);
    let find = |kind: u16| records.clone().find(|record| held.spans[*record].kind == kind);
    let begin = find(BEGIN_COLUMN);
    if let Some(begin) = begin {
        held.copy(out, records.start..begin);
    }
    let name = node.get("name").ok_or("a column without its name")?;
    let mut body = Body::default();
    body.u32(node.number("id")?.ok_or("a column without its id")?);
    body.u32(node.one_of("totalsRowFunction", &TOTAL_FUNCTIONS)?.unwrap_or(0) as u32);
    for name in LOOKS {
        body.u32(node.number(name)?.unwrap_or(u32::MAX));
    }
    // The query's field and the column's name in the source, which the conversion does not carry.
    let (field, source) = match begin.map(|begin| held.body(begin)) {
        Some(body) => {
            let field = body.get(20..24).ok_or("a short record")?;
            let count = u32::from_le_bytes(body.get(24..28).ok_or("a short record")?.try_into().expect("four bytes"));
            let size = if count == u32::MAX { 0 } else { u64::from(count) * 2 };
            let end = usize::try_from(28 + size).map_err(|_| "a short record")?;
            (u32::from_le_bytes(field.try_into().expect("four bytes")), body.get(24..end).ok_or("a short record")?)
        }
        None if matches!(table.get("tableType"), None | Some("worksheet")) => (0, &[0xFF; 4][..]),
        None => return Err("a new column of a table that is linked to a query".to_owned()),
    };
    body.u32(field).0.extend_from_slice(source);
    body.wide(name).nullable(node.get("totalsRowLabel"));
    for name in STYLES {
        body.nullable(node.get(name));
    }
    out.extend(body.record(BEGIN_COLUMN));
    for (name, kind) in [("calculatedColumnFormula", COLUMN_FORMULA), ("totalsRowFormula", TOTAL_FORMULA)] {
        let Some(formula) = node.child(name) else { continue };
        formula.only(&["array"], &[])?;
        let was = find(kind).map(|record| parsed(held.body(record).get(1..).unwrap_or_default())).transpose()?;
        let origin = Origin::default();
        let tokens = formulas.tokens(&formula.text, origin, was.as_ref().map(|was| (was, origin)), Place::Cell)?;
        let array = match find(kind) {
            Some(record) if formula.get("array").is_none() => held.body(record).first().copied().unwrap_or(0) & 2,
            _ => u8::from(formula.flag("array", false)) << 1,
        };
        let mut body = Body::default();
        body.u8(array);
        put_formula(&mut body, &tokens);
        out.extend(body.record(kind));
    }
    if let Some(begin) = begin {
        for record in begin + 1..records.end {
            if !matches!(held.spans[record].kind, COLUMN_FORMULA | TOTAL_FORMULA) {
                held.copy(out, record..record + 1);
            }
        }
    } else {
        out.extend(Body::default().record(END_COLUMN));
    }
    Ok(())
}

fn style_client(node: &Node, held: Option<&[u8]>) -> Written<Vec<u8>> {
    let switches = ["showFirstColumn", "showLastColumn", "showRowStripes", "showColumnStripes"];
    node.only(&["name", "showFirstColumn", "showLastColumn", "showRowStripes", "showColumnStripes"], &[])?;
    let mut flags = held.and_then(|held| held.get(..2)).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) & !0xF);
    for (bit, name) in switches.iter().enumerate() {
        flags |= u16::from(node.flag(name, false)) << bit;
    }
    let mut body = Body::default();
    body.u16(flags).nullable(node.get("name"));
    Ok(body.record(STYLE))
}

/// A table as the conversion says it: without what stands for a default, the ids of revisions and what the records
/// keep but the conversion leaves out.
fn tidy(mut node: Node) -> Node {
    if node.name == "autoFilter" {
        return filter::tidy(node);
    }
    let defaults: &[(&str, &str)] = match node.name.as_str() {
        "table" => &[
            ("tableType", "worksheet"), ("headerRowCount", "1"), ("insertRow", "0"), ("insertRowShift", "0"),
            ("totalsRowCount", "0"), ("totalsRowShown", "1"), ("published", "0"), ("comment", ""), ("connectionId", "0"),
        ],
        "tableColumn" => &[("totalsRowFunction", "none"), ("queryTableFieldId", "0")],
        "tableStyleInfo" => {
            &[("showFirstColumn", "0"), ("showLastColumn", "0"), ("showRowStripes", "0"), ("showColumnStripes", "0")]
        }
        _ => &[],
    };
    node.attributes.retain(|name, value| !defaults.contains(&(name.as_str(), value.as_str())));
    for name in ["xr:uid", "queryTableFieldId", "array", "count"] {
        node.attributes.remove(name);
    }
    if let Some(value) = node.attributes.get_mut("ref")
        && let Ok(area) = area(value)
    {
        *value = area.text();
    }
    if node.name == "table" && node.get("name").is_none() {
        let display = node.get("displayName").unwrap_or_default().to_owned();
        node.attributes.insert("name".to_owned(), display);
    }
    node.children = node.children.into_iter().map(tidy).collect();
    node
}
