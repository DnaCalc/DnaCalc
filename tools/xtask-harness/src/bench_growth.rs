//! `cargo xtask bench --growth`: the growth ladders of docs/plan/EXCEL_PERFORMANCE.md (bead
//! dc-f4ueu). For each shape and each rung (by default 1,000, 10,000, 100,000 and 1,000,000
//! rows, or 1,000, 4,000 and 16,000 for share, prefix, exact and table) it writes our own workbook, then times DNA Calc on it `--runs` times (default 5; more
//! for the small rungs, see `runs_at`), each
//! run in a new perf-profile xtask process (`bench --one-growth`), through the same product calls
//! as `cargo xtask bench`: [`HostState::open`], the first recalculation, [`calculate_full`], and a
//! one-cell edit by [`dispatch`] at the cell with the most dependents, with its recalculation,
//! and the save of the edited workbook ([`calc_host::save`], default policy, and the write of the
//! file). What was saved is then opened again (not timed): every checked cell must hold its
//! closed form with the edited input, first as the package's cached value and then as the value
//! the reopened workbook calculates. The report gives the saved file's size beside its time.
//!
//! Every shape's formulas have a value stated in closed form (the chain's row `r` is `v + r - 1`,
//! and so on, [`Shape::expected`]). After the first recalculation, the full recalculation and the
//! edit, every formula cell (and every spilled cell) is projected and must hold the value the
//! engine calculated, equal to its closed form; a run where any does not fails, and is no time.
//! The packages carry the closed-form values as their cached values, as a workbook Excel saved
//! would, so Excel opens them showing the right answers; a file cache never passes the check.
//!
//! Each phase is timed in wall seconds and in the processor time of the whole process (every
//! thread: `CLOCK_PROCESS_CPUTIME_ID` on Linux, `GetProcessTimes` on Windows). The report gives
//! per shape and rung the median and the lowest and highest of the runs, and per shape the growth
//! of each phase's median processor time from rung to rung. On
//! Linux each run also records, per phase, its user and kernel seconds, page faults and context
//! switches (`getrusage`).
//!
//! For a work comparison use `--counts` twice, with separate `--out` directories, and compare
//! `counts.tsv`. This takes one sample on the same three smaller rungs for every shape. Explicit
//! `--rungs` always wins. The perf child alone enables growth-counts. Each recalculation includes
//! the request or dispatch in start, then evaluates and publishes. A separate current phase asks
//! for every checked cell's freshness certificate. The value checks are independent of this
//! (the what-if route can calculate a correct answer without granting a certificate).
//!
//! The clock (dc-9p0o6). Two complete runs of one build must give the same medians. Measured on
//! the Linux host (a 16-processor virtual machine, koderbot, 2026-12-18), three things kept them
//! apart, and the bench now answers each:
//! - The host's speed comes and goes. In 300 back-to-back runs of one phase, the processor time
//!   stays near its usual value, then rises about 20% for 10 to 30 seconds at a time, with no
//!   change in page faults, kernel time or context switches: the virtual processor itself ran
//!   slower. When a rung's runs came one after another, a slow spell could cover all of them.
//!   The runs now go round by round: each round runs every shape and rung once, so a rung's runs
//!   are minutes apart and a slow spell reaches only some of them, which the median then sets aside.
//! - Eight threads fault in memory together. At 1,000,000 formulas a recalculation takes about
//!   a million page faults; on eight threads they cost 5 to 10 kernel seconds, varying from run to
//!   run, against 2.5 to 3 on one. The growth bench runs on one thread unless `--threads` says
//!   otherwise; its processor time is then the work itself.
//! - A phase of 10,000 formulas lasts milliseconds, so a single run of it varies by tens of
//!   percent. Rungs up to 10,000 formulas get four times `--runs` runs, and up to 100,000 twice
//!   as many (`runs_at`).
//!
//! Every run is kept: the median is of all of a rung's runs, and none is dropped.
//!
//! The shapes, each with an input `v` (1, edited to 2 except for the two share cases):
//!
//! | shape | formulas | value | edit |
//! |---|---|---|---|
//! | chain | `A2..A{n+1}`: `=A{r-1}+1` | `v + r - 1` | `A1` |
//! | fan | `B1..B{n}`: `=$A$1+ROW()` | `v + r` | `A1` |
//! | literal, fixed | B = A times row number or 2 | A is the row number except A1 = v | A1 |
//! | share, share-helper | fixed with C = B divided by the sum of B, inline or in D1 | B / (n(n+1)+2(v-1)) | A1 |
//! | prefix, window | C sums B (the row number except B1 = v) through this row, from row 1 or the last 12 rows | see Shape::expected | B1 |
//! | table | D1 = A1*B1 with A1 = 1, D2 down substitutes C (row number) for A1 | row times v | B1 |
//! | exact | lookup with 2*ROW() and FALSE | same as lookup | B1 |
//! | lookup-table | `C1..C{n}`: `=IFERROR(VLOOKUP("Key "&2*ROW(),$A$1:$B${n},2,FALSE),0)` over `A r = "Key r"`, `B r = r` (`B2 = v`) | `2r` (`v` at row 1), and 0 where `2r > n`: half the keys are in the table | `B2` |
//! | lookup | `C1..C{n}`: `=VLOOKUP(2*ROW()+1,$A$1:$B${n},2,TRUE)` over `A r = 2r`, `B r = r` (`B1 = v`) | `r` (`v` at row 1) | `B1` |
//! | sumifs | `A1..A{n}`: `=SUMIFS($E$1:$E$100,$D$1:$D$100,MOD(ROW(),10))` over `D r = r mod 10`, `E r = 1` (`E1 = v`) | `10`, or `9 + v` where `r mod 10 = 1` | `E1` |
//! | column | `A1..A{n}`: `=ROW()+SUM($D:$D)` over `D r = r` for `r` 1 to 10 (`D1 = v`) | `r + 54 + v` | `D1` |
//! | spill | `B1`: `=SEQUENCE(n,1,$A$1)` spilling `B1:B{n}`; `C1..C{n}`: `=B{r}*2` | `B r = v + r - 1`, `C r = 2(v + r - 1)` | `A1` |
//! | volatile | `B1..B{n}`: `=$A$1+ROW()+0*RAND()` | `v + r` | `A1` |
//! | distinct | `C1..C{n}`: `=B{r}*3+$A$1-ROW()` over `B r = r` (`A1 = v`), each cell's own text, none shared | `2r + v` | `A1` |
//! | sheets | `Sheet2!A{k}`: `=Sheet1!A{k}+1`, `Sheet1!A{k+1}`: `=Sheet2!A{k}+1`, `k` 1 to `n/2` | `Sheet2!A k = v + 2k - 1`, `Sheet1!A r = v + 2(r - 1)` | `Sheet1!A1` |
//!
//! With `--save <dir>`, the rungs named by `--save-rungs` (default 1,000 and 10,000) are also
//! written there with, beside each, `<name>.expected.tsv` (sheet, cell, closed-form value of every
//! checked cell) and `<name>.edited.tsv` (the same with the edit's input), for checking Excel's
//! values, and what Excel saves after the edit, on Windows.

use super::{EXIT_FAILED, EXIT_USAGE};
use calc_host::value::{CalcValue, CellKey, SheetId};
use calc_host::{
    CalcMode, CellEdit, CellInput, FiniteNumber, HostCommand, HostOptions, HostProgress, HostState,
    MemorySource, OpenPolicy, PackageRead, ProjectedValue, ProjectionRequest, SavePolicy,
    Unobserved, WorkBudget, calculate_full, dispatch, project, step,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const USAGE: &str = "usage: cargo xtask bench --growth [--counts] [--shapes <a,b,..>] [--rungs <n,n,..>] [--runs <n>] [--threads <n>] [--out <dir>] [--save <dir>] [--save-rungs <n,..>] [--timeout <s>]";

/// The prefix of the line a `bench --one-growth` process prints its run on.
const LINE: &str = "dnacalc-growth/1 ";
const DEFAULT_RUNGS: [u32; 4] = [1_000, 10_000, 100_000, 1_000_000];
const DEFAULT_SAVE_RUNGS: [u32; 2] = [1_000, 10_000];
/// The input's value in the package, and the value the edit sets.
const INPUT: f64 = 1.0;
const EDITED: f64 = 2.0;
/// The time one run may take before it is stopped and the shape's larger rungs are skipped.
const DEFAULT_TIMEOUT_S: u64 = 900;
/// The phases timed, in order.
const PHASES: [&str; 5] = ["open", "first", "full", "edit", "save"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Chain,
    Fan,
    Lookup,
    Sumifs,
    Column,
    Spill,
    Volatile,
    Sheets,
    Distinct,
    Share,
    ShareHelper,
    Prefix,
    Window,
    Literal,
    Fixed,
    Table,
    Exact,
    LookupTable,
}

pub(super) const SHAPES: [Shape; 18] = [
    Shape::Chain,
    Shape::Fan,
    Shape::Lookup,
    Shape::Sumifs,
    Shape::Column,
    Shape::Spill,
    Shape::Volatile,
    Shape::Sheets,
    Shape::Distinct,
    Shape::Share,
    Shape::ShareHelper,
    Shape::Prefix,
    Shape::Window,
    Shape::Literal,
    Shape::Fixed,
    Shape::Table,
    Shape::Exact,
    Shape::LookupTable,
];

/// What a generated cell holds.
#[derive(Debug, PartialEq)]
pub(super) enum Content {
    Number(f64),
    /// A text, which needs no escape in XML.
    Text(String),
    /// A formula (without its `=`), with its closed-form value as the cached value.
    Formula(String, f64),
    /// A dynamic array's anchor spilling `rows` rows down, with its own cached value.
    Spill(String, u32, f64),
    /// A non-anchor cell of a spill or data table (its cached value).
    Member(f64),
    /// The first cell of a what-if data table: the attributes of its formula, and its own cached value.
    Table(String, f64),
    /// A formula without a saved value.
    Uncalculated(String),
    /// A dynamic array without a saved value: how far it spills shows when it is calculated.
    Dynamic(String),
}

/// A generated worksheet: its name, and its cells in row-major order (1-based row and column).
pub(super) struct Sheet {
    pub(super) name: String,
    pub(super) cells: Vec<(u32, u32, Content)>,
    pub(super) table: Option<Table>,
}

/// A table (ListObject) from A1: its name, the headers that row 1 holds, and its last row.
pub(super) struct Table {
    pub(super) name: &'static str,
    pub(super) headers: &'static [&'static str],
    pub(super) last: u32,
}

