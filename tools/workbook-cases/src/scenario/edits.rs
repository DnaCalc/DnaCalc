//! Steps that only the workbook fuzzer's cases have: edits a person makes that no recorded case takes yet, so
//! the Excel job does not know them. Each is dispatched as the application dispatches it.

use super::{
    CellRef, Drive, RangeRef, area_of, change_table, key_at, key_of, received, send, sheet_id,
    table_part,
};
use calc_doc_model::Table;
use calc_host::value::{CellKey, GridArea};
use calc_host::{
    CopySnapshot, FilterChange, FilterCriteria, FilterOperator, FilterPredicate, FormulaForm,
    HostSession, PasteMode, PasteSource, SkinIntent, TableChange, WorkbookCommand,
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Edit {
    /// `except-tables`: the mode that calculates everything but data tables.
    ExceptTables,
    /// `calculate-due`: a sheet, of which only what is out of date or volatile is calculated.
    Due {
        sheet: String,
    },
    /// `paste-text`: the first cell, and text copied elsewhere, with tabs between columns and line ends between rows.
    /// Pasted as the application does, which first makes room under a table.
    PasteText {
        to: CellRef,
        rows: Vec<Vec<String>>,
    },
    /// `hide-rows`, `show-rows`: sheet, first row, count.
    Rows {
        sheet: String,
        first: u32,
        count: u32,
        hidden: bool,
    },
    /// `filter`: a range with its header row, the column in it from 1, and a condition such as `>1`.
    Filter {
        range: RangeRef,
        column: u32,
        condition: String,
    },
    /// `filter-off`, `filter-again`: sheet.
    FilterOff {
        sheet: String,
    },
    FilterAgain {
        sheet: String,
    },
    /// `cut`: the range and where its first cell goes.
    Cut {
        from: RangeRef,
        to: CellRef,
    },
    /// `insert-cells`, `delete-cells`: the range, and whether cells move along `rows` or `cols`.
    Shift {
        range: RangeRef,
        down: bool,
        insert: bool,
    },
    /// `paste-values`, `paste-transposed`: the range copied and the first cell of the place.
    Paste {
        from: RangeRef,
        to: CellRef,
        transposed: bool,
    },
    /// `array`: a formula entered with Ctrl+Shift+Enter over a range.
    Array {
        range: RangeRef,
        formula: String,
    },
    /// `enter`: one text entered into every cell of a range with Ctrl+Enter.
    Enter {
        range: RangeRef,
        text: String,
    },
    /// `table-add`: a range with its header row, and the name.
    TableAdd {
        range: RangeRef,
        name: String,
    },
    /// `table-unlist`: the table becomes plain cells.
    TableUnlist {
        table: String,
    },
    /// `table-totals`: the total row shown or not.
    TableTotals {
        table: String,
        shown: bool,
    },
    /// `table-total`: a column's function in the total row, such as `sum`.
    TableTotal {
        table: String,
        column: String,
        function: String,
    },
    TableColumnRename {
        table: String,
        column: String,
        to: String,
    },
    /// `table-insert-column`, `table-delete-column`: at the column of this name.
    TableColumn {
        table: String,
        column: String,
        insert: bool,
    },
    /// `table-insert-row`, `table-delete-row`: at the data row of this number, from 1.
    TableRow {
        table: String,
        row: u32,
        insert: bool,
    },
}

/// How a step's arguments are read.
pub(super) struct Args<'a> {
    pub text: &'a dyn Fn(usize) -> Result<String, String>,
    pub whole: &'a dyn Fn(usize) -> Result<u32, String>,
    pub flag: &'a dyn Fn(usize) -> Result<bool, String>,
    pub cell: &'a dyn Fn(usize) -> Result<CellRef, String>,
    pub range: &'a dyn Fn(usize) -> Result<RangeRef, String>,
}

/// How many arguments `op` takes; `None` for an operation that is not one of these.
pub(super) fn arity(op: &str) -> Option<usize> {
    Some(match op {
        "except-tables" => 0,
        "calculate-due" | "filter-off" | "filter-again" | "table-unlist" => 1,
        "cut"
        | "paste-text"
        | "insert-cells"
        | "delete-cells"
        | "paste-values"
        | "paste-transposed"
        | "array"
        | "enter"
        | "table-add"
        | "table-totals"
        | "table-insert-column"
        | "table-delete-column"
        | "table-insert-row"
        | "table-delete-row" => 2,
        "hide-rows" | "show-rows" | "filter" | "table-total" | "table-column-rename" => 3,
        _ => return None,
    })
}

