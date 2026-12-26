//! A worksheet's tables (ListObjects): each table part its relationships name, read for its name,
//! display name, area, header and totals row counts and column names. The parts themselves stay
//! in the package as stored.

use super::{Events, LoadError, MAIN_NAMESPACE, address, read_xml, sheet::collapsed};
use crate::opc::{Package, TargetMode};
use crate::xml::XmlEvent;
use calc_doc_model::value::{CellKey, GridArea, SheetId};
use calc_doc_model::{Table, TableSource, TableStyle, TableWords};

/// The extension that holds a table's alternative text.
pub(crate) const WORDS_EXT: &str = "{504A1905-F514-4f6f-8877-14C23A59335A}";
pub(crate) const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";

pub(crate) const TABLE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/table";

/// A table's `headerRowCount` (1 when absent) or `totalsRowCount` (0 when absent).
fn count(events: &Events<'_>, value: Option<&str>, absent: u32) -> Result<u32, LoadError> {
    match value {
        None => Ok(absent),
        Some(text) => collapsed(text)
            .parse()
            .map_err(|_| events.invalid("a table whose row count is not a count")),
    }
}

/// The defined name of the area that the query of the table `part` fills: the query's own, with `_` for each space
/// (MS-OI29500 2.1.826), and the ids of the table's columns that it fills; empty where the file has no query that can
/// be read.
fn query_range(package: &Package, part: &str) -> Result<(String, Vec<u32>), LoadError> {
    let query = package.relationships_of(Some(part)).and_then(|related| {
        related.items().iter().find(|item| item.kind.ends_with("/queryTable") && item.mode == TargetMode::Internal)?.resolved.clone()
    });
    let Some(query) = query.filter(|query| package.part(query).is_some()) else { return Ok(Default::default()) };
    let xml = read_xml(package, &query)?;
    let mut events = Events::new(&xml);
    let root = events.root(MAIN_NAMESPACE, "queryTable", "the document element is not a SpreadsheetML query table")?;
    let name = root.attribute("name").unwrap_or_default().replace(' ', "_");
    let mut bound = Vec::new();
    while let Some(event) = events.next()? {
        if let XmlEvent::Start(field) = event
            && field.name.is(MAIN_NAMESPACE, "queryTableField")
            && !matches!(field.attribute("dataBound"), Some("0" | "false"))
        {
            bound.extend(field.attribute("tableColumnId").and_then(|id| id.parse::<u32>().ok()));
        }
    }
    Ok((name, bound))
}

