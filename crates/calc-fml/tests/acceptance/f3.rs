//! F3 (dc-728): the dynamic-array functions (SEQUENCE, FILTER, SORT, SORTBY, UNIQUE, the stacking
//! and shaping functions) and the LAMBDA helpers (MAP, REDUCE, SCAN, BYROW, BYCOL, MAKEARRAY),
//! through `calc_fml::evaluate` as dynamic-array formulas on L1's workbook ([`Book`]). Expected
//! values are Microsoft's documented examples and the rules OxFunc's callable_helpers.rs and
//! dynamic_array_reshape_family.rs record (OxFunc 6fca3518).

use super::l1::{Book, e, n, numbers, rows, t};
use calc_func::value::CalcValue;
use calc_func::value::WorksheetErrorCode as W;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test;

/// A1:A3 hold 1, 2 and 3; B1:B3 hold "b", "A" and "c".
fn data() -> Book {
    let mut book = Book::new();
    for (row, value) in [(1, 1.0), (2, 2.0), (3, 3.0)] {
        book.number(&format!("A{row}"), value);
    }
    book.set("B1", t("b")).set("B2", t("A")).set("B3", t("c"));
    book
}

/// unswept-structural-sweep-001 records #N/A for each scalar source error even when the last
/// argument is not a LAMBDA. The valid-source invalid-LAMBDA controls stay in lambda_helpers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn lambda_source_errors_precede_invalid_callables() {
    let mut book = Book::new();
    for formula in ["=BYCOL(NA(),2)", "=BYROW(NA(),2)", "=MAP(NA(),2)"] {
        assert_eq!(book.dynamic(formula), e(W::NA), "{formula}");
    }
}

/// Excel 20527 coerces SEQUENCE's arguments in order before validating dimensions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sequence_argument_coercion_order() {
    let mut book = Book::new();
    book.set("A1", t("bad")).set("A2", e(W::NA));
    for (args, error) in [
        ("0,\"bad\",NA(),2", W::Value),
        ("0,1,\"bad\",2", W::Value),
        ("0,A1,A2,2", W::Value),
        ("1,1,\"bad\",NA()", W::Value),
        ("A2,A1,1,2", W::NA),
        ("-1,1,NA(),2", W::NA),
        ("0,-1,NA(),2", W::NA),
        ("0,-1,1,2", W::Value),
        ("-1,0,1,2", W::Value),
        ("0,1,1,2", W::Calc),
    ] {
        let formula = format!("=SEQUENCE({args})");
        assert_eq!(book.dynamic(&formula), e(error), "{formula}");
    }
}

