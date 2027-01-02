//! Cell-context witnesses (dc-483v): a case is a small workbook layout and one formula, judged in
//! a real sheet on both sides.
//!
//! A case set (`dnacalc-cell-context/1`, under `tools/xtask-harness/cell-context/`) holds cases
//! of one generator family:
//!
//! ```json
//! {"format": "dnacalc-cell-context/1", "family": "reference-info",
//!  "layouts": {"base": {"sheets": [{"name": "Sheet1",
//!                                   "cells": {"B2": "0x3ff0000000000000", "C3": "text:abc", "D4": "=B2*2"},
//!                                   "hidden_rows": [3], "hidden_columns": []}],
//!                       "names": {"Rate": "=Sheet1!$B$2"}}},
//!  "cases": [{"id": "row-0001", "function": "ROW", "layout": "base",
//!             "at": "Sheet1!F6", "formula": "=ROW(B2:B4)", "layout_sha": "..."}]}
//! ```
//!
//! `layout_sha` is the SHA-256 of the resolved case (its layout's sheets and names, `at` and
//! `formula`, as canonical JSON); an answer is judged only against the layout Excel built.
//!
//! A cell is the witness form of a constant (`0x` and 16 hex digits for a number, `text:`,
//! `logical:true|false`, `error:Value`) or a formula (`=`). The formula goes into the cell `at`
//! as a dynamic-array formula; the cells right of and below it are empty unless the case fills
//! them (that is the spill room). A sheet can give `cell_order`, an array of all its cell
//! addresses in entry order, when two spills compete. Both the Touchstone client and the
//! judge use that order. Constants are still loaded before formulas.
//!
//! Excel answers a case set with `tools/excel-session/cell-context-job.ps1`, which builds each
//! layout in a new workbook of an owned Excel and writes the set back with `answer` per case:
//! `{"value": <witness form>, "spill": [[...]] | null}` and its `capture_provenance`; the answers
//! go to the evidence repository's `readings/cell-context/`. DNA Calc answers a case by entering
//! the same layout into a blank workbook through `calc_host::HostSession` (the route the
//! application's grid uses: sheet commands, cell edits, hidden-axis commands, defined names and
//! a typed formula entry), calculating and projecting the formula cell and its spill area.
//!
//! `cargo xtask cells predict [--family F]` prints DNA Calc's answers; `cargo xtask cells judge
//! [--family F] [--report <json>]` compares them with every answered set and counts each case
//! as matched, mismatched or refused (a refusal is a failure), and apart from those a case Excel
//! did not finish within the limit its route gave it (`{"outcome": "no-answer", ...}`) and one
//! during which Excel's process ended (`{"outcome": "excel-ended", ...}`), both from
//! tools/excel-session/cell-context-limited.ps1, and one whose calculation Excel left pending
//! (`{"outcome": "not-calculated", ...}`, tools/excel-session/cell-context-job.ps1), and one whose
//! spill the Excel service did not read back (`"spill": {"unread": ...}`). `cargo xtask cells ask BATCH` puts
//! a list of formulas to Excel and to this build at once ([`crate::cell_ask`]), `cargo xtask cells book` puts one to
//! an Excel only a person can reach ([`crate::cell_book`]), and `cargo xtask cells
//! work` takes one function from questions to a landed repair ([`crate::cell_work`]).
use crate::cargo::Workspace;
use crate::legacy::legacy_root;
use calc_host::value::{CalcValue, CellKey, CoreRef, ExcelText, GridArea, SheetId};
use calc_host::{
    CalcMode, CellEdit, CellInput, FiniteNumber, HostOptions, HostSession, MemorySource, NameEdit,
    NameScope, OpenPolicy, PackageRead, ProjectedValue, ProjectionRequest, SheetChange, SkinIntent,
    WorkbookCommand, project,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

pub const FORMAT: &str = "dnacalc-cell-context/1";
pub(crate) const CASES: &str = "tools/xtask-harness/cell-context";
pub(crate) const ANSWERS: &str = "readings/cell-context";
const USAGE: &str = "cargo xtask cells predict [--family F] | cargo xtask cells judge [--family F] [--report <json>] [--function NAME]...";

/// A1 column letters and row of `text` (`B12`, `$B$12`), 1-based.
pub fn a1(text: &str) -> Option<(u32, u32)> {
    let text = text.replace('$', "");
    let letters: String = text
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let digits = &text[letters.len()..];
    if letters.is_empty()
        || letters.len() > 3
        || digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let column = letters.bytes().fold(0u32, |n, b| {
        n * 26 + u32::from(b.to_ascii_uppercase() - b'A' + 1)
    });
    let row: u32 = digits.parse().ok()?;
    (row >= 1 && row <= 1_048_576 && column <= 16_384).then_some((row, column))
}

/// `Sheet!A1` (the sheet name may be quoted) into the sheet name and the cell.
fn address(text: &str) -> Option<(String, (u32, u32))> {
    let (sheet, cell) = text.rsplit_once('!')?;
    let sheet = sheet.trim_matches('\'').replace("''", "'");
    Some((sheet, a1(cell)?))
}

fn excel_text(text: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

/// The witness form of a calculated value.
pub fn witness_form(value: &CalcValue) -> String {
    match value.core_ref() {
        CoreRef::Number(n) => format!("0x{:016x}", n.to_bits()),
        CoreRef::Text(t) => format!("text:{}", t.to_string_lossy()),
        CoreRef::Logical(b) => format!("logical:{}", if b { "True" } else { "False" }),
        CoreRef::Error(code) => format!("error:{code:?}"),
        CoreRef::Empty | CoreRef::Missing => "blank".to_owned(),
        _ => "fault:Unshown".to_owned(),
    }
}

fn constant(text: &str) -> Result<CellInput, String> {
    if let Some(hex) = text.strip_prefix("0x") {
        let bits = u64::from_str_radix(hex, 16).map_err(|e| format!("{text}: {e}"))?;
        return FiniteNumber::from_bits(bits)
            .map(CellInput::Number)
            .ok_or_else(|| format!("{text}: not finite"));
    }
    if let Some(rest) = text.strip_prefix("text:") {
        return calc_host::CellText::new(excel_text(rest))
            .map(CellInput::Text)
            .ok_or_else(|| format!("{text}: not cell text"));
    }
    match text {
        "logical:true" | "logical:True" => return Ok(CellInput::Logical(true)),
        "logical:false" | "logical:False" => return Ok(CellInput::Logical(false)),
        _ => {}
    }
    if let Some(name) = text.strip_prefix("error:") {
        use calc_host::value::WorksheetErrorCode as E;
        let code = match name {
            "Null" => E::Null,
            "Div0" => E::Div0,
            "Value" => E::Value,
            "Ref" => E::Ref,
            "Name" => E::Name,
            "Num" => E::Num,
            "NA" => E::NA,
            _ => return Err(format!("{text}: unknown error")),
        };
        return Ok(CellInput::Error(code));
    }
    Err(format!("{text}: not a witness-form constant"))
}

/// The error formula Excel's side enters for an `error:` constant.
pub(crate) fn error_formula(name: &str) -> Option<&'static str> {
    Some(match name {
        "Null" => "=#NULL!",
        "Div0" => "=#DIV/0!",
        "Value" => "=#VALUE!",
        "Ref" => "=#REF!",
        "Name" => "=#NAME?",
        "Num" => "=#NUM!",
        "NA" => "=#N/A",
        _ => return None,
    })
}

/// A case with its layout's sheets and names in place (a case may also carry them itself).
pub fn resolved(set: &Value, case: &Value) -> Value {
    let mut out = case.clone();
    if let Some(key) = case["layout"].as_str()
        && let Some(layout) = set["layouts"].get(key)
    {
        out["sheets"] = layout["sheets"].clone();
        out["names"] = layout["names"].clone();
    }
    out["excel_build"] = set["capture_provenance"]["excel_build"].clone();
    out
}

/// The witness form of a projected cell value.
fn projected_form(value: &ProjectedValue) -> String {
    match value {
        // A circular hold can display the very zero Excel returned. As in the
        // workbook judge, it supplies no calculated answer (dc-mlhgn), unless the formula was
        // calculated as it was entered.
        ProjectedValue::Calculated { calculation, .. }
            if calculation.held_by_circular_rule() && !calculation.holds_an_evaluation() =>
        {
            "fault:CircularRule".to_owned()
        }
        ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => {
            witness_form(value)
        }
        ProjectedValue::Empty => "blank".to_owned(),
        // CalcFml's entry check claims Excel refuses this formula at entry: scored as Excel's
        // refused entry (CompileError::Rejected).
        ProjectedValue::NotModeled {
            refusal: calc_host::NotModeled::Compile(calc_fml::CompileError::Rejected { .. }),
            ..
        } => "entry:refused".to_owned(),
        ProjectedValue::NotModeled { refusal, .. } => format!("fault:NotModeled:{refusal:?}"),
        other => format!("fault:{other:?}"),
    }
}

/// A laid-out case workbook: the host session and its sheet ids by upper-case name.
pub struct LaidOut {
    session: HostSession,
    ids: BTreeMap<String, SheetId>,
}

impl LaidOut {
    fn sheet_id(&self, name: &str) -> Option<SheetId> {
        self.ids.get(&name.to_ascii_uppercase()).copied()
    }

    fn key(&self, at: &str) -> Result<CellKey, String> {
        let (sheet, (row, column)) = address(at).ok_or_else(|| format!("{at} is not Sheet!A1"))?;
        CellKey::new(
            self.sheet_id(&sheet)
                .ok_or_else(|| format!("{at} names no sheet"))?,
            row,
            column,
        )
        .map_err(|e| format!("{at}: {e:?}"))
    }

    fn dispatch(&mut self, step: &str, intent: SkinIntent) -> Result<(), String> {
        match self.session.dispatch(intent).error {
            Some(error) => Err(format!("{step}: {error}")),
            None => Ok(()),
        }
    }

    /// Enter one probe formula; `false` when the host refuses the entry (Excel's refused Formula2).
    pub fn enter(&mut self, at: &str, formula: &str) -> Result<bool, String> {
        let key = self.key(at)?;
        let receipt = self.session.dispatch(SkinIntent::EnterCell {
            at: key,
            text: formula.to_owned(),
        });
        Ok(receipt.error.is_none())
    }

    /// Enters all `formulas`, each an address and its text, as `Range.Formula` does: an ordinary formula of one
    /// cell, which a file holds as such and not as an array.
    pub(crate) fn enter_all(&mut self, formulas: &[(String, String)]) -> Result<(), String> {
        let entries = formulas
            .iter()
            .map(|(at, formula)| Ok((GridArea::cell(self.key(at)?), formula.as_str().into())))
            .collect::<Result<_, String>>()?;
        self.dispatch("enter", SkinIntent::EnterEntries { entries, form: calc_host::FormulaForm::Legacy, regional: false })
    }

    /// Enters all `formulas` as a person types them, so that an answer may spill. Says of each whether it was taken.
    pub(crate) fn enter_dynamic(&mut self, formulas: &[(String, String)]) -> Result<Vec<bool>, String> {
        let entries = formulas
            .iter()
            .map(|(at, formula)| Ok((GridArea::cell(self.key(at)?), formula.as_str().into())))
            .collect::<Result<_, String>>()?;
        let all = SkinIntent::EnterEntries { entries, form: calc_host::FormulaForm::Dynamic, regional: false };
        if self.dispatch("enter", all).is_ok() {
            return Ok(vec![true; formulas.len()]);
        }
        formulas.iter().map(|(at, formula)| self.enter(at, formula)).collect()
    }

    /// The workbook as a package whose formulas have no values: Excel calculates them when it opens it.
    pub(crate) fn save_uncalculated(&self, out: &mut Vec<u8>) -> Result<(), String> {
        let host = self.session.host();
        let plan = calc_doc::prepare_save(&host.loaded().snapshot(host.model()), &calc_doc::SavePolicy::default())
            .map_err(|e| format!("save: {e:?}"))?;
        calc_doc::write(plan, out).map(|_| ()).map_err(|e| format!("save: {e:?}"))
    }

    /// The probe's value and, when it spilled beyond one cell, the whole spill range.
    pub fn read(&self, at: &str) -> Result<Value, String> {
        let at = self.key(at)?;
        let host = self.session.host();
        // The cells of a spill in one projection: each one looks for stale results in the whole workbook.
        let shown = |cells: Vec<CellKey>| -> Result<Vec<String>, String> {
            let count = cells.len();
            let page = project(host, &ProjectionRequest { cells })
                .map_err(|e| format!("project: {e:?}"))?;
            if page.cells().len() != count {
                return Err("project: cell count".to_owned());
            }
            let form = |value: &ProjectedValue| match (value, page.recalc_failure()) {
                // A stale cell says only that the recalculation failed; the host knows why.
                (ProjectedValue::Stale(_), Some(why)) => format!("fault:RecalcFailed({why:?})"),
                _ => projected_form(value),
            };
            Ok(page.cells().iter().map(|cell| form(cell.value())).collect())
        };
        let value = shown(vec![at])?.remove(0);
        let spill = match host.spill_area(at) {
            Some(area) if area.first() != area.last() => {
                let (first, last) = (area.first(), area.last());
                let columns = first.column()..=last.column();
                let cells = (first.row()..=last.row())
                    .flat_map(|r| columns.clone().map(move |c| (r, c)))
                    .map(|(r, c)| CellKey::new(at.sheet(), r, c).map_err(|e| format!("{e:?}")))
                    .collect::<Result<Vec<_>, _>>()?;
                Value::from(shown(cells)?.chunks(columns.count()).map(Value::from).collect::<Vec<_>>())
            }
            _ => Value::Null,
        };
        Ok(json!({"value": value, "spill": spill}))
    }
}

/// A JSON object's key order is not a record of how competing formulas
/// were entered. When present, the explicit sequence is part of layout_sha.
fn layout_cells(sheet: &Value) -> Result<Vec<(&str, &Value)>, String> {
    let cells = sheet["cells"].as_object().into_iter().flatten();
    let Some(order) = sheet.get("cell_order") else {
        return Ok(cells.map(|(at, cell)| (at.as_str(), cell)).collect());
    };
    let invalid = "cell_order must list every cell exactly once";
    let order = order.as_array().ok_or(invalid)?;
    let mut remaining: BTreeMap<_, _> = cells.map(|(at, cell)| (at.as_str(), cell)).collect();
    if order.len() != remaining.len() {
        return Err(invalid.to_owned());
    }
    order
        .iter()
        .map(|at| {
            let at = at.as_str().ok_or(invalid)?;
            let cell = remaining.remove(at).ok_or(invalid)?;
            Ok((at, cell))
        })
        .collect()
}

/// Whose last bits a case is calculated with, where it says so.
fn processor(name: &Value) -> Result<calc_func::Processor, String> {
    use calc_func::Processor::{Amd, Default, Intel, This};
    let Some(name) = name.as_str() else { return Ok(Default) };
    let known = [Default, This, Amd, Intel];
    known.into_iter().find(|p| format!("{p:?}") == name).ok_or_else(|| format!("{name}: not a processor"))
}

/// The version of Excel a case answers as: that of the build that answered it (`16.0.20625.20232`), and the newest when
/// it names none or one that DNA Calc does not know.
pub(crate) fn excel_version(build: Option<&str>) -> calc_func::ExcelVersion {
    let number = build.and_then(|build| build.split('.').find_map(|part| part.parse().ok().filter(|n| *n > 1000)));
    calc_func::ExcelVersion::known().find(|version| Some(version.build()) == number).unwrap_or_default()
}

/// Lay out a case's sheets, constants, names, formula cells and hidden axes in a new workbook, as
/// Touchstone's worker does for a sheet case (`_CASE`).
pub fn lay_out(
    case: &Value,
    locale: Option<calc_host::FormatProfile>,
    clock: Option<f64>,
) -> Result<LaidOut, String> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            // As the Excel worker's: each formula is calculated alone as it is entered, its own
            // cell read as 0, and the others at the recalculation after the probe's entry.
            calc_mode: Some(CalcMode::Manual),
            locale,
            numeric: processor(&case["processor"])?.numeric_mode().map_err(|e| e.to_string())?,
            excel_version: excel_version(case["excel_build"].as_str()),
            ..HostOptions::default()
        },
    )
    .map_err(|e| format!("open: {e:?}"))?;
    session.set_clock(clock);
    // Excel's side is a new workbook too, never saved, so CELL("filename") is empty text there.
    session.set_file_location("Book1".to_owned());
    let sheets = case["sheets"].as_array().ok_or("case: sheets")?;
    let mut ids: BTreeMap<String, SheetId> = BTreeMap::new();
    for (i, sheet) in sheets.iter().enumerate() {
        let name = sheet["name"].as_str().ok_or("sheet: name")?.to_owned();
        let receipt = if i == 0 {
            let first = session.host().sheets()[0].id();
            session.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
                sheet: Some(first),
                change: SheetChange::Rename { name: name.clone() },
            }))
        } else {
            session.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
                sheet: None,
                change: SheetChange::Add { name: name.clone() },
            }))
        };
        if let Some(error) = receipt.error {
            return Err(format!("sheet {name}: {error}"));
        }
        let id = session
            .host()
            .sheets()
            .iter()
            .find(|s| {
                s.name()
                    .text()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&name)
            })
            .map(|s| s.id())
            .ok_or_else(|| format!("sheet {name}: not found after entry"))?;
        ids.insert(name.to_ascii_uppercase(), id);
    }
    let sheet_id = |name: &str| ids.get(&name.to_ascii_uppercase()).copied();
    // Constants first in one edit, then formulas typed in cell order. Text constants are in
    // text-formatted cells, as Excel's side writes them (NumberFormat "@" before Value2).
    let mut text_cells = Vec::new();
    let mut edits = Vec::new();
    let mut formulas = Vec::new();
    for sheet in sheets {
        let id = sheet_id(sheet["name"].as_str().unwrap_or_default()).ok_or("sheet id")?;
        for (at, content) in layout_cells(sheet)? {
            let (row, column) = a1(at).ok_or_else(|| format!("cell {at}"))?;
            let key = CellKey::new(id, row, column).map_err(|e| format!("cell {at}: {e:?}"))?;
            let content = content
                .as_str()
                .ok_or_else(|| format!("cell {at}: not a string"))?;
            // Excel's side enters an error constant as its error formula (`=#N/A`), as the
            // Touchstone worker and cell-context-job.ps1 do: the cell holds a formula.
            if let Some(spelling) = content.strip_prefix("error:").and_then(error_formula) {
                formulas.push((key, spelling.to_owned()));
            } else if content.starts_with('=') {
                formulas.push((key, content.to_owned()));
            } else {
                if content.starts_with("text:") {
                    text_cells.push(GridArea::cell(key));
                }
                edits.push(CellEdit::Set {
                    at: key,
                    input: constant(content)?,
                });
            }
        }
    }
    if !text_cells.is_empty() {
        let receipt = session.dispatch(SkinIntent::Command(WorkbookCommand::FormatCells {
            areas: text_cells,
            patch: calc_host::FormatPatch {
                number_format: Some("@".to_owned()),
                ..calc_host::FormatPatch::default()
            },
        }));
        if let Some(error) = receipt.error {
            return Err(format!("text formats: {error}"));
        }
    }
    if !edits.is_empty() {
        let receipt = session.dispatch(SkinIntent::Edit { edits });
        if let Some(error) = receipt.error {
            return Err(format!("constants: {error}"));
        }
    }
    for (name, formula) in case["names"].as_object().into_iter().flatten() {
        let receipt = session.dispatch(SkinIntent::Command(WorkbookCommand::Name(NameEdit {
            id: None,
            version: None,
            scope: NameScope::Workbook,
            name: name.clone(),
            formula: formula.as_str().map(str::to_owned),
        })));
        if let Some(error) = receipt.error {
            return Err(format!("name {name}: {error}"));
        }
    }
    for (key, formula) in formulas {
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: key,
            text: formula.clone(),
        });
        if let Some(error) = receipt.error {
            return Err(format!("formula {formula}: {error}"));
        }
    }
    for sheet in sheets {
        let id = sheet_id(sheet["name"].as_str().unwrap_or_default()).ok_or("sheet id")?;
        for (field, rows) in [("hidden_rows", true), ("hidden_columns", false)] {
            for index in sheet[field].as_array().into_iter().flatten() {
                let first = index
                    .as_u64()
                    .ok_or_else(|| format!("{field}: not a number"))?
                    as u32;
                let receipt = session.dispatch(SkinIntent::Command(WorkbookCommand::AxisFormat {
                    sheet: id,
                    rows,
                    first,
                    count: 1,
                    size_bits: None,
                    hidden: Some(true),
                }));
                if let Some(error) = receipt.error {
                    return Err(format!("{field} {first}: {error}"));
                }
            }
        }
    }
    Ok(LaidOut { session, ids })
}

