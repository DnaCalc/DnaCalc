//! Authored table parts share the package, relationship and child-element writer.
use super::{
    SaveRefusal,
    author::Changes,
    parts,
    reader::Reader,
    text::{RawTag, Splice, xstring_attribute},
};
use crate::{
    load::{LoadedSheet, MAIN_NAMESPACE, tables::{WORDS_EXT, X14}},
    opc::Package,
    xml::{XmlEvent, XmlLimits, XmlPart},
};
use calc_doc_model::{ModelRoot, SortedKey, Table, TableSource};
use std::{borrow::Cow, collections::BTreeSet};
const TABLE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/table";
const REL_ATTR: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
fn area(a: calc_doc_model::value::GridArea) -> String {
    format!(
        "{}:{}",
        super::text::a1(a.first().row(), a.first().column()),
        super::text::a1(a.last().row(), a.last().column())
    )
}
fn root(xml: &XmlPart, table: &Table, empty: bool) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let (_, span) = reader.root("table")?;
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let id = table.id.to_string();
    let reference = area(table.area);
    let header = table.header_rows.to_string();
    let total = table.totals_rows.to_string();
    let tag = tag.rebuilt(
        &[
            ("id", Some(&id)),
            ("ref", Some(&reference)),
            ("headerRowCount", Some(&header)),
            ("totalsRowCount", Some(&total)),
            ("insertRow", empty.then_some("1")),
            (
                "totalsRowShown",
                Some(if table.totals_rows > 0 { "1" } else { "0" }),
            ),
        ],
        tag.is_empty(),
    );
    let tag = RawTag::parse(&tag).rebuilt_xstring(
        "name",
        &table.name.encode_utf16().collect::<Vec<_>>(),
        false,
    );
    let tag = RawTag::parse(&tag).rebuilt_xstring(
        "displayName",
        &table.display_name.encode_utf16().collect::<Vec<_>>(),
        false,
    );
    let tag = if table.words.comment.is_empty() {
        let tag = RawTag::parse(&tag);
        tag.rebuilt(&[("comment", None)], tag.is_empty())
    } else {
        RawTag::parse(&tag).rebuilt_xstring("comment", &table.words.comment.encode_utf16().collect::<Vec<_>>(), false)
    };
    let mut splice = Splice::new(xml.bytes());
    splice.replace(span, &tag);
    Ok(splice.finish())
}
/// The record of the table's last sort; nothing where there is none.
fn sort_state(table: &Table) -> Vec<u8> {
    let (first, last) = (table.area.first(), table.area.last());
    let (top, bottom) = (first.row() + table.header_rows, last.row() - table.totals_rows);
    if table.sorted.is_empty() || top > bottom || !table.sorted.iter().all(SortedKey::in_files) {
        return Vec::new();
    }
    let body = |from: u32, to: u32| format!("{}:{}", super::text::a1(top, from), super::text::a1(bottom, to));
    let case = super::filter::sort_case(&table.sorted);
    let mut out = format!("<sortState xmlns=\"{MAIN_NAMESPACE}\" ref=\"{}\"{case}>", body(first.column(), last.column())).into_bytes();
    for key in &table.sorted {
        let column = first.column() + key.column;
        super::filter::sort_condition("", key, &body(column, column), &mut out);
    }
    out.extend(b"</sortState>");
    out
}
/// The record of a sort that the model doesn't hold (of columns, or in a way that isn't known), for the place and the
/// columns that `table` has now: a key follows its column, and goes with it. `xml` is the part with the old place `was`.
fn kept_sort_state(xml: &XmlPart, was: &str, table: &Table) -> Result<Vec<u8>, SaveRefusal> {
    let source = |xml: &XmlPart, name: &str| super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, name));
    let record = |bytes: Vec<u8>, name: &str| -> Result<(XmlPart, crate::xml::XmlElement, (usize, usize)), SaveRefusal> {
        let part = XmlPart::new("table-sort.xml".into(), bytes, XmlLimits::default());
        let (element, span) = Reader::new(&part).root(name)?;
        Ok((part, element, span))
    };
    let Some(state) = source(xml, "sortState")?.into_iter().next() else { return Ok(Vec::new()) };
    let (first, last) = (table.area.first(), table.area.last());
    let (top, bottom) = (first.row() + table.header_rows, last.row() - table.totals_rows);
    let columns_were = source(xml, "tableColumn")?.into_iter()
        .map(|column| Ok(record(column, "tableColumn")?.1.attribute("id").and_then(|id| id.parse::<u32>().ok())))
        .collect::<Result<Vec<_>, SaveRefusal>>()?;
    let Some((_, left, _, _)) = crate::load::address::area(was).filter(|_| top <= bottom) else { return Ok(Vec::new()) };
    let (state, about, _) = record(state, "sortState")?;
    if matches!(about.attribute("columnSort"), Some("1" | "true")) {
        return Ok(Vec::new());
    }
    let body = |from: u32, to: u32| format!("{}:{}", super::text::a1(top, from), super::text::a1(bottom, to));
    let mut keys = Vec::new();
    for key in source(&state, "sortCondition")? {
        let (key, about, span) = record(key, "sortCondition")?;
        let column = about.attribute("ref").and_then(crate::load::address::area)
            .filter(|(_, from, _, to)| from == to)
            .and_then(|(_, column, _, _)| *columns_were.get(column.checked_sub(left)? as usize)?)
            .and_then(|id| table.column_ids.iter().position(|held| *held == id));
        let Some(column) = column else { continue };
        let column = first.column() + column as u32;
        let tag = RawTag::parse(&key.bytes()[span.0..span.1]);
        let mut splice = Splice::new(key.bytes());
        splice.replace(span, &tag.rebuilt(&[("ref", Some(&body(column, column)))], tag.is_empty()));
        keys.extend(splice.finish());
    }
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let state = state.with_bytes(parts::root_child(&state, "sortState", "sortCondition", &keys, &["extLst"])?);
    let (_, span) = Reader::new(&state).root("sortState")?;
    let mut splice = Splice::new(state.bytes());
    splice.replace(span, &RawTag::parse(&state.bytes()[span.0..span.1]).rebuilt(&[("ref", Some(&body(first.column(), last.column())))], false));
    Ok(splice.finish())
}

