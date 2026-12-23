//! dc-sivbk: under Manual calculation a cell entered inside a spill range collapses the spill at
//! once, without a calculation: the anchor shows #SPILL! and the other spilled cells are emptied.
//! Excel 16.0.20625.20108, engine case manual-spills (states 6 and 10).
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef, WorksheetErrorCode};
use calc_host::{
    CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest,
    SkinIntent, project,
};
use std::sync::Arc;

fn enter(session: &mut HostSession, at: CellKey, text: &str) {
    assert!(
        session
            .dispatch(SkinIntent::EnterCell { at, text: text.into() })
            .accepted(),
        "{text}"
    );
}

fn error_at(session: &HostSession, at: CellKey) -> Option<WorksheetErrorCode> {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Error(code) => Some(code),
            _ => None,
        },
        _ => None,
    }
}

fn is_empty(session: &HostSession, at: CellKey) -> bool {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    matches!(page.cells()[0].value(), ProjectedValue::Empty)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sivbk__a_cell_entered_in_a_spill_range_collapses_it_under_manual() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "5");
    enter(&mut session, at(1, 2), "=SEQUENCE(A1)");
    assert_eq!(error_at(&session, at(1, 2)), None);
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    enter(&mut session, at(4, 2), "99");
    assert_eq!(error_at(&session, at(1, 2)), Some(WorksheetErrorCode::Spill));
    for row in [2, 3, 5] {
        assert!(is_empty(&session, at(row, 2)), "B{row} is emptied");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_jxqs7__a_stale_dynamic_array_keeps_its_last_spill_range_under_manual() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "5");
    enter(&mut session, at(1, 2), "=SEQUENCE(A1)");
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    enter(&mut session, at(1, 1), "7");
    let page = project(session.host(), &ProjectionRequest { cells: vec![at(1, 2)] }).unwrap();
    let cell = &page.cells()[0];
    assert!(matches!(cell.value(), ProjectedValue::Stale(_)), "{:?}", cell.value());
    assert!(
        matches!(cell.spill(), Some(calc_host::ProjectedSpill::Filled(_))),
        "{:?}",
        cell.spill()
    );
}

/// dc-sivbk: after the blocking cell is cleared under Manual and before any calculation, the
/// collapsed spill's members stay empty (Excel 16.0.20625.20108, engine case manual-spills,
/// states 7 and 8: B2, B3, C2 and C3 empty). The workbook is loaded from a saved file, so the
/// members have file-cached values that the collapse must not bring back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sivbk__clearing_the_blocker_under_manual_leaves_the_collapsed_members_empty() {
    let open = |bytes: Vec<u8>, mode| {
        HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(mode),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let mut session = open(calc_host::blank_package(), CalcMode::Automatic);
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "5");
    enter(&mut session, at(1, 2), "=SEQUENCE(A1)");
    enter(&mut session, at(1, 3), "=B1#*2");
    let mut bytes = Vec::new();
    session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    let mut session = open(bytes, CalcMode::Manual);
    enter(&mut session, at(4, 2), "99");
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    assert_eq!(error_at(&session, at(1, 3)), Some(WorksheetErrorCode::Spill));
    enter(&mut session, at(4, 2), "");
    for cell in [at(2, 2), at(3, 2), at(2, 3), at(3, 3)] {
        let v = format!("{:?}", project(session.host(), &ProjectionRequest { cells: vec![cell] }).unwrap().cells()[0].value());
        assert!(is_empty(&session, cell), "{cell:?} stays empty {}", &v[..v.len().min(300)]);
    }
}

