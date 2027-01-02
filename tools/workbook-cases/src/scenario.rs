//! `cargo xtask scenario [--case <name>]... [--root <dir>] [--build <n>] [--out <dir>] [--record]`: the engine
//! corpus (bead dc-h97ny). Each case under `crates/calc-host/tests/fixtures/engine` is a workbook
//! with a step script; Excel's reading of the whole workbook after the open and after every step
//! is committed beside it (`excel.json`), and this command replays the script in DNA Calc and
//! compares the workbook after every step. The format and the counting rules are in that folder's
//! `README.md`.
//!
//! For each case (a sub-directory holding `scenario.json`; one without `excel.json` is listed as
//! awaiting its Excel reading and is not judged):
//!
//! 1. Excel's states are rebuilt from the deltas of `excel.json`, and each is checked against the
//!    counts and the digest the file gives for it. `scenario_sha256` and `book_sha256` must be the
//!    hashes of the two other files. A case that fails these checks is not judged (exit 1). Where
//!    Excel's `book.xlsx` is not kept, `excel.json` states no hash of it, and the workbook is made
//!    from what `scenario.json` says of it.
//! 2. `book.xlsx` is opened as the application opens a file: `HostSession::open` on the bytes, the
//!    file name set, the clock set, then `SkinIntent::Recalculate` driven to completion. The
//!    calculation mode is automatic (state 0 is Excel's reading in automatic mode). The locale is
//!    the one `excel.json` records (`environment`'s `user_culture`, `decimal_separator` and
//!    `thousands_separator`, made into a profile as `cargo xtask compare` makes a capture's);
//!    a reading that records none is replayed without a locale, and the case's line says so.
//! 3. Each step is dispatched as the `SkinIntent` the same Excel object-model call maps to in
//!    `calc_host::automation`, and the calculation is advanced until nothing is pending. A failed
//!    or waiting calculation is recorded with the state; it is never retried in a loop.
//! 4. The state is read through `calc_host::project` over every occupied cell of every sheet:
//!    values with their provenance, formula texts as the formula bar shows them
//!    (`calc_host::shown_formula`) and spill ranges.
//! 5. The state is compared with Excel's:
//!    - a formula cell (one Excel lists, or one DNA Calc holds a formula in) is matched,
//!      mismatched or refused. Only a value DNA Calc calculated matches; a file cache never does.
//!      A stale value of DNA Calc's own earlier calculation matches while the mode is manual or
//!      Excel's own formulas wait for a calculation, and is counted apart as held. An anchor also needs the same spill range and the same values
//!      in the cells it spills into (as `cargo xtask compare` judges a dynamic array, dc-677);
//!    - the cells a dynamic array spills into are not formula cells in Excel's listing; they are
//!      counted apart (`spilled`) and a difference there fails their anchor;
//!    - constants and formula texts are compared and counted apart;
//!    - on a `change_only_sheets` sheet a calculated value is compared by its type and by whether
//!      it changed since the previous state.
//!
//!    A step DNA Calc refuses (or the harness cannot dispatch: `data-table`, an unknown
//!    operation) that Excel carried out makes every formula cell from that state to the end of
//!    the case refused, and nothing else of those states is compared. A step both refused leaves
//!    both workbooks as they were and the comparison goes on.
//!
//! The clock NOW and TODAY read starts at `environment.time` and is moved to that time plus `k`
//! seconds before step `k`, but only before a step whose own dispatch recalculates the volatile
//! formulas anyway (`moves_clock`): `HostSession::set_clock` makes every volatile formula
//! pending, so moving it before any other step would itself cause a recalculation Excel's step
//! did not cause.
//!
//! Output: one line per case, the totals per step kind (state 0 has the kind `open`) and the
//! grand total with the pass rate over all formula cells (pass = matched; fail = mismatched +
//! refused). `--out <dir>` writes `summary.json` and one `<case>.json` with every difference;
//! `--build 20625` compares with what that build of Excel said, where it differed (`excel-20625.json` beside
//! `excel.json`), and otherwise with `excel.json`.
//!
//! `--record` writes `<root>/summary.json`, the committed record (sorted keys, no timestamps).
//! The test `committed_cases_are_no_worse_than_the_recorded_summary` fails when a case matches
//! fewer formula cells than the record says (or is another workbook or script); a case that
//! matches more passes, and `--record` writes the better numbers down.
//!
//! Exit codes: 0 when every case was judged, whatever the differences; 1 when a case could not be
//! judged (the reason is printed) or a file could not be written; 2 on a usage error.

use calc_host::value::{
    CalcValue, CellKey, ExcelText, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId, WorksheetErrorCode,
    workbook_names_equal,
};
use calc_host::{
    ArrayKind, Axis, AxisChange, AxisEdit, CalcMode, CalcScope, CellEdit, CellInput, CellText,
    EvalSelection, FiniteNumber, FormatPatch, FormatProfile, FormulaForm, HostOptions,
    HostProgress, HostSession, HostState, IterationSettings, MemorySource, NameEdit, NameScope,
    OpenPolicy, PackageRead, ProjectedValue, ProjectionRequest, Selection, SheetChange, SkinIntent,
    SortKey, SortOptions, TableChange, ValueChange, WorkbookCommand, current_region, project,
};
use calc_verdict::sha256_hex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

mod edits;
mod standins;
use edits::Edit;
pub(crate) use edits::history;
use standins::AddIns;

pub const USAGE: &str =
    "usage: cargo xtask scenario [--case <name>]... [--root <dir>] [--build <n>] [--out <dir>] [--record]";

const EXIT_UNJUDGED: u8 = 1;
const EXIT_USAGE: u8 = 2;

pub(crate) const SCENARIO_FORMAT: &str = "dnacalc-engine-scenario/1";
const EXCEL_FORMAT: &str = "dnacalc-engine-scenario-excel/1";
const SUMMARY_FORMAT: &str = "dnacalc-engine-scenario-summary/1";
const CASE_FORMAT: &str = "dnacalc-engine-scenario-case/1";
/// The cases' folder, under the repository root.
pub(crate) const DEFAULT_ROOT: &str = "crates/calc-host/tests/fixtures/engine";
/// The name DNA Calc opens every case's workbook under.
const BOOK_NAME: &str = "book.xlsx";
/// The most cells of one sheet the harness reads; a sheet that occupies more is not judged.
const CELL_LIMIT: u64 = 4_000_000;
/// The most advances one step's calculation is given.
const SETTLE_LIMIT: usize = 1_000_000;
/// The clock of a case whose Excel reading records no time: 2025-12-09 12:00.
pub(crate) const DEFAULT_CLOCK: f64 = 46_000.5;
const SECOND: f64 = 1.0 / 86_400.0;
/// What a case's line says when its Excel reading records no locale.
const NO_LOCALE: &str = "no locale recorded";
/// The step kinds, in the order of the README's table; state 0 is `open`.
const KINDS: [&str; 13] = [
    "open",
    "edit-input",
    "edit-formula",
    "structure",
    "sheet",
    "name",
    "range-op",
    "calc-control",
    "iteration",
    "data-table",
    "table",
    "async",
    "unknown",
];

/// A cell of a sheet: its 1-based row, then its 1-based column, so cells order row by row.
pub(crate) type At = (u32, u32);

fn column_name(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        letters.push(b'A' + ((column - 1) % 26) as u8);
        column = (column - 1) / 26;
    }
    letters.reverse();
    String::from_utf8(letters).expect("ASCII letters")
}

/// `A1` for row 1 of column 1.
pub(crate) fn cell_name((row, column): At) -> String {
    format!("{}{row}", column_name(column))
}

/// The cell `A1` names, when it lies on Excel's grid.
pub(crate) fn parse_cell(text: &str) -> Option<At> {
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (name, digits) = text.split_at(letters);
    if !(1..=3).contains(&letters)
        || digits.is_empty()
        || digits.len() > 7
        || digits.starts_with('0')
        || !digits.bytes().all(|digit| digit.is_ascii_digit())
    {
        return None;
    }
    let column = name.bytes().fold(0u32, |column, letter| {
        column * 26 + u32::from(letter.to_ascii_uppercase() - b'A' + 1)
    });
    let row: u32 = digits.parse().ok()?;
    (column <= MAX_COLUMNS && row <= MAX_ROWS).then_some((row, column))
}

/// The corners of `A1:B2` (or of the one cell `A1`), top-left first.
pub(crate) fn parse_range(text: &str) -> Option<(At, At)> {
    match text.split_once(':') {
        Some((first, last)) => {
            let (a, b) = (parse_cell(first)?, parse_cell(last)?);
            Some(((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))))
        }
        None => parse_cell(text).map(|at| (at, at)),
    }
}

pub(crate) fn range_name(first: At, last: At) -> String {
    format!("{}:{}", cell_name(first), cell_name(last))
}

/// A cell of a named sheet, as a step writes it: `Sheet!A1`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CellRef {
    pub(crate) sheet: String,
    pub(crate) at: At,
}

/// An area of a named sheet, as a step writes it: `Sheet!A1:B2` or `Sheet!A1`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RangeRef {
    pub(crate) sheet: String,
    pub(crate) first: At,
    pub(crate) last: At,
}

fn split_sheet(text: &str) -> Result<(&str, &str), String> {
    match text.rsplit_once('!') {
        Some((sheet, rest)) if !sheet.is_empty() => Ok((sheet, rest)),
        _ => Err(format!("{text:?} names no sheet (Sheet!A1)")),
    }
}

pub(crate) fn parse_cell_ref(text: &str) -> Result<CellRef, String> {
    let (sheet, cell) = split_sheet(text)?;
    let at = parse_cell(cell).ok_or_else(|| format!("{text:?} names no cell (Sheet!A1)"))?;
    Ok(CellRef {
        sheet: sheet.to_owned(),
        at,
    })
}

pub(crate) fn parse_range_ref(text: &str) -> Result<RangeRef, String> {
    let (sheet, range) = split_sheet(text)?;
    let (first, last) =
        parse_range(range).ok_or_else(|| format!("{text:?} names no range (Sheet!A1:B2)"))?;
    Ok(RangeRef {
        sheet: sheet.to_owned(),
        first,
        last,
    })
}

/// Excel's number for a worksheet error (`CVErr`), as `excel.json` writes an error value.
fn excel_error_number(code: WorksheetErrorCode) -> u32 {
    match code {
        WorksheetErrorCode::Null => 2000,
        WorksheetErrorCode::Div0 => 2007,
        WorksheetErrorCode::Value => 2015,
        WorksheetErrorCode::Ref => 2023,
        WorksheetErrorCode::Name => 2029,
        WorksheetErrorCode::Num => 2036,
        WorksheetErrorCode::NA => 2042,
        WorksheetErrorCode::GettingData => 2043,
        WorksheetErrorCode::Spill => 2045,
        WorksheetErrorCode::Connect => 2046,
        WorksheetErrorCode::Blocked => 2047,
        WorksheetErrorCode::Field => 2049,
        WorksheetErrorCode::Calc => 2050,
        WorksheetErrorCode::Busy => 2051,
    }
}

/// A value as `excel.json` writes one: `n:<16 hex digits>`, `s:<text>`, `b:1`, `b:0` or
/// `e:<Excel's error number>`. A value Excel shows no cell value for is `empty` (a blank) or
/// `other` (an array or a reference), which equals nothing Excel reads.
fn encode_value(value: &CalcValue) -> String {
    if let Some(number) = value.as_number() {
        format!("n:{:016x}", number.to_bits())
    } else if let Some(text) = value.as_text() {
        format!("s:{}", text.to_string_lossy())
    } else if let Some(logical) = value.as_logical() {
        format!("b:{}", u8::from(logical))
    } else if let Some(code) = value.as_error() {
        format!("e:{}", excel_error_number(code))
    } else if value.is_empty() {
        "empty".to_owned()
    } else {
        "other".to_owned()
    }
}

/// The type of an encoded value: what stands before its colon.
fn value_class(text: Option<&String>) -> Option<&str> {
    text.map(|text| {
        text.split_once(':')
            .map_or(text.as_str(), |(class, _)| class)
    })
}

/// What a `set` step puts into its cell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    Clear,
    /// A number, by its binary64 bits.
    Number(u64),
    Text(String),
    Logical(bool),
    Error(WorksheetErrorCode),
    /// A formula, entered as typed (Excel's `Formula2`).
    Formula(String),
}

/// One step of a script, read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Set {
        cell: CellRef,
        entry: Entry,
    },
    Type {
        cell: CellRef,
        text: String,
    },
    Formula {
        cell: CellRef,
        text: String,
    },
    Clear {
        range: RangeRef,
    },
    Axis {
        sheet: String,
        axis: Axis,
        change: AxisChange,
        first: u32,
        count: u32,
    },
    AddSheet {
        name: String,
        position: Option<u32>,
    },
    DeleteSheet {
        name: String,
    },
    RenameSheet {
        name: String,
        to: String,
    },
    MoveSheet {
        name: String,
        position: u32,
    },
    Name {
        name: String,
        refers_to: String,
    },
    DeleteName {
        name: String,
    },
    RenameName {
        name: String,
        to: String,
    },
    Sort {
        range: RangeRef,
        key: u32,
        descending: bool,
        header: bool,
    },
    FillDown {
        range: RangeRef,
    },
    FillRight {
        range: RangeRef,
    },
    Copy {
        from: RangeRef,
        to: RangeRef,
    },
    CalcMode {
        manual: bool,
    },
    Calculate,
    CalculateSheet {
        sheet: String,
    },
    CalculateRange {
        range: RangeRef,
    },
    CalculateRowMajor {
        range: RangeRef,
    },
    CalculateFull,
    CalculateRebuild,
    /// Undo and Redo as a user presses them. Only the workbook fuzzer's cases have them: Excel's object model
    /// keeps no history of its own calls, so no reading can.
    Undo,
    Redo,
    /// `Application.Iteration`, `MaxIterations` and `MaxChange`: one property each.
    Iteration {
        on: bool,
    },
    MaxIterations {
        count: u32,
    },
    MaxChange {
        change: f64,
    },
    DataTable {
        range: RangeRef,
        row_input: Option<CellRef>,
        column_input: Option<CellRef>,
    },
    TableResize {
        table: String,
        range: RangeRef,
    },
    /// The next five are the workbook fuzzer's alone too: the Excel job does not know them.
    TableRename {
        table: String,
        to: String,
    },
    TableColumnFormula {
        table: String,
        column: String,
        formula: String,
    },
    Merge {
        range: RangeRef,
    },
    Unmerge {
        range: RangeRef,
    },
    NumberFormat {
        range: RangeRef,
        code: String,
    },
    /// Precision as displayed, which cannot be taken back.
    DisplayedPrecision,
    Edit(Edit),
    /// Wait until the case's add-in has no asynchronous call in flight.
    WaitAsync,
    /// Let time pass (an RTD update, Excel's throttle interval).
    Wait {
        ms: u32,
    },
}

/// Whether `op` is a step only the workbook fuzzer's cases have, so that Excel is never asked about them.
pub(crate) fn only_fuzzed(op: &str) -> bool {
    matches!(
        op,
        "undo"
            | "redo"
            | "table-rename"
            | "table-column-formula"
            | "merge"
            | "unmerge"
            | "number-format"
            | "displayed-precision"
    ) || edits::arity(op).is_some()
}

/// The kind the README's table gives an operation; `unknown` for one it does not list.
pub(crate) fn kind_of(op: &str) -> &'static str {
    match op {
        "open" => "open",
        "set" | "type" | "clear" => "edit-input",
        "formula" => "edit-formula",
        "insert-rows" | "delete-rows" | "insert-cols" | "delete-cols" => "structure",
        "add-sheet" | "delete-sheet" | "rename-sheet" | "move-sheet" => "sheet",
        "name" | "delete-name" | "rename-name" => "name",
        "sort" | "fill-down" | "fill-right" | "copy" => "range-op",
        "calc-mode"
        | "calculate"
        | "calculate-sheet"
        | "calculate-range"
        | "calculate-full"
        | "calculate-rebuild"
        | "calculate-row-major" => "calc-control",
        "iteration" | "max-iterations" | "max-change" => "iteration",
        "data-table" => "data-table",
        "undo" | "redo" => "history",
        "table-resize" | "table-rename" | "table-column-formula" => "table",
        "merge" | "unmerge" | "number-format" => "format",
        "displayed-precision" => "calc-control",
        op if edits::arity(op).is_some() => "edit",
        "wait-async" | "wait" => "async",
        _ => "unknown",
    }
}

/// `text` with every JSON number outside a string written as `{"$n":"<its digits>"}`, so that a
/// number is read from its own digits ([`number_of`]): serde_json's default number parser is not
/// correctly rounded for every decimal, and a `set` step's number is the exact double.
fn wrap_numbers(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
                out.push_str(&text[start..at]);
            }
            b'-' | b'0'..=b'9' => {
                while at < bytes.len()
                    && matches!(bytes[at], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    at += 1;
                }
                out.push_str("{\"$n\":\"");
                out.push_str(&text[start..at]);
                out.push_str("\"}");
            }
            _ => {
                at += 1;
                while !text.is_char_boundary(at) {
                    at += 1;
                }
                out.push_str(&text[start..at]);
            }
        }
    }
    out
}

/// A JSON number, read from its digits when [`wrap_numbers`] kept them.
fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::Object(members) if members.len() == 1 => {
            members.get("$n")?.as_str()?.parse::<f64>().ok()
        }
        _ => None,
    }
}

fn whole_of(value: &Value) -> Option<u32> {
    let number = number_of(value)?;
    (number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&number))
        .then_some(number as u32)
}

pub(crate) fn parse_entry(value: &Value) -> Result<Entry, String> {
    if let Some(number) = number_of(value) {
        return Ok(Entry::Number(number.to_bits()));
    }
    match value {
        Value::Null => Ok(Entry::Clear),
        Value::Bool(logical) => Ok(Entry::Logical(*logical)),
        // Excel's Range.Value2 = "" empties the cell.
        Value::String(text) if text.is_empty() => Ok(Entry::Clear),
        Value::String(text) if text.starts_with('=') => Ok(Entry::Formula(text.clone())),
        Value::String(text) => Ok(Entry::Text(text.clone())),
        Value::Object(members) => {
            if let Some(spelling) = members.get("e").and_then(Value::as_str) {
                WorksheetErrorCode::all()
                    .into_iter()
                    .find(|code| code.excel_spelling() == spelling)
                    .map(Entry::Error)
                    .ok_or_else(|| format!("{spelling:?} is no worksheet error"))
            } else if let Some(bits) = members.get("bits").and_then(Value::as_str) {
                u64::from_str_radix(bits, 16)
                    .ok()
                    .filter(|_| bits.len() == 16)
                    .map(Entry::Number)
                    .ok_or_else(|| format!("{bits:?} is not 16 hex digits"))
            } else {
                Err(format!("{value} is no cell value"))
            }
        }
        other => Err(format!("{other} is no cell value")),
    }
}

/// The step an operation and its arguments spell, or why they spell none.
pub(crate) fn read_step(op: &str, args: &[Value]) -> Result<Step, String> {
    let arity = |wanted: usize| {
        if args.len() == wanted {
            Ok(())
        } else {
            Err(format!("{op} takes {wanted} arguments, not {}", args.len()))
        }
    };
    let text = |index: usize| {
        args.get(index)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("{op}: argument {} is not text", index + 1))
    };
    let whole = |index: usize| {
        args.get(index)
            .and_then(whole_of)
            .ok_or_else(|| format!("{op}: argument {} is not a whole number", index + 1))
    };
    let flag = |index: usize| {
        args.get(index)
            .and_then(Value::as_bool)
            .ok_or_else(|| format!("{op}: argument {} is not true or false", index + 1))
    };
    let cell = |index: usize| text(index).and_then(|text| parse_cell_ref(&text));
    let range = |index: usize| text(index).and_then(|text| parse_range_ref(&text));
    let optional_cell = |index: usize| match args.get(index) {
        Some(Value::Null) => Ok(None),
        _ => cell(index).map(Some),
    };
    Ok(match op {
        "set" => {
            arity(2)?;
            Step::Set {
                cell: cell(0)?,
                entry: parse_entry(&args[1])?,
            }
        }
        "type" => {
            arity(2)?;
            Step::Type {
                cell: cell(0)?,
                text: text(1)?,
            }
        }
        "formula" => {
            arity(2)?;
            Step::Formula {
                cell: cell(0)?,
                text: text(1)?,
            }
        }
        "clear" => {
            arity(1)?;
            Step::Clear { range: range(0)? }
        }
        "insert-rows" | "delete-rows" | "insert-cols" | "delete-cols" => {
            arity(3)?;
            Step::Axis {
                sheet: text(0)?,
                axis: if op.ends_with("rows") {
                    Axis::Rows
                } else {
                    Axis::Columns
                },
                change: if op.starts_with("insert") {
                    AxisChange::Insert
                } else {
                    AxisChange::Delete
                },
                first: whole(1)?,
                count: whole(2)?,
            }
        }
        "add-sheet" => {
            arity(2)?;
            Step::AddSheet {
                name: text(0)?,
                position: match &args[1] {
                    Value::Null => None,
                    _ => Some(whole(1)?),
                },
            }
        }
        "delete-sheet" => {
            arity(1)?;
            Step::DeleteSheet { name: text(0)? }
        }
        "rename-sheet" => {
            arity(2)?;
            Step::RenameSheet {
                name: text(0)?,
                to: text(1)?,
            }
        }
        "move-sheet" => {
            arity(2)?;
            Step::MoveSheet {
                name: text(0)?,
                position: whole(1)?,
            }
        }
        "name" => {
            arity(2)?;
            Step::Name {
                name: text(0)?,
                refers_to: text(1)?,
            }
        }
        "delete-name" => {
            arity(1)?;
            Step::DeleteName { name: text(0)? }
        }
        "rename-name" => {
            arity(2)?;
            Step::RenameName {
                name: text(0)?,
                to: text(1)?,
            }
        }
        "sort" => {
            arity(4)?;
            Step::Sort {
                range: range(0)?,
                key: whole(1)?,
                descending: match text(2)?.as_str() {
                    "asc" => false,
                    "desc" => true,
                    other => return Err(format!("sort: {other:?} is neither asc nor desc")),
                },
                header: flag(3)?,
            }
        }
        "fill-down" => {
            arity(1)?;
            Step::FillDown { range: range(0)? }
        }
        "fill-right" => {
            arity(1)?;
            Step::FillRight { range: range(0)? }
        }
        "copy" => {
            arity(2)?;
            Step::Copy {
                from: range(0)?,
                to: range(1)?,
            }
        }
        "calc-mode" => {
            arity(1)?;
            Step::CalcMode {
                manual: match text(0)?.as_str() {
                    "manual" => true,
                    "automatic" => false,
                    other => {
                        return Err(format!(
                            "calc-mode: {other:?} is neither manual nor automatic"
                        ));
                    }
                },
            }
        }
        "undo" => {
            arity(0)?;
            Step::Undo
        }
        "redo" => {
            arity(0)?;
            Step::Redo
        }
        "calculate" => {
            arity(0)?;
            Step::Calculate
        }
        "calculate-sheet" => {
            arity(1)?;
            Step::CalculateSheet { sheet: text(0)? }
        }
        "calculate-range" => {
            arity(1)?;
            Step::CalculateRange { range: range(0)? }
        }
        "calculate-row-major" => {
            arity(1)?;
            Step::CalculateRowMajor { range: range(0)? }
        }
        "calculate-full" => {
            arity(0)?;
            Step::CalculateFull
        }
        "calculate-rebuild" => {
            arity(0)?;
            Step::CalculateRebuild
        }
        "iteration" => {
            arity(1)?;
            Step::Iteration { on: flag(0)? }
        }
        "max-iterations" => {
            arity(1)?;
            Step::MaxIterations { count: whole(0)? }
        }
        "max-change" => {
            arity(1)?;
            Step::MaxChange {
                change: args
                    .first()
                    .and_then(number_of)
                    .ok_or("max-change: argument 1 is not a number")?,
            }
        }
        "data-table" => {
            arity(3)?;
            Step::DataTable {
                range: range(0)?,
                row_input: optional_cell(1)?,
                column_input: optional_cell(2)?,
            }
        }
        "table-resize" => {
            arity(2)?;
            Step::TableResize {
                table: text(0)?,
                range: range(1)?,
            }
        }
        "table-rename" => {
            arity(2)?;
            Step::TableRename {
                table: text(0)?,
                to: text(1)?,
            }
        }
        "table-column-formula" => {
            arity(3)?;
            Step::TableColumnFormula {
                table: text(0)?,
                column: text(1)?,
                formula: text(2)?,
            }
        }
        "merge" => {
            arity(1)?;
            Step::Merge { range: range(0)? }
        }
        "unmerge" => {
            arity(1)?;
            Step::Unmerge { range: range(0)? }
        }
        "number-format" => {
            arity(2)?;
            Step::NumberFormat {
                range: range(0)?,
                code: text(1)?,
            }
        }
        "displayed-precision" => {
            arity(0)?;
            Step::DisplayedPrecision
        }
        // The case's add-ins are stand-ins in the replay (`standins`, dc-iiv5d).
        "wait-async" => {
            arity(0)?;
            Step::WaitAsync
        }
        "wait" => {
            arity(1)?;
            Step::Wait { ms: whole(0)? }
        }
        other => {
            let wanted = edits::arity(other)
                .ok_or_else(|| format!("the harness knows no step {other:?}"))?;
            arity(wanted)?;
            let args = edits::Args {
                text: &text,
                whole: &whole,
                flag: &flag,
                cell: &cell,
                range: &range,
            };
            Step::Edit(edits::read(other, &args)?)
        }
    })
}