pub(super) fn read(op: &str, args: &Args<'_>) -> Result<Edit, String> {
    let Args {
        text,
        whole,
        flag,
        cell,
        range,
    } = args;
    let insert = op.contains("insert");
    Ok(match op {
        "except-tables" => Edit::ExceptTables,
        "calculate-due" => Edit::Due { sheet: text(0)? },
        "paste-text" => Edit::PasteText {
            to: cell(0)?,
            rows: (text(1)?.split('\n'))
                .map(|row| row.split('\t').map(str::to_owned).collect())
                .collect(),
        },
        "hide-rows" | "show-rows" => Edit::Rows {
            sheet: text(0)?,
            first: whole(1)?,
            count: whole(2)?,
            hidden: op == "hide-rows",
        },
        "filter" => Edit::Filter {
            range: range(0)?,
            column: whole(1)?,
            condition: text(2)?,
        },
        "filter-off" => Edit::FilterOff { sheet: text(0)? },
        "filter-again" => Edit::FilterAgain { sheet: text(0)? },
        "cut" => {
            // The target is its first cell, or a range as large as the one that is cut.
            let (from, to) = (range(0)?, range(1)?);
            let size = |range: &RangeRef| (range.last.0 - range.first.0, range.last.1 - range.first.1);
            if to.first != to.last && size(&from) != size(&to) {
                return Err(format!("{op}: the target has another size than what is cut"));
            }
            Edit::Cut { from, to: CellRef { sheet: to.sheet, at: to.first } }
        }
        "insert-cells" | "delete-cells" => {
            let down = match text(1)?.as_str() {
                "rows" => true,
                "cols" => false,
                other => return Err(format!("{op}: {other:?} is neither rows nor cols")),
            };
            Edit::Shift {
                range: range(0)?,
                down,
                insert,
            }
        }
        "paste-values" | "paste-transposed" => Edit::Paste {
            from: range(0)?,
            to: cell(1)?,
            transposed: op == "paste-transposed",
        },
        "array" => Edit::Array {
            range: range(0)?,
            formula: text(1)?,
        },
        "enter" => Edit::Enter {
            range: range(0)?,
            text: text(1)?,
        },
        "table-add" => Edit::TableAdd {
            range: range(0)?,
            name: text(1)?,
        },
        "table-unlist" => Edit::TableUnlist { table: text(0)? },
        "table-totals" => Edit::TableTotals {
            table: text(0)?,
            shown: flag(1)?,
        },
        "table-total" => Edit::TableTotal {
            table: text(0)?,
            column: text(1)?,
            function: text(2)?,
        },
        "table-column-rename" => Edit::TableColumnRename {
            table: text(0)?,
            column: text(1)?,
            to: text(2)?,
        },
        "table-insert-column" | "table-delete-column" => Edit::TableColumn {
            table: text(0)?,
            column: text(1)?,
            insert,
        },
        "table-insert-row" | "table-delete-row" => Edit::TableRow {
            table: text(0)?,
            row: whole(1)?,
            insert,
        },
        other => return Err(format!("the harness knows no step {other:?}")),
    })
}

/// How the history tells of an agent's work.
pub(crate) fn history(session: &HostSession) -> calc_session_types::HistoryEntry {
    use calc_session_types::{ChangeKind, EntryId, HistoryEntry, Origin, Reversibility};
    HistoryEntry {
        id: EntryId(0),
        at: session.host().skin_stamp(),
        label: "Entry".into(),
        origin: Origin::Agent {
            agent: "Agent".into(),
            proposal: "1".into(),
        },
        kind: ChangeKind::Model,
        targets: Vec::new(),
        cells_touched: 1,
        reversibility: Reversibility::Reversible,
        group: Some("group".into()),
        proposal_unit: None,
        unreviewed: false,
    }
}

/// `>1`, `<=2`, `<>a`, `=3` or `a*` as a custom filter criterion; one without a sign asks for equality, as in Excel.
fn criterion(condition: &str) -> FilterCriteria {
    use FilterOperator::{Equal, Greater, GreaterEqual, Less, LessEqual, NotEqual};
    let signs = [
        ("<>", NotEqual),
        (">=", GreaterEqual),
        ("<=", LessEqual),
        (">", Greater),
        ("<", Less),
        ("=", Equal),
    ];
    let (operator, value) = signs
        .iter()
        .find_map(|(sign, operator)| Some((*operator, condition.strip_prefix(sign)?)))
        .unwrap_or((Equal, condition));
    let predicates = vec![FilterPredicate {
        operator,
        value: value.to_owned(),
    }];
    FilterCriteria::Custom {
        and: false,
        predicates,
    }
}

fn table_of(session: &HostSession, table: &str) -> Result<Table, String> {
    let part = table_part(session.host(), table)?;
    let tables = session.host().model().definitions().tables();
    tables
        .iter()
        .find(|held| held.part == part)
        .cloned()
        .ok_or_else(|| format!("no table {table:?}"))
}