/// dc-jxqs7: a row inserted through a calculated spill under Manual keeps the spill, its range
/// and its values, until the next calculation (Excel 16.0.20625.20108, engine case manual-spills,
/// state 14: B1 spills B1:B5, B2..B5 keep 2..5 shown, nothing is file cache).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_jxqs7__a_row_inserted_through_a_spill_keeps_the_stale_spill_under_manual() {
    let open = |bytes: Vec<u8>, mode| {
        HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(mode),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let mut session = open(calc_host::blank_package(), CalcMode::Automatic);
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "3");
    enter(&mut session, at(1, 2), "=SEQUENCE(A1)");
    let mut bytes = Vec::new();
    session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    let mut session = open(bytes, CalcMode::Manual);
    enter(&mut session, at(1, 1), "5");
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    assert!(
        session
            .dispatch(SkinIntent::EditAxis(
                calc_host::AxisEdit::new(sheet, calc_host::Axis::Rows, calc_host::AxisChange::Insert, 2, 1).unwrap()
            ))
            .accepted()
    );
    let page = project(
        session.host(),
        &ProjectionRequest { cells: vec![at(1, 2), at(2, 2), at(3, 2), at(4, 2), at(5, 2)] },
    )
    .unwrap();
    let shown: Vec<String> = page
        .cells()
        .iter()
        .map(|cell| match cell.value() {
            ProjectedValue::Stale(stale) => format!("stale {:?}", stale.last_value().map(|v| v.core_ref())),
            ProjectedValue::Calculated { value, .. } => format!("calc {:?}", value.core_ref()),
            other => format!("{other:?}").chars().take(40).collect(),
        })
        .collect();
    assert!(page.cells()[0].spill().is_some(), "B1 keeps its spill range: {shown:?}");
    for (i, want) in [(1usize, 2.0f64), (2, 3.0), (3, 4.0), (4, 5.0)] {
        assert!(shown[i].contains(&format!("{want:?}")), "B{} {shown:?}", i + 1);
    }
}

/// dc-t6eye: with iteration on, a switch from manual to automatic calculation calculates the
/// cycles again, though nothing was edited (Excel 16.0.20625.20108, engine case manual-iteration,
/// state 22: the counter A1 =A1+1 with 3 iterations goes 90 -> 93).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_t6eye__leaving_manual_calculation_runs_the_cycles_under_iteration() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let a1 = CellKey::new(sheet, 1, 1).unwrap();
    assert!(
        session
            .dispatch(SkinIntent::Edit {
                edits: vec![calc_host::CellEdit::SetIteration(calc_host::IterationSettings::new(
                    true, 3, 0.001
                ))]
            })
            .accepted()
    );
    enter(&mut session, a1, "=A1+1");
    let counter = |session: &HostSession| {
        let page = project(session.host(), &ProjectionRequest { cells: vec![a1] }).unwrap();
        match page.cells()[0].value() {
            ProjectedValue::Calculated { value, .. } => match value.core_ref() {
                CoreRef::Number(n) => n,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    };
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    let before = counter(&session);
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Automatic)).accepted());
    assert_eq!(counter(&session), before + 3.0);
}

/// dc-c347c: under Manual calculation a row deleted through a stale spill leaves the cells past the
/// array as last calculated empty; the file's cached values of the spill's old members do not come
/// back (Excel 16.0.20625.20108, engine case manual-spills, states 23 and 24: B3 and C3 empty).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_c347c__a_row_deleted_through_a_stale_spill_does_not_bring_back_the_file_cache() {
    let open = |bytes: Vec<u8>, mode| {
        HostSession::open(
            Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(mode),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let mut session = open(calc_host::blank_package(), CalcMode::Automatic);
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "3");
    enter(&mut session, at(1, 2), "=SEQUENCE(A1)");
    enter(&mut session, at(1, 3), "=B1#*2");
    let mut bytes = Vec::new();
    session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    let mut session = open(bytes, CalcMode::Manual);
    assert!(
        session
            .dispatch(SkinIntent::EditAxis(
                calc_host::AxisEdit::new(sheet, calc_host::Axis::Rows, calc_host::AxisChange::Insert, 2, 1).unwrap()
            ))
            .accepted()
    );
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    enter(&mut session, at(1, 1), "2");
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    assert!(
        session
            .dispatch(SkinIntent::EditAxis(
                calc_host::AxisEdit::new(sheet, calc_host::Axis::Rows, calc_host::AxisChange::Delete, 2, 1).unwrap()
            ))
            .accepted()
    );
    enter(&mut session, at(1, 1), "4");
    for cell in [at(3, 2), at(3, 3)] {
        let v = format!("{:?}", project(session.host(), &ProjectionRequest { cells: vec![cell] }).unwrap().cells()[0].value());
        assert!(is_empty(&session, cell), "{cell:?} stays empty {}", &v[..v.len().min(300)]);
    }
}

