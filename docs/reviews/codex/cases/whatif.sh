#!/usr/bin/env bash
# Run from the checkout under test with Bash, jq and the project toolchain.
source "$(dirname "$0")/shell-case.sh"
src="$PWD/apps/dna-view-whatif/src"
# Use the real ranges reader, its query budget and its address formatter.
cat >"$out/whatif.rs" <<RS
#![allow(dead_code)]
#[path = "$tests/page/mod.rs"] mod page;
mod asking {
    use calc_skin::Budget;
    $(sed -n '/^pub(crate) const BUDGET:/p' "$src/asking.rs")
}
#[path = "$src/model.rs"] mod model;
#[path = "$src/ranges.rs"] mod ranges;
mod reading {
    use calc_skin::grid::Key;
    $(sed -n '/^pub(crate) fn address(/,/^}/p' "$src/reading.rs")
}
RS
cat >>"$out/whatif.rs" <<'RS'
use calc_skin::{Change, ModelChange, WorkbookPort, grid::Area, query, query::Query};
use dna_kit::changes::{enter, submit};
use leptos::prelude::*;

#[test]
fn good_row_survives_a_label_error() {
    let mut missing = Vec::new();
    for error_row in [3, 2] {
        let page = page::Page::open();
        let at = |r, c| page.at(r, c);
        let mut changes = vec![enter(at(1, 8), "4"), enter(at(2, 8), "18")];
        for (r, row) in [
            (1, ["Input", "Now", "Low", "Most likely", "High"]),
            (error_row, ["Rate", "=H1", "3", "4", "5"]),
            (5 - error_row, ["Cost", "=H2", "16", "18", "23"]),
        ] {
            for (i, text) in row.into_iter().enumerate() {
                changes.push(enter(at(r, i as u32 + 1), text));
            }
        }
        submit(page.session, "Fill", changes, || {}).unwrap();
        page.settle();
        let table = ModelChange::CreateTable {
            selected: Area(at(1, 1), at(3, 5)), headers: true, style: None, name: Some("Uncertainty".into()),
        };
        submit(page.session, "Table", vec![Change::Model(table)], || {}).unwrap();
        page.settle();
        let followed = ranges::follow(page.session);
        for text in ["=\"Rate\"", "=NA()", "Rate"] {
            submit(page.session, "Label", vec![enter(at(error_row, 1), text)], || {}).unwrap();
            page.settle();
            let formula = r#"=HSTACK(Uncertainty[Input],IFERROR(FORMULATEXT(Uncertainty[Now]),""),Uncertainty[Low],Uncertainty[Most likely],Uncertainty[High])"#;
            let q = query::EvaluateDraftPart { at: at(1, 1), len: formula.len() - 1, formula: formula.into(), start: 1, calls: false };
            let literal = query::EvaluateDraftPart::decode(page.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.literal;
            assert!(literal.contains(r#""Cost","=H2",16,18,23"#), "{literal}");
            // Drive the structure read and then the values read, including after an edit.
            for _ in 0..4 {
                let _ = followed.get_untracked();
                page.settle();
            }
            let result = followed.get_untracked().unwrap();
            assert!(result.table.is_some());
            let rows: Vec<_> = result.sound().map(|row| (row.name.as_str(), row.row)).collect();
            println!("A{error_row}={text}: {literal} -> {rows:?}, faults={:?}", result.faults);
            if !result.sound().any(|r| r.at == at(2, 8) && r.name == "Cost" && r.row == 5 - error_row
                && [r.low, r.likely, r.high] == [16.0, 18.0, 23.0]) {
                missing.push((error_row, text));
            }
        }
    }
    assert!(missing.is_empty(), "Cost missing or changed after edits to another input: {missing:?}");
}
RS
run_case whatif good_row_survives_a_label_error
