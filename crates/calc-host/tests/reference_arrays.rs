//! dc-b1l: OFFSET and INDIRECT lifted over an array give an array of references, end to end
//! through calc-host in dynamic-array formulas typed as Excel's Range.Formula2 enters them. Every
//! expectation is Excel 16.0.20527's, read through COM on 2026-10-30 over 1..6 in A1:A6, 10..60 in
//! B1:B6 and "x" in C1 (the catalogue's dcb1l_language rows hold legacy-formula forms, which the
//! oracle corpus compares): SUM, AVERAGE and MAX read each reference's first cell, COUNT counts
//! none and COUNTA each, SUBTOTAL, SUMIF, COUNTIF, AREAS, ROW, INDEX, N and T run once per
//! reference, and the array itself, an operator over it and TEXT of it are #VALUE!.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef, WorksheetErrorCode};
use calc_host::{
    CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, ProjectedValue,
    ProjectionRequest, SkinIntent, project,
};
use std::sync::Arc;

/// R25/R26's unchanged captures admit both CHOOSE columns below INDEX in these
/// Legacy regression and inverse formulas. This checks execution/provenance admission;
/// corpus comparison still counts every differing numeric value as a failure.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l__nested_matrix_arguments_use_the_full_array() {
    for (bytes, captured, expected_count) in [
        (
            include_bytes!("../../calc-func/tests/fixtures/dcj9k_r25_regression/oracle.xlsx")
                .as_slice(),
            include_bytes!(
                "../../calc-func/tests/captures/dcj9k_r25_regression/oracle.capture.json"
            )
            .as_slice(),
            456,
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/dcj9k_r25_qr_stores/oracle.xlsx")
                .as_slice(),
            include_bytes!(
                "../../calc-func/tests/captures/dcj9k_r25_qr_stores/oracle.capture.json"
            )
            .as_slice(),
            38,
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/dcj9k_r26_regression/oracle.xlsx")
                .as_slice(),
            include_bytes!(
                "../../calc-func/tests/captures/dcj9k_r26_regression/oracle.capture.json"
            )
            .as_slice(),
            64,
        ),
    ] {
        let capture = calc_verdict::CaptureRecord::decode(captured).unwrap();
        for budget in [usize::MAX, 1] {
            let mut book = HostSession::open(
                Arc::new(MemorySource::new(bytes.to_vec())),
                &OpenPolicy::default(),
                HostOptions {
                    calc_mode: Some(CalcMode::Manual),
                    ..HostOptions::default()
                },
            )
            .unwrap();
            book.set_calculation_budget(calc_host::WorkBudget::evaluations(budget));
            assert!(book.dispatch(SkinIntent::Rebuild).accepted());
            for _ in 0..10_000 {
                if !book.has_pending_calculation() {
                    break;
                }
                book.advance_calculation();
            }
            assert!(!book.has_pending_calculation());
            let mut checked = 0;
            for observed in &capture.observations {
                let sheet = book
                    .host()
                    .sheets()
                    .iter()
                    .find(|sheet| sheet.name().text().to_string_lossy() == observed.cell.sheet())
                    .unwrap()
                    .id();
                let at = CellKey::new(sheet, observed.cell.row(), observed.cell.column()).unwrap();
                let Some(calc_host::CellInput::Formula(formula)) = book.host().model().cell(at)
                else {
                    continue;
                };
                let text = formula.text().to_string_lossy();
                if !(text.contains("INDEX(LINEST(")
                    || text.contains("INDEX(LOGEST(")
                    || text.contains("INDEX(MINVERSE("))
                    || !text.contains("CHOOSE({1,2},")
                {
                    continue;
                }
                if expected_count == 64 && !text.contains("INDEX(MINVERSE(") {
                    continue;
                }
                assert_eq!(formula.form(), calc_host::FormulaForm::Legacy);
                let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
                let ProjectedValue::Calculated { value, calculation } = page.cells()[0].value()
                else {
                    panic!(
                        "nested matrix must calculate at {at:?}: {:?}",
                        page.cells()[0].value()
                    );
                };
                assert!(value.as_number().is_some() || value.as_error().is_some());
                // Six reviewed 4x2 predictor controls and all 64 R26 inverse
                // roots have finite captured numbers. A scalar-intersection
                // error cannot satisfy their admission check. Numeric roots
                // retain the corpus's complete value comparison.
                if expected_count == 64
                    || (expected_count == 38 && [63, 64, 67, 68, 88, 89].contains(&at.row()))
                {
                    assert!(
                        observed
                            .observation
                            .expected()
                            .expect("a value observation")
                            .as_number()
                            .is_some()
                    );
                    assert!(
                        value.as_number().is_some(),
                        "two predictor columns at {at:?}: {value:?}"
                    );
                }
                if expected_count == 64 && at.row() == 3829 {
                    // [[1.3,1],[1,2]] has the recorded top-left inverse 1.25;
                    // intersecting to one value cannot satisfy this control.
                    assert_eq!(
                        calc_verdict::compare(
                            observed
                                .observation
                                .expected()
                                .expect("a value observation"),
                            value
                        ),
                        None
                    );
                }
                let stamp = calculation
                    .stamp()
                    .expect("ordinary execution needs its result certificate");
                assert!(!stamp.reads.uses_imported_cache && !stamp.reads.uses_boundary_cache);
                assert!(matches!(
                    stamp.computed_by(),
                    calc_engine::contract::ComputationOrigin::Evaluated { .. }
                ));
                checked += 1;
            }
            assert_eq!(checked, expected_count);
        }
    }
}

/// Excel 16.0.20527, eng13's unchanged Legacy capture. The workbook keeps true
/// second-argument references beside unary-plus controls, and computed Empty
/// beside raw blank references and empty text. All 50 roots and observers run
/// through the same host open/rebuild/project route as the application.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l34_dc_ejvk5__legacy_argument_and_selected_result_origins() {
    let capture = calc_verdict::CaptureRecord::decode(include_bytes!(
        "captures/eng13_legacy/oracle.capture.json"
    ))
    .unwrap();
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(
            include_bytes!("fixtures/eng13_legacy/oracle.xlsx").to_vec(),
        )),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..HostOptions::default()
        },
    )
    .unwrap();
    assert!(book.dispatch(SkinIntent::Rebuild).accepted());
    for _ in 0..128 {
        if !book.has_pending_calculation() {
            break;
        }
        book.advance_calculation();
    }
    assert!(!book.has_pending_calculation());
    assert_eq!(capture.observations.len(), 50);
    for observed in &capture.observations {
        let sheet = book
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == observed.cell.sheet())
            .unwrap()
            .id();
        let at = CellKey::new(sheet, observed.cell.row(), observed.cell.column()).unwrap();
        let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else {
            panic!("the recorded result must calculate: {:?}", page.cells()[0]);
        };
        assert_eq!(
            value,
            observed
                .observation
                .expected()
                .expect("a value observation"),
            "{}!{}",
            observed.cell.sheet(),
            observed.cell.a1()
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l__retained_legacy_mround_and_quotient_reference_controls() {
    let bytes = include_bytes!("../../calc-func/tests/fixtures/fn2_questions/oracle.xlsx");
    let capture = calc_verdict::CaptureRecord::decode(include_bytes!(
        "../../calc-func/tests/captures/fn2_questions/oracle.capture.json"
    ))
    .unwrap();
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..HostOptions::default()
        },
    )
    .unwrap();
    assert!(book.dispatch(SkinIntent::Rebuild).accepted());
    for _ in 0..128 {
        if !book.has_pending_calculation() {
            break;
        }
        book.advance_calculation();
    }
    assert!(!book.has_pending_calculation());
    let mut checked = 0;
    for observed in &capture.observations {
        if ![
            "fn2_q176", "fn2_q177", "fn2_q178", "fn2_q179", "fn2_q180", "fn2_q181", "fn2_q182",
            "fn2_q183", "fn2_o176", "fn2_o177", "fn2_o178", "fn2_o179", "fn2_o180", "fn2_o181",
            "fn2_o182", "fn2_o183",
        ]
        .contains(&observed.cell.sheet())
        {
            continue;
        }
        if observed.cell.sheet().starts_with("fn2_o") && observed.cell.row() != 1 {
            continue;
        }
        let sheet = book
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == observed.cell.sheet())
            .unwrap()
            .id();
        let at = CellKey::new(sheet, observed.cell.row(), observed.cell.column()).unwrap();
        let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else {
            panic!("the recorded control must calculate: {:?}", page.cells()[0]);
        };
        assert_eq!(
            value,
            observed
                .observation
                .expected()
                .expect("a value observation"),
            "{}!{}",
            observed.cell.sheet(),
            observed.cell.a1()
        );
        checked += 1;
    }
    assert_eq!(checked, 16);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ejvk__computed_blank_selection_retains_reference_controls() {
    check_captured_book(
        include_bytes!("../../calc-func/tests/fixtures/fn2_questions/oracle.xlsx"),
        include_bytes!("../../calc-func/tests/captures/fn2_questions/oracle.capture.json"),
        &[
            "fn2_q017", "fn2_q018", "fn2_q019", "fn2_q020", "fn2_o017", "fn2_o018", "fn2_o019",
            "fn2_o020", "fn2_q194", "fn2_q195", "fn2_q210", "fn2_q211", "fn2_q212", "fn2_q213",
            "fn2_o194", "fn2_o195", "fn2_o210", "fn2_o211", "fn2_o212", "fn2_o213", "fn2_o214",
            "fn2_o215",
        ],
        46,
        None,
    );
}

/// Original fn5 packet workbooks and full Excel captures; all roots, observers,
/// spill shapes and calculated provenance run through the application host.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l35_dc_b1l36_dc_b1l30_dc_zmk10__fn5_captured_boundaries() {
    let books: [(&[u8], &[u8], usize); 5] = [
        (
            include_bytes!("../../calc-func/tests/fixtures/fn5_helper_boundaries/oracle.xlsx"),
            include_bytes!(
                "../../calc-func/tests/captures/fn5_helper_boundaries/oracle.capture.json"
            ),
            526,
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/fn5_selection_boundaries/oracle.xlsx"),
            include_bytes!(
                "../../calc-func/tests/captures/fn5_selection_boundaries/oracle.capture.json"
            ),
            408,
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/fn5_regex_results/oracle.xlsx"),
            include_bytes!("../../calc-func/tests/captures/fn5_regex_results/oracle.capture.json"),
            160,
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/fn5_dates_1900/oracle.xlsx"),
            include_bytes!("../../calc-func/tests/captures/fn5_dates_1900/oracle.capture.json"),
            320,
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/fn5_digits_zero/oracle.xlsx"),
            include_bytes!("../../calc-func/tests/captures/fn5_digits_zero/oracle.capture.json"),
            432,
        ),
    ];
    for (bytes, captured, count) in books {
        // These captures record en-ZA with dot decimal and ordinary-space groups.
        let profile = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa)
            .with_separators(".", " ")
            .unwrap();
        check_captured_book(bytes, captured, &[], count, Some(profile));
    }
}