/// DNA Calc's answer for one case: `{"value", "spill"}`, or an error naming the layout step that
/// the host refused.
pub fn evaluate(
    case: &Value,
    locale: Option<calc_host::FormatProfile>,
    clock: Option<f64>,
) -> Result<Value, String> {
    let mut laid = lay_out(case, locale, clock)?;
    let at = case["at"].as_str().ok_or("case: at")?;
    let formula = case["formula"].as_str().ok_or("case: formula")?;
    if !laid.enter(at, formula)? {
        // Excel refuses the same entries with its "There's a problem with this formula"
        // message (the Excel job records a refused Formula2 assignment the same way).
        return Ok(json!({"value": "entry:refused", "spill": null}));
    }
    laid.dispatch("recalculate", SkinIntent::Recalculate)?;
    laid.read(at)
}

/// DNA Calc's answers for a sheet case's probes (`{"sheets", "names", "probes": [{"at",
/// "formula"}]}`), as the worker asks them: calculation manual, every probe entered, one
/// recalculation, then each probe and its spill read.
pub fn evaluate_probes(
    case: &Value,
    locale: Option<calc_host::FormatProfile>,
    clock: Option<f64>,
) -> Result<Vec<Value>, String> {
    let timing = std::env::var_os("DNACALC_DEEP_TIMING").is_some();
    let t0 = std::time::Instant::now();
    let mut laid = lay_out(case, locale, clock)?;
    let t_layout = t0.elapsed().as_secs_f64();
    let probes = case["probes"].as_array().ok_or("case: probes")?;
    let receipt = laid
        .session
        .dispatch(SkinIntent::SetCalcMode(CalcMode::Manual));
    if let Some(error) = receipt.error {
        return Err(format!("manual calculation: {error}"));
    }
    // Every probe in one Formula2 put (one transaction, as the worker's Formula2 entries are
    // calculated together); when the host refuses one, each is entered alone to find it.
    let mut entries = Vec::with_capacity(probes.len());
    for probe in probes {
        let at = laid.key(probe["at"].as_str().ok_or("probe: at")?)?;
        let formula = probe["formula"].as_str().ok_or("probe: formula")?;
        entries.push((GridArea::cell(at), formula.into()));
    }
    let receipt = laid.session.dispatch(SkinIntent::EnterEntries {
        entries,
        form: calc_host::FormulaForm::Dynamic,
        regional: false,
    });
    let mut entered = vec![true; probes.len()];
    if timing {
        eprintln!("evaluate_probes: one put {:?}", receipt.error);
    }
    if receipt.error.is_some() {
        for (i, probe) in probes.iter().enumerate() {
            let at = probe["at"].as_str().unwrap_or_default();
            entered[i] = laid.enter(at, probe["formula"].as_str().unwrap_or_default())?;
        }
    }
    let t_enter = t0.elapsed().as_secs_f64();
    let receipt = laid.session.dispatch(SkinIntent::Recalculate);
    if let Some(error) = receipt.error {
        return Err(format!("recalculate: {error}"));
    }
    if timing {
        eprintln!(
            "evaluate_probes: layout {t_layout:.2}s enter {:.2}s recalc {:.2}s",
            t_enter - t_layout,
            t0.elapsed().as_secs_f64() - t_enter
        );
    }
    let keys = probes
        .iter()
        .map(|probe| laid.key(probe["at"].as_str().unwrap_or_default()))
        .collect::<Result<Vec<_>, _>>()?;
    let host = laid.session.host();
    let page = project(
        host,
        &ProjectionRequest {
            cells: keys.clone(),
        },
    )
    .map_err(|e| format!("project: {e:?}"))?;
    if page.cells().len() != keys.len() {
        return Err("project: probe count".to_owned());
    }
    keys.iter()
        .zip(page.cells())
        .zip(entered)
        .zip(probes)
        .map(|(((key, cell), ok), probe)| {
            if !ok {
                return Ok(json!({"value": "entry:refused", "spill": null}));
            }
            match host.spill_area(*key) {
                Some(area) if area.first() != area.last() => {
                    laid.read(probe["at"].as_str().unwrap_or_default())
                }
                _ => Ok(json!({"value": projected_form(cell.value()), "spill": null})),
            }
        })
        .collect()
}

