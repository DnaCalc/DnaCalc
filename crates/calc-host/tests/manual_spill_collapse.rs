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