/// Fn7 keeps scalar blanks, explicit omissions, larger ranges and arrays distinct.
/// Run all unchanged roots, observers and spill shapes through the application host.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l43_dc_b1l44__fn7_argument_origins() {
    let books: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("../../calc-func/tests/fixtures/fn7_argument_origins/oracle.xlsx"),
            include_bytes!(
                "../../calc-func/tests/captures/fn7_argument_origins/oracle.capture.json"
            ),
        ),
        (
            include_bytes!("../../calc-func/tests/fixtures/fn7_date_argument_origins/oracle.xlsx"),
            include_bytes!(
                "../../calc-func/tests/captures/fn7_date_argument_origins/oracle.capture.json"
            ),
        ),
    ];
    for (bytes, captured) in books {
        let profile = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa)
            .with_separators(".", " ")
            .unwrap();
        check_captured_book(bytes, captured, &[], 480, Some(profile));
    }
}

macro_rules! authored_formula_example {
    ($test:ident, $case:literal) => {
        #[cfg_attr(not(target_arch = "wasm32"), test)]
        #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
        fn $test() {
            check_captured_book(
                include_bytes!(concat!(
                    "../../../tests/corpus-examples/formulas/",
                    $case,
                    "/example.xlsx"
                )),
                include_bytes!(concat!(
                    "../../../tests/corpus-examples/formulas/",
                    $case,
                    "/oracle.capture.json"
                )),
                &[],
                1,
                None,
            );
        }
    };
}

authored_formula_example!(
    dc_ebb5__groupby_shows_aggregate_and_field_headers,
    "groupby-multiple-aggregates"
);
authored_formula_example!(
    dc_ebb6__regex_extracts_whole_match_with_inner_capture,
    "extract-json-pair"
);
authored_formula_example!(dc_ebb6__regex_captures_feed_reduce, "reduce-expand-pairs");
authored_formula_example!(
    dc_ebb6__regex_publishes_an_unmatched_group_as_na,
    "regex-groups-optional"
);
authored_formula_example!(dc_ebb6__regex_extracts_with_lookbehind, "regex-lookbehind");
authored_formula_example!(
    dc_ebb6__regex_resolves_named_backreference,
    "regex-named-group-backref"
);
authored_formula_example!(
    dc_ebb7__regex_replacement_counts_whole_words,
    "regex-count-boundary"
);
authored_formula_example!(
    dc_ebb7__regex_replacement_pads_components,
    "regex-pad-components"
);
authored_formula_example!(
    dc_ebb7__regex_replacement_reorders_groups,
    "regex-replace-group-order"
);

// dc-ebb.11: reverse XLOOKUP over an array of lookup values, beside UNIQUE's labels in HSTACK.
authored_formula_example!(
    dc_ebb11__reverse_xlookup_values_stack_beside_unique_labels,
    "lookup-last-row-per-key"
);

fn check_captured_book(
    bytes: &[u8],
    captured: &[u8],
    sheets: &[&str],
    expected_count: usize,
    locale: Option<calc_host::FormatProfile>,
) {
    let capture = calc_verdict::CaptureRecord::decode(captured).unwrap();
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            locale,
            ..HostOptions::default()
        },
    )
    .unwrap();
    assert!(book.dispatch(SkinIntent::Rebuild).accepted());
    for _ in 0..128 {
        if !book.has_pending_calculation() {
            break;
        }
        book.advance_calculation();
    }
    assert!(!book.has_pending_calculation());
    let mut checked = 0;
    for observed in &capture.observations {
        if !sheets.is_empty() && !sheets.contains(&observed.cell.sheet()) {
            continue;
        }
        let sheet = book
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == observed.cell.sheet())
            .unwrap()
            .id();
        let at = CellKey::new(sheet, observed.cell.row(), observed.cell.column()).unwrap();
        let expected = observed
            .observation
            .expected()
            .expect("a value observation");
        let mut expected_cells = vec![(at, expected)];
        if let Some(array) = expected.as_array() {
            let extent = book
                .host()
                .spill_area(at)
                .expect("the recorded array must spill");
            assert_eq!(extent.first(), at);
            assert_eq!(
                (extent.last().row() - at.row() + 1) as usize,
                array.shape().rows
            );
            assert_eq!(
                (extent.last().column() - at.column() + 1) as usize,
                array.shape().cols
            );
            expected_cells.clear();
            for row in 0..array.shape().rows {
                for column in 0..array.shape().cols {
                    expected_cells.push((
                        CellKey::new(sheet, at.row() + row as u32, at.column() + column as u32)
                            .unwrap(),
                        array.get(row, column).unwrap(),
                    ));
                }
            }
        }
        for (cell, expected) in expected_cells {
            let page = project(book.host(), &ProjectionRequest { cells: vec![cell] }).unwrap();
            let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else {
                panic!(
                    "the recorded selection must calculate: {:?}",
                    page.cells()[0]
                );
            };
            assert_eq!(value, expected, "{}!{cell:?}", observed.cell.sheet());
            assert!(
                value.callable_value().is_none(),
                "cell publication keeps no callable"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, expected_count);
}

fn shown(session: &HostSession, at: CellKey) -> String {
    let projection =
        project(session.host(), &ProjectionRequest { cells: vec![at] }).expect("projected");
    let text = |value: &calc_value::CalcValue| match value.core_ref() {
        CoreRef::Number(n) => format!("{n}"),
        CoreRef::Text(t) => format!("{:?}", String::from_utf16_lossy(t.utf16_code_units())),
        CoreRef::Logical(b) => format!("{b}"),
        CoreRef::Error(code) => format!("{code:?}"),
        other => format!("{other:?}"),
    };
    match projection.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => text(value),
        // What a Manual workbook shows of an entry until the next calculation.
        ProjectedValue::Stale(stale) if session.host().calc_mode() == CalcMode::Manual => {
            stale.last_value().map_or_else(|| "nothing".to_owned(), text)
        }
        ProjectedValue::NotModeled { .. } => "not modelled".to_owned(),
        other => format!("{other:?}"),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l__offset_and_indirect_over_an_array_give_references() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..HostOptions::default()
        },
    )
    .expect("a new workbook opens");
    let sheet = session.host().sheets()[0].id();
    let at = |row: u32, column: u32| CellKey::new(sheet, row, column).expect("a cell");
    let mut enter = |row: u32, column: u32, text: &str| {
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: at(row, column),
            text: text.to_owned(),
        });
        assert!(receipt.accepted(), "{text}: {receipt:?}");
    };
    for row in 1..=6 {
        enter(row, 1, &row.to_string());
        enter(row, 2, &(10 * row).to_string());
    }
    enter(1, 3, "x");
    // Each formula in column E, four rows apart so that a spill of up to three rows has room.
    let formulas = [
        "=SUM(OFFSET(A1,{0,1,2},0))",
        "=SUM(OFFSET(A1,{0;1;2},0,2))",
        "=SUBTOTAL(9,OFFSET(A1,{0;1;2},0,2))",
        "=SUM(SUBTOTAL(9,OFFSET(A1,{0;1;2},0,2)))",
        "=N(OFFSET(A1,{0;1;2},0))",
        "=SUMIF(OFFSET(A1,{0;1},0,3),\">2\")",
        "=SUM(INDIRECT({\"A1\",\"A2\",\"B1\"}))",
        "=ROWS(OFFSET(A1,{0;1;2},0))",
        "=OFFSET(A1,{0;1;2},0)",
        "=COUNT(OFFSET(A1,{0,1,2},0))",
        "=COUNTA(OFFSET(A1,{0,1,2},0))",
        "=MAX(OFFSET(A1,{0,1,2},0,2))",
        "=AVERAGE(OFFSET(A1,{0,1,2},0))",
        "=ISREF(OFFSET(A1,{0;1},0))",
        "=AREAS(OFFSET(A1,{0;1},0))",
        "=ROW(OFFSET(A1,{0;1},0))",
        "=SUM(OFFSET(A1,{0,1,2},0)*1)",
        "=TEXT(OFFSET(A1,{0;1},0),\"0.0\")",
        "=INDEX(OFFSET(A1,{0;1},0,2),1,1)",
        "=T(OFFSET(C1,{0;1},0))",
        "=SUM(INDIRECT({\"A1:A2\",\"B1:B2\"}))",
    ];
    for (i, formula) in formulas.iter().enumerate() {
        enter(4 * i as u32 + 1, 5, formula);
    }
    let value = format!("{:?}", WorksheetErrorCode::Value);
    let expected: [&[&str]; 21] = [
        &["6"],
        &["6"],
        &["3", "5", "7"],
        &["15"],
        &["1", "2", "3"],
        &["3", "7"],
        &["13"],
        &["3"],
        &[&value, &value, &value],
        &["0"],
        &["3"],
        &["3"],
        &["2"],
        &["false"],
        &["1", "1"],
        &["1", "2"],
        &[&value],
        &[&value, &value],
        &["1", "2"],
        &["\"x\"", "\"\""],
        &["11"],
    ];
    for (i, values) in expected.iter().enumerate() {
        for (offset, value) in values.iter().enumerate() {
            let row = 4 * i as u32 + 1 + offset as u32;
            assert_eq!(
                shown(&session, at(row, 5)),
                *value,
                "{} (E{row})",
                formulas[i]
            );
        }
    }
}