fn read_table(
    package: &Package,
    part: &str,
    sheet: SheetId,
) -> Result<(Table, Option<std::collections::BTreeSet<u32>>), LoadError> {
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    let root = events.root(
        MAIN_NAMESPACE,
        "table",
        "the document element is not a SpreadsheetML table",
    )?;
    let (top, left, bottom, right) = root
        .attribute("ref")
        .and_then(address::area)
        .ok_or_else(|| events.invalid("a table without a ref that is an area"))?;
    let key = |row, column| CellKey::new(sheet, row, column).expect("an area inside the grid");
    let area = GridArea::new(key(top, left), key(bottom, right)).expect("one sheet");
    let header_rows = count(&events, root.attribute("headerRowCount"), 1)?;
    let totals_rows = count(&events, root.attribute("totalsRowCount"), 0)?;
    let decode = |s: &str| String::from_utf16_lossy(&super::strings::decode(s));
    let id = root
        .attribute("id")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let name = decode(root.attribute("name").unwrap_or_default());
    let display_name = root
        .attribute("displayName")
        .map_or_else(|| name.clone(), decode);
    let insert_row = matches!(root.attribute("insertRow"), Some("1" | "true"));
    let mut column_formulas = Vec::new();
    let mut column_formats = Vec::new();
    let mut totals_formulas = Vec::new();
    let mut columns = Vec::new();
    let mut totals_functions = Vec::new();
    let mut totals_labels = Vec::new();
    let mut style = TableStyle::default();
    let mut words = TableWords { comment: root.attribute("comment").map(decode).unwrap_or_default(), ..TableWords::default() };
    let mut filter = None;
    let mut sorted = Vec::new();
    let mut manual = None;
    let source = match root.attribute("tableType") {
        Some("queryTable") => {
            let (range_name, bound) = query_range(package, part).unwrap_or_default();
            Some(TableSource::Query { range_name, bound })
        }
        Some("xml") => Some(TableSource::Xml),
        _ => None,
    };
    let mut opaque = false;
    let mut axis_opaque = false;
    let mut column_ids = Vec::new();
    loop {
        match events.next()? {
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "tableColumns") => loop {
                match events.next()? {
                    Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "tableColumn") => {
                        column_ids.push(e.attribute("id").and_then(|id| id.parse().ok()).unwrap_or(0));
                        columns.push(decode(e.attribute("name").unwrap_or_default()));
                        column_formulas.push(None);
                        totals_formulas.push(None);
                        column_formats.push(e.attribute("dataDxfId").and_then(|id| id.parse().ok()));
                        totals_functions.push(e.attribute("totalsRowFunction").map(str::to_owned));
                        totals_labels.push(e.attribute("totalsRowLabel").map(decode));
                        loop {
                            match events.next()? {
                                Some(XmlEvent::Start(e))
                                    if e.name.is(MAIN_NAMESPACE, "calculatedColumnFormula") =>
                                {
                                    opaque = true;
                                    axis_opaque |= e
                                        .attribute("array")
                                        .is_some_and(|v| !matches!(v, "0" | "false"));
                                    let formula = events.text()?;
                                    axis_opaque |= !calc_fml::parse_formula(&decode(&formula))
                                        .diagnostics()
                                        .is_empty();
                                    *column_formulas.last_mut().unwrap() = Some(decode(&formula));
                                }
                                Some(XmlEvent::Start(e))
                                    if e.name.is(MAIN_NAMESPACE, "totalsRowFormula") =>
                                {
                                    let array = e.attribute("array").is_some_and(|v| !matches!(v, "0" | "false"));
                                    let formula = decode(&events.text()?);
                                    let unread = array || !calc_fml::parse_formula(&formula).diagnostics().is_empty();
                                    opaque |= unread;
                                    axis_opaque |= unread;
                                    *totals_formulas.last_mut().unwrap() = Some(formula);
                                }
                                // The place of an XML map that fills the column, and extensions: they name no cell.
                                Some(XmlEvent::Start(_)) => events.skip()?,
                                Some(XmlEvent::End(_)) => break,
                                Some(XmlEvent::Text(_)) => {}
                                None => {
                                    return Err(events.invalid("table column ends unexpectedly"));
                                }
                            }
                        }
                    }
                    Some(XmlEvent::Start(_)) => {
                        opaque = true;
                        axis_opaque = true;
                        events.skip()?;
                    }
                    Some(XmlEvent::End(_)) => break,
                    Some(XmlEvent::Text(_)) => {}
                    None => return Err(events.invalid("table columns end unexpectedly")),
                }
            },
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "tableStyleInfo") => {
                let flag = |name| matches!(e.attribute(name), Some("1" | "true"));
                style = TableStyle {
                    name: e.attribute("name").map(decode),
                    first_column: flag("showFirstColumn"),
                    last_column: flag("showLastColumn"),
                    row_stripes: flag("showRowStripes"),
                    column_stripes: flag("showColumnStripes"),
                };
                events.skip()?;
            }
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "autoFilter") => {
                let parsed = super::filter::read(&mut events, &e, sheet)?;
                filter = parsed.0;
                manual = parsed.1;
            }
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "sortState") => {
                let mut plain = ["caseSensitive", "columnSort"].iter().all(|name| matches!(e.attribute(name), None | Some("0" | "false")));
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(e)) => {
                            let column = e.attribute("ref").and_then(address::area)
                                .filter(|(_, first, _, last)| first == last && (left..=right).contains(first))
                                .map(|(_, column, _, _)| column - left);
                            plain &= e.name.is(MAIN_NAMESPACE, "sortCondition")
                                && matches!(e.attribute("sortBy"), None | Some("value"))
                                && ["customList", "dxfId", "iconSet", "iconId"].iter().all(|name| e.attribute(name).is_none());
                            match column {
                                Some(column) => sorted.push((column, matches!(e.attribute("descending"), Some("1" | "true")))),
                                None => plain = false,
                            }
                            events.skip()?;
                        }
                        Some(XmlEvent::End(_)) => break,
                        Some(XmlEvent::Text(_)) => {}
                        None => return Err(events.invalid("table sort ends unexpectedly")),
                    }
                }
                if !plain {
                    sorted.clear();
                }
            }
            // The table's alternative text.
            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "extLst") => {
                opaque = true;
                let mut depth = 1;
                while depth > 0 {
                    match events.next()? {
                        Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "ext") => depth += 1,
                        Some(XmlEvent::Start(e)) => {
                            if e.name.is(X14, "table") {
                                words.title = e.attribute("altText").map(decode).unwrap_or_default();
                                words.description = e.attribute("altTextSummary").map(decode).unwrap_or_default();
                            }
                            events.skip()?;
                        }
                        Some(XmlEvent::End(_)) => depth -= 1,
                        Some(XmlEvent::Text(_)) => {}
                        None => return Err(events.invalid("table extensions end unexpectedly")),
                    }
                }
            }
            Some(XmlEvent::Start(_)) => {
                opaque = true;
                axis_opaque = true;
                events.skip()?;
            }
            Some(XmlEvent::End(_)) => break,
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("table ends unexpectedly")),
        }
    }
    events.end()?;
    Ok((
        Table {
            id,
            style,
            words,
            filter,
            totals_functions,
            totals_labels,
            opaque,
            axis_opaque,
            column_formulas,
            column_formats,
            last_column_id: column_ids.iter().copied().max().unwrap_or(0),
            column_ids,
            source,
            totals_formulas,
            sorted,
            insert_row,
            name,
            display_name,
            part: part.to_owned(),
            sheet,
            area,
            header_rows,
            totals_rows,
            columns,
        },
        manual,
    ))
}