/// The formula of each column with a `custom` total.
fn totals_formulas(table: &Table, model: &ModelRoot) -> Vec<Option<String>> {
    (0..table.columns.len()).map(|index| model.totals_formula(table, index)).collect()
}

/// The `tableColumn` `part` with `source` in its child `name`, or without that child.
fn formula_child(part: &XmlPart, name: &str, source: Option<&str>, after: &[&str], model: &ModelRoot, sheet: calc_doc_model::value::SheetId) -> Result<Vec<u8>, SaveRefusal> {
    let old = super::reader::element_sources(part, |e| e.name.is(MAIN_NAMESPACE, name))?;
    let mut formula = Vec::new();
    let Some(source) = source else {
        if old.is_empty() {
            return Ok(part.bytes().to_vec());
        }
        return parts::root_child(part, "tableColumn", name, &formula, after);
    };
    // Retain untouched source attributes; authored columns use the same text escaping as ordinary formula elements.
    let raw = old
        .first()
        .map(|bytes| {
            let xml = XmlPart::new("column-formula.xml".into(), bytes.clone(), XmlLimits::default());
            let mut r = Reader::new(&xml);
            r.root(name).map(|(_, span)| RawTag::parse(&xml.bytes()[span.0..span.1]).rebuilt(&[], false))
        })
        .transpose()?;
    formula.extend(raw.unwrap_or_else(|| format!("<{name} xmlns=\"{MAIN_NAMESPACE}\">").into_bytes()));
    let tag = RawTag::parse(&formula).qualified_name().to_vec();
    let invalid = |detail: String| SaveRefusal::InvalidPart { part: part.name().into(), detail };
    let text = calc_doc_model::value::ExcelText::from_utf16_code_units(source.encode_utf16().collect());
    let input = calc_doc_model::FormulaText::new(text).map_err(|_| invalid("The formula of a table column is empty".into()))?;
    let form = super::file_form::file_form_on_sheet(&input, model, sheet)
        .map_err(|error| invalid(format!("The formula of a table column has no file form: {error:?}")))?;
    super::text::xstring(&form.text, &mut formula);
    // A source prefix can differ from the column's namespace prefix.
    formula.extend_from_slice(b"</");
    formula.extend(tag);
    formula.push(b'>');
    parts::root_child(part, "tableColumn", name, &formula, after)
}