/// One step of a case's script: its operation, its kind, what it does (or why the harness cannot
/// read it, which refuses the step) and the step as `scenario.json` writes it.
#[derive(Clone, Debug, PartialEq)]
struct ScriptStep {
    op: String,
    kind: &'static str,
    action: Result<Step, String>,
    echo: Value,
}

/// What DNA Calc's side reads of `scenario.json`.
#[derive(Clone, Debug, PartialEq)]
struct Scenario {
    case: Option<String>,
    change_only: BTreeSet<String>,
    /// The add-ins the case needs, by the ids of its `xll` member; the replay stands in for them.
    xll: Vec<String>,
    steps: Vec<ScriptStep>,
}

/// A file's text without a byte order mark.
fn text_of<'a>(bytes: &'a [u8], what: &str) -> Result<&'a str, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| format!("{what} is not UTF-8: {error}"))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

fn parse_scenario(text: &str) -> Result<Scenario, String> {
    let plain: Value = serde_json::from_str(text)
        .map_err(|error| format!("scenario.json is not JSON: {error}"))?;
    let exact: Value = serde_json::from_str(&wrap_numbers(text))
        .map_err(|error| format!("scenario.json's numbers could not be read: {error}"))?;
    if plain.get("format").and_then(Value::as_str) != Some(SCENARIO_FORMAT) {
        return Err(format!("scenario.json is not of format {SCENARIO_FORMAT}"));
    }
    let steps_of = |document: &Value| {
        document
            .get("steps")
            .and_then(Value::as_array)
            .cloned()
            .ok_or("scenario.json has no steps array")
    };
    let (echoes, steps) = (steps_of(&plain)?, steps_of(&exact)?);
    let mut read = Vec::with_capacity(steps.len());
    for (index, (echo, step)) in echoes.into_iter().zip(steps).enumerate() {
        let parts = step.as_array().map(Vec::as_slice).unwrap_or_default();
        let op = parts
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| format!("step {} does not start with its operation", index + 1))?;
        read.push(ScriptStep {
            op: op.to_owned(),
            kind: kind_of(op),
            action: read_step(op, &parts[1..]),
            echo,
        });
    }
    let change_only = match plain.get("change_only_sheets") {
        None | Some(Value::Null) => BTreeSet::new(),
        Some(Value::Array(names)) => names
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<BTreeSet<String>>>()
            .ok_or("scenario.json's change_only_sheets holds something that is not a name")?,
        Some(_) => return Err("scenario.json's change_only_sheets is not an array".to_owned()),
    };
    let xll = match plain.get("xll") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(ids)) => ids
            .iter()
            .map(|id| id.as_str().map(str::to_owned))
            .collect::<Option<Vec<String>>>()
            .ok_or("scenario.json's xll holds something that is not an add-in id")?,
        Some(_) => return Err("scenario.json's xll is not an array".to_owned()),
    };
    Ok(Scenario {
        case: plain.get("case").and_then(Value::as_str).map(str::to_owned),
        change_only,
        xll,
        steps: read,
    })
}

/// One sheet of a state as Excel read it: every non-empty cell's value, the formula cells'
/// texts and the spilling cells' ranges, each as `excel.json` writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SheetReading {
    name: String,
    cells: BTreeMap<At, String>,
    formulas: BTreeMap<At, String>,
    spills: BTreeMap<At, String>,
}

/// One state of the workbook as Excel read it: its sheets in workbook order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct BookReading {
    sheets: Vec<SheetReading>,
}

impl BookReading {
    fn sheet(&self, name: &str) -> Option<&SheetReading> {
        self.sheets.iter().find(|sheet| sheet.name == name)
    }

    /// The lines the state's digest is the SHA-256 of: every value, then every formula, then
    /// every spill range, each group in sheet order and then row by row.
    fn digest_lines(&self) -> String {
        let mut lines = String::new();
        for tag in ["V", "F", "S"] {
            for sheet in &self.sheets {
                let part = match tag {
                    "V" => &sheet.cells,
                    "F" => &sheet.formulas,
                    _ => &sheet.spills,
                };
                for (at, text) in part {
                    lines.push_str(tag);
                    lines.push('\t');
                    lines.push_str(&sheet.name);
                    lines.push('\t');
                    lines.push_str(&cell_name(*at));
                    lines.push('\t');
                    lines.push_str(text);
                    lines.push('\n');
                }
            }
        }
        lines
    }

    fn counts(&self) -> [usize; 3] {
        let total = |part: fn(&SheetReading) -> usize| self.sheets.iter().map(part).sum();
        [
            total(|sheet| sheet.cells.len()),
            total(|sheet| sheet.formulas.len()),
            total(|sheet| sheet.spills.len()),
        ]
    }
}

/// One state of `excel.json`, rebuilt.
#[derive(Clone, Debug, PartialEq)]
struct ExcelState {
    /// The operation the state names (`open` for state 0).
    op: String,
    /// Excel's message when it refused the step.
    error: Option<String>,
    /// `Application.CalculationState` after the step, when the reading holds it.
    calculation_state: Option<u64>,
    book: BookReading,
}

/// What the harness reads of `excel.json`.
#[derive(Clone, Debug, PartialEq)]
struct ExcelRecord {
    scenario_sha256: Option<String>,
    book_sha256: Option<String>,
    /// Excel's user culture and its decimal and thousands separators, when all three are
    /// recorded.
    locale: Option<[String; 3]>,
    time: Option<String>,
    /// The file Excel had the workbook open as: `environment`'s `workbook_path` (its full name,
    /// as a capture records it) or `workbook_name`.
    file: Option<String>,
    states: Vec<ExcelState>,
}

/// Why a case could not be judged; `lines` are the digest lines of the state whose digest
/// differed, which `--out` writes for the reading's writer to compare with its own.
#[derive(Clone, Debug, PartialEq)]
struct Unjudged {
    message: String,
    lines: Option<(usize, String)>,
}

impl From<String> for Unjudged {
    fn from(message: String) -> Self {
        Unjudged {
            message,
            lines: None,
        }
    }
}

impl From<&str> for Unjudged {
    fn from(message: &str) -> Self {
        Unjudged::from(message.to_owned())
    }
}

/// The cells a `*_gone` member lists: an array of addresses, or one address.
fn gone_cells(value: Option<&Value>, what: &str) -> Result<Vec<At>, String> {
    let names: Vec<&str> = match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names
            .iter()
            .map(Value::as_str)
            .collect::<Option<Vec<&str>>>()
            .ok_or_else(|| format!("{what} holds something that is not an address"))?,
        Some(_) => return Err(format!("{what} is not a list of addresses")),
    };
    names
        .into_iter()
        .map(|name| parse_cell(name).ok_or_else(|| format!("{what}: {name:?} is no cell")))
        .collect()
}

/// A sheet of a state: `before` (the previous state's sheet of the same name) with what the
/// entry says is gone removed and what it holds put in, or what the entry holds when the previous
/// state had no sheet of the name.
fn rebuild_sheet(
    entry: &Value,
    before: &BookReading,
    state: usize,
) -> Result<SheetReading, String> {
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("state {state}: a sheet has no name"))?;
    let mut sheet = before.sheet(name).cloned().unwrap_or_else(|| SheetReading {
        name: name.to_owned(),
        ..SheetReading::default()
    });
    for (member, gone, part) in [
        ("cells", "cells_gone", &mut sheet.cells),
        ("formulas", "formulas_gone", &mut sheet.formulas),
        ("spills", "spills_gone", &mut sheet.spills),
    ] {
        let what = format!("state {state}, sheet {name:?}, {member}");
        for at in gone_cells(
            entry.get(gone),
            &format!("state {state}, sheet {name:?}, {gone}"),
        )? {
            part.remove(&at);
        }
        let held = entry
            .get(member)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{what} is not an object"))?;
        for (cell, text) in held {
            let at = parse_cell(cell).ok_or_else(|| format!("{what}: {cell:?} is no cell"))?;
            let text = text
                .as_str()
                .ok_or_else(|| format!("{what}: {cell} holds something that is not text"))?;
            part.insert(at, text.to_owned());
        }
    }
    Ok(sheet)
}

/// Excel's states, each rebuilt from the state before it and checked against the counts and the
/// digest the reading gives for it.
fn read_excel(text: &str) -> Result<ExcelRecord, Unjudged> {
    let document: Value =
        serde_json::from_str(text).map_err(|error| format!("excel.json is not JSON: {error}"))?;
    if document.get("format").and_then(Value::as_str) != Some(EXCEL_FORMAT) {
        return Err(format!("excel.json is not of format {EXCEL_FORMAT}").into());
    }
    let text_member =
        |object: &Value, name: &str| object.get(name).and_then(Value::as_str).map(str::to_owned);
    let environment = document.get("environment").cloned().unwrap_or(Value::Null);
    let entries = document
        .get("states")
        .and_then(Value::as_array)
        .ok_or("excel.json has no states array")?;
    let mut states: Vec<ExcelState> = Vec::with_capacity(entries.len());
    let mut before = BookReading::default();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(step) = entry.get("step").and_then(Value::as_u64)
            && step != index as u64
        {
            return Err(format!("excel.json's state {index} says it is of step {step}").into());
        }
        let sheets = entry
            .get("sheets")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("state {index} has no sheets array"))?;
        let mut book = BookReading::default();
        for sheet in sheets {
            let sheet = rebuild_sheet(sheet, &before, index)?;
            if book.sheet(&sheet.name).is_some() {
                return Err(format!("state {index} lists the sheet {:?} twice", sheet.name).into());
            }
            book.sheets.push(sheet);
        }
        let counted = book.counts();
        let wanted = ["cells", "formulas", "spills"].map(|name| {
            entry
                .get("counts")
                .and_then(|counts| counts.get(name))
                .and_then(Value::as_u64)
        });
        if wanted != counted.map(|count| Some(count as u64)) {
            return Err(format!(
                "state {index}: rebuilt {} cells, {} formulas and {} spills; excel.json counts {wanted:?}",
                counted[0], counted[1], counted[2]
            )
            .into());
        }
        let lines = book.digest_lines();
        let digest = sha256_hex(lines.as_bytes());
        let stated = entry.get("digest").and_then(Value::as_str).unwrap_or("");
        if !stated.eq_ignore_ascii_case(&digest) {
            return Err(Unjudged {
                message: format!(
                    "state {index}: the rebuilt state's digest is {digest}, excel.json gives {stated:?} \
                     (the counts agree: {} cells, {} formulas, {} spills)",
                    counted[0], counted[1], counted[2]
                ),
                lines: Some((index, lines)),
            });
        }
        // A one-element step array may arrive as its one string.
        let op = match entry.get("op") {
            Some(Value::String(op)) => op.clone(),
            Some(Value::Array(parts)) => parts
                .first()
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            _ => String::new(),
        };
        states.push(ExcelState {
            op,
            error: entry
                .get("error")
                .filter(|error| !error.is_null())
                .map(|error| {
                    error
                        .as_str()
                        .map_or_else(|| error.to_string(), str::to_owned)
                }),
            calculation_state: entry.get("calculation_state").and_then(Value::as_u64),
            book: book.clone(),
        });
        before = book;
    }
    let locale = ["user_culture", "decimal_separator", "thousands_separator"]
        .map(|name| text_member(&environment, name));
    Ok(ExcelRecord {
        scenario_sha256: text_member(&document, "scenario_sha256"),
        book_sha256: text_member(&document, "book_sha256"),
        locale: match locale {
            [Some(culture), Some(decimal), Some(thousands)] => Some([culture, decimal, thousands]),
            _ => None,
        },
        time: text_member(&environment, "time"),
        file: text_member(&environment, "workbook_path")
            .or_else(|| text_member(&environment, "workbook_name")),
        states,
    })
}

/// The 1900-system serial of `YYYY-MM-DDTHH:MM:SS` (what follows the seconds is not read).
fn serial_of(time: &str) -> Option<f64> {
    let number = |range: std::ops::Range<usize>| time.get(range)?.parse::<i64>().ok();
    let bytes = time.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[13] != b':' {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil), then to Excel's day 0, 1899-12-30.
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468 + 25_569;
    Some(days as f64 + (hour * 3600 + minute * 60 + second) as f64 / 86_400.0)
}

/// Where a value DNA Calc shows for a cell comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    /// An authored constant.
    Constant,
    /// The engine calculated it and it stands.
    Calculated,
    /// The engine calculated it earlier and it is stale now (the cause).
    Held(String),
    /// The package's cached value; nothing here calculated it.
    FileCache,
    /// A typed not-modelled refusal (its text).
    Refused(String),
    /// A formula with no value of its own calculation (the cause).
    Stale(String),
    /// A formula cell that shows nothing.
    Empty,
}

impl Standing {
    pub(crate) fn label(&self) -> String {
        match self {
            Standing::Constant => "constant".to_owned(),
            Standing::Calculated => "calculated".to_owned(),
            Standing::Held(cause) => format!("stale, of an earlier calculation ({cause})"),
            Standing::FileCache => "file cache".to_owned(),
            Standing::Refused(refusal) => format!("not modelled: {refusal}"),
            Standing::Stale(cause) => format!("stale, never calculated ({cause})"),
            Standing::Empty => "empty".to_owned(),
        }
    }
}

/// One cell as DNA Calc shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DnaCell {
    /// The value, encoded as `excel.json` encodes one; `None` when the cell shows none.
    pub(crate) value: Option<String>,
    pub(crate) standing: Standing,
    /// Whether the cell is a formula cell as Excel counts them (`HostState::formula_cells`).
    pub(crate) holds_formula: bool,
    /// The formula's text as the formula bar shows it; a legacy array's for each of its cells.
    pub(crate) formula: Option<String>,
    /// The range the cell's formula spills over, when it spills past the cell.
    pub(crate) spill: Option<String>,
    /// The anchor of the spill that fills the cell, when the cell holds no formula of its own.
    pub(crate) anchor: Option<At>,
    /// Whether the step's calculation published the cell (or the anchor that fills it).
    pub(crate) recalculated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DnaSheet {
    pub(crate) name: String,
    pub(crate) cells: BTreeMap<At, DnaCell>,
}

/// One state of the workbook as DNA Calc shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DnaBook {
    pub(crate) sheets: Vec<DnaSheet>,
    /// Whether the calculation mode is manual, in which a stale value of an earlier calculation
    /// is what Excel shows too.
    pub(crate) manual: bool,
    /// Whether the values of the file count, for a workbook opened with them ([`Setup::saved`]).
    pub(crate) saved: bool,
}

impl DnaBook {
    fn sheet(&self, name: &str) -> Option<&DnaSheet> {
        self.sheets.iter().find(|sheet| sheet.name == name)
    }
}

/// A projected value's encoding and where it comes from.
fn standing_of(value: &ProjectedValue) -> (Option<String>, Standing) {
    match value {
        ProjectedValue::Empty => (None, Standing::Empty),
        ProjectedValue::Literal(value) => (Some(encode_value(value)), Standing::Constant),
        ProjectedValue::FileCached(cache) => (
            Some(encode_value(&cache.value().to_value())),
            Standing::FileCache,
        ),
        ProjectedValue::Calculated { value, .. } => {
            (Some(encode_value(value)), Standing::Calculated)
        }
        ProjectedValue::NotModeled { refusal, .. } => {
            (None, Standing::Refused(refusal.to_string()))
        }
        ProjectedValue::Stale(stale) => {
            let cause = format!("{:?}", stale.cause());
            match (
                stale.last_value(),
                stale.last_calculation(),
                stale.file_cache(),
            ) {
                (Some(value), Some(_), _) => (Some(encode_value(value)), Standing::Held(cause)),
                (_, _, Some(cache)) => (
                    Some(encode_value(&cache.value().to_value())),
                    Standing::FileCache,
                ),
                _ => (None, Standing::Stale(cause)),
            }
        }
    }
}

/// The formula of the cell `at` as the formula bar shows it; for a cell of a legacy array, the
/// array's formula, which Excel shows in each of its cells.
fn formula_text(host: &HostState, at: CellKey) -> Option<String> {
    let model = host.model();
    let shown = |at| calc_host::shown_formula(model, at);
    shown(at).or_else(|| {
        let array = model.definitions().array_containing(at)?;
        (array.kind() == ArrayKind::Legacy)
            .then(|| shown(array.anchor()))
            .flatten()
    })
}

fn cells_of(area: GridArea) -> impl Iterator<Item = CellKey> {
    let (first, last) = (area.first(), area.last());
    (first.row()..=last.row()).flat_map(move |row| {
        (first.column()..=last.column()).map(move |column| {
            CellKey::new(area.sheet(), row, column).expect("a cell of an area is on the grid")
        })
    })
}

/// The whole workbook as DNA Calc shows it now. `published` are the cells the step's calculation
/// published.
pub(crate) fn read_dna(host: &HostState, published: &BTreeSet<CellKey>) -> Result<DnaBook, String> {
    let model = host.model();
    let definitions = model.definitions();
    let mut sheets = Vec::new();
    for entry in host.sheets() {
        let sheet = entry.id();
        let name = entry.name().text().to_string_lossy();
        let formula_cells: BTreeSet<CellKey> = host.formula_cells(sheet).into_iter().collect();
        let areas = host.occupied_areas(sheet);
        let occupied: u64 = areas.iter().map(|area| area.cell_count()).sum();
        if occupied > CELL_LIMIT {
            return Err(format!(
                "the sheet {name:?} occupies {occupied} cells, more than the {CELL_LIMIT} the harness reads"
            ));
        }
        let mut keys = formula_cells.clone();
        keys.extend(areas.into_iter().flat_map(cells_of));
        // The dynamic arrays' published spills: a legacy array's area is fixed by its formula
        // and is no spill range in Excel.
        let mut spills: BTreeMap<CellKey, GridArea> = BTreeMap::new();
        let mut filled: BTreeMap<CellKey, CellKey> = BTreeMap::new();
        for &at in &formula_cells {
            let legacy = definitions
                .array_containing(at)
                .is_some_and(|array| array.kind() == ArrayKind::Legacy);
            if legacy || !matches!(model.cell(at), Some(CellInput::Formula(_))) {
                continue;
            }
            let area = host
                .spill_area(at)
                .filter(|area| area.first() == at && area.cell_count() > 1);
            if let Some(area) = area {
                if area.cell_count() > CELL_LIMIT {
                    return Err(format!(
                        "{name}!{} spills over {} cells, more than the harness reads",
                        cell_name((at.row(), at.column())),
                        area.cell_count()
                    ));
                }
                spills.insert(at, area);
                filled.extend(
                    cells_of(area)
                        .filter(|cell| *cell != at)
                        .map(|cell| (cell, at)),
                );
            }
        }
        let request = ProjectionRequest {
            cells: keys.into_iter().collect(),
        };
        let page = project(host, &request).map_err(|error| error.to_string())?;
        let mut cells = BTreeMap::new();
        for cell in page.cells() {
            let at = cell.at();
            let holds_formula = formula_cells.contains(&at);
            let (value, standing) = standing_of(cell.value());
            if standing == Standing::Empty && !holds_formula {
                continue;
            }
            let anchor = filled.get(&at).copied().filter(|_| !holds_formula);
            let spill = spills.get(&at).map(|area| {
                let (first, last) = (area.first(), area.last());
                range_name((first.row(), first.column()), (last.row(), last.column()))
            });
            cells.insert(
                (at.row(), at.column()),
                DnaCell {
                    value,
                    standing,
                    holds_formula,
                    formula: holds_formula.then(|| formula_text(host, at)).flatten(),
                    spill,
                    anchor: anchor.map(|anchor| (anchor.row(), anchor.column())),
                    recalculated: published.contains(&at)
                        || anchor.is_some_and(|anchor| published.contains(&anchor)),
                },
            );
        }
        sheets.push(DnaSheet { name, cells });
    }
    Ok(DnaBook {
        sheets,
        manual: host.calc_mode() == CalcMode::Manual,
        saved: false,
    })
}

/// What a step's calculations published and what stopped one of them.
#[derive(Debug, Default)]
pub(crate) struct Drive {
    pub(crate) published: BTreeSet<CellKey>,
    pub(crate) trouble: Option<String>,
    /// The case's add-in stand-ins, which answer the asynchronous calls a calculation waits for.
    pub(crate) addins: Option<Rc<AddIns>>,
    /// The next step is taken before the calculation this one started has ended.
    pub(crate) hasty: bool,
}