/// A generated workbook: its sheets, and the input cell (sheet index, row, column) the edit sets.
pub(super) struct Generated {
    pub(super) sheets: Vec<Sheet>,
    pub(super) edit: (usize, u32, u32),
    /// Calculation iterates over circles.
    pub(super) iterate: bool,
    /// The `vbaProject.bin` whose document modules are `ThisWorkbook`, `Sheet1`, `Sheet2` and so on.
    pub(super) macros: Option<Vec<u8>>,
}

impl Shape {
    pub(super) fn name(self) -> &'static str {
        match self {
            Shape::Chain => "chain",
            Shape::Fan => "fan",
            Shape::Lookup => "lookup",
            Shape::Sumifs => "sumifs",
            Shape::Column => "column",
            Shape::Spill => "spill",
            Shape::Volatile => "volatile",
            Shape::Sheets => "sheets",
            Shape::Distinct => "distinct",
            Shape::Share => "share",
            Shape::ShareHelper => "share-helper",
            Shape::Prefix => "prefix",
            Shape::Window => "window",
            Shape::Literal => "literal",
            Shape::Fixed => "fixed",
            Shape::Table => "table",
            Shape::Exact => "exact",
            Shape::LookupTable => "lookup-table",
        }
    }

    fn parse(text: &str) -> Option<Shape> {
        SHAPES.into_iter().find(|shape| shape.name() == text)
    }

    /// Keep both share denominators powers of two. With A2..An equal to the row
    /// number, the ordinary triangular sum gives fractions that can round differently
    /// in an extended-precision division and a binary64 division. Adjust only A1,
    /// then double the total with the edit. All quotients are now exact at every rung.
    fn inputs(self, n: u32) -> (f64, f64) {
        if matches!(self, Shape::Share | Shape::ShareHelper) {
            let n = u64::from(n);
            let sum = n * (n + 1) / 2;
            let total = sum.next_power_of_two();
            ((total - sum + 1) as f64, (2 * total - sum + 1) as f64)
        } else {
            (INPUT, EDITED)
        }
    }

    /// The closed-form value of the checked cell at `sheet` (index), `row` and `column` of the
    /// shape's workbook of `n` formulas when the input holds `v`; `None` for a cell that is not
    /// checked.
    pub(super) fn expected(
        self,
        n: u32,
        sheet: usize,
        row: u32,
        column: u32,
        v: f64,
    ) -> Option<f64> {
        let r = f64::from(row);
        let checked =
            |rows: std::ops::RangeInclusive<u32>, at: u32| rows.contains(&row) && column == at;
        match self {
            Shape::Chain => checked(2..=n + 1, 1).then_some(v + r - 1.0),
            Shape::Fan | Shape::Volatile => checked(1..=n, 2).then_some(v + r),
            Shape::Literal | Shape::Fixed => checked(1..=n, 2).then(|| {
                let input = if row == 1 { v } else { r };
                input * if self == Shape::Fixed { 2.0 } else { r }
            }),
            Shape::Share | Shape::ShareHelper => {
                let b = 2.0 * if row == 1 { v } else { r };
                let rows = f64::from(n);
                let sum = rows * (rows + 1.0) + 2.0 * (v - 1.0);
                if checked(1..=n, 2) {
                    Some(b)
                } else if self == Shape::ShareHelper && checked(1..=1, 4) {
                    Some(sum)
                } else {
                    checked(1..=n, 3).then_some(b / sum)
                }
            }
            Shape::Prefix | Shape::Window => checked(1..=n, 3).then(|| {
                if self == Shape::Window && row > 12 {
                    6.0 * (2.0 * r - 11.0)
                } else {
                    r * (r + 1.0) / 2.0 + v - 1.0
                }
            }),
            Shape::Table => checked(1..=n + 1, 4).then_some(r * v),
            Shape::Lookup | Shape::Exact => {
                checked(1..=n, 3).then_some(if row == 1 { v } else { r })
            }
            Shape::LookupTable => checked(1..=n, 3).then_some(match 2 * u64::from(row) {
                2 => v,
                key if key <= u64::from(n) => key as f64,
                _ => 0.0,
            }),
            Shape::Sumifs => {
                checked(1..=n, 1).then_some(if row % 10 == 1 { 9.0 + v } else { 10.0 })
            }
            Shape::Column => checked(1..=n, 1).then_some(r + 54.0 + v),
            Shape::Spill => {
                if checked(1..=n, 2) {
                    Some(v + r - 1.0)
                } else {
                    checked(1..=n, 3).then_some(2.0 * (v + r - 1.0))
                }
            }
            Shape::Distinct => checked(1..=n, 3).then_some(2.0 * r + v),
            Shape::Sheets => match sheet {
                0 => checked(2..=n / 2 + 1, 1).then_some(v + 2.0 * (r - 1.0)),
                _ => checked(1..=n / 2, 1).then_some(v + 2.0 * r - 1.0),
            },
        }
    }

    /// The shape's workbook of `n` formulas (`n` at least 2 and at most 1,048,575).
    pub(super) fn generate(self, n: u32) -> Generated {
        let (initial, _) = self.inputs(n);
        let mut cells = Vec::new();
        let value = |sheet: usize, row: u32, column: u32| {
            self.expected(n, sheet, row, column, initial)
                .expect("a generated formula is a checked cell")
        };
        let formula = |text: String, sheet: usize, row: u32, column: u32| {
            Content::Formula(text, value(sheet, row, column))
        };
        let mut edit = (0, 1, 1);
        let mut sheets = Vec::new();
        match self {
            Shape::Chain => {
                cells.push((1, 1, Content::Number(INPUT)));
                for row in 2..=n + 1 {
                    cells.push((row, 1, formula(format!("A{}+1", row - 1), 0, row, 1)));
                }
            }
            Shape::Fan | Shape::Volatile => {
                let text = if self == Shape::Fan {
                    "$A$1+ROW()"
                } else {
                    "$A$1+ROW()+0*RAND()"
                };
                for row in 1..=n {
                    if row == 1 {
                        cells.push((1, 1, Content::Number(INPUT)));
                    }
                    cells.push((row, 2, formula(text.to_owned(), 0, row, 2)));
                }
            }
            Shape::Prefix | Shape::Window => {
                // Numeric inputs isolate the range walks. A formula in every B cell
                // also builds a triangular graph of producers for the growing prefix.
                for row in 1..=n {
                    let input = if row == 1 { initial } else { f64::from(row) };
                    cells.push((row, 2, Content::Number(input)));
                    let text = if self == Shape::Prefix {
                        format!("SUM(B$1:B{row})")
                    } else {
                        format!("SUM(B{}:B{row})", row.saturating_sub(11).max(1))
                    };
                    cells.push((row, 3, formula(text, 0, row, 3)));
                }
                edit = (0, 1, 2);
            }
            Shape::Literal | Shape::Fixed | Shape::Share | Shape::ShareHelper => {
                for row in 1..=n {
                    let input = if row == 1 { initial } else { f64::from(row) };
                    cells.push((row, 1, Content::Number(input)));
                    let factor = if self == Shape::Literal { row } else { 2 };
                    cells.push((row, 2, formula(format!("A{row}*{factor}"), 0, row, 2)));
                    let text = match self {
                        Shape::Share => format!("B{row}/SUM(B$1:B${n})"),
                        Shape::ShareHelper => format!("B{row}/$D$1"),
                        _ => continue,
                    };
                    cells.push((row, 3, formula(text, 0, row, 3)));
                    if self == Shape::ShareHelper && row == 1 {
                        cells.push((1, 4, formula(format!("SUM(B$1:B${n})"), 0, 1, 4)));
                    }
                }
            }
            Shape::Table => {
                cells.push((1, 1, Content::Number(1.0)));
                cells.push((1, 2, Content::Number(INPUT)));
                cells.push((1, 4, formula("A1*B1".into(), 0, 1, 4)));
                for row in 2..=n + 1 {
                    cells.push((row, 3, Content::Number(f64::from(row))));
                    let answer = value(0, row, 4);
                    let content = if row == 2 {
                        Content::Table(format!(r#"ref="{}:D{}" r1="A1""#, a1(row, 4), n + 1), answer)
                    } else {
                        Content::Member(answer)
                    };
                    cells.push((row, 4, content));
                }
                edit = (0, 1, 2);
            }
            Shape::Lookup | Shape::Exact => {
                for row in 1..=n {
                    let looked = if row == 1 { INPUT } else { f64::from(row) };
                    cells.push((row, 1, Content::Number(2.0 * f64::from(row))));
                    cells.push((row, 2, Content::Number(looked)));
                    let text = if self == Shape::Exact {
                        format!("VLOOKUP(2*ROW(),$A$1:$B${n},2,FALSE)")
                    } else {
                        format!("VLOOKUP(2*ROW()+1,$A$1:$B${n},2,TRUE)")
                    };
                    cells.push((row, 3, formula(text, 0, row, 3)));
                }
                edit = (0, 1, 2);
            }
            Shape::LookupTable => {
                for row in 1..=n {
                    let looked = if row == 2 { INPUT } else { f64::from(row) };
                    cells.push((row, 1, Content::Text(format!("Key {row}"))));
                    cells.push((row, 2, Content::Number(looked)));
                    let text =
                        format!("IFERROR(VLOOKUP(\"Key \"&amp;2*ROW(),$A$1:$B${n},2,FALSE),0)");
                    cells.push((row, 3, formula(text, 0, row, 3)));
                }
                edit = (0, 2, 2);
            }
            Shape::Sumifs => {
                for row in 1..=n.max(100) {
                    if row <= n {
                        let text = "SUMIFS($E$1:$E$100,$D$1:$D$100,MOD(ROW(),10))".to_owned();
                        cells.push((row, 1, formula(text, 0, row, 1)));
                    }
                    if row <= 100 {
                        cells.push((row, 4, Content::Number(f64::from(row % 10))));
                        let one = if row == 1 { INPUT } else { 1.0 };
                        cells.push((row, 5, Content::Number(one)));
                    }
                }
                edit = (0, 1, 5);
            }
            Shape::Column => {
                for row in 1..=n.max(10) {
                    if row <= n {
                        cells.push((row, 1, formula("ROW()+SUM($D:$D)".to_owned(), 0, row, 1)));
                    }
                    if row <= 10 {
                        let held = if row == 1 { INPUT } else { f64::from(row) };
                        cells.push((row, 4, Content::Number(held)));
                    }
                }
                edit = (0, 1, 4);
            }
            Shape::Spill => {
                for row in 1..=n {
                    if row == 1 {
                        cells.push((1, 1, Content::Number(INPUT)));
                        let text = format!("_xlfn.SEQUENCE({n},1,$A$1)");
                        cells.push((1, 2, Content::Spill(text, n, value(0, 1, 2))));
                    } else {
                        cells.push((row, 2, Content::Member(value(0, row, 2))));
                    }
                    cells.push((row, 3, formula(format!("B{row}*2"), 0, row, 3)));
                }
            }
            Shape::Distinct => {
                cells.push((1, 1, Content::Number(INPUT)));
                for row in 1..=n {
                    cells.push((row, 2, Content::Number(f64::from(row))));
                    let text = format!("B{row}*3+$A$1-ROW()");
                    cells.push((row, 3, formula(text, 0, row, 3)));
                }
            }
            Shape::Sheets => {
                let mut second = Vec::new();
                cells.push((1, 1, Content::Number(INPUT)));
                for k in 1..=n / 2 {
                    let text = format!("Sheet2!A{k}+1");
                    cells.push((k + 1, 1, formula(text, 0, k + 1, 1)));
                    second.push((k, 1, formula(format!("Sheet1!A{k}+1"), 1, k, 1)));
                }
                sheets.push(Sheet {
                    name: "Sheet1".to_owned(),
                    cells,
                    table: None,
                });
                sheets.push(Sheet {
                    name: "Sheet2".to_owned(),
                    cells: second,
                    table: None,
                });
                return Generated { sheets, edit, iterate: false, macros: None };
            }
        }
        sheets.push(Sheet {
            name: "Sheet1".to_owned(),
            cells,
            table: None,
        });
        Generated { sheets, edit, iterate: false, macros: None }
    }
}

/// A one-sheet workbook of `formulas` down column A of Sheet1, each with a cached 0.
#[cfg(test)]
pub(crate) fn formulas_package(formulas: &[&str]) -> Vec<u8> {
    let cells = (1u32..)
        .zip(formulas)
        .map(|(row, text)| (row, 1, Content::Formula(text.to_string(), 0.0)))
        .collect();
    Generated {
        sheets: vec![Sheet {
            name: "Sheet1".to_owned(),
            cells,
            table: None,
        }],
        edit: (0, 1, 1),
        iterate: false,
        macros: None,
    }
    .package()
}

impl Generated {
    /// The formula cells and spilled cells, with their sheet index: every cell the run checks.
    fn checked(&self) -> Vec<(usize, u32, u32)> {
        let mut out = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            for (row, column, content) in &sheet.cells {
                if !matches!(content, Content::Number(_) | Content::Text(_)) {
                    out.push((index, *row, *column));
                }
            }
        }
        out
    }

    /// How many cells hold a formula (a spill's anchor counts once, its spilled cells not).
    pub(super) fn formulas(&self) -> usize {
        self.sheets
            .iter()
            .flat_map(|sheet| &sheet.cells)
            .filter(|(_, _, content)| {
                matches!(
                    content,
                    Content::Formula(..)
                        | Content::Spill(..)
                        | Content::Table(..)
                        | Content::Uncalculated(_)
                        | Content::Dynamic(_)
                )
            })
            .count()
    }

    /// The package: a workbook as Excel writes a minimal one, each formula with its cached value.
    pub(super) fn package(&self) -> Vec<u8> {
        let spill = self
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.cells)
            .any(|(_, _, content)| matches!(content, Content::Spill(..) | Content::Dynamic(_)));
        let mut types = String::from(concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
        ));
        let _ = write!(
            types,
            r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.{}.main+xml"/>"#,
            if self.macros.is_some() { "ms-excel.sheet.macroEnabled" } else { "openxmlformats-officedocument.spreadsheetml.sheet" }
        );
        let mut relationships = String::from(concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        ));
        let mut workbook = String::from(concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        ));
        workbook.push_str(if self.macros.is_some() { r#"<workbookPr codeName="ThisWorkbook"/><sheets>"# } else { "<sheets>" });
        let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            let id = index + 1;
            let _ = write!(
                types,
                r#"<Override PartName="/xl/worksheets/sheet{id}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
            );
            let _ = write!(
                relationships,
                r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{id}.xml"/>"#,
                id + 1
            );
            let _ = write!(
                workbook,
                r#"<sheet name="{}" sheetId="{id}" r:id="rId{}"/>"#,
                sheet.name,
                id + 1
            );
            parts.push((
                format!("xl/worksheets/sheet{id}.xml"),
                worksheet(sheet, self.macros.is_some().then_some(id)).into_bytes(),
            ));
            if let Some(table) = &sheet.table {
                let _ = write!(
                    types,
                    r#"<Override PartName="/xl/tables/table{id}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"/>"#
                );
                parts.push((format!("xl/worksheets/_rels/sheet{id}.xml.rels"), TABLE_RELATIONSHIP.replace("{id}", &id.to_string()).into_bytes()));
                parts.push((format!("xl/tables/table{id}.xml"), table.part(id).into_bytes()));
            }
        }
        if spill {
            types.push_str(r#"<Override PartName="/xl/metadata.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml"/>"#);
            relationships.push_str(r#"<Relationship Id="rIdM" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata" Target="metadata.xml"/>"#);
            parts.push(("xl/metadata.xml".to_owned(), METADATA.as_bytes().to_vec()));
        }
        if let Some(project) = &self.macros {
            types.push_str(r#"<Override PartName="/xl/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/>"#);
            relationships.push_str(r#"<Relationship Id="rIdV" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/>"#);
            parts.push(("xl/vbaProject.bin".to_owned(), project.clone()));
        }
        types.push_str("</Types>");
        relationships.push_str("</Relationships>");
        workbook.push_str("</sheets>");
        workbook.push_str(if self.iterate {
            r#"<calcPr calcId="191029" iterate="1"/></workbook>"#
        } else {
            r#"<calcPr calcId="191029"/></workbook>"#
        });
        let mut all: Vec<(String, Vec<u8>)> = vec![
            ("[Content_Types].xml".to_owned(), types.into_bytes()),
            (
                "_rels/.rels".to_owned(),
                PACKAGE_RELATIONSHIPS.as_bytes().to_vec(),
            ),
            ("xl/workbook.xml".to_owned(), workbook.into_bytes()),
            (
                "xl/_rels/workbook.xml.rels".to_owned(),
                relationships.into_bytes(),
            ),
            ("xl/styles.xml".to_owned(), STYLES.as_bytes().to_vec()),
        ];
        all.extend(parts);
        let entries: Vec<(&str, &[u8])> = all
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        calc_doc::new_archive(&entries).expect("a generated workbook fits in a ZIP archive")
    }

    /// `<sheet>\t<cell>\t<value>` per checked cell, with the input at `v`.
    fn expected_tsv(&self, shape: Shape, n: u32, v: f64) -> String {
        let mut out = String::from("sheet\tcell\tvalue\n");
        for (sheet, row, column) in self.checked() {
            let value = shape.expected(n, sheet, row, column, v).unwrap_or(f64::NAN);
            let _ = writeln!(
                out,
                "{}\t{}\t{value}",
                self.sheets[sheet].name,
                a1(row, column)
            );
        }
        out
    }
}

const PACKAGE_RELATIONSHIPS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"</Relationships>"#
);

const STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<fonts count="1"><font><sz val="11"/><color auto="1"/><name val="Calibri"/><family val="2"/><scheme val="minor"/></font></fonts>"#,
    r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
    r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>"#,
    r#"</styleSheet>"#
);

/// The metadata part Excel writes for a workbook whose only cell metadata is one dynamic array
/// (calc-doc's `save/array_metadata.rs` writes the same); the anchor names it with `cm="1"`.
const METADATA: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:xda="http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray">"#,
    r#"<metadataTypes count="1"><metadataType name="XLDAPR" minSupportedVersion="120000" copy="1" pasteAll="1" pasteValues="1" merge="1" splitFirst="1" rowColShift="1" clearFormats="1" clearComments="1" assign="1" coerce="1" cellMeta="1"/></metadataTypes>"#,
    r#"<futureMetadata name="XLDAPR" count="1"><bk><extLst><ext uri="{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}"><xda:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext></extLst></bk></futureMetadata>"#,
    r#"<cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata></metadata>"#
);

