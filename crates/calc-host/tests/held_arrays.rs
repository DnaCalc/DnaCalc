//! dc-h9u: a GROUPBY whose LAMBDA returns an array keeps that array in its result's cell, end to
//! end through calc-host in dynamic-array formulas typed as Excel's Range.Formula2 enters them.
//! Every expectation is Excel 16.0.20527's, read through COM on 2026-10-30 (the catalogue's
//! dch9u_functions rows hold the legacy-formula forms, which the oracle corpus compares): the
//! spilled cell shows #VALUE!, an operator over the result is #VALUE! there, INDEX of the cell
//! shows the group's first value and ROWS of it counts the group.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use calc_doc_model::{CellInput, FormulaForm, FormulaText};
use calc_host::value::{CellKey, CoreRef, ExcelText, WorksheetErrorCode};
use calc_host::{
    CalcMode, CellEdit, HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead,
    ProjectedValue, ProjectionRequest, SkinIntent, project,
};
use std::sync::Arc;

const G: &str = r#"GROUPBY({"a";"b";"a"},{1;2;3},LAMBDA(x,x),0,0)"#;
const G78: &str = r#"GROUPBY({"a";"b";"a"},{1;2;3},LAMBDA(x,{7,8}),0,0)"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ztvv_2__an_excel_empty_spill_marker_is_cached_until_the_owner_calculates() {
    let bytes = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/changed-seed-volatile-alternates-changed-seed-range-01.xlsm"
    );
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..Default::default()
        },
    )
    .unwrap();
    session.set_calculation_budget(calc_host::WorkBudget::evaluations(1));
    let sheet = session.host().sheets()[0].id();
    let anchor = CellKey::new(sheet, 1, 6).unwrap();
    let member = CellKey::new(sheet, 2, 6).unwrap();
    let request = ProjectionRequest {
        cells: vec![anchor, member],
    };
    let before = project(session.host(), &request).unwrap();
    for (cell, n) in before.cells().iter().zip([1., 2.]) {
        let ProjectedValue::FileCached(cache) = cell.value() else {
            panic!("{cell:?}")
        };
        assert_eq!(cache.value().to_value().as_number(), Some(n));
    }
    // Isolate the recorded independent SEQUENCE control using ordinary edits.
    // The other, unregistered UDF arrays remain pending producers whose future
    // extents could overlap F1; their cached shapes cannot certify a fresh spill.
    for column in [1, 4] {
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at: CellKey::new(sheet, 1, column).unwrap(),
                    text: String::new()
                })
                .accepted()
        );
    }
    let calculate = |session: &mut HostSession| {
        assert!(
            session
                .dispatch(SkinIntent::CalculateRange {
                    areas: vec![calc_host::value::GridArea::new(anchor, member).unwrap()]
                })
                .accepted()
        );
        for _ in 0..100 {
            if !session.has_pending_calculation() {
                return;
            }
            assert!(!matches!(
                session.advance_calculation(),
                calc_host::HostProgress::Failed(_)
            ));
        }
        panic!("spill calculation did not finish");
    };
    calculate(&mut session);
    let after = project(session.host(), &request).unwrap();
    for (cell, n) in after.cells().iter().zip([1., 2.]) {
        let ProjectedValue::Calculated { value, calculation } = cell.value() else {
            panic!("{cell:?}")
        };
        assert_eq!(value.as_number(), Some(n));
        assert!(!calculation.held_by_circular_rule() && !calculation.reads_external_links());
    }
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: anchor,
                text: "=SEQUENCE(1)".into()
            })
            .accepted()
    );
    calculate(&mut session);
    let resized = project(session.host(), &request).unwrap();
    assert!(matches!(resized.cells()[1].value(), ProjectedValue::Empty));
    let mut saved = Vec::new();
    session.save(&Default::default(), &mut saved).unwrap();
    let reopened = HostSession::open(
        Arc::new(MemorySource::new(saved)),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..Default::default()
        },
    )
    .unwrap();
    let page = project(reopened.host(), &request).unwrap();
    assert!(matches!(page.cells()[1].value(), ProjectedValue::Empty));
}

