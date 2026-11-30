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

/// dc-j9k.656/657/658 (fuzz seed 2091803488651766573, Excel 16.0.20625): TREND of columns holding DBL_MAX
/// and tiny values answers numbers, not #NUM!. Each case: known_y, known_x (None = default), expected cells.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_fuzz_clusters_with_dbl_max_cells() {
    let col = |rows: &[u64]| arr_values(rows.iter().map(|b| vec![n(f64::from_bits(*b))]).collect());
    let cases: Vec<(Vec<Vec<u64>>, Vec<u64>)> = vec![
        (
            vec![vec![0x4330000000000000, 0x3cd203af9ee75616, 0x7fefffffffffffff, 0x4260000000000000, 0x2b2bff2ee48e0530, 0x7e37e43c88007598]],
            vec![0xffa07040719aadca, 0xff93b9e6eeb99d59, 0xff7a4d33e8f77c78, 0x7f7a4d33e8f77c78, 0x7f93b9e6eeb99d58, 0x7fa07040719aadca],
        ),
        (
            vec![
                vec![0xbf50624dd2f1a92d, 0x3d719799812dea11, 0x4059000000000000],
                vec![0xbfe0000000000000, 0x4076800000000000, 0x7e37e43c8800759c],
            ],
            vec![0x4040aa9fbe76c8e3; 3],
        ),
        (
            vec![
                vec![0xffefffffffffffff, 0x4059000000000000, 0xc000000000000000, 0x7e37e43c8800759c, 0x4059000000000000, 0x4340000000000000, 0x3f50624dd2f1a9fc],
                vec![0x7fefffffffffffff, 0x54b249ad2594c37d, 0x3d719799812dea11, 0xab2bff2ee48e0530, 0x0010000000000000, 0x0031fa182c40c60d, 0x3fb999999999999a],
                vec![0xc340000000000000, 0x3ddb7cdfd9d7bdbb, 0x2b2bff2ee48e0530, 0x4000000000000000, 0x0010000000000000, 0x3fb999999999999a, 0x4340000000000000],
            ],
            vec![0xffc24924909444d1; 7],
        ),
    ];
    let mut bad = vec![];
    for (i, (args, expected)) in cases.iter().enumerate() {
        let a: Vec<CalcValue> = args.iter().map(|c| col(c)).collect();
        let value = call("TREND", a).unwrap();
        let CoreValue::Array(arr) = value.core() else { panic!("{value:?}") };
        let cells: Vec<String> = arr.iter_row_major().map(|c| match c.as_error() { Some(e) => format!("{e:?}"), None => show(c) }).collect();
        let want: Vec<String> = expected.iter().map(|b| format!("0x{b:016x}")).collect();
        if cells != want {
            bad.push((i, cells, want));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
