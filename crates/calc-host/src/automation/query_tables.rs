//! Query tables of text files (dc-3zb90): `Worksheet.QueryTables`, what the text import of the Data tab records, and
//! `Workbook.Connections`. A query's settings are the attributes the file keeps ([`calc_doc::Queries`]). `Refresh` reads
//! the text file as `Workbooks.OpenText` does. Databases and web pages are listed, and not read.
use super::chart_parts::one;
use super::report::report;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc::{Attributes, Connection, Queries, QueryTable, TextColumn};
use calc_object_model::{AutoArray, BookPart, ReportItem};
use crate::{CellEdit, SkinIntent};
use calc_value::NameScope;
use std::collections::{BTreeMap, BTreeSet};

mod connections;
use connections::joined;

/// Where a setting stands.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Query,
    Connection,
    Text,
}

/// Settings that are on or off: the member, the attribute, what the file means without it, and whether the member says
/// the opposite. An attribute that begins with `:` has no place in the file.
const FLAGS: [(&str, At, &str, bool, bool); 20] = [
    ("FieldNames", At::Query, "headers", true, false),
    ("RowNumbers", At::Query, "rowNumbers", false, false),
    ("FillAdjacentFormulas", At::Query, "fillFormulas", false, false),
    ("RefreshOnFileOpen", At::Query, "refreshOnLoad", false, false),
    ("BackgroundQuery", At::Query, "backgroundRefresh", true, false),
    ("SaveData", At::Query, "removeDataOnSave", false, true),
    ("EnableRefresh", At::Query, "disableRefresh", false, true),
    ("EnableEditing", At::Query, "disableEdit", false, true),
    ("PreserveFormatting", At::Query, "preserveFormatting", true, false),
    ("AdjustColumnWidth", At::Query, "adjustColumnWidth", true, false),
    // The file says it of the refresh (`preserveSortFilterLayout`); no refresh here sorts or filters.
    ("PreserveColumnInfo", At::Query, ":preserveColumnInfo", true, false),
    ("SavePassword", At::Connection, "savePassword", false, false),
    ("MaintainConnection", At::Connection, "keepAlive", false, false),
    ("TextFilePromptOnRefresh", At::Text, "prompt", true, false),
    ("TextFileTabDelimiter", At::Text, "tab", true, false),
    ("TextFileSemicolonDelimiter", At::Text, "semicolon", false, false),
    ("TextFileCommaDelimiter", At::Text, "comma", false, false),
    ("TextFileSpaceDelimiter", At::Text, "space", false, false),
    ("TextFileConsecutiveDelimiter", At::Text, "consecutive", false, false),
    ("TextFileTrailingMinusNumbers", At::Text, ":trailingMinus", false, false),
];

/// Settings that are one of several: the member, the attribute, the value without it, and each number with its text.
type Choice = (&'static str, At, &'static str, i64, &'static [(i64, &'static str)]);
const CHOICES: [Choice; 3] = [
    // XlCellInsertionMode.
    ("RefreshStyle", At::Query, "growShrinkType", 1, &[(0, "overwriteClear"), (1, "insertDelete"), (2, "insertClear")]),
    // XlTextParsingType.
    ("TextFileParseType", At::Text, "delimited", 1, &[(1, "1"), (2, "0")]),
    // XlTextQualifier.
    ("TextFileTextQualifier", At::Text, "qualifier", 1, &[(1, "doubleQuote"), (2, "singleQuote"), (-4142, "none")]),
];

/// Settings that are numbers: the member, the attribute, the value without it, and the smallest one.
const NUMBERS: [(&str, At, &str, i64, i64); 3] = [
    ("RefreshPeriod", At::Connection, "interval", 0, 0),
    ("TextFileStartRow", At::Text, "firstRow", 1, 1),
    ("TextFileVisualLayout", At::Text, ":visualLayout", 2, 1),
];

/// Settings that are texts: the member, the attribute, and the value without it.
const TEXTS: [(&str, At, &str, &str); 3] = [
    ("TextFileOtherDelimiter", At::Text, "delimiter", ""),
    ("TextFileDecimalSeparator", At::Text, "decimal", "."),
    ("TextFileThousandsSeparator", At::Text, "thousands", ","),
];

/// `XlColumnDataType` and the file's names.
const COLUMN_KINDS: [(i64, &str); 10] = [
    (1, "general"), (2, "text"), (3, "MDY"), (4, "DMY"), (5, "YMD"), (6, "MYD"), (7, "DYM"), (8, "YDM"), (9, "skip"), (10, "EMD"),
];

const TEXT_FILE: &str = "6";

/// The parts of the file cannot be read or are of a kind that no query here has.
const QUERIES: &str = "dc-3zb90";

fn failed() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn on(value: &str) -> bool {
    matches!(value, "1" | "true")
}

/// What an object of this file denotes.
#[derive(Clone, Copy)]
enum Place {
    Query(usize),
    Connection(usize),
}

fn attributes(queries: &mut Queries, place: Place, at: At) -> Option<&mut Attributes> {
    let connection = match place {
        Place::Query(index) if at == At::Query => return queries.tables.get_mut(index).map(|table| &mut table.attributes),
        Place::Query(index) => {
            let id = queries.tables.get(index)?.connection;
            queries.connections.iter().position(|own| own.id == id)?
        }
        Place::Connection(index) => index,
    };
    let connection = queries.connections.get_mut(connection)?;
    Some(if at == At::Connection { &mut connection.attributes } else { &mut connection.source })
}

fn connection_of(queries: &Queries, place: Place) -> Option<&Connection> {
    match place {
        Place::Query(index) => queries.tables.get(index).and_then(|table| queries.connections.iter().find(|own| own.id == table.connection)),
        Place::Connection(index) => queries.connections.get(index),
    }
}

fn connection_text(connection: &Connection) -> String {
    match connection.element.as_str() {
        "textPr" => format!("TEXT;{}", connection.source.get("sourceFile").map_or("", String::as_str)),
        "webPr" => format!("URL;{}", connection.source.get("url").map_or("", String::as_str)),
        _ => {
            let kind = if connection.attributes.get("type").is_some_and(|kind| kind == "1") { "ODBC" } else { "OLEDB" };
            format!("{kind};{}", connection.source.get("connection").map_or("", String::as_str))
        }
    }
}

