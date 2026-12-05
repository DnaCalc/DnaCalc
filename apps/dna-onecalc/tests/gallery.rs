//! dc-z5s6h: the Formula Gallery as a regression suite. Every plate of
//! `docs/fun/formula-gallery.json` is evaluated through the route the Formula Explorer runs (the
//! formula port over `FormulaHost`) and judged against Excel's recorded answer (numbers by bits).
//! A refused or different plate is a counted failure; `KNOWN_FAILURES` lists them by id and the
//! test fails when the list and the result differ in either direction.

#![allow(non_snake_case)]

use calc_formula_host::FormulaHost;
use calc_skin::{FormulaQuery, Trial};
use dna_view_explorer::gallery::{Verdict, judge, plates};

/// Plates the engine does not yet match, each with the owning bead.
const KNOWN_FAILURES: &[&str] = &[];

/// Native-only: evaluates all plates on one thread with a deep stack (recursion plates).
#[test]
fn dc_z5s6h__every_plate_matches_excel_or_is_a_counted_failure() {
    let handle = std::thread::Builder::new()
        .stack_size(2048 * 1024 * 1024)
        .spawn(|| {
            // The depth calc-host runs with, on a stack that holds it (the browser's 1 MB stack holds 64).
            calc_fml::set_call_depth_limit(calc_fml::EXCEL_CALL_DEPTH);
            let mut host = FormulaHost::default();
            let mut failed = Vec::new();
            let all = plates();
            assert!(all.len() >= 60, "{} plates", all.len());
            for plate in &all {
                let trial = Trial { formula: plate.formula.clone(), ..Default::default() };
                let answer = host.handle(FormulaQuery::EvaluateUnpinned(trial));
                let verdict = judge(plate, &answer);
                if verdict != Verdict::Match {
                    eprintln!("FAIL {}: {verdict:?}", plate.id);
                    failed.push(plate.id.clone());
                }
            }
            eprintln!("gallery: {} of {} match Excel", all.len() - failed.len(), all.len());
            failed
        })
        .unwrap();
    let failed = handle.join().unwrap();
    let known: Vec<String> = KNOWN_FAILURES.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(failed, known);
}
