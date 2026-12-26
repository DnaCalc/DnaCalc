//! `WorkbookConnection.OLEDBConnection` and `ODBCConnection`, `Connections.Add2`, and what a query table says of a
//! database or a web page. The settings are the attributes of `connection` and of its `dbPr`, `webPr` or `olapPr`
//! (ECMA-376 18.13). Nothing here opens a database: a refresh is refused by name.
use super::*;
use crate::automation::ownership::class_name;

const OLEDB: &str = "5";
const ODBC: &str = "1";
const WEB: &str = "4";

/// Settings that are on or off, as [`FLAGS`], and what they are settings of.
const SWITCHES: [(&str, At, &str, bool, bool, &[&str]); 12] = [
    ("RefreshOnFileOpen", At::Connection, "refreshOnLoad", false, false, BOTH),
    ("SavePassword", At::Connection, "savePassword", false, false, BOTH),
    ("AlwaysUseConnectionFile", At::Connection, "onlyUseConnectionFile", false, false, BOTH),
    ("MaintainConnection", At::Connection, "keepAlive", false, false, OLE),
    ("UseLocalConnection", At::Connection, ":local", false, false, OLE),
    ("HasAutoFormat", At::Query, ":autoFormat", false, false, QUERY),
    ("TablesOnlyFromHTML", At::Query, ":onlyTables", true, false, QUERY),
    ("WebPreFormattedTextToColumns", At::Text, "parsePre", false, false, QUERY),
    ("WebConsecutiveDelimitersAsOne", At::Text, "consecutive", false, false, QUERY),
    ("WebSingleBlockTextImport", At::Text, "firstRow", false, false, QUERY),
    ("WebDisableDateRecognition", At::Text, "textDates", false, false, QUERY),
    ("WebDisableRedirections", At::Text, ":noRedirections", true, false, QUERY),
];
const BOTH: &[&str] = &["OLEDBConnection", "ODBCConnection"];
const OLE: &[&str] = &["OLEDBConnection"];
const QUERY: &[&str] = &["QueryTable"];
const ALL: &[&str] = &["OLEDBConnection", "ODBCConnection", "QueryTable"];

/// Settings that are texts.
const WORDS: [(&str, At, &str, &[&str]); 4] = [
    ("SourceConnectionFile", At::Connection, "odcFile", ALL),
    ("SourceDataFile", At::Connection, "sourceFile", ALL),
    ("ServerSSOApplicationID", At::Connection, "singleSignOnId", BOTH),
    ("PostText", At::Text, "post", QUERY),
];

/// Settings that only a connection with a cube has: their attribute, the value without it, and the error of another.
const CUBE: [(&str, &str, i64, i32); 7] = [
    ("LocaleID", ":locale", 0, 1004),
    ("MaxDrillthroughRecords", ":drillRows", 1_000, 1004),
    ("RetrieveInOfficeUILang", ":officeLanguage", -1, 1004),
    ("ServerFillColor", ":serverFill", -1, 5),
    ("ServerFontStyle", ":serverFont", -1, 5),
    ("ServerNumberFormat", ":serverNumberFormat", -1, 5),
    ("ServerTextColor", ":serverFontColor", -1, 5),
];

/// Settings that are numbers: the attribute, the value without it, and the smallest and largest one.
const AMOUNTS: [(&str, At, &str, i64, i64, i64, &[&str]); 1] = [
    ("RefreshPeriod", At::Connection, "interval", 0, 0, 32_767, BOTH),
];

/// Settings that are one of several: the attribute, the value without it, and each number with its text.
type Several = (&'static str, At, &'static str, i64, &'static [(i64, &'static str)], &'static [&'static str]);
const SEVERAL: [Several; 3] = [
    // XlRobustConnect.
    ("RobustConnect", At::Connection, "reconnectionMethod", 0, &[(0, "1"), (1, "2"), (2, "3")], ALL),
    // XlCredentialsMethod.
    ("ServerCredentialsMethod", At::Connection, "credentials", 0, &[(0, "integrated"), (1, "none"), (2, "stored")], BOTH),
    // XlWebFormatting.
    ("WebFormatting", At::Text, "htmlFormat", 1, &[(1, "all"), (2, "rtf"), (3, "none")], QUERY),
];