/// Formulas in which an array is given to IF's condition, CHOOSE's index or a parameter that takes a reference
/// calculate as array formulas (Excel 16.0.20625, kept answers of functions-CHOOSE, functions-lifted-blanks,
/// functions-WHOLE-R5-PERCENTOF, functions-switch-reference-and-aggregate-errors and the database functions).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_i2k9s__an_array_that_selects_or_stands_for_a_reference_calculates_as_an_array() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let options = HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() };
    let mut session = HostSession::open(source, &OpenPolicy::default(), options).expect("a new workbook opens");
    let sheet = session.host().sheets()[0].id();
    let at = |row: u32, column: u32| CellKey::new(sheet, row, column).expect("a cell");
    let (value, no_ref) = (format!("{:?}", WorksheetErrorCode::Value), format!("{:?}", WorksheetErrorCode::Ref));
    let cases: [(&str, &[&str]); 17] = [
        ("=SUM(CHOOSE({1,2},A1:A3,A1:A3))", &["12"]),
        ("=COUNTA(IF({TRUE;TRUE;TRUE},Y1:Y3))", &["3"]),
        ("=MEDIAN(IF({TRUE;TRUE;TRUE},Y1:Y3))", &["0"]),
        ("=TEXTJOIN(\",\",FALSE,IF({TRUE;TRUE},Y1:Y2))", &["\"5,0\""]),
        ("=COUNT(CHOOSE({1,2},Y1,Z1))", &["2"]),
        ("=COUNT(IF({TRUE;FALSE},Z1:Z2,Y1:Y2))", &["2"]),
        ("=PERCENTOF(CHOOSE({1,2},A1,A2),3)", &["1"]),
        ("=TYPE(SWITCH(1,1,A1:A2))", &["64"]),
        ("=TYPE(IFS(TRUE,A1:A2))", &["64"]),
        ("=DSUM(IF(TRUE,{1,2}),1,D1:D2)", &[&value, &value]),
        ("=DGET(IF(TRUE,{1,2}),1,D1:D2)", &[&value, &value]),
        ("=COUNTBLANK(IF(TRUE,{1,2}))", &[&value, &value]),
        ("=PHONETIC(IF(TRUE,{1,2}))", &[&value, &value]),
        ("=GETPIVOTDATA(\"x\",IF(TRUE,{1,2}))", &[&no_ref, &no_ref]),
        ("=GETPIVOTDATA({\"Sales\",\"Cost\"},A1)", &[&no_ref, &no_ref]),
        ("=SUM(IF({1,0,0,0},A1:D1,0))", &["1"]),
        ("=DSUM(IF(TRUE,{\"K\",#N/A;\"a\",5}),\"V\",D1:D2)", &[&value, "NA"]),
    ];
    let mut enter = |row: u32, column: u32, text: &str| {
        let receipt = session.dispatch(SkinIntent::EnterCell { at: at(row, column), text: text.to_owned() });
        assert!(receipt.accepted(), "{text}: {receipt:?}");
    };
    for row in 1..=3 {
        enter(row, 1, &row.to_string());
    }
    enter(1, 25, "5");
    for (i, (formula, _)) in cases.iter().enumerate() {
        enter(2 * i as u32 + 1, 8, formula);
    }
    let mut wrong = Vec::new();
    for (i, (formula, expected)) in cases.iter().enumerate() {
        let ours: Vec<String> = (0..expected.len()).map(|n| shown(&session, at(2 * i as u32 + 1, 8 + n as u32))).collect();
        if ours != *expected {
            wrong.push(format!("{formula}: {ours:?}, Excel {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each consumer reads an array of references as Excel 16.0.20527 does (Touchstone sheet cases,
/// 2026-11-16, cell-context family reference-arrays, over 1..6 in A1:A6 and 10..60 in C1:C6).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_b1l__each_consumer_reads_an_array_of_references_as_excel() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..HostOptions::default()
        },
    )
    .expect("a new workbook opens");
    let sheet = session.host().sheets()[0].id();
    let at = |row: u32, column: u32| CellKey::new(sheet, row, column).expect("a cell");
    let mut enter = |row: u32, column: u32, text: &str| {
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: at(row, column),
            text: text.to_owned(),
        });
        assert!(receipt.accepted(), "{text}: {receipt:?}");
    };
    for row in 1..=6 {
        enter(row, 1, &row.to_string());
        enter(row, 3, &(10 * row).to_string());
    }
    let r = "OFFSET(A1,{0;1;2},0,2)";
    let cases = [
        (format!("=MIN({r})"), vec!["1"]),
        (format!("=STDEV({r})"), vec!["1"]),
        (format!("=NPV(0.1,{r})"), vec!["4.815927873779113"]),
        (format!("=SUMPRODUCT({r})"), vec!["0"]),
        (format!("=MEDIAN({r})"), vec!["Value"]),
        (format!("=MATCH(2,{r},0)"), vec!["NA"]),
        (format!("=CORREL({r},{r})"), vec!["Num"]),
        (format!("=AND({r})"), vec!["NA"]),
        (format!("=ISERROR({r})"), vec!["true", "true", "true"]),
        (format!("=IFERROR({r},0)"), vec!["0", "0", "0"]),
        (format!("=RANK(1,{r})"), vec!["2", "NA", "NA"]),
        (format!("=COUNTIFS({r},\">1\")"), vec!["1", "2", "2"]),
        (format!("=INDEX({r},2,1)"), vec!["2", "3"]),
        (format!("=ISREF(INDEX({r},1,1))"), vec!["true"]),
        (format!("=INDEX({r},2)"), vec!["Value"]),
        (format!("=REDUCE(0,{r},LAMBDA(a,v,a+v))"), vec!["6", "9"]),
        (format!("=T({r})"), vec!["\"\"", "\"\"", "\"\""]),
        // fn8 2026-11-17 (Touchstone, family reference-arrays probes): UNIQUE keeps references
        // apart by their top rows and shows each kept one as #VALUE!; ARRAYTOTEXT is #CALC! once
        // its format reads as a number.
        (format!("=UNIQUE({r})"), vec!["Value", "Value", "Value"]),
        ("=ROWS(UNIQUE(OFFSET(A1,{0;0;1},0)))".to_owned(), vec!["2"]),
        (
            "=UNIQUE(INDIRECT({\"A1\";\"B1\"}))".to_owned(),
            vec!["Value"],
        ),
        (
            "=UNIQUE(OFFSET(A1,{0;0;1},0),FALSE,TRUE)".to_owned(),
            vec!["Value"],
        ),
        (
            "=UNIQUE(OFFSET(A1,0,{0,0,2}),TRUE,TRUE)".to_owned(),
            vec!["Calc"],
        ),
        (
            "=UNIQUE(OFFSET(A1,{0;0},{0,1}),TRUE)".to_owned(),
            vec!["Value", "Value"],
        ),
        (format!("=ARRAYTOTEXT({r})"), vec!["Calc"]),
        (format!("=ARRAYTOTEXT({r},-1)"), vec!["Calc"]),
        (format!("=ARRAYTOTEXT({r},\"x\")"), vec!["Value"]),
        (format!("=ARRAYTOTEXT({r},NA())"), vec!["NA"]),
        // AGGREGATE runs once per reference given as ref2 or later; ref1's are #VALUE!.
        (format!("=AGGREGATE(9,0,A1:A2,{r})"), vec!["6", "8", "10"]),
        (
            format!("=AGGREGATE(14,0,A1:A6,OFFSET(A1,{{0;1;2}},0))"),
            vec!["6", "5", "4"],
        ),
        (
            format!("=AGGREGATE(9,0,{r},{r})"),
            vec!["Value", "Value", "Value"],
        ),
        (format!("=AGGREGATE(9,0,{r})"), vec!["Value"]),
    ];
    for (i, (formula, _)) in cases.iter().enumerate() {
        enter(4 * i as u32 + 1, 8, formula);
    }
    for (i, (formula, values)) in cases.iter().enumerate() {
        for (offset, value) in values.iter().enumerate() {
            let row = 4 * i as u32 + 1 + offset as u32;
            assert_eq!(shown(&session, at(row, 8)), *value, "{formula} (H{row})");
        }
    }
}

/// WEEKNUM with a return type outside 1-21 numbers weeks from the start the evaluation's last
/// WEEKNUM or ISOWEEKNUM left, #NUM! with none (dc-amhpx; Excel 16.0.20527, Touchstone, cell-context
/// family weeknum-pass, each case asked alone). Known only to a formula alone with WEEKNUM in its
/// workbook; a second such formula leaves the state unknown, and the call is refused. Within a formula
/// EDATE and EOMONTH end the week start (sweep280 money r13 ED1 to ED5).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_amhpx__weeknum_reads_the_week_start_its_formula_left() {
    for (formula, value) in [
        ("=WEEKNUM(45000,30)", "Num"),
        ("=WEEKNUM(45000,2)&\"|\"&WEEKNUM(45000,30)", "\"12|12\""),
        ("=WEEKNUM(45000,1)&\"|\"&WEEKNUM(45000,30)", "\"11|11\""),
        ("=ISOWEEKNUM(45000)&\"|\"&WEEKNUM(45000,30)", "\"11|12\""),
        ("=WEEKNUM(45000,13)&\"|\"&WEEKNUM(45000,30)", "Num"),
        ("=IFERROR(WEEKNUM(-1,2),0)&\"|\"&WEEKNUM(45000,30)", "Num"),
        ("=WEEKNUM(45000,30)&\"|\"&WEEKNUM(45000,2)", "not modelled"),
        ("=0*WEEKNUM(43000,2)+0*EDATE(45000,1)+WEEKNUM(43000,30)", "Num"),
    ] {
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
        let mut session = HostSession::open(
            source,
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Automatic),
                ..HostOptions::default()
            },
        )
        .expect("a new workbook opens");
        let sheet = session.host().sheets()[0].id();
        let b2 = CellKey::new(sheet, 2, 2).unwrap();
        let entered = session.dispatch(SkinIntent::EnterCell {
            at: b2,
            text: formula.to_owned(),
        });
        assert!(entered.accepted(), "{formula}");
        assert_eq!(shown(&session, b2), value, "{formula}");
        let d4 = CellKey::new(sheet, 4, 4).unwrap();
        // EDATE elsewhere only ends a week start, so the formula still begins with none. A function
        // handed WEEKNUM by name calls it, so the state is no longer known.
        if formula == "=WEEKNUM(45000,30)" {
            for (beside, value) in [
                ("=EDATE(45000,1)", "Num"),
                ("=MAP({45000,45001},EOMONTH(45000,1),LAMBDA(a,b,a+b))", "Num"),
                ("=MAP({45000,45001},WEEKNUM)", "not modelled"),
            ] {
                let enter = SkinIntent::EnterCell { at: d4, text: beside.to_owned() };
                assert!(session.dispatch(enter).accepted(), "{beside}");
                assert!(session.dispatch(SkinIntent::Rebuild).accepted());
                assert_eq!(shown(&session, b2), value, "{formula} beside {beside}");
            }
        }
        // A second formula that may call WEEKNUM: the state is no longer known.
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: d4,
                    text: "=WEEKNUM(45000,2)".to_owned(),
                })
                .accepted()
        );
        if formula == "=WEEKNUM(45000,30)" {
            assert!(session.dispatch(SkinIntent::Rebuild).accepted());
            assert_eq!(
                shown(&session, b2),
                "not modelled",
                "{formula} beside another WEEKNUM"
            );
        }
    }
}

/// Excel 20625 (dc-mlhgn). B1 holds no formula. Its #N/A is the
/// element of a valid INDEX source, while a failed reference has no shape.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__index_of_formula_text_keeps_one_cell() {
    let source = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let at = CellKey::new(session.host().sheets()[0].id(), 10, 8).unwrap();
    for (formula, value) in [
        ("=ROWS(INDEX(FORMULATEXT(B1),0))", "1"),
        ("=COLUMNS(INDEX(FORMULATEXT(OFFSET(B1,0,0)),0,0))", "1"),
        ("=N(INDEX(FORMULATEXT(B1),0,0))", "Value"),
        ("=TYPE(INDEX(FORMULATEXT(B1),0,0))", "16"),
        ("=ROWS(INDEX(FORMULATEXT(B1),1,1))", "NA"),
        ("=SUM(INDEX(FORMULATEXT(B1),2,1))", "Ref"),
        ("=ROWS(INDEX(FORMULATEXT(INDEX(B1:B2,3)),0))", "Ref"),
        ("=ROWS(INDEX(IF(TRUE,FORMULATEXT(B1)),0))", "NA"),
    ] {
        let entered = session.dispatch(SkinIntent::EnterCell {
            at,
            text: formula.to_owned(),
        });
        assert!(entered.accepted(), "{formula}");
        assert_eq!(shown(&session, at), value, "{formula}");
    }
}

