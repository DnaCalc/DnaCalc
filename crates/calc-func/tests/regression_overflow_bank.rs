#[path = "f1_support/mod.rs"]
#[allow(dead_code)]
mod f1_support;
#[allow(unused_imports)]
use f1_support::*;
use calc_func::value::{CalcValue, CoreValue};

fn cell(s: &str) -> CalcValue {
    if let Some(h) = s.strip_prefix("0x") { n(f64::from_bits(u64::from_str_radix(h, 16).unwrap())) } else { panic!("{s}") }
}
fn arg(s: &str) -> CalcValue {
    if let Some(v) = s.strip_prefix("bool:") { return b(v == "TRUE"); }
    let j: serde_json::Value = serde_json::from_str(s.strip_prefix("array:").unwrap()).unwrap();
    let rows: Vec<Vec<CalcValue>> = j.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|c| cell(c.as_str().unwrap())).collect()).collect();
    arr_values(rows)
}
fn show(v: &CalcValue) -> String {
    match v.core() {
        CoreValue::Number(x) => format!("0x{:016x}", x.to_bits()),
        other => format!("{other:?}"),
    }
}
/// Excel 16.0.20625 (ww29 lx1, dc-l9usf, dc-j9k.609, dc-j9k.610): LINEST fits predictors whose
/// squares overflow; every overflowing stage of the QR, the back substitution and the statistics
/// is replaced by zero. 35 recorded answers, bit for bit (`#N/A`/`#NUM!` by name).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_fits_overflowing_predictors() {
    let d: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/regression-overflow-ww29-LINEST.json")).unwrap();
    let mut failures = vec![];
    for w in d["witnesses"].as_array().unwrap() {
        let args: Vec<CalcValue> = w["args"].as_array().unwrap().iter().map(|a| arg(a.as_str().unwrap())).collect();
        let value = call("LINEST", args).unwrap();
        let CoreValue::Array(a) = value.core() else { panic!() };
        let cells: Vec<String> = a
            .iter_row_major()
            .map(|c| match c.as_error() { Some(e) => format!("{e:?}"), None => show(c) })
            .collect();
        let exp: serde_json::Value =
            serde_json::from_str(w["expected_bits"].as_str().unwrap().strip_prefix("array:").unwrap()).unwrap();
        let expected: Vec<&str> =
            exp.as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap()).map(|c| c.as_str().unwrap()).collect();
        let same = expected.len() == cells.len()
            && expected.iter().zip(&cells).all(|(e, g)| match *e {
                "#N/A" => g == "NA",
                "#NUM!" => g == "Num",
                _ => g == e,
            });
        if !same {
            failures.push(w["id"].as_str().unwrap().to_string());
        }
    }
    assert!(failures.is_empty(), "differ from Excel: {failures:?}");
}

/// dc-l9usf's frozen TREND case (sweep vb1-TREND-00010, Excel 16.0.20625): a DBL_MAX predictor
/// with a constant gives the same mean in all seven cells instead of seven #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_fits_an_overflowing_predictor() {
    let bits = |rows: &[u64]| arr_values(rows.iter().map(|b| vec![n(f64::from_bits(*b))]).collect());
    let y = bits(&[
        0x433f_ffff_ffff_ffff, 0x4024_0000_0000_0000, 0x4024_0000_0000_0000, 0x7fef_ffff_ffff_ffff,
        0x3fb9_9999_9999_999a, 0, 0x4202_a05f_2000_0000,
    ]);
    let x = bits(&[
        0xbddb_7cdf_d9d7_bdbb, 0xc000_0000_0000_0000, 0x3f84_7ae1_47ae_147b, 0x7fef_ffff_ffff_ffff,
        0x41c0_0000_0000_0000, 0x8031_fa18_2c40_c60d, 0x4340_0000_0000_0000,
    ]);
    let value = call("TREND", vec![y, x]).unwrap();
    let CoreValue::Array(a) = value.core() else { panic!("{value:?}") };
    let cells: Vec<String> = a.iter_row_major().map(show).collect();
    assert_eq!(cells, vec!["0x7fc2492492492492".to_string(); 7]);
}

/// The two fuzz clusters dc-j9k.609 and dc-j9k.610 (Excel 16.0.20625: slope 0, intercept the mean of y).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_fuzz_clusters_with_a_dbl_max_predictor() {
    let col_bits = |rows: &[u64]| arr_values(rows.iter().map(|b| vec![n(f64::from_bits(*b))]).collect());
    let cases = [
        (
            vec![0xc202a05f20000000, 0x4000000000000000, 0x3fe0000000000000, 0x3d719799812dea11, 0xbfb999999999999a, 0x4024000000000000],
            vec![0xbf50624dd2f1a9fc, 0x4059000000000000, 0x7fefffffffffffff, 0x4260000000000000, 0x4000000000000000, 0x4000000000000000],
            Some(0x4330000000000002u64),
            0xc1d8d5d42a266667u64,
        ),
        (
            vec![0xc260000000000000, 0x4202a05f20000000, 0x4059000000000000, 0x4076800000000000, 0x3f1a36e2eb1c432d, 0xbfb999999999999a],
            vec![0xbfe0000000000000, 0xffefffffffffffff, 0x4202a05f20000000, 0xbddb7cdfd9d7bdbb, 0x3ddb7cdfd9d7bdbb, 0x3ddb7cdfd9d7bdbb],
            None,
            0xc234f1fe045e0443,
        ),
    ];
    for (y, x, flag, intercept) in cases {
        let mut args = vec![col_bits(&y), col_bits(&x)];
        if let Some(bits) = flag {
            args.push(n(f64::from_bits(bits)));
        }
        let (rows, cols, cells) = array(call("LINEST", args));
        assert_eq!((rows, cols), (1, 2));
        assert_eq!([cells[0].to_bits(), cells[1].to_bits()], [0, intercept]);
    }
}
