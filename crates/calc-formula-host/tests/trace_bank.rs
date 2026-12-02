//! dc-ivzbx, registered in the divergence bank (dc-a1r06): the Formula Explorer trace of a formula
//! through the route the application runs (`trace::trace` over a `Session`). Each case is a
//! finding of review-2026-12-02-formula-explorer.md (H1, H2, M2).

use calc_formula_host::shown::Authored;
use calc_formula_host::trace::trace;
use calc_formula_host::Session;

fn authored(formula: &str) -> Authored {
    Authored {
        formula: formula.to_owned(),
        ..Authored::default()
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_a1r06__a_reduce_trace_lists_no_accumulator_steps() {
    let mut session = Session::new("Sheet1").unwrap();
    let traced = trace(&mut session, &authored("=REDUCE(0,{1,2,3},LAMBDA(a,b,a+b))"));
    assert!(traced.steps.iter().all(|step| step.text != "a+b"));
    assert_eq!(traced.steps.last().map(|step| step.value.as_str()), Some("6"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_a1r06__a_trace_over_a_million_lambda_runs_is_bounded_and_says_so() {
    let mut session = Session::new("Sheet1").unwrap();
    let traced = trace(&mut session, &authored("=ROWS(MAP(SEQUENCE(1000000),LAMBDA(x,x+1)))"));
    assert!(!traced.steps.is_empty() && traced.steps.len() <= 200);
    assert!(traced.note.contains("more than"));
}