/// ROW, ISFORMULA and FORMULATEXT of whole columns build their arrays, so a spill that passes the
/// sheet's edge is #SPILL! by the placement check and a consumer reads the whole array (Excel
/// 16.0.20527, Touchstone sheet cases, 2026-11-16/17, cell-context family reference-info, H10).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__whole_columns_are_built_and_placed() {
    for (formula, value) in [
        ("=ROW(C:D)", "Spill"),
        ("=ISFORMULA(C:D)", "Spill"),
        ("=FORMULATEXT(C:D)", "Spill"),
        ("=SUM(ROW(C:C))", "549756338176"),
        ("=ROWS(ISFORMULA(C:D))", "1048576"),
        ("=COUNTA(FORMULATEXT(A:A))", "1048576"),
    ] {
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
        let mut session = HostSession::open(
            source,
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Automatic),
                ..HostOptions::default()
            },
        )
        .expect("a new workbook opens");
        let sheet = session.host().sheets()[0].id();
        let h10 = CellKey::new(sheet, 10, 8).unwrap();
        let entered = session.dispatch(SkinIntent::EnterCell {
            at: h10,
            text: formula.to_owned(),
        });
        assert!(entered.accepted(), "{formula}");
        assert_eq!(shown(&session, h10), value, "{formula}");
    }
}

fn assert_calculated_spill_error(session: &HostSession, anchor: CellKey, formula: &str) {
    let page = project(session.host(), &ProjectionRequest { cells: vec![anchor] }).unwrap();
    let result = page.cells()[0].value();
    assert!(
        matches!(result, ProjectedValue::Calculated { value, calculation }
            if matches!(value.core_ref(), CoreRef::Error(WorksheetErrorCode::Spill))
                && !calculation.held_by_circular_rule()),
        "{formula} at {anchor:?}: {result:?}"
    );
}

/// Excel 20625 (dc-mlhgn, Touchstone). A source that reads the anchor
/// cannot change whether the final reference extends beyond the grid.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__an_oversized_reference_does_not_wait_for_its_source() {
    for (row, column, source_row, source_column, reader, formula) in [
        (3, 16_383, 1, 3, "=IFERROR(XFC3+101,-17)", "=OFFSET(A1,0,0,1,4)"),
        (1_048_575, 6, 3, 1, "=IFERROR(F1048575+101,-17)", "=INDEX(A1:A4,0)"),
        (2, 16_384, 2, 2, "=IFERROR(XFD2+101,-17)", "=A1:B3"),
    ] {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let anchor = at(row, column);
        let source = at(source_row, source_column);
        for (cell, text) in [(at(1, 1), "9"), (source, reader), (anchor, formula)] {
            assert!(session.dispatch(SkinIntent::EnterCell { at: cell, text: text.to_owned() }).accepted());
        }
        assert_calculated_spill_error(&session, anchor, formula);
        assert!(session.dispatch(SkinIntent::Rebuild).accepted());
        assert_calculated_spill_error(&session, anchor, formula);
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). D5 spills across F5, so
/// the reference at F3 is blocked even though F5 has no authored cell.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__another_spill_blocks_a_reference_before_the_source_read() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |r, c| CellKey::new(sheet, r, c).unwrap();
    let anchor = at(3, 6);
    let formula = "=INDEX(A1:A4,0)";
    let enter = |session: &mut HostSession, at, text: &str| {
        assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() }).accepted());
    };
    enter(&mut session, at(1, 1), "27");
    enter(&mut session, at(3, 1), "=IFERROR(F3+3,-9)");
    enter(&mut session, at(5, 4), "=SEQUENCE(1,3)");
    enter(&mut session, anchor, formula);
    assert_calculated_spill_error(&session, anchor, formula);
    assert_eq!(shown(&session, at(5, 6)), "3");
    // Break the cycle and shorten D5's spill. F3 must now fill F5.
    enter(&mut session, at(3, 1), "=IFERROR(A1+3,-9)");
    assert_calculated_spill_error(&session, anchor, formula);
    enter(&mut session, at(5, 4), "=SEQUENCE(1,2)");
    assert_eq!(shown(&session, anchor), "27");
    assert_eq!(shown(&session, at(5, 6)), "30");
}

fn manual_entry_cases() -> impl Iterator<Item = &'static str> + Clone {
    let data = include_bytes!("fixtures/excel-answers/dc-mlhgn-entry.tsv");
    std::str::from_utf8(data)
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#'))
}

fn open_manual() -> HostSession {
    open_manual_in(None)
}

fn open_manual_in(locale: Option<calc_host::FormatProfile>) -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            locale,
            ..HostOptions::default()
        },
    )
    .unwrap()
}

fn check_manual_value(session: &HostSession, line: &str, key: CellKey, expected: &str, held: bool) {
    let page = project(session.host(), &ProjectionRequest { cells: vec![key] }).unwrap();
    let ProjectedValue::Calculated { value, calculation } = page.cells()[0].value() else {
        panic!("{line} {key:?}")
    };
    assert_eq!(
        value.as_number().map(f64::to_bits),
        Some(expected.parse::<f64>().unwrap().to_bits()),
        "{line} {key:?}"
    );
    assert_eq!(calculation.held_by_circular_rule(), held, "{line} {key:?}");
}

/// A suffix inside the text requires an array formula. Outside it, the
/// ordinary spill operator also accepts a scalar formula (Excel 20625).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__indirect_distinguishes_scalar_formulas() {
    let mut session = open_manual();
    let sheet = session.host().sheets()[0].id();
    let at = |r, c| CellKey::new(sheet, r, c).unwrap();
    for (key, text) in [
        (at(1, 4), "41"),
        (at(1, 5), "=INDIRECT(\"B2#\")"),
        (at(2, 5), "=SUM(INDIRECT(\"B2\")#)"),
    ] {
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: key,
                    text: text.into()
                })
                .accepted()
        );
    }
    for (formula, expected) in [
        ("=D1+0", "Ref"),
        ("=OFFSET(D1,0,0,1)", "Ref"),
        ("=OFFSET(D1,0,0,1+0)", "41"),
    ] {
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: at(2, 2),
                    text: formula.into()
                })
                .accepted()
        );
        assert!(session.dispatch(SkinIntent::CalculateObserved).accepted());
        assert_eq!(shown(&session, at(1, 5)), expected, "{formula}");
        check_manual_value(&session, formula, at(2, 5), "41", false);
    }
}

/// Two dots in INDIRECT's text stand for the colon (docs/reviews/smart-fuzzer/indirect-dots.md, Excel
/// 16.0.20729: `A1..A2` over 15 and 35 sums to 50 in any order of its ends and with `$`; one dot,
/// three dots and two dots in R1C1 text are #REF!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn indirect_reads_two_dots_as_a_range() {
    let mut session = open_manual();
    let sheet = session.host().sheets()[0].id();
    let at = |r, c| CellKey::new(sheet, r, c).unwrap();
    let mut enter = |key, text: &str| {
        assert!(session.dispatch(SkinIntent::EnterCell { at: key, text: text.into() }).accepted());
        assert!(session.dispatch(SkinIntent::CalculateObserved).accepted());
        shown(&session, at(1, 5))
    };
    enter(at(1, 7), "15");
    enter(at(2, 7), "35");
    for (text, a1, expected) in [
        ("G1..G2", "TRUE", "50"),
        ("G2..G1", "TRUE", "50"),
        ("$G$1..$G$2", "TRUE", "50"),
        ("G1..G1", "TRUE", "15"),
        ("G1:G2", "TRUE", "50"),
        ("G1.G2", "TRUE", "Ref"),
        ("G1...G2", "TRUE", "Ref"),
        ("R1C7..R2C7", "FALSE", "Ref"),
    ] {
        assert_eq!(enter(at(1, 5), &format!("=SUM(INDIRECT(\"{text}\",{a1}))")), expected, "{text}");
    }
}