/// The A1 name of a cell (1-based row and column).
pub(super) fn a1(row: u32, column: u32) -> String {
    let mut letters = Vec::new();
    let mut c = column;
    while c > 0 {
        let digit = (c - 1) % 26;
        letters.push(b'A' + digit as u8);
        c = (c - 1) / 26;
    }
    letters.reverse();
    format!("{}{row}", String::from_utf8(letters).unwrap_or_default())
}

fn worksheet(sheet: &Sheet, code: Option<usize>) -> String {
    let mut xml = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    ));
    if let Some(code) = code {
        let _ = write!(xml, r#"<sheetPr codeName="Sheet{code}"/>"#);
    }
    xml.push_str("<sheetData>");
    let mut open_row = None;
    for (row, column, content) in &sheet.cells {
        if open_row != Some(*row) {
            if open_row.is_some() {
                xml.push_str("</row>");
            }
            let _ = write!(xml, r#"<row r="{row}">"#);
            open_row = Some(*row);
        }
        let at = a1(*row, *column);
        let _ = match content {
            Content::Number(value) | Content::Member(value) => {
                write!(xml, r#"<c r="{at}"><v>{value}</v></c>"#)
            }
            Content::Text(text) => {
                write!(xml, r#"<c r="{at}" t="inlineStr"><is><t>{text}</t></is></c>"#)
            }
            Content::Formula(text, value) => {
                write!(xml, r#"<c r="{at}"><f>{text}</f><v>{value}</v></c>"#)
            }
            Content::Table(attributes, value) => write!(xml, r#"<c r="{at}"><f t="dataTable" {attributes}/><v>{value}</v></c>"#),
            Content::Spill(text, rows, value) => write!(
                xml,
                r#"<c r="{at}" cm="1"><f t="array" ref="{at}:{}">{text}</f><v>{value}</v></c>"#,
                a1(row + rows - 1, *column)
            ),
            Content::Uncalculated(text) => write!(xml, r#"<c r="{at}"><f>{text}</f></c>"#),
            Content::Dynamic(text) => write!(xml, r#"<c r="{at}" cm="1"><f t="array" ref="{at}">{text}</f></c>"#),
        };
    }
    if open_row.is_some() {
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData>");
    if sheet.table.is_some() {
        xml.push_str(r#"<tableParts count="1"><tablePart xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></tableParts>"#);
    }
    xml.push_str("</worksheet>");
    xml
}

const TABLE_RELATIONSHIP: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table{id}.xml"/></Relationships>"#,
);

impl Table {
    fn part(&self, id: usize) -> String {
        let (name, area) = (self.name, format!("A1:{}", a1(self.last, self.headers.len() as u32)));
        let mut xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="{id}" name="{name}" displayName="{name}" ref="{area}" totalsRowShown="0"><autoFilter ref="{area}"/><tableColumns count="{}">"#,
            self.headers.len()
        );
        for (at, header) in self.headers.iter().enumerate() {
            let _ = write!(xml, r#"<tableColumn id="{}" name="{header}"/>"#, at + 1);
        }
        xml.push_str("</tableColumns></table>");
        xml
    }
}

/// The processor time of this process (every thread, user and kernel), in seconds.
#[cfg(unix)]
fn process_cpu() -> f64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a valid timespec for the call to fill.
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut now) };
    now.tv_sec as f64 + now.tv_nsec as f64 / 1e9
}

#[cfg(windows)]
fn process_cpu() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo-handle of this process needs no closing; the four times are valid.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let ticks =
        |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) as f64;
    (ticks(kernel) + ticks(user)) / 1e7
}

/// This process's user seconds, kernel seconds, minor and major page faults, and voluntary and
/// involuntary context switches, from `getrusage`; zeros where there is none.
#[cfg(unix)]
fn usage() -> [f64; 6] {
    // SAFETY: an all-zero rusage is a valid value for the call to fill.
    let mut now: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `now` is a valid rusage for the call to fill.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut now) };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    [
        seconds(now.ru_utime),
        seconds(now.ru_stime),
        now.ru_minflt as f64,
        now.ru_majflt as f64,
        now.ru_nvcsw as f64,
        now.ru_nivcsw as f64,
    ]
}

#[cfg(windows)]
fn usage() -> [f64; 6] {
    [0.0; 6]
}

/// A phase's wall time and processor time, and its `usage` difference.
struct Clock {
    wall: Instant,
    cpu: f64,
    usage: [f64; 6],
}

impl Clock {
    fn start() -> Clock {
        Clock {
            usage: usage(),
            wall: Instant::now(),
            cpu: process_cpu(),
        }
    }

    fn stop(&self) -> (f64, f64, [f64; 6]) {
        let (wall, cpu) = (self.wall.elapsed().as_secs_f64(), process_cpu() - self.cpu);
        let now = usage();
        (wall, cpu, std::array::from_fn(|i| now[i] - self.usage[i]))
    }
}

/// Steps the host's pending recalculation until it publishes; how many cells it published.
fn publish(host: &mut HostState) -> Result<usize, String> {
    let mut progress = step(host, WorkBudget::UNLIMITED, &mut Unobserved);
    while let HostProgress::Calculating { .. } = progress {
        progress = step(host, WorkBudget::UNLIMITED, &mut Unobserved);
    }
    match progress {
        HostProgress::Published(delta) => Ok(delta.changes().len()),
        other => Err(format!("the recalculation did not publish: {other:?}")),
    }
}

/// How many of the checked cells do not hold the engine-calculated closed-form value with the
/// input at `v` (with `cached`, the package's cached value of it, as a reopened save holds before
/// it calculates), and the first of them.
fn wrong(
    host: &HostState,
    shape: Shape,
    n: u32,
    checked: &[(usize, u32, u32)],
    request: &ProjectionRequest,
    v: f64,
    cached: bool,
) -> Result<(usize, Option<String>), String> {
    let page = project(host, request).map_err(|e| format!("the projection was refused: {e}"))?;
    if page.cells().len() != checked.len() {
        return Err(format!(
            "projected {} of {} cells",
            page.cells().len(),
            checked.len()
        ));
    }
    let mut count = 0;
    let mut first = None;
    for ((sheet, row, column), cell) in checked.iter().zip(page.cells()) {
        let want = shape.expected(n, *sheet, *row, *column, v);
        let right = match (cell.value(), want) {
            (ProjectedValue::FileCached(file), Some(want)) if cached => {
                file.value().to_value() == CalcValue::number(want)
            }
            (ProjectedValue::Calculated { value, calculation }, Some(want)) if !cached => {
                *value == CalcValue::number(want)
                    && !calculation.held_by_circular_rule()
                    && !calculation.reads_external_links()
            }
            _ => false,
        };
        if !right {
            count += 1;
            first.get_or_insert_with(|| {
                format!(
                    "sheet {sheet} {} holds {:?}, not {want:?}",
                    a1(*row, *column),
                    cell.value()
                )
            });
        }
    }
    Ok((count, first))
}

/// The projection of every checked cell of `generated` in `host`.
fn projection(
    host: &HostState,
    generated: &Generated,
    checked: &[(usize, u32, u32)],
) -> Result<ProjectionRequest, String> {
    let ids: HashMap<String, SheetId> = host
        .sheets()
        .iter()
        .map(|sheet| (sheet.name().text().to_string_lossy(), sheet.id()))
        .collect();
    let cells = checked
        .iter()
        .map(|&(sheet, row, column)| key(&ids, generated, sheet, row, column))
        .collect::<Result<_, _>>()?;
    Ok(ProjectionRequest { cells })
}

fn key(
    ids: &HashMap<String, SheetId>,
    generated: &Generated,
    sheet: usize,
    row: u32,
    column: u32,
) -> Result<CellKey, String> {
    let name = generated.sheets[sheet].name.as_str();
    let id = ids
        .get(name)
        .ok_or_else(|| format!("the workbook holds no sheet {name}"))?;
    CellKey::new(*id, row, column).map_err(|e| format!("{name}!{}: {e:?}", a1(row, column)))
}

pub(super) fn open(bytes: Vec<u8>) -> Result<HostState, String> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    HostState::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..HostOptions::default()
        },
    )
    .map_err(|e| format!("HostState::open refused the package: {e}"))
}