/// The tables the worksheet part `sheet_part` relates to, in relationship order.
pub(crate) fn read_tables(
    package: &Package,
    sheet_part: &str,
    sheet: SheetId,
) -> Result<Vec<(Table, Option<std::collections::BTreeSet<u32>>)>, LoadError> {
    let Some(relationships) = package.relationships_of(Some(sheet_part)) else {
        return Ok(Vec::new());
    };
    let mut tables = Vec::new();
    for relationship in relationships.items() {
        if relationship.kind != TABLE || relationship.mode != TargetMode::Internal {
            continue;
        }
        let part = relationship
            .resolved
            .clone()
            .ok_or_else(|| LoadError::MissingPart {
                part: relationship.target.clone(),
            })?;
        tables.push(read_table(package, &part, sheet)?);
    }
    Ok(tables)
}

/// Admit complete table records for row sorting and for an edit that shifts a table's cells: every attribute and
/// child is one of the file format's (ECMA-376 18.5.1) that names no cell, or whose cells the caller follows.
pub(super) fn position_metadata_supported(
    package: &Package,
    sheet_part: &str,
    sheet: SheetId,
    tables: &[Table],
) -> bool {
    use crate::xml::XmlElement;
    use std::collections::BTreeSet;
    fn attrs(e: &XmlElement, allowed: &[&str]) -> bool {
        e.attributes.iter().all(|a| {
            (a.name.namespace.is_none() && allowed.contains(&a.name.local.as_str()))
            || a.name.is("http://schemas.microsoft.com/office/spreadsheetml/2014/revision", "uid")
            || a.name.is("http://schemas.microsoft.com/office/spreadsheetml/2016/revision3", "uid")
            // Every actual attribute/child still passes this complete whitelist. An unchanged
            // Ignorable declaration cannot admit an unrecognised extension record.
            || a.name.is("http://schemas.openxmlformats.org/markup-compatibility/2006", "Ignorable")
        })
    }
    fn empty(events: &mut Events<'_>) -> Result<bool, LoadError> {
        loop {
            match events.next()? {
                Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                Some(XmlEvent::End(_)) => return Ok(true),
                _ => return Ok(false),
            }
        }
    }
    /// A column holds at most the formula of a calculated column and that of its total, which the model has and the
    /// caller follows.
    fn column_formula(events: &mut Events<'_>) -> Result<bool, LoadError> {
        loop {
            match events.next()? {
                Some(XmlEvent::Start(e)) if ["calculatedColumnFormula", "totalsRowFormula"].iter().any(|name| e.name.is(MAIN_NAMESPACE, name))
                    && attrs(&e, &["array"]) =>
                {
                    events.text()?;
                }
                Some(XmlEvent::Start(e)) if ["xmlColumnPr", "extLst"].iter().any(|name| e.name.is(MAIN_NAMESPACE, name)) => events.skip()?,
                Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                Some(XmlEvent::End(_)) => return Ok(true),
                _ => return Ok(false),
            }
        }
    }
    fn table_source(package: &Package, table: &Table) -> Result<bool, LoadError> {
        let mut names = std::collections::BTreeSet::new();
        if table.columns.len() != table.area.column_count() as usize
            || table.columns.iter().any(|name| {
                name.trim().is_empty()
                    || !names.insert(calc_doc_model::value::fold_workbook_name(name))
            })
        {
            return Ok(false);
        }
        let xml = read_xml(package, &table.part)?;
        let mut events = Events::new(&xml);
        let root = events.root(MAIN_NAMESPACE, "table", "table source is unavailable")?;
        if !attrs(
            &root,
            &[
                "id",
                "name",
                "displayName",
                "ref",
                "headerRowCount",
                "totalsRowCount",
                "totalsRowShown",
                "comment",
                "tableType",
                "insertRow",
                "insertRowShift",
                "published",
                "connectionId",
                "headerRowDxfId",
                "dataDxfId",
                "totalsRowDxfId",
                "headerRowBorderDxfId",
                "tableBorderDxfId",
                "totalsRowBorderDxfId",
                "headerRowCellStyle",
                "dataCellStyle",
                "totalsRowCellStyle",
            ],
        ) || root
            .attribute("id")
            .and_then(|s| s.parse::<u32>().ok())
            .is_none_or(|n| n == 0)
        {
            return Ok(false);
        }
        let (mut columns, mut filter, mut style) = (false, false, false);
        loop {
            match events.next()? {
                Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "tableColumns") => {
                    if columns
                        || !attrs(&e, &["count"])
                        || e.attribute("count").and_then(|s| s.parse::<usize>().ok())
                            != Some(table.columns.len())
                    {
                        return Ok(false);
                    }
                    columns = true;
                    let mut ids = BTreeSet::new();
                    let mut count = 0;
                    loop {
                        match events.next()? {
                            Some(XmlEvent::Start(e))
                                if e.name.is(MAIN_NAMESPACE, "tableColumn") =>
                            {
                                if !attrs(
                                    &e,
                                    &[
                                        "id",
                                        "name",
                                        "totalsRowFunction",
                                        "totalsRowLabel",
                                        "dataDxfId",
                                        "headerRowDxfId",
                                        "totalsRowDxfId",
                                        "uniqueName",
                                        "queryTableFieldId",
                                        "headerRowCellStyle",
                                        "dataCellStyle",
                                        "totalsRowCellStyle",
                                    ],
                                ) || e
                                    .attribute("id")
                                    .and_then(|s| s.parse::<u32>().ok())
                                    .is_none_or(|id| id == 0 || !ids.insert(id))
                                    || e.attribute("name").is_none()
                                    || !column_formula(&mut events)?
                                {
                                    return Ok(false);
                                }
                                count += 1;
                            }
                            Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                            Some(XmlEvent::End(_)) => break,
                            _ => return Ok(false),
                        }
                    }
                    if count != table.columns.len() {
                        return Ok(false);
                    }
                }
                Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "autoFilter") => {
                    if filter {
                        return Ok(false);
                    }
                    filter = true;
                    if super::filter::read(&mut events, &e, table.sheet)?.0.is_none() {
                        return Ok(false);
                    }
                }
                Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "sortState") && !columns => events.skip()?,
                Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "extLst") && columns => {
                    loop {
                        match events.next()? {
                            // The table's alternative text (MS-XLSX 2.6.52).
                            Some(XmlEvent::Start(e)) if e.attribute("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(WORDS_EXT)) => events.skip()?,
                            Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                            Some(XmlEvent::End(_)) => break,
                            _ => return Ok(false),
                        }
                    }
                }
                Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "tableStyleInfo") => {
                    if style
                        || !attrs(
                            &e,
                            &[
                                "name",
                                "showFirstColumn",
                                "showLastColumn",
                                "showRowStripes",
                                "showColumnStripes",
                            ],
                        )
                        || !empty(&mut events)?
                    {
                        return Ok(false);
                    }
                    style = true;
                }
                Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                Some(XmlEvent::End(_)) => break,
                _ => return Ok(false),
            }
        }
        events.end()?;
        Ok(columns)
    }
    let check = || -> Result<bool, LoadError> {
        let related = package
            .relationships_of(Some(sheet_part))
            .map(|r| {
                r.items()
                    .iter()
                    .filter(|r| r.kind == TABLE)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let originals = tables
            .iter()
            .filter(|t| t.sheet == sheet)
            .collect::<Vec<_>>();
        let mut table_ids = BTreeSet::new();
        if tables.iter().any(|t| t.id == 0 || !table_ids.insert(t.id)) {
            return Ok(false);
        }
        if related.len() != originals.len() {
            return Ok(false);
        }
        let mut ids = BTreeSet::new();
        let mut targets = BTreeSet::new();
        for rel in related {
            let Some(target) = rel
                .resolved
                .as_deref()
                .filter(|_| rel.mode == TargetMode::Internal)
            else {
                return Ok(false);
            };
            // A query's part names its fields and no cell; any other part of a table may say where its cells stand.
            if package.relationships_of(Some(target)).is_some_and(|own| own.items().iter().any(|own| !own.kind.ends_with("/queryTable"))) {
                return Ok(false);
            }
            if !ids.insert(rel.id.clone())
                || !targets.insert(target.to_ascii_lowercase())
                || package
                    .relationships()
                    .iter()
                    .flat_map(|r| r.items())
                    .filter(|r| {
                        r.resolved
                            .as_deref()
                            .is_some_and(|p| p.eq_ignore_ascii_case(target))
                    })
                    .count()
                    != 1
            {
                return Ok(false);
            }
            let Some(table) = originals.iter().find(|t| t.part == target) else {
                return Ok(false);
            };
            if !table_source(package, table)? {
                return Ok(false);
            }
        }
        let xml = read_xml(package, sheet_part)?;
        let mut events = Events::new(&xml);
        events.root(
            MAIN_NAMESPACE,
            "worksheet",
            "table worksheet is unavailable",
        )?;
        let mut seen = false;
        loop {
            match events.next()? {
                Some(XmlEvent::Start(e)) if e.name.local == "tableParts" => {
                    if seen
                        || !e.name.is(MAIN_NAMESPACE, "tableParts")
                        || !attrs(&e, &["count"])
                        || e.attribute("count").is_some_and(|s| s.parse::<usize>().ok() != Some(ids.len()))
                    {
                        return Ok(false);
                    }
                    seen = true;
                    loop {
                        match events.next()? {
                            Some(XmlEvent::Start(e)) if e.name.is(MAIN_NAMESPACE, "tablePart") => {
                                if e.attributes.len() != 1 {
                                    return Ok(false);
                                }
                                let a = &e.attributes[0];
                                if !a.name.is("http://schemas.openxmlformats.org/officeDocument/2006/relationships","id") || !ids.remove(&a.value) || !empty(&mut events)? {return Ok(false);}
                            }
                            Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                            Some(XmlEvent::End(_)) => break,
                            _ => return Ok(false),
                        }
                    }
                }
                Some(XmlEvent::Start(_)) => events.skip()?,
                Some(XmlEvent::Text(s)) if s.trim().is_empty() => {}
                Some(XmlEvent::End(_)) => break,
                _ => return Ok(false),
            }
        }
        events.end()?;
        Ok(ids.is_empty())
    };
    check().unwrap_or(false)
}