/// What Excel 16.0.20729 answered to findings of the function fuzzer (docs/reviews/smart-fuzzer/ on branch
/// codex/smart-fuzzer-findings: group-blank-first, group-tied-amounts, short-time, system-sections, table-labels, earlier-error, let-names,
/// prepend-symbol, switch-default, join-missing-flag, options-from-cells, prob-gaps, split-first-error, two-fields-one-flag,
/// text-target and two-blanks).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn function_fuzzer_findings_give_excels_answers() {
    let en_us = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    let mut session = open_manual_in(Some(en_us));
    let sheet = session.host().sheets()[0].id();
    let at = |r, c| CellKey::new(sheet, r, c).unwrap();
    let mut enter = |key, text: &str| {
        assert!(session.dispatch(SkinIntent::EnterCell { at: key, text: text.into() }).accepted());
        assert!(session.dispatch(SkinIntent::CalculateObserved).accepted());
        shown(&session, at(1, 5))
    };
    for (key, text) in [(at(1, 7), "North"), (at(1, 8), "10"), (at(2, 8), "30"), (at(1, 10), "=NA()"), (at(1, 12), "1"), (at(2, 12), "2")] {
        enter(key, text);
    }
    for (formula, expected) in [
        ("=INDEX(GROUPBY(G1:G2,H1:H2,SUM,0,0,-1,,1),1,2)", "30"),
        ("=INDEX(GROUPBY(G1:G2,H1:H2,SUM,0,0,1,,1),1,2)", "10"),
        ("=INDEX(GROUPBY(G1:G2,H1:H2,SUM,0,0,-1),1,2)", "10"),
        // A table's labels are spelled as in the first row with that value (16.0.20527, capture dch9u_functions, D449).
        ("=INDEX(GROUPBY({\"East\",\"a\";\"West\",\"b\";\"East\",\"b\";\"north\",\"a\";\"West\",\"a\";\"east\",\"c\"},{1;2;3;4;5;6},SUM,,1,,,1),3,1)", "\"East\""),
        // The last field keeps its own row's spelling (16.0.20729, engine case ms-groupedit-table).
        ("=INDEX(GROUPBY({\"a\",\"x\";\"b\",\"X\"},{1;2},SUM,0,0,,,1),2,2)", "\"X\""),
        // The first of them is the one with the lowest fields, not the first of the list (table-labels).
        ("=INDEX(GROUPBY({\"East\",\"Pen\";\"east\",\"Pad\"},{10;20},SUM,0,0,,,1),2,1)", "\"east\""),
        ("=INDEX(GROUPBY({\"east\",\"Pen\";\"East\",\"Pad\"},{10;20},SUM,0,0,3,,1),1,1)", "\"East\""),
        ("=INDEX(GROUPBY({\"east\",\"Pad\";\"East\",\"Pen\"},{10;20},SUM,0,0,,,1),2,1)", "\"east\""),
        // With three fields, the second is spelled anew under each of the first.
        ("=INDEX(GROUPBY({\"a\",\"east\",\"Pen\";\"b\",\"East\",\"Pad\";\"a\",\"EAST\",\"Zoo\"},{1;2;3},SUM,0,0,,,1),2,2)", "\"east\""),
        ("=INDEX(GROUPBY({\"a\",\"east\",\"Pen\";\"b\",\"East\",\"Pad\";\"a\",\"EAST\",\"Zoo\"},{1;2;3},SUM,0,0,,,1),3,2)", "\"East\""),
        // earlier-error: J1 is #N/A, K1 blank.
        ("=IFNA(SUMXMY2(J1,IFERROR(K1,0)),0)", "0"),
        ("=CORREL(J1,+K1)", "NA"),
        ("=PROB(J1,+K1,0)", "NA"),
        ("=CORREL(#N/A,+K1)", "NA"),
        ("=CORREL(+K1,J1)", "Value"),
        ("=CORREL(J1:J2,+K1)", "Value"),
        // switch-default: what a default works out from a blank cell is 0, the cell itself stays blank.
        ("=ISBLANK(SWITCH(1,2,0,+K1))", "false"),
        ("=SWITCH(1,2,0,3,0,IFNA(#N/A,K1))&\"\"", "\"0\""),
        ("=SWITCH(1,2,0,K1)&\"\"", "\"\""),
        ("=SWITCH(1,2,0,\"\")&\"\"", "\"\""),
        // One letter is enough for a pattern that needs one (set functions-fuzz of 2 January 2027, 11:55).
        ("=XMATCH(\"a*a\",{\"b\",\"a\"},3)", "2"),
        ("=REGEXTEST(\"10\",\"0?0$\")", "true"),
        // join-missing-flag, options-from-cells (H1:H2 is 10 and 30), prob-gaps, split-first-error, two-fields-one-flag
        ("=TEXTJOIN(\"-\",,\"North\",\"\",\"Box\")", "\"North-Box\""),
        ("=TEXTJOIN(\"-\",FALSE,\"North\",\"\",\"Box\")", "\"North--Box\""),
        ("=SUM(TRIMRANGE(H1:H2,L1:L2))", "20"),
        ("=SUM(TRIMRANGE(H1:H2,L1))", "40"),
        ("=PROB({10;\"x\"},{\"x\";1},10)", "Num"),
        ("=TEXTSPLIT(\"a,b\",{\"\",#N/A})", "Value"),
        ("=TEXTSPLIT(\"a,b\",{#N/A,\"\"})", "NA"),
        ("=SUM(GROUPBY({\"East\",\"Box\";\"West\",\"Bag\"},H1:H2,SUM,0,0,,TRUE))", "Value"),
        ("=SUM(GROUPBY({\"East\";\"West\"},H1:H2,SUM,0,0,,TRUE))", "40"),
        // text-target and two-blanks
        ("=FORECAST(\"x\",J1,+K1)", "Value"),
        ("=FORECAST.LINEAR(4,J1,IFERROR(K1,0))", "NA"),
        ("=FORECAST.LINEAR(\"x\",#N/A,+K1)", "Value"),
        ("=FORECAST.LINEAR(+K1,1/0,+K2)", "Div0"),
        ("=FORECAST(+K1,#N/A,+K2)", "NA"),
        ("=FORECAST.LINEAR(+K1,+K2,#N/A)", "Value"),
        ("=FORECAST.LINEAR(+K1,1,+K2)", "Value"),
        // prepend-symbol
        ("=COLUMNS(REGEXEXTRACT(UNICHAR(1536)&\"©\",\"\\X\",1))", "2"),
        ("=REGEXTEST(UNICHAR(1536)&\"😀\",\"^\\X$\")", "false"),
        ("=REGEXTEST(UNICHAR(1757)&\"©\",\"^\\X$\")", "false"),
        ("=REGEXTEST(UNICHAR(1536)&\"1\",\"^\\X$\")", "true"),
        ("=REGEXTEST(UNICHAR(1536)&\"A\",\"^\\X$\")", "true"),
        ("=TEXT(\"x\",\"A/P\")", "Value"),
        ("=TEXT(TRUE,\"A/P\")", "Value"),
        ("=TEXT(1,\"0;A/P\")", "Value"),
        ("=TEXT(1,\"[$-409]A/P h\")", "Value"),
        ("=TEXT(1,\"0;AM/PM\")", "\"1\""),
        ("=TEXT(\"open\",\"AM/PM\")", "\"open\""),
        ("=TEXT(45000,\"[<1]h:mm;[$-F800]yyyy-mm-dd\")", "\"2023-03-15\""),
        ("=TEXT(0.5,\"[>=1]yyyy-mm-dd;[$-F400]h:mm\")", "\"12:00\""),
        // A later section with digits writes its number (functions/text-system-tags 0042, nightly comparison of 1 January 2027).
        ("=TEXT(-1,\"[$-F800]dddd;0\")", "\"1\""),
        ("=TEXT(0,\"0;;[$-F400]\"\"off\"\"\")", "\"off\""),
        ("=TEXT(-1,\";[$-F400]\")", "\"\""),
        ("=MAX(FILTERXML(\"<log><at>2024-01-01</at><at>2024-01-02T12:00:00Z</at></log>\",\"//at\"))", "45293.5"),
        ("=FILTERXML(\"<x>2024-01-01T12:00</x>\",\"/x\")", "45292.5"),
    ] {
        assert_eq!(enter(at(1, 5), formula), expected, "{formula}");
    }
    for line in include_str!("fixtures/group-tied-amounts.tsv").lines().filter(|line| line.starts_with('=')) {
        let (formula, expected) = line.split_once('\t').expect("a formula and its text");
        assert_eq!(enter(at(1, 5), formula), format!("{expected:?}"), "{formula}");
    }
    enter(at(1, 5), "=FORMULATEXT(D1)");
    for (formula, expected) in [
        ("=sum(g1:g3)", "\"=SUM(G1:G3)\""),
        ("=let(a,1,if(a,max(a,2)))", "\"=LET(a,1,IF(a,MAX(a,2)))\""),
        // let-names
        ("=LET(Qty,12,qty)", "\"=LET(Qty,12,Qty)\""),
        ("=LAMBDA(Qty,qty)(12)", "\"=LAMBDA(Qty,Qty)(12)\""),
    ] {
        assert_eq!(enter(at(1, 4), formula), expected, "{formula}");
    }
}

/// Excel 20625 resolves a spill suffix in INDIRECT's text only at an array formula.
/// These readers previously got #REF! even when the spill was available.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__indirect_resolves_the_dynamic_anchor() {
    let rows = manual_entry_cases().filter_map(|line| line.strip_prefix("indirect\t"));
    assert_eq!(rows.clone().count(), 506);
    for line in rows {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [layout, formula, address, reader, result] = fields.as_slice() else {
            panic!("{line}");
        };
        let mut session = open_manual();
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let mut enter = |at, text: &str| {
            assert!(
                session
                    .dispatch(SkinIntent::EnterCell {
                        at,
                        text: text.into()
                    })
                    .accepted(),
                "{line}"
            );
        };
        for r in 1..=3 {
            enter(at(r, 4), &(40 + r).to_string());
        }
        if *layout == "1" {
            enter(at(5, 2), "99");
        }
        if *layout != "before" {
            enter(at(2, 2), formula);
        }
        let key = at(
            address[1..].parse().unwrap(),
            u32::from(address.as_bytes()[0] - b'A' + 1),
        );
        enter(key, reader);
        if *layout == "before" {
            enter(at(2, 2), formula);
        }
        enter(at(2, 11), "=1");
        assert!(session.dispatch(SkinIntent::CalculateObserved).accepted());
        let area = session.host().spill_area(key);
        let rows = result.split(',').count() as u32;
        let cols = result.split(',').next().unwrap().split_whitespace().count() as u32;
        assert_eq!(
            area.map(|a| (a.row_count(), a.column_count()))
                .unwrap_or((1, 1)),
            (rows, cols),
            "{line}"
        );
        for (r, row) in (key.row()..).zip(result.split(',')) {
            for (c, number) in (key.column()..).zip(row.split_whitespace()) {
                check_manual_value(&session, line, at(r, c), number, false);
            }
        }
    }
}

/// K2 makes B2 read its previous spill or a blank it is about to fill.
/// A read of the previous spill leaves the old cells in place even when
/// the new result would be shorter or obstructed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__manual_edit_reads_the_previous_spill() {
    let rows = manual_entry_cases().filter_map(|line| line.strip_prefix("prior\t"));
    assert_eq!(rows.clone().count(), 123);
    for line in rows {
        let mut fields = line.split('\t');
        let blocker = fields.next().unwrap();
        let first = fields.next().unwrap() == "first";
        let formula = fields.next().unwrap();
        let spill = fields.next().unwrap().split(',').collect::<Vec<_>>();
        let mut session = open_manual();
        // The volatile NOW control multiplies the clock by zero.
        session.set_clock(Some(46371.0));
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let mut enter = |at, text: &str| {
            assert!(
                session
                    .dispatch(SkinIntent::EnterCell {
                        at,
                        text: text.into()
                    })
                    .accepted(),
                "{line}"
            );
        };
        for r in 1..=4 {
            enter(at(r, 4), &(40 + r).to_string());
            enter(at(r, 1), &(70 + r).to_string());
        }
        let readers = match blocker {
            "blank" => [
                "IF(ISBLANK(B4),11,12)",
                "IF(ISNUMBER(B4),13,14)",
                "B4+15",
                "SUM(B4:B5)+16",
                "B2+B4+17",
            ],
            _ => {
                if blocker != "-" {
                    enter(at(5, 2), blocker);
                }
                ["ROWS(B2#)", "B2", "B3", "B4", "SUM(B2#)"]
            }
        };
        let anchor = at(2, 2);
        enter(anchor, formula);
        if first {
            enter(at(2, 11), "=1");
        }
        for (r, term) in (1..).zip(readers) {
            enter(at(r, 5), &format!("=IFERROR({term},-100)+K2*100"));
        }
        if !first {
            enter(at(2, 11), "=1");
        }
        assert!(session.dispatch(SkinIntent::CalculateObserved).accepted());
        let area = session.host().spill_area(anchor).expect(line);
        assert_eq!(
            (area.row_count(), area.column_count()),
            (spill.len() as u32, 1),
            "{line}"
        );
        for (r, n) in (2..).zip(spill) {
            check_manual_value(&session, line, at(r, 2), n, true);
        }
        for r in 1..=5 {
            check_manual_value(
                &session,
                line,
                at(r, 5),
                fields.next().unwrap(),
                r != 4 || area.contains(at(4, 2)),
            );
        }
        assert!(fields.next().is_none());
    }
}