/// The witness form of one bank argument cell (`0x` hex, text, logical, blank, `{"error"}`), or
/// `None` for a blank cell.
pub(crate) fn argument_cell(arg: &Value) -> Result<Option<String>, String> {
    Ok(match arg {
        Value::Null => None,
        Value::Bool(b) => Some(format!("logical:{b}")),
        Value::String(text) if text.len() == 18 && text.starts_with("0x") => Some(text.clone()),
        Value::String(text) => Some(format!("text:{text}")),
        Value::Object(error) if error.len() == 1 => {
            let code = error["error"].as_str().ok_or("argument: unknown object")?;
            // An error argument is entered as its error formula (`=#N/A`), as the worker does.
            let spelling = match code {
                "Null" => "#NULL!",
                "Div0" => "#DIV/0!",
                "Value" => "#VALUE!",
                "Ref" => "#REF!",
                "Name" => "#NAME?",
                "Num" => "#NUM!",
                "NA" => "#N/A",
                _ => return Err(format!("argument: unknown error {code}")),
            };
            Some(format!("={spelling}"))
        }
        other => return Err(format!("argument: not a scalar cell: {other}")),
    })
}

pub(crate) fn column_letters(mut column: u32) -> String {
    let mut out = Vec::new();
    while column > 0 {
        column -= 1;
        out.push(b'A' + (column % 26) as u8);
        column /= 26;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII")
}

/// DNA Calc's answer for a bank call that Excel answered as a one-call serial request
/// (`touchstone/1-serial-single`, dc-ymjf.2.85): the scratch book's sheets S, A and Q, the
/// arguments in S!B1 onwards (an array argument one cell per element, row by row, read back
/// through `CHOOSE`), and `=F(B1,C1,...)` in S!A1, wrapped in `INDEX(..., r, c)` for a selected
/// result, as Program.cs `EvaluateSerial` builds it. The value of S!A1 in witness form.
pub fn serial_single(
    function: &str,
    args: &[Value],
    index: Option<(usize, usize)>,
    context: Option<&calc_verdict::WitnessInvocation>,
) -> String {
    // The attested culture with the recorded separators; without one no profile is assumed.
    let locale = context.and_then(|c| {
        let profile = calc_host::FormatProfile::for_culture(c.locale.as_deref()?)?;
        profile.with_separators(
            c.decimal_separator.as_deref()?,
            c.thousands_separator.as_deref()?,
        )
    });
    let built = (|| -> Result<Value, String> {
        let mut cells = serde_json::Map::new();
        let mut refs = Vec::new();
        let mut column = 2u32;
        let mut place =
            |arg: &Value, cells: &mut serde_json::Map<String, Value>| -> Result<String, String> {
                let at = format!("{}1", column_letters(column));
                column += 1;
                if let Some(content) = argument_cell(arg)? {
                    cells.insert(at.clone(), Value::String(content));
                }
                Ok(at)
            };
        for arg in args {
            match arg {
                Value::Array(rows) => {
                    let rows: Vec<&Vec<Value>> = if rows.iter().all(Value::is_array) {
                        rows.iter().filter_map(Value::as_array).collect()
                    } else {
                        vec![rows]
                    };
                    let mut indices = Vec::new();
                    let mut sources = Vec::new();
                    let mut k = 0;
                    for row in &rows {
                        let mut line = Vec::new();
                        for cell in *row {
                            k += 1;
                            line.push(k.to_string());
                            sources.push(place(cell, &mut cells)?);
                        }
                        indices.push(line.join(","));
                    }
                    refs.push(format!(
                        "CHOOSE({{{}}},{})",
                        indices.join(";"),
                        sources.join(",")
                    ));
                }
                Value::Object(range) if range.contains_key("range") => {
                    return Err("a range argument has no serial-single layout".to_owned());
                }
                scalar => refs.push(place(scalar, &mut cells)?),
            }
        }
        let mut formula = format!("{function}({})", refs.join(","));
        if let Some((r, c)) = index {
            formula = format!("INDEX({formula},{r},{c})");
        }
        let case = json!({
            "sheets": [{"name": "S", "cells": cells}, {"name": "A"}, {"name": "Q"}],
            "names": {},
            "at": "S!A1",
            "formula": format!("={formula}"),
        });
        evaluate(&case, locale, None)
    })();
    format_single_result(built)
}

/// DNA Calc's answer for a bank call recaptured in a single-call sheet layout with real worksheet
/// ranges (`touchstone/1-range-single`, dc-iuwct.43): sheets S, A and Q, each `{"range": [[...]]}`
/// argument placed as a contiguous cell rectangle starting at S!B1 (leaving `null` cells blank,
/// unlike CHOOSE) followed by scalar arguments, and `=F(B1:H1,I1,...)` in S!A1, wrapped in
/// `INDEX(..., r, c)` when a cell is selected.
pub fn range_single(
    function: &str,
    args: &[Value],
    index: Option<(usize, usize)>,
    context: Option<&calc_verdict::WitnessInvocation>,
) -> String {
    let locale = context.and_then(|c| {
        let profile = calc_host::FormatProfile::for_culture(c.locale.as_deref()?)?;
        profile.with_separators(
            c.decimal_separator.as_deref()?,
            c.thousands_separator.as_deref()?,
        )
    });
    let built = (|| -> Result<Value, String> {
        let mut cells = serde_json::Map::new();
        let mut refs = Vec::new();
        let mut column = 2u32;
        for arg in args {
            if let Some(range) = arg.get("range").and_then(Value::as_array) {
                let rows: Vec<&Vec<Value>> = if range.iter().all(Value::is_array) {
                    range.iter().filter_map(Value::as_array).collect()
                } else {
                    vec![range]
                };
                let height = rows.len();
                let width = rows.first().map_or(0, |r| r.len());
                if height == 0 || width == 0 || rows.iter().any(|r| r.len() != width) {
                    return Err("range argument must be a non-empty rectangle".to_owned());
                }
                let start_col = column;
                for (r, row) in rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        if let Some(content) = argument_cell(cell)? {
                            let at = format!("{}{}", column_letters(start_col + c as u32), r + 1);
                            cells.insert(at, Value::String(content));
                        }
                    }
                }
                let end_col = start_col + width as u32 - 1;
                if height == 1 && width == 1 {
                    refs.push(format!("{}1", column_letters(start_col)));
                } else {
                    refs.push(format!(
                        "{}1:{}{}",
                        column_letters(start_col),
                        column_letters(end_col),
                        height
                    ));
                }
                column += width as u32;
            } else {
                let at = format!("{}1", column_letters(column));
                column += 1;
                if let Some(content) = argument_cell(arg)? {
                    cells.insert(at.clone(), Value::String(content));
                }
                refs.push(at);
            }
        }
        let mut formula = format!("{function}({})", refs.join(","));
        if let Some((r, c)) = index {
            formula = format!("INDEX({formula},{r},{c})");
        }
        let case = json!({
            "sheets": [{"name": "S", "cells": cells}, {"name": "A"}, {"name": "Q"}],
            "names": {},
            "at": "S!A1",
            "formula": format!("={formula}"),
        });
        evaluate(&case, locale, None)
    })();
    format_single_result(built)
}