const CALCS: [&str; 3] = ["first", "full", "edit"];
const PARTS: [&str; 4] = ["start", "evaluate", "publish", "current"];

/// Cumulative readings at host boundaries keep setup (including dispatch) in start.
/// With unlimited work the ordinary path takes one step. Accumulate any further steps
/// against the same phases, taking the counters before the next phase starts.
#[derive(Default)]
struct Phases {
    work: Value,
    times: Value,
}

impl Phases {
    fn begin(&self) -> Clock {
        #[cfg(feature = "growth-counts")]
        calc_engine::take_growth_work();
        Clock::start()
    }

    fn calculate(
        &mut self,
        host: &mut HostState,
        request: &ProjectionRequest,
        calc: &str,
        clock: &Clock,
    ) -> Result<(usize, (f64, f64, [f64; 6])), String> {
        #[cfg(not(feature = "growth-counts"))]
        {
            let _ = (request, calc);
            Ok((publish(host)?, clock.stop()))
        }
        #[cfg(feature = "growth-counts")]
        {
            let mut measures = [(0.0, 0.0, 0u64, 0u64); 4];
            let mut last = (0.0, 0.0);
            let mut phase = 0;
            let mut mark = |next: usize| {
                let (wall, cpu, usage) = clock.stop();
                let counts = calc_engine::take_growth_work();
                let m = &mut measures[phase];
                m.0 += wall - last.0;
                m.1 += cpu - last.1;
                m.2 += counts.visited;
                m.3 += counts.compiled;
                last = (wall, cpu);
                phase = next;
                (wall, cpu, usage)
            };
            let published = loop {
                match calc_host::step_measured(host, &mut |part| {
                    mark(match part {
                        calc_host::RecalcBoundary::Evaluate => 1,
                        calc_host::RecalcBoundary::Publish => 2,
                    });
                }) {
                    HostProgress::Published(delta) => break delta.changes().len(),
                    HostProgress::Calculating { .. } => {
                        mark(0);
                    }
                    other => return Err(format!("the recalculation did not publish: {other:?}")),
                }
            };
            let total = mark(3);
            let certified = host.certified_results(&request.cells);
            mark(0);
            for (name, (wall, cpu, visited, compiled)) in PARTS.into_iter().zip(measures) {
                self.work[calc][name] = json!({"visited":visited,"compiled":compiled});
                self.times[format!("{calc}_{name}_s")] = json!(wall);
                self.times[format!("{calc}_{name}_cpu_s")] = json!(cpu);
            }
            self.work[calc]["current"]["certified"] = json!(certified);
            Ok((published, total))
        }
    }
}