impl WorkbookAutomation {
    pub(super) fn register_query_tables(handlers: &mut Handlers<Self>) {
        Self::register_connections(handlers);
        handlers.on("Worksheet", "QueryTables", Get, |m, t, c| m.sheet_part(t, c, "QueryTables", ReportItem::QueryTables));
        handlers.on("QueryTables", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.queries_of_sheet(t)?.len() as i32))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("QueryTables", member, kind, |m, t, c| {
                let own = m.queries_of_sheet(t)?;
                let queries = m.held_queries(t)?;
                let at = match one(c)? {
                    AutoValue::Text(name) => {
                        let name = name.to_string_lossy();
                        own.iter().position(|at| queries.tables[*at].attributes.get("name").is_some_and(|held| held.eq_ignore_ascii_case(&name)))
                    }
                    value => usize::try_from(geometry::integer(value)? - 1).ok(),
                };
                let index = at.and_then(|at| own.get(at)).ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                Self::query_object(t, &queries, *index)
            });
        }
        handlers.on("QueryTables", "Add", Method, Self::add_query);
        handlers.on("Range", "QueryTable", Get, |m, t, c| {
            no_args(c)?;
            let sheet = m.invoke_named(t, "Worksheet", Get, &[])?;
            let AutoValue::Object(sheet) = sheet else { return Err(failed()) };
            let wanted = m.query_area_of(t)?;
            let queries = m.held_queries(&sheet)?;
            for index in m.queries_of_sheet(&sheet)? {
                if m.result_area(&sheet, &queries.tables[index])?.is_some_and(|area| area.intersection(wanted).is_some()) {
                    return Self::query_object(&sheet, &queries, index);
                }
            }
            Err(failed())
        });

        for (member, ..) in FLAGS {
            for class in classes(member) {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, default, opposite) = *FLAGS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    if name == "backgroundRefresh" && m.query_setting(t, At::Connection, "type")?.as_deref() != Some(TEXT_FILE) {
                        return m.background(t);
                    }
                    // The query of a table always has a row of names.
                    if name == "headers" && m.query_table(t)?.list.is_some() {
                        return Err(failed());
                    }
                    let held = m.query_setting(t, at, name)?;
                    Ok(AutoValue::Bool(held.map_or(default, |text| on(&text)) != opposite))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default, opposite) = *FLAGS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    let value = geometry::boolean(one(c)?)? != opposite;
                    if name == "backgroundRefresh" && m.query_setting(t, At::Connection, "type")?.as_deref() != Some(TEXT_FILE) {
                        return m.put_background(t, value);
                    }
                    m.set_query_setting(t, at, name, (value != default).then(|| if value { "1" } else { "0" }.to_owned()))
                });
            }
        }
        for (member, ..) in CHOICES {
            for class in classes(member) {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, default, all) = *CHOICES.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    let held = m.query_setting(t, at, name)?;
                    Ok(AutoValue::I4(all.iter().find(|(_, text)| Some(*text) == held.as_deref()).map_or(default, |(number, _)| *number) as i32))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default, all) = *CHOICES.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    let value = geometry::integer(one(c)?)?;
                    let (_, text) = all.iter().find(|(number, _)| *number == value).ok_or_else(failed)?;
                    m.set_query_setting(t, at, name, (value != default).then(|| (*text).to_owned()))
                });
            }
        }
        for (member, ..) in NUMBERS {
            for class in classes(member) {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, default, _) = *NUMBERS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    let held = m.query_setting(t, at, name)?.and_then(|text| text.parse().ok());
                    Ok(AutoValue::I4(held.unwrap_or(default as i32)))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default, least) = *NUMBERS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    let value = geometry::integer(one(c)?)?;
                    if value < least || value > 1_048_576 {
                        return Err(failed());
                    }
                    m.set_query_setting(t, at, name, (value != default).then(|| value.to_string()))
                });
            }
        }
        for (member, ..) in TEXTS {
            for class in classes(member) {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, default) = *TEXTS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    Ok(AutoValue::text(&m.query_setting(t, at, name)?.unwrap_or_else(|| default.to_owned())))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default) = *TEXTS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    // Only the first character counts.
                    let value: String = match one(c)? {
                        AutoValue::Bool(false) | AutoValue::Empty => String::new(),
                        value => value.as_text().ok_or_else(geometry::type_mismatch)?.chars().take(1).collect(),
                    };
                    m.set_query_setting(t, at, name, (value != default).then_some(value))
                });
            }
        }
        for class in ["QueryTable", "TextConnection"] {
            handlers.on(class, "TextFilePlatform", Get, |m, t, c| {
                no_args(c)?;
                if let Some(page) = m.query_setting(t, At::Text, "codePage")?.and_then(|page| page.parse().ok()) {
                    return Ok(AutoValue::I4(page));
                }
                // XlPlatform.
                Ok(AutoValue::I4(match m.query_setting(t, At::Text, "fileType")?.as_deref() { Some("mac") => 1, Some("dos") => 3, _ => 2 }))
            });
            handlers.on(class, "TextFilePlatform", Put, |m, t, c| {
                let value = geometry::integer(one(c)?)?;
                let (system, page) = match value {
                    1 => (Some("mac"), None),
                    2 => (None, None),
                    3 => (Some("dos"), None),
                    4..=65_535 => (None, Some(value.to_string())),
                    _ => return Err(failed()),
                };
                m.set_query_setting(t, At::Text, "fileType", system.map(str::to_owned))?;
                m.set_query_setting(t, At::Text, "codePage", page)
            });
            handlers.on(class, "TextFileColumnDataTypes", Get, |m, t, c| {
                no_args(c)?;
                let columns = m.text_columns(t)?;
                let number = |kind: &str| COLUMN_KINDS.iter().find(|(_, name)| *name == kind).map_or(1, |(number, _)| *number);
                let kinds: Vec<i64> = columns.iter().map(|column| number(&column.kind)).collect();
                Ok(numbers(if kinds.is_empty() { vec![1] } else { kinds }.into_iter()))
            });
            handlers.on(class, "TextFileColumnDataTypes", Put, |m, t, c| {
                let kinds = numbers_in(one(c)?)?.into_iter()
                    .map(|number| COLUMN_KINDS.iter().find(|(own, _)| *own == number).map(|(_, name)| *name).ok_or_else(failed))
                    .collect::<Result<Vec<_>, _>>()?;
                m.change_text_columns(t, |columns| {
                    let length = columns.iter().rposition(|column| column.position > 0).map_or(0, |last| last + 1).max(kinds.len());
                    columns.resize(length, TextColumn { kind: "general".into(), position: 0 });
                    for (index, column) in columns.iter_mut().enumerate() {
                        column.kind = kinds.get(index).copied().unwrap_or("general").to_owned();
                    }
                })
            });
            handlers.on(class, "TextFileFixedColumnWidths", Get, |m, t, c| {
                no_args(c)?;
                let columns = m.text_columns(t)?;
                if columns.iter().all(|column| column.position == 0) {
                    return Ok(super::pivot_macros::NOT_AVAILABLE);
                }
                let widths = columns.windows(2).filter(|pair| pair[1].position > 0).map(|pair| i64::from(pair[1].position - pair[0].position));
                Ok(numbers(widths))
            });
            handlers.on(class, "TextFileFixedColumnWidths", Put, |m, t, c| {
                let mut widths = numbers_in(one(c)?)?;
                while widths.last() == Some(&0) {
                    widths.pop();
                }
                if widths.iter().any(|width| !(1..=32_767).contains(width)) {
                    return Err(failed());
                }
                m.change_text_columns(t, |columns| {
                    let length = columns.len().max(widths.len() + 1);
                    columns.resize(length, TextColumn { kind: "general".into(), position: 0 });
                    let mut start = 0;
                    for (index, column) in columns.iter_mut().enumerate() {
                        column.position = if index == 0 { 0 } else {
                            widths.get(index - 1).map_or(0, |width| {
                                start += *width as u32;
                                start
                            })
                        };
                    }
                })
            });
            for (member, kind) in [("Connection", Get), ("Connection", Put)] {
                handlers.on(class, member, kind, Self::query_connection);
            }
        }
        // xlTextImport, and xlQueryType's others by the connection's own type.
        handlers.on("QueryTable", "QueryType", Get, |m, t, c| {
            no_args(c)?;
            let queries = m.held_queries(t)?;
            let kind = connection_of(&queries, m.place_in(t, &queries)?).and_then(|own| own.attributes.get("type")?.parse::<i32>().ok());
            // Connection types 1 ODBC, 2 DAO, 4 web, 5 OLE DB, 6 text, 7 ADO; XlQueryType has the same numbers.
            Ok(AutoValue::I4(kind.unwrap_or(6)))
        });
        for (member, attribute) in [("CommandText", "command"), ("Sql", "command")] {
            let _ = attribute;
            handlers.on("QueryTable", member, Get, |m, t, c| {
                no_args(c)?;
                if m.query_setting(t, At::Connection, "type")?.as_deref() == Some("4") {
                    return Err(AutoError::excel(7, "Out of memory"));
                }
                m.query_setting(t, At::Text, "command")?.map(|text| AutoValue::text(&text)).ok_or_else(failed)
            });
        }
        handlers.on("QueryTable", "Name", Get, |m, t, c| {
            no_args(c)?;
            if m.query_table(t)?.list.is_some() {
                return Err(failed());
            }
            Ok(AutoValue::text(&m.query_setting(t, At::Query, "name")?.unwrap_or_default()))
        });
        handlers.on("QueryTable", "Name", Put, Self::rename_query);
        handlers.on("QueryTable", "Destination", Get, |m, t, c| {
            no_args(c)?;
            let area = m.query_area(t)?;
            m.area_object(t, GridArea::cell(area.first()))
        });
        handlers.on("QueryTable", "ResultRange", Get, |m, t, c| {
            no_args(c)?;
            let table = m.query_table(t)?;
            let area = m.result_area(t, &table)?.ok_or_else(failed)?;
            m.area_object(t, area)
        });
        for member in ["Refreshing", "FetchedRowOverflow"] {
            handlers.on("QueryTable", member, Get, |m, t, c| {
                no_args(c)?;
                m.query_table(t)?;
                Ok(AutoValue::Bool(false))
            });
        }
        for member in ["CancelRefresh", "ResetTimer"] {
            handlers.on("QueryTable", member, Method, |m, t, c| {
                no_args(c)?;
                m.query_table(t)?;
                Ok(AutoValue::Empty)
            });
        }
        handlers.on("QueryTable", "Refresh", Method, |m, t, c| {
            if c.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            Ok(AutoValue::Bool(m.refresh_query(t)?))
        });
        handlers.on("QueryTable", "Delete", Method, |m, t, c| {
            no_args(c)?;
            if m.query_table(t)?.list.is_some() {
                return Err(AutoError::not_modelled("QueryTable.Delete of the query of a table", QUERIES));
            }
            m.drop_result_name(t, &m.query_table(t)?)?;
            m.change_query(t, |queries, place| {
                if let Place::Query(index) = place {
                    let gone = queries.tables.remove(index).connection;
                    if queries.tables.iter().all(|own| own.connection != gone) {
                        queries.connections.retain(|own| own.id != gone);
                    }
                }
            })
        });
        handlers.on("QueryTable", "WorkbookConnection", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, ..) = Self::report_key(t)?;
            let id = m.query_table(t)?.connection;
            Ok(book_object("WorkbookConnection", workbook, BookPart::Connection(id)))
        });

        // The workbook's connections.
        handlers.on("Connections", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.held_queries(t)?.connections.len() as i32))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("Connections", member, kind, |m, t, c| {
                let mut queries = m.held_queries(t)?;
                // By their names, whatever their order in the file.
                queries.connections.sort_by_key(|own| own.attributes.get("name").map(|name| calc_value::fold_workbook_name(name)));
                let found = match one(c)? {
                    AutoValue::Text(name) => {
                        let name = name.to_string_lossy();
                        queries.connections.iter().find(|own| own.attributes.get("name").is_some_and(|held| held.eq_ignore_ascii_case(&name)))
                    }
                    value => usize::try_from(geometry::integer(value)? - 1).ok().and_then(|at| queries.connections.get(at)),
                };
                let id = found.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?.id;
                Ok(book_object("WorkbookConnection", Self::queries_book(t)?, BookPart::Connection(id)))
            });
        }
        for (member, attribute) in [("Name", "name"), ("_Default", "name"), ("Description", "description")] {
            let _ = attribute;
            handlers.on("WorkbookConnection", member, Get, |m, t, c| {
                no_args(c)?;
                let name = if c.member.name == "Description" { "description" } else { "name" };
                Ok(AutoValue::text(&m.query_setting(t, At::Connection, name)?.unwrap_or_default()))
            });
            handlers.on("WorkbookConnection", member, Put, |m, t, c| {
                let text = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
                if c.member.name == "Description" {
                    return m.set_query_setting(t, At::Connection, "description", (!text.is_empty()).then_some(text));
                }
                let queries = m.held_queries(t)?;
                let taken = queries.connections.iter().any(|own| own.attributes.get("name").is_some_and(|name| name.eq_ignore_ascii_case(&text)));
                if text.is_empty() || taken {
                    return Err(AutoError::excel(5, "Invalid procedure call or argument"));
                }
                m.set_query_setting(t, At::Connection, "name", Some(text))
            });
        }
        handlers.on("WorkbookConnection", "Type", Get, |m, t, c| {
            no_args(c)?;
            let kind = m.query_setting(t, At::Connection, "type")?;
            // XlConnectionType, by the file's `type` (ECMA-376 18.13.1).
            Ok(AutoValue::I4(match kind.as_deref() {
                Some("1") => 2,
                Some("5") => 1,
                Some("4") => 5,
                Some("6") => 4,
                Some("100") => 7,
                Some("102") => 8,
                _ => 9,
            }))
        });
        handlers.on("WorkbookConnection", "TextConnection", Get, |m, t, c| {
            no_args(c)?;
            let queries = m.held_queries(t)?;
            let own = connection_of(&queries, m.place_in(t, &queries)?).ok_or_else(failed)?;
            if own.element != "textPr" {
                return Err(failed());
            }
            Ok(book_object("TextConnection", Self::queries_book(t)?, BookPart::Connection(own.id)))
        });
        handlers.on("WorkbookConnection", "RefreshWithRefreshAll", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.query_setting(t, At::Connection, ":refreshAll")?.is_none_or(|text| on(&text))))
        });
        handlers.on("WorkbookConnection", "RefreshWithRefreshAll", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            m.set_query_setting(t, At::Connection, ":refreshAll", (!value).then(|| "0".to_owned()))
        });
        handlers.on("WorkbookConnection", "InModel", Get, |m, t, c| {
            no_args(c)?;
            let kind = m.query_setting(t, At::Connection, "type")?;
            Ok(AutoValue::Bool(matches!(kind.as_deref(), Some("100" | "102"))))
        });
        handlers.on("WorkbookConnection", "Refresh", Method, |m, t, c| {
            no_args(c)?;
            let queries = m.held_queries(t)?;
            let workbook = Self::queries_book(t)?;
            let id = connection_of(&queries, m.place_in(t, &queries)?).ok_or_else(failed)?.id;
            for table in queries.tables.iter().filter(|table| table.connection == id) {
                // Excel raises no event here (16.0.20729).
                let query = of_sheet(workbook, table.sheet, "QueryTable", ReportItem::QueryTable(table.key));
                m.can_refresh(&query)?;
                m.read_query(&query)?;
            }
            Ok(AutoValue::Empty)
        });
        handlers.on("WorkbookConnection", "Delete", Method, |m, t, c| {
            no_args(c)?;
            // The cells keep what the query brought, and its tables stay as tables of the sheet.
            let queries = m.held_queries(t)?;
            let id = connection_of(&queries, m.place_in(t, &queries)?).ok_or_else(failed)?.id;
            for table in queries.tables.iter().filter(|table| table.connection == id && table.list.is_some()) {
                m.unlink_list(t, table)?;
            }
            m.change_query(t, |queries, place| {
                if let Place::Connection(index) = place {
                    let gone = queries.connections.remove(index);
                    queries.tables.retain(|table| table.connection != gone.id);
                }
            })
        });
    }

    /// The workbook's connections and query tables, as set since opening, else the file's.
    pub(super) fn held_queries(&self, target: &ObjectRef) -> Result<Queries, AutoError> {
        let mut found = Queries::default();
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else { return Err(failed()) };
            found = session.host().queries().map_err(|why| AutoError::not_modelled(format!("The connections of this file: {why}"), QUERIES))?;
            Ok(AutoValue::Empty)
        })?;
        Ok(found)
    }

    fn queries_book(target: &ObjectRef) -> Result<u64, AutoError> {
        match &target.key {
            ObjectKey::Report { workbook, .. } | ObjectKey::BookPart { workbook, .. } | ObjectKey::Workbook(workbook) => Ok(*workbook),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// The places of the sheet's query tables among the workbook's.
    fn queries_of_sheet(&self, target: &ObjectRef) -> Result<Vec<usize>, AutoError> {
        let (_, sheet, _) = Self::report_key(target)?;
        Ok(self.held_queries(target)?.tables.iter().enumerate().filter(|(_, own)| own.sheet == sheet && own.list.is_none()).map(|(at, _)| at).collect())
    }

    fn query_object(target: &ObjectRef, queries: &Queries, index: usize) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "QueryTable", ReportItem::QueryTable(queries.tables[index].key)))
    }

    fn place_in(&self, target: &ObjectRef, queries: &Queries) -> Result<Place, AutoError> {
        let gone = || AutoError::excel(424, "Object required");
        match &target.key {
            ObjectKey::Report { item: ReportItem::QueryTable(key), .. } => {
                queries.tables.iter().position(|own| own.key == *key).map(Place::Query).ok_or_else(gone)
            }
            ObjectKey::BookPart { part: BookPart::Connection(id), .. } => {
                queries.connections.iter().position(|own| own.id == *id).map(Place::Connection).ok_or_else(gone)
            }
            _ => Err(gone()),
        }
    }

    fn query_table(&self, target: &ObjectRef) -> Result<QueryTable, AutoError> {
        let queries = self.held_queries(target)?;
        match self.place_in(target, &queries)? {
            Place::Query(index) => Ok(queries.tables[index].clone()),
            Place::Connection(_) => Err(failed()),
        }
    }

    fn change_query(&self, target: &ObjectRef, change: impl FnOnce(&mut Queries, Place)) -> Reply {
        let mut queries = self.held_queries(target)?;
        let place = self.place_in(target, &queries)?;
        change(&mut queries, place);
        self.set_queries(target, queries)
    }

    fn set_queries(&self, target: &ObjectRef, queries: Queries) -> Reply {
        self.set_settings(target, |settings| settings.queries = Some(queries.clone()))
    }

    fn query_setting(&self, target: &ObjectRef, at: At, name: &str) -> Result<Option<String>, AutoError> {
        let mut queries = self.held_queries(target)?;
        let place = self.place_in(target, &queries)?;
        Ok(attributes(&mut queries, place, at).and_then(|held| held.get(name).cloned()))
    }

    fn set_query_setting(&self, target: &ObjectRef, at: At, name: &str, value: Option<String>) -> Reply {
        self.change_query(target, |queries, place| {
            if let Some(held) = attributes(queries, place, at) {
                match value {
                    Some(value) => {
                        held.insert(name.to_owned(), value);
                    }
                    None => {
                        held.remove(name);
                    }
                }
            }
        })
    }

    fn text_columns(&self, target: &ObjectRef) -> Result<Vec<TextColumn>, AutoError> {
        let queries = self.held_queries(target)?;
        let place = self.place_in(target, &queries)?;
        Ok(connection_of(&queries, place).ok_or_else(failed)?.columns.clone())
    }

    fn change_text_columns(&self, target: &ObjectRef, change: impl FnOnce(&mut Vec<TextColumn>)) -> Reply {
        self.change_query(target, |queries, place| {
            let id = connection_of(queries, place).map(|own| own.id);
            if let Some(own) = queries.connections.iter_mut().find(|own| Some(own.id) == id) {
                change(&mut own.columns);
            }
        })
    }

    fn query_connection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.member.invoke == Get {
            no_args(call)?;
            self.of_its_kind(target)?;
            let queries = self.held_queries(target)?;
            let place = self.place_in(target, &queries)?;
            return Ok(AutoValue::text(&connection_text(connection_of(&queries, place).ok_or_else(failed)?)));
        }
        if self.query_setting(target, At::Connection, "type")?.as_deref() != Some(TEXT_FILE) {
            return self.put_source(target, &one(call)?.as_text().ok_or_else(geometry::type_mismatch)?);
        }
        let path = text_source(one(call)?)?;
        self.set_query_setting(target, At::Text, "sourceFile", Some(path))
    }

    /// `QueryTables.Add(Connection, Destination, Sql)`. Nothing is read before `Refresh`.
    fn add_query(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(2..=3).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let given = joined(call.arg(0))?;
        let known = connections::source_of(&given).filter(|(kind, ..)| *kind != TEXT_FILE);
        let path = if known.is_some() { String::new() } else { text_source(call.arg(0))? };
        let AutoValue::Object(destination) = call.arg(1) else { return Err(geometry::type_mismatch()) };
        let at = self.query_area_of(destination)?.first();
        let (workbook, sheet, _) = Self::report_key(target)?;
        if at.sheet() != sheet {
            return Err(AutoError::excel(1004, "The destination range is not on the same worksheet that the Query table is being created on."));
        }
        let mut queries = self.held_queries(target)?;
        if let Some((kind, element, source)) = known {
            let command = if call.arg(2).is_missing() { String::new() } else { joined(call.arg(2))? };
            let mut connection = Self::new_connection(&queries, "", "", (kind, element, &source), &command, 2);
            connection.attributes.insert("saveData".into(), "1".into());
            if element == "webPr" {
                connection.source.insert("htmlTables".into(), "1".into());
            } else {
                connection.attributes.insert("keepAlive".into(), "1".into());
            }
            let id = connection.id;
            queries.connections.push(connection);
            return self.add_table(target, queries, id, at);
        }
        let stem = crate::text_file::sheet_name(&path);
        let taken = |name: &str| queries.connections.iter().any(|own| own.attributes.get("name").is_some_and(|held| held.eq_ignore_ascii_case(name)));
        let name = std::iter::once(stem.clone()).chain((1u32..).map(|number| format!("{stem}{number}"))).find(|name| !taken(name)).expect("a free name");
        let id = queries.connections.iter().map(|own| own.id).max().unwrap_or(0) + 1;
        let set = |pairs: &[(&str, &str)]| -> Attributes { pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect() };
        queries.connections.push(Connection {
            id,
            attributes: set(&[("name", &name), ("type", TEXT_FILE), ("refreshedVersion", "8"), ("background", "1"), ("saveData", "1")]),
            element: "textPr".into(),
            source: set(&[("sourceFile", &path), ("prompt", "0")]),
            columns: Vec::new(),
        });
        self.add_table(target, queries, id, at)
    }

    /// The query table that fills the sheet from `at` with what the connection `id` reads.
    fn add_table(&self, target: &ObjectRef, mut queries: Queries, id: u32, at: CellKey) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let set = |pairs: &[(&str, &str)]| -> Attributes { pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect() };
        let key = queries.tables.iter().map(|own| own.key).max().map_or(0, |key| key + 1);
        let own_name = self.free_query_name(&queries, sheet, "ExternalData");
        let mut attributes = set(&[
            ("name", &own_name), ("autoFormatId", "16"), ("applyNumberFormats", "0"), ("applyBorderFormats", "0"), ("applyFontFormats", "0"),
            ("applyPatternFormats", "0"), ("applyAlignmentFormats", "0"), ("applyWidthHeightFormats", "0"),
        ]);
        attributes.insert(":preserveColumnInfo".into(), "0".into());
        attributes.insert(":destination".into(), format!("{},{}", at.row(), at.column()));
        queries.tables.push(QueryTable { key, part: None, list: None, sheet, connection: id, attributes });
        self.set_queries(target, queries)?;
        Ok(report(workbook, sheet, "QueryTable", ReportItem::QueryTable(key)))
    }

    fn free_query_name(&self, queries: &Queries, sheet: SheetId, wanted: &str) -> String {
        let taken = |name: &str| queries.tables.iter().any(|own| own.sheet == sheet && own.attributes.get("name").is_some_and(|held| held.eq_ignore_ascii_case(name)));
        let plain = (wanted != "ExternalData").then(|| wanted.to_owned());
        plain.into_iter().chain((1u32..).map(|number| format!("{wanted}_{number}"))).find(|name| !taken(name)).expect("a free name")
    }

    /// The name of the query, and of the cells it filled.
    fn rename_query(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let wanted = one(call)?.as_text().ok_or_else(geometry::type_mismatch)?;
        if wanted.is_empty() {
            return Err(failed());
        }
        let table = self.query_table(target)?;
        if table.list.is_some() {
            return Err(failed());
        }
        if table.attributes.get("name") == Some(&wanted) {
            return Ok(AutoValue::Empty);
        }
        let mut queries = self.held_queries(target)?;
        queries.tables.retain(|own| own.key != table.key);
        let name = self.free_query_name(&queries, table.sheet, &wanted);
        let area = self.result_area(target, &table)?;
        self.set_query_setting(target, At::Query, "name", Some(name.clone()))?;
        if let Some(area) = area {
            self.drop_result_name(target, &table)?;
            self.name_result(target, &name, area)?;
        }
        Ok(AutoValue::Empty)
    }

    fn query_area_of(&self, target: &ObjectRef) -> Result<GridArea, AutoError> {
        let mut found = None;
        self.with_range(target, |_, _, range, _| {
            found = Some(range.areas()[0]);
            Ok(AutoValue::Empty)
        })?;
        found.ok_or_else(geometry::type_mismatch)
    }

    fn area_object(&self, target: &ObjectRef, area: GridArea) -> Reply {
        self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))
    }

    /// The cells that the query filled last: those of the sheet's defined name.
    fn result_area(&self, target: &ObjectRef, table: &QueryTable) -> Result<Option<GridArea>, AutoError> {
        if let Some(part) = &table.list {
            return self.read_host(&of_sheet(Self::queries_book(target)?, table.sheet, "QueryTable", ReportItem::QueryTable(table.key)), |session, sheet, _| {
                Ok(Self::table_of(session, sheet, part).ok().map(|table| table.area))
            });
        }
        let name = defined_name(table);
        let sheet = table.sheet;
        let mut found = None;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else { return Err(failed()) };
            let host = session.host();
            let held = [NameScope::Sheet(sheet), NameScope::Workbook].into_iter().find_map(|scope| {
                host.defined_names().iter().find(|own| own.scope == scope && calc_value::workbook_names_equal(&own.name, &name))
            });
            let anchor = CellKey::new(sheet, 1, 1).map_err(|_| failed())?;
            found = held.and_then(|own| match host.resolve_reference_text(anchor, &own.formula) {
                crate::ReferenceTarget::Area(area) if area.sheet() == sheet => Some(area),
                _ => None,
            });
            Ok(AutoValue::Empty)
        })?;
        Ok(found)
    }

    /// The cells of the query, or the one that it will begin in.
    fn query_area(&self, target: &ObjectRef) -> Result<GridArea, AutoError> {
        let table = self.query_table(target)?;
        if let Some(area) = self.result_area(target, &table)? {
            return Ok(area);
        }
        let at = table.attributes.get(":destination").and_then(|text| {
            let (row, column) = text.split_once(',')?;
            CellKey::new(table.sheet, row.parse().ok()?, column.parse().ok()?).ok()
        });
        at.map(GridArea::cell).ok_or_else(failed)
    }

    fn sheet_names(&self, target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let sheet = object("Worksheet", ObjectKey::Worksheet { workbook, sheet });
        match self.invoke_named(&sheet, "Names", Get, &[])? {
            AutoValue::Object(names) => Ok(names),
            _ => Err(failed()),
        }
    }

    fn drop_result_name(&self, target: &ObjectRef, table: &QueryTable) -> Result<(), AutoError> {
        let names = self.sheet_names(target)?;
        if let Ok(AutoValue::Object(name)) = self.invoke_named(&names, "Item", Method, &[AutoValue::text(&defined_name(table))]) {
            self.invoke_named(&name, "Delete", Method, &[])?;
        }
        Ok(())
    }

    fn name_result(&self, target: &ObjectRef, name: &str, area: GridArea) -> Result<(), AutoError> {
        let AutoValue::Object(cells) = self.area_object(target, area)? else { return Err(failed()) };
        let names = self.sheet_names(target)?;
        self.invoke_named(&names, "Add", Method, &[AutoValue::text(&name.replace(' ', "_")), AutoValue::Object(cells)])?;
        Ok(())
    }

    /// Reads the text file again and puts its fields in the cells of the query.
    /// The query table, as the source of an event.
    pub fn event_query(&self, sheet: SheetId, key: u32) -> Result<ObjectRef, AutoError> {
        Ok(of_sheet(self.workbook_identity()?, sheet, "QueryTable", ReportItem::QueryTable(key)))
    }

    /// Tells the listeners of the query table. Answers whether one cancelled the refresh.
    fn tell_refresh(&self, target: &ObjectRef, success: Option<bool>) -> Result<bool, AutoError> {
        let (_, sheet, item) = Self::report_key(target)?;
        let ReportItem::QueryTable(key) = item else { return Err(failed()) };
        let mut cancelled = false;
        self.with_write(|session| {
            cancelled = session.notify_document_event(crate::DocumentEvent::QueryTable { sheet, key, success });
            Ok(AutoValue::Empty)
        })?;
        Ok(cancelled)
    }

    /// Reads the query's file again. Answers false when a `BeforeRefresh` handler cancelled that.
    fn refresh_query(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        self.can_refresh(target)?;
        if self.tell_refresh(target, None)? {
            return Ok(false);
        }
        // Excel asks before it looks at `EnableRefresh` (16.0.20729).
        if self.query_table(target)?.attributes.get("disableRefresh").is_some_and(|text| on(text)) {
            return Err(failed());
        }
        let read = self.read_query(target);
        if !matches!(&read, Err(AutoError::NotModelled { .. })) {
            self.tell_refresh(target, Some(read.is_ok()))?;
        }
        read.map(|()| true)
    }

    /// `Workbook.RefreshAll` for a workbook whose connections are all to text files. False where there are none, or others too.
    pub(super) fn refresh_text_queries(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        let Ok(queries) = self.held_queries(target) else { return Ok(false) };
        if queries.tables.is_empty() || queries.tables.iter().any(|own| own.list.is_some()) || queries.connections.iter().any(|own| own.element != "textPr") {
            return Ok(false);
        }
        let workbook = Self::queries_book(target)?;
        // The one made last goes first, and a file that is gone stops nothing (Excel 16.0.20729).
        for table in queries.tables.iter().rev() {
            let own = queries.connections.iter().find(|own| own.id == table.connection);
            let left_out = own.is_none_or(|own| own.attributes.get(":refreshAll").is_some_and(|text| !on(text)));
            if left_out || table.attributes.get("disableRefresh").is_some_and(|text| on(text)) {
                continue;
            }
            let query = of_sheet(workbook, table.sheet, "QueryTable", ReportItem::QueryTable(table.key));
            match self.refresh_query(&query) {
                Err(AutoError::NotModelled { .. }) => return Ok(false),
                Ok(_) | Err(_) => {}
            }
        }
        Ok(true)
    }

    fn can_refresh(&self, target: &ObjectRef) -> Result<(), AutoError> {
        let queries = self.held_queries(target)?;
        let place = self.place_in(target, &queries)?;
        let Place::Query(index) = place else { return Err(failed()) };
        let table = &queries.tables[index];
        let connection = connection_of(&queries, place).ok_or_else(failed)?;
        if connection.element != "textPr" || table.list.is_some() {
            return Err(AutoError::not_modelled("QueryTable.Refresh of a query that reads no text file", QUERIES));
        }
        if table.attributes.get("rowNumbers").is_some_and(|text| on(text)) {
            return Err(AutoError::not_modelled("QueryTable.Refresh with RowNumbers", QUERIES));
        }
        Ok(())
    }

    fn read_query(&self, target: &ObjectRef) -> Result<(), AutoError> {
        // A handler of `BeforeRefresh` may have changed the query.
        let queries = self.held_queries(target)?;
        let place = self.place_in(target, &queries)?;
        let Place::Query(index) = place else { return Err(failed()) };
        let table = &queries.tables[index];
        let connection = connection_of(&queries, place).ok_or_else(failed)?;
        let layout = text_layout(connection)?;
        let path = self.full_path(connection.source.get("sourceFile").map_or("", String::as_str));
        let missing = || AutoError::excel(1004, "Excel cannot find the text file to refresh this external data range.\n\nCheck to make sure the text file has not been moved or renamed, then try the refresh again.");
        let bytes = match self.read_file(&path) {
            Some(read) => read.map_err(|why| if matches!(why, AutoError::Excel { .. }) { missing() } else { why })?,
            None => return Err(AutoError::not_modelled("QueryTable.Refresh without files", QUERIES)),
        };
        let mut now = None;
        self.with_target(target, |access, _| {
            if let Access::Session(session, _) = access {
                now = session.host().clock;
            }
            Ok(AutoValue::Empty)
        })?;
        let read = crate::text_file::read_fields(&bytes, &layout, now).map_err(|why| AutoError::excel(1004, why))?;

        let first = self.query_area(target)?.first();
        let before = self.result_area(target, table)?;
        let area = |rows: u32, columns: u32| {
            let last = CellKey::new(first.sheet(), first.row() + rows.max(1) - 1, first.column() + columns.max(1) - 1);
            last.ok().and_then(|last| GridArea::new(first, last).ok())
                .ok_or_else(|| AutoError::excel(1004, "The text file contains more data than will fit on a single worksheet."))
        };
        let after = area(read.rows, read.columns)?;
        let style = table.attributes.get("growShrinkType").map_or("insertDelete", String::as_str);
        self.make_room(target, before, after, style)?;
        let AutoValue::Object(cells) = self.area_object(target, after)? else { return Err(failed()) };
        self.put_fields(target, after, &read)?;
        let name = table.attributes.get("name").cloned().unwrap_or_default();
        if before != Some(after) {
            self.name_result(target, &name, after)?;
        }
        if table.attributes.get("adjustColumnWidth").is_none_or(|text| on(text)) {
            let AutoValue::Object(columns) = self.invoke_named(&cells, "EntireColumn", Get, &[])? else { return Err(failed()) };
            self.invoke_named(&columns, "AutoFit", Method, &[])?;
        }
        Ok(())
    }

    /// Cells are put in or taken out so that `after` takes the place of `before`, as `RefreshStyle` says.
    fn make_room(&self, target: &ObjectRef, before: Option<GridArea>, after: GridArea, style: &str) -> Result<(), AutoError> {
        // XlInsertShiftDirection and XlDeleteShiftDirection.
        const DOWN: i32 = -4121;
        const RIGHT: i32 = -4161;
        const UP: i32 = -4162;
        let run = |area: GridArea, member: &str, args: &[AutoValue]| -> Result<(), AutoError> {
            let AutoValue::Object(cells) = self.area_object(target, area)? else { return Err(failed()) };
            self.invoke_named(&cells, member, Method, args).map(|_| ())
        };
        let part = |first: (u32, u32), last: (u32, u32)| -> Result<GridArea, AutoError> {
            let cell = |(row, column)| CellKey::new(after.sheet(), row, column).map_err(|_| failed());
            GridArea::new(cell(first)?, cell(last)?).map_err(|_| failed())
        };
        let Some(before) = before else {
            // Cells that hold something make way for the first data.
            let mut held = false;
            self.with_target(target, |access, _| {
                let Access::Session(session, _) = access else { return Err(failed()) };
                held = session.host().model().cells(after).into_iter().flatten().next().is_some();
                Ok(AutoValue::Empty)
            })?;
            if !held || style == "overwriteClear" {
                return Ok(());
            }
            let AutoValue::Object(cells) = self.area_object(target, after)? else { return Err(failed()) };
            let AutoValue::Object(columns) = self.invoke_named(&cells, "EntireColumn", Get, &[])? else { return Err(failed()) };
            return self.invoke_named(&columns, "Insert", Method, &[]).map(|_| ());
        };
        let (first, old, new) = (after.first(), before.last(), after.last());
        if style == "overwriteClear" {
            return run(before, "ClearContents", &[]);
        }
        if new.column() > old.column() {
            run(part((first.row(), old.column() + 1), (old.row(), new.column()))?, "Insert", &[AutoValue::I4(RIGHT)])?;
        } else if new.column() < old.column() {
            // The cells beside the data stay where they are.
            run(part((first.row(), new.column() + 1), (old.row(), old.column()))?, "ClearContents", &[])?;
        }
        if new.row() > old.row() {
            let more = part((old.row() + 1, first.column()), (new.row(), new.column()))?;
            if style == "insertClear" {
                let AutoValue::Object(cells) = self.area_object(target, more)? else { return Err(failed()) };
                let AutoValue::Object(rows) = self.invoke_named(&cells, "EntireRow", Get, &[])? else { return Err(failed()) };
                self.invoke_named(&rows, "Insert", Method, &[])?;
            } else {
                run(more, "Insert", &[AutoValue::I4(DOWN)])?;
            }
        } else if new.row() < old.row() {
            let less = part((new.row() + 1, first.column()), (old.row(), new.column()))?;
            match style {
                "insertClear" => run(less, "ClearContents", &[])?,
                _ => run(less, "Delete", &[AutoValue::I4(UP)])?,
            }
        }
        Ok(())
    }

    /// What was in `area` goes in the same change, so that a handler hears of one.
    fn put_fields(&self, target: &ObjectRef, area: GridArea, read: &crate::text_file::TextFields) -> Result<(), AutoError> {
        let first = area.first();
        let at = |(row, column): (u32, u32)| CellKey::new(first.sheet(), first.row() + row, first.column() + column).map_err(|_| failed());
        let mut formats: BTreeMap<&str, BTreeSet<(u32, u32)>> = BTreeMap::new();
        let mut values = vec![CellEdit::Clear { area }];
        for field in &read.fields {
            if let Some(format) = &field.format {
                formats.entry(format).or_default().insert((first.row() + field.row, first.column() + field.column));
            }
            if let crate::text_file::FieldInput::Value(input) = &field.input {
                values.push(CellEdit::Set { at: at((field.row, field.column))?, input: input.clone() });
            }
        }
        for (format, cells) in formats {
            let areas = crate::special_cells::rectangles(first.sheet(), &cells);
            let reference = ReferenceLike::from_areas(areas).map_err(|_| failed())?;
            let AutoValue::Object(range) = self.with_target(target, |access, _| self.acquire(access, &reference, RangeAxis::Cells))? else {
                return Err(failed());
            };
            self.invoke_named(&range, "NumberFormat", Put, &[AutoValue::text(format)])?;
        }
        self.with_write(|session| {
            self.guard_locked(session, &ReferenceLike::from_areas(vec![area]).map_err(|_| failed())?)?;
            let receipt = session.dispatch(SkinIntent::Edit { edits: values.clone() });
            if receipt.accepted() { Ok(AutoValue::Empty) } else { Err(failed()) }
        })?;
        for field in &read.fields {
            if let crate::text_file::FieldInput::Formula(text) = &field.input {
                let AutoValue::Object(cell) = self.area_object(target, GridArea::cell(at((field.row, field.column))?))? else { return Err(failed()) };
                self.invoke_named(&cell, "Formula", Put, &[AutoValue::text(text)])?;
            }
        }
        Ok(())
    }
}

