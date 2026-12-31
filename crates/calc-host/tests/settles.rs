//! Sheets whose recalculation once left formulas uncalculated: formulas that read each other's
//! whole row (dc-xmf4d), and a blocked spill beside a formula that may spill (dc-c7fxk). Then what
//! IFS and SWITCH read of their arguments (dc-gev3i).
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

/// IFS reads each condition and SWITCH each case that is one cell, also after the one that decides,
/// and neither reads a result, except an IFS after a text condition (Excel 16.0.20625,
/// 2026-12-17). A formula that reads its own cell keeps the value of its entry, with A1 10; any
/// other follows A1 to 20.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_gev3i__ifs_and_switch_read_conditions_and_cases_but_no_results() {
    for (formula, value) in [
        ("=IFS(TRUE,1,E2,2)+B2", "11"),
        ("=IFS(TRUE,1,B2:E2,2)+B2", "21"),
        ("=IFS(FALSE,E2,TRUE,1)+B2", "21"),
        ("=IFERROR(IFS(FALSE,E2,FALSE,1),0)+B2", "20"),
        ("=IFERROR(IFS(NA(),1,E2,2),0)+B2", "10"),
        ("=IFERROR(IFS(NA(),1,TRUE,E2),0)+B2", "20"),
        ("=IFERROR(IFS(\"x\",1,TRUE,E2),0)+B2", "10"),
        ("=IFERROR(SUM(IFS(FALSE,E2,{1,1},1)),0)+B2", "22"),
        ("=SUM(IFS(FALSE,E2,B2:C2,1))+B2", "22"),
        ("=SUM(IFS({1,1},1,TRUE,E2))+B2", "12"),
        ("=SWITCH(1,1,2,E2,3)+B2", "12"),
        ("=SUM(SWITCH(1,2,E2,{1,3},5,6))+B2", "21"),
        ("=SWITCH(1,1,2,5,E2,4)+B2", "22"),
        ("=SWITCH(1,1,2,5,6,E2)+B2", "22"),
        ("=SWITCH(1,2,E2,3,4,5)+B2", "25"),
        ("=IFERROR(SWITCH(1,NA(),1,E2,2),0)+B2", "10"),
        ("=IFERROR(SWITCH(1,NA(),1,1,E2),0)+B2", "20"),
    ] {
        let cells = [
            (1, 1, "10"),
            (2, 2, "=A1"),
            (2, 3, "3"),
            (2, 5, formula),
            (1, 1, "20"),
        ];
        assert_eq!(shown(CalcMode::Manual, &cells)[3], value, "{formula}");
    }
}

/// An error as a condition of IFS ends the call with that one error. A text there gives one
/// #VALUE! for each element of the results from its own on, and of no earlier one (Excel
/// 16.0.20625, 2026-12-17).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_gev3i__an_error_condition_of_ifs_gives_one_error_and_a_text_one_per_element() {
    for (formula, first, below) in [
        ("=IFS(1/0,1,TRUE,A1:A3)", "Div0", "0"),
        ("=IFS(FALSE,A1:A3,1/0,2)", "Div0", "0"),
        ("=IFS(1/0,1,{1;0;1},4)", "Div0", "0"),
        ("=IFS(\"x\",1,TRUE,A1:A3)", "Value", "Value"),
        ("=IFS(\"x\",1,1/0,A1:A3)", "Value", "Value"),
        ("=IFS(FALSE,A1:A3,\"x\",1)", "Value", "0"),
        ("=IFS(TRUE,1,\"x\",A1:A3)", "1", "0"),
        ("=IFS(FALSE,{1;2;3},\"x\",1)", "Value", "0"),
        ("=IFS(FALSE,{1;2;3},{1,0},1)", "1", "0"),
    ] {
        let cells = [
            (1, 1, "3"),
            (2, 1, "4"),
            (3, 1, "5"),
            (1, 8, formula),
            (1, 10, "=H2"),
        ];
        let shown = shown(CalcMode::Automatic, &cells);
        assert_eq!([&*shown[3], &*shown[4]], [first, below], "{formula}");
    }
}

/// Enters `entries` and gives what `cells` show after each entry from `from` on, a held result marked with a star.
fn after_each(entries: &[(&str, &str)], from: usize, cells: &[&str]) -> Vec<String> {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() },
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |cell: &str| {
        let (column, row) = cell.split_at(1);
        CellKey::new(sheet, row.parse().unwrap(), u32::from(column.as_bytes()[0] - b'A') + 1).unwrap()
    };
    let request = ProjectionRequest { cells: cells.iter().map(|cell| at(cell)).collect() };
    let mut seen = Vec::new();
    for (i, (cell, text)) in entries.iter().enumerate() {
        assert!(session.dispatch(SkinIntent::EnterCell { at: at(cell), text: (*text).into() }).accepted(), "{text}");
        if i < from {
            continue;
        }
        let page = project(session.host(), &request).unwrap();
        let values = page.cells().iter().map(|cell| {
            let held = matches!(cell.value(), ProjectedValue::Calculated { calculation, .. } if calculation.held_by_circular_rule());
            let shown = cell.value().shown();
            let value = match shown.as_ref().map(|value| value.core_ref()) {
                Some(CoreRef::Number(n)) => n.to_string(),
                Some(CoreRef::Error(e)) => format!("{e:?}"),
                other => format!("{other:?}"),
            };
            if held { format!("{value}*") } else { value }
        });
        seen.push(values.collect::<Vec<_>>().join(" "));
    }
    seen
}

