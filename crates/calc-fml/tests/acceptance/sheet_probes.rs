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
//! - `subnormal_arguments.json` (dc-hlpbw, dc-0nrwp) includes 153 financial probes from fb1
//!   (Excel 20625.20206, 2026-12-15) for DB, DDB, SYD, SLN, ISPMT and RRI. The original 620
//!   probes (2026-12-12) cover CEILING.MATH, FLOOR.MATH, CEILING.PRECISE, FLOOR.PRECISE
//!   and ISO.CEILING with a computed subnormal
//!   significance or number, GAMMA, TIME and SERIESSUM of computed subnormals, and RANDARRAY's
//!   bounds below DBL_MIN (a block of 121 RANDARRAY, GAMMA, TIME and SERIESSUM probes ran past
//!   Excel's deadline and is not held; GAMMA, TIME and SERIESSUM were asked again alone).
//! - `subnormal_distributions.json` (dc-0nrwp; 1,046 probes, the same Excel, 2026-12-12): the
//!   distribution and statistics functions at computed subnormal arguments on both sides of
//!   2^-1026 (lane fxd1). Its probes write k as a literal, which Excel reads to 15 significant
//!   digits (as the compiler does), so a 16-digit k lands a few units below k * 2^-1074.
//! - `regression_edges.json` (dc-j9k.656, dc-j9k.423, dc-qajso; 276 probes, the same Excel,
//!   2026-12-12): LINEST and TREND over two and three values with one near DBL_MAX, 2^1023 or
//!   0.9 DBL_MAX, and the beads' representative rows with SLOPE, INTERCEPT and LINEST's statistics.
//! - `xirr_guesses.json` (dc-u6870; 358 probes, the same Excel, 2026-12-12): XIRR and XNPV with
//!   guesses and rates from -0.9 to 0.5 and around 0 (to +-1e-300), over cash flows whose rate is
//!   positive or negative and the bead's fractional dates near 0, and 240 fresh rows (40 random cash flows, guesses -1e-307 to -1e-300 and 1e-305) asked after the prediction was frozen.
//! - `paired_edges.json` (dc-tq3mr; 88 probes, the same Excel, 2026-12-12): SLOPE, INTERCEPT,
//!   RSQ, PEARSON, CORREL, COVAR, COVARIANCE.P and .S, STEYX, FORECAST and FORECAST.LINEAR over
//!   pairs whose deviations or their products fall below DBL_MIN.
//! - `paired_errors.json` (dc-17g7o; 231 probes, the same Excel, 2026-12-12): the paired
//!   statistics, FORECAST, SUMXMY2 and SUMPRODUCT over error cells and array elements of each
//!   code, alone, in pairs and beside text, blank and logical pairs, and given directly.
//! - `aggregate_cancel.json` (dc-mr3nf; 72 probes, the same Excel, 2026-12-12): SUBTOTAL 1, 9,
//!   101 and 109, AGGREGATE 1 and 9 (several options), SUM and AVERAGE over the deep fuzzer's
//!   eight cancelling columns.
//! - `criteria_logical_text.json` (dc-hq44o; 250 probes, Excel 16.0.20625.20206, lane fxo4,
//!   2026-12-12): SUMIF, COUNTIF, SUMIFS, COUNTIFS, AVERAGEIF, AVERAGEIFS, MAXIFS, MINIFS and the
//!   twelve D functions over cells holding the texts TRUE, true, True, FALSE, false and =TRUE beside
//!   the logicals, against TRUE, FALSE and their texts under each operator, given directly, by
//!   reference and as arrays.
//! - `numbervalue_reading.json` (dc-j9k.539, dc-f58jt; 1,305 probes, Excel 16.0.20625.20206, lane
//!   fxo4, 2026-12-12): NUMBERVALUE over texts and separators of every kind (ASCII and other
//!   spaces, control and format characters, multi-character and empty separators, percent signs,
//!   dates) and VALUE of decimal texts where the x87 scaling of the kept digits and the correctly
//!   rounded reading differ; those that still differ are listed with their beads in
//!   `numbervalue_reading.known.tsv`.
//! - `date_time_texts.json` (dc-12ieb, dc-wz0tj; 263 probes, the same Excel, 2026-12-12):
//!   DATEVALUE, TIMEVALUE and VALUE of texts around `0 a  -`, `5 a.343`, `03400-4` and `12:30 -`;
//!   those that still differ are listed with their beads in `date_time_texts.known.tsv`.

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