/// The connection string a macro gives, as the type, the element and the text the file keeps.
pub(super) fn source_of(text: &str) -> Option<(&'static str, &'static str, String)> {
    let (kind, rest) = text.split_once(';')?;
    let known = [("OLEDB", OLEDB, "dbPr"), ("ODBC", ODBC, "dbPr"), ("URL", WEB, "webPr"), ("TEXT", TEXT_FILE, "textPr")];
    let (_, kind, element) = known.into_iter().find(|(own, ..)| own.eq_ignore_ascii_case(kind))?;
    Some((kind, element, rest.to_owned()))
}

/// A connection string without its password, which the connection keeps only when it may.
fn without_password(source: &str) -> String {
    source.split_inclusive(';').filter(|part| {
        let name = part.split('=').next().unwrap_or_default().trim();
        !["PWD", "PASSWORD"].iter().any(|own| own.eq_ignore_ascii_case(name))
    }).collect()
}

fn argument() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

/// Where the source of a connection of this element is kept.
fn source_attribute(element: &str) -> &'static str {
    match element {
        "webPr" => "url",
        "textPr" => "sourceFile",
        _ => "connection",
    }
}

/// A text, or a list of its pieces.
pub(super) fn joined(value: &AutoValue) -> Result<String, AutoError> {
    if let AutoValue::Array(pieces) = value {
        return pieces.values.iter().map(|piece| piece.as_text().ok_or_else(geometry::type_mismatch)).collect();
    }
    value.as_text().ok_or_else(geometry::type_mismatch)
}