/// A2's list waits for B1's to give up B2, and B1 reads A2. That wait for space is no circular reference: the lists
/// change places and a sum beside them follows its other input, whichever changes first
/// (docs/reviews/codex/spill-addition.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sum_follows_its_inputs_after_two_lists_exchange_a_cell() {
    for start in ["100", "A2"] {
        let list = format!("=SEQUENCE(D1,1,{start})");
        let sheet = [("D1", "2"), ("E2", "7"), ("A2", "=SEQUENCE(1,3-D1,100)"), ("B1", &list), ("F2", "=B2+E2")];
        for changes in [[("D1", "1"), ("E2", "47")], [("E2", "47"), ("D1", "1")]] {
            let entries: Vec<_> = sheet.into_iter().chain(changes).collect();
            let seen = after_each(&entries, 4, &["B2", "E2", "F2"]);
            assert_eq!((seen[0].as_str(), seen[2].as_str()), ("101 7 108", "101 47 148"), "{start} {changes:?}");
        }
    }
}

/// Lists that exchange cells while one reads the other, as Excel 16.0.20729 shows them after each change of D1
/// (tests/fixtures/engine, ms-rankties-simple, -splits, -opposite, -delta, -wide, -length and -separate).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn two_lists_exchange_cells_while_one_reads_the_other() {
    let check = |sheet: [(&str, &str); 3], changes: &[(&str, &str)], cells: &[&str], excel: &[&str]| {
        let entries: Vec<_> = sheet.iter().chain(changes).copied().collect();
        assert_eq!(after_each(&entries, 2, cells), excel, "{sheet:?}");
    };
    let row = ("A2", "=SEQUENCE(1,3-D1,5)");
    check([("D1", "2"), row, ("B1", "=SEQUENCE(D1)+0*A2")], &[("D1", "1")], &["B1", "A2", "B2"], &["1 5 2", "1 5 6"]);
    check(
        [("D1", "1"), ("A2", "=SEQUENCE(1,3-D1,100)"), ("B1", "=SEQUENCE(D1,1,A2)")],
        &[("D1", "2"), ("D1", "1")],
        &["B1", "A2", "B2"],
        &["100 100 101"; 3],
    );
    check(
        [("D1", "1"), ("B1", "=SEQUENCE(D1,1,10)"), ("A2", "=SEQUENCE(1,3-D1,100)+0*IFERROR(B1,0)")],
        &[("D1", "2"), ("D1", "1"), ("D1", "2")],
        &["B1", "A2", "B2"],
        &["10 100 101", "10 100 11", "10 100 101", "10 100 11"],
    );
    check(
        [("D1", "2"), ("A2", "=SEQUENCE(1,3-D1,5*D1)"), ("B1", "=SEQUENCE(D1)+A2")],
        &[("D1", "1")],
        &["B1", "A2", "B2"],
        &["11 10 12", "6 5 6"],
    );
    check(
        [("D1", "2"), ("A2", "=SEQUENCE(1,4-D1*2+1,5)"), ("B1", "=SEQUENCE(D1,2)+0*A2")],
        &[("D1", "1")],
        &["B1", "C1", "A2", "B2", "C2"],
        &["1 2 5 3 4", "1 2 5 6 7"],
    );
    // The column gives up nothing while the row it reads has no room, so the row stays blocked.
    check(
        [("D1", "1"), ("A2", "=SEQUENCE(1,3-D1,100)"), ("B1", "=SEQUENCE(3-COLUMNS(A2#),1,10)")],
        &[("D1", "2"), ("D1", "1")],
        &["B1", "A2", "B2"],
        &["10 100 101", "10 100 11", "10 Spill 11"],
    );
    let entries = [
        ("D1", "2"),
        ("E1", "1"),
        ("A2", "=SEQUENCE(1,E1,5)"),
        ("B1", "=SEQUENCE(D1)+0*A2"),
        ("E1", "2"),
        ("D1", "1"),
    ];
    assert_eq!(after_each(&entries, 3, &["B1", "A2", "B2"]), ["1 5 2", "Spill Spill Spill", "1 5 6"]);
}

/// The list that waits for room can be a reference too, and lists that read each other's values stay on a circle.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_reference_waits_for_room_too_and_a_circle_of_values_stays() {
    let entries = [
        ("H1", "5"),
        ("I1", "6"),
        ("D1", "2"),
        ("A2", "=H1:INDEX(H1:I1,3-D1)"),
        ("B1", "=SEQUENCE(D1)+0*A2"),
        ("D1", "1"),
        ("D1", "2"),
    ];
    assert_eq!(after_each(&entries, 4, &["B1", "A2", "B2"]), ["1 5 2", "1 5 6", "1 5 2"]);
    let entries = [("D1", "2"), ("A2", "=SEQUENCE(1,3-D1,5)+0*B1"), ("B1", "=SEQUENCE(D1)+0*A2"), ("D1", "1")];
    assert_eq!(after_each(&entries, 2, &["B1", "A2"]), ["0* 5*"; 2]);
}
