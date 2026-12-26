//! The connections of a workbook (`xl/connections.xml`, ECMA-376 18.13) and the query tables that fill cells of its
//! worksheets from them (18.15), as `Workbook.Connections` and `Worksheet.QueryTables` list them (dc-3zb90). The query of
//! a table belongs to the table; `Worksheet.QueryTables` does not list it.
use crate::load::{LoadedSheet, MAIN_NAMESPACE};
use crate::opc::{Package, TargetMode};
use crate::xml::{XmlElement, XmlEvent};
use calc_doc_model::value::SheetId;
use std::collections::BTreeMap;

/// Attributes as the file writes them, without those of other namespaces. A macro's settings that the file has no place
/// for have names that begin with `:`.
pub type Attributes = BTreeMap<String, String>;

/// A column of a text file: its `type` (`general`, `text`, `skip`, or the order of a date's parts), and where it starts
/// in a file of fixed widths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextColumn {
    pub kind: String,
    pub position: u32,
}

/// A connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    pub id: u32,
    /// Those of `connection`: `name`, `description`, `type`, ...
    pub attributes: Attributes,
    /// The element that says what is read: `textPr`, `dbPr`, `webPr` or `olapPr`.
    pub element: String,
    /// Its attributes.
    pub source: Attributes,
    /// The columns of a text file.
    pub columns: Vec<TextColumn>,
}

/// A query table: the attributes of `queryTable`. Its `name` is that of the defined name with the cells it fills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryTable {
    /// Which one it is while the workbook is open.
    pub key: u32,
    /// The part in the file; `None` for one that a macro added.
    pub part: Option<String>,
    /// The part of the table (ListObject) that it fills; `None` for one that fills cells of the sheet itself.
    pub list: Option<String>,
    pub sheet: SheetId,
    pub connection: u32,
    pub attributes: Attributes,
}

/// The connections and query tables of a workbook, each in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queries {
    pub connections: Vec<Connection>,
    pub tables: Vec<QueryTable>,
}

/// What Excel 2013 added to `connection`.
pub(crate) const CONNECTION_NAMESPACE: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";

/// The connections part's name.
pub(crate) fn connections_part(package: &Package, workbook: &str) -> Option<String> {
    crate::load::metadata::related(package, workbook, "/connections")
}

/// Whether a relationship is with a query table of the package.
pub(crate) fn is_query(link: &crate::opc::Relationship) -> bool {
    link.kind.ends_with("/queryTable") && link.mode == TargetMode::Internal
}

pub(crate) fn held(package: &Package, workbook: &str, sheets: &[impl std::borrow::Borrow<LoadedSheet>]) -> Result<Queries, crate::PartReadError> {
    let mut found = Queries::default();
    if let Some(part) = connections_part(package, workbook) {
        let xml = package.read_xml(&part)?;
        let mut reader = xml.reader();
        while let Ok(Some(event)) = reader.next_event() {
            let XmlEvent::Start(element) = event else { continue };
            if element.name.is(CONNECTION_NAMESPACE, "connection") && matches!(element.attribute("excludeFromRefreshAll"), Some("1" | "true")) {
                if let Some(last) = found.connections.last_mut() {
                    last.attributes.insert(":refreshAll".into(), "0".into());
                }
            }
            if element.name.namespace.as_deref() != Some(MAIN_NAMESPACE) {
                continue;
            }
            match (element.name.local.as_str(), found.connections.last_mut()) {
                ("connection", _) => found.connections.push(Connection {
                    id: element.attribute("id").and_then(|id| id.parse().ok()).unwrap_or_default(),
                    attributes: plain(&element),
                    ..Connection::default()
                }),
                (name @ ("textPr" | "dbPr" | "webPr" | "olapPr"), Some(last)) if last.element.is_empty() => {
                    last.element = name.to_owned();
                    last.source = plain(&element);
                }
                ("olapPr", Some(last)) if last.element == "dbPr" => {
                    if let Some(rows) = element.attribute("rowDrillCount") {
                        last.attributes.insert(":drillRows".into(), rows.to_owned());
                    }
                }
                // The tables of a page: by number, or by name.
                (kind @ ("x" | "s"), Some(last)) if last.element == "webPr" => {
                    let table = element.attribute("v").unwrap_or_default();
                    let held = last.source.entry(":tables".into()).or_default();
                    if !held.is_empty() {
                        held.push(',');
                    }
                    held.push_str(&if kind == "x" { table.to_owned() } else { format!("\"{table}\"") });
                }
                ("textField", Some(last)) => last.columns.push(TextColumn {
                    kind: element.attribute("type").unwrap_or("general").to_owned(),
                    position: element.attribute("position").and_then(|at| at.parse().ok()).unwrap_or_default(),
                }),
                _ => {}
            }
        }
    }
    for sheet in sheets.iter().map(std::borrow::Borrow::borrow) {
        let linked = |from: &str, wanted: &dyn Fn(&crate::opc::Relationship) -> bool| -> Vec<String> {
            let links = package.relationships_of(Some(from));
            links.iter().flat_map(|links| links.items()).filter(|link| wanted(link)).filter_map(|link| link.resolved.clone())
                .filter(|part| package.part(part).is_some()).collect()
        };
        let own = sheet.part().name();
        let lists = linked(own, &|link| link.kind.ends_with("/table") && link.mode == TargetMode::Internal);
        let mut found_here: Vec<(String, Option<String>)> = linked(own, &is_query).into_iter().map(|part| (part, None)).collect();
        found_here.extend(lists.into_iter().flat_map(|list| linked(&list, &is_query).into_iter().map(move |part| (part, Some(list.clone())))));
        for (part, list) in found_here {
            let xml = package.read_xml(&part)?;
            let mut reader = xml.reader();
            if let Ok(Some(XmlEvent::Start(root))) = reader.next_event() {
                let connection = root.attribute("connectionId").and_then(|id| id.parse().ok()).unwrap_or_default();
                let key = found.tables.len() as u32;
                found.tables.push(QueryTable { key, part: Some(part), list, sheet: sheet.id(), connection, attributes: plain(&root) });
            }
        }
    }
    Ok(found)
}

fn plain(element: &XmlElement) -> Attributes {
    element.attributes.iter().filter(|own| own.name.namespace.is_none())
        .map(|own| (own.name.local.to_string(), own.value.clone())).collect()
}