/// A short form of one calculated value: a number as its bits, an array row by row.
fn short(value: &CalcValue) -> String {
    match value.core_ref() {
        CoreRef::Number(n) => format!("{:016x}", n.to_bits()),
        CoreRef::Text(t) => format!("{:?}", t.to_string_lossy()),
        CoreRef::Logical(b) => b.to_string(),
        CoreRef::Error(code) => format!("{code:?}"),
        CoreRef::Empty | CoreRef::Missing => "blank".to_owned(),
        CoreRef::Array(array) => {
            let rows: Vec<String> = (0..array.shape().rows)
                .map(|r| {
                    (0..array.shape().cols)
                        .map(|c| short(array.get(r, c).unwrap()))
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect();
            format!("{{{}}}", rows.join(";"))
        }
        CoreRef::Reference(_) => "reference".to_owned(),
    }
}

/// Excel's answer in [`short`]'s form.
fn short_excel(value: &Value, spill: &Value) -> String {
    let one = |v: &Value| match v["type"].as_str().unwrap() {
        "number" => v["bits"].as_str().unwrap().to_owned(),
        "error" => v["code"].as_str().unwrap().to_owned(),
        _ => v.to_string(),
    };
    if spill.is_null() {
        return one(value);
    }
    let rows: Vec<String> = spill["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row.as_array().unwrap().iter().map(one).collect::<Vec<_>>().join(","))
        .collect();
    format!("{{{}}}", rows.join(";"))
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
/// the probe count and the probes that differ, each as `case:cell` (the case's index in the
/// fixture and the probe's cell) and a description.
fn differing_probes(
    bytes: &[u8],
    environment: Option<calc_func::locale::CalcEnvironment>,
) -> (usize, Vec<(String, String)>) {
    let doc: Value = serde_json::from_slice(bytes).unwrap();
    let mut count = 0;
    let mut differing = Vec::new();
    for (case_index, case) in doc["cases"].as_array().unwrap().iter().enumerate() {
        let sheets = case["sheets"].as_array().unwrap();
        let names: Vec<&'static str> = sheets
            .iter()
            .map(|sheet| &*Box::leak(sheet["name"].as_str().unwrap().to_owned().into_boxed_str()))
            .collect();
        let mut book = Book::with_sheets(&names);
        book.plain_sheets();
        book.environment = environment;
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
                let calculated = match &got {
                    Ok(Ok(value)) => short(value),
                    other => format!("{other:?}"),
                };
                differing.push((
                    format!("{case_index}:{at}"),
                    format!(
                        "{case_index}:{at} {formula}: Excel {}, calculated {calculated}",
                        short_excel(&probe["value"], &probe["spill"])
                    ),
                ));
            }
        }
    }
    (count, differing)
}

/// The fixture `bytes` holds `expected` probes, and the probes that differ are exactly `known`
/// (`case:cell`, owning bead).
fn check(bytes: &[u8], expected: usize, known: &[(&str, &str)]) {
    check_in(bytes, expected, known, None);
}

/// As [`check`], calculating in `environment`.
fn check_in(
    bytes: &[u8],
    expected: usize,
    known: &[(&str, &str)],
    environment: Option<calc_func::locale::CalcEnvironment>,
) {
    let (count, differing) = differing_probes(bytes, environment);
    assert_eq!(count, expected);
    let unexpected: Vec<&String> = differing
        .iter()
        .filter(|(key, _)| !known.iter().any(|(k, _)| k == key))
        .map(|(_, line)| line)
        .collect();
    let fixed: Vec<&(&str, &str)> = known
        .iter()
        .filter(|(k, _)| !differing.iter().any(|(key, _)| key == k))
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
    check(include_bytes!("../fixtures/sheet_probes/subnormal_arguments.json"), 773, &[]);
}

pub(super) fn subnormal_distributions() {
    check(
        include_bytes!("../fixtures/sheet_probes/subnormal_distributions.json"),
        1046,
        &known(include_str!("../fixtures/sheet_probes/subnormal_distributions.known.tsv")),
    );
}

pub(super) fn regression_edges() {
    check(include_bytes!("../fixtures/sheet_probes/regression_edges.json"), 276, &[]);
}

pub(super) fn xirr_guesses() {
    check(include_bytes!("../fixtures/sheet_probes/xirr_guesses.json"), 358, &[]);
}

/// The Touchstone workers' settings: the 1900 date system, CompatibilityVersion 2, en-ZA with a
/// "." decimal and a no-break space between thousands (the env entry of the replies).
fn worker_environment() -> calc_func::locale::CalcEnvironment {
    use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
    CalcEnvironment {
        compatibility_version: 2,
        profile: FormatProfile::for_culture("en-ZA").and_then(|p| p.with_separators(".", "\u{a0}")),
        ..CalcEnvironment::dates(DateSystem::System1900)
    }
}

/// The probes of a fixture that still differ, from its `.known.tsv` (`case:cell`, owning bead,
/// then notes).
fn known(text: &'static str) -> Vec<(&'static str, &'static str)> {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let mut fields = line.split('\t');
            (fields.next().unwrap(), fields.next().unwrap())
        })
        .collect()
}