/// Excel 20625, Touchstone. A Manual entry reads its own value once as
/// numeric zero. K2 changes before or after entry, but before CalculateFull.
/// The scalar extent can be read independently of the circular value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__manual_entry_holds_the_first_self_read() {
    let cases = manual_entry_cases().filter(|line| {
        !line.starts_with("prior\t") && !line.starts_with("indirect\t")
    });
    let (deferred, entries): (Vec<_>, Vec<_>) =
        cases.partition(|line| line.starts_with("deferred\t"));
    assert_eq!(entries.len(), 79);
    assert_eq!(deferred.len(), 4);
    // A batch Edit, unlike EnterCell, leaves the first evaluation to
    // the workbook command. A self-read still sees zero on that pass.
    for line in deferred {
        let (_, fields) = line.split_once('\t').unwrap();
        let (formula, expected) = fields.split_once('\t').unwrap();
        let mut session = open_manual();
        let at = CellKey::new(session.host().sheets()[0].id(), 2, 32).unwrap();
        let edits = session.prepare_cell_entry(at, formula).unwrap();
        assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
        assert!(session.dispatch(SkinIntent::Recalculate).accepted());
        let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
        let ProjectedValue::Calculated { value, calculation } = page.cells()[0].value() else {
            panic!("{line}");
        };
        assert_eq!(
            value.as_number().map(f64::to_bits),
            Some(expected.parse::<f64>().unwrap().to_bits()),
            "{line}"
        );
        assert!(calculation.held_by_circular_rule(), "{line}");
    }
    for line in entries {
        let mut fields = line.split('\t');
        let previous = fields.next().unwrap();
        let first = fields.next().unwrap() == "first";
        let (held, array) = match fields.next().unwrap() {
            "shape" => (false, false),
            "scalar" => (true, false),
            "array" => (true, true),
            _ => panic!("{line}"),
        };
        let formula = fields.next().unwrap();
        let values = fields.next().unwrap();
        let height = values.split(',').count() as u32;
        let width = values.split(' ').count() as u32;
        let child = height > 1;
        let readers = fields.collect::<Vec<_>>();
        let mut session = open_manual();
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let mut enter = |at, text: &str| {
            assert!(
                session
                    .dispatch(SkinIntent::EnterCell {
                        at,
                        text: text.into()
                    })
                    .accepted(),
                "{line}"
            );
        };
        let anchor = at(2, 2);
        enter(at(1, 2), "23");
        if previous != "-" {
            enter(anchor, previous);
        }
        if first {
            enter(at(2, 11), "=1");
        }
        enter(anchor, formula);
        // A one-cell dynamic array can hold its shape without filling B3.
        let probes: &[_] = match readers.len() {
            7 => &[
                (at(1, 5), "=B2+100", held),
                (at(2, 5), "=IFERROR(ROWS(B2#),-115)", array),
                (at(3, 5), "=B3+200", child),
                (at(4, 5), "=IFERROR(INDEX(B2:B4,1)+300,-117)", held),
                (at(1, 6), "=B2+K2*400", held),
                (at(2, 6), "=E1+K2*500", held),
                (at(3, 6), "=B3+K2*600", child),
            ],
            5 => &[
                (at(1, 5), "=IFERROR(ROWS(B2#),-9)+K2*20", array),
                (at(2, 5), "=IFERROR(COLUMNS(B2#),-7)+K2*30", array),
                (at(3, 5), "=B2+K2*40", held),
                (at(4, 5), "=IFERROR(SUM(B2#),-5)+K2*50", held),
                (at(5, 5), "=B3+K2*60", child),
            ],
            _ => panic!("{line}"),
        };
        let (before, after) = probes.split_at(if readers.len() == 7 { 4 } else { 5 });
        for &(key, text, _) in before {
            enter(key, text);
        }
        if !first {
            enter(at(2, 11), "=1");
        }
        for &(key, text, _) in after {
            enter(key, text);
        }
        if held {
            let page = project(session.host(), &ProjectionRequest { cells: vec![anchor] }).unwrap();
            let ProjectedValue::Stale(pending) = page.cells()[0].value() else {
                panic!("entry must still require calculation: {line}");
            };
            let first_value = values.split([',', ' ']).next().unwrap().parse::<f64>().unwrap();
            assert_eq!(
                pending.displayed_value().and_then(|v| v.as_number()).map(f64::to_bits),
                Some(first_value.to_bits()),
                "{line}"
            );
            assert!(pending.last_calculation().unwrap().held_by_circular_rule());
        }
        assert!(session.dispatch(SkinIntent::CalculateObserved).accepted());
        let area = session.host().spill_area(anchor);
        assert_eq!(
            area.map(|a| (a.row_count(), a.column_count()))
                .unwrap_or((1, 1)),
            (height, width),
            "{line}"
        );
        for (row, cells) in (2..).zip(values.split(',')) {
            for (col, n) in (2..).zip(cells.split(' ')) {
                check_manual_value(&session, line, at(row, col), n, held);
            }
        }
        for (&(key, _, held), n) in probes.iter().zip(readers) {
            check_manual_value(&session, line, key, n, held);
        }
    }
}

/// Excel 16.0.20625.20206, Touchstone 2026-12-15 (dc-mlhgn). K2 moves
/// the source onto B2 and exchanges its dimensions. B2 reads the anchor
/// or a child. Both edits leave the previous six cells on display.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__a_circular_edit_holds_the_published_reference_spill() {
    let data = include_bytes!("fixtures/excel-answers/dc-mlhgn-spill.tsv");
    let cases = std::str::from_utf8(data)
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#'));
    assert_eq!(cases.clone().count(), 8);
    for line in cases {
        let mut fields = line.split('\t');
        let formula = fields.next().unwrap();
        let reader = fields.next().unwrap();
        let rows: u32 = fields.next().unwrap().parse().unwrap();
        let cols: u32 = fields.next().unwrap().parse().unwrap();
        let expected: Vec<f64> = fields.map(|v| v.parse().unwrap()).collect();
        assert_eq!(expected.len(), 15);
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Automatic),
                ..HostOptions::default()
            },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let enter = |session: &mut HostSession, at, text: &str| {
            assert!(
                session
                    .dispatch(SkinIntent::EnterCell {
                        at,
                        text: text.into()
                    })
                    .accepted()
            );
        };
        let anchor = at(4, 6);
        for c in 1..=6 {
            for r in 1..=3 {
                if (r, c) != (2, 2) {
                    enter(&mut session, at(r, c), &(10 * c + r).to_string());
                }
            }
        }
        enter(&mut session, anchor, formula);
        enter(&mut session, at(2, 2), reader);
        // The extra term distinguishes a held reader from one recalculated
        // against the old dimensions or old values after the edit.
        for (row, expr) in (1..).zip(["ROWS(F4#)", "COLUMNS(F4#)", "F4", "G5", "SUM(F4#)"]) {
            enter(&mut session, at(row, 13), &format!("={expr}+K2*100"));
        }
        for (edit, held) in [(None, false), (Some("=1"), true), (Some(""), false)] {
            if let Some(text) = edit {
                enter(&mut session, at(2, 11), text);
            }
            let area = session
                .host()
                .spill_area(anchor)
                .expect("F4 still owns its spill");
            assert_eq!((area.row_count(), area.column_count()), (rows, cols));
            let mut cells = vec![at(2, 2)];
            cells.extend((0..9).map(|i| at(4 + i / 3, 6 + i % 3)));
            cells.extend((1..=5).map(|r| at(r, 13)));
            let page = project(session.host(), &ProjectionRequest { cells }).unwrap();
            for (cell, n) in page.cells().iter().zip(&expected) {
                if *n == 0.0 {
                    assert!(matches!(cell.value(), ProjectedValue::Empty), "{cell:?}");
                    continue;
                }
                let ProjectedValue::Calculated { value, calculation } = cell.value() else {
                    panic!("{formula}, {reader}, {edit:?}: {cell:?}");
                };
                assert_eq!(
                    calculation.held_by_circular_rule(),
                    held,
                    "{formula}, {reader}, {edit:?}"
                );
                assert_eq!(value.as_number().map(f64::to_bits), Some(n.to_bits()));
            }
        }
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). I1 still owns I3 even
/// when one of the source values needs the competing anchor F3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__a_pending_reference_keeps_its_spill_shape() {
    for (owner, reader) in [
        ("=C1:C4", 1),
        ("=INDEX(C1:C4,0)", 1),
        ("=OFFSET(C1,0,0,4)", 1),
        ("=IF(K1,C1:C4,C1:C2)", 2),
    ] {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let anchor = at(3, 6);
        let formula = "=INDEX(A1:D1,1,0)";
        let enter = |session: &mut HostSession, at, text: &str| {
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() }).accepted());
        };
        enter(&mut session, at(1, 1), "37");
        enter(&mut session, at(1, 11), "1");
        enter(&mut session, at(1, 3), "19");
        enter(&mut session, at(2, 3), "17");
        enter(&mut session, at(3, 3), "31");
        enter(&mut session, at(reader, 3), "=IFERROR(F3+43,-67)");
        enter(&mut session, at(1, 9), owner);
        assert_eq!(shown(&session, at(3, 9)), "31");
        enter(&mut session, anchor, formula);
        assert_calculated_spill_error(&session, anchor, formula);
        assert_eq!(shown(&session, at(3, 9)), "31");
        // C2 reads F3 but is outside its source. K1 can shorten
        // the first spill without changing either spill formula.
        if reader == 2 {
            assert_eq!(shown(&session, at(2, 3)), "-67");
            enter(&mut session, at(1, 11), "0");
            assert_eq!(shown(&session, at(2, 3)), "80");
        } else {
            enter(&mut session, at(1, 3), "19");
            enter(&mut session, at(1, 9), "=C1:C2");
        }
        assert_eq!(shown(&session, anchor), "37");
        assert_eq!(shown(&session, at(3, 9)), "0");
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). A3 needs F3's result, but
/// F3 can establish that its range will not fit without reading A3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__blocked_reference_does_not_wait_for_its_source() {
    for formula in ["=INDEX(A1:A4,0)", "=OFFSET(A1,0,0,4)", "=A1:A4"] {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let enter = |session: &mut HostSession, at, text: &str| {
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() }).accepted());
        };
        let anchor = at(3, 6);
        for (cell, text) in [(at(1, 1), "9"), (at(6, 6), "blocked"), (at(3, 1), "=IFERROR(F3,-17)"), (anchor, formula)] {
            enter(&mut session, cell, text);
        }
        let check = |session: &HostSession| {
            assert_calculated_spill_error(session, anchor, formula);
            assert_eq!(session.host().blocked_spill_area(anchor).map(|a| a.last()), Some(at(6, 6)));
        };
        check(&session);
        assert!(session.dispatch(SkinIntent::Rebuild).accepted());
        check(&session);
        // Remove the cycle, then the blocker. The reservation must be
        // invalidated and the original source read on the next spill.
        enter(&mut session, at(3, 1), "12");
        check(&session);
        enter(&mut session, at(6, 6), "");
        assert_eq!(shown(&session, anchor), "9");
        assert_eq!(shown(&session, at(5, 6)), "12");
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). A formula occupying a spill
/// cell blocks B2 even when that formula itself needs B2's value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__a_formula_reading_the_anchor_blocks_its_spill() {
    for formula in ["=INDEX(B1:B4,0)", "=OFFSET(B1,0,0,4)", "=B1:B4"] {
        for blocker in [3, 5] {
            let mut session = HostSession::open(
                Arc::new(MemorySource::new(calc_host::blank_package())),
                &OpenPolicy::default(),
                HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() },
            )
            .unwrap();
            let sheet = session.host().sheets()[0].id();
            let at = |row| CellKey::new(sheet, row, 2).unwrap();
            for (row, text) in [(1, "12"), (blocker, "=IFERROR(B2,-11)"), (2, formula)] {
                let entered = session.dispatch(SkinIntent::EnterCell { at: at(row), text: text.to_owned() });
                assert!(entered.accepted(), "{formula}");
            }
            let check = |session: &HostSession| {
                let page = project(session.host(), &ProjectionRequest { cells: vec![at(2)] }).unwrap();
                let result = page.cells()[0].value();
                assert!(
                    matches!(result, ProjectedValue::Calculated { value, calculation }
                        if matches!(value.core_ref(), CoreRef::Error(WorksheetErrorCode::Spill))
                            && !calculation.held_by_circular_rule()),
                    "{formula} with B{blocker}: {result:?}"
                );
            };
            check(&session);
            assert!(session.dispatch(SkinIntent::Rebuild).accepted());
            check(&session);
        }
    }
}

