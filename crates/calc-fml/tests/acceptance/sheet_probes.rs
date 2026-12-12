//! Touchstone sheet-case probes replayed through `calc_fml::evaluate`. Each fixture in
//! `tests/fixtures/sheet_probes/` holds the cells and probe formulas of one or more Touchstone
//! sheet cases (`_CASE`, Formula2 entry into a workbook holding those cells, lane fxo3 on
//! dna-koderbot; the raw replies are kept at dna-koderbot:~/codex-runs/fxo3/probes) and the cell
//! Excel showed for each: its value, or the array it spilled. Each probe is evaluated here at the
//! cell Excel had it, over the same cells, and compared with that cell. A blank result shows as 0
//! in Excel's cell; ISBLANK and `&"x"` probes among the rows say which results are blank. A probe
//! that still differs is listed with the bead that owns it; any other difference fails.
//!
//! - `lookup_arrays.json` (dc-sm6hg, dc-om0ag, dc-30rkz; 217 probes, Excel 16.0.20625.20174, AMD
//!   Ryzen 7 4800H, 2026-12-12): MATCH, VLOOKUP and HLOOKUP given an array (or, for VLOOKUP and
//!   HLOOKUP, a reference of several cells) as match_type or index; LOOKUP given a result
//!   reference shorter than the position it finds; TRIMRANGE over the 45 ranges of the fnb
//!   bank's misses, read as the whole spill.
//! - `variance_edges.json` (dc-9k8rt; 846 probes, the same Excel, 2026-12-12): the sample and
//!   population variance and deviation forms, SKEW, SKEW.P, KURT, DEVSQ, AVEDEV, SUMSQ and the
//!   D-functions over one to four values, one of them near sqrt(DBL_MAX), 1e200 or DBL_MAX.
//! - `subnormal_arguments.json` (dc-hlpbw; 560 probes, the same Excel, 2026-12-12): CEILING.MATH,
//!   FLOOR.MATH, CEILING.PRECISE, FLOOR.PRECISE and ISO.CEILING with a computed subnormal
//!   significance or number, GAMMA, TIME and SERIESSUM of computed subnormals, and RANDARRAY's
//!   bounds below DBL_MIN (a block of 121 RANDARRAY, GAMMA, TIME and SERIESSUM probes ran past
//!   Excel's deadline and is not held; GAMMA, TIME and SERIESSUM were asked again alone).

use super::l1::Book;
use calc_func::value::{CalcValue, CoreRef, WorksheetErrorCode as W};
use serde_json::Value;

fn error_of(code: &str) -> W {
    match code {
        "#NULL!" => W::Null,
        "#DIV/0!" => W::Div0,
        "#VALUE!" => W::Value,
        "#REF!" => W::Ref,
        "#NAME?" => W::Name,
        "#NUM!" => W::Num,
        "#N/A" => W::NA,
        "#SPILL!" => W::Spill,
        "#CALC!" => W::Calc,
        other => panic!("an error the replies do not hold: {other}"),
    }
}

/// A typed Touchstone value as a CalcValue.
fn typed(value: &Value) -> CalcValue {
    match value["type"].as_str().unwrap() {
        "number" => CalcValue::number(f64::from_bits(
            u64::from_str_radix(value["bits"].as_str().unwrap(), 16).unwrap(),
        )),
        "text" => super::l1::t(value["value"].as_str().unwrap()),
        "boolean" => CalcValue::logical(value["value"].as_bool().unwrap()),
        "error" => CalcValue::error(error_of(value["code"].as_str().unwrap())),
        other => panic!("a value type the replies do not hold: {other}"),
    }
}

/// Whether `got`, one value of a calculated result, shows as Excel's cell `want` does: a blank
/// shows as 0.
fn shows_as(got: &CalcValue, want: &CalcValue) -> bool {
    match (got.core_ref(), want.core_ref()) {
        (CoreRef::Number(a), CoreRef::Number(b)) => a.to_bits() == b.to_bits(),
        (CoreRef::Empty | CoreRef::Missing, CoreRef::Number(b)) => b.to_bits() == 0,
        (CoreRef::Text(a), CoreRef::Text(b)) => a == b,
        (CoreRef::Logical(a), CoreRef::Logical(b)) => a == b,
        (CoreRef::Error(a), CoreRef::Error(b)) => a == b,
        _ => false,
    }
}