impl Drive {
    fn with(addins: &Option<Rc<AddIns>>) -> Drive {
        Drive {
            addins: addins.clone(),
            ..Drive::default()
        }
    }

    fn note(&mut self, trouble: String) {
        self.trouble.get_or_insert(trouble);
    }
}

/// Advances the session's calculation until nothing is pending, as the application's worker
/// does, and hands it the returns of the asynchronous calls the case's add-in stand-ins owe, the
/// earliest first (read through COM, Excel shows a step with the calls returned). A failure, a
/// wait for a provider no stand-in answers or a cancellation ends it and is noted.
pub(crate) fn settle(session: &mut HostSession, first: Option<HostProgress>, drive: &mut Drive) {
    let mut progress = first;
    for _ in 0..SETTLE_LIMIT {
        let mut waits = None;
        match progress.take() {
            Some(HostProgress::Published(delta)) => {
                drive
                    .published
                    .extend(delta.changes().iter().filter_map(|change| match change {
                        ValueChange::Published { at, .. } => Some(*at),
                        ValueChange::Removed { .. } => None,
                    }));
            }
            Some(HostProgress::Failed(failure)) => return drive.note(failure.to_string()),
            Some(HostProgress::Waiting { remaining }) => waits = Some(remaining),
            Some(HostProgress::Cancelled) => {
                return drive.note("the calculation was cancelled".to_owned());
            }
            Some(
                HostProgress::Current | HostProgress::Manual | HostProgress::Calculating { .. },
            )
            | None => {}
        }
        if !session.has_pending_calculation() {
            let delivered = match &drive.addins {
                Some(addins) => addins.deliver_return(session),
                None => Ok(false),
            };
            match delivered {
                Ok(true) => {}
                Ok(false) => {
                    if let Some(remaining) = waits {
                        drive.note(format!(
                            "the calculation waits for a provider with {remaining} formulas left"
                        ));
                    }
                    return;
                }
                Err(why) => return drive.note(why),
            }
            if !session.has_pending_calculation() {
                continue;
            }
        }
        progress = Some(session.advance_calculation());
    }
    drive.note(format!(
        "the calculation did not finish in {SETTLE_LIMIT} advances"
    ));
}

/// Dispatches one intent through the session, as a skin does, and settles its calculation. The
/// error is the session's refusal.
pub(crate) fn send(
    session: &mut HostSession,
    intent: SkinIntent,
    drive: &mut Drive,
) -> Result<(), String> {
    let receipt = session.dispatch(intent);
    received(session, receipt, drive)
}

pub(crate) fn received(
    session: &mut HostSession,
    receipt: calc_host::IntentReceipt,
    drive: &mut Drive,
) -> Result<(), String> {
    if let Some(error) = &receipt.error {
        return Err(error.to_string());
    }
    if !drive.hasty {
        settle(session, receipt.recalc, drive);
    }
    Ok(())
}

pub(crate) fn sheet_id(host: &HostState, name: &str) -> Result<SheetId, String> {
    let spelled = |sheet: &&calc_host::SheetEntry| sheet.name().text().to_string_lossy();
    let sheets = host.sheets();
    sheets
        .iter()
        .find(|sheet| spelled(sheet) == name)
        .or_else(|| {
            sheets
                .iter()
                .find(|sheet| workbook_names_equal(&spelled(sheet), name))
        })
        .map(|sheet| sheet.id())
        .ok_or_else(|| format!("the workbook holds no sheet {name:?}"))
}

pub(crate) fn key_at(sheet: SheetId, at: At) -> Result<CellKey, String> {
    CellKey::new(sheet, at.0, at.1).map_err(|error| error.to_string())
}

fn key_of(host: &HostState, cell: &CellRef) -> Result<CellKey, String> {
    key_at(sheet_id(host, &cell.sheet)?, cell.at)
}

pub(crate) fn area_of(host: &HostState, range: &RangeRef) -> Result<GridArea, String> {
    let sheet = sheet_id(host, &range.sheet)?;
    GridArea::new(key_at(sheet, range.first)?, key_at(sheet, range.last)?)
        .map_err(|error| error.to_string())
}

fn sheet_command(sheet: Option<SheetId>, change: SheetChange) -> SkinIntent {
    SkinIntent::Command(WorkbookCommand::Sheet { sheet, change })
}

/// The workbook name `name`: its identity, its binding version, its spelling and its formula.
fn held_name(host: &HostState, name: &str) -> Option<(calc_host::value::NameId, u64, String, String)> {
    name_in(host, NameScope::Workbook, name)
}

/// The name that `scope` itself holds.
fn name_in(
    host: &HostState,
    scope: NameScope,
    name: &str,
) -> Option<(calc_host::value::NameId, u64, String, String)> {
    host.model()
        .definitions()
        .name_table()
        .lookup(scope, name)
        .filter(|node| node.definition().scope == scope)
        .map(|node| {
            let definition = node.definition();
            (
                node.id(),
                node.binding_version(),
                definition.name.clone(),
                definition.formula.clone(),
            )
        })
}

/// The input a constant entry makes; `None` for a clear and for a formula.
pub(crate) fn constant_of(entry: &Entry) -> Result<Option<CellInput>, String> {
    Ok(Some(match entry {
        Entry::Clear | Entry::Formula(_) => return Ok(None),
        Entry::Number(bits) => CellInput::Number(
            FiniteNumber::from_bits(*bits).ok_or("a cell holds no NaN and no infinity")?,
        ),
        Entry::Text(text) => {
            let units = text.encode_utf16().collect();
            CellInput::Text(
                CellText::new(ExcelText::from_utf16_code_units(units))
                    .ok_or("the text is longer than a cell holds")?,
            )
        }
        Entry::Logical(logical) => CellInput::Logical(*logical),
        Entry::Error(code) => CellInput::Error(*code),
    }))
}

/// Carries out one step as the same Excel object-model call does in `calc_host::automation`,
/// through `HostSession::dispatch`. The error is why DNA Calc (or the harness) refuses the step.
pub(crate) fn apply(
    session: &mut HostSession,
    step: &Step,
    drive: &mut Drive,
) -> Result<(), String> {
    match step {
        // Range.Value2: a clear or a set of the constant; a formula is a typed entry.
        Step::Set { cell, entry } => {
            let at = key_of(session.host(), cell)?;
            let input = match entry {
                Entry::Clear => {
                    let edits = vec![CellEdit::Clear {
                        area: GridArea::cell(at),
                    }];
                    return send(session, SkinIntent::Edit { edits }, drive);
                }
                Entry::Formula(text) => {
                    let text = text.clone();
                    return send(session, SkinIntent::EnterCell { at, text }, drive);
                }
                constant => constant_of(constant)?.ok_or("the entry is no constant")?,
            };
            // What a macro's assignment gives, so a table beside the cell takes it in.
            let edits = vec![CellEdit::Set { at, input }];
            send(session, SkinIntent::EnterValues { edits, entered: GridArea::cell(at) }, drive)
        }
        // A typed entry and Range.Formula2: the session reads the text as Excel reads an entry.
        // Range.Formula, which reads the text as US English whatever the region is.
        Step::Type { cell, text } => {
            let at = key_of(session.host(), cell)?;
            let entries = vec![(GridArea::cell(at), text.as_str().into())];
            let (form, regional) = (FormulaForm::Legacy, false);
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
        Step::Formula { cell, text } => {
            let at = key_of(session.host(), cell)?;
            let text = text.clone();
            send(session, SkinIntent::EnterCell { at, text }, drive)
        }
        // Range.ClearContents.
        Step::Clear { range } => {
            let area = area_of(session.host(), range)?;
            let edits = vec![CellEdit::Clear { area }];
            send(session, SkinIntent::Edit { edits }, drive)
        }
        // Range.Insert and Range.Delete of whole rows or columns.
        Step::Axis {
            sheet,
            axis,
            change,
            first,
            count,
        } => {
            let sheet = sheet_id(session.host(), sheet)?;
            let edit = AxisEdit::new(sheet, *axis, *change, *first, *count)
                .map_err(|error| error.to_string())?;
            send(session, SkinIntent::EditAxis(edit), drive)
        }
        // Sheets.Add: `position` is the new sheet's 1-based place in the workbook afterwards
        // (`null`: last). It becomes the active one.
        Step::AddSheet { name, position } => {
            let before = position
                .and_then(|position| session.host().sheets().get(position as usize - 1).map(|sheet| sheet.id()));
            let (added, edit) = session
                .prepare_worksheet_insert_at(name.clone(), before)
                .map_err(|error| error.to_string())?;
            send(session, SkinIntent::Edit { edits: vec![edit] }, drive)?;
            let selection = Selection::cell(key_at(added, (1, 1))?);
            send(session, SkinIntent::Select(selection), drive)
        }
        // Worksheet.Delete.
        Step::DeleteSheet { name } => {
            let sheet = sheet_id(session.host(), name)?;
            send(
                session,
                sheet_command(Some(sheet), SheetChange::Remove),
                drive,
            )
        }
        // Worksheet.Name.
        Step::RenameSheet { name, to } => {
            let sheet = sheet_id(session.host(), name)?;
            let rename = SheetChange::Rename { name: to.clone() };
            send(session, sheet_command(Some(sheet), rename), drive)
        }
        // Worksheet.Move: `position` is the sheet's 1-based place in the workbook after the move
        // (the Excel job moves the sheet so that it ends there), which is what
        // `SheetChange::Move` takes. The moved sheet becomes the active one.
        Step::MoveSheet { name, position } => {
            let sheet = sheet_id(session.host(), name)?;
            // The Excel job leaves out a move to where the sheet is.
            let last = session.host().sheets().len();
            if session.host().sheets().iter().position(|at| at.id() == sheet) == Some((*position as usize).min(last) - 1) {
                return Ok(());
            }
            let moved = SheetChange::Move {
                position: *position,
            };
            send(session, sheet_command(Some(sheet), moved), drive)?;
            let selection = match session.remembered_selection(sheet) {
                Some(kept) => kept.clone(),
                None => Selection::cell(key_at(sheet, (1, 1))?),
            };
            send(session, SkinIntent::Select(selection), drive)
        }
        // Names.Add: defines the workbook name, or redefines it when it exists.
        Step::Name { name, refers_to } => {
            // `Names.Item` finds the name of the active sheet, the one added last, before the workbook's
            // (Excel 16.0.20729, engine case creator-bind-shadow).
            let last = session.host().model().sheets().last().map(|sheet| NameScope::Sheet(sheet.id()));
            let local = last.and_then(|scope| Some((name_in(session.host(), scope, name)?, scope)));
            let (existing, scope) = match local {
                Some((held, scope)) => (Some(held), scope),
                None => (held_name(session.host(), name), NameScope::Workbook),
            };
            if existing
                .as_ref()
                .is_some_and(|(_, _, spelling, _)| spelling != name)
            {
                return Err(
                    "Names.Add over an existing name spelled in another case is not modelled (dc-oxh8w.43)"
                        .to_owned(),
                );
            }
            let edit = NameEdit {
                id: existing.as_ref().map(|(id, _, _, _)| *id),
                version: existing.as_ref().map(|(_, version, _, _)| *version),
                scope,
                name: name.clone(),
                formula: Some(refers_to.clone()),
            };
            send(
                session,
                SkinIntent::Command(WorkbookCommand::Name(edit)),
                drive,
            )
        }
        // Name.Delete.
        Step::DeleteName { name } => {
            let (id, version, spelling, _) = held_name(session.host(), name)
                .ok_or_else(|| format!("the workbook holds no name {name:?}"))?;
            let edit = NameEdit {
                id: Some(id),
                version: Some(version),
                scope: NameScope::Workbook,
                name: spelling,
                formula: None,
            };
            send(
                session,
                SkinIntent::Command(WorkbookCommand::Name(edit)),
                drive,
            )
        }
        // Name.Name: the same definition under the new name.
        Step::RenameName { name, to } => {
            let (id, version, _, formula) = held_name(session.host(), name)
                .ok_or_else(|| format!("the workbook holds no name {name:?}"))?;
            let edit = NameEdit {
                id: Some(id),
                version: Some(version),
                scope: NameScope::Workbook,
                name: to.clone(),
                formula: Some(format!("={formula}")),
            };
            send(
                session,
                SkinIntent::Command(WorkbookCommand::Name(edit)),
                drive,
            )
        }
        // Range.Sort by one key column, rows sorted; one cell sorts its current region.
        Step::Sort {
            range,
            key,
            descending,
            header,
        } => {
            let host = session.host();
            let mut area = area_of(host, range)?;
            // The key is the range's own column, also where one cell stands for the region around it.
            let column = area.first().column() + key.saturating_sub(1);
            if area.cell_count() == 1 {
                area = current_region(host, area.first());
                if area.cell_count() == 1 {
                    return Err("a sort of one cell with nothing around it".to_owned());
                }
            }
            let mut header = *header;
            if let Some(within) = calc_host::sorted_within_table(host, area) {
                let (whole, table_header) = within?;
                (area, header) = (whole, header || table_header);
            }
            if *key == 0 || !(area.first().column()..=area.last().column()).contains(&column) {
                return Err(format!("the range has no column {key} to sort by"));
            }
            let command = WorkbookCommand::SortRowsWithOptions {
                area,
                keys: vec![SortKey {
                    column,
                    descending: *descending,
                }],
                header,
                revision: host.revision().get(),
                options: SortOptions::default(),
            };
            send(session, SkinIntent::Command(command), drive)
        }
        // Range.FillDown and Range.FillRight: the copy of the first row or column over the rest.
        Step::FillDown { range } | Step::FillRight { range } => {
            let down = matches!(step, Step::FillDown { .. });
            let area = area_of(session.host(), range)?;
            let plan = calc_host::prepare_fill(session.host(), area, down, false)?.ok_or("no row or column comes before this one")?;
            send(session, SkinIntent::Command(WorkbookCommand::Paste(plan)), drive)
        }
        // Range.Copy with a destination.
        Step::Copy { from, to } => {
            let from = area_of(session.host(), from)?;
            let to = area_of(session.host(), to)?;
            let cut = false;
            send(session, SkinIntent::Copy { from, to, cut }, drive)
        }
        // Application.Calculation.
        Step::CalcMode { manual } => {
            let mode = if *manual {
                CalcMode::Manual
            } else {
                CalcMode::Automatic
            };
            send(session, SkinIntent::SetCalcMode(mode), drive)
        }
        Step::Undo => send(session, SkinIntent::Undo, drive),
        Step::Redo => send(session, SkinIntent::Redo, drive),
        // Application.Calculate.
        Step::Calculate => send(session, SkinIntent::Recalculate, drive),
        // Worksheet.Calculate.
        Step::CalculateSheet { sheet } => {
            let scope = CalcScope::Sheet(sheet_id(session.host(), sheet)?);
            let selection = EvalSelection::ForceAll;
            send(session, SkinIntent::Calculate { scope, selection }, drive)
        }
        // Range.Calculate.
        Step::CalculateRange { range } => {
            let areas = vec![area_of(session.host(), range)?];
            send(session, SkinIntent::CalculateRange { areas }, drive)
        }
        // Range.CalculateRowMajorOrder, by the call the object model makes.
        Step::CalculateRowMajor { range } => {
            let areas = [area_of(session.host(), range)?];
            session.calculate_row_major(&areas, |session, receipt| received(session, receipt, drive))
        }
        // Application.CalculateFull.
        Step::CalculateFull => {
            let (scope, selection) = (CalcScope::Workbook, EvalSelection::ForceAll);
            send(session, SkinIntent::Calculate { scope, selection }, drive)
        }
        // Application.CalculateFullRebuild.
        Step::CalculateRebuild => send(session, SkinIntent::Rebuild, drive),
        // Application.Iteration, MaxIterations and MaxChange: each put changes its one member of
        // the workbook's iteration settings and is dispatched whether or not the value differs,
        // as automation's `put_iteration_setting` does, with its limits and its messages.
        Step::Iteration { .. } | Step::MaxIterations { .. } | Step::MaxChange { .. } => {
            let settings = iteration_put(session.host(), step)?;
            let edits = vec![CellEdit::SetIteration(settings)];
            send(session, SkinIntent::Edit { edits }, drive)
        }
        // Range.Table.
        Step::DataTable {
            range,
            row_input,
            column_input,
        } => {
            let host = session.host();
            let input =
                |cell: &Option<CellRef>| cell.as_ref().map(|cell| key_of(host, cell)).transpose();
            let edits = calc_host::prepare_data_table(
                host,
                area_of(host, range)?,
                input(row_input)?,
                input(column_input)?,
            )?;
            send(session, SkinIntent::Edit { edits }, drive)
        }
        // ListObject.Resize.
        Step::TableResize { table, range } => {
            let area = area_of(session.host(), range)?;
            let part = table_part(session.host(), table)?;
            change_table(session, TableChange::Resize { part, area }, drive)
        }
        Step::TableRename { table, to } => {
            let (part, name) = (table_part(session.host(), table)?, to.clone());
            change_table(session, TableChange::Rename { part, name }, drive)
        }
        Step::TableColumnFormula {
            table,
            column,
            formula,
        } => {
            let part = table_part(session.host(), table)?;
            let tables = session.host().model().definitions().tables();
            let held = tables.iter().find(|held| held.part == part);
            let column_at = held.and_then(|held| {
                let place = held.columns.iter().position(|name| name == column)?;
                Some(held.area.first().column() + place as u32)
            });
            let column_at =
                column_at.ok_or_else(|| format!("table {table} has no column {column:?}"))?;
            let change = TableChange::CalculatedColumn {
                part,
                column: column_at,
                formula: Some(formula.clone()),
            };
            change_table(session, change, drive)
        }
        Step::Merge { range } => {
            let areas = vec![area_of(session.host(), range)?];
            let command = WorkbookCommand::MergeCells {
                areas,
                across: false,
            };
            send(session, SkinIntent::Command(command), drive)
        }
        Step::Unmerge { range } => {
            let areas = vec![area_of(session.host(), range)?];
            send(
                session,
                SkinIntent::Command(WorkbookCommand::UnmergeCells { areas }),
                drive,
            )
        }
        Step::NumberFormat { range, code } => {
            let areas = vec![area_of(session.host(), range)?];
            let patch = FormatPatch {
                number_format: Some(code.clone()),
                ..FormatPatch::default()
            };
            send(
                session,
                SkinIntent::Command(WorkbookCommand::FormatCells { areas, patch }),
                drive,
            )
        }
        Step::DisplayedPrecision => send(session, SkinIntent::SetDisplayedPrecision, drive),
        Step::Edit(edit) => edits::apply(session, edit, drive),
        // The add-in's calls returned while the step before settled (`settle`); nothing is
        // dispatched. Without a stand-in there is no add-in to wait for.
        Step::WaitAsync => {
            settle(session, None, drive);
            Ok(())
        }
        // Time passes: the RTD server's update is taken, as an owner's `update_rtd`.
        Step::Wait { ms } => {
            if let Some(addins) = drive.addins.clone()
                && addins.wait(session, u64::from(*ms))?
            {
                settle(session, None, drive);
            }
            Ok(())
        }
    }
}

/// The part name of the table called `table`.
fn table_part(host: &HostState, table: &str) -> Result<String, String> {
    let tables = host.model().definitions().tables();
    tables
        .iter()
        .find(|held| {
            workbook_names_equal(&held.display_name, table)
                || workbook_names_equal(&held.name, table)
        })
        .map(|held| held.part.clone())
        .ok_or_else(|| format!("the workbook holds no table {table:?}"))
}

/// Whether the table already has the area `range`.
fn resizes_to_itself(host: &HostState, table: &str, range: &RangeRef) -> bool {
    let (Ok(part), Ok(area)) = (table_part(host, table), area_of(host, range)) else {
        return false;
    };
    let tables = host.model().definitions().tables();
    tables.iter().any(|held| held.part == part && held.area == area)
}

fn change_table(
    session: &mut HostSession,
    change: TableChange,
    drive: &mut Drive,
) -> Result<(), String> {
    let revision = session.host().revision().get();
    send(
        session,
        SkinIntent::Command(WorkbookCommand::Table { revision, change }),
        drive,
    )
}

/// The locale profile of a user culture with these separators.
fn locale_profile(culture: &str, decimal: &str, thousands: &str) -> Option<FormatProfile> {
    FormatProfile::for_culture(culture)?.with_separators(decimal, thousands)
}

/// The iteration settings after the one-property put `step` is (`Application.Iteration`,
/// `MaxIterations` or `MaxChange`): the workbook's, with that member changed. Excel takes 1 to
/// 32767 iterations and a finite change that is not negative.
fn iteration_put(host: &HostState, step: &Step) -> Result<IterationSettings, String> {
    let held = host.model().definitions().iteration();
    match step {
        Step::Iteration { on } => Ok(IterationSettings::new(
            *on,
            held.max_iterations(),
            held.max_change(),
        )),
        Step::MaxIterations { count } if (1..=32_767).contains(count) => Ok(
            IterationSettings::new(held.enabled(), *count, held.max_change()),
        ),
        Step::MaxIterations { .. } => {
            Err("Unable to set the MaxIterations property of the Application class".to_owned())
        }
        Step::MaxChange { change } if change.is_finite() && *change >= 0.0 => Ok(
            IterationSettings::new(held.enabled(), held.max_iterations(), *change),
        ),
        Step::MaxChange { .. } => {
            Err("Unable to set the MaxChange property of the Application class".to_owned())
        }
        _ => Ok(held),
    }
}

/// Whether the clock is moved before `step`: only where the step's own dispatch recalculates the
/// volatile formulas whatever the clock, because `HostSession::set_clock` makes them pending and
/// a pending formula is calculated by the next advance in automatic mode. So: before a
/// calculation of the workbook; before a calculation of a sheet or a range in manual mode (what
/// it leaves pending stays stale, as it was); before leaving manual mode with formulas pending;
/// and before any other step in automatic mode, whose commit recalculates. `idle` is a step
/// known to commit nothing (an iteration property put of the value it has, a table resized to the
/// area it has), or a number format, after which Excel calculates nothing (engine cases ms-cellformat-*) unless the
/// values are rounded to their formats.
fn moves_clock(step: &Step, manual: bool, pending: bool, idle: bool) -> bool {
    match step {
        Step::Calculate | Step::CalculateFull | Step::CalculateRebuild => true,
        Step::CalculateSheet { .. }
        | Step::CalculateRange { .. }
        | Step::CalculateRowMajor { .. } => manual,
        Step::CalcMode { manual: to_manual } => manual && !to_manual && pending,
        // A wait commits nothing and Excel calculates no volatile formula for it.
        Step::WaitAsync | Step::Wait { .. } => false,
        _ => !manual && !idle,
    }
}

/// How a case's workbook is opened and what its clock starts at.
#[derive(Clone, Debug)]
struct Setup {
    locale: Option<FormatProfile>,
    clock: f64,
    /// The file Excel had the workbook open as (its full name, or its name alone), which CELL
    /// reads; `book.xlsx` when the reading records none.
    file: String,
    /// The workbook keeps the values of its file, as one saved under manual calculation does.
    saved: bool,
}

/// Opens the workbook as the application opens a file (dna-calc-worker's `Workbook::open`): the
/// package under its name, the file's name, the clock, the add-ins' functions (stand-ins for the
/// add-ins `xll` names, registered as a loaded add-in's are), then Calculate Now. The mode is
/// automatic whatever the package declares, as Excel's state 0 is read.
fn open_book(
    book: &[u8],
    setup: &Setup,
    xll: &[String],
    drive: &mut Drive,
) -> Result<HostSession, String> {
    let name = setup.file.rsplit(['/', '\\']).next().unwrap_or(BOOK_NAME);
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(book.to_vec()).named(name));
    let options = HostOptions {
        calc_mode: Some(CalcMode::Automatic),
        locale: setup.locale,
        ..HostOptions::default()
    };
    let mut session = HostSession::open(source, &OpenPolicy::default(), options)
        .map_err(|failure| failure.to_string())?;
    session.set_file_location(setup.file.clone());
    session.set_clock(Some(setup.clock));
    drive.addins = AddIns::install(&mut session, xll)?;
    if !setup.saved {
        send(&mut session, SkinIntent::Recalculate, drive)?;
    }
    reconcile(&mut session, drive);
    Ok(session)
}

