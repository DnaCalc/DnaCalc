//! dc-hpng4: under Manual calculation Excel calculates a formula as it is entered (that cell
//! only), from the values its precedents hold at that moment, stale ones included; what depends on
//! it stays as it was. Excel 16.0.20625.20108, engine case manual-entry.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef};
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

fn number_at(session: &HostSession, at: CellKey) -> Option<f64> {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    let value = match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => value,
        ProjectedValue::Stale(stale) => stale.last_value()?,
        _ => return None,
    };
    match value.core_ref() {
        CoreRef::Number(n) => Some(n),
        _ => None,
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_hpng4__a_formula_entered_under_manual_is_calculated_from_the_held_values() {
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
    enter(&mut session, at(1, 1), "1");
    enter(&mut session, at(1, 2), "=A1*2");
    enter(&mut session, at(1, 3), "=B1+1");
    enter(&mut session, at(1, 4), "=C1+1");
    assert!(session.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    enter(&mut session, at(1, 1), "5");
    assert_eq!(number_at(&session, at(1, 2)), Some(2.0), "held");
    enter(&mut session, at(1, 2), "=A1*3");
    assert_eq!(number_at(&session, at(1, 2)), Some(15.0));
    assert_eq!(number_at(&session, at(1, 3)), Some(3.0), "dependents stay stale");
    enter(&mut session, at(1, 5), "=D1+1");
    assert_eq!(number_at(&session, at(1, 5)), Some(5.0), "from the stale D1 4");
    enter(&mut session, at(1, 3), "=B1+10");
    assert_eq!(number_at(&session, at(1, 3)), Some(25.0));
    enter(&mut session, at(1, 6), "=A1+100");
    assert_eq!(number_at(&session, at(1, 6)), Some(105.0));
}
