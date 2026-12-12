//! dc-sm6hg and dc-om0ag: MATCH, VLOOKUP and HLOOKUP given an array (or, for VLOOKUP and
//! HLOOKUP, a reference of several cells) as match_type or index, and LOOKUP given a result
//! reference shorter than the position it finds. Excel 16.0.20625.20174 (AMD Ryzen 7 4800H,
//! Windows) answered 172 probe formulas in four Touchstone sheet cases on 2026-12-12, each entered
//! by `Range.Formula2` into a workbook holding the cells listed with it; the replies are
//! `tests/fixtures/lookup_arrays/excel.json` (the raw replies are kept at
//! dna-koderbot:~/codex-runs/fxo3/probes). Each probe is evaluated here at the cell Excel had it,
//! over the same cells, through `calc_fml::evaluate`, and compared with the cell Excel showed: its
//! value, or the array it spilled. A blank result shows as 0 in Excel's cell; the ISBLANK and
//! `&"x"` probes among the rows say which results are blank.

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

/// Every probe of every case, evaluated over its case's cells. Returns the probe count and the
/// probes that differ.
fn differing_probes() -> (usize, Vec<String>) {
    let doc: Value =
        serde_json::from_slice(include_bytes!("../fixtures/lookup_arrays/excel.json")).unwrap();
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
            let got = book.eval_in(calc_fml::FormulaForm::Dynamic, formula, at);
            let same = matches!(&got, Ok(Ok(value)) if matches(value, &probe["value"], &probe["spill"]));
            if !same {
                differing.push(format!(
                    "{at} {formula}: Excel {} {}, calculated {got:?}",
                    probe["value"], probe["spill"]
                ));
            }
        }
    }
    (count, differing)
}

pub(super) fn probes_match_excel() {
    let (count, differing) = differing_probes();
    assert_eq!(count, 172);
    assert!(
        differing.is_empty(),
        "{} of {count} probes differ from Excel:\n{}",
        differing.len(),
        differing.join("\n")
    );
}