/// Whether the calculated `got` shows as Excel's answer: the spilled array when there is one,
/// else the cell's value (a one-element array shows its element).
fn matches(got: &CalcValue, value: &Value, spill: &Value) -> bool {
    if spill.is_null() {
        return match got.as_array() {
            Some(array) if array.shape().rows == 1 && array.shape().cols == 1 => {
                shows_as(array.get(0, 0).unwrap(), &typed(value))
            }
            Some(_) => false,
            None => shows_as(got, &typed(value)),
        };
    }
    let Some(array) = got.as_array() else {
        return false;
    };
    let rows = spill["values"].as_array().unwrap();
    array.shape().rows == rows.len()
        && rows.iter().enumerate().all(|(r, row)| {
            let row = row.as_array().unwrap();
            array.shape().cols == row.len()
                && row
                    .iter()
                    .enumerate()
                    .all(|(c, want)| shows_as(array.get(r, c).unwrap(), &typed(want)))
        })
}

/// A random stream that always draws 0.5.
struct Half;

impl calc_fml::RandomSource for Half {
    fn next_unit(&mut self) -> f64 {
        0.5
    }
}

/// Every probe of every case of the fixture `bytes`, evaluated over its case's cells. Returns
/// the probe count and the probes that differ, each as its formula and a description.
fn differing_probes(bytes: &[u8]) -> (usize, Vec<(String, String)>) {
    let doc: Value = serde_json::from_slice(bytes).unwrap();
    let mut count = 0;
    let mut differing = Vec::new();
    for case in doc["cases"].as_array().unwrap() {
        let sheets = case["sheets"].as_array().unwrap();
        let names: Vec<&'static str> = sheets
            .iter()
            .map(|sheet| &*Box::leak(sheet["name"].as_str().unwrap().to_owned().into_boxed_str()))
            .collect();
        let mut book = Book::with_sheets(&names);
        for (sheet, name) in sheets.iter().zip(&names) {
            for (address, cell) in sheet["cells"].as_object().unwrap() {
                book.set(&format!("{name}!{address}"), typed(cell));
            }
        }
        for probe in case["probes"].as_array().unwrap() {
            count += 1;
            let formula = probe["formula"].as_str().unwrap();
            let at = probe["at"].as_str().unwrap();
            // RANDARRAY's probes ask only for answers no draw changes (a bound equal to the
            // other, a draw times 0); the stream draws 0.5.
            let got = book.eval_drawing(calc_fml::FormulaForm::Dynamic, formula, at, Some(&mut Half));
            let same = matches!(&got, Ok(Ok(value)) if matches(value, &probe["value"], &probe["spill"]));
            if !same {
                differing.push((
                    formula.to_owned(),
                    format!("{at} {formula}: Excel {} {}, calculated {got:?}", probe["value"], probe["spill"]),
                ));
            }
        }
    }
    (count, differing)
}

/// The fixture `bytes` holds `expected` probes, and the probes that differ are exactly `known`
/// (formula, owning bead).
fn check(bytes: &[u8], expected: usize, known: &[(&str, &str)]) {
    let (count, differing) = differing_probes(bytes);
    assert_eq!(count, expected);
    let unexpected: Vec<&String> = differing
        .iter()
        .filter(|(formula, _)| !known.iter().any(|(k, _)| k == formula))
        .map(|(_, line)| line)
        .collect();
    let fixed: Vec<&(&str, &str)> = known
        .iter()
        .filter(|(k, _)| !differing.iter().any(|(formula, _)| formula == k))
        .collect();
    assert!(
        unexpected.is_empty() && fixed.is_empty(),
        "{} of {count} probes differ from Excel unexpectedly:\n{}\nlisted as differing but now matching: {fixed:?}",
        unexpected.len(),
        unexpected.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n")
    );
}

pub(super) fn lookup_arrays() {
    check(include_bytes!("../fixtures/sheet_probes/lookup_arrays.json"), 217, &[]);
}

pub(super) fn variance_edges() {
    check(include_bytes!("../fixtures/sheet_probes/variance_edges.json"), 846, &[]);
}

pub(super) fn subnormal_arguments() {
    check(include_bytes!("../fixtures/sheet_probes/subnormal_arguments.json"), 560, &[]);
}