impl WorkbookAutomation {
    pub(super) fn register_connections(handlers: &mut Handlers<Self>) {
        for class in BOTH {
            handlers.on("WorkbookConnection", class, Get, |m, t, c| {
                no_args(c)?;
                let (wanted, class) = if c.member.name == "ODBCConnection" { (ODBC, "ODBCConnection") } else { (OLEDB, "OLEDBConnection") };
                if m.query_setting(t, At::Connection, "type")?.as_deref() != Some(wanted) {
                    return Err(failed());
                }
                let ObjectKey::BookPart { part, .. } = &t.key else { return Err(failed()) };
                Ok(book_object(class, Self::queries_book(t)?, part.clone()))
            });
            handlers.on(class, "Refreshing", Get, |m, t, c| {
                no_args(c)?;
                m.query_setting(t, At::Connection, "type")?;
                Ok(AutoValue::Bool(false))
            });
            handlers.on(class, "CancelRefresh", Method, |m, t, c| {
                no_args(c)?;
                m.query_setting(t, At::Connection, "type")?;
                Ok(AutoValue::Empty)
            });
            // No connection is ever refreshed here, so it has no date.
            handlers.on(class, "RefreshDate", Get, |m, t, c| {
                no_args(c)?;
                m.query_setting(t, At::Connection, "type")?;
                Err(failed())
            });
            for kind in [Get, Put] {
                handlers.on(class, "Connection", kind, Self::query_connection);
            }
        }
        handlers.on("OLEDBConnection", "OLAP", Get, |m, t, c| {
            no_args(c)?;
            m.of_its_kind(t)?;
            Ok(AutoValue::Bool(m.with_cube(t)?))
        });
        handlers.on("OLEDBConnection", "LocalConnection", Get, |m, t, c| {
            no_args(c)?;
            m.of_its_kind(t)?;
            Err(failed())
        });
        for (member, ..) in CUBE {
            handlers.on("OLEDBConnection", member, Get, |m, t, c| {
                no_args(c)?;
                m.of_its_kind(t)?;
                let (_, name, default, error) = *CUBE.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                if !m.with_cube(t)? {
                    return Err(AutoError::excel(error, "Application-defined or object-defined error"));
                }
                let held = m.query_setting(t, At::Connection, name)?.and_then(|text| text.parse().ok());
                Ok(match default {
                    -1 => AutoValue::Bool(held != Some(0)),
                    default => AutoValue::I4(held.unwrap_or(default as i32)),
                })
            });
            handlers.on("OLEDBConnection", member, Put, |m, t, c| {
                m.of_its_kind(t)?;
                let (_, name, default, error) = *CUBE.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                if !m.with_cube(t)? {
                    return Err(AutoError::excel(error, "Application-defined or object-defined error"));
                }
                let value = if default == -1 { -i64::from(geometry::boolean(one(c)?)?) } else { geometry::integer(one(c)?)? };
                if default != -1 && !(0..=1_048_576).contains(&value) {
                    return Err(argument());
                }
                m.set_query_setting(t, At::Connection, name, (value != default).then(|| value.to_string()))
            });
        }
        for class in BOTH {
            // A cube is never read in the background.
            handlers.on(class, "BackgroundQuery", Get, |m, t, c| {
                no_args(c)?;
                m.of_its_kind(t)?;
                if m.with_cube(t)? { Err(argument()) } else { m.background(t) }
            });
            handlers.on(class, "BackgroundQuery", Put, |m, t, c| {
                m.of_its_kind(t)?;
                if m.with_cube(t)? { Err(argument()) } else { m.put_background(t, geometry::boolean(one(c)?)?) }
            });
            // Only what a query of the workbook uses can be refreshed.
            handlers.on(class, "EnableRefresh", Get, |m, t, c| {
                no_args(c)?;
                m.of_its_kind(t)?;
                Ok(AutoValue::Bool(m.in_use(t)? && !m.query_setting(t, At::Connection, ":disableRefresh")?.is_some_and(|text| on(&text))))
            });
            handlers.on(class, "EnableRefresh", Put, |m, t, c| {
                m.of_its_kind(t)?;
                let value = geometry::boolean(one(c)?)?;
                if !m.in_use(t)? {
                    return Err(failed());
                }
                m.set_query_setting(t, At::Connection, ":disableRefresh", (!value).then(|| "1".to_owned()))
            });
        }
        handlers.on("OLEDBConnection", "IsConnected", Get, |m, t, c| {
            no_args(c)?;
            m.query_setting(t, At::Connection, "type")?;
            Ok(AutoValue::Bool(false))
        });
        for kind in [Get, Put] {
            handlers.on("ODBCConnection", "SourceData", kind, |m, t, _| {
                m.of_its_kind(t)?;
                Err(failed())
            });
        }
        for class in ALL {
            // A query table's own texts are read in query_tables.rs.
            if *class != "QueryTable" {
                handlers.on(class, "CommandText", Get, Self::command_text);
            }
            handlers.on(class, "CommandText", Put, Self::command_text);
            handlers.on(class, "CommandType", Get, |m, t, c| {
                no_args(c)?;
                m.of_its_kind(t)?;
                let kind = m.query_setting(t, At::Connection, "type")?;
                if kind.as_deref() == Some(WEB) {
                    return Err(failed());
                }
                let database = matches!(kind.as_deref(), Some(OLEDB | ODBC));
                let held = m.query_setting(t, At::Text, "commandType")?.and_then(|text| text.parse().ok());
                Ok(AutoValue::I4(held.unwrap_or(if database { 2 } else { 0 })))
            });
            handlers.on(class, "CommandType", Put, |m, t, c| {
                let value = geometry::integer(one(c)?)?;
                m.of_its_kind(t)?;
                // XlCmdType; ODBC knows only xlCmdSql.
                match m.query_setting(t, At::Connection, "type")?.as_deref() {
                    Some(OLEDB) if (1..=8).contains(&value) => {}
                    Some(ODBC) if value == 2 => {}
                    _ => return Err(argument()),
                }
                m.set_query_setting(t, At::Text, "commandType", (value != 2).then(|| value.to_string()))
            });
        }
        handlers.on("QueryTable", "Sql", Put, Self::command_text);
        handlers.on("QueryTable", "EditWebPage", Get, |m, t, c| {
            no_args(c)?;
            Ok(m.query_setting(t, At::Text, "editPage")?.map_or(AutoValue::Empty, |text| AutoValue::text(&text)))
        });
        handlers.on("QueryTable", "EditWebPage", Put, |m, t, c| {
            m.web_only(t, At::Text)?;
            let text = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
            m.set_query_setting(t, At::Text, "editPage", (!text.is_empty()).then_some(text))
        });
        for (member, .., classes) in SWITCHES {
            for class in classes {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, default, opposite, _) = *SWITCHES.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    m.web_only(t, at)?;
                    Ok(AutoValue::Bool(m.query_setting(t, at, name)?.map_or(default, |text| on(&text)) != opposite))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default, opposite, _) = *SWITCHES.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    m.web_only(t, at)?;
                    let value = geometry::boolean(one(c)?)? != opposite;
                    m.set_query_setting(t, at, name, (value != default).then(|| if value { "1" } else { "0" }.to_owned()))
                });
            }
        }
        for (member, .., classes) in WORDS {
            for class in classes {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, _) = *WORDS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    m.web_only(t, at)?;
                    Ok(AutoValue::text(&m.query_setting(t, at, name)?.unwrap_or_default()))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, _) = *WORDS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    m.web_only(t, at)?;
                    let text = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
                    m.set_query_setting(t, at, name, (!text.is_empty()).then_some(text))
                });
            }
        }
        for (member, .., classes) in AMOUNTS {
            for class in classes {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    m.of_its_kind(t)?;
                    let (_, at, name, default, ..) = *AMOUNTS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    Ok(AutoValue::I4(m.query_setting(t, at, name)?.and_then(|text| text.parse().ok()).unwrap_or(default as i32)))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default, least, most, _) = *AMOUNTS.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    let value = geometry::integer(one(c)?)?;
                    if !(least..=most).contains(&value) {
                        return Err(argument());
                    }
                    m.set_query_setting(t, at, name, (value != default).then(|| value.to_string()))
                });
            }
        }
        for (member, .., classes) in SEVERAL {
            for class in classes {
                handlers.on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let (_, at, name, default, all, _) = *SEVERAL.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    m.web_only(t, at)?;
                    let held = m.query_setting(t, at, name)?;
                    Ok(AutoValue::I4(all.iter().find(|(_, text)| Some(*text) == held.as_deref()).map_or(default, |(number, _)| *number) as i32))
                });
                handlers.on(class, member, Put, |m, t, c| {
                    let (_, at, name, default, all, _) = *SEVERAL.iter().find(|(own, ..)| *own == c.member.name).ok_or_else(failed)?;
                    m.of_its_kind(t)?;
                    m.web_only(t, at)?;
                    let value = geometry::integer(one(c)?)?;
                    let (_, text) = all.iter().find(|(number, _)| *number == value).ok_or_else(failed)?;
                    m.set_query_setting(t, at, name, (value != default).then(|| (*text).to_owned()))
                });
            }
        }
        handlers.on("QueryTable", "WebSelectionType", Get, |m, t, c| {
            no_args(c)?;
            m.web_only(t, At::Text)?;
            Ok(AutoValue::I4(m.web_selection(t)?))
        });
        handlers.on("QueryTable", "WebSelectionType", Put, |m, t, c| {
            m.web_only(t, At::Text)?;
            let value = geometry::integer(one(c)?)?;
            // Any other number means all tables (Excel 16.0.20729).
            m.set_query_setting(t, At::Text, "htmlTables", (value != 1).then(|| "1".to_owned()))?;
            let tables = m.query_setting(t, At::Text, ":tables")?;
            m.set_query_setting(t, At::Text, ":tables", (value == 3).then(|| tables.unwrap_or_default()))
        });
        handlers.on("QueryTable", "WebTables", Get, |m, t, c| {
            no_args(c)?;
            m.web_only(t, At::Text)?;
            if m.web_selection(t)? != 3 {
                return Err(failed());
            }
            Ok(AutoValue::text(&m.query_setting(t, At::Text, ":tables")?.unwrap_or_default()))
        });
        handlers.on("QueryTable", "WebTables", Put, |m, t, c| {
            m.web_only(t, At::Text)?;
            let text = one(c)?.as_text().ok_or_else(geometry::type_mismatch)?;
            if m.web_selection(t)? != 3 {
                return Err(failed());
            }
            m.set_query_setting(t, At::Text, ":tables", Some(text))
        });
        // Neither a data model nor a feed is behind a connection here.
        for member in ["ModelTables", "ModelConnection", "WorksheetDataConnection", "DataFeedConnection"] {
            handlers.on("WorkbookConnection", member, Get, |m, t, c| {
                no_args(c)?;
                m.query_setting(t, At::Connection, "type")?;
                Err(failed())
            });
        }
        // The cells that query tables on the connection filled.
        handlers.on("WorkbookConnection", "Ranges", Get, |m, t, c| {
            no_args(c)?;
            m.query_setting(t, At::Connection, "type")?;
            let ObjectKey::BookPart { part, .. } = &t.key else { return Err(failed()) };
            Ok(book_object("Ranges", Self::queries_book(t)?, part.clone()))
        });
        handlers.on("Ranges", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.connection_ranges(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("Ranges", member, Get, |m, t, c| {
                let place = usize::try_from(geometry::integer(one(c)?)? - 1).ok();
                let ranges = m.connection_ranges(t)?;
                let (sheet, area) = *place.and_then(|place| ranges.get(place)).ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                m.area_object(&of_sheet(Self::queries_book(t)?, sheet, "QueryTables", ReportItem::QueryTables), area)
            });
        }
        handlers.on("QueryTable", "Recordset", Get, |m, t, c| {
            no_args(c)?;
            m.query_table(t)?;
            Err(failed())
        });
        handlers.on("QueryTable", "ListObject", Get, |m, t, c| {
            no_args(c)?;
            let table = m.query_table(t)?;
            let part = table.list.ok_or_else(failed)?;
            let (workbook, ..) = Self::report_key(t)?;
            Ok(AutoValue::Object(of_sheet(workbook, table.sheet, "ListObject", ReportItem::ListObject(part))))
        });
        handlers.on("ListObject", "QueryTable", Get, |m, t, c| {
            no_args(c)?;
            let table = m.query_of_list(t)?;
            let (workbook, ..) = Self::report_key(t)?;
            Ok(AutoValue::Object(of_sheet(workbook, table.sheet, "QueryTable", ReportItem::QueryTable(table.key))))
        });
        // XlListObjectSourceType: xlSrcRange, xlSrcQuery.
        handlers.on("ListObject", "SourceType", Get, |m, t, c| {
            no_args(c)?;
            let part = Self::table_part(t)?;
            m.read_host(t, |session, sheet, _| {
                Ok(AutoValue::I4(match Self::table_of(session, sheet, &part)?.source {
                    None => 1,
                    Some(calc_doc_model::TableSource::Xml) => 2,
                    Some(calc_doc_model::TableSource::Query { .. }) => 3,
                }))
            })
        });
        handlers.on("ListObject", "Unlink", Method, |m, t, c| {
            no_args(c)?;
            let table = m.query_of_list(t)?;
            m.unlink_list(t, &table)?;
            let mut queries = m.held_queries(t)?;
            queries.tables.retain(|own| own.key != table.key);
            m.set_queries(t, queries)
        });
        handlers.on("QueryTable", "Parameters", Get, |m, t, c| {
            no_args(c)?;
            let table = m.query_table(t)?;
            let (workbook, ..) = Self::report_key(t)?;
            Ok(AutoValue::Object(of_sheet(workbook, table.sheet, "Parameters", ReportItem::QueryTable(table.key))))
        });
        handlers.on("Parameters", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.query_table(t)?;
            Ok(AutoValue::I4(0))
        });
        for member in ["Add", "Add2"] {
            handlers.on("Connections", member, Method, Self::add_connection);
        }
    }

    /// The query that fills a table.
    fn query_of_list(&self, target: &ObjectRef) -> Result<QueryTable, AutoError> {
        let part = Self::table_part(target)?;
        self.invoke_named(target, "Name", Get, &[])?;
        self.held_queries(target)?.tables.into_iter().find(|own| own.list.as_ref() == Some(&part)).ok_or_else(failed)
    }

    /// The table that `query` fills stays without it.
    pub(super) fn unlink_list(&self, target: &ObjectRef, query: &QueryTable) -> Result<(), AutoError> {
        self.with_write(|session| {
            let mut tables = session.host().model().definitions().tables().to_vec();
            for table in tables.iter_mut().filter(|table| query.list.as_ref() == Some(&table.part)) {
                table.source = None;
            }
            let receipt = session.dispatch(SkinIntent::Edit { edits: vec![CellEdit::Tables(tables)] });
            if receipt.accepted() { Ok(AutoValue::Empty) } else { Err(failed()) }
        })?;
        let own = of_sheet(Self::queries_book(target)?, query.sheet, "QueryTable", ReportItem::QueryTable(query.key));
        self.drop_result_name(&own, query)
    }

    fn connection_ranges(&self, target: &ObjectRef) -> Result<Vec<(SheetId, GridArea)>, AutoError> {
        let queries = self.held_queries(target)?;
        let id = connection_of(&queries, self.place_in(target, &queries)?).ok_or_else(failed)?.id;
        let mut found = Vec::new();
        for table in queries.tables.iter().filter(|table| table.connection == id && table.list.is_none()) {
            if let Some(area) = self.result_area(target, table)? {
                found.push((table.sheet, area));
            }
        }
        Ok(found)
    }

    /// XlWebSelectionType: the page, all its tables, or those listed.
    fn web_selection(&self, target: &ObjectRef) -> Result<i32, AutoError> {
        let tables = self.query_setting(target, At::Text, "htmlTables")?.is_some_and(|text| on(&text));
        Ok(match (tables, self.query_setting(target, At::Text, ":tables")?) {
            (false, _) => 1,
            (true, None) => 2,
            (true, Some(_)) => 3,
        })
    }

    /// Only a query of a web page has settings for one.
    fn web_only(&self, target: &ObjectRef, at: At) -> Result<(), AutoError> {
        match at == At::Text && self.query_setting(target, At::Connection, "type")?.as_deref() != Some(WEB) {
            true => Err(failed()),
            false => Ok(()),
        }
    }

    /// `OLEDBConnection` and `ODBCConnection` of a connection that changed its kind since are gone.
    pub(super) fn of_its_kind(&self, target: &ObjectRef) -> Result<(), AutoError> {
        let wanted = match class_name(target) {
            "OLEDBConnection" => OLEDB,
            "ODBCConnection" => ODBC,
            _ => return Ok(()),
        };
        if self.query_setting(target, At::Connection, "type")?.as_deref() == Some(wanted) { Ok(()) } else { Err(failed()) }
    }

    fn with_cube(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        Ok(self.query_setting(target, At::Text, "commandType")?.as_deref() == Some("1"))
    }

    fn in_use(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        let queries = self.held_queries(target)?;
        let id = connection_of(&queries, self.place_in(target, &queries)?).ok_or_else(failed)?.id;
        Ok(queries.tables.iter().any(|table| table.connection == id))
    }

    /// `BackgroundQuery` of a connection, which the query of a database or a page has it from.
    pub(super) fn background(&self, target: &ObjectRef) -> Reply {
        Ok(AutoValue::Bool(self.query_setting(target, At::Connection, "background")?.is_some_and(|text| on(&text))))
    }

    pub(super) fn put_background(&self, target: &ObjectRef, value: bool) -> Reply {
        self.set_query_setting(target, At::Connection, "background", value.then(|| "1".to_owned()))
    }

    fn command_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.of_its_kind(target)?;
        if self.query_setting(target, At::Connection, "type")?.as_deref() == Some(WEB) {
            return Err(AutoError::excel(7, "Out of memory"));
        }
        if !matches!(self.query_setting(target, At::Connection, "type")?.as_deref(), Some(OLEDB | ODBC)) {
            return Err(failed());
        }
        if call.member.invoke == Get {
            no_args(call)?;
            return Ok(AutoValue::text(&self.query_setting(target, At::Text, "command")?.unwrap_or_default()));
        }
        let text = joined(one(call)?)?;
        self.set_query_setting(target, At::Text, "command", (!text.is_empty()).then_some(text))
    }

    /// `Connection =` of a query or a connection that reads no text file. It takes the kind that the text has.
    pub(super) fn put_source(&self, target: &ObjectRef, text: &str) -> Reply {
        self.of_its_kind(target)?;
        let (kind, element, source) = source_of(text).filter(|(kind, ..)| *kind != TEXT_FILE).ok_or_else(failed)?;
        let password = self.query_setting(target, At::Connection, "savePassword")?.is_some_and(|text| on(&text));
        self.change_query(target, |queries, place| {
            let id = connection_of(queries, place).map(|own| own.id);
            let Some(own) = queries.connections.iter_mut().find(|own| Some(own.id) == id) else { return };
            if own.element != element {
                own.source.clear();
            }
            if own.attributes.get("type").is_none_or(|held| held != kind) {
                own.source.remove("commandType");
                for gone in ["odcFile", "onlyUseConnectionFile"] {
                    own.attributes.remove(gone);
                }
            }
            own.attributes.insert("type".into(), kind.to_owned());
            own.element = element.to_owned();
            own.source.insert(source_attribute(element).into(), if password { source } else { without_password(&source) });
        })
    }

    /// `Add2(Name, Description, ConnectionString, CommandText, lCmdtype, CreateModelConnection, ImportRelationships)`.
    /// Nothing is opened.
    fn add_connection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(4..=7).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        for place in [5, 6] {
            if !call.arg(place).is_missing() && geometry::boolean(call.arg(place))? {
                return Err(AutoError::not_modelled("Connections.Add2 for the data model", QUERIES));
            }
        }
        let words = |place: usize| joined(call.arg(place));
        let (name, about, command) = (words(0)?, words(1)?, words(3)?);
        // Files and pages are only for query tables.
        let (kind, element, source) = source_of(&words(2)?).filter(|(kind, ..)| matches!(*kind, OLEDB | ODBC)).ok_or_else(argument)?;
        let kind_of_command = if call.arg(4).is_missing() { 2 } else { geometry::integer(call.arg(4))? };
        let mut queries = self.held_queries(target)?;
        let mut connection = Self::new_connection(&queries, &name, &about, (kind, element, &source), &command, kind_of_command);
        connection.attributes.insert("background".into(), "1".into());
        let id = connection.id;
        queries.connections.push(connection);
        self.set_queries(target, queries)?;
        Ok(book_object("WorkbookConnection", Self::queries_book(target)?, BookPart::Connection(id)))
    }

    /// A connection with a name that is free.
    pub(super) fn new_connection(queries: &Queries, name: &str, about: &str, (kind, element, source): (&str, &str, &str), command: &str, command_kind: i64) -> Connection {
        let taken = |name: &str| queries.connections.iter().any(|own| own.attributes.get("name").is_some_and(|held| held.eq_ignore_ascii_case(name)));
        let stem = if name.is_empty() { "Connection" } else { name };
        let name = std::iter::once(stem.to_owned()).chain((1u32..).map(|number| format!("{stem}{number}"))).find(|name| !taken(name)).expect("a free name");
        let id = queries.connections.iter().map(|own| own.id).max().unwrap_or(0) + 1;
        let mut attributes = Attributes::from([("name".to_owned(), name), ("type".to_owned(), kind.to_owned()), ("refreshedVersion".to_owned(), "0".to_owned())]);
        if !about.is_empty() {
            attributes.insert("description".into(), about.to_owned());
        }
        let mut held = Attributes::from([(source_attribute(element).to_owned(), source.to_owned())]);
        if element == "dbPr" {
            if !command.is_empty() {
                held.insert("command".into(), command.to_owned());
            }
            if command_kind != 2 {
                held.insert("commandType".into(), command_kind.to_string());
            }
        }
        Connection { id, attributes, element: element.into(), source: held, columns: Vec::new() }
    }
}
