//! Functions that answer as the version of Excel the calculation names (docs/design/excel-versions.md).
//! Each change keeps formulas with the answers of both versions, and both are checked here.

use calc_func::locale::{CalcEnvironment, DateSystem};
use calc_func::value::{CalcValue, CoreRef, NumericMode, WorksheetErrorCode as W};
use calc_func::{EvalServices, ExcelVersion, FunctionCallScratch, Notation, PreparedArguments};

struct Given<'a>(&'a [CalcValue]);

impl PreparedArguments for Given<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        self.0[index].clone()
    }
}

fn call(name: &str, values: &[CalcValue], version: u32) -> Result<f64, W> {
    let excel_version = ExcelVersion::named(version).unwrap();
    let environment = CalcEnvironment { excel_version, ..CalcEnvironment::dates(DateSystem::System1900) };
    let mode = NumericMode::Fast;
    let value = calc_func::invoke(
        calc_func::catalogue().resolve_surface(Notation::Call, name).unwrap(),
        &mut Given(values),
        &mut EvalServices::new(&mode).with_environment(&environment),
        &mut FunctionCallScratch::new(),
    )
    .unwrap();
    match value.core_ref() {
        CoreRef::Number(number) => Ok(number),
        CoreRef::Error(error) => Err(error),
        other => panic!("{name}: {other:?}"),
    }
}

fn numbers(values: [f64; 3]) -> [CalcValue; 3] {
    values.map(CalcValue::number)
}

/// Each input of witness-differences.tsv was asked of Excel 16.0.20430 (2609), which gave a date, and of
/// 16.0.20527 (2610), which gave #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn date_takes_years_out_of_range_as_the_version_does() {
    let mut rows = 0;
    for line in include_str!("../witness-differences.tsv").lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields[0], "DATE", "another function's change needs its own test here");
        let hex = |text: &str| f64::from_bits(u64::from_str_radix(text.trim_start_matches("0x"), 16).unwrap());
        let inputs = fields[2].split('|').nth(1).unwrap().trim_matches(['[', ']']);
        let inputs: Vec<f64> = inputs.split(',').map(|text| hex(text.trim_matches('"'))).collect();
        let (older, newer) = fields[3].split_once(" | ").unwrap();
        assert!(older.contains(" on 20430/") && newer.starts_with("error:Num on 20527/"));
        let older = hex(older.split(' ').next().unwrap());
        let given = numbers(inputs.try_into().unwrap());
        assert_eq!(call("DATE", &given, 2609), Ok(older), "2609 {line}");
        assert_eq!(call("DATE", &given, 2610), Err(W::Num), "2610 {line}");
        rows += 1;
    }
    assert_eq!(rows, 5042);
    // Without a change both agree: 16.0.20430 and 16.0.20527 refuse what stays out of the calendar.
    for version in [2609, 2610] {
        assert_eq!(call("DATE", &numbers([10_000.0, 1.0, 1.0]), version), Err(W::Num));
        assert_eq!(call("DATE", &numbers([-1.0, 13.0, 1.0]), version), Ok(1.0));
    }
}

/// Excel 16.0.20625 (2611, 2026-12-19) and 16.0.20729 (2612, 2026-12-26).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fieldvalue_reads_an_error_as_its_value_from_2612() {
    let (error, text) = (CalcValue::error, CalcValue::number(1.0));
    for (given, older, newer) in [
        ([error(W::NA), text.clone()], W::Field, W::NA),
        ([error(W::Div0), text.clone()], W::Field, W::Div0),
        ([error(W::Div0), error(W::NA)], W::NA, W::NA),
        ([text.clone(), text], W::Field, W::Field),
    ] {
        assert_eq!(call("FIELDVALUE", &given, 2611), Err(older), "2611 {given:?}");
        assert_eq!(call("FIELDVALUE", &given, 2612), Err(newer), "2612 {given:?}");
    }
}
