//! dc-b1l: the 156 Formula/Formula2/Value2 rows Excel 16.0.20625.20108 (AMD Ryzen 7 4800H,
//! Windows) measured on 2026-11-24 for the conditional-aggregate family (COUNTIF, SUMIF,
//! AVERAGEIF, COUNTIFS, SUMIFS, AVERAGEIFS, MAXIFS, MINIFS), each entered through `Range.Formula`
//! (a legacy formula) at a formula's root, below SUM and below SUMPRODUCT, with a range or an
//! array at a criterion. Each row is evaluated here at the cell Excel had it, over the data the
//! workbook held, through `calc_fml::evaluate`, and compared by bits with Excel's `Value2`.
//! The rows are `tests/fixtures/ww28_criteria/criteria.json` (SHA-256 of the recovered file in
//! `~/codex-runs/lng1/inputs/ww28-ww13-criteria/SHA256SUMS.txt`).

use super::l1::Book;
use calc_func::value::{CalcValue, CoreRef, WorksheetErrorCode as W};

/// Excel's `Range.Value2` error numbers as the capture recorded them.
fn error_of(code: &str) -> W {
    match code {
        "-2146826281" => W::Div0,
        "-2146826273" => W::Value,
        "-2146826246" => W::NA,
        "-2146826252" => W::Num,
        other => panic!("an error number the rows do not hold: {other}"),
    }
}

fn expected(value: &str) -> CalcValue {
    match value.strip_prefix("error:") {
        Some(code) => CalcValue::error(error_of(code)),
        None => CalcValue::number(f64::from_bits(
            u64::from_str_radix(value.strip_prefix("0x").expect("hex bits"), 16).unwrap(),
        )),
    }
}

fn same(got: &CalcValue, want: &CalcValue) -> bool {
    match (got.core_ref(), want.core_ref()) {
        (CoreRef::Number(a), CoreRef::Number(b)) => a.to_bits() == b.to_bits(),
        (CoreRef::Error(a), CoreRef::Error(b)) => a == b,
        _ => false,
    }
}

/// Every row's formula, entered as Excel was given it, calculates to Excel's value. Returns the
/// rows that differ, as `(function, context, formula, cell)`.
fn differing_rows() -> (usize, Vec<String>) {
    let doc: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../fixtures/ww28_criteria/criteria.json"
    ))
    .unwrap();
    let mut book = Book::new();
    for (address, bits) in doc["inputs"].as_object().unwrap() {
        let bits = u64::from_str_radix(bits.as_str().unwrap().strip_prefix("0x").unwrap(), 16)
            .unwrap();
        book.number(address, f64::from_bits(bits));
    }
    let rows = doc["rows"].as_array().unwrap();
    let mut differing = Vec::new();
    for row in rows {
        let field = |name: &str| row[name].as_str().unwrap();
        let want = expected(field("value"));
        let got = book.legacy_at(field("formula"), field("cell"));
        if !same(&got, &want) {
            differing.push(format!(
                "{} {} {} {}: Excel {want:?}, calculated {got:?}",
                field("function"),
                field("context"),
                field("sheet"),
                field("formula"),
            ));
        }
    }
    (rows.len(), differing)
}

pub(super) fn legacy_criteria_rows() {
    let (count, differing) = differing_rows();
    assert_eq!(count, 156);
    assert!(
        differing.is_empty(),
        "{} of {count} rows differ from Excel:\n{}",
        differing.len(),
        differing.join("\n")
    );
}