pub(super) fn date_time_texts() {
    check_in(
        include_bytes!("../fixtures/sheet_probes/date_time_texts.json"),
        263,
        &known(include_str!("../fixtures/sheet_probes/date_time_texts.known.tsv")),
        Some(worker_environment()),
    );
}

pub(super) fn spaced_date_fractions() {
    // The texts without a year are in the year of the worker's clock (asked 2026-12-12).
    let asked = calc_func::locale::CalcEnvironment { now: Some(46368.5), ..worker_environment() };
    check_in(
        include_bytes!("../fixtures/sheet_probes/spaced_date_fractions.json"),
        138,
        &[],
        Some(asked),
    );
}

pub(super) fn spaced_date_fractions_2() {
    let asked = calc_func::locale::CalcEnvironment { now: Some(46368.5), ..worker_environment() };
    check_in(
        include_bytes!("../fixtures/sheet_probes/spaced_date_fractions_2.json"),
        128,
        &known(include_str!("../fixtures/sheet_probes/spaced_date_fractions_2.known.tsv")),
        Some(asked),
    );
}

pub(super) fn spaced_date_fractions_3() {
    let asked = calc_func::locale::CalcEnvironment { now: Some(46368.5), ..worker_environment() };
    check_in(
        include_bytes!("../fixtures/sheet_probes/spaced_date_fractions_3.json"),
        94,
        &known(include_str!("../fixtures/sheet_probes/spaced_date_fractions_3.known.tsv")),
        Some(asked),
    );
}

pub(super) fn spaced_date_fractions_4() {
    let asked = calc_func::locale::CalcEnvironment { now: Some(46368.5), ..worker_environment() };
    check_in(
        include_bytes!("../fixtures/sheet_probes/spaced_date_fractions_4.json"),
        42,
        &[],
        Some(asked),
    );
}

pub(super) fn matrix_edges() {
    check(include_bytes!("../fixtures/sheet_probes/matrix_edges.json"), 42, &[]);
}

pub(super) fn regex_syntax() {
    check(include_bytes!("../fixtures/sheet_probes/regex_syntax.json"), 60, &[]);
}

pub(super) fn mode_direct() {
    check(include_bytes!("../fixtures/sheet_probes/mode_direct.json"), 81, &[]);
}

pub(super) fn function_values() {
    check(include_bytes!("../fixtures/sheet_probes/function_values.json"), 49, &[]);
}

pub(super) fn paired_edges() {
    check(include_bytes!("../fixtures/sheet_probes/paired_edges.json"), 88, &[]);
}

pub(super) fn aggregate_cancel() {
    check(include_bytes!("../fixtures/sheet_probes/aggregate_cancel.json"), 72, &[]);
}

pub(super) fn paired_errors() {
    check(include_bytes!("../fixtures/sheet_probes/paired_errors.json"), 231, &[]);
}

pub(super) fn criteria_logical_text() {
    check(include_bytes!("../fixtures/sheet_probes/criteria_logical_text.json"), 250, &[]);
}

pub(super) fn numbervalue_reading() {
    // The dates without a year are in the year of the worker's clock (asked 2026-12-12).
    let asked = calc_func::locale::CalcEnvironment { now: Some(46368.5), ..worker_environment() };
    check_in(
        include_bytes!("../fixtures/sheet_probes/numbervalue_reading.json"),
        1305,
        &known(include_str!("../fixtures/sheet_probes/numbervalue_reading.known.tsv")),
        Some(asked),
    );
}