fn shown(session: &HostSession, at: CellKey) -> String {
    let projection =
        project(session.host(), &ProjectionRequest { cells: vec![at] }).expect("projected");
    match projection.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Number(n) => format!("{n}"),
            CoreRef::Text(t) => String::from_utf16_lossy(t.utf16_code_units()),
            CoreRef::Logical(b) => format!("{b}"),
            CoreRef::Error(code) => format!("{code:?}"),
            other => format!("{other:?}"),
        },
        other => format!("{other:?}"),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2u2g_1__entered_forecast_functions_keep_their_file_prefix() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let options = HostOptions {
        calc_mode: Some(CalcMode::Automatic),
        ..Default::default()
    };
    let mut session = HostSession::open(source, &OpenPolicy::default(), options).unwrap();
    let at = CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
    // Excel 16.0.20527, serial single-call controls with inputs read back.
    for (formula, expected) in [
        ("=FORECAST.ETS(3,{1;2},{1;2})", "3"),
        ("=FORECAST.ETS.CONFINT(3,{1;2},{1;2})", "0"),
        ("=FORECAST.ETS.SEASONALITY({1;2},{1;2})", "0"),
        ("=FORECAST.ETS.STAT({1;2},{1;2},1)", "0.9"),
    ] {
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at,
                    text: formula.into()
                })
                .accepted()
        );
        assert_eq!(shown(&session, at), expected, "{formula}");
    }
    let mut saved = Vec::new();
    session.save(&Default::default(), &mut saved).unwrap();
    let mut reopened = HostSession::open(
        Arc::new(MemorySource::new(saved)),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(reopened.dispatch(SkinIntent::Rebuild).accepted());
    while reopened.has_pending_calculation() {
        assert!(!matches!(
            reopened.advance_calculation(),
            calc_host::HostProgress::Failed(_)
        ));
    }
    assert_eq!(shown(&reopened, at), "0.9");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ymjf_2_71__entered_ets_preserves_option_error_before_shape() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = CellKey::new(sheet, 1, 1).unwrap();
    let option = CellKey::new(sheet, 1, 2).unwrap();
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: option,
                text: "#REF!".into()
            })
            .accepted()
    );
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at,
                text: "=FORECAST.ETS.STAT(3,{1;2},{1;2},B1)".into(),
            })
            .accepted()
    );
    assert_eq!(shown(&session, at), "Ref");
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: option,
                text: "bad".into()
            })
            .accepted()
    );
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at,
                text: "=FORECAST.ETS.SEASONALITY(B1,{1;2},{1;2},1)".into(),
            })
            .accepted()
    );
    assert_eq!(shown(&session, at), "NA");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h9u__a_groupby_cell_holds_its_lambdas_array() {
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
    // Each entry in column A of its own row, with room to spill two columns and two rows.
    let entries = [
        (1, format!("={G}")),
        (4, format!("=INDEX({G},1,2)")),
        (5, format!("=ROWS(INDEX({G},1,2))")),
        (6, format!("=TYPE(INDEX({G},1,2))")),
        (7, format!("=INDEX({G},1,2)*10")),
        (8, format!("=SUM({G})")),
        (9, format!("=COUNT({G})")),
        (10, format!("=MAX({G})")),
        (11, format!("={G78}*2")),
        (14, format!("=ISNUMBER({G78})")),
        (17, format!("=INDEX({G78},1,2)")),
        (18, format!("=SUM({G78})")),
    ];
    for (row, text) in &entries {
        let receipt = session.dispatch(SkinIntent::EnterCell {
            at: at(*row, 1),
            text: text.clone(),
        });
        assert!(receipt.accepted(), "{text}: {receipt:?}");
    }
    let value = format!("{:?}", WorksheetErrorCode::Value);
    let na = format!("{:?}", WorksheetErrorCode::NA);
    for (row, column, expected) in [
        // =GROUPBY(...): A1:B2 a|#VALUE!|b|#VALUE!
        (1, 1, "a"),
        (1, 2, value.as_str()),
        (2, 1, "b"),
        (2, 2, value.as_str()),
        (4, 1, "1"),
        (5, 1, "2"),
        (6, 1, "1"),
        (7, 1, "10"),
        (8, 1, "6"),
        (9, 1, "3"),
        (10, 1, na.as_str()),
        // ={G78}*2: every cell #VALUE! (the labels are text).
        (11, 1, value.as_str()),
        (11, 2, value.as_str()),
        (12, 2, value.as_str()),
        // =ISNUMBER({G78}): FALSE beside the labels, TRUE beside the held arrays.
        (14, 1, "false"),
        (14, 2, "true"),
        (15, 2, "true"),
        (17, 1, "7"),
        (18, 1, "30"),
    ] {
        assert_eq!(
            shown(&session, at(row, column)),
            expected,
            "row {row}, column {column}"
        );
    }
}