/// The classes with a setting: a text connection has those of the text file too.
fn classes(member: &str) -> &'static [&'static str] {
    if member.starts_with("TextFile") { &["QueryTable", "TextConnection"] } else { &["QueryTable"] }
}

fn book_object(class: &str, workbook: u64, part: BookPart) -> AutoValue {
    AutoValue::Object(object(class, ObjectKey::BookPart { workbook, part }))
}

fn of_sheet(workbook: u64, sheet: SheetId, class: &str, item: ReportItem) -> ObjectRef {
    object(class, ObjectKey::Report { workbook, sheet, item })
}

/// The defined name of the query's cells has `_` for each space (MS-OI29500 2.1.826).
fn defined_name(table: &QueryTable) -> String {
    table.attributes.get("name").map(|name| name.replace(' ', "_")).unwrap_or_default()
}

/// The path in `TEXT;path`.
fn text_source(value: &AutoValue) -> Result<String, AutoError> {
    let AutoValue::Text(text) = value else {
        return Err(AutoError::not_modelled("QueryTables.Add with a recordset or a connection in parts", QUERIES));
    };
    let text = text.to_string_lossy();
    match text.split_once(';') {
        Some((kind, path)) if kind.eq_ignore_ascii_case("TEXT") && !path.trim().is_empty() => Ok(path.trim().to_owned()),
        Some((kind, _)) if ["ODBC", "OLEDB", "URL", "FINDER"].iter().any(|own| kind.eq_ignore_ascii_case(own)) => {
            Err(AutoError::not_modelled(format!("A query with a connection that begins with {kind}"), QUERIES))
        }
        _ => Err(failed()),
    }
}