/// After a step's calculation the stand-in RTD owner ends the topics nothing reads any more.
fn reconcile(session: &mut HostSession, drive: &mut Drive) {
    if let Some(addins) = drive.addins.clone()
        && let Err(why) = addins.reconcile(session)
    {
        drive.note(why);
    }
}

/// DNA Calc's side of one state.
#[derive(Clone, Debug, PartialEq)]
enum Replayed {
    /// The workbook after the step (or as it was, when the step was refused and Excel refused
    /// it too), and what stopped the step's calculation.
    Read {
        book: DnaBook,
        trouble: Option<String>,
        refused_as_excel: Option<String>,
    },
    /// DNA Calc refused this step or an earlier one that Excel carried out.
    Refused(String),
}

/// Opens the workbook and carries out the script, reading the workbook after the open and after
/// every step. `excel_refused` says whether Excel refused step `k`.
fn replay(
    scenario: &Scenario,
    book: &[u8],
    setup: &Setup,
    excel_refused: &dyn Fn(usize) -> bool,
) -> Result<Vec<Replayed>, String> {
    let mut states = Vec::with_capacity(scenario.steps.len() + 1);
    let mut drive = Drive::default();
    let mut session = match open_book(book, setup, &scenario.xll, &mut drive) {
        Ok(session) => session,
        Err(why) => {
            let reason = format!("the workbook did not open: {why}");
            return Ok(vec![Replayed::Refused(reason); scenario.steps.len() + 1]);
        }
    };
    let addins = drive.addins.clone();
    states.push(Replayed::Read {
        book: DnaBook { saved: setup.saved, ..read_dna(session.host(), &drive.published)? },
        trouble: drive.trouble,
        refused_as_excel: None,
    });
    for (index, step) in scenario.steps.iter().enumerate() {
        let state = index + 1;
        let mut drive = Drive::with(&addins);
        let outcome = match &step.action {
            Ok(action) => {
                let host = session.host();
                let manual = host.calc_mode() == CalcMode::Manual;
                let pending = host.calculation_state() == 2;
                let held = host.model().definitions().iteration();
                let put = matches!(
                    action,
                    Step::Iteration { .. } | Step::MaxIterations { .. } | Step::MaxChange { .. }
                );
                let idle = put
                    && iteration_put(host, action).is_ok_and(|next| {
                        next.enabled() == held.enabled()
                            && next.max_iterations() == held.max_iterations()
                            && next.max_change().to_bits() == held.max_change().to_bits()
                    })
                    || matches!(action, Step::TableResize { table, range } if resizes_to_itself(host, table, range))
                    || matches!(action, Step::NumberFormat { .. }) && !host.precision_as_displayed();
                // A step Excel refused calculates nothing, so the clock stays for it.
                if !excel_refused(state) && moves_clock(action, manual, pending, idle) {
                    session.set_clock(Some(setup.clock + state as f64 * SECOND));
                }
                let outcome = apply(&mut session, action, &mut drive);
                reconcile(&mut session, &mut drive);
                outcome
            }
            Err(why) => Err(why.clone()),
        };
        let refused_as_excel = match outcome {
            Ok(()) => None,
            Err(why) if excel_refused(state) => Some(why),
            Err(why) => {
                let reason = format!("step {state} ({}): {why}", step.op);
                states.resize(scenario.steps.len() + 1, Replayed::Refused(reason));
                return Ok(states);
            }
        };
        states.push(Replayed::Read {
            book: DnaBook { saved: setup.saved, ..read_dna(session.host(), &drive.published)? },
            trouble: drive.trouble,
            refused_as_excel,
        });
    }
    Ok(states)
}

/// What one state's comparison counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    /// Formula cells: `matched + mismatched + refused`.
    formulas: u64,
    matched: u64,
    /// Of the matched: stale values of an earlier calculation, in manual mode.
    held: u64,
    mismatched: u64,
    refused: u64,
    constants: u64,
    constants_differing: u64,
    /// Cells a dynamic array spills into, which no side lists as formula cells.
    spilled: u64,
    spilled_differing: u64,
    texts: u64,
    texts_differing: u64,
    /// States whose sheet list (names in workbook order) was compared.
    sheet_lists: u64,
    sheet_lists_differing: u64,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        self.formulas += other.formulas;
        self.matched += other.matched;
        self.held += other.held;
        self.mismatched += other.mismatched;
        self.refused += other.refused;
        self.constants += other.constants;
        self.constants_differing += other.constants_differing;
        self.spilled += other.spilled;
        self.spilled_differing += other.spilled_differing;
        self.texts += other.texts;
        self.texts_differing += other.texts_differing;
        self.sheet_lists += other.sheet_lists;
        self.sheet_lists_differing += other.sheet_lists_differing;
    }

    fn json(&self) -> Value {
        object([
            ("formula_cells", self.formulas.into()),
            ("matched", self.matched.into()),
            ("matched_held", self.held.into()),
            ("mismatched", self.mismatched.into()),
            ("refused", self.refused.into()),
            ("pass", self.matched.into()),
            ("fail", (self.mismatched + self.refused).into()),
            ("pass_rate", pass_rate(self).into()),
            ("constants", self.constants.into()),
            ("constants_differing", self.constants_differing.into()),
            ("spilled", self.spilled.into()),
            ("spilled_differing", self.spilled_differing.into()),
            ("formula_texts", self.texts.into()),
            ("formula_texts_differing", self.texts_differing.into()),
            ("sheet_lists", self.sheet_lists.into()),
            ("sheet_lists_differing", self.sheet_lists_differing.into()),
        ])
    }

    fn line(&self) -> String {
        format!(
            "formula cells {}, matched {} (held {}), mismatched {}, refused {}, constants {}/{} differing, \
             spilled {}/{} differing, formula texts {}/{} differing",
            self.formulas,
            self.matched,
            self.held,
            self.mismatched,
            self.refused,
            self.constants,
            self.constants_differing,
            self.spilled,
            self.spilled_differing,
            self.texts,
            self.texts_differing
        )
    }
}

/// The pass rate over all formula cells, rounded down to a hundredth of a percent, so that only
/// a run with every formula cell matched reads 100.00%.
fn pass_rate(counts: &Counts) -> String {
    if counts.formulas == 0 {
        return "n/a".to_owned();
    }
    let hundredths = u128::from(counts.matched) * 10_000 / u128::from(counts.formulas);
    format!("{}.{:02}%", hundredths / 100, hundredths % 100)
}

/// A JSON object of these members, its keys in order whatever serde_json's map keeps.
fn object<const N: usize>(members: [(&str, Value); N]) -> Value {
    let sorted: BTreeMap<String, Value> = members
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    Value::Object(sorted.into_iter().collect::<Map<String, Value>>())
}

/// The state a difference is of.
#[derive(Clone, Copy, Debug)]
struct StateRef<'a> {
    state: usize,
    op: &'a str,
    kind: &'static str,
    /// Whether Excel itself says that formulas wait for a calculation (`Application.CalculationState`).
    excel_waits: bool,
}

/// One difference between Excel's reading and DNA Calc's.
#[derive(Clone, Debug, PartialEq)]
struct Difference {
    state: usize,
    op: String,
    kind: &'static str,
    sheet: String,
    cell: String,
    /// `formula`, `spilled`, `constant`, `formula-text` or `sheets`.
    group: &'static str,
    /// `mismatched` or `refused` for a formula cell, `differs` otherwise.
    verdict: &'static str,
    what: String,
    excel_value: Option<String>,
    dna_value: Option<String>,
    dna_provenance: Option<String>,
    excel_formula: Option<String>,
    dna_formula: Option<String>,
    excel_spill: Option<String>,
    dna_spill: Option<String>,
    /// Whether the value differs from the previous state's; `None` in state 0.
    excel_changed: Option<bool>,
    dna_changed: Option<bool>,
    /// Whether the step's calculation published the cell in DNA Calc.
    dna_recalculated: bool,
}

impl Difference {
    fn json(&self) -> Value {
        let text = |value: &Option<String>| value.clone().map_or(Value::Null, Value::String);
        let flag = |value: Option<bool>| value.map_or(Value::Null, Value::Bool);
        object([
            ("state", self.state.into()),
            ("op", self.op.clone().into()),
            ("kind", self.kind.into()),
            ("sheet", self.sheet.clone().into()),
            ("cell", self.cell.clone().into()),
            ("group", self.group.into()),
            ("verdict", self.verdict.into()),
            ("what", self.what.clone().into()),
            ("excel_value", text(&self.excel_value)),
            ("dna_value", text(&self.dna_value)),
            ("dna_provenance", text(&self.dna_provenance)),
            ("excel_formula", text(&self.excel_formula)),
            ("dna_formula", text(&self.dna_formula)),
            ("excel_spill", text(&self.excel_spill)),
            ("dna_spill", text(&self.dna_spill)),
            ("excel_changed", flag(self.excel_changed)),
            ("dna_changed", flag(self.dna_changed)),
            ("dna_recalculated", self.dna_recalculated.into()),
        ])
    }
}

/// What one state's comparison found.
#[derive(Clone, Debug, Default, PartialEq)]
struct Judged {
    counts: Counts,
    differences: Vec<Difference>,
}

/// One sheet of a state on both sides, with the state before.
struct SheetPair<'a> {
    at_state: StateRef<'a>,
    name: &'a str,
    excel: &'a SheetReading,
    dna: &'a DnaSheet,
    /// The previous state's sheet of this name on each side; the outer `None` in state 0.
    excel_before: Option<Option<&'a SheetReading>>,
    dna_before: Option<Option<&'a DnaSheet>>,
    /// Whether values are compared by type and change only (`change_only_sheets`).
    change_only: bool,
    manual: bool,
    saved: bool,
}

impl SheetPair<'_> {
    fn excel_changed(&self, at: At) -> Option<bool> {
        let before = self.excel_before?.and_then(|sheet| sheet.cells.get(&at));
        Some(before != self.excel.cells.get(&at))
    }

    fn dna_value(&self, at: At) -> Option<&String> {
        self.dna.cells.get(&at).and_then(|cell| cell.value.as_ref())
    }

    fn dna_changed(&self, at: At) -> Option<bool> {
        let before = self
            .dna_before?
            .and_then(|sheet| sheet.cells.get(&at))
            .and_then(|cell| cell.value.as_ref());
        Some(before != self.dna_value(at))
    }

    /// What differs between the two values of a calculated cell, or `None`.
    fn calculated_difference(&self, at: At) -> Option<String> {
        let (excel, dna) = (self.excel.cells.get(&at), self.dna_value(at));
        if !self.change_only {
            return value_difference(excel, dna);
        }
        if value_class(excel) != value_class(dna) {
            return Some("type".to_owned());
        }
        match (self.excel_changed(at), self.dna_changed(at)) {
            (Some(excel), Some(dna)) if excel != dna => Some(format!(
                "change since the previous state (Excel: {}, DNA Calc: {})",
                if excel { "changed" } else { "unchanged" },
                if dna { "changed" } else { "unchanged" }
            )),
            _ => None,
        }
    }

    /// Why DNA Calc's value at `at` is not one a calculated cell is compared by, or `None`: only
    /// a value the engine calculated counts, and a stale one only while the mode is manual or Excel's formulas wait too.
    fn not_calculated(&self, cell: &DnaCell) -> Option<String> {
        match &cell.standing {
            Standing::Calculated => None,
            Standing::Held(_) if self.manual => None,
            Standing::Held(cause) => Some(format!(
                "stale in automatic calculation ({cause}): not recalculated"
            )),
            Standing::FileCache if self.saved => None,
            Standing::FileCache => Some("a file cache, not calculated".to_owned()),
            Standing::Stale(cause) => Some(format!("no calculated value ({cause})")),
            Standing::Constant => Some("a constant, not a calculated value".to_owned()),
            Standing::Refused(refusal) => Some(format!("not modelled: {refusal}")),
            Standing::Empty => None,
        }
    }

    fn difference(
        &self,
        at: At,
        group: &'static str,
        verdict: &'static str,
        what: String,
    ) -> Difference {
        let cell = self.dna.cells.get(&at);
        Difference {
            state: self.at_state.state,
            op: self.at_state.op.to_owned(),
            kind: self.at_state.kind,
            sheet: self.name.to_owned(),
            cell: cell_name(at),
            group,
            verdict,
            what,
            excel_value: self.excel.cells.get(&at).cloned(),
            dna_value: cell.and_then(|cell| cell.value.clone()),
            dna_provenance: cell.map(|cell| cell.standing.label()),
            excel_formula: self.excel.formulas.get(&at).cloned(),
            dna_formula: cell.and_then(|cell| cell.formula.clone()),
            excel_spill: self.excel.spills.get(&at).cloned(),
            dna_spill: cell.and_then(|cell| cell.spill.clone()),
            excel_changed: self.excel_changed(at),
            dna_changed: self.dna_changed(at),
            dna_recalculated: cell.is_some_and(|cell| cell.recalculated),
        }
    }
}

/// What differs between two encoded values, or `None` when they are the same.
fn value_difference(excel: Option<&String>, dna: Option<&String>) -> Option<String> {
    match (excel, dna) {
        (excel, dna) if excel == dna => None,
        (Some(_), None) => Some("a value only in Excel".to_owned()),
        (None, Some(_)) => Some("a value only in DNA Calc".to_owned()),
        (excel, dna) if value_class(excel) != value_class(dna) => Some("type".to_owned()),
        (excel, _) if value_class(excel) == Some("e") => Some("error".to_owned()),
        _ => Some("value".to_owned()),
    }
}

/// A spill range in one spelling, so that `d1:e3` and `D1:E3` are the same range.
fn same_range(excel: Option<&String>, dna: Option<&String>) -> bool {
    let spelled = |range: Option<&String>| {
        range.map(|range| {
            parse_range(range).map_or_else(|| range.clone(), |(a, b)| range_name(a, b))
        })
    };
    spelled(excel) == spelled(dna)
}

/// The cells Excel's spill ranges fill beside their anchors, each with its anchor.
fn excel_filled(sheet: &SheetReading) -> BTreeMap<At, At> {
    let mut filled = BTreeMap::new();
    for (anchor, range) in &sheet.spills {
        let Some((first, last)) = parse_range(range) else {
            continue;
        };
        let cells = u64::from(last.0 - first.0 + 1) * u64::from(last.1 - first.1 + 1);
        if cells > CELL_LIMIT {
            continue;
        }
        for row in first.0..=last.0 {
            for column in first.1..=last.1 {
                if (row, column) != *anchor {
                    filled.insert((row, column), *anchor);
                }
            }
        }
    }
    filled
}

/// Compares one state, per the README's counting rules (the module's documentation says how
/// spilled cells are counted). `excel_before` and `dna_before` are the state before, `None` in
/// state 0.
fn compare_state(
    excel: &BookReading,
    excel_before: Option<&BookReading>,
    dna: &DnaBook,
    dna_before: Option<&DnaBook>,
    change_only: &BTreeSet<String>,
    at_state: StateRef<'_>,
) -> Judged {
    let mut judged = Judged::default();
    let excel_names: Vec<&str> = excel
        .sheets
        .iter()
        .map(|sheet| sheet.name.as_str())
        .collect();
    let dna_names: Vec<&str> = dna.sheets.iter().map(|sheet| sheet.name.as_str()).collect();
    judged.counts.sheet_lists += 1;
    if excel_names != dna_names {
        judged.counts.sheet_lists_differing += 1;
        judged.differences.push(Difference {
            state: at_state.state,
            op: at_state.op.to_owned(),
            kind: at_state.kind,
            sheet: String::new(),
            cell: String::new(),
            group: "sheets",
            verdict: "differs",
            what: format!("the sheets: Excel {excel_names:?}, DNA Calc {dna_names:?}"),
            excel_value: None,
            dna_value: None,
            dna_provenance: None,
            excel_formula: None,
            dna_formula: None,
            excel_spill: None,
            dna_spill: None,
            excel_changed: None,
            dna_changed: None,
            dna_recalculated: false,
        });
    }
    let mut names = excel_names.clone();
    names.extend(dna_names.iter().filter(|name| !excel_names.contains(name)));
    let (no_reading, no_sheet) = (SheetReading::default(), DnaSheet::default());
    for name in names {
        let pair = SheetPair {
            at_state,
            name,
            excel: excel.sheet(name).unwrap_or(&no_reading),
            dna: dna.sheet(name).unwrap_or(&no_sheet),
            excel_before: excel_before.map(|book| book.sheet(name)),
            dna_before: dna_before.map(|book| book.sheet(name)),
            change_only: change_only.contains(name),
            manual: dna.manual || at_state.excel_waits,
            saved: dna.saved,
        };
        compare_sheet(&pair, &mut judged);
    }
    judged
}

fn compare_sheet(pair: &SheetPair<'_>, judged: &mut Judged) {
    let (excel, dna) = (pair.excel, pair.dna);
    let filled = excel_filled(excel);
    let keys: BTreeSet<At> = excel
        .cells
        .keys()
        .chain(excel.formulas.keys())
        .chain(dna.cells.keys())
        .copied()
        .collect();
    let is_formula = |at: &At| {
        excel.formulas.contains_key(at) || dna.cells.get(at).is_some_and(|cell| cell.holds_formula)
    };
    // The anchor a spilled cell belongs to: Excel's when Excel's spill fills it, else DNA Calc's.
    let anchor_of = |at: &At| {
        filled
            .get(at)
            .copied()
            .or_else(|| dna.cells.get(at).and_then(|cell| cell.anchor))
    };

    // The cells the dynamic arrays spill into: counted apart, and a difference fails the anchor.
    let mut spilled_wrong: BTreeSet<At> = BTreeSet::new();
    for at in keys.iter().filter(|at| !is_formula(at)) {
        let Some(anchor) = anchor_of(at) else {
            continue;
        };
        judged.counts.spilled += 1;
        let what = dna
            .cells
            .get(at)
            .and_then(|cell| pair.not_calculated(cell))
            .or_else(|| pair.calculated_difference(*at));
        if let Some(what) = what {
            judged.counts.spilled_differing += 1;
            spilled_wrong.insert(anchor);
            let what = format!("{what} (spilled from {})", cell_name(anchor));
            judged
                .differences
                .push(pair.difference(*at, "spilled", "differs", what));
        }
    }

    for at in &keys {
        let (excel_formula, cell) = (excel.formulas.get(at), dna.cells.get(at));
        if !is_formula(at) {
            if anchor_of(at).is_none() {
                judged.counts.constants += 1;
                if let Some(what) = value_difference(excel.cells.get(at), pair.dna_value(*at)) {
                    judged.counts.constants_differing += 1;
                    judged
                        .differences
                        .push(pair.difference(*at, "constant", "differs", what));
                }
            }
            continue;
        }
        judged.counts.formulas += 1;
        let holds_formula = cell.is_some_and(|cell| cell.holds_formula);
        // A cell Excel lists as a formula cell that DNA Calc fills from a spill is judged by its
        // value: the anchor's formula calculated it.
        let spilled_here = cell.is_some_and(|cell| cell.anchor.is_some());
        let verdict: Result<bool, (&'static str, String)> = match (excel_formula, cell) {
            (None, _) => Err(("mismatched", "a formula only in DNA Calc".to_owned())),
            (Some(_), Some(cell)) if holds_formula || spilled_here => {
                if let Standing::Refused(refusal) = &cell.standing {
                    Err(("refused", format!("not modelled: {refusal}")))
                } else if let Some(what) = pair.not_calculated(cell) {
                    Err(("mismatched", what))
                } else if let Some(what) = pair.calculated_difference(*at) {
                    Err(("mismatched", what))
                } else if !same_range(excel.spills.get(at), cell.spill.as_ref()) {
                    Err(("mismatched", "spill range".to_owned()))
                } else if spilled_wrong.contains(at) {
                    // The spilled cells that differ are listed themselves, each with its anchor.
                    Err(("mismatched", "a spilled value".to_owned()))
                } else {
                    Ok(matches!(cell.standing, Standing::Held(_)))
                }
            }
            (Some(_), _) => Err(("mismatched", "a formula only in Excel".to_owned())),
        };
        match verdict {
            Ok(held) => {
                judged.counts.matched += 1;
                judged.counts.held += u64::from(held);
            }
            Err((verdict, what)) => {
                if verdict == "refused" {
                    judged.counts.refused += 1;
                } else {
                    judged.counts.mismatched += 1;
                }
                judged
                    .differences
                    .push(pair.difference(*at, "formula", verdict, what));
            }
        }
        // The formula texts, where both sides hold a formula in the cell.
        if let (Some(excel_text), true) = (excel_formula, holds_formula) {
            judged.counts.texts += 1;
            let dna_text = cell.and_then(|cell| cell.formula.as_ref());
            if dna_text != Some(excel_text) {
                judged.counts.texts_differing += 1;
                let what = match dna_text {
                    Some(_) => "formula text",
                    None => "DNA Calc shows no formula text for the cell",
                };
                judged.differences.push(pair.difference(
                    *at,
                    "formula-text",
                    "differs",
                    what.to_owned(),
                ));
            }
        }
    }
}

/// A state DNA Calc did not reach, because it refused the step or one before it: every formula
/// cell Excel lists is refused, and nothing else is compared.
fn refuse_state(excel: &BookReading, reason: &str, at_state: StateRef<'_>) -> Judged {
    let mut judged = Judged::default();
    for sheet in &excel.sheets {
        for (at, formula) in &sheet.formulas {
            judged.counts.formulas += 1;
            judged.counts.refused += 1;
            judged.differences.push(Difference {
                state: at_state.state,
                op: at_state.op.to_owned(),
                kind: at_state.kind,
                sheet: sheet.name.clone(),
                cell: cell_name(*at),
                group: "formula",
                verdict: "refused",
                what: format!("step refused: {reason}"),
                excel_value: sheet.cells.get(at).cloned(),
                dna_value: None,
                dna_provenance: None,
                excel_formula: Some(formula.clone()),
                dna_formula: None,
                excel_spill: sheet.spills.get(at).cloned(),
                dna_spill: None,
                excel_changed: None,
                dna_changed: None,
                dna_recalculated: false,
            });
        }
    }
    judged
}