/// One DNA Calc run of the shape's rung-`n` workbook at `fixture`. After the edit the workbook is
/// saved (timed: [`calc_host::save`] with the default policy, and the write of the file beside
/// `fixture`), and what was written is opened again: every checked cell must hold its closed
/// form with the edited input as the package's cached value, and again once the reopened
/// workbook has calculated it.
fn run_one(fixture: &Path, shape: Shape, n: u32, threads: usize, edit_cycle: bool) -> Result<Value, String> {
    let (initial, edited) = shape.inputs(n);
    let generated = shape.generate(n);
    let checked = generated.checked();
    let bytes = fs::read(fixture).map_err(|e| format!("cannot read {}: {e}", fixture.display()))?;
    let clock = Clock::start();
    let mut host = open(bytes)?;
    let open_clock = clock.stop();
    host.set_threads(threads);
    let request = projection(&host, &generated, &checked)?;
    let check = |host: &HostState,
                 request: &ProjectionRequest,
                 v: f64,
                 cached: bool,
                 what: &str|
     -> Result<(), String> {
        match wrong(host, shape, n, &checked, request, v, cached)? {
            (0, _) => Ok(()),
            (count, first) => Err(format!(
                "after the {what}, {count} of the {} checked cells did not hold their closed form; first: {}",
                checked.len(),
                first.unwrap_or_default()
            )),
        }
    };

    let mut phases = Phases::default();
    // Cumulative process peaks. Sample outside the timers and before the first
    // projection so a large temporary array can be distinguished from validation.
    let before_first = super::peak_memory();
    let clock = phases.begin();
    let (first_published, first) = phases.calculate(&mut host, &request, "first", &clock)?;
    let after_first = super::peak_memory();
    check(&host, &request, initial, false, "first recalculation")?;

    let clock = phases.begin();
    calculate_full(&mut host);
    let (full_published, full) = phases.calculate(&mut host, &request, "full", &clock)?;
    check(&host, &request, initial, false, "full recalculation")?;

    let (sheet, row, column) = generated.edit;
    let ids: HashMap<String, SheetId> = host
        .sheets()
        .iter()
        .map(|sheet| (sheet.name().text().to_string_lossy(), sheet.id()))
        .collect();
    let at = key(&ids, &generated, sheet, row, column)?;
    let mut set = |value: f64, phase: &str| -> Result<_, String> {
        let base = host.revision();
        let clock = phases.begin();
        dispatch(
            &mut host,
            HostCommand {
                base,
                edits: vec![CellEdit::Set {
                    at,
                    input: CellInput::Number(FiniteNumber::new(value).ok_or("not finite")?),
                }],
            },
        )
        .map_err(|e| format!("the {phase} was refused: {e}"))?;
        let sent = edit_cycle.then(|| clock.wall.elapsed().as_secs_f64());
        let (published, elapsed) = phases.calculate(&mut host, &request, phase, &clock)?;
        check(&host, &request, value, false, phase)?;
        Ok((published, elapsed, sent))
    };
    let (edit_published, edit, sent) = set(edited, "edit")?;
    // Finish with the usual edited value for the save and reopen checks.
    let cycle = if edit_cycle {
        Some([set(initial, "restore")?, set(edited, "reedit")?])
    } else {
        None
    };

    let written = fixture.with_extension(format!("saved-{}.xlsx", std::process::id()));
    let clock = Clock::start();
    let mut saved = Vec::new();
    calc_host::save(&host, &SavePolicy::default(), &mut saved)
        .map_err(|e| format!("the save was refused: {e:?}"))?;
    fs::write(&written, &saved).map_err(|e| format!("cannot write {}: {e}", written.display()))?;
    let save = clock.stop();
    let saved_bytes = saved.len();
    drop((saved, host));
    let reopened =
        fs::read(&written).map_err(|e| format!("cannot read {}: {e}", written.display()));
    let _ = fs::remove_file(&written);
    let mut host = open(reopened?).map_err(|e| format!("reopening the save: {e}"))?;
    host.set_threads(threads);
    let request = projection(&host, &generated, &checked)?;
    check(&host, &request, edited, true, "save, as reopened")?;
    publish(&mut host)?;
    check(
        &host,
        &request,
        edited,
        false,
        "save, reopened and recalculated",
    )?;
    let open = open_clock;

    let mut result = json!({
        "shape": shape.name(),
        "rung": n,
        "formulas": generated.formulas(),
        "checked": checked.len(),
        "threads": threads,
        "open_s": open.0, "open_cpu_s": open.1,
        "first_s": first.0, "first_cpu_s": first.1, "first_published": first_published,
        "full_s": full.0, "full_cpu_s": full.1, "full_published": full_published,
        "edit_s": edit.0, "edit_cpu_s": edit.1, "edit_published": edit_published,
        "save_s": save.0, "save_cpu_s": save.1, "saved_bytes": saved_bytes,
        "edit_cell": format!("{}!{}", generated.sheets[sheet].name, a1(row, column)),
        "peak_rss": super::resident("VmHWM:"),
    });
    if let Some(cycle) = cycle {
        result["edit_dispatch_s"] = json!(sent);
        for (name, (published, elapsed, dispatched)) in ["restore", "reedit"].into_iter().zip(cycle) {
            result[format!("{name}_published")] = json!(published);
            result[format!("{name}_s")] = json!(elapsed.0);
            result[format!("{name}_dispatch_s")] = json!(dispatched);
        }
    }
    for (phase, clock) in PHASES.iter().zip([open, first, full, edit, save]) {
        let names = ["user_s", "sys_s", "minflt", "majflt", "nvcsw", "nivcsw"];
        for (name, value) in names.iter().zip(clock.2) {
            result[format!("{phase}_{name}")] = json!(value);
        }
    }
    if let Some((ws, private)) = super::peak_memory() {
        result["peak_ws_bytes"] = json!(ws);
        result["peak_private_bytes"] = json!(private);
        result["before_first_peak_private_bytes"] = json!(before_first.map(|(_, p)| p));
        result["after_first_peak_private_bytes"] = json!(after_first.map(|(_, p)| p));
    }
    result["work"] = phases.work;
    if let Some(times) = phases.times.as_object() {
        for (field, value) in times {
            result[field] = value.clone();
        }
    }
    Ok(result)
}