// Excel 16.0.20527 through COM, recorded in dc-h9u on 2026-10-30.
fn check_groupby_cell(formula: String, form: Option<FormulaForm>, expected: &[(u32, u32, &str)]) {
    let source = Arc::new(MemorySource::new(calc_host::blank_package()));
    let mut session = HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .expect("a new workbook opens");
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).expect("a cell");
    let intent = if let Some(form) = form {
        let input = FormulaText::with_form(ExcelText::from_interop_assignment(&formula), form)
            .expect("formula text");
        SkinIntent::Edit {
            edits: vec![CellEdit::Set { at: at(1, 1), input: CellInput::Formula(input) }],
        }
    } else {
        SkinIntent::EnterCell { at: at(1, 1), text: format!("={formula}") }
    };
    assert!(session.dispatch(intent).accepted(), "={formula}");
    for &(row, column, value) in expected {
        assert_eq!(
            shown(&session, at(row, column)),
            value,
            "={formula} at ({row}, {column})"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h9u__n_of_a_boxed_group_is_value_error() {
    check_groupby_cell(format!("N(INDEX({G},1,2))"), Some(FormulaForm::Dynamic), &[(1, 1, "Value")]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h9u__index_of_a_group_column_keeps_the_array_in_its_cell() {
    check_groupby_cell(format!("INDEX(INDEX({G},0,2),1)"), Some(FormulaForm::Dynamic), &[(1, 1, "Value")]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h9u__index_of_a_computed_group_spills() {
    check_groupby_cell(
        format!("INDEX({},1,2)", G.replace("LAMBDA(x,x)", "LAMBDA(x,x+0)")),
        Some(FormulaForm::Dynamic),
        &[(1, 1, "1"), (2, 1, "3")],
    );
    check_groupby_cell(
        format!(
            "INDEX({},1,2)",
            G.replace("LAMBDA(x,x)", "LAMBDA(x,TRANSPOSE(x))")
        ),
        Some(FormulaForm::Dynamic),
        &[(1, 1, "1"), (1, 2, "3")],
    );
    check_groupby_cell(
        format!(
            "INDEX({},1,2)",
            G.replace("LAMBDA(x,x)", "LAMBDA(x,FILTER(x,x>0))")
        ),
        Some(FormulaForm::Dynamic),
        &[(1, 1, "1"), (2, 1, "3")],
    );
}

/// Excel 16.0.20625 keeps array evaluation when INDEX selects a computed group cell (dc-h9u.2).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h9u_2__worksheet_index_preserves_group_cell_arrays() {
    let grouped = G.replace("LAMBDA(x,x)", "LAMBDA(x,x+0)");
    let fallback = G.replace("LAMBDA(x,x)", "LAMBDA(x,FILTER(x,x<0,{7,8}))");
    let pivot = r#"PIVOTBY({"a";"b";"a"},{"p";"p";"p"},{1;2;3},LAMBDA(x,x+0),0,0,,0)"#;
    check_groupby_cell(format!("LET(g,{grouped},INDEX(g,1,2))"), None, &[(1, 1, "1"), (2, 1, "3")]);
    check_groupby_cell(format!("N(INDEX({pivot},2,2))"), None, &[(1, 1, "1"), (2, 1, "3")]);
    check_groupby_cell(format!("SUM(INDEX({grouped},1,2))"), None, &[(1, 1, "4")]);
    check_groupby_cell(format!("INDEX({fallback},1,2)"), None, &[(1, 1, "7"), (1, 2, "8")]);
}

/// What a cell shows, as the fixture writes it.
fn cell_answer(session: &HostSession, at: CellKey) -> String {
    let projection =
        project(session.host(), &ProjectionRequest { cells: vec![at] }).expect("projected");
    match projection.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Number(n) => format!("0x{:016x}", n.to_bits()),
            CoreRef::Text(t) => format!("text:{}", t.to_string_lossy()),
            CoreRef::Logical(b) => format!("logical:{}", if b { "True" } else { "False" }),
            CoreRef::Error(code) => format!("error:{code:?}"),
            other => format!("{other:?}"),
        },
        other => format!("{other:?}"),
    }
}

/// Every formula of `answers` gives what Excel shows. The file holds blocks of cells (`A1 = 10`), each
/// followed by the formulas asked over them, a formula's answer after a tab: the spilled cells, a tab
/// between two cells of a row and two between rows.
fn check_answers(answers: &str) {
    let open = || {
        let source = Arc::new(MemorySource::new(calc_host::blank_package()));
        HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).expect("a new workbook opens")
    };
    let mut session = open();
    let (mut asked, mut wrong) = (0, Vec::new());
    let mut in_cells = false;
    for line in answers.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let sheet = session.host().sheets()[0].id();
        let enter = |session: &mut HostSession, at: CellKey, text: &str| {
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() }).accepted(), "{text}");
        };
        if !line.starts_with('=') {
            if !in_cells {
                session = open();
                in_cells = true;
            }
            let (cell, text) = line.split_once(" = ").expect("a cell and its entry");
            // A text in quotes is entered as a text, whatever it looks like.
            let quoted = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'));
            let text = &quoted.map_or(text.to_owned(), |text| format!("'{text}"));
            let (column, row) = cell.split_at(1);
            let column = u32::from(column.as_bytes()[0] - b'A') + 1;
            let sheet = session.host().sheets()[0].id();
            enter(&mut session, CellKey::new(sheet, row.parse().unwrap(), column).unwrap(), text);
            continue;
        }
        in_cells = false;
        let (formula, answer) = line.split_once('\t').expect("a formula and its answer");
        let anchor = CellKey::new(sheet, 1, 29).unwrap();
        enter(&mut session, anchor, formula);
        let (rows, columns) = session
            .host()
            .spill_area(anchor)
            .map_or((1, 1), |area| (area.row_count(), area.column_count()));
        let shown: Vec<String> = (0..rows)
            .map(|r| {
                let cells = (0..columns)
                    .map(|c| cell_answer(&session, CellKey::new(sheet, 1 + r, 29 + c).unwrap()))
                    .collect::<Vec<_>>();
                cells.join("\t")
            })
            .collect();
        let shown = shown.join("\t\t");
        asked += 1;
        if shown != answer {
            wrong.push(format!("{formula}\n    Excel {answer}\n    here  {shown}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {asked} differ from Excel:\n{}", wrong.len(), wrong.join("\n"));
}

/// Arrays of one element stay arrays, GROUPBY and PIVOTBY take their arguments and work their groups
/// in Excel's order, and an array held in a group's cell is read whole in an array formula and as one value in
/// an ordinary one (dc-eq4wc).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_eq4wc__formulas_that_depend_on_the_evaluator_give_excels_answer() {
    check_answers(include_str!("fixtures/evaluator-answers.txt"));
}