/// The columns of `table` in its part `xml`. `opened` is the table as the file had it.
fn columns(xml: &XmlPart, opened: Option<&Table>, table: &Table, model: &ModelRoot) -> Result<Vec<u8>, SaveRefusal> {
    let records =
        super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, "tableColumn"))?;
    let mut used = BTreeSet::new();
    let mut record_ids: Vec<u32> = Vec::new();
    let mut record_names: Vec<Option<String>> = Vec::new();
    for record in &records {
        let part = XmlPart::new(
            "table-column.xml".into(),
            record.clone(),
            XmlLimits::default(),
        );
        let mut r = Reader::new(&part);
        let mut name = None;
        if let (XmlEvent::Start(e), _) = r.expect()? {
            let id = e.attribute("id").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            used.insert(id);
            record_ids.push(id);
            name = e.attribute("name").map(str::to_owned);
        }
        record_names.push(name);
    }
    // Each column keeps its own record, however it is called and wherever it stands now; where a file gives no id the
    // name tells.
    let mut taken = vec![false; records.len()];
    let mut record_for: Vec<Option<usize>> = table
        .column_ids
        .iter()
        .map(|&id| {
            let own = (0..records.len()).find(|&r| id != 0 && record_ids[r] == id && !taken[r])?;
            taken[own] = true;
            Some(own)
        })
        .collect();
    record_for.resize(table.columns.len(), None);
    let unnumbered = |index: usize| table.column_ids.get(index).is_none_or(|id| *id == 0);
    for (_, (name, record)) in table.columns.iter().zip(&mut record_for).enumerate().filter(|(index, (_, record))| unnumbered(*index) && record.is_none()) {
        *record = (0..records.len()).find(|&r| !taken[r] && record_names[r].as_deref() == Some(name.as_str()));
        if let Some(record) = *record {
            taken[record] = true;
        }
    }
    let totals = totals_formulas(table, model);
    let mut out = Vec::new();
    for (index, name) in table.columns.iter().enumerate() {
        // Past every id of the part, so that one that was given up is not used again.
        let own = table.column_ids.get(index).copied().filter(|id| *id != 0 && !used.contains(id));
        let fresh = own.or(used.last().map_or(Some(1), |last| last.checked_add(1)))
            .or_else(|| (1..=u32::MAX).find(|id| !used.contains(id)))
            .ok_or_else(|| SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail: "Table column IDs are exhausted".into(),
            })?;
        if record_for[index].is_none() {
            used.insert(fresh);
        }
        let default = format!("<tableColumn xmlns=\"{MAIN_NAMESPACE}\" id=\"{}\"/>", fresh);
        let bytes = record_for
            .get(index)
            .copied()
            .flatten()
            .and_then(|r| records.get(r))
            .map(Vec::as_slice)
            .unwrap_or(default.as_bytes());
        let part = XmlPart::new(
            "table-column.xml".into(),
            bytes.to_vec(),
            XmlLimits::default(),
        );
        let mut reader = Reader::new(&part);
        let (_, span) = reader.root("tableColumn")?;
        let tag = RawTag::parse(&part.bytes()[span.0..span.1]);
        let function = table.totals_functions.get(index).and_then(|v| v.as_deref());
        let format = table.column_formats.get(index).copied().flatten().map(|id| id.to_string());
        let tag = tag.rebuilt(
            &[
                ("totalsRowFunction", function),
                (
                    "totalsRowLabel",
                    table.totals_labels.get(index).and_then(|v| v.as_deref()),
                ),
                ("dataDxfId", format.as_deref()),
            ],
            tag.is_empty(),
        );
        let tag = if let Some(label) = table.totals_labels.get(index).and_then(|v| v.as_deref()) {
            RawTag::parse(&tag).rebuilt_xstring(
                "totalsRowLabel",
                &label.encode_utf16().collect::<Vec<_>>(),
                RawTag::parse(&tag).is_empty(),
            )
        } else {
            tag
        };
        let tag = RawTag::parse(&tag).rebuilt_xstring(
            "name",
            &name.encode_utf16().collect::<Vec<_>>(),
            RawTag::parse(&tag).is_empty(),
        );
        let mut splice = Splice::new(part.bytes());
        splice.replace(span, &tag);
        let bytes = splice.finish();
        let part = part.with_bytes(bytes);
        let calculated = table.column_formulas.get(index).and_then(Option::as_deref);
        let part = part.with_bytes(formula_child(&part, "calculatedColumnFormula", calculated, &["totalsRowFormula", "xmlColumnPr", "extLst"], model, table.sheet)?);
        let total = totals.get(index).and_then(Option::as_deref);
        out.extend(formula_child(&part, "totalsRowFormula", total, &["xmlColumnPr", "extLst"], model, table.sheet)?);
    }
    let old = super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, "tableColumns"))?
        .into_iter()
        .next();
    let empty = format!("<tableColumns xmlns=\"{MAIN_NAMESPACE}\"/>");
    let container = XmlPart::new(
        "table-columns.xml".into(),
        old.unwrap_or_else(|| empty.into_bytes()),
        XmlLimits::default(),
    );
    let updated = parts::root_child(&container, "tableColumns", "tableColumn", &out, &["extLst"])?;
    let container = container.with_bytes(updated);
    let mut reader = Reader::new(&container);
    let (_, span) = reader.root("tableColumns")?;
    let tag = RawTag::parse(&container.bytes()[span.0..span.1]);
    let count = table.columns.len().to_string();
    let mut splice = Splice::new(container.bytes());
    splice.replace(
        span,
        &tag.rebuilt(&[("count", Some(&count))], tag.is_empty()),
    );
    Ok(splice.finish())
}
/// The fields of the query that fills `table`, whose part is now `xml`, follow the table's columns: a column that the
/// person added is a field without data (`dataBound="0"`), and the name of a field that lost its column stands among the
/// deleted ones, so that a refresh doesn't bring it back (ECMA-376 18.12.2 to 18.12.6). Returns the table's part, whose
/// new columns name their fields.
fn query_fields(package: &Package, out: &mut Changes, xml: &XmlPart, table: &Table) -> Result<Vec<u8>, SaveRefusal> {
    let source = |xml: &XmlPart, name: &str| super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, name));
    let record = |bytes: Vec<u8>, name: &str| -> Result<(XmlPart, crate::xml::XmlElement, (usize, usize)), SaveRefusal> {
        let part = XmlPart::new("query-record.xml".into(), bytes, XmlLimits::default());
        let (element, span) = Reader::new(&part).root(name)?;
        Ok((part, element, span))
    };
    let query = package.relationships_of(Some(&table.part)).and_then(|related| {
        related.items().iter().find(|item| item.kind.ends_with("/queryTable"))?.resolved.clone()
    });
    let Some(query) = query.filter(|query| package.part(query).is_some()) else { return Ok(xml.bytes().to_vec()) };
    let part = parts::current_part(package, out, &query, b"")?;
    // A query that was never run lists no fields.
    let Some(refresh) = source(&part, "queryTableRefresh")?.into_iter().next() else { return Ok(xml.bytes().to_vec()) };
    let (refresh, about, _) = record(refresh, "queryTableRefresh")?;
    let mut fields = Vec::new();
    for bytes in source(&refresh, "queryTableField")? {
        let (_, field, _) = record(bytes.clone(), "queryTableField")?;
        fields.push((field.attribute("id").and_then(|id| id.parse::<u32>().ok()).unwrap_or(0), field, bytes));
    }
    let unbound = |field: &crate::xml::XmlElement| matches!(field.attribute("dataBound"), Some("0" | "false"));
    let mut used: BTreeSet<u32> = fields.iter().map(|(id, ..)| *id).collect();
    let last = used.last().copied().unwrap_or(0);
    let mut next = about.attribute("nextId").and_then(|id| id.parse::<u32>().ok()).unwrap_or(1).max(last.saturating_add(1));
    let (mut columns, mut listed, mut own) = (Vec::new(), Vec::new(), Vec::new());
    for bytes in source(xml, "tableColumn")? {
        let (column, element, span) = record(bytes, "tableColumn")?;
        let held = element.attribute("queryTableFieldId").and_then(|id| id.parse::<u32>().ok());
        if let Some(place) = held.and_then(|held| fields.iter().position(|(id, ..)| *id == held)) {
            let (_, field, bytes) = fields.remove(place);
            own.push(unbound(&field));
            listed.extend(bytes);
            columns.extend(column.bytes());
            continue;
        }
        let field = Some(next).filter(|id| !used.contains(id)).or_else(|| (1..=u32::MAX).find(|id| !used.contains(id)))
            .ok_or_else(|| SaveRefusal::InvalidPart { part: query.clone(), detail: "Query field IDs are exhausted".into() })?;
        own.push(true);
        used.insert(field);
        next = next.max(field.saturating_add(1));
        let (id, field) = (element.attribute("id").unwrap_or_default().to_owned(), field.to_string());
        listed.extend(format!("<queryTableField xmlns=\"{MAIN_NAMESPACE}\" id=\"{field}\" dataBound=\"0\" tableColumnId=\"{id}\"/>").into_bytes());
        let tag = RawTag::parse(&column.bytes()[span.0..span.1]);
        let tag = tag.rebuilt(&[("uniqueName", Some(&id)), ("queryTableFieldId", Some(&field))], tag.is_empty());
        let mut splice = Splice::new(column.bytes());
        splice.replace(span, &tag);
        columns.extend(splice.finish());
    }
    let count = |opening: &str, count: usize, body: &[u8]| {
        [format!("<{opening} xmlns=\"{MAIN_NAMESPACE}\" count=\"{count}\">").as_bytes(), body, format!("</{opening}>").as_bytes()].concat()
    };
    let mut deleted = source(&refresh, "deletedField")?;
    for (_, field, _) in &fields {
        if let Some(name) = field.attribute("name").filter(|_| !unbound(field)) {
            let mut bytes = format!("<deletedField xmlns=\"{MAIN_NAMESPACE}\" name=").into_bytes();
            xstring_attribute(&name.encode_utf16().collect::<Vec<_>>(), &mut bytes);
            bytes.extend(b"/>");
            deleted.push(bytes);
        }
    }
    let refresh = refresh.with_bytes(parts::root_child(&refresh, "queryTableRefresh", "queryTableFields",
        &count("queryTableFields", table.columns.len(), &listed), &["queryTableDeletedFields", "sortState", "extLst"])?);
    let deleted = if deleted.is_empty() { Vec::new() } else { count("queryTableDeletedFields", deleted.len(), &deleted.concat()) };
    let refresh = refresh.with_bytes(parts::root_child(&refresh, "queryTableRefresh", "queryTableDeletedFields", &deleted, &["sortState", "extLst"])?);
    let (_, span) = Reader::new(&refresh).root("queryTableRefresh")?;
    let mut splice = Splice::new(refresh.bytes());
    // The person's own columns on either side of the query's (Excel 16.0.20625, table-query.tsv).
    let side = |count: usize| (0 < count && count < own.len()).then(|| count.to_string());
    let left = side(own.iter().take_while(|own| **own).count());
    let right = side(own.iter().rev().take_while(|own| **own).count());
    splice.replace(span, &RawTag::parse(&refresh.bytes()[span.0..span.1]).rebuilt(&[
        ("nextId", Some(&next.to_string())),
        ("unboundColumnsLeft", left.as_deref()),
        ("unboundColumnsRight", right.as_deref()),
    ], false));
    let written = parts::root_child(&part, "queryTable", "queryTableRefresh", &splice.finish(), &["extLst"])?;
    parts::put_part(package, out, &query, written);
    let container = source(xml, "tableColumns")?.into_iter().next().unwrap_or_default();
    let (container, ..) = record(container, "tableColumns")?;
    let container = parts::root_child(&container, "tableColumns", "tableColumn", &columns, &["extLst"])?;
    parts::root_child(xml, "table", "tableColumns", &container, &["tableStyleInfo", "extLst"])
}
/// The table as one that no query fills. The query's part goes.
fn without_query(package: &Package, out: &mut Changes, xml: &XmlPart, part: &str) -> Result<Vec<u8>, SaveRefusal> {
    let links: Vec<_> = package.relationships_of(Some(part)).into_iter().flat_map(|links| links.items())
        .filter(|link| crate::queries::is_query(link)).cloned().collect();
    parts::remove_relationship_ids(package, out, part, &links.iter().map(|link| link.id.clone()).collect())?;
    for gone in links.iter().filter_map(|link| link.resolved.as_ref()) {
        super::controls_edit::remove_part(package, out, gone)?;
    }
    let mut splice = Splice::new(xml.bytes());
    let mut reader = Reader::new(xml);
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(element) = event else { continue };
        let gone: &[(&str, Option<&str>)] = match element.name.local.as_str() {
            "table" => &[("tableType", None), ("connectionId", None)],
            "tableColumn" => &[("queryTableFieldId", None)],
            _ => continue,
        };
        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
        splice.replace(span, &tag.rebuilt(gone, tag.is_empty()));
    }
    Ok(splice.finish())
}

