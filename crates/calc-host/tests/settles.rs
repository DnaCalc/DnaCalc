//! Sheets whose recalculation once left formulas uncalculated: formulas that read each other's
//! whole row (dc-xmf4d), and a blocked spill beside a formula that may spill (dc-c7fxk).
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef};
use calc_host::{
    CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, SkinIntent, project,
};
use std::sync::Arc;

/// What each cell shows after the cells are entered in order, and recalculated under manual
/// calculation.
fn shown(mode: CalcMode, cells: &[(u32, u32, &str)]) -> Vec<String> {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(mode),
            ..Default::default()
        },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    for &(row, column, text) in cells {
        let entry = SkinIntent::EnterCell {
            at: at(row, column),
            text: text.into(),
        };
        assert!(session.dispatch(entry).accepted(), "{text}");
    }
    if mode == CalcMode::Manual {
        assert!(session.dispatch(SkinIntent::Recalculate).accepted());
    }
    let cells = cells
        .iter()
        .map(|&(row, column, _)| at(row, column))
        .collect();
    let page = project(session.host(), &ProjectionRequest { cells }).unwrap();
    page.cells()
        .iter()
        .map(|cell| match cell.value() {
            ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => {
                match value.core_ref() {
                    CoreRef::Number(n) => n.to_string(),
                    CoreRef::Error(e) => format!("{e:?}"),
                    other => format!("{other:?}"),
                }
            }
            other => format!("not calculated: {other:?}"),
        })
        .collect()
}

/// Each sum stops at AV2's error before it reads the other, so neither evaluation met the circular
/// reference, and each put the other's result out of date until the recalculation gave up.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_xmf4d__sums_of_one_row_behind_an_error_settle() {
    let cells = [
        (2, 48, "=NA()"),
        (2, 57, "=SUM(2:2)=2"),
        (2, 58, "=SUM($2:$2)>0"),
        (1, 29, "=SUM($2:$2)"),
    ];
    assert_eq!(shown(CalcMode::Manual, &cells), ["NA"; 4]);
    for value in shown(CalcMode::Automatic, &cells) {
        assert!(!value.starts_with("not calculated"), "{value}");
    }
}

/// A formula that reads its own cell is calculated as it is entered, its own cell read as 0, and
/// keeps that value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_xmf4d__a_formula_that_reads_its_own_cell_keeps_its_entry_value() {
    let cells = [
        (1, 1, "3"),
        (1, 2, "5"),
        (1, 29, "=SUM(1:1)"),
        (2, 1, "=AC1+1"),
    ];
    assert_eq!(shown(CalcMode::Manual, &cells), ["3", "5", "8", "9"]);
}

/// INDIRECT is calculated at every recalculation and may spill, but not into cells that all hold
/// an entry: the blocked spill beside it was neither calculated again nor current.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_c7fxk__a_blocked_spill_stays_current_beside_a_formula_that_may_spill() {
    for blocker in ["2", "=2"] {
        let cells = [
            (1, 1, "7"),
            (2, 80, "=INDIRECT(\"A\"&1)"),
            (2, 86, "={0,1}"),
            (2, 87, blocker),
            (1, 29, "=CH2"),
        ];
        for mode in [CalcMode::Automatic, CalcMode::Manual] {
            assert_eq!(
                shown(mode, &cells),
                ["7", "7", "Spill", "2", "Spill"],
                "{mode:?}"
            );
        }
    }
    // With a blank cell in its way the spill still follows the formula that may fill it.
    let cells = [
        (1, 1, "2"),
        (2, 80, "=SEQUENCE(1,INDIRECT(\"A\"&1))"),
        (2, 82, "={0,1}"),
        (1, 1, "4"),
        (1, 1, "2"),
        (1, 29, "=CB2+CE2"),
    ];
    for mode in [CalcMode::Automatic, CalcMode::Manual] {
        assert_eq!(shown(mode, &cells)[5], "2", "{mode:?}");
    }
}