/// `bench --one-growth --fixture <xlsx> --shape <s> --rung <n> --threads <t> [--repeat <k>]`: one
/// run, printed on one line; with `--repeat`, `k` runs in this one process, a line each (for
/// measuring the clock itself; the growth bench never passes it). With
/// `--edit-cycle`, restore the input and edit it again in the same workbook.
pub(super) fn one(args: &[String]) -> u8 {
    let (mut fixture, mut shape, mut rung, mut threads) = (None, None, None, 1usize);
    let mut repeat = 1u32;
    let mut edit_cycle = false;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if flag == "--edit-cycle" {
            edit_cycle = true;
            continue;
        }
        let Some(value) = rest.next() else {
            eprintln!("xtask bench: {flag} needs a value");
            return EXIT_USAGE;
        };
        match flag.as_str() {
            "--fixture" => fixture = Some(PathBuf::from(value)),
            "--shape" => shape = Shape::parse(value),
            "--rung" => rung = value.parse::<u32>().ok(),
            "--threads" => threads = value.parse().unwrap_or(1),
            "--repeat" => repeat = value.parse().unwrap_or(1),
            other => {
                eprintln!("xtask bench: unknown argument {other:?}");
                return EXIT_USAGE;
            }
        }
    }
    let (Some(fixture), Some(shape), Some(rung)) = (fixture, shape, rung) else {
        eprintln!("xtask bench: --one-growth needs --fixture, --shape and --rung");
        return EXIT_USAGE;
    };
    for _ in 0..repeat.max(1) {
        let result = run_one(&fixture, shape, rung, threads.max(1), edit_cycle)
            .unwrap_or_else(|failed| json!({ "failed": failed }));
        println!("{LINE}{result}");
    }
    0
}

#[derive(Debug, PartialEq)]
pub(super) struct Args {
    shapes: Vec<Shape>,
    rungs: Vec<u32>,
    counts: bool,
    runs: u32,
    threads: usize,
    out: PathBuf,
    save: Option<PathBuf>,
    save_rungs: Vec<u32>,
    timeout: Option<Duration>,
}

fn numbers(text: &str, flag: &str) -> Result<Vec<u32>, String> {
    text.split(',')
        .map(|part| {
            part.trim()
                .replace('_', "")
                .parse::<u32>()
                .ok()
                .filter(|n| (2..=1_048_575).contains(n))
                .ok_or_else(|| format!("{flag} {part:?} is not a count from 2 to 1048575"))
        })
        .collect()
}

pub(super) fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut parsed = Args {
        shapes: SHAPES.to_vec(),
        rungs: Vec::new(),
        counts: false,
        runs: 5,
        // One thread: see the module's account of the clock (dc-9p0o6).
        threads: 1,
        out: PathBuf::from("target/bench/growth"),
        save: None,
        save_rungs: DEFAULT_SAVE_RUNGS.to_vec(),
        timeout: None,
    };
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--growth" => {}
            "--counts" => parsed.counts = true,
            "--shapes" => {
                parsed.shapes = value()?
                    .split(',')
                    .map(|name| {
                        Shape::parse(name.trim()).ok_or_else(|| format!("no shape {name:?}"))
                    })
                    .collect::<Result<_, _>>()?
            }
            "--rungs" => parsed.rungs = numbers(&value()?, "--rungs")?,
            "--save-rungs" => parsed.save_rungs = numbers(&value()?, "--save-rungs")?,
            "--runs" => {
                let text = value()?;
                parsed.runs = text
                    .parse()
                    .ok()
                    .filter(|runs| *runs > 0)
                    .ok_or_else(|| format!("--runs {text:?} is not a positive number"))?
            }
            "--threads" => {
                let text = value()?;
                parsed.threads = text
                    .parse()
                    .ok()
                    .filter(|threads| *threads > 0)
                    .ok_or_else(|| format!("--threads {text:?} is not a positive number"))?
            }
            "--timeout" => {
                let text = value()?;
                parsed.timeout =
                    Some(Duration::from_secs(text.parse().map_err(|_| {
                        format!("--timeout {text:?} is not a number of seconds")
                    })?))
            }
            "--out" => parsed.out = PathBuf::from(value()?),
            "--save" => parsed.save = Some(PathBuf::from(value()?)),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(parsed)
}

impl Args {
    fn ladder(&self, shape: Shape) -> &[u32] {
        if !self.rungs.is_empty() {
            return &self.rungs;
        }
        if self.counts
            || matches!(
                shape,
                Shape::Share | Shape::Prefix | Shape::Exact | Shape::Table
            )
        {
            &[1000, 4000, 16000]
        } else {
            &DEFAULT_RUNGS
        }
    }
    fn timeout(&self, shape: Shape, n: u32) -> Duration {
        // The large shared denominator is visited again for validation and
        // on reopening the save. Keep the existing limit for other cases.
        self.timeout.unwrap_or_else(|| {
            Duration::from_secs(if shape == Shape::Share && n >= 16_000 {
                3600
            } else {
                DEFAULT_TIMEOUT_S
            })
        })
    }

    fn samples(&self, n: u32) -> u32 {
        if self.counts {
            1
        } else {
            runs_at(self.runs, n)
        }
    }
}

/// One shape's rung: its workbook and the runs taken of it so far.
struct Line {
    shape: Shape,
    n: u32,
    name: String,
    fixture: PathBuf,
    runs: Vec<Value>,
    /// Why the rung is not run: a smaller rung of its shape failed.
    skipped: Option<String>,
}

/// How many runs a rung of `n` formulas gets when `--runs` is `runs`: four times as many up to
/// 10,000 formulas and twice as many up to 100,000, whose phases last milliseconds, so that a
/// median of the short runs is as steady as one of the long runs (dc-9p0o6).
fn runs_at(runs: u32, n: u32) -> u32 {
    match n {
        0..=10_000 => runs * 4,
        10_001..=100_000 => runs * 2,
        _ => runs,
    }
}

/// One run in its own process, stopped after `timeout`.
fn run_process(
    program: &Path,
    fixture: &Path,
    shape: Shape,
    n: u32,
    threads: usize,
    timeout: Duration,
) -> Value {
    let mut child = match Command::new(program)
        .args(["bench", "--one-growth", "--fixture"])
        .arg(fixture)
        .args(["--shape", shape.name(), "--rung", &n.to_string()])
        .args(["--threads", &threads.to_string()])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return json!({ "failed": format!("cannot start {}: {e}", program.display()) }),
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return json!({ "failed": format!("timed out after {} s", timeout.as_secs()), "timed_out": true });
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return json!({ "failed": format!("cannot wait for the run: {e}") }),
        }
    }
    match child.wait_with_output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout)
            .lines()
            .find_map(|line| line.strip_prefix(LINE))
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .unwrap_or_else(|| {
                json!({ "failed": format!(
                    "the run ended with {} and printed no result: {}",
                    output.status,
                    crate::cargo::tail(&output.stderr, 3).trim()
                ) })
            }),
        Err(e) => json!({ "failed": format!("cannot read the run: {e}") }),
    }
}

/// `1.23 (1.20–1.31)` of a stats value, in seconds.
fn spread(stats: &Value) -> String {
    match (
        stats["median"].as_f64(),
        stats["min"].as_f64(),
        stats["max"].as_f64(),
    ) {
        (Some(median), Some(min), Some(max)) => format!("{median:.4} ({min:.4}–{max:.4})"),
        _ => "–".to_owned(),
    }
}

/// The median processor time of `phase` in a rung's stats.
fn median_cpu(rung: &Value, phase: &str) -> Option<f64> {
    rung["stats"][format!("{phase}_cpu_s")]["median"].as_f64()
}

/// Each shape's growth of each phase's median processor time from rung to rung.
fn growth(rungs: &[Value]) -> Vec<Value> {
    rungs
        .windows(2)
        .map(|pair| {
            let ratio: serde_json::Map<String, Value> = PHASES
                .iter()
                .map(|phase| {
                    let value = match (median_cpu(&pair[0], phase), median_cpu(&pair[1], phase)) {
                        (Some(a), Some(b)) if a > 0.0 => json!(b / a),
                        _ => Value::Null,
                    };
                    ((*phase).to_owned(), value)
                })
                .collect();
            let bytes = |rung: &Value| rung["stats"]["saved_bytes"]["median"].as_f64();
            let bytes_ratio = match (bytes(&pair[0]), bytes(&pair[1])) {
                (Some(a), Some(b)) if a > 0.0 => json!(b / a),
                _ => Value::Null,
            };
            json!({ "from": pair[0]["rung"], "to": pair[1]["rung"], "cpu_ratio": ratio, "bytes_ratio": bytes_ratio })
        })
        .collect()
}