/// The table's extensions with its alternative text; the others stay as they are.
fn extensions(xml: &XmlPart, table: &Table) -> Result<Vec<u8>, SaveRefusal> {
    let is_words = |e: &crate::xml::XmlElement| e.attribute("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(WORDS_EXT));
    let mut body = super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, "ext") && !is_words(e))?.concat();
    if !table.words.title.is_empty() || !table.words.description.is_empty() {
        body.extend_from_slice(format!("<ext uri=\"{WORDS_EXT}\" xmlns:x14=\"{X14}\"><x14:table").as_bytes());
        for (name, text) in [("altText", &table.words.title), ("altTextSummary", &table.words.description)] {
            if !text.is_empty() {
                body.extend_from_slice(format!(" {name}=").as_bytes());
                xstring_attribute(&text.encode_utf16().collect::<Vec<_>>(), &mut body);
            }
        }
        body.extend_from_slice(b"/></ext>");
    }
    Ok(if body.is_empty() { body } else { [&format!("<extLst xmlns=\"{MAIN_NAMESPACE}\">").into_bytes()[..], &body, b"</extLst>"].concat() })
}
fn style(xml: &XmlPart, table: &Table) -> Result<Vec<u8>, SaveRefusal> {
    let old = super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, "tableStyleInfo"))?
        .into_iter()
        .next();
    let empty = format!("<tableStyleInfo xmlns=\"{MAIN_NAMESPACE}\"/>");
    let bytes = old.as_deref().unwrap_or(empty.as_bytes());
    let part = XmlPart::new(
        "table-style.xml".into(),
        bytes.to_vec(),
        XmlLimits::default(),
    );
    let mut r = Reader::new(&part);
    let (_, span) = r.root("tableStyleInfo")?;
    let tag = RawTag::parse(&part.bytes()[span.0..span.1]);
    let s = &table.style;
    let changes = [
        ("name", s.name.as_deref()),
        (
            "showFirstColumn",
            Some(if s.first_column { "1" } else { "0" }),
        ),
        (
            "showLastColumn",
            Some(if s.last_column { "1" } else { "0" }),
        ),
        (
            "showRowStripes",
            Some(if s.row_stripes { "1" } else { "0" }),
        ),
        (
            "showColumnStripes",
            Some(if s.column_stripes { "1" } else { "0" }),
        ),
    ];
    let mut splice = Splice::new(part.bytes());
    splice.replace(span, &tag.rebuilt(&changes, tag.is_empty()));
    Ok(splice.finish())
}
pub(super) fn finish(
    package: &Package,
    workbook: &str,
    sheets: &[Cow<'_, LoadedSheet>],
    base: &ModelRoot,
    model: &ModelRoot,
    shifted: &dyn Fn(calc_doc_model::value::SheetId) -> bool,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    for table in model.definitions().tables() {
        let old = base
            .definitions()
            .tables()
            .iter()
            .find(|t| t.part == table.part);
        let visibility_changed =
            base.definitions().axis_layouts() != model.definitions().axis_layouts();
        // A total's own formula follows the cells it reads, also where nothing else of the table changes.
        let totals_changed = old.is_some_and(|t| totals_formulas(t, base) != totals_formulas(table, model));
        let filled = old.is_some_and(|t| base.table_is_empty(t) != model.table_is_empty(table));
        let shifted = shifted(table.sheet);
        if old == Some(table)
            && !shifted
            && !totals_changed
            && !filled
            && (!visibility_changed || table.filter.as_ref().is_none_or(|f| f.unsupported))
        {
            continue;
        }
        let empty =
            format!("<table xmlns=\"{MAIN_NAMESPACE}\"><tableColumns count=\"0\"/></table>");
        let mut xml = parts::current_part(package, out, &table.part, empty.as_bytes())?;
        // The range of the last sort followed the rows and columns, but not another change of the table's place.
        let placed = area(table.area);
        let mut reader = Reader::new(&xml);
        let was = reader.root("table")?.0.attribute("ref").unwrap_or_default().to_owned();
        let stale = !was.is_empty() && was != placed;
        xml = xml.with_bytes(root(&xml, table, model.table_is_empty(table))?);
        if stale || old.is_none_or(|t| t.sorted != table.sorted || t.column_ids != table.column_ids) {
            let kept = table.sorted.is_empty() && old.is_some_and(|t| t.sorted.is_empty());
            let sort = if kept { kept_sort_state(&xml, &was, table)? } else { sort_state(table) };
            xml = xml.with_bytes(parts::root_child(&xml, "table", "sortState", &sort, &["tableColumns", "tableStyleInfo", "extLst"])?);
        }
        if totals_changed || old.is_none_or(|t| {
            t.columns != table.columns
                || t.totals_functions != table.totals_functions
                || t.totals_labels != table.totals_labels
                || t.column_formulas != table.column_formulas
                || t.column_formats != table.column_formats
                || t.column_ids != table.column_ids
        }) {
            xml = xml.with_bytes(parts::root_child(
                &xml,
                "table",
                "tableColumns",
                &columns(&xml, old, table, model)?,
                &["tableStyleInfo", "extLst"],
            )?);
        }
        if !table.filter.as_ref().is_some_and(|f| f.unsupported)
            && (shifted || old.is_none_or(|t| t.filter != table.filter)
                || (visibility_changed && table.filter.is_some()))
        {
            let source =
                super::reader::element_sources(&xml, |e| e.name.is(MAIN_NAMESPACE, "autoFilter"))?
                    .into_iter()
                    .next();
            let body = if let Some(f) = &table.filter {
                super::filter::render_with_source("", f, model.definitions(), source.as_deref())?
            } else {
                Vec::new()
            };
            xml = xml.with_bytes(parts::root_child(
                &xml,
                "table",
                "autoFilter",
                &body,
                &["sortState", "tableColumns", "tableStyleInfo", "extLst"],
            )?);
        }
        if old.is_none_or(|t| t.style != table.style) {
            xml = xml.with_bytes(parts::root_child(
                &xml,
                "table",
                "tableStyleInfo",
                &style(&xml, table)?,
                &["extLst"],
            )?);
        }
        let words = |t: &Table| (t.words.title.clone(), t.words.description.clone());
        if old.map(words).unwrap_or_default() != words(table) {
            xml = xml.with_bytes(parts::root_child(&xml, "table", "extLst", &extensions(&xml, table)?, &[])?);
        }
        if matches!(table.source, Some(TableSource::Query { .. })) && old.is_none_or(|t| t.columns.len() != table.columns.len() || t.column_ids != table.column_ids) {
            xml = xml.with_bytes(query_fields(package, out, &xml, table)?);
        }
        if table.source.is_none() && old.is_some_and(|t| matches!(t.source, Some(TableSource::Query { .. }))) {
            xml = xml.with_bytes(without_query(package, out, &xml, &table.part)?);
        }
        parts::put_part(package, out, &table.part, xml.bytes().to_vec());
        parts::ensure_content_type(
            package,
            out,
            &table.part,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml",
        )?;
    }
    for sheet in sheets
        .iter()
        .filter(|s| model.sheet_by_id(s.id()).is_some())
    {
        let old = base
            .definitions()
            .tables()
            .iter()
            .filter(|t| t.sheet == sheet.id())
            .map(|t| t.part.as_str())
            .collect::<Vec<_>>();
        let current = model
            .definitions()
            .tables()
            .iter()
            .filter(|t| t.sheet == sheet.id())
            .collect::<Vec<_>>();
        if old == current.iter().map(|t| t.part.as_str()).collect::<Vec<_>>() {
            continue;
        }
        let mut ids = BTreeSet::new();
        let mut body = format!(
            "<tableParts xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\" count=\"{}\">",
            current.len()
        )
        .into_bytes();
        for table in current {
            let id = parts::ensure_relationship(
                package,
                out,
                sheet.part().name(),
                TABLE_REL,
                &table.part,
            )?;
            body.extend(b"<tablePart r:id=");
            xstring_attribute(&id.encode_utf16().collect::<Vec<_>>(), &mut body);
            body.extend(b"/>");
            ids.insert(id);
        }
        body.extend(b"</tableParts>");
        if ids.is_empty() {
            body.clear();
        }
        let xml = parts::current_part(
            package,
            out,
            sheet.part().name(),
            super::sheets::read_sheet(package, sheet.part().name())?.bytes(),
        )?;
        parts::put_part(
            package,
            out,
            sheet.part().name(),
            parts::worksheet_child(&xml, "tableParts", &body, &["extLst"])?,
        );
        let (parent, file) = sheet
            .part()
            .name()
            .rsplit_once('/')
            .unwrap_or(("", sheet.part().name()));
        let relname = format!("{parent}/_rels/{file}.rels")
            .trim_start_matches('/')
            .to_owned();
        let empty = format!(
            "<Relationships xmlns=\"{}\"/>",
            crate::opc::RELATIONSHIPS_NAMESPACE
        );
        let xml = parts::current_part(package, out, &relname, empty.as_bytes())?;
        let mut reader = Reader::new(&xml);
        let mut splice = Splice::new(xml.bytes());
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(e) = event
                && e.name
                    .is(crate::opc::RELATIONSHIPS_NAMESPACE, "Relationship")
                && e.attribute("Type") == Some(TABLE_REL)
                && !e.attribute("Id").is_some_and(|id| ids.contains(id))
            {
                let end = reader.element_end()?;
                splice.replace((span.0, end), &[]);
            }
        }
        parts::put_part(package, out, &relname, splice.finish());
    }
    let _ = workbook;
    Ok(())
}