/// DNA Calc's answer, through the application's host route, for a call Touchstone evaluated in
/// its special path (Program.cs `EvaluateSpecial`: a call with a range `rRxC` or an array
/// expression `mRxC`), so that calc-fml lifts a function over a range or an array given to a
/// value parameter as Excel does (dc-8zpu8). The layout is the special path's: sheets S, A and
/// Q; each range on Q from A1, side by side; every argument token takes as many columns of S's
/// row 1, from B, as it has values (a range's stay empty there); an array expression is
/// `CHOOSE({1,2;...},S!$B$1,...)` over its cells; a scalar is its S cell; a literal
/// (`{"literal"}`) is written in the formula (its cell holds it too, as the worker writes it);
/// `=F(...)` is in A!A1 when the oracle asked for the spill ([`crate::fuzz::oracle::row_lifts`])
/// and in S!A1 otherwise. The value, or the spilled array, in the result encoding.
pub fn special_single(
    function: &str,
    args: &[Value],
    index: Option<(usize, usize)>,
    context: Option<&calc_verdict::WitnessInvocation>,
) -> String {
    let locale = context.and_then(|c| {
        let profile = calc_host::FormatProfile::for_culture(c.locale.as_deref()?)?;
        profile.with_separators(
            c.decimal_separator.as_deref()?,
            c.thousands_separator.as_deref()?,
        )
    });
    let rows_of = |node: &Value| -> Result<Vec<Vec<Value>>, String> {
        let list = node.as_array().ok_or("an array argument is a list")?;
        let rows: Vec<Vec<Value>> = if !list.is_empty() && list.iter().all(Value::is_array) {
            list.iter()
                .map(|r| r.as_array().cloned().unwrap_or_default())
                .collect()
        } else {
            vec![list.clone()]
        };
        let width = rows.first().map_or(0, Vec::len);
        if width == 0 || rows.iter().any(|r| r.len() != width) {
            return Err("an array argument is a non-empty rectangle".to_owned());
        }
        Ok(rows)
    };
    let built = (|| -> Result<Value, String> {
        let mut s_cells = serde_json::Map::new();
        let mut q_cells = serde_json::Map::new();
        let mut refs = Vec::new();
        let (mut offset, mut range_column) = (0u32, 1u32);
        let mut sent = Vec::new();
        for arg in args {
            sent.push(crate::fuzz::oracle::json_arg_to_touchstone(arg)?);
            let literal = arg
                .as_object()
                .filter(|o| o.len() == 1)
                .and_then(|o| o.get("literal"));
            if let Some(range) = arg.get("range").filter(|_| literal.is_none()) {
                let rows = rows_of(range)?;
                let (height, width) = (rows.len() as u32, rows[0].len() as u32);
                for (r, row) in rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        if let Some(content) = argument_cell(cell)? {
                            let at =
                                format!("{}{}", column_letters(range_column + c as u32), r + 1);
                            q_cells.insert(at, Value::String(content));
                        }
                    }
                }
                refs.push(format!(
                    "Q!${}$1:${}${height}",
                    column_letters(range_column),
                    column_letters(range_column + width - 1)
                ));
                range_column += width;
                offset += height * width;
            } else if let (Some(_), None) = (arg.as_array(), literal) {
                let rows = rows_of(arg)?;
                let (mut indices, mut sources, mut k) = (Vec::new(), Vec::new(), 0u32);
                for row in &rows {
                    let mut line = Vec::new();
                    for cell in row {
                        let at = format!("{}1", column_letters(2 + offset + k));
                        if let Some(content) = argument_cell(cell)? {
                            s_cells.insert(at.clone(), Value::String(content));
                        }
                        k += 1;
                        line.push(k.to_string());
                        sources.push(format!("S!${}$1", column_letters(1 + offset + k)));
                    }
                    indices.push(line.join(","));
                }
                refs.push(format!(
                    "CHOOSE({{{}}},{})",
                    indices.join(";"),
                    sources.join(",")
                ));
                offset += k;
            } else {
                let at_column = column_letters(2 + offset);
                match literal {
                    Some(Value::String(text)) => {
                        refs.push(format!("\"{}\"", text.replace('"', "\"\"")));
                        s_cells.insert(
                            format!("{at_column}1"),
                            Value::String(format!("text:{text}")),
                        );
                    }
                    Some(Value::Bool(b)) => {
                        refs.push(if *b { "TRUE" } else { "FALSE" }.to_owned());
                        s_cells.insert(
                            format!("{at_column}1"),
                            Value::String(format!("logical:{b}")),
                        );
                    }
                    Some(_) => return Err("a literal is text or a logical".to_owned()),
                    None => {
                        if let Some(content) = argument_cell(arg)? {
                            s_cells.insert(format!("{at_column}1"), Value::String(content));
                        }
                        refs.push(format!("S!${at_column}$1"));
                    }
                }
                offset += 1;
            }
        }
        let mut formula = format!("{function}({})", refs.join(","));
        if let Some((r, c)) = index {
            formula = format!("INDEX({formula},{r},{c})");
        }
        let at = if crate::fuzz::oracle::row_lifts(function, &sent) {
            "A!A1"
        } else {
            "S!A1"
        };
        let case = json!({
            "sheets": [{"name": "S", "cells": s_cells}, {"name": "A"}, {"name": "Q", "cells": q_cells}],
            "names": {},
            "at": at,
            "formula": format!("={formula}"),
        });
        evaluate(&case, locale, None)
    })();
    match &built {
        Ok(answer) if answer["spill"].is_array() => spilled(&answer["spill"]),
        _ => format_single_result(built),
    }
}