/// Excel 16.0.20625 preserves the XPath node count even when a node gives #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn filterxml_preserves_errors_per_xpath_node() {
    let mut book = Book::new();
    let error = e(W::Value);
    for (formula, expected) in [
        (
            r#"=FILTERXML("<a><b>x<c>y</c>z</b></a>","//b/text()")"#,
            rows(&[&[error.clone()], &[error.clone()]]),
        ),
        (
            r#"=FILTERXML("<a><b id=""8"">x<c/>z</b></a>","//b/text() | //b/@id")"#,
            rows(&[&[n(8.0)], &[error.clone()], &[error.clone()]]),
        ),
        (
            r#"=FILTERXML("<a><b> <c/>7</b></a>","//b[text()[1]=""7""]")"#,
            n(7.0),
        ),
        (
            r#"=FILTERXML("<a><b><![CDATA[ ]]>7</b><b>8</b></a>","//b/text()")"#,
            rows(&[&[error.clone()], &[error.clone()], &[error.clone()]]),
        ),
        (r#"=FILTERXML("<a><b>x</b></a>","//b/text()")"#, error),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}

/// Excel 16.0.20625 uses a tolerant floor for XMATCH and XLOOKUP mode arguments.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn lookup_modes_floor_with_excel_integer_tolerance() {
    let mut book = Book::new();
    book.number("H1", -(2.0_f64.powi(-100)))
        .number("H2", f64::from_bits(1.0_f64.to_bits() - 1))
        .number("H3", f64::from_bits((-1.0_f64).to_bits() + 1));
    for (formula, expected) in [
        ("=XMATCH(15,{10;20;30},H1)", e(W::NA)),
        ("=XMATCH(15,{10;20;30},-0.75)", n(1.0)),
        ("=XMATCH(15,{10;20;30},H2)", n(2.0)),
        ("=XMATCH(15,{10;20;30},H3)", n(1.0)),
        ("=XMATCH(15,{10;20;30},1,H1)", e(W::Value)),
        ("=XMATCH(15,{10;20;30},1,H2)", n(2.0)),
        ("=XLOOKUP(15,{10;20;30},{100;200;300},99,H1)", n(99.0)),
        ("=XLOOKUP(15,{10;20;30},{100;200;300},99,H2)", n(200.0)),
        ("=XLOOKUP(15,{10;20;30},{100;200;300},99,1,H1)", e(W::Value)),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sortby_lifts_each_order_argument() {
    let mut book = Book::new();
    book.number("E1", -1.0).number("E2", 1.0);
    book.number("F2", 10.0).number("F3", 20.0);
    book.set("G1", e(W::Ref));
    for (formula, expected) in [
        (
            "=SORTBY({30;10;20},{3;1;2},{-1;1})",
            rows(&[&[n(30.0)], &[CalcValue::empty()]]),
        ),
        (
            "=SORTBY({30;10;20},{3;1;2},{0;-1;1})",
            rows(&[&[e(W::Value)], &[n(30.0)], &[CalcValue::empty()]]),
        ),
        (
            "=SORTBY({#REF!;10;20},{3;1;2},{-1;1})",
            rows(&[&[e(W::Ref)], &[CalcValue::empty()]]),
        ),
        (
            "=SORTBY({30;10;20},{3;1;2},{-1,1;1,-1})",
            rows(&[
                &[n(30.0), CalcValue::empty()],
                &[CalcValue::empty(), CalcValue::empty()],
            ]),
        ),
        (
            "=SORTBY({30;10;20},{3;1;2},E1:E2)",
            rows(&[&[n(30.0)], &[CalcValue::empty()]]),
        ),
        (
            "=SORTBY({30;10;20},{3;1;2},E1)",
            numbers(&[&[30.0], &[20.0], &[10.0]]),
        ),
        (
            "=SORTBY({30;10;20},{1;1;1},{1;-1},{3;1;2},{-1;1;1})",
            rows(&[&[n(30.0)], &[e(W::Value)], &[e(W::NA)]]),
        ),
        (
            "=SORTBY({10,20,30},1,{-1;1},7,1)",
            rows(&[&[n(10.0)], &[CalcValue::empty()]]),
        ),
        // The blank F1 sorted first stays blank; the sheet shows it as 0 (Excel 16.0.20625,
        // 2026-12-16, over blank, 2: `=COUNT(SORTBY(A3:A4,{2;1},-1))` is 1,
        // `=ISBLANK(INDEX(SORTBY(A3:A4,{2;1},{-1;1}),1))` TRUE).
        (
            "=SORTBY(F1:F3,{3;1;2},{-1;1})",
            rows(&[&[CalcValue::empty()], &[CalcValue::empty()]]),
        ),
        (
            "=SORTBY(F1:F3,{3;1;2},-1)",
            rows(&[&[CalcValue::empty()], &[n(20.0)], &[n(10.0)]]),
        ),
        (
            "=SORTBY(G1,3,{-1;1})",
            rows(&[&[e(W::Ref)], &[e(W::Ref)]]),
        ),
        (
            "=SORTBY(30,G1,{-1;1})",
            rows(&[&[e(W::Ref)], &[e(W::Ref)]]),
        ),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}

/// Excel 16.0.20625 places blank keys after populated keys in both directions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sort_places_blank_range_keys_last_on_either_axis() {
    let mut book = Book::new();
    book.number("A1", 101.0)
        .number("A2", 102.0)
        .number("A3", 103.0)
        .number("A4", 104.0)
        .number("B2", 1.0)
        .number("B4", 0.0);
    book.number("D1", 101.0)
        .number("E1", 102.0)
        .number("F1", 103.0)
        .number("G1", 104.0)
        .number("E2", 1.0)
        .number("G2", 0.0);

    for (formula, by_column, expected) in [
        ("=SORT(A1:B4,2,1)", false, [104.0, 102.0, 101.0, 103.0]),
        ("=SORT(A1:B4,2,-1)", false, [102.0, 104.0, 101.0, 103.0]),
        ("=SORT(D1:G2,2,1,TRUE)", true, [104.0, 102.0, 101.0, 103.0]),
        ("=SORT(D1:G2,2,-1,TRUE)", true, [102.0, 104.0, 101.0, 103.0]),
    ] {
        let result = book.dynamic(formula);
        let result = result.as_array().unwrap();
        let actual: [f64; 4] = std::array::from_fn(|index| {
            let (row, column) = if by_column { (0, index) } else { (index, 0) };
            result.get(row, column).unwrap().as_number().unwrap()
        });
        assert_eq!(actual, expected, "{formula}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sortby_places_blank_range_keys_last_but_uses_secondary_keys() {
    let mut book = Book::new();
    book.number("A2", 1.0).number("A4", 0.0);
    book.number("C1", 1.0).number("E1", 0.0);
    for (formula, expected) in [
        (
            "=SORTBY({101;102;103;104},A1:A4,1)",
            numbers(&[&[104.0], &[102.0], &[101.0], &[103.0]]),
        ),
        (
            "=SORTBY({101,102,103,104},B1:E1,-1)",
            numbers(&[&[102.0, 104.0, 101.0, 103.0]]),
        ),
        (
            "=SORTBY({101;102;103;104},A1:A4,1,{4;3;2;1},1)",
            numbers(&[&[104.0], &[102.0], &[103.0], &[101.0]]),
        ),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sort_indices_and_orders_use_tolerant_floor() {
    let mut book = Book::new();
    for (function, args) in [("SORT", "{3;1;2},1"), ("SORTBY", "{3;1;2},{3;1;2}")] {
        for order in ["-1.5", "0", "0.9", "1.9999999999999998"] {
            let formula = format!("={function}({args},{order})");
            assert_eq!(book.dynamic(&formula), e(W::Value), "{formula}");
        }
        for order in ["-1.0000000000000002", "-1", "-0.9", "-0.1"] {
            let formula = format!("={function}({args},{order})");
            assert_eq!(
                book.dynamic(&formula),
                numbers(&[&[3.0], &[2.0], &[1.0]]),
                "{formula}",
            );
        }
        for order in ["0.9999999999999999", "1", "1.5"] {
            let formula = format!("={function}({args},{order})");
            assert_eq!(
                book.dynamic(&formula),
                numbers(&[&[1.0], &[2.0], &[3.0]]),
                "{formula}",
            );
        }
    }
    let boundary = 2.0 - 2.0_f64.powi(-22) - 2.0_f64.powi(-33);
    book.number("A1", boundary.next_down());
    assert_eq!(
        book.dynamic("=SORT({30,1;10,3;20,2},A1)"),
        numbers(&[&[10.0, 3.0], &[20.0, 2.0], &[30.0, 1.0]]),
    );
    book.number("A1", boundary);
    assert_eq!(
        book.dynamic("=SORT({30,1;10,3;20,2},A1)"),
        numbers(&[&[30.0, 1.0], &[20.0, 2.0], &[10.0, 3.0]]),
    );
}

/// Excel 16.0.20625 accepts the cutoff nearest -1 and rejects the cutoff nearest zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sort_orders_pin_the_negative_tolerant_floor_cutoffs() {
    let mut book = Book::new();
    let near_zero = f64::from_bits(0xbe80_0200_0000_0000);
    let near_negative_one = f64::from_bits(0xbff0_0000_2004_0000);
    for formula in ["=SORT({3;1;2},1,A1)", "=SORTBY({3;1;2},{3;1;2},A1)"] {
        for (order, descends) in [
            (near_zero.next_down(), true),
            (near_zero, false),
            (near_zero.next_up(), false),
            (near_negative_one.next_down(), false),
            (near_negative_one, true),
            (near_negative_one.next_up(), true),
        ] {
            book.number("A1", order);
            let expected = if descends {
                numbers(&[&[3.0], &[2.0], &[1.0]])
            } else {
                e(W::Value)
            };
            assert_eq!(
                book.dynamic(formula),
                expected,
                "{formula}, bits {:016x}",
                order.to_bits()
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sort_and_unique_coerce_optional_logical_arguments() {
    let mut book = Book::new();
    assert_eq!(
        book.dynamic("=UNIQUE({3,3;1,1;3,3},\"false\",\"TRUE\")"),
        numbers(&[&[1.0, 1.0]]),
    );
    book.set("A1", t("TrUe"));
    assert_eq!(
        book.dynamic("=UNIQUE({3,3;1,1;3,3},A1)"),
        numbers(&[&[3.0], &[1.0], &[3.0]]),
    );
    assert_eq!(
        book.dynamic("=SORT({3,1,2;20,30,10},1,1,\"TrUe\")"),
        numbers(&[&[1.0, 2.0, 3.0], &[30.0, 10.0, 20.0]]),
    );
    for formula in [
        "=UNIQUE({3,3;1,1;3,3},\" FALSE \")",
        "=UNIQUE({3,3;1,1;3,3},FALSE,\"1\")",
        "=SORT({3,1,2;20,30,10},1,1,\"1\")",
    ] {
        assert_eq!(book.dynamic(formula), e(W::Value), "{formula}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn linest_and_logest_fit_paired_matrix_cells() {
    let mut book = Book::new();
    for (formula, slope, intercept) in [
        ("=LINEST({3,5;7,9},{1,2;3,4},TRUE)", 2.0, 1.0),
        ("=LINEST({3,5;7,9})", 2.0, 1.0),
        (
            "=LOGEST({3,5;7,9},{1,2;3,4})",
            f64::from_bits(0x3ff7_01ea_96de_6646),
            f64::from_bits(0x4001_e377_9b97_f4a6),
        ),
    ] {
        assert_eq!(book.dynamic(formula), numbers(&[&[slope, intercept]]), "{formula}");
    }
    assert_eq!(book.dynamic("=LINEST({3,5;7,9},{1;2;3;4})"), e(W::Ref));
    assert_eq!(
        book.dynamic("=LOGEST({3,\"5\";7,9},{1,2;3,4})"),
        e(W::Value),
    );
}

/// Excel 16.0.20625.20142, na4 (dc-0nrwp). The least positive subnormal
/// reads as FALSE in both LOGEST flag positions, inline and through a cell.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn logest_reads_computed_subnormal_flags_as_logicals() {
    let mut book = Book::new();
    let tiny = "(POWER(2,-1022)*(1+2^-52)-POWER(2,-1022))";
    let value = book.dynamic(&format!("={tiny}"));
    book.set("A1", value);
    let expected = numbers(&[&[f64::from_bits(0x3fe5_e9bc_4941_ea7a), 1.0]]);
    for flag in [tiny, "A1", &format!("SIN({tiny})")] {
        for (constant, stats) in [(flag, "0"), ("0", flag)] {
            let formula = format!("=LOGEST({{2,13.9772821755028,0.25,32}},{{1,-5,-2,-0.5}},{constant},{stats})");
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn switch_compares_blanks_as_numeric_zero() {
    let mut book = Book::new();
    for (formula, expected) in [
        ("=SWITCH(H1,\"\",\"text\",FALSE,\"logical\",0,\"zero\",\"miss\")", "zero"),
        ("=SWITCH(\"\",H1,\"blank\",\"\",\"empty\",\"miss\")", "empty"),
        ("=SWITCH(FALSE,,\"missing\",FALSE,\"logical\",\"miss\")", "logical"),
        ("=SWITCH(,,\"zero\",\"miss\")", "zero"),
    ] {
        assert_eq!(book.dynamic(formula), t(expected), "{formula}");
    }
    assert_eq!(
        book.dynamic("=SWITCH(H1,\"\",\"first\",#NUM!,\"second\",\"miss\")"),
        e(W::Num),
    );
    assert_eq!(
        book.dynamic("=SWITCH(H1,\"\",\"first\",0,{2,3},\"miss\")"),
        numbers(&[&[2.0, 3.0]]),
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn sequence_filter_sort_unique() {
    let mut book = data();
    assert_eq!(
        book.dynamic("=SEQUENCE(2,3)"),
        numbers(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]])
    );
    assert_eq!(
        book.dynamic("=SEQUENCE(3,1,10,-2)"),
        numbers(&[&[10.0], &[8.0], &[6.0]])
    );
    assert_eq!(book.dynamic("=SEQUENCE(0)"), e(W::Calc));
    assert_eq!(book.dynamic("=SUM(SEQUENCE(10))"), n(55.0));
    assert_eq!(
        book.dynamic("=_xlfn.SEQUENCE(2)"),
        numbers(&[&[1.0], &[2.0]])
    );
    assert_eq!(
        book.dynamic("=FILTER(A1:A3,A1:A3>1)"),
        numbers(&[&[2.0], &[3.0]])
    );
    assert_eq!(book.dynamic("=FILTER(A1:A3,A1:A3>5)"), e(W::Calc));
    assert_eq!(book.dynamic("=FILTER(A1:A3,A1:A3>5,\"none\")"), t("none"));
    assert_eq!(
        book.dynamic("=_xlfn._xlws.FILTER(B1:B3,A1:A3<>2)"),
        rows(&[&[t("b")], &[t("c")]])
    );
    assert_eq!(
        book.dynamic("=SORT({3;1;2})"),
        numbers(&[&[1.0], &[2.0], &[3.0]])
    );
    assert_eq!(
        book.dynamic("=SORT({3;1;2},,-1)"),
        numbers(&[&[3.0], &[2.0], &[1.0]])
    );
    // Text sorts ignoring case.
    assert_eq!(
        book.dynamic("=SORT(B1:B3)"),
        rows(&[&[t("A")], &[t("b")], &[t("c")]])
    );
    assert_eq!(
        book.dynamic("=SORT({1,\"b\";2,\"a\"},2)"),
        rows(&[&[n(2.0), t("a")], &[n(1.0), t("b")]])
    );
    assert_eq!(
        book.dynamic("=SORT({3,1,2},,,TRUE)"),
        numbers(&[&[1.0, 2.0, 3.0]])
    );
    assert_eq!(book.dynamic("=SORT({1;2},3)"), e(W::Value));
    assert_eq!(
        book.dynamic("=SORTBY({\"a\";\"b\";\"c\"},{3;1;2})"),
        rows(&[&[t("b")], &[t("c")], &[t("a")]])
    );
    assert_eq!(
        book.dynamic("=SORTBY({\"a\";\"b\";\"c\"},{1;1;2},-1,{1;2;3},1)"),
        rows(&[&[t("c")], &[t("a")], &[t("b")]])
    );
    assert_eq!(
        book.dynamic("=UNIQUE({1;2;1;3})"),
        numbers(&[&[1.0], &[2.0], &[3.0]])
    );
    assert_eq!(
        book.dynamic("=UNIQUE({1;2;1;3},,TRUE)"),
        numbers(&[&[2.0], &[3.0]])
    );
    assert_eq!(book.dynamic("=UNIQUE({\"a\";\"A\"})"), rows(&[&[t("a")]]));
    assert_eq!(
        book.dynamic("=UNIQUE({1,1,2},TRUE)"),
        numbers(&[&[1.0, 2.0]])
    );
    assert_eq!(book.dynamic("=UNIQUE({1;1},,TRUE)"), e(W::Calc));
    assert_eq!(book.dynamic("=ROWS(UNIQUE(A1:A3))"), n(3.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn slice_counts_truncate_toward_zero() {
    let mut book = data();
    assert_eq!(book.dynamic("=TAKE({1;2},0.5,1e-35)"), e(W::Calc));
    assert_eq!(
        book.dynamic("=TAKE(A1:A3,\"2.9\")"),
        numbers(&[&[1.0], &[2.0]])
    );
    assert_eq!(
        book.dynamic("=TAKE({1,2;3,4},-1.2,1.9)"),
        numbers(&[&[3.0]])
    );
    assert_eq!(
        book.dynamic("=DROP({1,2;3,4},0.5,-1.2)"),
        numbers(&[&[1.0], &[3.0]])
    );
    assert_eq!(
        book.dynamic("=TAKE({1;2},-1e50)"),
        numbers(&[&[1.0], &[2.0]])
    );
    assert_eq!(book.dynamic("=DROP({1;2},-1e50)"), e(W::Calc));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn take_omitted_and_blank_counts() {
    let mut book = data();
    assert_eq!(
        book.dynamic("=TAKE({1,2;3,4},1,)"),
        numbers(&[&[1.0, 2.0]])
    );
    assert_eq!(
        book.dynamic("=TAKE(A1:A3,)"),
        numbers(&[&[1.0], &[2.0], &[3.0]])
    );
    assert_eq!(book.dynamic("=TAKE({1,2;3,4},,H1)"), e(W::Calc));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn taking_choosing_stacking_and_wrapping() {
    let mut book = data();
    let grid = "{1,2;3,4;5,6}";
    assert_eq!(
        book.dynamic(&format!("=TAKE({grid},2)")),
        numbers(&[&[1.0, 2.0], &[3.0, 4.0]])
    );
    assert_eq!(
        book.dynamic(&format!("=TAKE({grid},-1)")),
        numbers(&[&[5.0, 6.0]])
    );
    assert_eq!(
        book.dynamic(&format!("=TAKE({grid},,1)")),
        numbers(&[&[1.0], &[3.0], &[5.0]])
    );
    assert_eq!(
        book.dynamic(&format!("=DROP({grid},1,1)")),
        numbers(&[&[4.0], &[6.0]])
    );
    assert_eq!(book.dynamic(&format!("=DROP({grid},3)")), e(W::Calc));
    assert_eq!(book.dynamic("=TAKE(A1:A3,2)"), numbers(&[&[1.0], &[2.0]]));
    assert_eq!(
        book.dynamic(&format!("=CHOOSEROWS({grid},3,1)")),
        numbers(&[&[5.0, 6.0], &[1.0, 2.0]])
    );
    assert_eq!(
        book.dynamic(&format!("=CHOOSEROWS({grid},-1)")),
        numbers(&[&[5.0, 6.0]])
    );
    assert_eq!(book.dynamic(&format!("=CHOOSEROWS({grid},4)")), e(W::Value));
    assert_eq!(
        book.dynamic("=CHOOSECOLS({1,2,3},{3,1})"),
        numbers(&[&[3.0, 1.0]])
    );
    assert_eq!(
        book.dynamic("=VSTACK({1,2},{3})"),
        rows(&[&[n(1.0), n(2.0)], &[n(3.0), e(W::NA)]])
    );
    assert_eq!(
        book.dynamic("=HSTACK({1;2},3)"),
        rows(&[&[n(1.0), n(3.0)], &[n(2.0), e(W::NA)]])
    );
    assert_eq!(
        book.dynamic("=VSTACK(A1:A2,A3)"),
        numbers(&[&[1.0], &[2.0], &[3.0]])
    );
    assert_eq!(
        book.dynamic("=TOCOL({1,2;3,4})"),
        numbers(&[&[1.0], &[2.0], &[3.0], &[4.0]])
    );
    assert_eq!(
        book.dynamic("=TOCOL({1,2;3,4},,TRUE)"),
        numbers(&[&[1.0], &[3.0], &[2.0], &[4.0]])
    );
    assert_eq!(book.dynamic("=TOROW({1;2})"), numbers(&[&[1.0, 2.0]]));
    assert_eq!(
        book.dynamic("=TOROW({1,#N/A,2},2)"),
        numbers(&[&[1.0, 2.0]])
    );
    assert_eq!(
        book.dynamic("=WRAPROWS({1,2,3,4,5},2)"),
        rows(&[&[n(1.0), n(2.0)], &[n(3.0), n(4.0)], &[n(5.0), e(W::NA)]])
    );
    assert_eq!(
        book.dynamic("=WRAPCOLS({1,2,3},2,0)"),
        numbers(&[&[1.0, 3.0], &[2.0, 0.0]])
    );
    assert_eq!(
        book.dynamic("=EXPAND({1,2},2,3,0)"),
        numbers(&[&[1.0, 2.0, 0.0], &[0.0, 0.0, 0.0]])
    );
    assert_eq!(book.dynamic("=EXPAND({1,2},1,1)"), e(W::Value));
}

/// dc-5299v (rw13 finding 12): WRAPROWS/WRAPCOLS with a one-cell reference pad (`E1`) through
/// formula evaluation dereferences the pad cell, while a one-cell error or blank vector propagates
/// its scalar error / #VALUE! ahead of count validation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn wraprows_and_wrapcols_one_cell_reference_pad_and_error_or_blank_vector() {
    let mut book = Book::new();
    book.set("A1", e(W::NA))
        .number("A2", 5.0)
        .number("A3", 6.0)
        .number("A4", 7.0)
        .number("E1", 99.0);
    assert_eq!(
        book.dynamic("=WRAPROWS(A2:A4,2,E1)"),
        numbers(&[&[5.0, 6.0], &[7.0, 99.0]])
    );
    assert_eq!(
        book.dynamic("=WRAPCOLS(A2:A4,2,E1)"),
        numbers(&[&[5.0, 7.0], &[6.0, 99.0]])
    );
    assert_eq!(book.dynamic("=WRAPROWS(A1,-1)"), e(W::NA));
    assert_eq!(book.dynamic("=WRAPCOLS(A1,-1)"), e(W::NA));
    assert_eq!(book.dynamic("=WRAPROWS(C1,-1)"), e(W::Value));
    assert_eq!(book.dynamic("=WRAPCOLS(C1,-1)"), e(W::Value));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn torow_and_tocol_coerce_optional_arguments_in_order() {
    let mut book = Book::new();
    assert_eq!(
        book.dynamic("=TOROW({1;2},0.75,0.05)"),
        numbers(&[&[1.0, 2.0]])
    );
    assert_eq!(
        book.dynamic("=TOROW({11,#N/A;22,44},-0.025,TRUE)"),
        rows(&[&[n(11.0), n(22.0), e(W::NA), n(44.0)]])
    );
    assert_eq!(
        book.dynamic("=TOROW({11,#N/A;22,44},100,#NUM!)"),
        e(W::Num)
    );
    assert_eq!(
        book.dynamic("=TOROW({11,#N/A;22,44},#DIV/0!,#REF!)"),
        e(W::Div0)
    );
    assert_eq!(
        book.dynamic("=TOCOL({11,#N/A;22,44},2.9,\"true\")"),
        numbers(&[&[11.0], &[22.0], &[44.0]])
    );
    book.number("H6", 22.0).number("I6", 44.0).set("I5", e(W::NA));
    // H5 stays blank in the formula, though its cell shows 0 (Excel 16.0.20625: ISBLANK of the first
    // is TRUE and the average is 33).
    assert_eq!(
        book.dynamic("=TOROW(H5:I6,2,\"TRUE\")"),
        rows(&[&[CalcValue::empty(), n(22.0), n(44.0)]])
    );
    assert_eq!(book.dynamic("=AVERAGE(TOROW(H5:I6,2,\"TRUE\"))"), n(33.0));
    assert_eq!(
        book.dynamic("=TOROW(H5:I6,3,TRUE)"),
        numbers(&[&[22.0, 44.0]])
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn lambda_helpers_call_their_lambda() {
    let mut book = data();
    assert_eq!(
        book.dynamic("=MAP({1,2,3},LAMBDA(x,x*2))"),
        numbers(&[&[2.0, 4.0, 6.0]])
    );
    assert_eq!(
        book.dynamic("=MAP({1,2},{10,20},LAMBDA(a,b,a+b))"),
        numbers(&[&[11.0, 22.0]])
    );
    assert_eq!(
        book.dynamic("=MAP(A1:A3,LAMBDA(x,x+1))"),
        numbers(&[&[2.0], &[3.0], &[4.0]])
    );
    assert_eq!(
        book.dynamic("=MAP({1,2},LAMBDA(x,x+A1))"),
        numbers(&[&[2.0, 3.0]])
    );
    assert_eq!(
        book.dynamic("=LET(f,LAMBDA(x,x^2),MAP({1,2,3},f))"),
        numbers(&[&[1.0, 4.0, 9.0]])
    );
    assert_eq!(book.dynamic("=SUM(MAP({1,2,3},LAMBDA(x,x*2)))"), n(12.0));
    assert_eq!(
        book.dynamic("=_xlfn.MAP({1,2},_xlfn.LAMBDA(_xlpm.x,_xlpm.x*3))"),
        numbers(&[&[3.0, 6.0]])
    );
    assert_eq!(book.dynamic("=REDUCE(0,{1,2,3},LAMBDA(a,b,a+b))"), n(6.0));
    assert_eq!(book.dynamic("=REDUCE(1,A1:A3,LAMBDA(a,b,a*b))"), n(6.0));
    assert_eq!(
        book.dynamic("=REDUCE(\"\",{\"a\",\"b\"},LAMBDA(acc,x,acc&x))"),
        t("ab")
    );
    // The accumulator may be an array.
    assert_eq!(
        book.dynamic("=REDUCE(0,{1,2},LAMBDA(a,b,VSTACK(a,b)))"),
        numbers(&[&[0.0], &[1.0], &[2.0]])
    );
    assert_eq!(
        book.dynamic("=SCAN(0,{1,2,3},LAMBDA(a,b,a+b))"),
        numbers(&[&[1.0, 3.0, 6.0]])
    );
    assert_eq!(
        book.dynamic("=BYROW({1,2;3,4},LAMBDA(r,SUM(r)))"),
        numbers(&[&[3.0], &[7.0]])
    );
    assert_eq!(
        book.dynamic("=BYCOL({1,2;3,4},LAMBDA(c,MAX(c)))"),
        numbers(&[&[3.0, 4.0]])
    );
    assert_eq!(
        book.dynamic("=MAKEARRAY(2,3,LAMBDA(r,c,r*10+c))"),
        numbers(&[&[11.0, 12.0, 13.0], &[21.0, 22.0, 23.0]])
    );
    // Touchstone worksheet controls for callback result shapes (dc-9eucp).
    assert_eq!(
        book.dynamic("=MAKEARRAY(2,2,LAMBDA(r,c,{9}))"),
        numbers(&[&[9.0, 9.0], &[9.0, 9.0]])
    );
    assert_eq!(
        book.dynamic("=MAKEARRAY(2,2,LAMBDA(r,c,A1:A2))"),
        e(W::Calc)
    );
    assert_eq!(
        book.dynamic("=MAP({1,2},LAMBDA(v,{9}))"),
        numbers(&[&[9.0, 9.0]])
    );
    assert_eq!(
        book.dynamic("=BYCOL({1,2;3,4},LAMBDA(v,ROW(v)))"),
        e(W::Calc)
    );
    assert_eq!(
        book.dynamic("=BYROW({1,2;3,4},LAMBDA(v,COLUMN(v)))"),
        e(W::Calc)
    );
    assert_eq!(
        book.dynamic("=LET(v,{1,#N/A;#DIV/0!,4},ROW(v))"),
        rows(&[&[e(W::Value), e(W::NA)], &[e(W::Div0), e(W::Value)]])
    );
    assert_eq!(
        book.dynamic("=ROW(OFFSET(A1,{0;1},0))"),
        numbers(&[&[1.0], &[2.0]])
    );
    // A call that returns an array, a value that is no LAMBDA, a LAMBDA of the wrong arity, and
    // a dimension that is not a positive integer.
    assert_eq!(book.dynamic("=MAP({1,2},LAMBDA(x,{1,2}))"), e(W::Calc));
    assert_eq!(book.dynamic("=BYROW({1,2;3,4},LAMBDA(r,r))"), e(W::Calc));
    assert_eq!(book.dynamic("=MAP({1,2},5)"), e(W::Value));
    // An error where the LAMBDA belongs is #VALUE! too (Excel 16.0.20430, 2026-10-25, dc-6au:
    // `=MAP({1,2},#N/A)`, `=BYCOL({1,2},#N/A)` and `=MAKEARRAY(1,1,#N/A)` are #VALUE!).
    assert_eq!(book.dynamic("=MAP({1,2},#N/A)"), e(W::Value));
    assert_eq!(book.dynamic("=BYCOL(1,#REF!)"), e(W::Value));
    assert_eq!(book.dynamic("=BYCOL(#REF!,LAMBDA(x,x))"), e(W::Ref));
    assert_eq!(book.dynamic("=MAP({1,2},LAMBDA(x,y,x))"), e(W::Value));
    assert_eq!(book.dynamic("=MAKEARRAY(0,1,LAMBDA(r,c,1))"), e(W::Value));
    assert_eq!(book.dynamic("=MAKEARRAY(1.5,1,LAMBDA(r,c,1))"), e(W::Value));
    // Helpers nest, and an error inside a LAMBDA is the cell's value.
    assert_eq!(
        book.dynamic("=MAP({1,2},LAMBDA(x,REDUCE(0,SEQUENCE(x),LAMBDA(a,b,a+b))))"),
        numbers(&[&[1.0, 3.0]])
    );
    assert_eq!(
        book.dynamic("=MAP({1,0},LAMBDA(x,1/x))"),
        rows(&[&[n(1.0), e(W::Div0)]])
    );
}

/// The fn1 Han controls: three bases, three iteration/prolonged-sound marks, and
/// MATCH/XMATCH/SORT/SORTBY follow-ups. Punctuation and jamo readings remain separate
/// unresolved cases in the full corpus; no expectation here substitutes for them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn fn1_han_iteration_comparison_and_lookup_order() {
    let capture = calc_verdict::CaptureRecord::decode(include_bytes!(
        "../../../calc-func/tests/captures/catalogue/sections/fn1_collation.capture.json"
    ))
    .unwrap();
    let mut book = Book::new();
    let mut checked = 0;
    for formula in &capture.formulas {
        if !matches!(formula.cell.row(), 1..=21 | 29..=52 | 61..=84 | 225..=232) {
            continue;
        }
        let observation = capture
            .observations
            .iter()
            .find(|o| o.cell == formula.cell)
            .unwrap();
        let calc_verdict::Observation::ExcelRaw(expected) = &observation.observation else {
            panic!("fn1 requires a raw Excel observation");
        };
        let text = formula.formula.as_ref().unwrap();
        let actual = book.eval_in(
            calc_fml::FormulaForm::Dynamic,
            text,
            &format!("D{}", formula.cell.row()),
        );
        assert!(
            matches!(&actual, Ok(Ok(value)) if super::same_value(expected, value)),
            "D{} {text}: {actual:?}, Excel {expected:?}",
            formula.cell.row()
        );
        checked += 1;
    }
    assert_eq!(checked, 77, "all recorded Han controls must run");
}

/// Excel 16.0.20625.20232, dc-51lkt. RATE, VDB and XIRR pass on a raised status
/// on success and on a domain error.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn financial_calls_pass_raised_formula_status() {
    let mut book = Book::new();
    let overflow = book.dynamic("=ROUND(8E+307*2,-308)");
    book.set("Z1", overflow);
    for (formula, expected) in [
        ("=IF(Z1,1,2)*0+IFERROR(ROUND(5,0)*0,1)", n(1.0)),
        ("=IF(Z1,1,2)*0+PI()*0+IFERROR(ROUND(5,0)*0,1)", n(0.0)),
        (
            "=IF(Z1,1,2)*0+IFERROR(RATE(1,0,100,-150,0,0.5)*0,10)+IFERROR(ROUND(5,0)*0,1)",
            n(1.0),
        ),
        (
            "=IF(Z1,1,2)*0+IFERROR(RATE(1,0,100,-150,0,-2)*0,10)+IFERROR(ROUND(5,0)*0,1)",
            n(11.0),
        ),
        ("=IF(Z1,1,2)*0+RATE(1,0,100,-150,0,0.5)", n(0.5)),
        ("=IF(Z1,1,2)*0+IFERROR(VDB(400,100,4,0,1)*0,10)+IFERROR(ROUND(5,0)*0,1)", n(1.0)),
        ("=IF(Z1,1,2)*0+IFERROR(VDB(400,100,4,2,1)*0,10)+IFERROR(ROUND(5,0)*0,1)", n(11.0)),
        ("=IF(Z1,1,2)*0+VDB(400,100,4,0,1)", n(200.0)),
        (
            "=IF(Z1,1,2)*0+IFERROR(XIRR({-200;250},{45000;45365},0.25)*0,10)+IFERROR(ROUND(5,0)*0,1)",
            n(1.0),
        ),
        (
            "=IF(Z1,1,2)*0+IFERROR(XIRR({200;250},{45000;45365},0.25)*0,10)+IFERROR(ROUND(5,0)*0,1)",
            n(11.0),
        ),
        ("=IFERROR(XIRR({-200;250},{45000;45365},0.25)*0,10)+IFERROR(ROUND(5,0)*0,1)", n(0.0)),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}

/// Excel 16.0.20625.20232, dc-51lkt. A held expression array is read after
/// the connection and early scalar errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn cube_connections_precede_held_expression_errors() {
    let mut book = Book::new();
    for (formula, expected) in [
        (r#"=CUBEMEMBER("bad",{#DIV/0!},"c")"#, e(W::NA)),
        (r#"=CUBEMEMBER("bad",{#DIV/0!},#NAME?)"#, e(W::Name)),
        (r#"=CUBEMEMBER("bad",#DIV/0!,"c")"#, e(W::Div0)),
        (r#"=CUBESET("bad",{#DIV/0!})"#, e(W::NA)),
        (r#"=CUBESET("bad",{#DIV/0!},#NAME?)"#, e(W::Name)),
        (r#"=CUBESET("bad",#DIV/0!)"#, e(W::Div0)),
        (r#"=CUBEVALUE("bad","m",{#DIV/0!})"#, e(W::NA)),
        (r#"=CUBEVALUE("bad",{#DIV/0!},#NAME?)"#, e(W::Name)),
        (r#"=CUBEVALUE("bad","m",#DIV/0!)"#, e(W::Div0)),
        (r#"=CUBEVALUE("bad",VSTACK(#DIV/0!))"#, e(W::Div0)),
        (r#"=CUBEVALUE("bad",VSTACK(#DIV/0!,#REF!))"#, e(W::Div0)),
        // The caption array lifts the call. The single worksheet cell shows #DIV/0!.
        (r#"=CUBESET("bad",{"m"},{#DIV/0!})"#, rows(&[&[e(W::Div0)]])),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}

/// Excel 16.0.20625.20232, dc-51lkt. The first invalid known Y determines
/// the error after shape and flag checks.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn exponential_regression_reads_invalid_observations_in_order() {
    let mut book = Book::new();
    for (formula, expected) in [
        (r#"=LOGEST({1;-2;"bad";8},{1;2;3;4})"#, e(W::Num)),
        (r#"=LOGEST({1;"bad";-2;8},{1;2;3;4})"#, e(W::Value)),
        (r#"=LOGEST({"bad";-2;4;8},{1;2;3;4})"#, e(W::Value)),
        (r#"=LOGEST({1,-2;"bad",8},{1,2;3,4})"#, e(W::Num)),
        (r#"=LOGEST({1,"bad";-2,8},{1,3;2,4})"#, e(W::Value)),
        (r#"=LOGEST({-2;4;"bad";8},{1;2;3})"#, e(W::Ref)),
        (r#"=LOGEST({1;-2;4;8},{1;"bad";3;4})"#, e(W::Value)),
        (r#"=GROWTH({1;0;"bad";8},{1;2;3;4},5)"#, e(W::Num)),
        (r#"=GROWTH({1;"bad";0;8},{1;2;3;4},5)"#, e(W::Value)),
        ("=GROWTH({1,0,#DIV/0!,8},{1,2,3,4},5)", e(W::Num)),
        ("=GROWTH({1,#DIV/0!,0,8},{1,2,3,4},5)", e(W::Value)),
        (r#"=GROWTH({1;0;"bad";8},{1;2;3;4},5,"bad")"#, e(W::Value)),
        // One prediction is an array of one element (eval1 q1: `=TYPE(GROWTH({1;2;4},{1;2;3},4))` is 64).
        ("=GROWTH({1;2;4;8},{1;2;3;4},5)", rows(&[&[n(f64::from_bits(0x402f_ffff_ffff_fffe))]])),
    ] {
        assert_eq!(book.dynamic(formula), expected, "{formula}");
    }
}