/// dc-gev3i: an anchor whose spill range holds its own cell (`=TRANSPOSE(B23:E23)` in E23) is
/// collapsed by a formula entered into its spill under Manual, as any other spill is (dc-sivbk),
/// and the recalculation keeps #SPILL!. The anchor reads its own spill range, so after its entry
/// it projects as Stale, not Calculated; the collapse must find its spill all the same. Excel,
/// calculating each entry alone under Manual: LAZY-ELEMENTS-C4 0021 E23 #SPILL!, and money r13 SP1
/// E9 `=TRANSPOSE(B9:E9)` (B9 10, C9 3) #SPILL! with E10 `=ROWS(B10:C10)` entered after it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_gev3i__a_formula_entered_into_the_spill_of_an_anchor_reading_its_own_cell_collapses_it() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..Default::default()
        },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(23, 2), "10");
    enter(&mut session, at(23, 3), "3");
    enter(&mut session, at(23, 5), "=TRANSPOSE(B23:E23)");
    let page = project(session.host(), &ProjectionRequest { cells: vec![at(23, 5)] }).unwrap();
    assert!(matches!(page.cells()[0].value(), ProjectedValue::Stale(_)), "{:?}", page.cells()[0].value());
    assert_eq!(session.host().spill_owner(at(24, 5)), Some(at(23, 5)));
    enter(&mut session, at(24, 5), "=ROWS(B24:C24)");
    // Collapsed at once; the anchor still awaits its recalculation, so its #SPILL! is shown stale.
    let page = project(session.host(), &ProjectionRequest { cells: vec![at(23, 5)] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Stale(stale) => assert!(
            matches!(stale.last_value().map(|v| v.core_ref()), Some(CoreRef::Error(WorksheetErrorCode::Spill))),
            "{stale:?}"
        ),
        other => panic!("{other:?}"),
    }
    for row in [25, 26] {
        assert!(is_empty(&session, at(row, 5)), "E{row} is emptied");
    }
    assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    assert_eq!(error_at(&session, at(23, 5)), Some(WorksheetErrorCode::Spill));
}

fn opened(bytes: Vec<u8>, mode: CalcMode) -> HostSession {
    let options = HostOptions { calc_mode: Some(mode), ..Default::default() };
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap()
}

fn shows(session: &HostSession, at: CellKey) -> String {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Empty => "empty".to_owned(),
        ProjectedValue::Calculated { value, .. } => format!("{:?}", value.core_ref()),
        ProjectedValue::Stale(stale) => format!("{:?}", stale.last_value().unwrap().core_ref()),
        other => format!("{other:?}"),
    }
}

/// dc-7f5dt: a merge over the anchor of a dynamic array is let through and blocks its spill, unmerged it
/// spills again, and one over an array entered with Ctrl+Shift+Enter is refused (Excel 16.0.20625,
/// 2026-12-23, asked by lane engfix2: 1a).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7f5dt__a_merge_over_the_anchor_blocks_the_spill() {
    use calc_host::WorkbookCommand::{MergeCells, UnmergeCells};
    let mut session = opened(calc_host::blank_package(), CalcMode::Automatic);
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "={1;2;3}");
    let over = |first, last| vec![calc_host::value::GridArea::new(first, last).unwrap()];
    let merge = |areas| SkinIntent::Command(MergeCells { areas, across: false });
    let column = |session: &HostSession| [1, 2, 3].map(|row| shows(session, at(row, 1)));
    let receipt = session.dispatch(merge(over(at(1, 1), at(1, 2))));
    assert!(receipt.accepted(), "{receipt:?}");
    assert_eq!(column(&session), ["Error(Spill)", "empty", "empty"]);
    let unmerge = SkinIntent::Command(UnmergeCells { areas: over(at(1, 1), at(1, 2)) });
    assert!(session.dispatch(unmerge).accepted());
    assert_eq!(column(&session), ["Number(1.0)", "Number(2.0)", "Number(3.0)"]);
    let area = calc_host::value::GridArea::new(at(1, 5), at(3, 5)).unwrap();
    let formula = calc_host::value::ExcelText::from_interop_assignment("{1;2;3}");
    let formula = calc_host::FormulaText::new(formula).unwrap();
    let edits = vec![calc_host::CellEdit::SetArray {
        array: calc_host::ArrayFormula::new(area, calc_host::ArrayKind::Legacy),
        formula,
    }];
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    assert!(!session.dispatch(merge(over(at(1, 5), at(1, 6)))).accepted());
}