/// The worksheet column of a table's column.
fn column_of(table: &Table, column: &str) -> Result<u32, String> {
    let place = table
        .columns
        .iter()
        .position(|name: &String| name.eq_ignore_ascii_case(column));
    place
        .map(|place| table.area.first().column() + place as u32)
        .ok_or_else(|| format!("table {} has no column {column:?}", table.display_name))
}

pub(super) fn apply(
    session: &mut HostSession,
    edit: &Edit,
    drive: &mut Drive,
) -> Result<(), String> {
    let revision = session.host().revision().get();
    let text = |error: calc_host::IntentError| error.to_string();
    match edit {
        Edit::ExceptTables => {
            let mode = SkinIntent::SetCalcMode(calc_host::CalcMode::AutomaticExceptTables);
            send(session, mode, drive)
        }
        Edit::PasteText { to, rows } => {
            let sheet = sheet_id(session.host(), &to.sheet)?;
            let columns = rows.iter().map(Vec::len).max().unwrap_or(1) as u32;
            let last = (to.at.0 + rows.len() as u32 - 1, to.at.1 + columns - 1);
            let area = GridArea::new(key_at(sheet, to.at)?, key_at(sheet, last)?)
                .map_err(|error| error.to_string())?;
            let paste = |session: &HostSession| {
                let source = calc_host::PasteSource::External(rows.clone());
                calc_host::prepare_paste(session.host(), source, area, PasteMode::All)
            };
            // What cannot be pasted moves nothing.
            paste(session)?;
            let (before, entry) = (session.before_paste(), history(session));
            let made = session.make_room_under_table(area, &entry)?;
            let receipt = session.dispatch_skin_paste(paste(session)?, entry);
            let done = received(session, receipt, drive);
            session.join_room(made, &before);
            done
        }
        Edit::Due { sheet } => {
            let sheet = sheet_id(session.host(), sheet)?;
            let calculate = SkinIntent::Calculate {
                scope: calc_host::CalcScope::Sheet(sheet),
                selection: calc_host::EvalSelection::DirtyAndVolatile,
            };
            send(session, calculate, drive)
        }
        Edit::Rows {
            sheet,
            first,
            count,
            hidden,
        } => {
            let sheet = sheet_id(session.host(), sheet)?;
            let command = WorkbookCommand::AxisFormat {
                sheet,
                rows: true,
                first: *first,
                count: *count,
                size_bits: None,
                hidden: Some(*hidden),
            };
            send(session, SkinIntent::Command(command), drive)
        }
        Edit::Filter {
            range,
            column,
            condition,
        } => {
            let area = area_of(session.host(), range)?;
            let change = FilterChange::EnableColumn {
                area,
                column: area.first().column() + column.saturating_sub(1),
                criteria: Some(criterion(condition)),
            };
            let sheet = area.sheet();
            // In a table it is the table's own filter.
            let tables = session.host().model().definitions().tables().iter();
            let part = tables.into_iter().find(|table| table.area.contains(area.first())).map(|table| table.part.clone());
            let command = match part {
                Some(part) => WorkbookCommand::TableFilter { sheet, revision, part, change },
                None => WorkbookCommand::AutoFilter { sheet, revision, change },
            };
            send(session, SkinIntent::Command(command), drive)
        }
        Edit::FilterOff { sheet } | Edit::FilterAgain { sheet } => {
            let sheet = sheet_id(session.host(), sheet)?;
            let off = matches!(edit, Edit::FilterOff { .. });
            let change = if off {
                FilterChange::Remove
            } else {
                FilterChange::Reapply
            };
            // `Worksheet.AutoFilter` is the filter of the active cell's table, also where the sheet has one.
            let command = match session.filtered_table_at_active_cell(sheet).filter(|_| !off) {
                Some(part) => WorkbookCommand::TableFilter { sheet, revision, part, change },
                None => WorkbookCommand::AutoFilter { sheet, revision, change },
            };
            send(session, SkinIntent::Command(command), drive)
        }
        Edit::Cut { from, to } => {
            let from = area_of(session.host(), from)?;
            let to = GridArea::cell(key_of(session.host(), to)?);
            send(
                session,
                SkinIntent::Copy {
                    from,
                    to,
                    cut: true,
                },
                drive,
            )
        }
        Edit::Shift {
            range,
            down,
            insert,
        } => {
            let area = area_of(session.host(), range)?;
            let command = WorkbookCommand::ShiftCells {
                area,
                down: *down,
                insert: *insert,
                from_after: false,
            };
            send(session, SkinIntent::Command(command), drive)
        }
        Edit::Paste {
            from,
            to,
            transposed,
        } => {
            let from = area_of(session.host(), from)?;
            let to = GridArea::cell(key_of(session.host(), to)?);
            let snapshot =
                CopySnapshot::capture_copy(session.host(), &[from]).map_err(|error| error.to_string())?;
            let source = PasteSource::Snapshot {
                snapshot: &snapshot,
                cut: false,
            };
            let mode = if *transposed {
                PasteMode::All
            } else {
                PasteMode::Values
            };
            let plan =
                calc_host::prepare_paste_oriented(session.host(), source, to, mode, *transposed)?;
            send(
                session,
                SkinIntent::Command(WorkbookCommand::Paste(plan)),
                drive,
            )
        }
        Edit::Array { range, formula } => {
            let area = area_of(session.host(), range)?;
            let edit = session.prepare_legacy_array(area, formula).map_err(text)?;
            use calc_session_types as types;
            let entry = types::HistoryEntry {
                id: types::EntryId(1),
                at: types::Stamp {
                    workbook: types::WorkbookId(1),
                    model: types::Revision(session.host().revision().get()),
                    view: types::Revision(0),
                    calc: types::CalcGeneration(0),
                },
                label: "Array formula".into(),
                origin: types::Origin::Automation,
                kind: types::ChangeKind::Model,
                targets: Vec::new(),
                cells_touched: 0,
                reversibility: types::Reversibility::Reversible,
                group: None,
                proposal_unit: None,
                unreviewed: false,
            };
            let receipt = session.dispatch_skin_edit(vec![edit], entry);
            received(session, receipt, drive)
        }
        Edit::Enter { range, text } => {
            let entries = vec![(area_of(session.host(), range)?, text.as_str().into())];
            let (form, regional) = (FormulaForm::Dynamic, true);
            send(
                session,
                SkinIntent::EnterEntries {
                    entries,
                    form,
                    regional,
                },
                drive,
            )
        }
        Edit::TableAdd { range, name } => {
            let area = area_of(session.host(), range)?;
            change_table(
                session,
                TableChange::Create {
                    area,
                    name: name.clone(),
                },
                drive,
            )
        }
        Edit::TableUnlist { table } => {
            let part = table_part(session.host(), table)?;
            change_table(session, TableChange::Unlist { part }, drive)
        }
        Edit::TableTotals { table, shown } => {
            let held = table_of(session, table)?;
            let change = TableChange::Options {
                part: held.part,
                headers: held.header_rows > 0,
                totals: *shown,
                style: held.style.name.unwrap_or_default(),
                row_stripes: held.style.row_stripes,
                column_stripes: held.style.column_stripes,
                first_column: held.style.first_column,
                last_column: held.style.last_column,
            };
            change_table(session, change, drive)
        }
        Edit::TableTotal {
            table,
            column,
            function,
        } => {
            let held = table_of(session, table)?;
            let (column, function) = (column_of(&held, column)?, function.clone());
            change_table(
                session,
                TableChange::Total {
                    part: held.part,
                    column,
                    function,
                },
                drive,
            )
        }
        Edit::TableColumnRename { table, column, to } => {
            let held = table_of(session, table)?;
            let (column, name) = (column_of(&held, column)?, to.clone());
            change_table(
                session,
                TableChange::RenameColumn {
                    part: held.part,
                    column,
                    name,
                },
                drive,
            )
        }
        Edit::TableColumn {
            table,
            column,
            insert,
        } => {
            let held = table_of(session, table)?;
            let column = column_of(&held, column)?;
            let cells = area_between(
                &held,
                (held.area.first().row(), column),
                (held.area.last().row(), column),
            )?;
            let part = held.part;
            let change = if *insert {
                TableChange::InsertColumn { part, cells }
            } else {
                TableChange::DeleteColumn { part, cells }
            };
            change_table(session, change, drive)
        }
        Edit::TableRow { table, row, insert } => {
            let held = table_of(session, table)?;
            let (first, last) = (held.area.first(), held.area.last());
            let row = first.row() + held.header_rows + row.saturating_sub(1);
            if row + held.totals_rows > last.row() {
                return Err(format!(
                    "table {table} has no data row at worksheet row {row}"
                ));
            }
            let cells = area_between(&held, (row, first.column()), (row, last.column()))?;
            change_table(
                session,
                TableChange::ShiftRow {
                    part: held.part,
                    cells,
                    insert: *insert,
                },
                drive,
            )
        }
    }
}

fn area_between(table: &Table, first: (u32, u32), last: (u32, u32)) -> Result<GridArea, String> {
    let key = |at| -> Result<CellKey, String> { key_at(table.sheet, at) };
    GridArea::new(key(first)?, key(last)?).map_err(|error| error.to_string())
}