/// One row per successful calculation, with no machine, clock or process fields.
fn counts_tsv(shapes: &[Value]) -> String {
    let mut out = String::from("shape\trung\tcalculation\tchecked\tcertified");
    for phase in PARTS {
        let _ = write!(out, "\t{phase}_visited\t{phase}_compiled");
    }
    out.push('\n');
    for shape in shapes {
        for rung in shape["rungs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["failed"].is_null())
        {
            let sample = &rung["runs"][0];
            for calc in CALCS {
                let work = &sample["work"][calc];
                let _ = write!(
                    out,
                    "{}\t{}\t{calc}\t{}\t{}",
                    shape["shape"].as_str().unwrap_or(""),
                    rung["rung"],
                    sample["checked"],
                    work["current"]["certified"]
                );
                for phase in PARTS {
                    let _ = write!(
                        out,
                        "\t{}\t{}",
                        work[phase]["visited"], work[phase]["compiled"]
                    );
                }
                out.push('\n');
            }
        }
    }
    out
}

fn markdown(run: &Value, shapes: &[Value]) -> String {
    let mut out = String::from("# DNA Calc growth ladders\n\n");
    let _ = writeln!(
        out,
        "`{}`, at {}, on {} threads; {}.\n",
        run["command"].as_str().unwrap_or(""),
        run["repository"].as_str().unwrap_or("?"),
        run["threads"],
        run["dna_process"].as_str().unwrap_or("")
    );
    out.push_str("Each cell: the median (lowest–highest) of the runs' processor seconds (all threads), then the median wall seconds. A run counts only when every formula was calculated and equals its closed form; see `tools/xtask-harness/src/bench_growth.rs`.\n\n");
    out.push_str("| shape | rung | runs | open cpu | first calc cpu | full calc cpu | edit cpu | save cpu | open / first / full / edit / save wall | saved MB | peak RSS MB |\n|---|---:|---:|---|---|---|---|---|---|---:|---:|\n");
    for shape in shapes {
        for rung in shape["rungs"].as_array().into_iter().flatten() {
            let stats = &rung["stats"];
            let failed = rung["failed"].as_str();
            let wall = PHASES
                .iter()
                .map(|phase| {
                    stats[format!("{phase}_s")]["median"]
                        .as_f64()
                        .map(|v| format!("{v:.4}"))
                        .unwrap_or("–".into())
                })
                .collect::<Vec<_>>()
                .join(" / ");
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                shape["shape"].as_str().unwrap_or(""),
                rung["rung"],
                failed
                    .map(|f| format!("failed: {f}"))
                    .unwrap_or_else(|| stats["open_s"]["n"].to_string()),
                spread(&stats["open_cpu_s"]),
                spread(&stats["first_cpu_s"]),
                spread(&stats["full_cpu_s"]),
                spread(&stats["edit_cpu_s"]),
                spread(&stats["save_cpu_s"]),
                wall,
                stats["saved_bytes"]["median"]
                    .as_f64()
                    .map(|b| format!("{:.2}", b / 1048576.0))
                    .unwrap_or("–".into()),
                stats["peak_rss"]["median"]
                    .as_f64()
                    .map(|b| format!("{:.0}", b / 1048576.0))
                    .unwrap_or("–".into()),
            );
        }
    }
    out.push_str("\n## Growth between rungs (ratio of median processor time)\n\n| shape | rungs | open | first calc | full calc | edit | save | saved bytes |\n|---|---|---:|---:|---:|---:|---:|---:|\n");
    for shape in shapes {
        for step in shape["growth"].as_array().into_iter().flatten() {
            let ratio = |phase: &str| {
                step["cpu_ratio"][phase]
                    .as_f64()
                    .map(|r| format!("{r:.1}"))
                    .unwrap_or("–".into())
            };
            let _ = writeln!(
                out,
                "| {} | {} → {} | {} | {} | {} | {} | {} | {} |",
                shape["shape"].as_str().unwrap_or(""),
                step["from"],
                step["to"],
                ratio("open"),
                ratio("first"),
                ratio("full"),
                ratio("edit"),
                ratio("save"),
                step["bytes_ratio"]
                    .as_f64()
                    .map(|r| format!("{r:.1}"))
                    .unwrap_or("–".into())
            );
        }
    }
    out.push_str("\n## Recalculation work per phase\n\nEach entry gives visited cells / formulas compiled / median CPU seconds / median wall seconds. Start includes the command. Current counts freshness certificates separately from the closed-form checks.\n\n| shape | rung | calculation | start | evaluate | publish | current | certified / checked |\n|---|---:|---|---|---|---|---|---:|\n");
    for shape in shapes {
        for rung in shape["rungs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["failed"].is_null())
        {
            let sample = &rung["runs"][0];
            for calc in CALCS {
                let work = &sample["work"][calc];
                let _ = write!(
                    out,
                    "| {} | {} | {calc} |",
                    shape["shape"].as_str().unwrap_or(""),
                    rung["rung"]
                );
                for phase in PARTS {
                    let stat = |suffix: &str| {
                        rung["stats"][format!("{calc}_{phase}_{suffix}")]["median"]
                            .as_f64()
                            .unwrap_or_default()
                    };
                    let _ = write!(
                        out,
                        " {} / {} / {:.5} / {:.5} |",
                        work[phase]["visited"],
                        work[phase]["compiled"],
                        stat("cpu_s"),
                        stat("s")
                    );
                }
                let _ = writeln!(
                    out,
                    " {} / {} |",
                    work["current"]["certified"], sample["checked"]
                );
            }
        }
    }
    out
}

pub(super) fn run(args: &Args) -> u8 {
    let started = Instant::now();
    if let Err(e) = fs::create_dir_all(args.out.join("workbooks")) {
        eprintln!("xtask bench: cannot create {}: {e}", args.out.display());
        return EXIT_FAILED;
    }
    let program_note = "xtask-harness built with profile perf and growth-counts";
    let program = match crate::cargo::Workspace::load(&crate::corpus::repository_root())
        .and_then(|ws| xtask::harness::growth_executable(&ws))
    {
        Ok(program) => program,
        Err(e) => {
            eprintln!("xtask bench: {e}");
            return EXIT_FAILED;
        }
    };
    let _copy = xtask::harness::CopyCleanup(program.clone());
    // Every workbook is written first, so the runs can go round by round (see `runs_at`).
    let mut lines: Vec<Line> = Vec::new();
    for &shape in &args.shapes {
        for &n in args.ladder(shape) {
            let name = format!("{}-{n}", shape.name());
            let generated = shape.generate(n);
            let bytes = generated.package();
            let fixture = args.out.join("workbooks").join(format!("{name}.xlsx"));
            if let Err(e) = fs::write(&fixture, &bytes) {
                eprintln!("xtask bench: cannot write {}: {e}", fixture.display());
                return EXIT_FAILED;
            }
            if let Some(dir) = args.save.as_ref().filter(|_| args.save_rungs.contains(&n)) {
                let written = fs::create_dir_all(dir)
                    .and_then(|()| fs::write(dir.join(format!("{name}.xlsx")), &bytes))
                    .and_then(|()| {
                        fs::write(
                            dir.join(format!("{name}.expected.tsv")),
                            generated.expected_tsv(shape, n, shape.inputs(n).0),
                        )
                    })
                    .and_then(|()| {
                        fs::write(
                            dir.join(format!("{name}.edited.tsv")),
                            generated.expected_tsv(shape, n, shape.inputs(n).1),
                        )
                    });
                if let Err(e) = written {
                    eprintln!("xtask bench: cannot save {name} to {}: {e}", dir.display());
                    return EXIT_FAILED;
                }
            }
            lines.push(Line {
                shape,
                n,
                name,
                fixture,
                runs: Vec::new(),
                skipped: None,
            });
        }
    }
    let rounds = lines
        .iter()
        .map(|line| args.samples(line.n))
        .max()
        .unwrap_or(0);
    for round in 0..rounds {
        println!("xtask bench: round {} of {rounds}", round + 1);
        for index in 0..lines.len() {
            let line = &lines[index];
            let failed = line.runs.iter().any(|run| run.get("failed").is_some());
            if round >= args.samples(line.n) || failed || line.skipped.is_some() {
                continue;
            }
            let mut result = run_process(
                &program,
                &line.fixture,
                line.shape,
                line.n,
                args.threads,
                args.timeout(line.shape, line.n),
            );
            if result.get("failed").is_none() {
                if result["work"].is_null() {
                    result["failed"] = json!("missing growth counters");
                } else if line
                    .runs
                    .first()
                    .is_some_and(|first| first["work"] != result["work"])
                {
                    result["failed"] = json!("work counts changed between runs");
                }
            }
            let failed = result.get("failed").is_some();
            let (shape, n) = (line.shape, line.n);
            let reason = if result["timed_out"].as_bool() == Some(true) {
                format!("{} timed out", line.name)
            } else {
                format!("{} failed", shape.name())
            };
            lines[index].runs.push(result);
            if failed {
                // The larger rungs of a shape that failed are not run again, nor reported.
                for later in lines.iter_mut().filter(|l| l.shape == shape && l.n > n) {
                    later.skipped.get_or_insert_with(|| reason.clone());
                }
            }
        }
    }
    let mut shapes = Vec::new();
    for &shape in &args.shapes {
        let mut rungs = Vec::new();
        for line in lines.iter().filter(|line| line.shape == shape) {
            let _ = fs::remove_file(&line.fixture);
            if let Some(reason) = &line.skipped {
                println!("xtask bench: {}: skipped ({reason})", line.name);
                rungs.push(json!({ "rung": line.n, "failed": format!("skipped: {reason}") }));
                continue;
            }
            let runs = &line.runs;
            let failure = runs
                .iter()
                .find_map(|run| run["failed"].as_str().map(str::to_owned));
            let mut stats = serde_json::Map::new();
            for field in PHASES
                .iter()
                .flat_map(|phase| [format!("{phase}_s"), format!("{phase}_cpu_s")])
                .chain(CALCS.into_iter().flat_map(|calc| {
                    PARTS.into_iter().flat_map(move |phase| {
                        [format!("{calc}_{phase}_s"), format!("{calc}_{phase}_cpu_s")]
                    })
                }))
                .chain(["peak_rss".to_owned(), "saved_bytes".to_owned()])
            {
                let samples: Vec<f64> =
                    runs.iter().filter_map(|run| run[&field].as_f64()).collect();
                stats.insert(field, super::stats(&samples).unwrap_or(Value::Null));
            }
            let stats = Value::Object(stats);
            match &failure {
                Some(failed) => println!("xtask bench: {}: FAILED: {failed}", line.name),
                None => println!(
                    "xtask bench: {}: {} formulas; cpu s median (low–high): open {} first {} full {} edit {} save {}",
                    line.name,
                    runs[0]["formulas"],
                    spread(&stats["open_cpu_s"]),
                    spread(&stats["first_cpu_s"]),
                    spread(&stats["full_cpu_s"]),
                    spread(&stats["edit_cpu_s"]),
                    spread(&stats["save_cpu_s"]),
                ),
            }
            rungs.push(json!({ "rung": line.n, "failed": failure, "runs": runs, "stats": stats }));
        }
        let complete: Vec<Value> = rungs
            .iter()
            .filter(|rung| rung["failed"].is_null())
            .cloned()
            .collect();
        let growth = growth(&complete);
        for step in &growth {
            let ratio = |phase: &str| {
                step["cpu_ratio"][phase]
                    .as_f64()
                    .map(|r| format!("{r:.1}x"))
                    .unwrap_or("–".into())
            };
            println!(
                "xtask bench: {} growth {} → {}: open {} first {} full {} edit {} save {}",
                shape.name(),
                step["from"],
                step["to"],
                ratio("open"),
                ratio("first"),
                ratio("full"),
                ratio("edit"),
                ratio("save")
            );
        }
        shapes.push(json!({ "shape": shape.name(), "rungs": rungs, "growth": growth }));
    }
    let mut command = vec!["cargo xtask bench".to_owned()];
    command.extend(std::env::args().skip(2));
    let run = json!({
        "command": command.join(" "),
        "finished_utc": crate::accept::utc_now(),
        "repository": crate::capture::repository_revision(),
        "dna_process": program_note,
        "threads": args.threads,
        "wall_time_s": started.elapsed().as_secs_f64(),
    });
    let document =
        json!({ "format": "dnacalc-growth", "version": 1, "run": run, "shapes": shapes });
    let text = serde_json::to_string_pretty(&document).unwrap_or_default() + "\n";
    for (name, text) in [
        ("growth.json", text),
        ("growth.md", markdown(&run, &shapes)),
        ("counts.tsv", counts_tsv(&shapes)),
    ] {
        let path = args.out.join(name);
        if let Err(e) = fs::write(&path, text) {
            eprintln!("xtask bench: cannot write {}: {e}", path.display());
            return EXIT_FAILED;
        }
    }
    println!(
        "xtask bench: wrote counts.tsv, growth.md and growth.json to {}",
        args.out.display()
    );
    let any_failed = shapes
        .iter()
        .flat_map(|shape| shape["rungs"].as_array().cloned().unwrap_or_default())
        .any(|rung| !rung["failed"].is_null());
    if any_failed { EXIT_FAILED } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every shape's package opens, calculates and equals its closed form, before and after the
    /// edit, through the run a growth rung takes.
    #[test]
    fn every_shape_calculates_to_its_closed_form() {
        for name in [
            "share",
            "share-helper",
            "prefix",
            "window",
            "literal",
            "fixed",
            "table",
            "exact",
            "lookup-table",
        ] {
            assert!(Shape::parse(name).is_some(), "{name}");
        }
        let dir = std::env::temp_dir().join(format!("dnacalc-growth-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for shape in SHAPES {
            let n = 40;
            let fixture = dir.join(format!("{}.xlsx", shape.name()));
            fs::write(&fixture, shape.generate(n).package()).unwrap();
            let run = run_one(&fixture, shape, n, 2, shape == Shape::Fan)
                .unwrap_or_else(|e| panic!("{}: {e}", shape.name()));
            if shape == Shape::Fan {
                for name in ["restore", "reedit"] {
                    assert_eq!(run[format!("{name}_published")], n);
                    let sent = run[format!("{name}_dispatch_s")].as_f64().unwrap();
                    assert!(sent <= run[format!("{name}_s")].as_f64().unwrap());
                }
            }
            assert_eq!(
                run["formulas"].as_u64(),
                Some(match shape {
                    Shape::Spill => 41,
                    Shape::Share => 80,
                    Shape::ShareHelper => 81,
                    Shape::Table => 2,
                    _ => 40,
                }),
                "{}",
                shape.name()
            );
            assert!(
                run["edit_published"].as_u64().unwrap() > 0,
                "{}",
                shape.name()
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "growth-counts")]
    #[test]
    fn growth_measures_the_work_of_each_recalculation() {
        let dir = std::env::temp_dir().join(format!("dnacalc-work-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let fixture = dir.join("fan.xlsx");
        fs::write(&fixture, Shape::Fan.generate(1024).package()).unwrap();
        let run = run_one(&fixture, Shape::Fan, 1024, 1, false).unwrap();
        // A wide enough fan to enter the engine's parallel evaluator.
        let parallel = run_one(&fixture, Shape::Fan, 1024, 2, false).unwrap();
        assert_eq!(run["work"], parallel["work"]);
        for calc in ["first", "full", "edit"] {
            for phase in ["start", "evaluate", "publish", "current"] {
                let work = &run["work"][calc][phase];
                assert!(
                    work["visited"].as_u64().unwrap_or_default() >= 1024,
                    "{calc} {phase}: {work}"
                );
                assert_eq!(
                    work["compiled"],
                    u64::from(calc == "first" && phase == "start")
                );
            }
            assert_eq!(run["work"][calc]["current"]["certified"], 1024);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// Many exact lookups over one table read it once (dc-69lqt): the cells visited grow with the
    /// formulas and the table's cells, not with their product, on one thread and on several.
    #[cfg(feature = "growth-counts")]
    #[test]
    fn exact_lookups_over_one_table_read_it_once() {
        let dir = std::env::temp_dir().join(format!("dnacalc-lookups-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for shape in [Shape::Exact, Shape::LookupTable] {
            let fixture = dir.join(format!("{}.xlsx", shape.name()));
            for (n, threads) in [(500, 1), (4_000, 1), (4_000, 3)] {
                fs::write(&fixture, shape.generate(n).package()).unwrap();
                let run = run_one(&fixture, shape, n, threads, false).unwrap();
                for calc in ["first", "full", "edit"] {
                    let visited = run["work"][calc]["evaluate"]["visited"].as_u64().unwrap();
                    assert!(
                        visited <= 10 * u64::from(n),
                        "{} of {n} on {threads} threads, {calc}: {visited} cells visited",
                        shape.name()
                    );
                }
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn share_has_exact_quotients_before_and_after_the_edit() {
        for n in [2, 1000, 4000, 16000, 1_048_575] {
            let (initial, edited) = Shape::Share.inputs(n);
            assert_eq!(Shape::ShareHelper.inputs(n), (initial, edited));
            assert_ne!(initial, edited);
            for v in [initial, edited] {
                let total = Shape::ShareHelper.expected(n, 0, 1, 4, v).unwrap();
                assert!((total as u64).is_power_of_two());
            }
        }
    }

    #[test]
    fn growth_ladders_respect_explicit_rungs() {
        let counts = parse_args(&["--counts".into()]).unwrap();
        let normal = parse_args(&[]).unwrap();
        let custom = parse_args(&["--rungs".into(), "20,40".into()]).unwrap();
        for shape in SHAPES {
            assert_eq!(counts.ladder(shape), [1000, 4000, 16000]);
            assert_eq!(custom.ladder(shape), [20, 40]);
        }
        assert_eq!(counts.samples(1000), 1);
        assert!(normal.timeout(Shape::Share, 16000) > normal.timeout(Shape::Fixed, 16000));
        let short = parse_args(&["--timeout".into(), "1".into()]).unwrap();
        assert_eq!(short.timeout(Shape::Share, 16000), Duration::from_secs(1));
        assert_eq!(normal.ladder(Shape::Fixed), DEFAULT_RUNGS);
        assert_eq!(normal.ladder(Shape::Share), [1000, 4000, 16000]);
    }

    #[test]
    fn small_rungs_get_more_runs() {
        assert_eq!(
            [1_000, 10_000, 10_001, 100_000, 1_000_000].map(|n| runs_at(5, n)),
            [20, 20, 10, 10, 5]
        );
    }

    #[test]
    fn cells_are_named_and_arguments_parse() {
        assert_eq!(a1(1, 1), "A1");
        assert_eq!(a1(7, 27), "AA7");
        assert_eq!(a1(3, 52), "AZ3");
        let args: Vec<String> = "--growth --shapes chain,spill --rungs 1000,10_000 --runs 3"
            .split(' ')
            .map(str::to_owned)
            .collect();
        let parsed = parse_args(&args).unwrap();
        assert_eq!(parsed.shapes, vec![Shape::Chain, Shape::Spill]);
        assert_eq!(parsed.rungs, vec![1000, 10000]);
        assert_eq!(parsed.runs, 3);
        assert!(parse_args(&["--rungs".to_owned(), "1".to_owned()]).is_err());
        assert!(parse_args(&["--shapes".to_owned(), "ring".to_owned()]).is_err());
    }
}