/// dc-p9ila: under Manual calculation a merge over a cell of a spill, its anchor alone too, collapses it at
/// once and leaves its readers as they were until Calculate; an unmerge changes nothing until then (Excel
/// 16.0.20625, 2026-12-23, asked by lane engfix2: 1d and 1e, the second in a file opened again).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p9ila__a_merge_over_a_spill_collapses_it_under_manual() {
    use calc_host::WorkbookCommand::{MergeCells, UnmergeCells};
    for (row, reopen) in [(1, false), (2, false), (1, true), (2, true)] {
        let mut session = opened(calc_host::blank_package(), CalcMode::Automatic);
        let sheet = session.host().sheets()[0].id();
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        enter(&mut session, at(1, 1), "={1;2;3}");
        enter(&mut session, at(1, 4), "=SUM(A1:A3)");
        if reopen {
            let mut bytes = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            session = opened(bytes, CalcMode::Manual);
        } else {
            assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
        }
        let areas = vec![calc_host::value::GridArea::new(at(row, 1), at(row, 2)).unwrap()];
        let shown = |session: &HostSession| [at(1, 1), at(2, 1), at(3, 1), at(1, 4)].map(|at| shows(session, at));
        let (spill, blocked) = (["Number(1.0)", "Number(2.0)", "Number(3.0)"], ["Error(Spill)", "empty", "empty"]);
        let with = |cells: [&str; 3], sum: &str| [cells[0], cells[1], cells[2], sum].map(str::to_owned);
        let merge = SkinIntent::Command(MergeCells { areas: areas.clone(), across: false });
        assert!(session.dispatch(merge).accepted());
        assert_eq!(error_at(&session, at(1, 1)), Some(WorksheetErrorCode::Spill), "row {row}, {reopen}");
        assert!(is_empty(&session, at(2, 1)) && is_empty(&session, at(3, 1)), "row {row}, {reopen}");
        assert_ne!(error_at(&session, at(1, 4)), Some(WorksheetErrorCode::Spill), "the reader waits");
        assert!(session.dispatch(SkinIntent::Recalculate).accepted());
        assert_eq!(shown(&session), with(blocked, "Error(Spill)"), "calculated");
        assert!(session.dispatch(SkinIntent::Command(UnmergeCells { areas })).accepted());
        assert_eq!(shown(&session), with(blocked, "Error(Spill)"), "unmerged");
        assert!(session.dispatch(SkinIntent::Recalculate).accepted());
        assert_eq!(shown(&session), with(spill, "Number(6.0)"), "calculated again");
    }
}

/// dc-p9ila: so does a cell copied into the spill (Excel 16.0.20625, 2026-12-23, 1f).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p9ila__a_cell_copied_into_a_spill_collapses_it_under_manual() {
    let mut session = opened(calc_host::blank_package(), CalcMode::Automatic);
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    enter(&mut session, at(1, 1), "={1;2;3}");
    enter(&mut session, at(9, 3), "5");
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    let cell = |at| calc_host::value::GridArea::cell(at);
    assert!(session.dispatch(SkinIntent::Copy { from: cell(at(9, 3)), to: cell(at(2, 1)), cut: false }).accepted());
    assert_eq!(error_at(&session, at(1, 1)), Some(WorksheetErrorCode::Spill));
    assert!(shows(&session, at(2, 1)).contains("Number(5.0)"));
    assert!(is_empty(&session, at(3, 1)));
}
