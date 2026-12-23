//! dc-ndi (D1): the file form calc_doc writes for authored formulas, compared with what Excel
//! 16.0 build 20430 stored for the same entries (the measurements under tests/fixtures/d1/).

mod cdoc_m1_1_support;

use calc_doc::file_form;
use calc_doc::model::value::ExcelText;
use calc_doc::model::{DefinedName, FormulaText, NameScope};
use cdoc_m1_1_support::d1::fixture;
use serde_json::Value;

fn measurement(name: &str) -> Value {
    let bytes = fixture(name);
    let text = std::str::from_utf8(&bytes).expect("a measurement");
    serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("JSON")
}

fn text(formula: &str) -> FormulaText {
    FormulaText::new(ExcelText::from_utf16_code_units(
        formula.encode_utf16().collect(),
    ))
    .expect("a formula")
}

fn name(name: &str, formula: &str) -> DefinedName {
    DefinedName {
        name: name.to_owned(),
        scope: NameScope::Workbook,
        formula: formula.to_owned(),
        hidden: false,
        comment: None,
        function: false,
        vb_procedure: false,
        xlm: false,
    }
}

fn form(formula: &str, names: &[DefinedName]) -> (String, bool) {
    let form =
        file_form(&text(formula), names).unwrap_or_else(|error| panic!("{formula}: {error:?}"));
    (String::from_utf16(&form.text).unwrap(), form.dynamic)
}

