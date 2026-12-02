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

/// H3 of review-2026-12-02-formula-explorer.md, generated from the catalogue so a function added
/// later is covered: Detach must refuse every call that passes a range where the function's
/// parameter class is Reference (the rewrite would hand it an array, which Excel answers #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_a1r06__detach_refuses_every_catalogue_function_that_needs_a_reference() {
    use calc_func::{catalogue, Notation, ParameterClass};
    let mut checked = 0;
    let mut accepted = Vec::new();
    for target in catalogue().surfaces().filter(|t| t.notation() == Notation::Call) {
        let max = target.arity().max.min(8);
        let Some(index) = (0..max).find(|&i| target.parameter_class(i) == Some(ParameterClass::Reference)) else {
            continue;
        };
        // arguments before `index` are plain numbers, `index` is a range, none after
        let mut args: Vec<String> = (0..index).map(|_| "1".to_owned()).collect();
        args.push("A1:A99".to_owned());
        let formula = format!("={}({})", target.spelling(), args.join(","));
        checked += 1;
        if calc_formula_host::detach::detach(&formula).is_ok() {
            accepted.push(formula);
        }
    }
    assert!(checked > 10, "the catalogue has Reference-class parameters: {checked}");
    assert!(accepted.is_empty(), "Detach rewrote a range the function needs as a reference: {accepted:?}");
}

/// M3 of review-2026-12-02-formula-explorer.md, through the route the application runs
/// (`FormulaHost` export then open): the 1904 date system and the legacy toggle survive.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_a1r06__export_then_open_keeps_the_1904_and_legacy_toggles() {
    use calc_formula_host::FormulaHost;
    use calc_skin::{FormulaAnswer, FormulaQuery, Trial};
    for (date_1904, legacy) in [(true, false), (false, true), (true, true), (false, false)] {
        let mut host = FormulaHost::default();
        let trial = Trial {
            // spills, so the dynamic and the legacy form are different cells in the file
            formula: "=DATE(1904,1,2)+{0,0}".into(),
            number_format: "General".into(),
            date_1904,
            legacy,
            ..Trial::default()
        };
        let Ok(FormulaAnswer::File(bytes)) = host.handle(FormulaQuery::ExportWorkbook(trial.clone())) else {
            panic!("export refused for 1904={date_1904} legacy={legacy}");
        };
        let mut other = FormulaHost::default();
        let Ok(FormulaAnswer::Opened(back)) = other.handle(FormulaQuery::OpenWorkbook(bytes)) else {
            panic!("import refused for 1904={date_1904} legacy={legacy}");
        };
        assert_eq!((back.date_1904, back.legacy), (date_1904, legacy), "toggles after export and open");
    }
}
