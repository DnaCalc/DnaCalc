//! dc-brv78: under Manual calculation a copied or filled formula carries the value its source cell shows
//! (Excel 16.0.20625.20108, engine case manual-range-ops, states 3 to 5).
#![allow(non_snake_case)]

use calc_host::value::{CalcValue, CellKey, GridArea};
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

/// The number a cell shows, calculated or stale.
fn shown(session: &HostSession, at: CellKey) -> Option<f64> {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => value.as_number(),
        ProjectedValue::Literal(value) => value.as_number(),
        ProjectedValue::Stale(stale) => stale.last_value().and_then(CalcValue::as_number),
        _ => None,
    }
}

fn manual_book() -> (HostSession, impl Fn(u32, u32) -> CellKey) {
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
    let at = move |row, column| CellKey::new(sheet, row, column).unwrap();
    for row in 1..=6 {
        enter(&mut session, at(row, 1), &row.to_string());
    }
    enter(&mut session, at(1, 2), "=A1*2");
    enter(&mut session, at(1, 3), "=B1+1");
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    enter(&mut session, at(1, 1), "10");
    (session, at)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_brv78__a_fill_places_the_source_s_shown_value_under_manual() {
    let (mut session, at) = manual_book();
    let (from, to) = (GridArea::cell(at(1, 2)), GridArea::new(at(2, 2), at(6, 2)).unwrap());
    assert!(session.dispatch(SkinIntent::Copy { from, to, cut: false }).accepted());
    // B1 is stale at 2 (A1 changed to 10); Excel shows that value in each filled cell.
    assert_eq!(shown(&session, at(1, 2)), Some(2.0));
    for row in 2..=6 {
        assert_eq!(shown(&session, at(row, 2)), Some(2.0), "B{row}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_brv78__a_copy_of_two_cells_places_both_shown_values_under_manual() {
    let (mut session, at) = manual_book();
    let (from, to) = (GridArea::new(at(1, 2), at(1, 3)).unwrap(), GridArea::cell(at(1, 11)));
    assert!(session.dispatch(SkinIntent::Copy { from, to, cut: false }).accepted());
    assert_eq!(shown(&session, at(1, 11)), Some(2.0));
    assert_eq!(shown(&session, at(1, 12)), Some(3.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_brv78__a_sort_moves_the_shown_values_with_the_formulas_under_manual() {
    use calc_host::{SortKey, SortOptions, WorkbookCommand};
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
    for (row, key) in [(1, 30), (2, 10), (3, 20)] {
        enter(&mut session, at(row, 1), &key.to_string());
        enter(&mut session, at(row, 2), &format!("=A{row}*10"));
    }
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    let area = GridArea::new(at(1, 1), at(3, 2)).unwrap();
    let receipt = session.dispatch(SkinIntent::Command(WorkbookCommand::SortRowsWithOptions {
        area,
        keys: vec![SortKey { column: 1, descending: false }],
        header: false,
        revision: session.host().revision().get(),
        options: SortOptions::default(),
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    for (row, key) in [(1, 10.0), (2, 20.0), (3, 30.0)] {
        assert_eq!(shown(&session, at(row, 1)), Some(key));
        assert_eq!(shown(&session, at(row, 2)), Some(key * 10.0), "B{row}");
    }
}

/// dc-7fpkr: a formula entered under Manual reads the shown value of a pending precedent (Excel
/// 16.0.20625.20108, engine case manual-range-ops, state 7: M1 `=B2+B3` over filled stale B2, B3 = 2).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7fpkr__an_entered_formula_reads_the_shown_values_of_pending_precedents() {
    let (mut session, at) = manual_book();
    let (from, to) = (GridArea::cell(at(1, 2)), GridArea::new(at(2, 2), at(6, 2)).unwrap());
    assert!(session.dispatch(SkinIntent::Copy { from, to, cut: false }).accepted());
    enter(&mut session, at(1, 13), "=B2+B3");
    assert_eq!(shown(&session, at(1, 13)), Some(4.0));
}