/// Excel 20625 (dc-mlhgn, Touchstone). In a range that includes
/// the new spill's anchor the anchor is numeric zero. Children are
/// empty, and a source preceding the anchor keeps its value. That was read under Manual calculation.
/// Under Automatic calculation the formula is on a circular reference: 0 and no spill (Excel
/// 16.0.20729, engine cases gc-footprint-*).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__a_dynamic_range_can_include_its_anchor() {
    for (formula, expected) in [
        ("=OFFSET(B1:B3,0,0)", &["10", "0", "0"][..]),
        ("=INDEX(B1:B3,0,0)", &["10", "0", "0"]),
        ("=XLOOKUP(1,{1},B1:B3)", &["10", "0", "0"]),
        ("=B1:B3+1", &["11", "1", "1"]),
        ("=ISBLANK(B1:B3)", &["false", "false", "true"]),
        ("=B1:B3&\"!\"", &["\"10!\"", "\"0!\"", "\"!\""]),
        ("=B2+SEQUENCE(2)", &["1", "2"]),
        ("=SUM(B1:B4)+SEQUENCE(2)", &["11", "12"]),
    ] {
        for mode in [CalcMode::Manual, CalcMode::Automatic] {
            let mut session = HostSession::open(
                Arc::new(MemorySource::new(calc_host::blank_package())),
                &OpenPolicy::default(),
                HostOptions {
                    calc_mode: Some(mode),
                    ..HostOptions::default()
                },
            )
            .unwrap();
            let sheet = session.host().sheets()[0].id();
            let at = |row| CellKey::new(sheet, row, 2).unwrap();
            for (row, text) in [(1, "10"), (2, formula)] {
                let entered = session.dispatch(SkinIntent::EnterCell {
                    at: at(row),
                    text: text.to_owned(),
                });
                assert!(entered.accepted(), "{formula}");
            }
            let check = |session: &HostSession| {
                if mode == CalcMode::Automatic {
                    assert_eq!(session.host().spill_area(at(2)), None, "{formula}");
                    assert_eq!(shown(session, at(2)), "0", "{formula}");
                    return;
                }
                assert_eq!(
                    session.host().spill_area(at(2)).map(|a| a.last()),
                    Some(at(1 + expected.len() as u32)),
                    "{formula}"
                );
                for (index, value) in expected.iter().enumerate() {
                    assert_eq!(shown(session, at(2 + index as u32)), *value, "{formula}");
                }
            };
            check(&session);
            if mode == CalcMode::Automatic {
                assert!(session.dispatch(SkinIntent::Rebuild).accepted());
                check(&session);
            }
        }
    }
}

/// A formula reads the cells its own spill occupies as blank, when it is entered and each time it
/// is calculated again with its spill in place, and its spill does not feed back (Excel P05,
/// 16.0.20527 through Touchstone sheet cases: cell-context family spill-placement own-*, and
/// fn8's re-evaluation probes 2026-11-17, a layout holding the formula in A1 read after a full
/// calculation and after each recalculation, R2 dnacalc-evidence/research/fn8-20261117-step4/).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__a_spill_over_cells_it_reads_reads_them_as_blank() {
    for (formula, expected) in [
        ("=SEQUENCE(3)+A3", ["1", "2", "3"]),
        ("=SEQUENCE(3)+A3+0*RAND()", ["1", "2", "3"]),
        ("=A2:A4&\"\"", ["\"\"", "\"\"", "\"\""]),
        ("=ISBLANK(A2:A4)", ["true", "true", "true"]),
        ("=OFFSET(B1,1,-1,3)+0*RAND()", ["0", "0", "0"]),
    ] {
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
        let mut session = HostSession::open(
            source,
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Automatic),
                ..HostOptions::default()
            },
        )
        .expect("a new workbook opens");
        let sheet = session.host().sheets()[0].id();
        let at = |row| CellKey::new(sheet, row, 1).unwrap();
        let spill = |session: &HostSession| -> Vec<String> {
            (1..=3).map(|row| shown(session, at(row))).collect()
        };
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: at(1),
                    text: formula.to_owned(),
                })
                .accepted()
        );
        assert_eq!(spill(&session), expected, "{formula} entered");
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: CellKey::new(sheet, 1, 5).unwrap(),
                    text: "7".to_owned(),
                })
                .accepted()
        );
        assert_eq!(
            spill(&session),
            expected,
            "{formula} after an edit elsewhere"
        );
        assert!(session.dispatch(SkinIntent::Rebuild).accepted());
        assert_eq!(
            spill(&session),
            expected,
            "{formula} after a full calculation"
        );
    }
}

/// Touchstone Excel 16.0.20625.20108, rv1 mode-3 sheet cases.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_233__regex_lookup_and_shape_validation() {
    let layouts: [(&[(u32, u32, &str)], &[(&str, &str, &str)]); 3] = [
        (
            &[
                (1, 1, "a"),
                (2, 1, "b"),
                (1, 2, "x"),
                (2, 2, "b"),
                (1, 3, "10"),
                (2, 3, "20"),
                (1, 4, "30"),
                (2, 4, "40"),
            ],
            &[
                (
                    "matrix_union",
                    "=XLOOKUP(\"a\",A1:B2,(C1:C2,D1:D2),,3)",
                    "error:Value",
                ),
                ("matrix", "=XLOOKUP(\"a\",A1:B2,C1:C2,,3)", "error:Value"),
                (
                    "vector_union",
                    "=XLOOKUP(\"a\",A1:A2,(C1:C2,D1:D2),,3)",
                    "error:NA",
                ),
                (
                    "matrix_union_exact",
                    "=XLOOKUP(\"a\",A1:B2,(C1:C2,D1:D2),,0)",
                    "error:Value",
                ),
                (
                    "matrix_invalid_search",
                    "=XLOOKUP(\"a\",A1:B2,C1:C2,,3,8)",
                    "error:Value",
                ),
                (
                    "matrix_binary_search",
                    "=XLOOKUP(\"a\",A1:B2,C1:C2,,3,2)",
                    "error:Value",
                ),
                (
                    "vector_match",
                    "=XLOOKUP(\"^a$\",A1:A2,C1:C2,,3)",
                    "0x4024000000000000",
                ),
                (
                    "vector_no_match",
                    "=XLOOKUP(\"^c$\",A1:A2,C1:C2,\"fallback\",3)",
                    "text:fallback",
                ),
                (
                    "vector_bad_pattern",
                    "=XLOOKUP(\"[\",A1:A2,C1:C2,\"fallback\",3)",
                    "error:Value",
                ),
                ("xmatch_matrix", "=XMATCH(\"a\",A1:B2,3)", "error:Value"),
                (
                    "xmatch_vector",
                    "=XMATCH(\"^a$\",A1:A2,3)",
                    "0x3ff0000000000000",
                ),
                ("xmatch_no_match", "=XMATCH(\"^c$\",A1:A2,3)", "error:NA"),
            ],
        ),
        (
            &[
                (1, 1, "a"),
                (2, 1, "a"),
                (3, 1, "A"),
                (5, 1, "z"),
                (1, 2, "1"),
                (2, 2, "2"),
                (1, 3, "10"),
                (2, 3, "20"),
                (3, 3, "30"),
                (1, 4, "#DIV/0!"),
                (2, 4, "a"),
                (3, 4, "b"),
                (1, 8, "'1"),
                (2, 8, "'2"),
                (1, 11, "x"),
                (2, 11, "=\"\""),
            ],
            &[
                (
                    "xlookup_binary",
                    "=XLOOKUP(\"a\",A1:A3,C1:C3,,3,2)",
                    "error:Value",
                ),
                ("xmatch_binary", "=XMATCH(\"a\",A1:A3,3,2)", "error:Value"),
                (
                    "xmatch_binary_reverse",
                    "=XMATCH(\"a\",A1:A3,3,-2)",
                    "error:Value",
                ),
                (
                    "xmatch_case",
                    "=XMATCH(\"^A$\",A1:A3,3,1)",
                    "0x4008000000000000",
                ),
                (
                    "xmatch_reverse",
                    "=XMATCH(\"^a$\",A1:A3,3,-1)",
                    "0x4000000000000000",
                ),
                (
                    "xmatch_numeric_data",
                    "=XMATCH(\"^1$\",B1:B2,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "xmatch_numeric_key",
                    "=XMATCH(1,H1:H2,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "xmatch_number_exact",
                    "=XMATCH(1,B1:B2,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "xmatch_blank_key",
                    "=XMATCH(J1,A1:A3,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "xmatch_empty_pattern",
                    "=XMATCH(\"\",A1:A3,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "xmatch_empty_with_blank",
                    "=XMATCH(\"^$\",A4:A5,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "xmatch_empty_with_text",
                    "=XMATCH(\"^$\",K1:K2,3)",
                    "0x4000000000000000",
                ),
                (
                    "xmatch_error_before_hit",
                    "=XMATCH(\"^a$\",D1:D3,3)",
                    "0x4000000000000000",
                ),
                (
                    "xmatch_error_no_hit",
                    "=XMATCH(\"^c$\",D1:D3,3)",
                    "error:NA",
                ),
                (
                    "xmatch_invalid_on_numbers",
                    "=XMATCH(\"[\",B1:B2,3)",
                    "error:Value",
                ),
                (
                    "xmatch_invalid_search",
                    "=XMATCH(\"a\",A1:A3,3,8)",
                    "error:Value",
                ),
            ],
        ),
        (
            &[
                (1, 1, "a"),
                (2, 1, "b"),
                (1, 2, "1.25"),
                (2, 2, "2.5"),
                (3, 2, "1e20"),
                (4, 2, "1e22"),
                (1, 3, "10"),
                (2, 3, "20"),
                (1, 4, "#DIV/0!"),
                (2, 4, "a"),
                (1, 5, "FALSE"),
                (2, 5, "TRUE"),
                (5, 5, "abc"),
                (1, 6, "'FALSE"),
                (2, 6, "'TRUE"),
            ],
            &[
                (
                    "regex_error_spelling",
                    "=XMATCH(\"^#DIV/0!$\",D1:D2,3)",
                    "error:NA",
                ),
                (
                    "regex_logical_data",
                    "=XMATCH(\"^TRUE$\",E1:E2,3)",
                    "0x4000000000000000",
                ),
                (
                    "regex_logical_key",
                    "=XMATCH(TRUE,F1:F2,3)",
                    "0x4000000000000000",
                ),
                (
                    "regex_decimal_data",
                    "=XMATCH(\"^1[.]25$\",B1:B2,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "regex_scientific_data",
                    "=XMATCH(\"^1E[+]20$\",B3:B4,3)",
                    "0x3ff0000000000000",
                ),
                (
                    "regex_blank_reverse",
                    "=XMATCH(\"^$\",E4:E6,3,-1)",
                    "0x4008000000000000",
                ),
                (
                    "regex_union_lookup",
                    "=XMATCH(\"a\",(A1:A2,C1:C2),3)",
                    "error:NA",
                ),
                (
                    "matrix_union_smaller",
                    "=XLOOKUP(\"a\",A1:B2,(C1:C2,F1:F2),,-1)",
                    "error:Value",
                ),
                (
                    "matrix_union_larger",
                    "=XLOOKUP(\"a\",A1:B2,(C1:C2,F1:F2),,1)",
                    "error:Value",
                ),
                (
                    "matrix_union_wildcard",
                    "=XLOOKUP(\"a\",A1:B2,(C1:C2,F1:F2),,2)",
                    "error:Value",
                ),
            ],
        ),
    ];
    let mut matched = 0;
    let mut count = 0;
    let mut refused = 0;
    for (inputs, cases) in layouts {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Automatic),
                ..HostOptions::default()
            },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |row, col| CellKey::new(sheet, row, col).unwrap();
        let mut enter = |key, text: &str| {
            let receipt = session.dispatch(SkinIntent::EnterCell {
                at: key,
                text: text.into(),
            });
            assert!(receipt.accepted(), "{text}: {receipt:?}");
        };
        for &(row, col, value) in inputs {
            enter(at(row, col), value);
        }
        let probe = |index| at(1 + 6 * index as u32, 13);
        for (index, &(_, formula, _)) in cases.iter().enumerate() {
            enter(probe(index), formula);
        }
        for (index, &(id, formula, expected)) in cases.iter().enumerate() {
            let page = project(
                session.host(),
                &ProjectionRequest {
                    cells: vec![probe(index)],
                },
            )
            .unwrap();
            let actual = match page.cells()[0].value() {
                ProjectedValue::Calculated { value, .. } => {
                    calc_verdict::encode_result(value).unwrap()
                }
                ProjectedValue::NotModeled { .. } => {
                    refused += 1;
                    "not modelled".to_owned()
                }
                other => panic!("{formula}: {other:?}"),
            };
            count += 1;
            if actual == expected {
                matched += 1;
            } else {
                println!(
                    "lookup witness {}",
                    serde_json::json!({"id":id,"formula":formula,"expected":expected,"actual":actual})
                );
            }
        }
    }
    println!("Lookup matched {matched}/{count} Excel readings, {refused} refusals");
    assert_eq!(matched, count);
}