fn flags(value: &Value) -> Vec<Option<bool>> {
    match value {
        Value::Array(items) => items.iter().map(Value::as_bool).collect(),
        Value::Bool(flag) => vec![Some(*flag)],
        _ => Vec::new(),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn measured_prefix_does_not_depend_on_array_shape_measurements() {
    for function in ["FORECAST.ETS", "FORECAST.ETS.CONFINT", "FORECAST.ETS.SEASONALITY", "FORECAST.ETS.STAT"] {
        let formula = format!("{function}(A1,B1,C1)");
        assert_eq!(form(&formula, &[]).0, format!("_xlfn.{formula}"));
        assert_eq!(form(&format!("_xlfn.{formula}"), &[]).0, format!("_xlfn.{formula}"));
    }
    assert_eq!(form("NOT_A_REAL_FUNCTION(A1)", &[]).0, "NOT_A_REAL_FUNCTION(A1)");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__table_matches_the_measurements() {
    let prefixes = measurement("excel-prefixes.json");
    let positions = measurement("excel-array-positions.json");
    let mut checked = 0;
    for row in prefixes["rows"].as_array().unwrap() {
        let (Some(function), Some(entered), Some(stored)) =
            (row[0].as_str(), row[1].as_str(), row[2].as_str())
        else {
            continue;
        };
        let (written, _) = form(&entered[1..], &[]);
        assert_eq!(written, stored, "{function}: the prefix Excel stored");
        checked += 1;
    }
    assert!(checked > 500, "{checked} prefixes");
    let mut entries = 0;
    for row in positions["rows"].as_array().unwrap() {
        let function = row[0].as_str().unwrap();
        let first = row[1].as_u64().unwrap() as usize;
        for (offset, base) in flags(&row[2]).into_iter().enumerate() {
            let Some(base) = base else { continue };
            let count = first + offset;
            let formula = format!("{function}({})", vec!["Z1"; count].join(","));
            assert_eq!(form(&formula, &[]).1, base, "{formula}");
            entries += 1;
        }
        let most = flags(&row[3]).len();
        for (position, flag) in flags(&row[3]).into_iter().enumerate() {
            let Some(flag) = flag else { continue };
            let mut arguments = vec!["Z1"; most];
            arguments[position] = "Z1:Z3";
            let formula = format!("{function}({})", arguments.join(","));
            assert_eq!(form(&formula, &[]).1, flag, "{formula}");
            entries += 1;
        }
    }
    assert!(entries > 1500, "{entries} entries");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__entered_formulas_match_excel() {
    let measured = measurement("excel-file-form.json");
    let names = [
        name("RangeName", "Sheet1!$A$1:$A$3"),
        name("ConstName", "5"),
    ];
    let mut checked = 0;
    for row in measured["rows"].as_array().unwrap() {
        let entered = row[0].as_str().unwrap();
        let Some(stored) = row[1].as_str() else {
            panic!("{entered}: Excel refused the entry");
        };
        let dynamic = row[2].as_str() == Some("array") && row[4].as_str().is_some();
        assert_eq!(
            form(&entered[1..], &names),
            (stored.to_owned(), dynamic),
            "{entered}"
        );
        checked += 1;
    }
    assert_eq!(checked, 70);
}

/// dc-h9u: a function named where a LAMBDA value is taken, as Excel 16.0.20527 saved each of these
/// entered through `Range.Formula2` (COM, 2026-10-30): `_xleta.` before the name and no other
/// prefix, and the formula an array only where its call makes it one: GROUPBY, PIVOTBY and
/// TRIMRANGE take their ranges as they are, so `ROWS(GROUPBY(range,...))` is an ordinary formula
/// (also measured 2026-10-30 with C1:C6, D1:D6 and E1:E6), while a comparison of a range at
/// GROUPBY's filter makes it a dynamic array.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h9u__function_values_are_written_with_xleta() {
    for (entered, stored, dynamic) in [
        (
            "GROUPBY(A101:A103,B101:B103,SUM)",
            "_xlfn.GROUPBY(A101:A103,B101:B103,_xleta.SUM)",
            true,
        ),
        (
            "BYROW(B101:C103,SUM)",
            "_xlfn.BYROW(B101:C103,_xleta.SUM)",
            true,
        ),
        (
            "BYROW(B101:C103,STDEV.S)",
            "_xlfn.BYROW(B101:C103,_xleta.STDEV.S)",
            true,
        ),
        (
            "MAP(B101:B103,ABS)",
            "_xlfn.MAP(B101:B103,_xleta.ABS)",
            true,
        ),
        (
            "GROUPBY(A101:A103,B101:B103,HSTACK(SUM,MAX))",
            "_xlfn.GROUPBY(A101:A103,B101:B103,_xlfn.HSTACK(_xleta.SUM,_xleta.MAX))",
            true,
        ),
        ("SUM", "_xleta.SUM", false),
        (
            "ROWS(GROUPBY(A101:A103,B101:B103,PERCENTOF))",
            "ROWS(_xlfn.GROUPBY(A101:A103,B101:B103,_xleta.PERCENTOF))",
            false,
        ),
        (
            "REDUCE(0,B101:B103,SUM)",
            "_xlfn.REDUCE(0,B101:B103,_xleta.SUM)",
            true,
        ),
        ("ISREF(SUM)", "ISREF(_xleta.SUM)", false),
        (
            "BYCOL(B101:C103,CONCAT)",
            "_xlfn.BYCOL(B101:C103,_xleta.CONCAT)",
            true,
        ),
        (
            "_xlfn.MAP(B1:B3,_xleta.ABS)",
            "_xlfn.MAP(B1:B3,_xleta.ABS)",
            true,
        ),
        (
            "ROWS(PIVOTBY(C1:C6,E1:E6,D1:D6,SUM))",
            "ROWS(_xlfn.PIVOTBY(C1:C6,E1:E6,D1:D6,_xleta.SUM))",
            false,
        ),
        (
            "SUM(GROUPBY(C1:C6,D1:D6,SUM,0,0))",
            "SUM(_xlfn.GROUPBY(C1:C6,D1:D6,_xleta.SUM,0,0))",
            false,
        ),
        (
            "ROWS(GROUPBY(C1:C6,D1:D6,SUM,0,0,,C1:C6=\"a\"))",
            "ROWS(_xlfn.GROUPBY(C1:C6,D1:D6,_xleta.SUM,0,0,,C1:C6=\"a\"))",
            true,
        ),
        (
            "ROWS(TRIMRANGE(C1:C20))",
            "ROWS(_xlfn.TRIMRANGE(C1:C20))",
            false,
        ),
        (
            "ROWS(GROUPBY(C1,D1,SUM))",
            "ROWS(_xlfn.GROUPBY(C1,D1,_xleta.SUM))",
            false,
        ),
    ] {
        let (text, array) = form(entered, &[]);
        assert_eq!(text, stored, "{entered}");
        assert_eq!(array, dynamic, "{entered}");
    }
}

/// dc-1yqlq: a call Excel spills is a dynamic array. Excel 16.0.20625 through Touchstone (lane
/// fxc1, 2026-12-11, Formula2; the cell-context family toolpak-ranges) spills EOMONTH and COUPDAYS
/// over an array constant at an argument where a range is #VALUE! (measured file form: not a
/// dynamic array), the .INTL weekend over a range (past the measured positions), and T over an
/// array constant, while T reads a range's first cell without spilling. The stored forms are
/// inferred from those answers, not read from a saved file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1yqlq__array_constants_at_toolpak_arguments_are_dynamic() {
    for (entered, dynamic) in [
        ("EOMONTH({40000;41000},0)", true),
        ("EOMONTH(A1:A2,0)", false),
        ("COUPDAYS(A1,B1,{2;2},D1)", true),
        ("COUPDAYS(A1,B1,C1,D2:D3)", false),
        ("WORKDAY.INTL(40000,5,E2:E3)", true),
        ("NETWORKDAYS.INTL(40000,40100,E2:E3)", true),
        ("WORKDAY.INTL(A2:A3,5,1)", false),
        ("T({0;0})", true),
        ("T(A2:A3)", false),
        ("ABS(A1:A2)", true),
        // MATCH reads a match_type range itself and spills over an array constant (sweep280,
        // Excel 16.0.20625: #N/A|2|5 over 9, 7, 5, 3, 1).
        ("MATCH(6,B1:B5,{0,-1,1})", true),
        ("MATCH(6,B1:B5,D1:D3)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). With only a row selector,
/// INDEX of an expanded rectangle spills a row, including through T
/// and ISFORMULA. Infer dynamic evaluation from the observed spills.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn index_of_an_array_can_return_a_row_with_a_literal_selector() {
    for (entered, dynamic) in [
        ("INDEX(EXPAND(A5,2,2,B1),1)", true),
        ("INDEX(EXPAND(2,2,2,10),2)", true),
        ("T(INDEX(EXPAND(A5,2,2,B1),1))", true),
        ("ISFORMULA(INDEX(EXPAND(A5,2,2,B1),1))", true),
        ("INDEX(SEQUENCE(2,3),2)", true),
        ("INDEX({1,2;3,4},1)", true),
        ("INDEX({1,2},1)", false),
        ("INDEX({1;2},1)", false),
        ("INDEX(EXPAND(A5,2,2,B1),1,1)", false),
        ("INDEX(A1:A3,1)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// Excel 16.0.20625 (sweep280 money r13 IX2, IX2B, through the cells service). With a row number
/// alone, INDEX of an array of more than one row and one column gives that row, an array of one
/// element (`=TYPE(INDEX({3;2},2))` 64), and a value parameter runs over it: WEEKNUM's week type
/// read so leaves a later WEEKNUM no week start (#NUM!), as `{2}` does. Over a row, a single
/// element, or with both numbers, INDEX gives the element (TYPE 1, the later WEEKNUM 12). Alone the
/// one-element row shows its value, so the formula keeps the legacy form there.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn index_of_a_column_array_gives_a_one_element_row() {
    for (entered, dynamic) in [
        ("0*WEEKNUM(45000,1)+0*WEEKNUM(45000,INDEX({3;2},2))+WEEKNUM(45000,99)", true),
        ("WEEKNUM(45000,INDEX({2;3},1.5))", true),
        ("WEEKNUM(45000,INDEX(LET(m,{3;2},m),2))", true),
        ("WEEKNUM(INDEX({45000;45001},1),2)", true),
        ("INDEX({3;2},2)+0", true),
        ("WEEKNUM(45000,INDEX({2,3},1))", false),
        ("WEEKNUM(45000,INDEX({2},1))", false),
        ("WEEKNUM(45000,INDEX({3;2},2,1))", false),
        ("WEEKNUM(45000,INDEX(INDEX({3;2},2),1))", false),
        ("WEEKNUM(45000,@INDEX({3;2},2))", false),
        ("INDEX({3;2},2)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// Excel 16.0.20625. INDEX of a value with a row or column number of 0 is an array the function
/// makes, so a value parameter lifts over it and the formula is a dynamic array (sweep280 whole r16
/// bx1: `=EDATE(INDEX(1,0,0),0)` #VALUE!, the dynamic answer); under a root `@` the
/// formula is legacy (cfr2 fx-fn-pxt-1: `=@EDATE(INDEX(1,0,0),0)` 1, the first element). The
/// functions that read their argument themselves and run once per element lift over it too
/// (sweep280 whole r16 bx1: `=N(INDEX(5,0,0))`, `=ISEVEN(INDEX(4,0,0))` and
/// `=QUOTIENT(INDEX(7,0,0),2)` #VALUE!; whole-r16-one-cell-box-fresh: `=ISODD(INDEX(3,0,0))`
/// #VALUE!, while cfr2 fx-fn-pxt-1's `=@ISODD(INDEX(3,0,0))` is TRUE; whole-r16-one-cell-box-fresh
/// 0026: `=EOMONTH(INDEX(45000,0,0),0)` #VALUE!). The value may be worked out (cfr2 fx-fn-e5f-2:
/// `=DELTA(INDEX(2,0,0),2)`, `=DELTA(INDEX(1+1,0,0),2)`, `=DELTA(2,INDEX(2,0,0))` and
/// `=GESTEP(INDEX(2,0,0))` #VALUE!). A unary `+` reads its cell, and IF or CHOOSE give the
/// branch they take as it is (cfr2 fx-fn-e5f-4: `=DELTA(INDEX(+A1,0,0),2)`,
/// `=DELTA(INDEX(IF(1,2),0,0),2)` and `=DELTA(INDEX(CHOOSE(1,2),0,0),2)` #VALUE!, while
/// `=DELTA(INDEX(IF(1,A1),0,0),2)`, `=DELTA(INDEX((A1),0,0),2)` and
/// `=DELTA(INDEX(LET(x,A1,x),0,0),2)` are 1).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn index_of_a_value_with_a_zero_number_is_an_array() {
    for (entered, dynamic) in [
        ("EDATE(INDEX(1,0,0),0)", true),
        ("EOMONTH(INDEX(7,0),0)", true),
        ("EOMONTH(INDEX(45000,0,0),0)", true),
        ("@EOMONTH(INDEX(45000,0,0),0)", false),
        ("@EDATE(INDEX(1,0,0),0)", false),
        ("ISODD(INDEX(3,0,0))", true),
        ("@ISODD(INDEX(3,0,0))", false),
        ("ISEVEN(INDEX(4,0,0))", true),
        ("N(INDEX(5,0,0))", true),
        ("QUOTIENT(INDEX(7,0,0),2)", true),
        ("INDEX(1,0,0)", true),
        ("DELTA(INDEX(2,0,0),2)", true),
        ("DELTA(INDEX(1+1,0,0),2)", true),
        ("DELTA(INDEX((1+1),0,0),2)", true),
        ("DELTA(INDEX(-2,0,0),2)", true),
        ("DELTA(INDEX(ABS(2),0,0),2)", true),
        ("DELTA(2,INDEX(2,0,0))", true),
        ("GESTEP(INDEX(2,0,0))", true),
        ("DELTA(INDEX(A1,0,0),2)", false),
        ("@DELTA(INDEX(1+1,0,0),2)", false),
        ("DELTA(INDEX(+A1,0,0),2)", true),
        ("DELTA(INDEX(IF(1,2),0,0),2)", true),
        ("DELTA(INDEX(CHOOSE(1,2),0,0),2)", true),
        ("DELTA(INDEX(LET(x,1+1,x),0,0),2)", true),
        ("DELTA(INDEX(IF(1,A1),0,0),2)", false),
        ("DELTA(INDEX((A1),0,0),2)", false),
        ("DELTA(INDEX(LET(x,A1,x),0,0),2)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
    // The file keeps this one's `@` (Excel 16.0.20625, asked on 2026-12-23).
    assert_eq!(form("@EDATE(INDEX(1,0,0),0)", &[]).0, "_xlfn.SINGLE(EDATE(INDEX(1,0,0),0))");
}

/// Excel 20625 (dc-mlhgn, Touchstone). A fractional INDEX selector
/// can select a whole row or column even when both arguments are present.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn index_fractional_selectors_can_spill() {
    for (entered, dynamic) in [
        ("INDEX({1,2;3,4},0.5,1)", true),
        ("INDEX(SEQUENCE(2,3),1,.5)", true),
        ("ISFORMULA(INDEX(A5:B6,0.1,0.2))", true),
        ("INDEX(A5:A6,0.5)", true),
        ("INDEX(A5:B6,1E-5,1)", true),
        // One cell, and an array formula all the same (Excel 16.0.20625: `=INDEX(S!A1:B6,2.9,1)`, asked on
        // 2026-12-23).
        ("INDEX(A5:B6,1.5,1.9)", true),
        ("INDEX(A5:B6,2.9,1)", true),
        ("INDEX(A5:A6,-1)", true),
        ("INDEX(A5:A6,2)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). LET can pass a matrix on
/// through a second binding. Both lookups can then spill an entire row.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lookups_keep_the_shape_of_a_let_result() {
    for (entered, dynamic) in [
        ("INDEX(LET(mat,{1,2;3,4},mat),1)", true),
        ("T(INDEX(LET(mat,{1,2;3,4},LET(other,mat,other)),2))", true),
        ("INDEX(LET(mat,{1;2},mat),1)", false),
        ("INDEX(LET(mat,{1,2},mat),1)", false),
        ("XLOOKUP(1,{1;2},LET(mat,A5:B6,mat))", true),
        ("XLOOKUP(2,{1;2},LET(mat,{1,2;3,4},(mat)))", true),
        ("XLOOKUP(1,{1;2},LET(mat,SEQUENCE(2,2),mat))", true),
        ("XLOOKUP(1,{1;2},LET(mat,{1;2},mat))", false),
        ("XLOOKUP(1,{1;2},LET(mat,A5:A6,mat))", false),
        ("XLOOKUP(1,{1;2},OFFSET(A5,0,0,2,2))", true),
        ("ISFORMULA(XLOOKUP(2,{1;2},EXPAND(A5,2,2,10)))", true),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). One lookup key can
/// select either a whole row or a whole column of return values.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xlookup_with_one_key_can_spill_a_vector() {
    for (entered, dynamic) in [
        ("XLOOKUP(1,{1},{1;2})", true),
        ("XLOOKUP(A1,A1:A1,A5:B5)", true),
        ("ISFORMULA(XLOOKUP(1,LET(key,{1},key),A5:A6))", true),
        ("XLOOKUP(1,SEQUENCE(1,1),{1,2})", true),
        ("XLOOKUP(A1,OFFSET(A1,0,0,1,1),A5:A7)", true),
        ("XLOOKUP(1,{1;2;3},{7;8;9})", false),
        ("XLOOKUP(1,{1,2,3},A5:C5)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// AGGREGATE runs once for each element of an array constant given as ref2 or later, so the call
/// is a dynamic array: Excel 16.0.20625 (cell-context reference-arrays, refarray-probe-102 to
/// -121) spills AGGREGATE(9,0,A1:A2,{1;2}) as #VALUE!|#VALUE! and AGGREGATE(14,0,A1:A6,{1;2}) as
/// 6|5, while AGGREGATE(9,0,A1:A2,5) and a range there (C1:C2, summed with ref1) give one value.
/// The stored forms are inferred from those answers, not read from a saved file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn aggregate_array_constants_after_ref1_are_dynamic() {
    for (entered, dynamic) in [
        ("AGGREGATE(9,0,A1:A2,{1;2})", true),
        ("AGGREGATE(14,0,A1:A6,{1;2})", true),
        ("AGGREGATE(9,0,A1:A2,5)", false),
        ("AGGREGATE(9,0,A1:A2,C1:C2)", false),
        ("AGGREGATE(14,0,A1:A6,2)", false),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__prefixed_text_is_left_as_written() {
    for written in [
        "_xlfn.XLOOKUP(1,A1:A3,B1:B3)",
        "_xlfn._xlws.FILTER(A1:A3,A1:A3>1)",
        "_xlfn.LET(_xlpm.x,1,_xlpm.x+1)",
        "SUM(_xlfn.ANCHORARRAY(E1))",
    ] {
        assert_eq!(form(written, &[]).0, written);
    }
}

/// A call's name is a built-in function's before it is a LET name's, as Excel calls it (Excel
/// 16.0.20625, sweep280 whole r15 nm2: `=LET(t,7,T(t))` is "", `=LET(abs,LAMBDA(x,x*10),abs(-5))`
/// 5, `=LET(f,LAMBDA(x,x*10),F(5))` 50), so only a call of a name no function has is written as a
/// call of the parameter. The stored forms are inferred from those answers, not read from a file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__a_call_named_as_a_function_calls_the_function() {
    for (entered, stored) in [
        ("LET(t,7,T(t))", "_xlfn.LET(_xlpm.t,7,T(_xlpm.t))"),
        ("LET(abs,LAMBDA(x,x*10),abs(-5))", "_xlfn.LET(_xlpm.abs,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*10),abs(-5))"),
        ("LET(f,LAMBDA(x,x*10),F(5))", "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*10),_xlpm.F(5))"),
    ] {
        assert_eq!(form(entered, &[]).0, stored, "{entered}");
    }
}

/// A range to add up, and the ranges of a second pair, repeat nothing: Excel's own files (AppVersion
/// 16.0300, the workbooks among the fixtures of this repository) hold these as ordinary formulas,
/// and an array of criteria as an array formula.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__a_range_to_add_up_makes_no_array_formula() {
    for (entered, dynamic) in [
        ("SUMIF(A1:A3,1,B1:B3)", false),
        ("SUMIFS(C1:C12,A1:A12,\">\"&F1,D1:D12,\">3\")", false),
        ("AVERAGEIFS(C:C,B:B,\"c\",A:A,\">50\")", false),
        ("COUNTIFS(B1:B3,\"x\",A1:A3,\">1\")", false),
        ("SUMIFS(B1:B4,A1:A4,{\"North\",\"East\",\"Missing\"})", true),
        ("SUMIFS(B1:B4,A1:A4,1,C1:C4,{1;2})", true),
        ("COUNTIFS(B1:B3,\"x\",A1:A3,A1:A2)", true),
    ] {
        assert_eq!(form(entered, &[]).1, dynamic, "{entered}");
    }
}

/// dc-rypkt: a side of a range is a column or a name, never a function's value, though columns N
/// and T are spelled as functions are.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__a_column_named_as_a_function_is_the_column() {
    for formula in [
        "SUM(Sheet1!N:N)",
        "SUM(Sheet1!T:T)",
        "SUM(Sheet1!$N:$N)",
        "SUM(N:N)",
        "SUM(T:T)",
        "SUM($N:$N)",
        "SUM(N:T)",
    ] {
        assert_eq!(form(formula, &[]), (formula.to_owned(), false), "{formula}");
    }
    for formula in ["SUM(Sheet1!N:.N)", "SUM(N:.N)", "SUM(N.:.N)", "SUM(T.:T)"] {
        let (stored, _) = form(formula, &[]);
        assert!(!stored.contains("_xleta."), "{formula}: {stored}");
    }
}

/// A selector for one cell of the formula's own row is one value, so the formula is an ordinary
/// one; more than one cell is not (dc-2gup3; Excel 16.0.20625, engine case tables).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__a_cell_of_the_own_row_is_one_value() {
    for (formula, dynamic) in [
        ("Sales[[#This Row],[Qty]]*2", false),
        ("Sales[[#This Row],[Qty]]", false),
        ("Sales[Qty]*2", true),
        ("Sales[[#This Row],[Qty]:[Price]]*2", true),
    ] {
        assert_eq!(form(formula, &[]).1, dynamic, "{formula}");
    }
}

/// The save's prefix table is measured over every function Excel 16 knows; calc-func's
/// file-prefix metadata covers the functions it catalogues. Every catalogued function's prefix
/// agrees with what Excel stored for it in the measurement.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn d1_file_form__catalogue_prefixes_agree() {
    let prefixes = measurement("excel-prefixes.json");
    let stored: std::collections::BTreeMap<String, String> = prefixes["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| Some((row[0].as_str()?.to_owned(), row[2].as_str()?.to_owned())))
        .collect();
    let mut agreed = 0;
    for target in calc_func::catalogue().surfaces() {
        let Some(prefix) = target.file_prefix() else {
            continue;
        };
        let name = target.spelling();
        let Some(text) = stored.get(name) else {
            continue;
        };
        let measured = text
            .strip_suffix(&text[text.find('(').unwrap_or(text.len())..])
            .unwrap_or(text)
            .strip_suffix(name)
            .unwrap_or_else(|| panic!("{name}: {text}"));
        assert_eq!(measured, prefix.text(), "{name}");
        agreed += 1;
    }
    assert!(agreed > 100, "{agreed} catalogued functions");
}

// dc-h9u: Excel 16.0.20527 stores each trim reference as its measured function form.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trim_reference_file_forms_retain_the_measured_names() {
    for (entered, saved) in [
        ("C1.:C20", "_xlfn._TRO_LEADING(C1:C20)"),
        ("C1:.C20", "_xlfn._TRO_TRAILING(C1:C20)"),
        ("C1.:.C20", "_xlfn._TRO_ALL(C1:C20)"),
    ] {
        assert_eq!(form(entered, &[]).0, saved);
    }
}

/// Excel 20625 (dc-mlhgn) spills a row or column for these scalar
/// lookups. The dynamic form is inferred from worksheet results.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xlookup_returns_a_row_or_column_from_a_rectangle() {
    for (entered, dynamic) in [
        ("XLOOKUP(30,B1:B3,A1:B3)", true),
        ("XLOOKUP(10,A1:B1,A1:B4)", true),
        ("XLOOKUP(30,B1:B3,(A1:B3))", true),
        ("XLOOKUP(30,B1:B3,Block)", true),
        ("XLOOKUP(30,B1:B3,Data!$A$1:$B$3)", true),
        ("XLOOKUP(30,B1:B3,{1,2;3,4;5,6})", true),
        ("ISFORMULA(XLOOKUP(30,B1:B3,A1:B3))", true),
        ("XLOOKUP(50,B1:B5,A1:A5)", false),
    ] {
        let names = [name("Block", "Sheet1!$A$1:$B$3")];
        assert_eq!(form(entered, &names).1, dynamic, "{entered}");
    }
}

/// How Excel 16.0.20625 stored 266 formulas entered through `Range.Formula2` (2026-12-23): the text
/// and whether it is an array formula. The file's header says what the sheet and the names hold. The
/// formulas of `open` are still stored otherwise here, under the bead that has them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn array_form_review__stored_as_excel_stores_them() {
    let open: [(&str, &[&str]); 0] = [
    ];
    let links = [(1, "Book2.xlsx".to_owned())];
    let names = review_names();
    let bytes = fixture("excel-array-form-review.tsv");
    let table = std::str::from_utf8(&bytes).expect("a table");
    let (mut checked, mut wrong) = (0, Vec::new());
    for row in table.lines().filter(|line| !line.starts_with('#')) {
        let cells: Vec<&str> = row.split('\t').collect();
        let [entered, stored, array, ..] = cells[..] else {
            panic!("{row}")
        };
        // As entry does first: `+2` is written `2`, and `00` is written `0`.
        let tree = calc_fml::parse_formula(&format!("={entered}"));
        let typed = calc_fml::eval::canonicalize_entry_numbers(&tree);
        let typed = typed.as_deref().map_or(entered, |typed| &typed[1..]);
        let form = calc_doc::file_form_with_links(&text(typed), &names, &links)
            .unwrap_or_else(|error| panic!("{entered}: {error:?}"));
        let ours = (String::from_utf16(&form.text).unwrap(), form.dynamic);
        let agrees = ours == (stored.to_owned(), array == "true");
        checked += 1;
        if agrees == open.iter().any(|(_, formulas)| formulas.contains(&entered)) {
            wrong.push(format!("{entered}\n  Excel {stored} {array}\n  ours  {} {}", ours.0, ours.1));
        }
    }
    assert_eq!(checked, 266);
    assert!(wrong.is_empty(), "{} are not as expected:\n{}", wrong.len(), wrong.join("\n"));
}

/// The `@` of a stored `_xlfn.SINGLE` is shown again, whatever it stands before, and `:.` for `_xlfn._TRO_TRAILING`
/// (dc-vpp2p).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_stored_intersection_is_shown_as_it_was_entered() {
    let bytes = fixture("excel-array-form-review.tsv");
    let table = std::str::from_utf8(&bytes).expect("a table");
    let (mut checked, mut wrong) = (0, Vec::new());
    for row in table.lines().filter(|line| !line.starts_with('#')) {
        let mut cells = row.split('\t');
        let (Some(entered), Some(stored)) = (cells.next(), cells.next()) else {
            panic!("{row}")
        };
        if !stored.contains("_xlfn.SINGLE(") && !stored.contains("_xlfn._TRO_") {
            continue;
        }
        checked += 1;
        let shown = calc_fml::assist::display_formula(&format!("={stored}"));
        if shown != format!("={entered}") {
            wrong.push(format!("{stored} is shown as {shown}, not ={entered}"));
        }
    }
    assert_eq!(checked, 34);
    assert!(wrong.is_empty(), "{} are not as entered:\n{}", wrong.len(), wrong.join("\n"));
}

/// The names of the workbook `excel-array-form-review.tsv` was asked in.
fn review_names() -> Vec<DefinedName> {
    [
        ("One", "S!$A$1"),
        ("Rng", "S!$A$1:$A$3"),
        ("ZIP5", "S!$A$1:$A$3"),
        ("XYZ7", "S!$A$1:$A$3"),
        ("Inf", "S!$A$1:$A$3"),
        ("RngB", "S!$B$1:$B$3"),
        ("ColA", "S!$A:$A"),
        ("ColB", "S!$B:$B"),
        ("KNum", "5"),
        ("KExpr", "1+1"),
        ("KStr", "\"q\""),
        ("KCat", "\"q\"&\"r\""),
        ("InfN", "Inf"),
    ]
    .map(|(of, formula)| name(of, formula))
    .to_vec()
}

/// A LET name or LAMBDA parameter spelt like a cell is the name where it is in scope, whichever way it is
/// declared, and a cell or a name of a sheet is never it. Entry reads such a formula in R1C1 and writes the
/// names with their prefix, so that a bare A1 there is the cell (dc-mdllf).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_parameter_spelt_like_a_cell_keeps_its_prefix() {
    for (entered, stored, array) in [
        ("LET(_xlpm.A1,2,_xlpm.A1+A1)", "_xlfn.LET(_xlpm.A1,2,_xlpm.A1+A1)", false),
        ("LET(_xlpm.A1,S!B1:B3,SUM(_xlpm.A1*2))", "_xlfn.LET(_xlpm.A1,S!B1:B3,SUM(_xlpm.A1*2))", true),
        ("LET(q1,2,LET(q2,3,q1*q2))", "_xlfn.LET(_xlpm.q1,2,_xlfn.LET(_xlpm.q2,3,_xlpm.q1*_xlpm.q2))", false),
        ("LET(q1,2,q1)+q1", "_xlfn.LET(_xlpm.q1,2,_xlpm.q1)+q1", false),
        ("LET(q1,2,S!q1+q1)", "_xlfn.LET(_xlpm.q1,2,S!q1+_xlpm.q1)", false),
        // An array formula, though it is never called (Excel 16.0.20625: `=LAMBDA(x,x+1)`, asked on 2026-12-23).
        ("LAMBDA(x1,[y1],x1+y1)", "_xlfn.LAMBDA(_xlpm.x1,_xlop.y1,_xlpm.x1+_xlpm.y1)", true),
        ("MAP(S!A1:A3,LAMBDA(x1,x1*2))", "_xlfn.MAP(S!A1:A3,_xlfn.LAMBDA(_xlpm.x1,_xlpm.x1*2))", true),
        ("LET(f1,LAMBDA(x,x+1),f1(2))", "_xlfn.LET(_xlpm.f1,_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1),_xlpm.f1(2))", true),
    ] {
        assert_eq!(form(entered, &[]), (stored.to_owned(), array), "{entered}");
    }
}

/// A name outside the grid is a defined name, also on a sheet and by its row (dc-ca2mp).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_name_outside_the_grid_is_no_cell() {
    let names = review_names();
    for (entered, array) in [
        ("SUM(ZIP5*2)", true),
        ("SUM(S!ZIP5*2)", true),
        ("SUM(XFD5*2)", false),
        ("SUM(S!XFD5*2)", false),
        ("SUM(A1048576*2)", false),
        ("SUM(A1048577*2)", true),
    ] {
        assert_eq!(form(entered, &names).1, array, "{entered}");
    }
}

/// A typed `@` in a formula whose form the author gave: an array formula keeps every one, an ordinary
/// formula leaves out those it intersects at by itself, and a formula that is an array formula for
/// another reason keeps them (dc-vpp2p).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_intersection_is_left_out_only_of_an_ordinary_formula() {
    use calc_doc_model::FormulaForm::{Dynamic, Legacy};
    let stored = |entered: &str, form| {
        let units = entered.encode_utf16().collect();
        let formula =
            FormulaText::with_form(calc_doc_model::value::ExcelText::from_utf16_code_units(units), form).unwrap();
        String::from_utf16(&calc_doc::file_form(&formula, &review_names()).unwrap().text).unwrap()
    };
    assert_eq!(stored("@Rng", Legacy), "Rng");
    assert_eq!(stored("@Rng", Dynamic), "_xlfn.SINGLE(Rng)");
    assert_eq!(stored("1+@Rng", Legacy), "1+Rng");
    assert_eq!(stored("1+@Rng", Dynamic), "1+_xlfn.SINGLE(Rng)");
    // Asked on 2026-12-23.
    for (entered, stored_text, array) in [
        ("ABS(@S!A1:A3)", "ABS(S!A1:A3)", false),
        ("SUM(@S!A1:A3)", "SUM(_xlfn.SINGLE(S!A1:A3))", false),
        // These two were not asked: a parameter that takes no range keeps the `@`, and so does an array formula.
        ("EOMONTH(@S!A1:A3,0)", "EOMONTH(_xlfn.SINGLE(S!A1:A3),0)", false),
        ("ABS(@S!A1:A3)+S!A1:A3", "ABS(_xlfn.SINGLE(S!A1:A3))+S!A1:A3", true),
        ("@LET(x,Rng,x)", "_xlfn.LET(_xlpm.x,Rng,_xlpm.x)", false),
        ("@LAMBDA(x,x+1)(2)", "_xlfn.SINGLE(_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1)(2))", true),
        (
            "MAP(S!A1:A3,LAMBDA(x,@x+1))",
            "_xlfn.MAP(S!A1:A3,_xlfn.LAMBDA(_xlpm.x,_xlfn.SINGLE(_xlpm.x)+1))",
            true,
        ),
        ("SUM(LAMBDA(x,x)(2))", "SUM(_xlfn.LAMBDA(_xlpm.x,_xlpm.x)(2))", false),
        ("SUM(LAMBDA(x,x+1)(2))", "SUM(_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1)(2))", true),
        ("LAMBDA(x,x+1)", "_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1)", true),
        (
            "SUM(BYROW(S!A1:B3,LAMBDA(r,SUM(r*2))))",
            "SUM(_xlfn.BYROW(S!A1:B3,_xlfn.LAMBDA(_xlpm.r,SUM(_xlpm.r*2))))",
            true,
        ),
    ] {
        assert_eq!(form(entered, &review_names()), (stored_text.to_owned(), array), "{entered}");
    }
    assert_eq!(form("Rng+@Rng", &review_names()), ("Rng+_xlfn.SINGLE(Rng)".to_owned(), true));
}

/// The functions asked as INDEX's row number: MATCH, a whole number and a LET that gives one of them select one
/// position (Excel 16.0.20625, 2026-12-23, dc-phihx).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn index_takes_one_position_from_match_and_a_whole_number() {
    for (row, array) in [
        ("MATCH(2,S!A1:A6)", false),
        ("(MATCH(2,S!A1:A6,0))", false),
        ("LET(k,2,k)", false),
        ("LET(k,MATCH(2,S!A1:A6,0),k)", false),
        ("COLUMN()", true),
        ("COLUMNS(S!A1:B1)", true),
        ("COUNT(S!A1:A2)", true),
        ("SUM(S!A1:A2)", true),
        ("MAX(S!A1:A3)", true),
        ("ABS(2)", true),
        ("LEN(\"ab\")", true),
        ("INT(2.5)", true),
        ("VLOOKUP(2,S!A1:B6,1,0)", true),
        ("LOOKUP(2,S!A1:A6)", true),
        ("FIND(\"b\",\"ab\")", true),
        ("TRUE", true),
        ("-1", true),
    ] {
        assert_eq!(form(&format!("INDEX(S!B1:B6,{row})"), &[]).1, array, "{row}");
    }
}