fn numbers(values: impl Iterator<Item = i64>) -> AutoValue {
    AutoValue::Array(Box::new(AutoArray::vector(1, values.map(|value| AutoValue::I4(value as i32)).collect())))
}

/// The numbers of an array; one number is an array of one.
fn numbers_in(value: &AutoValue) -> Result<Vec<i64>, AutoError> {
    match value {
        AutoValue::Array(array) => Ok(array.values.iter().map(numbers_in).collect::<Result<Vec<_>, _>>()?.concat()),
        value => Ok(vec![geometry::integer(value)?]),
    }
}

/// How the file is read, by the attributes of `textPr`.
fn text_layout(connection: &Connection) -> Result<crate::text_file::TextLayout, AutoError> {
    let held = |name: &str| connection.source.get(name).map(String::as_str);
    let flag = |name: &str, default: bool| held(name).map_or(default, on);
    let mut delimiters: Vec<char> = Vec::new();
    for (name, delimiter, default) in [("tab", '\t', true), ("semicolon", ';', false), ("comma", ',', false), ("space", ' ', false)] {
        if flag(name, default) {
            delimiters.push(delimiter);
        }
    }
    delimiters.extend(held("delimiter").and_then(|text| text.chars().next()));
    let page = match (held("codePage").and_then(|page| page.parse::<i64>().ok()), held("fileType")) {
        (Some(page), _) => Some(page),
        (None, Some("mac" | "dos")) => return Err(AutoError::not_modelled("TextFilePlatform xlMacintosh or xlMSDOS", QUERIES)),
        _ => None,
    };
    let (mut text_columns, mut date_columns, mut skipped_columns) = (Vec::new(), Vec::new(), Vec::new());
    for (index, column) in connection.columns.iter().enumerate() {
        match column.kind.as_str() {
            "general" => {}
            "text" => text_columns.push(index + 1),
            "skip" => skipped_columns.push(index + 1),
            "EMD" => return Err(AutoError::not_modelled("A text file with a Taiwanese date", QUERIES)),
            order => {
                let order: Vec<char> = order.chars().collect();
                date_columns.push((index + 1, <[char; 3]>::try_from(order).map_err(|_| failed())?));
            }
        }
    }
    let fixed = !flag("delimited", true);
    let sign = |name: &str, default: char| held(name).and_then(|text| text.chars().next()).unwrap_or(default);
    let separators = (sign("decimal", '.'), sign("thousands", ','));
    Ok(crate::text_file::TextLayout {
        fields: calc_func::TextFields {
            delimiters: if fixed { Vec::new() } else { delimiters },
            consecutive: flag("consecutive", false),
            qualifier: match held("qualifier") {
                _ if fixed => None,
                Some("singleQuote") => Some('\''),
                Some("none") => None,
                _ => Some('"'),
            },
        },
        page,
        start_row: held("firstRow").and_then(|row| row.parse().ok()).unwrap_or(1).max(1),
        text_columns,
        date_columns,
        skipped_columns,
        starts: if fixed { connection.columns.iter().skip(1).map(|column| column.position as usize).filter(|at| *at > 0).collect() } else { Vec::new() },
        trailing_minus: flag(":trailingMinus", false),
        separators: (separators != ('.', ',')).then_some(separators),
    })
}