/// One judged state of a case.
#[derive(Clone, Debug, PartialEq)]
struct StateResult {
    op: String,
    kind: &'static str,
    echo: Value,
    counts: Counts,
    /// Why every formula cell of the state is refused.
    step_refused: Option<String>,
    /// DNA Calc's refusal of a step Excel refused too.
    refused_as_excel: Option<String>,
    excel_error: Option<String>,
    excel_calculation_state: Option<u64>,
    /// What stopped the step's calculation in DNA Calc.
    calculation: Option<String>,
    dna_manual: Option<bool>,
}

/// One judged case.
#[derive(Clone, Debug, PartialEq)]
struct CaseResult {
    name: String,
    scenario_sha256: String,
    book_sha256: String,
    /// The locale the replay ran under: Excel's user culture and its decimal and thousands
    /// separators; `None` when the replay ran without one.
    locale: Option<[String; 3]>,
    /// Why the replay ran without a locale.
    locale_note: Option<String>,
    states: Vec<StateResult>,
    differences: Vec<Difference>,
}

impl CaseResult {
    fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for state in &self.states {
            counts.add(&state.counts);
        }
        counts
    }
}

/// Whether `stated` is the hash of `bytes`, or of its text with the other line endings (a
/// checkout may change a text file's line endings).
fn hash_agrees(stated: &str, bytes: &[u8]) -> bool {
    let agrees = |bytes: &[u8]| stated.eq_ignore_ascii_case(&sha256_hex(bytes));
    if agrees(bytes) {
        return true;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let unix = text.replace("\r\n", "\n");
    agrees(unix.as_bytes()) || agrees(unix.replace('\n', "\r\n").as_bytes())
}

/// Judges one case from the bytes of its three files.
fn judge_case(
    name: &str,
    scenario: &[u8],
    book: &[u8],
    excel: &[u8],
    saved: bool,
) -> Result<CaseResult, Unjudged> {
    let script = parse_scenario(text_of(scenario, "scenario.json")?)?;
    let record = read_excel(text_of(excel, "excel.json")?)?;
    if let Some(case) = &script.case
        && case != name
    {
        return Err(
            format!("scenario.json is of the case {case:?}, its folder is {name:?}").into(),
        );
    }
    if let Some(stated) = &record.scenario_sha256
        && !hash_agrees(stated, scenario)
    {
        return Err(format!(
            "excel.json was read for another scenario.json (scenario_sha256 {stated}, this file {})",
            sha256_hex(scenario)
        )
        .into());
    }
    if let Some(stated) = &record.book_sha256
        && !stated.eq_ignore_ascii_case(&sha256_hex(book))
    {
        return Err(format!(
            "excel.json was read from another book.xlsx (book_sha256 {stated}, this file {})",
            sha256_hex(book)
        )
        .into());
    }
    if record.states.len() != script.steps.len() + 1 {
        return Err(format!(
            "excel.json holds {} states, the script has {} steps (one state for the open and one per step)",
            record.states.len(),
            script.steps.len()
        )
        .into());
    }
    for (index, step) in script.steps.iter().enumerate() {
        let state = &record.states[index + 1];
        if !state.op.is_empty() && state.op != step.op {
            return Err(format!(
                "excel.json's state {} is of the step {:?}, the script's step is {:?}",
                index + 1,
                state.op,
                step.op
            )
            .into());
        }
    }
    // The locale Excel read the workbook under, as a capture's is applied (compare.rs).
    let (profile, locale_note) = match &record.locale {
        None => (None, Some(NO_LOCALE.to_owned())),
        Some([culture, decimal, thousands]) => match locale_profile(culture, decimal, thousands) {
            Some(profile) => (Some(profile), None),
            None => (
                None,
                Some(format!(
                    "no profile for the recorded locale {culture} with {decimal:?} and {thousands:?}, so none applied"
                )),
            ),
        },
    };
    let setup = Setup {
        locale: profile,
        clock: record
            .time
            .as_deref()
            .and_then(serial_of)
            .unwrap_or(DEFAULT_CLOCK),
        file: record.file.clone().unwrap_or_else(|| BOOK_NAME.to_owned()),
        saved,
    };
    let excel_refused = |state: usize| record.states[state].error.is_some();
    let replayed = replay(&script, book, &setup, &excel_refused)?;

    let mut states = Vec::with_capacity(record.states.len());
    let mut differences = Vec::new();
    let mut dna_before: Option<&DnaBook> = None;
    for (index, (excel_state, dna_state)) in record.states.iter().zip(&replayed).enumerate() {
        let (op, kind, echo) = match index.checked_sub(1).map(|step| &script.steps[step]) {
            Some(step) => (step.op.as_str(), step.kind, step.echo.clone()),
            None => ("open", "open", Value::Array(vec!["open".into()])),
        };
        let at_state = StateRef {
            state: index,
            op,
            kind,
            excel_waits: excel_state.calculation_state == Some(2),
        };
        let excel_before = index
            .checked_sub(1)
            .map(|before| &record.states[before].book);
        let mut result = StateResult {
            op: op.to_owned(),
            kind,
            echo,
            counts: Counts::default(),
            step_refused: None,
            refused_as_excel: None,
            excel_error: excel_state.error.clone(),
            excel_calculation_state: excel_state.calculation_state,
            calculation: None,
            dna_manual: None,
        };
        let judged = match dna_state {
            Replayed::Refused(reason) => {
                result.step_refused = Some(reason.clone());
                refuse_state(&excel_state.book, reason, at_state)
            }
            Replayed::Read {
                book,
                trouble,
                refused_as_excel,
            } => {
                result.calculation = trouble.clone();
                result.refused_as_excel = refused_as_excel.clone();
                result.dna_manual = Some(book.manual);
                let judged = compare_state(
                    &excel_state.book,
                    excel_before,
                    book,
                    dna_before,
                    &script.change_only,
                    at_state,
                );
                dna_before = Some(book);
                judged
            }
        };
        result.counts = judged.counts;
        differences.extend(judged.differences);
        states.push(result);
    }
    Ok(CaseResult {
        name: name.to_owned(),
        scenario_sha256: sha256_hex(scenario),
        book_sha256: sha256_hex(book),
        locale: record.locale.clone().filter(|_| locale_note.is_none()),
        locale_note,
        states,
        differences,
    })
}

/// What a run found of the cases under a root.
#[derive(Clone, Debug, Default, PartialEq)]
struct RunResult {
    cases: Vec<CaseResult>,
    /// Cases with no `excel.json`: awaiting their Excel reading, not judged, never a pass.
    awaiting: Vec<String>,
    /// Cases that could not be judged, each with why.
    unjudged: Vec<(String, Unjudged)>,
}

/// The cases under `root`: the names of its sub-directories that hold a `scenario.json`.
fn case_names(root: &Path) -> Result<Vec<String>, String> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot list {}: {error}", root.display())),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot list {}: {error}", root.display()))?;
        if entry.path().join("scenario.json").is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The workbook that `scenario` describes, made anew: for a case whose Excel file is not kept.
fn built_book(scenario: &[u8]) -> Result<Vec<u8>, String> {
    let document = serde_json::from_slice(scenario).map_err(|error| error.to_string())?;
    crate::fuzz::built_book(&document)
}

/// Judges the named cases under `root`, or every case when none is named, against `build` of Excel where that answered
/// differently.
fn run_cases(root: &Path, only: &[String], build: Option<u32>, saved: bool) -> Result<RunResult, String> {
    let names = if only.is_empty() {
        case_names(root)?
    } else {
        only.to_vec()
    };
    let mut run = RunResult::default();
    for name in names {
        let folder = root.join(&name);
        let read = |file: &str| {
            fs::read(folder.join(file))
                .map_err(|error| format!("cannot read {name}/{file}: {error}"))
        };
        let scenario = match read("scenario.json") {
            Ok(bytes) => bytes,
            Err(why) => {
                run.unjudged.push((name, why.into()));
                continue;
            }
        };
        if !folder.join("excel.json").is_file() {
            run.awaiting.push(name);
            continue;
        }
        let other = build.map(|build| format!("excel-{build}.json")).filter(|file| folder.join(file).is_file());
        let judged = read(other.as_deref().unwrap_or("excel.json"))
            .and_then(|excel| {
                let book = if folder.join(BOOK_NAME).is_file() {
                    read(BOOK_NAME)?
                } else {
                    built_book(&scenario)
                        .map_err(|why| format!("{name} has no {BOOK_NAME}: {why}"))?
                };
                Ok((book, excel))
            })
            .map_err(Unjudged::from)
            .and_then(|(book, excel)| judge_case(&name, &scenario, &book, &excel, saved));
        match judged {
            Ok(case) => run.cases.push(case),
            Err(why) => run.unjudged.push((name, why)),
        }
    }
    Ok(run)
}

/// The states and counts of each step kind, over `states`.
fn by_kind<'a>(
    states: impl Iterator<Item = &'a StateResult>,
) -> BTreeMap<&'static str, (u64, Counts)> {
    let mut kinds: BTreeMap<&'static str, (u64, Counts)> = BTreeMap::new();
    for state in states {
        let (count, counts) = kinds.entry(state.kind).or_default();
        *count += 1;
        counts.add(&state.counts);
    }
    kinds
}

fn kinds_json(kinds: &BTreeMap<&'static str, (u64, Counts)>) -> Value {
    Value::Object(
        kinds
            .iter()
            .map(|(kind, (states, counts))| {
                let members = object([("states", (*states).into()), ("counts", counts.json())]);
                ((*kind).to_owned(), members)
            })
            .collect(),
    )
}

/// Why formula cells fail: each distinct reason (what differs, the refusal, the refused step)
/// with the number of formula cells that fail for it, over all states. The counts add up to
/// mismatched + refused.
fn failures<'a>(differences: impl Iterator<Item = &'a Difference>) -> BTreeMap<String, u64> {
    let mut reasons: BTreeMap<String, u64> = BTreeMap::new();
    for difference in differences.filter(|difference| difference.group == "formula") {
        *reasons.entry(difference.what.clone()).or_default() += 1;
    }
    reasons
}

fn failures_json(reasons: &BTreeMap<String, u64>) -> Value {
    Value::Object(
        reasons
            .iter()
            .map(|(reason, cells)| (reason.clone(), (*cells).into()))
            .collect(),
    )
}

/// The record of a run's numbers: per case and per step kind, the totals and the cases not
/// judged. Its content depends on the cases and on DNA Calc only: no time, no path, keys sorted.
fn summary_json(run: &RunResult) -> Value {
    let mut total = Counts::default();
    let mut cases = BTreeMap::new();
    for case in &run.cases {
        let counts = case.counts();
        total.add(&counts);
        let refused: Vec<Value> = case
            .states
            .iter()
            .enumerate()
            .filter_map(|(index, state)| {
                let reason = state.step_refused.as_ref()?;
                Some(object([
                    ("state", index.into()),
                    ("reason", reason.clone().into()),
                ]))
            })
            .take(1)
            .collect();
        cases.insert(
            case.name.clone(),
            object([
                ("states", case.states.len().into()),
                ("counts", counts.json()),
                (
                    "failures",
                    failures_json(&failures(case.differences.iter())),
                ),
                ("kinds", kinds_json(&by_kind(case.states.iter()))),
                (
                    "step_refused",
                    refused.first().cloned().unwrap_or(Value::Null),
                ),
                ("scenario_sha256", case.scenario_sha256.clone().into()),
                ("book_sha256", case.book_sha256.clone().into()),
                (
                    "locale",
                    case.locale
                        .as_ref()
                        .map_or(Value::Null, |[culture, decimal, thousands]| {
                            object([
                                ("user_culture", culture.clone().into()),
                                ("decimal_separator", decimal.clone().into()),
                                ("thousands_separator", thousands.clone().into()),
                            ])
                        }),
                ),
                (
                    "locale_note",
                    case.locale_note.clone().map_or(Value::Null, Value::String),
                ),
            ]),
        );
    }
    let states: usize = run.cases.iter().map(|case| case.states.len()).sum();
    let all_states = run.cases.iter().flat_map(|case| case.states.iter());
    let all_failures = failures(run.cases.iter().flat_map(|case| case.differences.iter()));
    let unjudged: BTreeMap<String, Value> = run
        .unjudged
        .iter()
        .map(|(name, why)| (name.clone(), why.message.clone().into()))
        .collect();
    object([
        ("format", SUMMARY_FORMAT.into()),
        ("cases", Value::Object(cases.into_iter().collect())),
        ("kinds", kinds_json(&by_kind(all_states))),
        (
            "total",
            object([
                ("cases", run.cases.len().into()),
                ("states", states.into()),
                ("counts", total.json()),
                ("failures", failures_json(&all_failures)),
            ]),
        ),
        ("awaiting_excel_reading", run.awaiting.clone().into()),
        ("unjudged", Value::Object(unjudged.into_iter().collect())),
    ])
}

/// One case's record with every difference.
fn case_json(case: &CaseResult) -> Value {
    let text = |value: &Option<String>| value.clone().map_or(Value::Null, Value::String);
    let states: Vec<Value> = case
        .states
        .iter()
        .enumerate()
        .map(|(index, state)| {
            object([
                ("state", index.into()),
                ("op", state.echo.clone()),
                ("kind", state.kind.into()),
                ("counts", state.counts.json()),
                ("step_refused", text(&state.step_refused)),
                ("refused_as_excel", text(&state.refused_as_excel)),
                ("excel_error", text(&state.excel_error)),
                (
                    "excel_calculation_state",
                    state
                        .excel_calculation_state
                        .map_or(Value::Null, Value::from),
                ),
                ("dna_calculation", text(&state.calculation)),
                (
                    "dna_calculation_mode",
                    state.dna_manual.map_or(Value::Null, |manual| {
                        if manual { "manual" } else { "automatic" }.into()
                    }),
                ),
            ])
        })
        .collect();
    object([
        ("format", CASE_FORMAT.into()),
        ("case", case.name.clone().into()),
        ("counts", case.counts().json()),
        ("states", states.into()),
        (
            "differences",
            case.differences
                .iter()
                .map(Difference::json)
                .collect::<Vec<Value>>()
                .into(),
        ),
    ])
}

/// The lines the command prints: the cases, the step kinds, the total.
fn report(run: &RunResult) -> String {
    let mut lines = String::new();
    let mut total = Counts::default();
    for case in &run.cases {
        let counts = case.counts();
        total.add(&counts);
        lines.push_str(&format!(
            "{}: states {}, {}{}\n",
            case.name,
            case.states.len(),
            counts.line(),
            case.locale_note
                .as_ref()
                .map_or_else(String::new, |note| format!(", {note}"))
        ));
        if counts.sheet_lists_differing > 0 {
            lines.push_str(&format!(
                "  the sheet list differs in {} of {} states\n",
                counts.sheet_lists_differing, counts.sheet_lists
            ));
        }
        for (index, state) in case.states.iter().enumerate() {
            if let Some(why) = &state.refused_as_excel {
                lines.push_str(&format!(
                    "  state {index} ({}): refused by both (DNA Calc: {why})\n",
                    state.op
                ));
            }
            if let Some(trouble) = &state.calculation {
                lines.push_str(&format!("  state {index} ({}): {trouble}\n", state.op));
            }
        }
        if let Some((index, reason)) = case
            .states
            .iter()
            .enumerate()
            .find_map(|(index, state)| Some((index, state.step_refused.as_ref()?)))
        {
            lines.push_str(&format!(
                "  refused from state {index} to the end: {reason}\n"
            ));
        }
    }
    for name in &run.awaiting {
        lines.push_str(&format!("{name}: awaiting Excel reading (not judged)\n"));
    }
    for (name, why) in &run.unjudged {
        lines.push_str(&format!("{name}: NOT JUDGED: {}\n", why.message));
    }
    let kinds = by_kind(run.cases.iter().flat_map(|case| case.states.iter()));
    if !kinds.is_empty() {
        lines.push_str("by step kind:\n");
    }
    for kind in KINDS {
        if let Some((states, counts)) = kinds.get(kind) {
            lines.push_str(&format!(
                "  {kind}: states {states}, formula cells {}, matched {} (held {}), mismatched {}, refused {}\n",
                counts.formulas, counts.matched, counts.held, counts.mismatched, counts.refused
            ));
        }
    }
    let states: usize = run.cases.iter().map(|case| case.states.len()).sum();
    lines.push_str(&format!(
        "total: cases {}, states {states}, formula cells {}, pass {} ({}), fail {} (mismatched {} + refused {}), \
         held {}, constants {}/{} differing, spilled {}/{} differing, formula texts {}/{} differing; \
         awaiting Excel reading {}, not judged {}\n",
        run.cases.len(),
        total.formulas,
        total.matched,
        pass_rate(&total),
        total.mismatched + total.refused,
        total.mismatched,
        total.refused,
        total.held,
        total.constants,
        total.constants_differing,
        total.spilled,
        total.spilled_differing,
        total.texts,
        total.texts_differing,
        run.awaiting.len(),
        run.unjudged.len()
    ));
    lines
}

#[derive(Debug, PartialEq, Eq)]
struct Request {
    cases: Vec<String>,
    root: Option<PathBuf>,
    out: Option<PathBuf>,
    record: bool,
    build: Option<u32>,
    saved: bool,
}

fn parse_args(args: &[String]) -> Result<Request, String> {
    let mut request = Request {
        cases: Vec::new(),
        root: None,
        out: None,
        record: false,
        build: None,
        saved: false,
    };
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--case" => request.cases.push(value()?),
            "--root" => request.root = Some(PathBuf::from(value()?)),
            "--out" => request.out = Some(PathBuf::from(value()?)),
            "--record" => request.record = true,
            "--saved" => request.saved = true,
            "--build" => request.build = Some(value()?.parse().map_err(|_| "--build takes a number such as 20729")?),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if request.record && request.build.is_some() {
        return Err("--record records the newest answers, so it takes no --build".to_owned());
    }
    if request.record && request.saved {
        return Err("--record records workbooks calculated as they open, so it takes no --saved".to_owned());
    }
    if request.record && !request.cases.is_empty() {
        return Err("--record records every case, so it takes no --case".to_owned());
    }
    Ok(request)
}

fn default_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(DEFAULT_ROOT)
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn run_code(args: &[String]) -> u8 {
    let request = match parse_args(args) {
        Ok(request) => request,
        Err(why) => {
            eprintln!("xtask scenario: {why}\n{USAGE}");
            return EXIT_USAGE;
        }
    };
    let root = request.root.clone().unwrap_or_else(default_root);
    let run = match run_cases(&root, &request.cases, request.build, request.saved) {
        Ok(run) => run,
        Err(why) => {
            eprintln!("xtask scenario: {why}");
            return EXIT_UNJUDGED;
        }
    };
    println!("scenario: cases under {}", root.display());
    print!("{}", report(&run));
    let mut failed = !run.unjudged.is_empty();
    let summary = summary_json(&run);
    let mut written = Vec::new();
    if let Some(out) = &request.out {
        let mut files = vec![(out.join("summary.json"), summary.clone())];
        files.extend(
            run.cases
                .iter()
                .map(|case| (out.join(format!("{}.json", case.name)), case_json(case))),
        );
        let made = fs::create_dir_all(out)
            .map_err(|error| format!("cannot create {}: {error}", out.display()));
        let wrote = made.and_then(|()| {
            files
                .iter()
                .try_for_each(|(path, value)| write_json(path, value))
        });
        // The digest lines of a state whose digest differed, for the reading's writer to compare.
        let lines = wrote.and_then(|()| {
            run.unjudged
                .iter()
                .try_for_each(|(name, why)| match &why.lines {
                    Some((state, lines)) => {
                        let path = out.join(format!("{name}.state{state}.digest-lines.txt"));
                        written.push(path.clone());
                        fs::write(&path, lines)
                            .map_err(|error| format!("cannot write {}: {error}", path.display()))
                    }
                    None => Ok(()),
                })
        });
        match lines {
            Ok(()) => written.extend(files.into_iter().map(|(path, _)| path)),
            Err(why) => {
                eprintln!("xtask scenario: {why}");
                failed = true;
            }
        }
    }
    if request.record {
        if failed {
            eprintln!("xtask scenario: nothing recorded, because a case was not judged");
        } else {
            let path = root.join("summary.json");
            match write_json(&path, &summary) {
                Ok(()) => written.push(path),
                Err(why) => {
                    eprintln!("xtask scenario: {why}");
                    failed = true;
                }
            }
        }
    }
    for path in written {
        println!("wrote {}", path.display());
    }
    if failed { EXIT_UNJUDGED } else { 0 }
}

pub fn run(args: &[String]) -> ExitCode {
    ExitCode::from(run_code(args))
}

