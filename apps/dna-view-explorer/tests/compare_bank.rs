//! M5 of review-2026-12-02-formula-explorer.md, registered in the divergence bank (dc-a1r06): the
//! Compare line of the Formula Explorer view over the answers it holds.

use calc_skin::{ArrayPosition, FormulaAnswer, RawValue, TrialValue};
use dna_skin_runtime::{Live, RequestState};
use dna_view_explorer::microscope::compare_line;
use calc_skin::{Provenance, Shown, TrialCell};

fn answered(raw: RawValue, formatted: &str) -> RequestState<FormulaAnswer> {
    let mut state = RequestState::default();
    let id = state.begin();
    let cell = TrialCell { raw, formatted: formatted.to_owned(), conditional_match: false };
    let shown = Shown { value: TrialValue::Scalar(cell), provenance: Provenance::Literal };
    assert!(state.finish(id, Ok(FormulaAnswer::Evaluated(shown))));
    state
}

/// dc-a1r06 (M5): a second formula's verdict is not kept once either formula or a toggle is
/// edited (the view marks the state with `RequestState::edited`).
/// Native-only: the crate declares no wasm test runner for integration tests (dc-b6wfn remainder).
#[test]
fn dc_a1r06__an_edit_clears_the_second_verdict() {
    let first = Some(0.3f64.to_bits());
    let mut second = answered(RawValue::Number { bits: (0.1f64 + 0.2).to_bits() }, "0.3");
    assert_eq!(compare_line(first, &second, "0").as_deref(), Some("Different: 1 ulp apart"));
    second.edited();
    assert_eq!(second.live(), &Live::Outdated);
    assert_eq!(compare_line(first, &second, "0"), None);
    // Nothing asked yet: no line either.
    assert_eq!(compare_line(first, &RequestState::default(), "0"), None);
}

/// dc-a1r06 (M5): text, error, logical and array results are not numbers, and Compare says so.
/// Native-only: the crate declares no wasm test runner for integration tests (dc-b6wfn remainder).
#[test]
fn dc_a1r06__a_non_number_second_result_says_compare_needs_two_numbers() {
    let words = "Compare needs two numbers: both formulas must give a single number.";
    let first = Some(1.0f64.to_bits());
    for raw in [
        RawValue::Text(vec![104, 105]),
        RawValue::Error("#N/A".to_owned()),
        RawValue::Logical(true),
        RawValue::Blank,
    ] {
        let second = answered(raw, "x");
        assert_eq!(compare_line(first, &second, "0").as_deref(), Some(words));
    }
    // The first result is the one that is not a number.
    let number = answered(RawValue::Number { bits: 1.0f64.to_bits() }, "1");
    assert_eq!(compare_line(None, &number, "0").as_deref(), Some(words));
    // An array second result.
    let mut array = RequestState::default();
    let id = array.begin();
    let shown = Shown {
        value: TrialValue::Array {
            rows: 1,
            columns: 1,
            position: ArrayPosition::default(),
            cells: vec![vec![TrialCell {
                raw: RawValue::Number { bits: 1.0f64.to_bits() },
                formatted: "1".to_owned(),
                conditional_match: false,
            }]],
        },
        provenance: Provenance::Literal,
    };
    array.finish(id, Ok(FormulaAnswer::Evaluated(shown)));
    assert_eq!(compare_line(first, &array, "0").as_deref(), Some(words));
}