/// A spilled area in the result encoding: each shown cell decoded as a value (a blank as empty).
fn spilled(rows: &Value) -> String {
    let decoded = (|| -> Option<calc_verdict::value::CalcValue> {
        let rows = rows
            .as_array()?
            .iter()
            .map(|row| {
                row.as_array()?
                    .iter()
                    .map(|cell| match cell.as_str()? {
                        "blank" => Some(calc_verdict::value::CalcValue::empty()),
                        text => calc_verdict::decode_result(text).ok(),
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .collect::<Option<Vec<_>>>()?;
        calc_verdict::value::CalcArray::from_rows(rows).map(calc_verdict::value::CalcValue::array)
    })();
    decoded
        .and_then(|value| calc_verdict::encode_result(&value))
        .unwrap_or_else(|| "fault:Unshown".to_owned())
}

fn format_single_result(built: Result<Value, String>) -> String {
    match built {
        Ok(answer) => match answer["value"].as_str() {
            // The worker reads Value2: a formula showing an empty cell reads as 0.
            Some("blank") => "0x0000000000000000".to_owned(),
            Some(value) if value.starts_with("fault:") => {
                let end = value[6..].find(':').map_or(value.len(), |i| i + 6);
                value[..end].to_owned()
            }
            Some(value) => value.to_owned(),
            None => "fault:Unshown".to_owned(),
        },
        Err(_) => "fault:WitnessLayout".to_owned(),
    }
}

/// The locale a set's answers record (`capture_provenance.calculation_settings`): the user
/// culture with Excel's International separators. Without them no profile is assumed.
pub(crate) fn recorded_locale(set: &Value) -> Option<calc_host::FormatProfile> {
    let settings = &set["capture_provenance"]["calculation_settings"];
    let culture = settings["user_culture"].as_str()?;
    let decimal = settings["international_decimal_separator"].as_str()?;
    let thousands = settings["international_thousands_separator"].as_str()?;
    // Sets answered before 26 December 2026 may hold separators that were not in force.
    let in_force = |named: &str, listed: &str| crate::cell_ask::separator_in_force(named, &settings["international"][listed]);
    let (decimal, thousands) = (in_force(decimal, "xlDecimalSeparator"), in_force(thousands, "xlThousandsSeparator"));
    calc_host::FormatProfile::for_culture(culture)?.with_separators(&decimal, &thousands)
}

/// The calculation clock a set's answers record: Excel's NOW() before and after its cases,
/// used when both fall on one day (a serial date and time, as binary64 bits in hex).
pub(crate) fn recorded_clock(set: &Value) -> Option<f64> {
    let settings = &set["capture_provenance"]["calculation_settings"];
    let read = |key: &str| {
        settings[key]
            .as_str()
            .and_then(|hex| u64::from_str_radix(hex, 16).ok())
            .map(f64::from_bits)
            .filter(|v| v.is_finite())
    };
    let (before, after) = (read("calculation_clock")?, read("calculation_clock_after")?);
    (before.floor() == after.floor()).then_some(before)
}

fn read_sets(dir: &Path, family: Option<&str>) -> Result<Vec<(PathBuf, Value)>, String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(out);
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    for path in paths {
        let doc: Value = serde_json::from_slice(
            &std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        if doc["format"] != FORMAT {
            continue;
        }
        if family.is_some_and(|f| doc["family"] != f) {
            continue;
        }
        out.push((path, doc));
    }
    Ok(out)
}

/// The verb, `--family`, `--report` and the functions of `--function NAME` (repeatable): a judge
/// with functions compares only the cases of those functions and the formulas that call them.
fn parse(args: &[String]) -> Result<(String, Option<String>, Option<PathBuf>, Vec<String>), String> {
    let mut it = args.iter();
    let verb = it.next().ok_or("a verb is required")?.clone();
    let (mut family, mut report, mut functions) = (None, None, Vec::new());
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--family" => family = Some(it.next().ok_or("--family needs a value")?.clone()),
            "--report" => report = Some(PathBuf::from(it.next().ok_or("--report needs a path")?)),
            "--function" => functions.push(it.next().ok_or("--function needs a name")?.to_uppercase()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if !matches!(verb.as_str(), "predict" | "judge") {
        return Err(format!("unknown verb {verb}"));
    }
    Ok((verb, family, report, functions))
}

/// Whether a judge limited to `functions` compares `case`: its function is one of them, or its
/// formula calls one.
pub(crate) fn judged(functions: &[String], case: &Value) -> bool {
    if functions.is_empty() {
        return true;
    }
    let function = case["function"].as_str().unwrap_or("").to_uppercase();
    let formula = case["formula"].as_str().unwrap_or("").to_uppercase();
    functions.iter().any(|name| {
        *name == function
            || formula.match_indices(&format!("{name}(")).any(|(at, _)| {
                at == 0 || !formula.as_bytes()[at - 1].is_ascii_alphanumeric() && formula.as_bytes()[at - 1] != b'.'
            })
    })
}

/// The stack each thread that evaluates a case runs on: it holds the depth Excel's own recursion
/// budget ends a LAMBDA recursion at, in an unoptimised build (calc-host's
/// `use_deep_stack_evaluation` asks for 256 MB or more).
pub(crate) const DEEP_STACK: usize = 512 << 20;

/// Runs `work` on a thread with [`DEEP_STACK`] that evaluates LAMBDA calls as deep as Excel's
/// recursion budget lets them go, so a deep recursion gets Excel's answer or its #NUM! past the
/// budget, as the application's host does, and not the 64-level refusal of a 1 MB stack.
pub(crate) fn on_a_deep_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(DEEP_STACK);
        let deep = thread
            .spawn_scoped(scope, || {
                calc_host::use_deep_stack_evaluation();
                work()
            })
            .expect("a thread with a deep stack");
        deep.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

pub fn run(args: &[String]) -> ExitCode {
    on_a_deep_stack(|| run_on_this_thread(args))
}

fn run_on_this_thread(args: &[String]) -> ExitCode {
    if args.first().is_some_and(|verb| verb == "ask") {
        return match crate::cell_ask::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("xtask cells ask: {e}\n{}", crate::cell_ask::USAGE);
                ExitCode::from(2)
            }
        };
    }
    if args.first().is_some_and(|verb| verb == "versions") {
        return match crate::cell_versions::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("xtask cells versions: {e}\n{}", crate::cell_versions::USAGE);
                ExitCode::from(2)
            }
        };
    }
    if args.first().is_some_and(|verb| verb == "book") {
        return match crate::cell_book::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("xtask cells book: {e}\n{}", crate::cell_book::USAGE);
                ExitCode::from(2)
            }
        };
    }
    if args.first().is_some_and(|verb| verb == "work") {
        return crate::cell_work::run(&args[1..]);
    }
    if args.first().is_some_and(|verb| verb == "sweep") {
        return crate::cell_work::sweep::run(&args[1..]);
    }
    match run_inner(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("xtask cells: {e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Agreement on a rejected Formula2 assignment is useful evidence of entry
/// rules, but supplies no worksheet result to count as a match (dc-mlhgn).
fn refused_answer(answer: &Value) -> bool {
    answer["value"]
        .as_str()
        .is_some_and(|v| v == "entry:refused" || v.starts_with("fault:"))
}

/// Excel did not finish the case within the limit its route gave it (an answered case
/// `{"outcome": "no-answer", "limit_seconds": N}`, tools/excel-session/cell-context-limited.ps1).
/// Neither a match nor a mismatch: it is counted on its own, with our answer beside it.
fn no_answer(answer: &Value) -> bool {
    answer["outcome"].as_str() == Some("no-answer")
}

/// Excel's process ended during the case without the route's deadline (an answered case
/// `{"outcome": "excel-ended", "detail": ...}`, from the same route): counted on its own too.
fn excel_ended(answer: &Value) -> bool {
    answer["outcome"].as_str() == Some("excel-ended")
}

/// Excel left the calculation pending after a full calculation, so its cell holds no value Excel
/// worked out (`{"outcome": "not-calculated", ...}`, tools/excel-session/cell-context-job.ps1):
/// counted on its own, never compared.
fn not_calculated(answer: &Value) -> bool {
    answer["outcome"].as_str() == Some("not-calculated")
}

/// Excel answered the cell but the service did not read its spill back (`{"spill": {"unread":
/// "spill-larger-than-the-bound"}}`: a case spill past the service's 64-row bound, dc-c6431). The
/// spill Excel made is not measured: counted on its own, never compared, never read as no spill.
pub(crate) fn spill_unread(answer: &Value) -> bool {
    answer["spill"]["unread"].is_string()
}

/// Excel could not hold the layout as written.
fn held_no_layout(answer: &Value) -> bool {
    answer["value"].as_str().is_some_and(|v| v.starts_with("unread:"))
}

fn run_inner(args: &[String]) -> Result<ExitCode, String> {
    let (verb, family, report, functions) = parse(args)?;
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    if verb == "predict" {
        // The en-ZA profile of this repository's Excel host (dc-7ofm), or the profile and clock a
        // set records (capture_provenance, as an answered set does); a prediction is not a verdict.
        let host = calc_host::FormatProfile::for_culture("en-ZA")
            .and_then(|p| p.with_separators(".", " "));
        for (path, set) in read_sets(&ws.root.join(CASES), family.as_deref())? {
            let locale = recorded_locale(&set).or(host);
            let clock = recorded_clock(&set);
            for case in set["cases"].as_array().into_iter().flatten() {
                let answer = evaluate(&resolved(&set, case), locale, clock).unwrap_or_else(
                    |e| json!({"value": format!("fault:Layout:{e}"), "spill": null}),
                );
                println!(
                    "{}\t{}\t{}\t{}",
                    path.file_name().unwrap().to_string_lossy(),
                    case["id"].as_str().unwrap_or("?"),
                    case["formula"].as_str().unwrap_or("?"),
                    answer
                );
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    let answers = legacy_root(&ws.root)
        .path
        .join(crate::evidence::CHECKOUT)
        .join(ANSWERS);
    let cases = read_sets(&ws.root.join(CASES), family.as_deref())?;
    let answered = read_sets(&answers, family.as_deref())?;
    // function -> (cases, matched, mismatched, refused, awaiting answer, no answer from Excel, Excel
    // ended, not calculated by Excel, Excel's spill not read back)
    let mut counts: BTreeMap<String, [usize; 9]> = BTreeMap::new();
    let mut differences = Vec::new();
    let mut by_id: BTreeMap<String, (Value, Option<calc_host::FormatProfile>, Option<f64>)> =
        BTreeMap::new();
    for (_, set) in &answered {
        let locale = recorded_locale(set);
        let clock = recorded_clock(set);
        for case in set["cases"].as_array().into_iter().flatten() {
            if let Some(id) = case["id"].as_str() {
                by_id.insert(
                    format!("{}/{id}", set["family"].as_str().unwrap_or("")),
                    (resolved(set, case), locale, clock),
                );
            }
        }
    }
    // The answered case of each case that is evaluated, and our answer to it, on several threads.
    let key = |set: &Value, case: &Value| {
        format!(
            "{}/{}",
            set["family"].as_str().unwrap_or(""),
            case["id"].as_str().unwrap_or("")
        )
    };
    let all = cases.iter().flat_map(|(_, set)| {
        set["cases"].as_array().into_iter().flatten().map(move |case| (set, case))
    });
    let judged: Vec<(&Value, &Value)> = all.filter(|(_, case)| judged(&functions, case)).collect();
    let mut ours = crate::cell_ask::in_parallel(judged.len(), |i| {
        let (set, case) = judged[i];
        let (excel, locale, clock) = by_id.get(&key(set, case))?;
        // The answered case is judged as Excel saw it: its own layout, as recorded.
        if excel["layout_sha"] != case["layout_sha"] || held_no_layout(&excel["answer"]) {
            return None;
        }
        let fault = |e| json!({"value": format!("fault:Layout:{e}"), "spill": null});
        Some(evaluate(excel, *locale, *clock).unwrap_or_else(fault))
    });
    for (i, (set, case)) in judged.iter().enumerate() {
        let function = case["function"].as_str().unwrap_or("?").to_owned();
        let entry = counts.entry(function.clone()).or_default();
        entry[0] += 1;
        let key = key(set, case);
        let Some((excel, ..)) = by_id.get(&key) else {
            entry[4] += 1;
            continue;
        };
        if excel["layout_sha"] != case["layout_sha"] {
            entry[4] += 1;
            continue;
        }
        // Excel could not hold the layout as written: a failure that no calculation fixes.
        let Some(ours) = ours[i].take() else {
            entry[3] += 1;
            differences.push(json!({"id": key, "function": function, "excel": excel["answer"], "dna_calc": null}));
            continue;
        };
        let theirs = &excel["answer"];
        if no_answer(theirs)
            || excel_ended(theirs)
            || not_calculated(theirs)
            || spill_unread(theirs)
        {
            entry[if no_answer(theirs) {
                5
            } else if excel_ended(theirs) {
                6
            } else if not_calculated(theirs) {
                7
            } else {
                8
            }] += 1;
            differences.push(json!({"id": key, "function": function, "formula": excel["formula"], "at": excel["at"], "excel": theirs, "dna_calc": ours}));
            continue;
        }
        let refused = refused_answer(&ours) || refused_answer(theirs);
        if !refused && ours == *theirs {
            entry[1] += 1;
        } else {
            entry[if refused { 3 } else { 2 }] += 1;
            differences.push(json!({"id": key, "function": function, "formula": excel["formula"], "at": excel["at"], "excel": theirs, "dna_calc": ours}));
        }
    }
    let mut totals = [0usize; 9];
    for (function, c) in &counts {
        println!(
            "xtask cells: {function:<14} {:>6} cases {:>6} matched {:>5} mismatched {:>5} refused \
             {:>6} awaiting an Excel answer {:>4} no answer from Excel {:>4} Excel ended \
             {:>4} not calculated by Excel {:>4} spill not read back",
            c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7], c[8]
        );
        for (t, v) in totals.iter_mut().zip(c) {
            *t += v;
        }
    }
    println!(
        "xtask cells: {} of {} cases matched; failed {} (mismatched {}, refused {}, awaiting an \
         Excel answer {}); no answer from Excel within its limit {}; Excel ended {}; not \
         calculated by Excel {}; Excel's spill not read back {}",
        totals[1],
        totals[0],
        totals[2] + totals[3] + totals[4],
        totals[2],
        totals[3],
        totals[4],
        totals[5],
        totals[6],
        totals[7],
        totals[8]
    );
    if let Some(path) = report {
        let functions: Vec<Value> = counts
            .iter()
            .map(|(f, c)| {
                json!({"function": f, "cases": c[0], "matched": c[1], "mismatched": c[2],
                    "refused": c[3], "awaiting": c[4], "no_answer": c[5], "excel_ended": c[6],
                    "not_calculated": c[7], "spill_unread": c[8]})
            })
            .collect();
        let doc = json!({"format": "dnacalc-cell-context-report/1", "functions": functions, "differences": differences});
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a1_addresses_read_as_excel_writes_them() {
        assert_eq!(a1("A1"), Some((1, 1)));
        assert_eq!(a1("$AB$12"), Some((12, 28)));
        assert_eq!(a1("XFD1048576"), Some((1_048_576, 16_384)));
        assert_eq!(a1("XFE1"), None);
        assert_eq!(
            address("'My Sheet'!C3"),
            Some(("My Sheet".to_owned(), (3, 3)))
        );
    }

    #[test]
    fn a_case_is_calculated_as_the_excel_that_answered_it() {
        let value = |build: Value| {
            let set = json!({"capture_provenance": {"excel_build": build}, "layouts": {"d": {"sheets": [{"name": "D", "cells": {}}], "names": {}}}});
            let case = json!({"layout": "d", "at": "D!A1", "formula": "=FIELDVALUE(NA(),\"x\")"});
            evaluate(&resolved(&set, &case), None, None).unwrap()["value"].clone()
        };
        assert_eq!(value(json!("16.0.20625.20232")), "error:Field");
        assert_eq!(value(json!("20430")), "error:Field");
        assert_eq!(value(json!("16.0.20729.20116")), "error:NA");
        assert_eq!(value(json!("16.0.99999.20000")), "error:NA");
        assert_eq!(value(Value::Null), "error:NA");
    }

    #[test]
    fn an_excel_answer_that_did_not_come_is_neither_a_match_nor_a_refusal() {
        let none = json!({"outcome": "no-answer", "limit_seconds": 120});
        assert!(no_answer(&none));
        assert!(!refused_answer(&none));
        assert!(!no_answer(&json!({"value": "0x4008000000000000", "spill": null})));
        assert!(!no_answer(&json!({"value": "entry:refused", "spill": null})));
        let ended = json!({"outcome": "excel-ended", "detail": "COMException (0x800706BA)"});
        assert!(excel_ended(&ended) && !no_answer(&ended) && !refused_answer(&ended));
        assert!(!excel_ended(&none));
        let pending = json!({"outcome": "not-calculated", "calculation_state": 2, "cell_read": "0x0000000000000000"});
        assert!(not_calculated(&pending) && !no_answer(&pending) && !excel_ended(&pending) && !refused_answer(&pending));
        assert!(!not_calculated(&ended));
        let unread = json!({"value": "0x4037000000000000", "spill": {"unread": "spill-larger-than-the-bound"}});
        assert!(spill_unread(&unread) && !refused_answer(&unread) && !no_answer(&unread));
        assert!(!spill_unread(&json!({"value": "0x4037000000000000", "spill": null})));
    }

    #[test]
    fn refused_entry_is_distinct_from_a_calculated_worksheet_error() {
        let answer = |formula: &str| {
            let case = json!({
                "sheets": [{"name": "S", "cells": {}}],
                "at": "S!C4", "formula": formula
            });
            evaluate(&case, None, None).unwrap()
        };
        let refused = answer("=ROW(7)");
        assert_eq!(refused["value"], "entry:refused");
        assert!(refused_answer(&refused));
        let error = answer("=FORMULATEXT(B3)");
        assert_eq!(error["value"], "error:NA");
        assert!(!refused_answer(&error));
    }

    #[test]
    fn a_formula_that_reads_its_own_cell_answers_with_its_entry_value() {
        let answer = |formula: &str| {
            let case = json!({
                "sheets": [{"name": "S", "cells": {}}],
                "at": "S!B2", "formula": formula
            });
            evaluate(&case, None, None).unwrap()
        };
        let held = answer("=N(B2:B5)");
        assert_eq!(held["value"], "0x0000000000000000");
        assert!(!refused_answer(&held));
        let case = json!({
            "sheets": [{"name": "S", "cells": {}}],
            "probes": [{"at": "S!B2", "formula": "=N(B2:B5)"}]
        });
        assert_eq!(evaluate_probes(&case, None, None).unwrap(), [held]);
        let spill = answer("=B2:B5");
        assert_eq!(spill["value"], "0x0000000000000000");
        assert_eq!(spill["spill"].as_array().unwrap().len(), 4);
        assert!(!refused_answer(&spill));
    }

    /// Native-only: uses the cell-context judge's HostSession.
    #[test]
    fn competing_spills_use_the_recorded_entry_order() {
        // Excel 20625 (dc-mlhgn). Both spills reach I3. The second
        // anchor shows #SPILL! even when its address sorts first.
        let mut case = json!({
            "sheets": [{"name": "S", "cells": {
                "A1": "0x4040800000000000", "B1": "0x4026000000000000",
                "F3": "=INDEX(A1:D1,1,0)", "I1": "=B1:B3"
            }}],
            "at": "S!L2", "formula": "=F3"
        });
        let value = |case: &Value| evaluate(case, None, None).unwrap()["value"].clone();
        assert_eq!(value(&case), "0x4040800000000000");
        case["sheets"][0]["cell_order"] = json!(["A1", "B1", "I1", "F3"]);
        assert_eq!(value(&case), "error:Spill");
        case["formula"] = json!("=I1");
        assert_eq!(value(&case), "0x4026000000000000");
        case["sheets"][0]["cell_order"] = json!(["A1", "B1", "F3", "I1"]);
        assert_eq!(value(&case), "error:Spill");
        for bad in [json!(["A1", "B1", "F3"]), json!(["A1", "B1", "F3", "F3"])] {
            case["sheets"][0]["cell_order"] = bad;
            assert!(evaluate(&case, None, None).is_err());
        }
    }

    #[test]
    fn a_layout_is_entered_and_calculated_through_the_host_session() {
        let case = json!({
            "id": "t", "function": "ROW",
            "sheets": [{"name": "Data", "cells": {"B2": "0x4000000000000000", "B3": "=B2*3"}, "hidden_rows": [3]},
                       {"name": "Other", "cells": {}}],
            "at": "Data!D4", "formula": "=ROW(B2:B3)"
        });
        let answer = evaluate(&case, None, None).unwrap();
        assert_eq!(answer["value"], format!("0x{:016x}", 2f64.to_bits()));
        assert_eq!(
            answer["spill"],
            json!([
                [format!("0x{:016x}", 2f64.to_bits())],
                [format!("0x{:016x}", 3f64.to_bits())]
            ])
        );
        let sheet = json!({"id": "s", "function": "SHEET", "sheets": [{"name": "A", "cells": {}}, {"name": "B", "cells": {}}],
            "at": "B!A1", "formula": "=SHEET()"});
        assert_eq!(
            evaluate(&sheet, None, None).unwrap()["value"],
            format!("0x{:016x}", 2f64.to_bits())
        );
        let text = json!({"id": "f", "function": "FORMULATEXT", "sheets": [{"name": "S", "cells": {"A1": "=1+2"}}],
            "at": "S!C1", "formula": "=FORMULATEXT(A1)"});
        assert_eq!(evaluate(&text, None, None).unwrap()["value"], "text:=1+2");
    }

    #[test]
    fn a_serial_single_call_sits_in_s_a1_with_its_arguments_from_b1() {
        let one = format!("0x{:016x}", 1f64.to_bits());
        assert_eq!(serial_single("ROW", &[json!(" abc ")], None, None), one);
        assert_eq!(
            serial_single("COLUMN", &[json!(true)], None, None),
            format!("0x{:016x}", 2f64.to_bits())
        );
        // OFFSET(B1, 1, 0) reads the blank B2 below the arguments; Value2 shows it as 0.
        assert_eq!(
            serial_single(
                "OFFSET",
                &[json!("x"), json!(one), json!("0x0000000000000000")],
                None,
                None
            ),
            "0x0000000000000000"
        );
        assert_eq!(
            serial_single(
                "SUM",
                &[json!([["0x4000000000000000", "0x4008000000000000"]])],
                None,
                None
            ),
            format!("0x{:016x}", 5f64.to_bits())
        );
        assert_eq!(
            serial_single("ROW", &[json!({"error": "NA"})], Some((1, 1)), None),
            one
        );
    }

    #[test]
    fn a_range_single_call_preserves_blank_cells_in_a_worksheet_range() {
        // Excel 16.0.20527 (dc-iuwct.43): admit3-range-mixed-WRAPCOLS-0924 with F1 genuinely blank.
        let args = [
            json!({"range": [[
                "0x4051c4ec4ec4ec4f",
                "apple4",
                "0x3ff0000000000000",
                "apple4",
                null,
                "a*0",
                "0x4051c4ec4ec4ec4f"
            ]]}),
            json!("0x4014000000000000"),
            json!("pad924"),
        ];
        assert_eq!(
            range_single("WRAPCOLS", &args, Some((1, 1)), None),
            "0x4051c4ec4ec4ec4f"
        );
        // Full 5x2 spill on the same layout matches Excel's 10 cells (including [5,1] = 0).
        let spill_case = json!({
            "sheets": [
                {"name": "S", "cells": {
                    "B1": "0x4051c4ec4ec4ec4f",
                    "C1": "text:apple4",
                    "D1": "0x3ff0000000000000",
                    "E1": "text:apple4",
                    "G1": "text:a*0",
                    "H1": "0x4051c4ec4ec4ec4f",
                    "I1": "0x4014000000000000",
                    "J1": "text:pad924"
                }},
                {"name": "A"},
                {"name": "Q"}
            ],
            "names": {},
            "at": "S!A3",
            "formula": "=WRAPCOLS(B1:H1,I1,J1)"
        });
        let answer = evaluate(&spill_case, None, None).unwrap();
        assert_eq!(answer["value"], "0x4051c4ec4ec4ec4f");
        assert_eq!(
            answer["spill"],
            json!([
                ["0x4051c4ec4ec4ec4f", "text:a*0"],
                ["text:apple4", "0x4051c4ec4ec4ec4f"],
                ["0x3ff0000000000000", "text:pad924"],
                ["text:apple4", "text:pad924"],
                ["0x0000000000000000", "text:pad924"]
            ])
        );
    }

    /// Native-only: exercises the application's HostSession and workbook entry route.
    #[test]
    fn ets_text_options_are_read_before_the_unequal_history_shape() {
        let locale = calc_host::FormatProfile::for_culture("en-ZA")
            .and_then(|p| p.with_separators(".", " "));
        // Excel 16.0.20527 read these options from cells in a serial single-call layout.
        for (input, expected) in [
            ("bad", "error:Value"),
            ("1,234", "error:Value"),
            ("1", "error:NA"),
            ("25%", "error:NA"),
        ] {
            for name in ["FORECAST.ETS.STAT", "FORECAST.ETS.SEASONALITY"] {
                let formula = format!("={name}(3,{{1;2}},{{1;2}},B1)");
                let case = json!({"sheets": [{"name": "S", "cells": {"B1": format!("text:{input}")}}],
                    "names": {}, "at": "S!A1", "formula": formula});
                assert_eq!(
                    evaluate(&case, locale, None).unwrap()["value"],
                    expected,
                    "{name}, option {input:?}"
                );
            }
        }
        // Excel reads this as a date in the current year. With no recorded clock,
        // the application must not claim to have decided the shape result.
        let case = json!({"sheets": [{"name": "S", "cells": {"B1": "text:1/2"}}], "names": {},
            "at": "S!A1", "formula": "=FORECAST.ETS.STAT(3,{1;2},{1;2},B1)"});
        assert!(
            evaluate(&case, locale, None).unwrap()["value"]
                .as_str()
                .unwrap()
                .starts_with("fault:NotModeled")
        );
    }
}