/// dc-1yqlq: Excel 16.0.20625 through Touchstone (lane fxc1, 2026-12-11, Formula2; the
/// cell-context family toolpak-ranges). A ToolPak function's value argument is #VALUE! for a
/// two-cell range, even inside the range's rows, and lifts over an array constant; the .INTL
/// weekend lifts over a range; T reads a range at its first cell and lifts over an array constant.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1yqlq__toolpak_arguments_refuse_ranges_and_t_reads_the_first_cell() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..HostOptions::default()
        },
    )
    .expect("a new workbook opens");
    let sheet = session.host().sheets()[0].id();
    let at = |row: u32, column: u32| CellKey::new(sheet, row, column).expect("a cell");
    let mut enter = |row: u32, column: u32, text: &str| {
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: at(row, column),
            text: text.to_owned(),
        });
        assert!(receipt.accepted(), "{text}: {receipt:?}");
    };
    enter(2, 1, "x");
    enter(3, 1, "q");
    enter(2, 2, "40000");
    enter(3, 2, "41000");
    enter(2, 5, "1");
    enter(3, 5, "11");
    let value = format!("{:?}", WorksheetErrorCode::Value);
    let cases: [(u32, u32, &str, &[&str]); 6] = [
        (3, 8, "=EOMONTH(B2:B3,0)", &[&value]),
        (3, 9, "=EOMONTH({40000;41000},0)", &["40025", "41029"]),
        (3, 10, "=WORKDAY.INTL(40000,5,E2:E3)", &["40007", "40005"]),
        (3, 11, "=T({0;0})", &["\"\"", "\"\""]),
        (31, 1, "=T(A2:A3)", &["\"x\""]),
        (33, 1, "=ROWS(T(A2:A3))", &["1"]),
    ];
    for (row, column, formula, _) in cases {
        enter(row, column, formula);
    }
    for (row, column, formula, values) in cases {
        for (offset, value) in values.iter().enumerate() {
            assert_eq!(shown(&session, at(row + offset as u32, column)), *value, "{formula}");
        }
        assert_eq!(shown(&session, at(row + values.len() as u32, column)), "Empty", "{formula} spills no further");
    }
}

/// dc-mlhgn: a reference whose spill holds its own anchor (`=AC1:AC100000` in AC1, the R1C1
/// reading of `=LET(B2,5,C)` there) is placed by work that grows in proportion to the spill. Its
/// placement check reads the area cell by cell; each read was looked up against every read stamped
/// before it, so the time grew with the square of the spill (100,000 rows took 240 s). Reads
/// that follow each other are now stamped as one (dc-v3ikr.58). Every count
/// of the entry and of the recalculation after it, at twice the spill, is at most twice the count,
/// with the spill's values unchanged: Excel's 0 in each cell (16.0.20625 through the cell-context
/// service, 2026-12-20, money-r15-rh `=AC1:AC5`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlhgn__a_spill_over_its_own_anchor_takes_work_in_proportion_to_its_size() {
    let work = |mode, formula: &dyn Fn(u32) -> String, rows: u32| {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(mode), ..HostOptions::default() },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |row| CellKey::new(sheet, row, 29).unwrap();
        let text = formula(rows);
        let _ = calc_host::take_spill_work();
        let entered = session.dispatch(SkinIntent::EnterCell { at: at(1), text: text.clone() });
        let mut work = vec![calc_host::take_spill_work()];
        assert!(entered.accepted(), "{text}");
        // A recalculation of the placed spill reads its own anchor lazily on a Manual workbook.
        assert!(session.dispatch(SkinIntent::Recalculate).accepted(), "{text}");
        work.push(calc_host::take_spill_work());
        // Under Automatic calculation it is on a circular reference, without a spill (16.0.20729, gc-footprint-*).
        let spill = (mode == CalcMode::Manual).then(|| at(rows));
        assert_eq!(session.host().spill_area(at(1)).map(|a| a.last()), spill, "{text} {mode:?}");
        if spill.is_none() {
            return work;
        }
        // A Manual workbook shows the entry's held result until it recalculates.
        let page = project(session.host(), &ProjectionRequest { cells: vec![at(1), at(2), at(rows)] }).unwrap();
        for cell in page.cells() {
            let value = match cell.value() {
                ProjectedValue::Calculated { value, .. } => Some(value),
                ProjectedValue::Stale(stale) if mode == CalcMode::Manual => stale.last_value(),
                _ => None,
            };
            assert_eq!(value.and_then(|v| v.as_number()), Some(0.0), "{text} {mode:?}: {:?}", cell.value());
        }
        work
    };
    let formulas: [&dyn Fn(u32) -> String; 2] =
        [&|rows| format!("=AC1:AC{rows}"), &|rows| format!("=OFFSET(AC1,0,0,{rows},1)")];
    for mode in [CalcMode::Manual, CalcMode::Automatic] {
        for formula in formulas {
            let (once, twice) = (work(mode, formula, 2000), work(mode, formula, 4000));
            let text = formula(2000);
            assert!(once[0].cell_reads >= 1999 && once[0].stamp_lookups <= 8, "{text} {mode:?}: {once:?}");
            let counts = |w: calc_host::SpillWork| {
                [
                    w.evaluations,
                    w.anchor_reads,
                    w.lazy_anchor_reads,
                    w.prior_blank_reads,
                    w.placement_checks,
                    w.cell_reads,
                    w.stamp_lookups,
                ]
            };
            let all = |w: Vec<calc_host::SpillWork>| w.into_iter().flat_map(counts).collect::<Vec<_>>();
            for (small, large) in all(once.clone()).into_iter().zip(all(twice.clone())) {
                assert!(large <= 2 * small + 8, "{text} {mode:?}: {once:?} then {twice:?}");
            }
        }
    }
}

/// SCAN hands the next call the value it showed, no reference or array; REDUCE hands on what its LAMBDA gave. Excel
/// 16.0.20729 (engine cases ms-rollgrid-sum, -probe, -blankref, -count, -address, -const, -constantarray and
/// -omittedlong; docs/reviews/codex/pasted-scan.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn scan_hands_on_the_value_it_shows() {
    let cases = [
        ("7", "SUM(p,2)", "v", "9", "9"),
        ("=\"7\"", "SUM(p,2)", "v", "9", "2"),
        ("=TRUE", "SUM(p,2)", "v", "3", "2"),
        ("=\"ant\"", "SUM(p,2)", "v", "#VALUE!", "2"),
        ("7", "ISREF(p)", "v", "FALSE", "TRUE"),
        ("=\"7\"", "COUNT(p)", "v", "1", "0"),
        ("7", "ROW(p)", "v", "#VALUE!", "1"),
        ("7", "TYPE(p)", "{7}", "1", "64"),
        ("7", "SUM(p,2)", "{\"7\"}", "9", "2"),
    ];
    for (first, second_call, first_call, scan, reduce) in cases {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(CalcMode::Automatic), ..HostOptions::default() },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let call = |name: &str| format!("={name}(0,A1:A2,LAMBDA(p,v,IF(v=1,{second_call},{first_call})))");
        for (cell, text) in [
            (at(1, 1), first.to_owned()),
            (at(2, 1), "1".to_owned()),
            (at(1, 4), call("SCAN")),
            (at(1, 6), call("REDUCE")),
            (at(1, 8), "=SCAN(,A1:A2,LAMBDA(p,v,ISREF(p)))".to_owned()),
        ] {
            assert!(session.dispatch(SkinIntent::EnterCell { at: cell, text }).accepted());
        }
        let page = project(session.host(), &ProjectionRequest { cells: vec![at(2, 4), at(1, 6), at(2, 8)] }).unwrap();
        let shown: Vec<_> = page.cells().iter().map(|cell| {
            let value = cell.value().shown().unwrap();
            match value.core_ref() {
                CoreRef::Number(number) => number.to_string(),
                CoreRef::Logical(logical) => logical.to_string().to_uppercase(),
                CoreRef::Error(WorksheetErrorCode::Value) => "#VALUE!".into(),
                other => format!("{other:?}"),
            }
        }).collect();
        assert_eq!(shown, [scan, reduce, "FALSE"], "A1 {first}: {second_call}, {first_call}");
    }
}