/// Native-only: the package is native-only; these tests drive calc-host sessions in memory and
/// one reads the committed engine cases from the file system.
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at_state(state: usize) -> StateRef<'static> {
        StateRef {
            state,
            op: "set",
            kind: "edit-input",
            excel_waits: false,
        }
    }

    #[test]
    fn cell_and_range_addresses_are_read_and_written() {
        assert_eq!(parse_cell("A1"), Some((1, 1)));
        assert_eq!(parse_cell("b12"), Some((12, 2)));
        assert_eq!(parse_cell("AA10"), Some((10, 27)));
        assert_eq!(parse_cell("XFD1048576"), Some((1_048_576, 16_384)));
        for refused in [
            "", "A", "1", "A0", "A01", "XFE1", "A1048577", "AAAA1", "A1:B2", "A-1", "$A$1",
        ] {
            assert_eq!(parse_cell(refused), None, "{refused}");
        }
        for at in [
            (1, 1),
            (7, 26),
            (3, 27),
            (9, 702),
            (2, 703),
            (1_048_576, 16_384),
        ] {
            assert_eq!(parse_cell(&cell_name(at)), Some(at));
        }
        assert_eq!(cell_name((3, 28)), "AB3");
        assert_eq!(parse_range("A1:B2"), Some(((1, 1), (2, 2))));
        assert_eq!(parse_range("B2:A1"), Some(((1, 1), (2, 2))));
        assert_eq!(parse_range("C3"), Some(((3, 3), (3, 3))));
        assert_eq!(parse_range("A1:"), None);
        assert_eq!(range_name((1, 4), (3, 5)), "D1:E3");
        assert_eq!(
            parse_cell_ref("In!B2"),
            Ok(CellRef {
                sheet: "In".into(),
                at: (2, 2)
            })
        );
        assert_eq!(
            parse_range_ref("My Sheet!A1:C2"),
            Ok(RangeRef {
                sheet: "My Sheet".into(),
                first: (1, 1),
                last: (2, 3)
            })
        );
        assert!(parse_cell_ref("B2").is_err());
        assert!(parse_cell_ref("In!").is_err());
        assert!(parse_range_ref("!A1").is_err());
    }

    #[test]
    fn values_are_encoded_as_the_reading_writes_them() {
        let text = |text: &str| {
            CalcValue::text(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            ))
        };
        assert_eq!(encode_value(&CalcValue::number(1.5)), "n:3ff8000000000000");
        assert_eq!(encode_value(&CalcValue::number(0.0)), "n:0000000000000000");
        assert_eq!(encode_value(&CalcValue::number(-0.0)), "n:8000000000000000");
        assert_eq!(encode_value(&text("na")), "s:na");
        assert_eq!(encode_value(&text("")), "s:");
        assert_eq!(encode_value(&text("a:b")), "s:a:b");
        assert_eq!(encode_value(&CalcValue::logical(true)), "b:1");
        assert_eq!(encode_value(&CalcValue::logical(false)), "b:0");
        assert_eq!(encode_value(&CalcValue::empty()), "empty");
        let numbers: Vec<(&str, u32)> = WorksheetErrorCode::all()
            .into_iter()
            .map(|code| (code.excel_spelling(), excel_error_number(code)))
            .collect();
        assert_eq!(
            numbers,
            [
                ("#NULL!", 2000),
                ("#DIV/0!", 2007),
                ("#VALUE!", 2015),
                ("#REF!", 2023),
                ("#NAME?", 2029),
                ("#NUM!", 2036),
                ("#N/A", 2042),
                ("#BUSY!", 2051),
                ("#GETTING_DATA", 2043),
                ("#SPILL!", 2045),
                ("#CALC!", 2050),
                ("#FIELD!", 2049),
                ("#BLOCKED!", 2047),
                ("#CONNECT!", 2046),
            ]
        );
        assert_eq!(
            encode_value(&CalcValue::error(WorksheetErrorCode::NA)),
            "e:2042"
        );
        let class = |text: &str| value_class(Some(&text.to_owned())).map(str::to_owned);
        assert_eq!(class("n:3ff8000000000000").as_deref(), Some("n"));
        assert_eq!(class("s:a:b").as_deref(), Some("s"));
        assert_eq!(class("empty").as_deref(), Some("empty"));
        assert_eq!(value_class(None), None);
    }

    #[test]
    fn a_time_is_read_as_its_serial() {
        assert_eq!(serial_of("1900-03-01T00:00:00Z"), Some(61.0));
        assert_eq!(serial_of("2026-11-30T06:00:00Z"), Some(46_356.25));
        assert_eq!(serial_of("2024-02-29T12:00:00"), Some(45_351.5));
        assert_eq!(serial_of("yesterday"), None);
    }

    fn scenario_text(steps: &str) -> String {
        format!(
            r#"{{"format": "{SCENARIO_FORMAT}", "case": "t", "change_only_sheets": ["Rand"], "steps": {steps}}}"#
        )
    }

    #[test]
    fn row_major_calculation_is_a_distinct_range_operation() {
        let text = scenario_text(r#"[["calculate-row-major","Grid!B1:D2"]]"#);
        let scenario = parse_scenario(&text).unwrap();
        let step = &scenario.steps[0];
        assert_eq!(step.kind, "calc-control");
        assert_eq!(
            step.action,
            Ok(Step::CalculateRowMajor {
                range: parse_range_ref("Grid!B1:D2").unwrap(),
            })
        );
        assert!(read_step("calculate-row-major", &[]).is_err());
    }

    #[test]
    fn steps_are_read_with_their_kinds_and_exact_numbers() {
        let text = scenario_text(
            r##"[
            ["set", "In!A1", 2.5],
            ["set", "In!A2", 0.30000000000000004],
            ["set", "In!A3", {"bits": "3fb999999999999a"}],
            ["set", "In!A4", {"e": "#N/A"}],
            ["set", "In!A5", null],
            ["set", "In!A6", "text 12 -3e4"],
            ["set", "In!A7", true],
            ["set", "In!A8", "=A1*2"],
            ["set", "In!A9", -1e-3],
            ["type", "In!B1", "1e3"],
            ["formula", "In!C1", "=SUM(A1:A3)*2"],
            ["clear", "In!A1:B2"],
            ["insert-rows", "In", 2, 2],
            ["delete-cols", "In", 1, 1],
            ["add-sheet", "New", 1],
            ["add-sheet", "Last", null],
            ["delete-sheet", "New"],
            ["rename-sheet", "T", "Tab"],
            ["move-sheet", "Tab", 3],
            ["name", "Rate", "=In!$B$3"],
            ["delete-name", "Rate"],
            ["rename-name", "Rate", "Tax"],
            ["sort", "In!A1:C9", 2, "desc", true],
            ["fill-down", "In!B1:B9"],
            ["fill-right", "In!B1:F1"],
            ["copy", "In!A1:A2", "Out!C1"],
            ["calc-mode", "manual"],
            ["calculate"],
            ["calculate-sheet", "In"],
            ["calculate-range", "In!A1:B2"],
            ["calculate-full"],
            ["calculate-rebuild"],
            ["iteration", true],
            ["data-table", "In!A1:C3", null, "In!E1"],
            ["table-resize", "Sales", "T!A1:B9"],
            ["teleport", "In!A1"],
            ["set", "A1", 1],
            ["calc-mode", "sometimes"]
        ]"##,
        );
        let scenario = parse_scenario(&text).unwrap();
        assert_eq!(scenario.case.as_deref(), Some("t"));
        assert_eq!(scenario.change_only, BTreeSet::from(["Rand".to_owned()]));
        let kinds: Vec<&str> = scenario.steps.iter().map(|step| step.kind).collect();
        assert_eq!(
            kinds,
            [
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-input",
                "edit-formula",
                "edit-input",
                "structure",
                "structure",
                "sheet",
                "sheet",
                "sheet",
                "sheet",
                "sheet",
                "name",
                "name",
                "name",
                "range-op",
                "range-op",
                "range-op",
                "range-op",
                "calc-control",
                "calc-control",
                "calc-control",
                "calc-control",
                "calc-control",
                "calc-control",
                "iteration",
                "data-table",
                "table",
                "unknown",
                "edit-input",
                "calc-control",
            ]
        );
        let cell = |row: u32| CellRef {
            sheet: "In".into(),
            at: (row, 1),
        };
        let action = |index: usize| scenario.steps[index].action.clone();
        let set = |row: u32, entry: Entry| {
            Ok(Step::Set {
                cell: cell(row),
                entry,
            })
        };
        assert_eq!(action(0), set(1, Entry::Number(2.5f64.to_bits())));
        // The exact double of the digits: serde_json's default parser gives the double below it.
        assert_eq!(action(1), set(2, Entry::Number(0x3fd3_3333_3333_3334)));
        assert_eq!(action(2), set(3, Entry::Number(0x3fb9_9999_9999_999a)));
        assert_eq!(action(3), set(4, Entry::Error(WorksheetErrorCode::NA)));
        assert_eq!(action(4), set(5, Entry::Clear));
        assert_eq!(action(5), set(6, Entry::Text("text 12 -3e4".into())));
        assert_eq!(action(6), set(7, Entry::Logical(true)));
        assert_eq!(action(7), set(8, Entry::Formula("=A1*2".into())));
        assert_eq!(action(8), set(9, Entry::Number((-1e-3f64).to_bits())));
        assert_eq!(
            action(12),
            Ok(Step::Axis {
                sheet: "In".into(),
                axis: Axis::Rows,
                change: AxisChange::Insert,
                first: 2,
                count: 2
            })
        );
        assert_eq!(
            action(13),
            Ok(Step::Axis {
                sheet: "In".into(),
                axis: Axis::Columns,
                change: AxisChange::Delete,
                first: 1,
                count: 1
            })
        );
        assert_eq!(
            action(14),
            Ok(Step::AddSheet {
                name: "New".into(),
                position: Some(1)
            })
        );
        assert_eq!(
            action(15),
            Ok(Step::AddSheet {
                name: "Last".into(),
                position: None
            })
        );
        assert_eq!(
            action(22),
            Ok(Step::Sort {
                range: parse_range_ref("In!A1:C9").unwrap(),
                key: 2,
                descending: true,
                header: true
            })
        );
        assert_eq!(action(26), Ok(Step::CalcMode { manual: true }));
        assert_eq!(action(27), Ok(Step::Calculate));
        // The three iteration properties are one step each, all of the kind `iteration`.
        assert_eq!(action(32), Ok(Step::Iteration { on: true }));
        assert_eq!(
            read_step("iteration", &[json!(false)]),
            Ok(Step::Iteration { on: false })
        );
        assert_eq!(
            read_step("max-iterations", &[json!(50)]),
            Ok(Step::MaxIterations { count: 50 })
        );
        assert_eq!(
            read_step("max-change", &[json!({"$n": "0.001"})]),
            Ok(Step::MaxChange { change: 0.001 })
        );
        assert_eq!(
            ["iteration", "max-iterations", "max-change"].map(kind_of),
            ["iteration"; 3]
        );
        // The form that set all three at once is no step any more.
        let together = [json!(true), json!(50), json!(0.001)];
        assert!(read_step("iteration", &together).is_err());
        assert!(read_step("max-iterations", &[json!(1.5)]).is_err());
        assert!(read_step("max-change", &[json!("small")]).is_err());
        assert_eq!(
            action(33),
            Ok(Step::DataTable {
                range: parse_range_ref("In!A1:C3").unwrap(),
                row_input: None,
                column_input: Some(parse_cell_ref("In!E1").unwrap())
            })
        );
        // A step the harness cannot read is kept, to be refused when its turn comes.
        assert!(action(35).unwrap_err().contains("teleport"));
        assert!(action(36).is_err());
        assert!(action(37).is_err());
        // The step as the file writes it is kept for the reports.
        assert_eq!(scenario.steps[0].echo, json!(["set", "In!A1", 2.5]));
        assert_eq!(scenario.steps[27].echo, json!(["calculate"]));

        assert!(parse_scenario(r#"{"format": "other", "steps": []}"#).is_err());
        assert!(parse_scenario(&scenario_text("[[1]]")).is_err());
        assert!(parse_scenario("not json").is_err());
    }

    #[test]
    fn numbers_are_wrapped_outside_strings_only() {
        assert_eq!(
            wrap_numbers(r#"["a 1 \" 2", -1.5e3, {"k": 7}, "é", 0]"#),
            r#"["a 1 \" 2", {"$n":"-1.5e3"}, {"k": {"$n":"7"}}, "é", {"$n":"0"}]"#
        );
        assert_eq!(
            number_of(&json!({"$n": "0.30000000000000004"})),
            Some(0.1 + 0.2)
        );
        assert_eq!(number_of(&json!(4)), Some(4.0));
        assert_eq!(number_of(&json!({"e": "#N/A"})), None);
        assert_eq!(whole_of(&json!({"$n": "12"})), Some(12));
        assert_eq!(whole_of(&json!(1.5)), None);
        assert_eq!(whole_of(&json!(-1)), None);
    }

    /// The README's example, with a second state that drops a spill, changes two values and
    /// adds a sheet. The digests are those of `printf '<lines>' | sha256sum`.
    fn excel_text(second_digest: &str, second_cells: u64) -> String {
        json!({
            "format": EXCEL_FORMAT,
            "case": "t",
            "environment": {"user_culture": "en-ZA", "decimal_separator": ".", "thousands_separator": ",",
                "list_separator": ",", "time": "2026-11-30T06:22:22Z", "more": 1},
            "states": [
                {"step": 0, "op": ["open"], "calculation_state": 0, "sheets": [
                    {"name": "In", "cells": {"A1": "n:3ff8000000000000", "B1": "n:4008000000000000"},
                     "formulas": {"B1": "=A1*2"}, "spills": {"D1": "D1:D3"}}],
                 "counts": {"cells": 2, "formulas": 1, "spills": 1},
                 "digest": "3d6e71717d94dfab8d165ada04af699b592b6d337b058e57b4c604f55190b7c4"},
                {"step": 1, "op": "calculate", "error": "Excel said no", "sheets": [
                    {"name": "In", "cells": {"A1": "n:4004000000000000", "B1": "n:4014000000000000"},
                     "cells_gone": [], "formulas": {}, "formulas_gone": [], "spills": {}, "spills_gone": ["D1"]},
                    {"name": "New", "cells": {"C2": "s:x"}, "formulas": {}, "spills": {}}],
                 "counts": {"cells": second_cells, "formulas": 1, "spills": 0},
                 "digest": second_digest}
            ]
        })
        .to_string()
    }

    const SECOND_DIGEST: &str = "2789454c612873e783fc0540e099da65b34b197ee0f18c49fb208609a549d08b";

    #[test]
    fn excel_states_are_rebuilt_from_their_deltas_and_checked() {
        let record = read_excel(&excel_text(SECOND_DIGEST, 3)).unwrap();
        assert_eq!(record.locale, Some(["en-ZA", ".", ","].map(str::to_owned)));
        assert_eq!(record.time.as_deref(), Some("2026-11-30T06:22:22Z"));
        assert_eq!(record.file, None);
        assert_eq!(record.states.len(), 2);
        assert_eq!(record.states[0].op, "open");
        assert_eq!(record.states[0].calculation_state, Some(0));
        assert_eq!(record.states[0].error, None);
        // A one-element step array that arrived as its string.
        assert_eq!(record.states[1].op, "calculate");
        assert_eq!(record.states[1].error.as_deref(), Some("Excel said no"));
        let second = &record.states[1].book;
        assert_eq!(second.sheets.len(), 2);
        let sheet = second.sheet("In").unwrap();
        assert_eq!(sheet.cells[&(1, 1)], "n:4004000000000000");
        assert_eq!(sheet.cells[&(1, 2)], "n:4014000000000000");
        // The formula the delta did not name is still there; the spill it names as gone is not.
        assert_eq!(sheet.formulas[&(1, 2)], "=A1*2");
        assert!(sheet.spills.is_empty());
        assert_eq!(second.sheet("New").unwrap().cells[&(2, 3)], "s:x");
        assert_eq!(second.counts(), [3, 1, 0]);
        assert_eq!(
            second.digest_lines(),
            "V\tIn\tA1\tn:4004000000000000\nV\tIn\tB1\tn:4014000000000000\nV\tNew\tC2\ts:x\nF\tIn\tB1\t=A1*2\n"
        );

        let wrong = read_excel(&excel_text(&SECOND_DIGEST.replace('2', "3"), 3)).unwrap_err();
        assert!(
            wrong
                .message
                .starts_with("state 1: the rebuilt state's digest is"),
            "{}",
            wrong.message
        );
        assert_eq!(
            wrong
                .lines
                .map(|(state, lines)| (state, lines.lines().count())),
            Some((1, 4))
        );
        let miscounted = read_excel(&excel_text(SECOND_DIGEST, 4)).unwrap_err();
        assert!(
            miscounted.message.contains("rebuilt 3 cells"),
            "{}",
            miscounted.message
        );
        assert!(read_excel(r#"{"format": "other", "states": []}"#).is_err());
    }

    fn reading(
        name: &str,
        cells: &[(&str, &str)],
        formulas: &[(&str, &str)],
        spills: &[(&str, &str)],
    ) -> SheetReading {
        let part = |members: &[(&str, &str)]| {
            members
                .iter()
                .map(|(cell, text)| (parse_cell(cell).unwrap(), (*text).to_owned()))
                .collect()
        };
        SheetReading {
            name: name.to_owned(),
            cells: part(cells),
            formulas: part(formulas),
            spills: part(spills),
        }
    }

    fn constant(value: &str) -> DnaCell {
        DnaCell {
            value: Some(value.to_owned()),
            standing: Standing::Constant,
            holds_formula: false,
            formula: None,
            spill: None,
            anchor: None,
            recalculated: false,
        }
    }

    fn formula(value: &str, text: &str) -> DnaCell {
        DnaCell {
            standing: Standing::Calculated,
            holds_formula: true,
            formula: Some(text.to_owned()),
            recalculated: true,
            ..constant(value)
        }
    }

    fn spilled(value: &str, anchor: &str) -> DnaCell {
        DnaCell {
            standing: Standing::Calculated,
            anchor: parse_cell(anchor),
            ..constant(value)
        }
    }

    fn dna_sheet(name: &str, cells: Vec<(&str, DnaCell)>) -> DnaSheet {
        DnaSheet {
            name: name.to_owned(),
            cells: cells
                .into_iter()
                .map(|(cell, read)| (parse_cell(cell).unwrap(), read))
                .collect(),
        }
    }

    fn compare(excel: &SheetReading, dna: DnaSheet, manual: bool) -> Judged {
        compare_state(
            &BookReading {
                sheets: vec![excel.clone()],
            },
            None,
            &DnaBook {
                sheets: vec![dna],
                manual,
                saved: false,
            },
            None,
            &BTreeSet::new(),
            at_state(1),
        )
    }

    fn whats(judged: &Judged) -> Vec<(String, &'static str, &'static str, String)> {
        judged
            .differences
            .iter()
            .map(|d| (d.cell.clone(), d.group, d.verdict, d.what.clone()))
            .collect()
    }

    #[test]
    fn formula_cells_are_matched_mismatched_or_refused() {
        let excel = reading(
            "S",
            &[
                ("A1", "n:3ff0000000000000"),
                ("B1", "n:4000000000000000"),
                ("B2", "n:4008000000000000"),
                ("B3", "s:x"),
                ("B4", "e:2007"),
                ("B5", "n:4010000000000000"),
                ("B6", "n:4014000000000000"),
                ("B7", "n:4018000000000000"),
                ("B8", "n:0000000000000000"),
            ],
            &[
                ("B1", "=A1*2"),
                ("B2", "=A1*3"),
                ("B3", "=T(A1)"),
                ("B4", "=1/0"),
                ("B5", "=A1*4"),
                ("B6", "=A1*5"),
                ("B7", "=A1*6"),
                ("B8", "=A9"),
            ],
            &[],
        );
        let dna = dna_sheet(
            "S",
            vec![
                ("A1", constant("n:3ff0000000000000")),
                // The same bits: matched. The formula text differs, which is counted apart.
                ("B1", formula("n:4000000000000000", "=a1*2")),
                // Another value.
                ("B2", formula("n:4008000000000001", "=A1*3")),
                // Another type.
                ("B3", formula("n:0000000000000000", "=T(A1)")),
                // Another error.
                ("B4", formula("e:2015", "=1/0")),
                // A typed refusal.
                (
                    "B5",
                    DnaCell {
                        value: None,
                        standing: Standing::Refused("dc-x owns it".into()),
                        ..formula("", "=A1*4")
                    },
                ),
                // The file's cache, with Excel's very value: never a match.
                (
                    "B6",
                    DnaCell {
                        standing: Standing::FileCache,
                        ..formula("n:4014000000000000", "=A1*5")
                    },
                ),
                // A constant where Excel holds a formula.
                ("B7", constant("n:4018000000000000")),
                // A blank result where Excel shows 0.
                ("B8", formula("empty", "=A9")),
                // A formula Excel does not hold.
                ("C1", formula("n:3ff0000000000000", "=A1")),
            ],
        );
        let judged = compare(&excel, dna, false);
        assert_eq!(
            judged.counts,
            Counts {
                formulas: 9,
                matched: 1,
                mismatched: 7,
                refused: 1,
                constants: 1,
                texts: 7,
                texts_differing: 1,
                sheet_lists: 1,
                ..Counts::default()
            }
        );
        let own = |text: &str| text.to_owned();
        assert_eq!(
            whats(&judged),
            [
                (own("B1"), "formula-text", "differs", own("formula text")),
                (
                    own("C1"),
                    "formula",
                    "mismatched",
                    own("a formula only in DNA Calc")
                ),
                (own("B2"), "formula", "mismatched", own("value")),
                (own("B3"), "formula", "mismatched", own("type")),
                (own("B4"), "formula", "mismatched", own("error")),
                (
                    own("B5"),
                    "formula",
                    "refused",
                    own("not modelled: dc-x owns it")
                ),
                (
                    own("B6"),
                    "formula",
                    "mismatched",
                    own("a file cache, not calculated")
                ),
                (
                    own("B7"),
                    "formula",
                    "mismatched",
                    own("a formula only in Excel")
                ),
                (own("B8"), "formula", "mismatched", own("type")),
            ]
        );
        let b2 = &judged.differences[2];
        assert_eq!(b2.excel_value.as_deref(), Some("n:4008000000000000"));
        assert_eq!(b2.dna_value.as_deref(), Some("n:4008000000000001"));
        assert_eq!(b2.dna_provenance.as_deref(), Some("calculated"));
        assert_eq!(
            (b2.excel_formula.as_deref(), b2.dna_formula.as_deref()),
            (Some("=A1*3"), Some("=A1*3"))
        );
        assert_eq!(
            (b2.state, b2.op.as_str(), b2.kind, b2.sheet.as_str()),
            (1, "set", "edit-input", "S")
        );
        assert!(b2.dna_recalculated);
        assert_eq!(pass_rate(&judged.counts), "11.11%");
    }

    #[test]
    fn a_stale_value_is_held_in_manual_mode_only() {
        let excel = reading(
            "S",
            &[("B1", "n:4000000000000000")],
            &[("B1", "=A1*2")],
            &[],
        );
        let held = || {
            dna_sheet(
                "S",
                vec![(
                    "B1",
                    DnaCell {
                        standing: Standing::Held("AwaitingRecalc".into()),
                        ..formula("n:4000000000000000", "=A1*2")
                    },
                )],
            )
        };
        let manual = compare(&excel, held(), true);
        assert_eq!(
            (
                manual.counts.matched,
                manual.counts.held,
                manual.counts.mismatched
            ),
            (1, 1, 0)
        );
        let automatic = compare(&excel, held(), false);
        assert_eq!(
            (
                automatic.counts.matched,
                automatic.counts.held,
                automatic.counts.mismatched
            ),
            (0, 0, 1)
        );
        assert!(
            automatic.differences[0]
                .what
                .starts_with("stale in automatic calculation")
        );
        // In automatic calculation too where Excel's own formulas wait.
        let book = DnaBook { sheets: vec![held()], manual: false, saved: false };
        let waiting = StateRef { excel_waits: true, ..at_state(1) };
        let waits = compare_state(&BookReading { sheets: vec![excel.clone()] }, None, &book, None, &BTreeSet::new(), waiting);
        assert_eq!((waits.counts.matched, waits.counts.held, waits.counts.mismatched), (1, 1, 0));
        // A held value that is not Excel's is a mismatch in manual mode too.
        let other = reading(
            "S",
            &[("B1", "n:4008000000000000")],
            &[("B1", "=A1*2")],
            &[],
        );
        let wrong = compare(&other, held(), true);
        assert_eq!(
            (
                wrong.counts.matched,
                wrong.counts.held,
                wrong.counts.mismatched
            ),
            (0, 0, 1)
        );
    }

    #[test]
    fn a_spill_is_judged_by_its_range_and_its_values_and_constants_apart() {
        let excel = reading(
            "S",
            &[
                ("A1", "n:3ff0000000000000"),
                ("A2", "n:4000000000000000"),
                ("A3", "n:4008000000000000"),
                ("C1", "s:k"),
                ("C2", "s:only in Excel"),
            ],
            &[("A1", "=SEQUENCE(3)")],
            &[("A1", "A1:A3")],
        );
        let anchor = |spill: &str| DnaCell {
            spill: Some(spill.to_owned()),
            ..formula("n:3ff0000000000000", "=SEQUENCE(3)")
        };
        let right = dna_sheet(
            "S",
            vec![
                ("A1", anchor("A1:A3")),
                ("A2", spilled("n:4000000000000000", "A1")),
                ("A3", spilled("n:4008000000000000", "A1")),
                ("C1", constant("s:k")),
                ("C3", constant("s:only in DNA Calc")),
            ],
        );
        let judged = compare(&excel, right, false);
        assert_eq!(
            judged.counts,
            Counts {
                formulas: 1,
                matched: 1,
                constants: 3,
                constants_differing: 2,
                spilled: 2,
                texts: 1,
                sheet_lists: 1,
                ..Counts::default()
            }
        );
        let own = |text: &str| text.to_owned();
        assert_eq!(
            whats(&judged),
            [
                (
                    own("C2"),
                    "constant",
                    "differs",
                    own("a value only in Excel")
                ),
                (
                    own("C3"),
                    "constant",
                    "differs",
                    own("a value only in DNA Calc")
                ),
            ]
        );

        // A wrong value in a spilled cell fails the anchor.
        let wrong_value = dna_sheet(
            "S",
            vec![
                ("A1", anchor("A1:A3")),
                ("A2", spilled("n:4000000000000000", "A1")),
                ("A3", spilled("n:4010000000000000", "A1")),
                ("C1", constant("s:k")),
                ("C2", constant("s:only in Excel")),
            ],
        );
        let judged = compare(&excel, wrong_value, false);
        assert_eq!((judged.counts.matched, judged.counts.mismatched), (0, 1));
        assert_eq!(
            (judged.counts.spilled, judged.counts.spilled_differing),
            (2, 1)
        );
        assert_eq!(
            whats(&judged),
            [
                (
                    own("A3"),
                    "spilled",
                    "differs",
                    own("value (spilled from A1)")
                ),
                (own("A1"), "formula", "mismatched", own("a spilled value")),
            ]
        );

        // Another spill range fails the anchor; the cells beyond are judged with it.
        let longer = dna_sheet(
            "S",
            vec![
                ("A1", anchor("A1:A4")),
                ("A2", spilled("n:4000000000000000", "A1")),
                ("A3", spilled("n:4008000000000000", "A1")),
                ("A4", spilled("n:4010000000000000", "A1")),
                ("C1", constant("s:k")),
                ("C2", constant("s:only in Excel")),
            ],
        );
        let judged = compare(&excel, longer, false);
        assert_eq!((judged.counts.matched, judged.counts.mismatched), (0, 1));
        assert_eq!(
            (judged.counts.spilled, judged.counts.spilled_differing),
            (3, 1)
        );
        assert_eq!(judged.counts.constants_differing, 0);
        assert_eq!(judged.differences[1].what, "spill range");
        assert_eq!(judged.differences[1].excel_spill.as_deref(), Some("A1:A3"));
        assert_eq!(judged.differences[1].dna_spill.as_deref(), Some("A1:A4"));

        // No spill at all in DNA Calc: the anchor's range differs and the cells are missing.
        let none = dna_sheet(
            "S",
            vec![
                ("A1", formula("n:3ff0000000000000", "=SEQUENCE(3)")),
                ("C1", constant("s:k")),
                ("C2", constant("s:only in Excel")),
            ],
        );
        let judged = compare(&excel, none, false);
        assert_eq!((judged.counts.matched, judged.counts.mismatched), (0, 1));
        assert_eq!(
            (judged.counts.spilled, judged.counts.spilled_differing),
            (2, 2)
        );
    }

    #[test]
    fn a_change_only_sheet_is_compared_by_type_and_change() {
        let book = |value: &str, clock: &str| BookReading {
            sheets: vec![reading(
                "Rand",
                &[("A1", value), ("A2", clock), ("B1", "n:3ff0000000000000")],
                &[("A1", "=RAND()"), ("A2", "=NOW()")],
                &[],
            )],
        };
        let dna = |value: &str, clock: &str| DnaBook {
            sheets: vec![dna_sheet(
                "Rand",
                vec![
                    ("A1", formula(value, "=RAND()")),
                    ("A2", formula(clock, "=NOW()")),
                    ("B1", constant("n:3ff0000000000000")),
                ],
            )],
            manual: false,
            saved: false,
        };
        let change_only = BTreeSet::from(["Rand".to_owned()]);
        let judge = |excel: [&BookReading; 2], dna: [&DnaBook; 2], sheets: &BTreeSet<String>| {
            compare_state(
                excel[1],
                Some(excel[0]),
                dna[1],
                Some(dna[0]),
                sheets,
                at_state(1),
            )
        };
        let (e0, e1) = (
            book("n:3fe0000000000000", "n:40e6a00000000000"),
            book("n:3fd0000000000000", "n:40e6a00000000001"),
        );
        let (d0, d1) = (
            dna("n:3fe1111111111111", "n:40e6b00000000000"),
            dna("n:3fd2222222222222", "n:40e6b00000000001"),
        );
        // Both recalculated: other values, the same types, both changed.
        let both = judge([&e0, &e1], [&d0, &d1], &change_only);
        assert_eq!(
            (
                both.counts.formulas,
                both.counts.matched,
                both.counts.constants_differing
            ),
            (2, 2, 0)
        );
        // The same readings on a sheet that is not change-only differ in value.
        let strict = judge([&e0, &e1], [&d0, &d1], &BTreeSet::new());
        assert_eq!((strict.counts.matched, strict.counts.mismatched), (0, 2));
        // Excel recalculated and DNA Calc did not.
        let kept = judge([&e0, &e1], [&d0, &d0], &change_only);
        assert_eq!((kept.counts.matched, kept.counts.mismatched), (0, 2));
        assert_eq!(
            kept.differences[0].what,
            "change since the previous state (Excel: changed, DNA Calc: unchanged)"
        );
        assert_eq!(
            (
                kept.differences[0].excel_changed,
                kept.differences[0].dna_changed
            ),
            (Some(true), Some(false))
        );
        // DNA Calc recalculated and Excel did not.
        let extra = judge([&e0, &e0], [&d0, &d1], &change_only);
        assert_eq!((extra.counts.matched, extra.counts.mismatched), (0, 2));
        // Another type is a mismatch whatever changed.
        let typed = dna("s:half", "n:40e6b00000000001");
        let other = judge([&e0, &e1], [&d0, &typed], &change_only);
        assert_eq!((other.counts.matched, other.counts.mismatched), (1, 1));
        assert_eq!(other.differences[0].what, "type");
        // State 0 has no state before it: the type alone.
        let first = compare_state(&e0, None, &d0, None, &change_only, at_state(0));
        assert_eq!((first.counts.matched, first.counts.mismatched), (2, 0));
    }

    #[test]
    fn sheets_on_one_side_and_refused_states_are_counted() {
        let excel = BookReading {
            sheets: vec![
                reading("A", &[("A1", "n:3ff0000000000000")], &[("A1", "=1")], &[]),
                reading("B", &[("A1", "n:4000000000000000")], &[("A1", "=2")], &[]),
            ],
        };
        let dna = DnaBook {
            sheets: vec![
                dna_sheet("A", vec![("A1", formula("n:3ff0000000000000", "=1"))]),
                dna_sheet("C", vec![("A1", formula("n:4008000000000000", "=3"))]),
            ],
            manual: false,
            saved: false,
        };
        let judged = compare_state(&excel, None, &dna, None, &BTreeSet::new(), at_state(2));
        assert_eq!(
            (
                judged.counts.formulas,
                judged.counts.matched,
                judged.counts.mismatched
            ),
            (3, 1, 2)
        );
        assert_eq!(
            (
                judged.counts.sheet_lists,
                judged.counts.sheet_lists_differing
            ),
            (1, 1)
        );
        assert_eq!(judged.differences[0].group, "sheets");
        assert_eq!(judged.differences[1].what, "a formula only in Excel");
        assert_eq!(judged.differences[2].what, "a formula only in DNA Calc");

        let refused = refuse_state(&excel, "step 2 (data-table): no", at_state(2));
        assert_eq!(
            refused.counts,
            Counts {
                formulas: 2,
                refused: 2,
                ..Counts::default()
            }
        );
        assert_eq!(
            refused.differences[1].what,
            "step refused: step 2 (data-table): no"
        );
        assert_eq!(refused.differences[1].verdict, "refused");
        assert_eq!(pass_rate(&refused.counts), "0.00%");
        assert_eq!(pass_rate(&Counts::default()), "n/a");
        let nearly = Counts {
            formulas: 100_000,
            matched: 99_999,
            mismatched: 1,
            ..Counts::default()
        };
        assert_eq!(pass_rate(&nearly), "99.99%");
    }

    #[test]
    fn the_clock_moves_only_where_the_step_recalculates_anyway() {
        let set = Step::Set {
            cell: parse_cell_ref("S!A1").unwrap(),
            entry: Entry::Clear,
        };
        let range = Step::CalculateRange {
            range: parse_range_ref("S!A1").unwrap(),
        };
        let to_automatic = Step::CalcMode { manual: false };
        let to_manual = Step::CalcMode { manual: true };
        let put = Step::Iteration { on: true };
        // (step, manual, formulas pending, commits nothing) -> moved
        assert!(moves_clock(&set, false, false, false));
        assert!(!moves_clock(&set, true, true, false));
        assert!(moves_clock(&Step::Calculate, true, false, false));
        assert!(moves_clock(&Step::CalculateFull, false, false, false));
        assert!(moves_clock(&range, true, false, false));
        assert!(!moves_clock(&range, false, false, false));
        assert!(moves_clock(&to_automatic, true, true, false));
        assert!(!moves_clock(&to_automatic, true, false, false));
        assert!(!moves_clock(&to_automatic, false, false, false));
        assert!(!moves_clock(&to_manual, false, false, false));
        assert!(moves_clock(&put, false, false, false));
        assert!(!moves_clock(&put, false, false, true));
        assert!(!moves_clock(&put, true, false, false));
    }

    /// The capture machine's locale: en-ZA with `.` and `,`.
    const LOCALE: [&str; 3] = ["en-ZA", ".", ","];

    fn setup() -> Setup {
        let locale = locale_profile(LOCALE[0], LOCALE[1], LOCALE[2]);
        assert!(locale.is_some());
        Setup {
            locale,
            clock: DEFAULT_CLOCK,
            file: BOOK_NAME.to_owned(),
            saved: false,
        }
    }

    /// What Excel would read of the state DNA Calc shows: the reading a case is built from in
    /// these tests, so that the route is exercised end to end without Excel.
    fn reading_of(book: &DnaBook) -> BookReading {
        BookReading {
            sheets: book
                .sheets
                .iter()
                .map(|sheet| SheetReading {
                    name: sheet.name.clone(),
                    cells: sheet
                        .cells
                        .iter()
                        .filter_map(|(at, cell)| Some((*at, cell.value.clone()?)))
                        .collect(),
                    formulas: sheet
                        .cells
                        .iter()
                        .filter(|(_, cell)| cell.holds_formula)
                        .filter_map(|(at, cell)| Some((*at, cell.formula.clone()?)))
                        .collect(),
                    spills: sheet
                        .cells
                        .iter()
                        .filter_map(|(at, cell)| Some((*at, cell.spill.clone()?)))
                        .collect(),
                })
                .collect(),
        }
    }

    /// `excel.json` of these states, delta-encoded as the README says.
    fn excel_json(ops: &[Value], books: &[BookReading]) -> Value {
        let named = |part: &BTreeMap<At, String>| -> Value {
            Value::Object(
                part.iter()
                    .map(|(at, text)| (cell_name(*at), text.clone().into()))
                    .collect(),
            )
        };
        let mut states = Vec::new();
        for (index, book) in books.iter().enumerate() {
            let before = index.checked_sub(1).map(|before| &books[before]);
            let sheets: Vec<Value> = book
                .sheets
                .iter()
                .map(
                    |sheet| match before.and_then(|before| before.sheet(&sheet.name)) {
                        None => json!({"name": sheet.name, "cells": named(&sheet.cells),
                        "formulas": named(&sheet.formulas), "spills": named(&sheet.spills)}),
                        Some(old) => {
                            let delta = |new: &BTreeMap<At, String>, old: &BTreeMap<At, String>| {
                                let changed: BTreeMap<At, String> = new
                                    .iter()
                                    .filter(|(at, text)| old.get(at) != Some(text))
                                    .map(|(at, text)| (*at, text.clone()))
                                    .collect();
                                let gone: Vec<String> = old
                                    .keys()
                                    .filter(|at| !new.contains_key(at))
                                    .map(|at| cell_name(*at))
                                    .collect();
                                (named(&changed), gone)
                            };
                            let (cells, cells_gone) = delta(&sheet.cells, &old.cells);
                            let (formulas, formulas_gone) = delta(&sheet.formulas, &old.formulas);
                            let (spills, spills_gone) = delta(&sheet.spills, &old.spills);
                            json!({"name": sheet.name, "cells": cells, "cells_gone": cells_gone,
                            "formulas": formulas, "formulas_gone": formulas_gone,
                            "spills": spills, "spills_gone": spills_gone})
                        }
                    },
                )
                .collect();
            let [cells, formulas, spills] = book.counts();
            states.push(json!({"step": index, "op": ops[index], "sheets": sheets,
                "counts": {"cells": cells, "formulas": formulas, "spills": spills},
                "digest": sha256_hex(book.digest_lines().as_bytes())}));
        }
        let environment = json!({"user_culture": LOCALE[0], "decimal_separator": LOCALE[1],
            "thousands_separator": LOCALE[2]});
        json!({"format": EXCEL_FORMAT, "case": "made", "environment": environment, "states": states})
    }

    const MADE_STEPS: &str = r##"[
        ["set", "Sheet1!A1", 2.5],
        ["set", "Sheet1!A2", 4],
        ["formula", "Sheet1!B1", "=A1*2"],
        ["formula", "Sheet1!C1", "=SUM(A1:A2)+Fee"],
        ["name", "Fee", "=Sheet1!$A$2"],
        ["formula", "Sheet1!D1", "=SEQUENCE(3,2,A2)"],
        ["insert-rows", "Sheet1", 1, 1],
        ["type", "Sheet1!A2", "1e3"],
        ["calc-mode", "manual"],
        ["set", "Sheet1!A2", 7],
        ["calculate"],
        ["calc-mode", "automatic"],
        ["add-sheet", "New", 1],
        ["formula", "New!A1", "=Sheet1!B2+1"],
        ["rename-sheet", "New", "Newer"],
        ["set", "Sheet1!A3", {"e": "#N/A"}],
        ["clear", "Sheet1!A3"],
        ["copy", "Sheet1!B2", "Sheet1!B5:B6"],
        ["delete-sheet", "Newer"],
        ["rename-name", "Fee", "Tax"],
        ["delete-name", "Tax"]
    ]"##;

    /// A case of a blank workbook with the script above, its Excel reading made from DNA Calc's
    /// own states.
    fn made_case() -> (Vec<u8>, Vec<u8>, Vec<BookReading>, Vec<Value>) {
        let scenario = scenario_text(MADE_STEPS).replace("\"t\"", "\"made\"");
        let script = parse_scenario(&scenario).unwrap();
        let book = calc_host::blank_package();
        let replayed = replay(&script, &book, &setup(), &|_| false).unwrap();
        let books: Vec<BookReading> = replayed
            .iter()
            .enumerate()
            .map(|(state, replayed)| match replayed {
                Replayed::Read { book, trouble, .. } => {
                    assert_eq!(trouble, &None, "state {state}");
                    reading_of(book)
                }
                Replayed::Refused(why) => panic!("state {state} was refused: {why}"),
            })
            .collect();
        let mut ops = vec![json!(["open"])];
        ops.extend(script.steps.iter().map(|step| step.echo.clone()));
        (scenario.into_bytes(), book, books, ops)
    }

    #[test]
    fn a_script_is_carried_out_through_the_session_and_read_after_every_step() {
        let (_, _, books, _) = made_case();
        let cell = |state: usize, sheet: &str, at: &str| {
            books[state]
                .sheet(sheet)
                .unwrap_or_else(|| panic!("state {state} holds no sheet {sheet}"))
                .cells
                .get(&parse_cell(at).unwrap())
                .cloned()
        };
        let number = |value: f64| Some(format!("n:{:016x}", value.to_bits()));
        assert_eq!(books.len(), 22);
        assert_eq!(books[0].sheets.len(), 1);
        assert!(books[0].sheets[0].cells.is_empty());
        // set, formula.
        assert_eq!(cell(3, "Sheet1", "B1"), number(5.0));
        // =SUM(A1:A2)+Fee before Fee exists is #NAME? (a name that is no function: a bare RATE is the
        // function itself); defining the name gives 2.5+4+4.
        assert_eq!(cell(4, "Sheet1", "C1"), Some("e:2029".to_owned()));
        assert_eq!(cell(5, "Sheet1", "C1"), number(10.5));
        // The spill of =SEQUENCE(3,2,A2): its range, and a value it fills.
        assert_eq!(books[6].sheets[0].spills[&(1, 4)], "D1:E3");
        assert_eq!(cell(6, "Sheet1", "E3"), number(9.0));
        assert_eq!(books[6].sheets[0].formulas.len(), 3);
        // A row inserted above: everything moved down, the references with it.
        assert_eq!(books[7].sheets[0].formulas[&(2, 2)], "=A2*2");
        assert_eq!(books[7].sheets[0].spills[&(2, 4)], "D2:E4");
        // A typed 1e3 is the number 1000.
        assert_eq!(cell(8, "Sheet1", "A2"), number(1000.0));
        assert_eq!(cell(8, "Sheet1", "B2"), number(2000.0));
        // Manual: the set changes the input, the formula keeps its value until Calculate.
        assert_eq!(cell(10, "Sheet1", "A2"), number(7.0));
        assert_eq!(cell(10, "Sheet1", "B2"), number(2000.0));
        assert_eq!(cell(11, "Sheet1", "B2"), number(14.0));
        // A sheet added at the first place, then renamed; a formula on it reads the other sheet.
        assert_eq!(
            books[13]
                .sheets
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["New", "Sheet1"]
        );
        assert_eq!(cell(14, "New", "A1"), number(15.0));
        assert_eq!(cell(15, "Newer", "A1"), number(15.0));
        // An error constant, cleared again.
        assert_eq!(cell(16, "Sheet1", "A3"), Some("e:2042".to_owned()));
        assert_eq!(cell(17, "Sheet1", "A3"), None);
        // The copy relocates the formula.
        assert_eq!(books[18].sheets[1].formulas[&(5, 2)], "=A5*2");
        assert_eq!(books[18].sheets[1].formulas[&(6, 2)], "=A6*2");
        assert_eq!(books[19].sheets.len(), 1);
        // The renamed name is still read; deleted, it is #NAME? again.
        assert_eq!(books[20].sheets[0].formulas[&(2, 3)], "=SUM(A2:A3)+Tax");
        assert_eq!(cell(20, "Sheet1", "C2"), cell(19, "Sheet1", "C2"));
        assert_eq!(cell(21, "Sheet1", "C2"), Some("e:2029".to_owned()));
    }

    #[test]
    fn a_sheet_moves_to_its_position_and_an_iteration_put_changes_one_setting() {
        let mut drive = Drive::default();
        let mut session =
            open_book(&calc_host::blank_package(), &setup(), &[], &mut drive).unwrap();
        let run = |session: &mut HostSession, op: &str, args: &[Value]| {
            let step = read_step(op, args).unwrap();
            apply(session, &step, &mut Drive::default())
        };
        let names = |session: &HostSession| -> Vec<String> {
            let sheets = session.host().sheets().iter();
            sheets
                .map(|sheet| sheet.name().text().to_string_lossy())
                .collect()
        };
        run(&mut session, "add-sheet", &[json!("X"), Value::Null]).unwrap();
        run(&mut session, "add-sheet", &[json!("Y"), Value::Null]).unwrap();
        assert_eq!(names(&session), ["Sheet1", "X", "Y"]);
        // The position is the sheet's place after the move.
        run(&mut session, "move-sheet", &[json!("Sheet1"), json!(3)]).unwrap();
        assert_eq!(names(&session), ["X", "Y", "Sheet1"]);
        run(&mut session, "move-sheet", &[json!("Y"), json!(1)]).unwrap();
        assert_eq!(names(&session), ["Y", "X", "Sheet1"]);
        run(&mut session, "move-sheet", &[json!("Y"), json!(2)]).unwrap();
        assert_eq!(names(&session), ["X", "Y", "Sheet1"]);
        // A new sheet's position is its place afterwards too.
        run(&mut session, "add-sheet", &[json!("Z"), json!(2)]).unwrap();
        assert_eq!(names(&session), ["X", "Z", "Y", "Sheet1"]);

        // Each iteration property is one put that changes that one member of the settings.
        let iteration = |session: &HostSession| {
            let held = session.host().model().definitions().iteration();
            (held.enabled(), held.max_iterations(), held.max_change())
        };
        assert_eq!(iteration(&session), (false, 100, 0.001));
        run(&mut session, "iteration", &[json!(true)]).unwrap();
        assert_eq!(iteration(&session), (true, 100, 0.001));
        run(&mut session, "max-iterations", &[json!(7)]).unwrap();
        assert_eq!(iteration(&session), (true, 7, 0.001));
        run(&mut session, "max-change", &[json!(0.5)]).unwrap();
        assert_eq!(iteration(&session), (true, 7, 0.5));
        run(&mut session, "iteration", &[json!(false)]).unwrap();
        assert_eq!(iteration(&session), (false, 7, 0.5));
        // A put of the value the property has is dispatched and accepted.
        run(&mut session, "iteration", &[json!(false)]).unwrap();
        assert_eq!(iteration(&session), (false, 7, 0.5));
        // Excel's limits, with Excel's messages.
        for refused in [json!(0), json!(32_768)] {
            let why = run(&mut session, "max-iterations", &[refused]).unwrap_err();
            assert_eq!(
                why,
                "Unable to set the MaxIterations property of the Application class"
            );
        }
        let why = run(&mut session, "max-change", &[json!(-1)]).unwrap_err();
        assert_eq!(
            why,
            "Unable to set the MaxChange property of the Application class"
        );
        assert_eq!(iteration(&session), (false, 7, 0.5));
        // What DNA Calc or the harness cannot carry out is a refusal with its reason.
        let table = [json!("X!A1:B2"), Value::Null, Value::Null];
        assert!(
            run(&mut session, "data-table", &table)
                .unwrap_err()
                .contains("Input cell reference is not valid")
        );
        let nowhere = run(&mut session, "set", &[json!("Nowhere!A1"), json!(1)]);
        assert!(nowhere.unwrap_err().contains("no sheet"));
    }

    #[test]
    fn a_case_made_from_its_own_states_matches_and_one_changed_value_is_found() {
        let (scenario, book, books, ops) = made_case();
        let excel = excel_json(&ops, &books).to_string();
        let case = judge_case("made", &scenario, &book, excel.as_bytes(), false).unwrap();
        let counts = case.counts();
        assert_eq!(case.states.len(), 22);
        assert!(counts.formulas > 40, "{counts:?}");
        assert_eq!(counts.matched, counts.formulas, "{:?}", case.differences);
        assert_eq!((counts.mismatched, counts.refused), (0, 0));
        assert_eq!(
            (
                counts.constants_differing,
                counts.spilled_differing,
                counts.texts_differing
            ),
            (0, 0, 0)
        );
        assert_eq!(counts.texts, counts.formulas);
        assert_eq!(counts.sheet_lists_differing, 0);
        assert!(case.differences.is_empty());
        // State 10 is the manual-mode set: what reads the changed input is held, not calculated.
        assert!(
            case.states[10].counts.held > 0,
            "{:?}",
            case.states[10].counts
        );
        assert_eq!(counts.held, case.states[10].counts.held);
        assert_eq!(case.states[10].dna_manual, Some(true));
        assert_eq!(case.states[11].dna_manual, Some(true));
        assert_eq!(case.states[12].dna_manual, Some(false));
        assert_eq!(case.states[0].kind, "open");
        assert_eq!(case.states[7].kind, "structure");
        assert_eq!(pass_rate(&counts), "100.00%");
        assert_eq!(
            (case.locale.clone(), case.locale_note.clone()),
            (Some(LOCALE.map(str::to_owned)), None)
        );

        // A reading that records no locale is replayed without one, and the case's line says so.
        let mut bare = excel_json(&ops, &books);
        bare["environment"] = json!({"user_culture": "en-ZA"});
        let unlocalised =
            judge_case("made", &scenario, &book, bare.to_string().as_bytes(), false).unwrap();
        assert_eq!(
            (
                unlocalised.locale.clone(),
                unlocalised.locale_note.as_deref()
            ),
            (None, Some(NO_LOCALE))
        );
        assert_eq!(unlocalised.counts(), counts);
        let run = RunResult {
            cases: vec![unlocalised],
            ..RunResult::default()
        };
        assert!(
            report(&run)
                .lines()
                .next()
                .unwrap()
                .ends_with(", no locale recorded")
        );
        assert_eq!(summary_json(&run)["cases"]["made"]["locale"], Value::Null);
        assert_eq!(
            summary_json(&run)["cases"]["made"]["locale_note"],
            NO_LOCALE
        );

        // Excel shows another value in one formula cell of state 3.
        let mut changed = books.clone();
        changed[3].sheets[0]
            .cells
            .insert((1, 2), "n:4014000000000001".to_owned());
        let excel = excel_json(&ops, &changed).to_string();
        let case = judge_case("made", &scenario, &book, excel.as_bytes(), false).unwrap();
        assert_eq!(case.counts().mismatched, 1);
        let difference = &case.differences[0];
        assert_eq!(
            (
                difference.state,
                difference.cell.as_str(),
                difference.what.as_str()
            ),
            (3, "B1", "value")
        );
        assert_eq!(difference.op, "formula");
        assert_eq!(difference.kind, "edit-formula");
        assert_eq!(difference.dna_value.as_deref(), Some("n:4014000000000000"));
        assert_eq!(
            (difference.excel_changed, difference.dna_changed),
            (Some(true), Some(true))
        );
        assert!(difference.dna_recalculated);

        // The summary and the case record are the same for the same run, with sorted keys.
        let run = RunResult {
            cases: vec![case.clone()],
            awaiting: vec!["later".into()],
            unjudged: Vec::new(),
        };
        let summary = summary_json(&run);
        assert_eq!(summary, summary_json(&run));
        assert_eq!(summary["total"]["counts"]["mismatched"], 1);
        // Why the formula cells fail, by reason, per case and in all.
        assert_eq!(summary["cases"]["made"]["failures"], json!({"value": 1}));
        assert_eq!(summary["total"]["failures"], json!({"value": 1}));
        assert_eq!(summary["cases"]["made"]["states"], 22);
        assert_eq!(summary["kinds"]["open"]["states"], 1);
        assert_eq!(summary["awaiting_excel_reading"], json!(["later"]));
        let text = serde_json::to_string(&summary).unwrap();
        assert!(text.find("\"awaiting_excel_reading\"") < text.find("\"cases\""));
        assert!(text.find("\"cases\"") < text.find("\"format\""));
        assert_eq!(case_json(&case)["differences"][0]["cell"], "B1");
        let printed = report(&run);
        assert!(
            printed.starts_with("made: states 22, formula cells "),
            "{printed}"
        );
        assert!(
            printed.contains("later: awaiting Excel reading (not judged)"),
            "{printed}"
        );
        assert!(printed.contains("\n  open: states 1, "), "{printed}");
        assert!(
            printed.contains("\ntotal: cases 1, states 22, "),
            "{printed}"
        );
    }

    #[test]
    fn a_step_dna_calc_refuses_refuses_every_formula_cell_from_there() {
        let steps = r#"[
            ["formula", "Sheet1!A1", "=1+1"],
            ["data-table", "Sheet1!C1:D3", null, null],
            ["formula", "Sheet1!A2", "=A1+1"]
        ]"#;
        let scenario = scenario_text(steps);
        let book = calc_host::blank_package();
        let two = "n:4000000000000000";
        let first = reading("Sheet1", &[("A1", two)], &[("A1", "=1+1")], &[]);
        let later = reading(
            "Sheet1",
            &[("A1", two), ("A2", "n:4008000000000000")],
            &[("A1", "=1+1"), ("A2", "=A1+1")],
            &[],
        );
        let books: Vec<BookReading> = [
            reading("Sheet1", &[], &[], &[]),
            first.clone(),
            first,
            later,
        ]
        .into_iter()
        .map(|sheet| BookReading {
            sheets: vec![sheet],
        })
        .collect();
        let ops = [
            json!(["open"]),
            json!(["formula"]),
            json!(["data-table"]),
            json!(["formula"]),
        ];
        let excel = excel_json(&ops, &books).to_string();
        let case = judge_case("t", scenario.as_bytes(), &book, excel.as_bytes(), false).unwrap();
        let per_state: Vec<(u64, u64, u64)> = case
            .states
            .iter()
            .map(|state| {
                (
                    state.counts.formulas,
                    state.counts.matched,
                    state.counts.refused,
                )
            })
            .collect();
        assert_eq!(per_state, [(0, 0, 0), (1, 1, 0), (1, 0, 1), (2, 0, 2)]);
        assert_eq!(case.states[1].step_refused, None);
        let reason = case.states[2].step_refused.as_deref().unwrap();
        assert!(
            reason.starts_with("step 2 (data-table): Input cell reference is not valid."),
            "{reason}"
        );
        assert_eq!(case.states[3].step_refused.as_deref(), Some(reason));
        assert_eq!(case.states[2].kind, "data-table");
        assert_eq!(case.differences.len(), 3);
        let run = RunResult {
            cases: vec![case.clone()],
            ..RunResult::default()
        };
        let refused = format!("step refused: {reason}");
        assert_eq!(
            summary_json(&run)["cases"]["t"]["failures"],
            object([(refused.as_str(), json!(3))])
        );
        assert!(
            case.differences
                .iter()
                .all(|d| d.verdict == "refused" && d.what.starts_with("step refused: "))
        );

        // Excel refused the step too: both workbooks are as they were, and the case goes on.
        let mut both: Value = serde_json::from_str(&excel).unwrap();
        both["states"][2]["error"] = "Input cell reference is not valid.".into();
        let case =
            judge_case("t", scenario.as_bytes(), &book, both.to_string().as_bytes(), false).unwrap();
        let counts = case.counts();
        assert_eq!((counts.formulas, counts.matched, counts.refused), (4, 4, 0));
        assert!(case.states[2].refused_as_excel.is_some());
        assert_eq!(case.states[2].step_refused, None);

        // A reading of another script or another workbook is not judged.
        let mut other: Value = serde_json::from_str(&excel).unwrap();
        other["scenario_sha256"] = "00".into();
        let refused = judge_case(
            "t",
            scenario.as_bytes(),
            &book,
            other.to_string().as_bytes(),
            false,
        );
        assert!(
            refused
                .unwrap_err()
                .message
                .contains("another scenario.json")
        );
        other["scenario_sha256"] = sha256_hex(scenario.replace('\n', "\r\n").as_bytes()).into();
        other["book_sha256"] = "00".into();
        let refused = judge_case(
            "t",
            scenario.as_bytes(),
            &book,
            other.to_string().as_bytes(),
            false,
        );
        assert!(refused.unwrap_err().message.contains("another book.xlsx"));
        let short = excel_json(&ops[..3], &books[..3]).to_string();
        let refused = judge_case("t", scenario.as_bytes(), &book, short.as_bytes(), false);
        assert!(refused.unwrap_err().message.contains("holds 3 states"));
        let refused = judge_case("elsewhere", scenario.as_bytes(), &book, excel.as_bytes(), false);
        assert!(refused.unwrap_err().message.contains("its folder is"));
    }

    /// A workbook Excel saved, opened as a case's is: every formula is calculated, none is left
    /// with the file's cache.
    #[test]
    fn a_saved_workbook_is_calculated_on_open() {
        let book = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_gf0/cut-base.xlsx");
        let mut drive = Drive::default();
        let session = open_book(book, &setup(), &[], &mut drive).unwrap();
        assert_eq!(drive.trouble, None);
        let read = read_dna(session.host(), &drive.published).unwrap();
        assert!(!read.manual);
        let formulas: Vec<&DnaCell> = read
            .sheets
            .iter()
            .flat_map(|sheet| sheet.cells.values())
            .filter(|cell| cell.holds_formula)
            .collect();
        assert!(!formulas.is_empty());
        for cell in formulas {
            assert_eq!(cell.standing, Standing::Calculated, "{cell:?}");
            assert!(cell.recalculated && cell.formula.is_some(), "{cell:?}");
        }
    }

    #[test]
    fn arguments_are_read() {
        let args =
            |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_owned).collect() };
        assert_eq!(
            parse_args(&args("--case a --case b --root r --out o")),
            Ok(Request {
                cases: vec!["a".into(), "b".into()],
                root: Some("r".into()),
                out: Some("o".into()),
                record: false,
                build: None,
                saved: false,
            })
        );
        assert_eq!(
            parse_args(&args("--record")).map(|request| request.record),
            Ok(true)
        );
        assert!(parse_args(&args("--record --case a")).is_err());
        assert!(parse_args(&args("--record --build 20625")).is_err());
        assert_eq!(parse_args(&args("--build 20625")).map(|request| request.build), Ok(Some(20625)));
        assert!(parse_args(&args("--case")).is_err());
        assert!(parse_args(&args("--fast")).is_err());
        assert_eq!(run_code(&args("--fast")), EXIT_USAGE);
    }

    /// What `now` holds that is worse than the committed record, case by case: a recorded case
    /// no longer judged, a case the record lacks, another workbook or script than the recorded
    /// one, another number of formula cells, fewer matched formula cells, more differing
    /// constants. More matched cells are no trouble: `--record` writes the better numbers down.
    fn worse(recorded: &Value, now: &Value) -> Vec<String> {
        let cases = |summary: &Value| summary["cases"].as_object().cloned().unwrap_or_default();
        let number = |case: &Value, key: &str| case["counts"][key].as_u64().unwrap_or(0);
        let (before, after) = (cases(recorded), cases(now));
        let mut trouble = Vec::new();
        for (name, was) in &before {
            let Some(is) = after.get(name) else {
                trouble.push(format!("{name}: recorded, and not judged now"));
                continue;
            };
            for hash in ["scenario_sha256", "book_sha256"] {
                if was[hash] != is[hash] {
                    trouble.push(format!("{name}: {hash} is not the recorded one"));
                }
            }
            let (cells_was, cells_is) = (number(was, "formula_cells"), number(is, "formula_cells"));
            if cells_was != cells_is {
                trouble.push(format!(
                    "{name}: {cells_is} formula cells, recorded {cells_was}"
                ));
            }
            let (matched_was, matched_is) = (number(was, "matched"), number(is, "matched"));
            if matched_is < matched_was {
                trouble.push(format!(
                    "{name}: {matched_is} matched, recorded {matched_was}"
                ));
            }
            let key = "constants_differing";
            if number(is, key) > number(was, key) {
                let (was, is) = (number(was, key), number(is, key));
                trouble.push(format!("{name}: {is} constants differ, recorded {was}"));
            }
        }
        for name in after.keys().filter(|name| !before.contains_key(*name)) {
            trouble.push(format!("{name}: judged now, and not in the record"));
        }
        trouble
    }

    #[test]
    fn only_a_worse_summary_is_trouble() {
        let summary = |cells: u64, matched: u64, constants: u64, hash: &str| {
            serde_json::json!({"cases": {"a": {"scenario_sha256": hash, "book_sha256": "b",
                "counts": {"formula_cells": cells, "matched": matched, "constants_differing": constants}}}})
        };
        let recorded = summary(10, 7, 0, "s");
        assert!(worse(&recorded, &recorded).is_empty());
        assert!(worse(&recorded, &summary(10, 9, 0, "s")).is_empty());
        assert_eq!(
            worse(&recorded, &summary(10, 6, 0, "s")),
            ["a: 6 matched, recorded 7"]
        );
        assert_eq!(
            worse(&recorded, &summary(11, 7, 0, "s")),
            ["a: 11 formula cells, recorded 10"]
        );
        assert_eq!(
            worse(&recorded, &summary(10, 7, 2, "s")),
            ["a: 2 constants differ, recorded 0"]
        );
        assert_eq!(
            worse(&recorded, &summary(10, 7, 0, "t")),
            ["a: scenario_sha256 is not the recorded one"]
        );
        let none = serde_json::json!({"cases": {}});
        assert_eq!(worse(&recorded, &none), ["a: recorded, and not judged now"]);
        assert_eq!(
            worse(&none, &recorded),
            ["a: judged now, and not in the record"]
        );
    }

    /// What `cells` of the first sheet show after the open and after each step of a blank
    /// workbook's replay with the add-ins `xll` (a JSON array of ids).
    fn replayed_values(xll: &str, steps: &str, cells: &[&str]) -> Vec<Vec<Option<String>>> {
        let scenario =
            scenario_text(steps).replace("\"steps\"", &format!("\"xll\": {xll}, \"steps\""));
        let script = parse_scenario(&scenario).unwrap();
        replay(&script, &calc_host::blank_package(), &setup(), &|_| false)
            .unwrap()
            .iter()
            .enumerate()
            .map(|(state, replayed)| match replayed {
                Replayed::Read { book, trouble, .. } => {
                    assert_eq!(trouble, &None, "state {state}");
                    cells
                        .iter()
                        .map(|at| {
                            book.sheets[0]
                                .cells
                                .get(&parse_cell(at).unwrap())
                                .and_then(|cell| cell.value.clone())
                        })
                        .collect()
                }
                Replayed::Refused(why) => panic!("state {state} was refused: {why}"),
            })
            .collect()
    }

    fn number(value: f64) -> Option<String> {
        Some(format!("n:{:016x}", value.to_bits()))
    }

    #[test]
    fn asynchronous_add_in_calls_return_before_a_state_is_read() {
        let steps = r##"[
            ["set", "Sheet1!A1", 3],
            ["formula", "Sheet1!B1", "=AsyncUI(A1,300)+1"],
            ["formula", "Sheet1!C1", "=AsyncUI(AsyncUI(A1,200)+B1,100)"],
            ["formula", "Sheet1!D1", "=XBefore(A1)*2+XAfter(1)"],
            ["wait-async"],
            ["calc-mode", "manual"],
            ["set", "Sheet1!A1", 5],
            ["calculate"],
            ["set", "Sheet1!A1", {"e": "#N/A"}],
            ["calculate"]
        ]"##;
        let values = replayed_values(r#"["ww8-async"]"#, steps, &["B1", "C1", "D1"]);
        assert_eq!(values.len(), 11);
        assert_eq!(values[2], [number(4.0), None, None]);
        // The inner call answers, then the outer one is made with its answer and B1's.
        assert_eq!(values[3], [number(4.0), number(7.0), None]);
        assert_eq!(values[4], [number(4.0), number(7.0), number(7.0)]);
        assert_eq!(values[5], values[4]);
        // Manual: the values stand until Calculate, whose calls return before the state is read.
        assert_eq!(values[7], values[4]);
        assert_eq!(values[8], [number(6.0), number(11.0), number(11.0)]);
        // An error argument is #VALUE! without a call (Excel, case async-xll state 21).
        assert_eq!(values[9], values[8]);
        let value_error = Some("e:2015".to_owned());
        assert_eq!(
            values[10],
            [value_error.clone(), value_error.clone(), value_error]
        );
    }

    #[test]
    fn the_rtd_stand_in_connects_updates_after_the_throttle_interval_and_ends_with_its_last_reader()
    {
        let steps = r##"[
            ["formula", "Sheet1!A1", "=X5.RtdValue()"],
            ["formula", "Sheet1!B1", "=A1*2"],
            ["wait", 3000],
            ["formula", "Sheet1!A2", "=X5.RtdValue()+1"],
            ["clear", "Sheet1!A1"],
            ["clear", "Sheet1!A2"],
            ["formula", "Sheet1!A1", "=X5.RtdValue()"],
            ["wait", 1000],
            ["wait", 2000]
        ]"##;
        let values = replayed_values(r#"["x5"]"#, steps, &["A1", "B1", "A2"]);
        assert_eq!(values.len(), 10);
        // ConnectData's value, then the server's update once a wait reaches it.
        assert_eq!(values[1], [number(1.0), None, None]);
        assert_eq!(values[2], [number(1.0), number(2.0), None]);
        assert_eq!(values[3], [number(42.0), number(84.0), None]);
        // A second reader joins the connected topic.
        assert_eq!(values[4], [number(42.0), number(84.0), number(43.0)]);
        assert_eq!(values[5], [None, number(0.0), number(43.0)]);
        assert_eq!(values[6], [None, number(0.0), None]);
        // The topic ended with its last reader: a new formula connects anew.
        assert_eq!(values[7], [number(1.0), number(2.0), None]);
        assert_eq!(values[8], values[7]);
        assert_eq!(values[9], [number(42.0), number(84.0), None]);
    }

    #[test]
    fn a_case_that_names_an_add_in_without_a_stand_in_is_refused_from_the_open() {
        let scenario = scenario_text(r#"[["wait-async"]]"#)
            .replace("\"steps\"", "\"xll\": [\"other\"], \"steps\"");
        let script = parse_scenario(&scenario).unwrap();
        let replayed = replay(&script, &calc_host::blank_package(), &setup(), &|_| false).unwrap();
        assert_eq!(replayed.len(), 2);
        for state in &replayed {
            assert!(
                matches!(state, Replayed::Refused(why) if why.contains("no stand-in for the add-in \"other\"")),
                "{state:?}"
            );
        }
        // Without add-ins the waits are steps that change nothing.
        let plain = replayed_values(
            "[]",
            r#"[["set", "Sheet1!A1", 2], ["wait-async"], ["wait", 50]]"#,
            &["A1"],
        );
        assert_eq!(plain[1..], [[number(2.0)], [number(2.0)], [number(2.0)]]);
    }

    /// Native-only: reads the statement links and Excel observations from disk.
    #[test]
    fn statement_cases_have_sources_and_complete_excel_readings() {
        let root = default_root();
        for name in case_names(&root).unwrap() {
            if !matches!(
                name.split_once('-'),
                Some(("cw" | "ms" | "gc" | "lo" | "gist" | "creator" | "other", _))
            ) {
                continue;
            }
            let read = |file: &str| -> Value {
                let bytes = fs::read(root.join(&name).join(file))
                    .unwrap_or_else(|why| panic!("{name}/{file}: {why}"));
                serde_json::from_slice(&bytes).unwrap()
            };
            let spec = read("scenario.json");
            let source = &spec["source"];
            for key in ["author", "section", "statement", "url"] {
                assert!(
                    source[key].as_str().is_some_and(|s| !s.trim().is_empty()),
                    "{name} lacks source.{key}"
                );
            }
            assert!(
                source["url"].as_str().unwrap().starts_with("https://"),
                "{name}"
            );
            let excel = read("excel.json");
            let states = excel["states"].as_array().unwrap();
            assert_eq!(
                states.len(),
                spec["steps"].as_array().unwrap().len() + 1,
                "{name}"
            );
            for state in states {
                assert!(state["error"].is_null(), "{name}: {state}");
            }
        }
    }

    /// Native-only: reads the committed engine cases from the file system.
    #[test]
    fn a_case_is_held_against_the_answer_of_the_build_that_is_asked_for() {
        let root = std::env::temp_dir().join(format!("dnacalc-scenario-build-{}", std::process::id()));
        let case = root.join("spill-own-source");
        fs::create_dir_all(&case).unwrap();
        for file in ["scenario.json", "book.xlsx", "excel.json"] {
            let from = default_root().join("spill-own-source").join(file);
            if from.is_file() {
                fs::copy(from, case.join(file)).unwrap();
            }
        }
        // An answer that can't be read shows which file was taken.
        fs::write(case.join("excel-20625.json"), "{}").unwrap();
        let unjudged = |build| run_cases(&root, &[], build, false).unwrap().unjudged.len();
        assert_eq!((unjudged(None), unjudged(Some(20800)), unjudged(Some(20625))), (0, 0, 1));
        fs::remove_dir_all(&root).unwrap();
    }

    /// A workbook saved under manual calculation keeps its values as it opens. What is calculated then goes on from
    /// them, and finds the spills of the file in place.
    #[test]
    fn a_workbook_that_keeps_its_saved_values_goes_on_from_them() {
        let cases = [
            "ms-dotorder-weighted",
            "ms-dotorder-held",
            "ms-dotorder-newcol",
            "ms-dotorder-whole",
            "ms-rankties-nonempty",
            "ms-rankties-check",
            "ms-sortkeys-childkey",
        ];
        let run = run_cases(&default_root(), &cases.map(String::from), None, true).unwrap();
        assert!(run.unjudged.is_empty());
        for case in &run.cases {
            assert!(case.differences.is_empty(), "{}: {:#?}", case.name, case.differences.first());
        }
    }

    #[test]
    fn committed_cases_are_no_worse_than_the_recorded_summary() {
        let root = default_root();
        let run = run_cases(&root, &[], None, false).unwrap();
        let Ok(recorded) = fs::read(root.join("summary.json")) else {
            return;
        };
        let recorded: Value = serde_json::from_slice(&recorded).expect("summary.json is JSON");
        let trouble = worse(&recorded, &summary_json(&run));
        assert!(
            trouble.is_empty(),
            "the engine cases are worse than crates/calc-host/tests/fixtures/engine/summary.json records \
             (`cargo xtask scenario --out <dir>` shows every difference; `cargo xtask scenario --record` \
             records new numbers when the change is meant): {trouble:#?}"
        );
    }
}
