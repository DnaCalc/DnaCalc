//! Parts of the formula evaluated on their own: F9 on a selected part, and the evaluation trace
//! (the port of DnaOneCalc's X-Ray, dc-wr9). The evaluation is dna-formula-ui's
//! [`calc_formula_kernel::parts`], shared with DNA Calc; here it runs over the session's one evaluator,
//! [`Session::calculate_text`], with the same inputs, form, environment and functions as the whole
//! formula.

use crate::display;
use crate::session::Session;
use crate::shown::{Authored, prepare};
use calc_fml::{FormatProfile, RecordedNodes};
use calc_func::value::CalcValue;
use calc_formula_kernel::parts::PartEvaluator;

pub use calc_formula_kernel::parts::{MAX_TRACE_STEPS, PartValue, Trace, TraceStep};

/// The session as the evaluator of a part.
struct SessionEvaluator<'a> {
    session: &'a mut Session,
    /// The pass the shown result came from, handed to the trace instead of evaluating again.
    shown_pass: Option<Result<RecordedNodes, String>>,
    from_shown: bool,
}

impl<'a> SessionEvaluator<'a> {
    fn new(session: &'a mut Session) -> Self {
        Self { session, shown_pass: None, from_shown: false }
    }
}

impl PartEvaluator for SessionEvaluator<'_> {
    fn calculate(&mut self, text: &str) -> Result<CalcValue, String> {
        let calculation = self.session.calculate_text(text);
        match calculation.result {
            Some(value) => Ok(value),
            None => Err(calculation
                .diagnostics
                .first()
                .map_or_else(|| "no value".to_owned(), |d| display::diagnostic(self.session, d))),
        }
    }

    fn profile(&self) -> Option<FormatProfile> {
        self.session
            .environment()
            .and_then(|environment| environment.profile)
    }

    fn pass_is_shown(&self) -> bool {
        self.from_shown
    }

    fn trace_pass(&mut self, formula: &str) -> Option<Result<RecordedNodes, String>> {
        if let Some(pass) = self.shown_pass.take() {
            return Some(pass);
        }
        let (calculation, nodes) = self.session.calculate_text_traced(formula);
        Some(match nodes {
            Some(nodes) if calculation.result.is_some() => Ok(nodes),
            _ => Err(calculation
                .diagnostics
                .first()
                .map_or_else(|| "no value".to_owned(), |d| display::diagnostic(self.session, d))),
        })
    }
}

/// The value of the part of `authored`'s formula at `start`..`start + len` (UTF-16 code units).
pub fn evaluate_part(
    session: &mut Session,
    authored: &Authored,
    start: usize,
    len: usize,
) -> Result<PartValue, String> {
    prepare(session, authored);
    calc_formula_kernel::parts::evaluate_part(
        &mut SessionEvaluator::new(session),
        &authored.formula,
        start,
        len,
    )
}

/// The evaluation of `authored`'s formula with its trace taken from that same pass: the result
/// shown and every step of the trace come from one evaluation, so RAND and NOW agree between them.
pub fn trace_shown(session: &mut Session, authored: &Authored) -> (Trace, crate::shown::Shown) {
    let (shown, nodes) = crate::shown::evaluate_recorded(session, authored);
    let mut evaluator = SessionEvaluator::new(session);
    if let Some(nodes) = nodes {
        evaluator.shown_pass = Some(if shown.result == "not calculated" {
            Err(shown.diagnostics.first().cloned().unwrap_or_else(|| "no value".to_owned()))
        } else {
            Ok(nodes)
        });
        evaluator.from_shown = true;
    }
    let traced = calc_formula_kernel::parts::trace(&mut evaluator, &authored.formula);
    (traced, shown)
}

/// The evaluation trace of `authored`'s formula: every part with its value, innermost first.
pub fn trace(session: &mut Session, authored: &Authored) -> Trace {
    prepare(session, authored);
    calc_formula_kernel::parts::trace(&mut SessionEvaluator::new(session), &authored.formula)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid;

    fn authored(formula: &str, cells: &[(usize, &str)]) -> Authored {
        let mut state = Authored {
            formula: formula.to_owned(),
            ..Authored::default()
        };
        for (index, text) in cells {
            state.grid[*index] = (*text).to_owned();
        }
        state
    }

    fn span_of(formula: &str, part: &str) -> (usize, usize) {
        let at = formula.find(part).expect("the part is in the formula");
        let start = formula[..at].encode_utf16().count();
        (start, part.encode_utf16().count())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_selected_part_gives_its_value_as_formula_text() {
        let mut session = Session::new("Sheet1").unwrap();
        let state = authored(
            "=SUM(A1:A2)*2+LEN(\"ab\")",
            &[(0, "1.5"), (grid::COLUMNS as usize, "2")],
        );
        let (start, len) = span_of(&state.formula, "SUM(A1:A2)");
        let part = evaluate_part(&mut session, &state, start, len).unwrap();
        assert_eq!(
            (part.literal.as_str(), part.shown.as_str()),
            ("3.5", "number 3.5")
        );
        let (start, len) = span_of(&state.formula, "LEN(\"ab\")");
        assert_eq!(
            evaluate_part(&mut session, &state, start, len)
                .unwrap()
                .literal,
            "2"
        );
        // A range is an array constant, a text keeps its quotes, an error is its spelling.
        let (start, len) = span_of(&state.formula, "A1:A2");
        assert_eq!(
            evaluate_part(&mut session, &state, start, len)
                .unwrap()
                .literal,
            "{1.5;2}"
        );
        let state = authored("=\"a\"&\"b\"&1/0", &[]);
        let (start, len) = span_of(&state.formula, "\"a\"&\"b\"");
        assert_eq!(
            evaluate_part(&mut session, &state, start, len)
                .unwrap()
                .literal,
            "\"ab\""
        );
        let (start, len) = span_of(&state.formula, "1/0");
        assert_eq!(
            evaluate_part(&mut session, &state, start, len)
                .unwrap()
                .literal,
            "#DIV/0!"
        );
        // The whole formula, with its `=`; and nothing selected is a request to select.
        let (_, whole) = span_of(&state.formula, &state.formula);
        assert!(
            evaluate_part(&mut session, &state, 0, whole)
                .unwrap()
                .literal
                .starts_with('#')
        );
        assert!(
            evaluate_part(&mut session, &state, 2, 0)
                .unwrap_err()
                .starts_with("Select")
        );
        // An unknown function is #NAME?, a value like any other.
        assert!(
            evaluate_part(&mut session, &authored("=NOSUCH(1)+1", &[]), 1, 9)
                .is_ok_and(|v| v.literal == "#NAME?")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_part_inside_let_sees_the_bindings_before_it_and_a_lambda_parameter_has_no_value() {
        let mut session = Session::new("Sheet1").unwrap();
        let state = authored("=LET(a,2,b,a*10,b+a)", &[]);
        let (start, len) = span_of(&state.formula, "b+a");
        assert_eq!(
            evaluate_part(&mut session, &state, start, len)
                .unwrap()
                .literal,
            "22"
        );
        let (start, len) = span_of(&state.formula, "a*10");
        assert_eq!(
            evaluate_part(&mut session, &state, start, len)
                .unwrap()
                .literal,
            "20"
        );
        let state = authored("=MAP({1,2},LAMBDA(x,x*3))", &[]);
        let (start, len) = span_of(&state.formula, "x*3");
        let refusal = evaluate_part(&mut session, &state, start, len).unwrap_err();
        assert!(refusal.contains("LAMBDA parameter"), "{refusal}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_trace_is_one_evaluation_and_marks_the_branch_if_skipped() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=IF(TRUE,1,RAND())", &[]));
        let rand = traced
            .steps
            .iter()
            .find(|step| step.text == "RAND()")
            .expect("the skipped part is listed");
        assert!(rand.skipped);
        assert_eq!(rand.value, "not evaluated");
        // A LET value is evaluated once: one step carries the one value the formula used.
        let traced = trace(&mut session, &authored("=LET(r,2*3,r-r)", &[]));
        assert_eq!(traced.steps.iter().filter(|s| s.text == "2*3").count(), 1);
        assert_eq!(traced.steps.iter().find(|s| s.text == "LET(r,2*3,r-r)").unwrap().value, "0");
        // A fault leaves no parts to mark as skipped: the trace says why.
        let traced = trace(&mut session, &authored("=NOSUCH_FN(", &[]));
        assert!(traced.steps.is_empty());
        // A LAMBDA's body has a step with the value it gave when called.
        let traced = trace(&mut session, &authored("=MAP({1,2},LAMBDA(x,x*3))", &[]));
        assert!(traced.steps.iter().any(|s| s.text == "x*3" && s.value.contains('3')));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_trace_lists_every_part_innermost_first_with_its_value() {
        let mut session = Session::new("Sheet1").unwrap();
        let state = authored(
            "=SUM(A1:A2)*2",
            &[(0, "1.5"), (grid::COLUMNS as usize, "2")],
        );
        let traced = trace(&mut session, &state);
        let steps: Vec<(&str, &str, usize)> = traced
            .steps
            .iter()
            .map(|s| (s.text.as_str(), s.value.as_str(), s.depth))
            .collect();
        assert_eq!(
            steps,
            [
                ("A1:A2", "{1.5;2}", 2),
                ("SUM(A1:A2)", "3.5", 1),
                ("SUM(A1:A2)*2", "7", 0)
            ]
        );
        // The names a LET declares have no step; its values and body do, with the bindings.
        let state = authored("=LET(a,2,a*5)", &[]);
        let traced = trace(&mut session, &state);
        let texts: Vec<&str> = traced.steps.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["a", "a*5", "LET(a,2,a*5)"]);
        assert_eq!(traced.steps[0].value, "2");
        assert_eq!(traced.steps[2].value, "10");
        // A constant formula is its own step; a syntax error is no trace.
        assert_eq!(
            super::trace(&mut session, &authored("=42", &[]))
                .steps
                .len(),
            1
        );
        assert!(
            super::trace(&mut session, &authored("=1+", &[]))
                .steps
                .is_empty()
        );
    }

    fn texts(traced: &calc_formula_kernel::parts::Trace) -> Vec<&str> {
        traced.steps.iter().map(|s| s.text.as_str()).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reduce_trace_lists_no_accumulator_steps_and_says_so() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=REDUCE(0,{1,2,3},LAMBDA(a,b,a+b))", &[]));
        assert!(!texts(&traced).contains(&"a+b"), "{:?}", texts(&traced));
        assert!(traced.note.contains("fresh evaluation"), "{}", traced.note);
        assert!(traced.note.contains("REDUCE"), "{}", traced.note);
        let root = traced.steps.last().unwrap();
        assert_eq!((root.text.as_str(), root.value.as_str()), ("REDUCE(0,{1,2,3},LAMBDA(a,b,a+b))", "6"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_lambda_body_that_ran_many_times_is_listed_once() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=MAP({1,2,3},LAMBDA(x,x*3))", &[]));
        assert_eq!(texts(&traced).iter().filter(|t| **t == "x*3").count(), 1, "{:?}", texts(&traced));
        assert!(traced.note.contains("first run"), "{}", traced.note);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_huge_map_trace_is_bounded_and_says_it_was_cut_short() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=ROWS(MAP(SEQUENCE(1000000),LAMBDA(x,x+1)))", &[]));
        assert!(traced.steps.len() <= 200, "{}", traced.steps.len());
        assert!(!traced.steps.is_empty());
        assert!(traced.note.contains("more than"), "{}", traced.note);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn skipped_parts_are_told_by_span_so_a_twin_part_is_not_confused() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=IF(TRUE,ABS(-1),ABS(-1))", &[]));
        let rands: Vec<bool> = traced.steps.iter().filter(|s| s.text == "ABS(-1)").map(|s| s.skipped).collect();
        assert_eq!(rands.len(), 2, "{:?} {}", texts(&traced), traced.note);
        assert_eq!(rands.iter().filter(|s| **s).count(), 1);
        let traced = trace(&mut session, &authored("=CHOOSE(2,10,20,30)", &[]));
        let skipped: Vec<&str> = traced.steps.iter().filter(|s| s.skipped).map(|s| s.text.as_str()).collect();
        assert!(!skipped.contains(&"20"), "{skipped:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_if_with_an_array_condition_skips_nothing_it_ran() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=IF({TRUE,FALSE},1,2)", &[]));
        assert!(traced.steps.iter().all(|s| !s.skipped), "{:?}", traced.steps.iter().map(|s| (&s.text, s.skipped)).collect::<Vec<_>>());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_subtraction_that_is_not_zero_keeps_its_root_step() {
        let mut session = Session::new("Sheet1").unwrap();
        let traced = trace(&mut session, &authored("=1-1", &[]));
        assert_eq!(traced.steps.last().map(|s| (s.text.as_str(), s.value.as_str())), Some(("1-1", "0")));
        let traced = trace(&mut session, &authored("=0.5-0.4-0.1", &[]));
        let root = traced.steps.last().unwrap();
        assert_eq!(root.text, "0.5-0.4-0.1");
        assert_eq!(root.depth, 0);
        assert!(traced.steps.iter().any(|s| s.text == "0.5-0.4"));
    }

    /// A random source that gives each draw a new value and counts the draws.
    struct Draws(std::rc::Rc<std::cell::Cell<usize>>);

    impl calc_fml::RandomSource for Draws {
        fn next_unit(&mut self) -> f64 {
            self.0.set(self.0.get() + 1);
            f64::from(self.0.get() as u32) / 16.0
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_shown_result_is_the_traced_pass_so_rand_draws_once_and_agrees() {
        let draws = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut session = Session::new("Sheet1").unwrap();
        session.set_random_source(Some(Box::new(Draws(draws.clone()))));
        let state = authored("=RAND()+0", &[]);
        let (traced, shown) = trace_shown(&mut session, &state);
        assert_eq!(draws.get(), 1, "one evaluation, one draw");
        assert_eq!(shown.result, "number 0.0625", "{:?}", shown.diagnostics);
        let root = traced.steps.last().expect("a root step");
        assert_eq!(root.value, "0.0625");
        assert!(!traced.note.contains("fresh evaluation"), "{}", traced.note);
        // The plain path still draws once per evaluation.
        let _ = crate::shown::evaluate(&mut session, &state);
        assert_eq!(draws.get(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tracing_changes_neither_the_reads_nor_the_result_of_the_evaluation() {
        let mut session = Session::new("Sheet1").unwrap();
        let state = authored("=ROWS(A1:A9)+SUM(B1:B2)", &[(0, "1.5"), (1, "2")]);
        prepare(&mut session, &state);
        let plain = session.calculate_text(&state.formula);
        let (traced, nodes) = session.calculate_text_traced(&state.formula);
        assert!(nodes.is_some());
        assert_eq!(plain.reads, traced.reads);
        assert_eq!(plain.result, traced.result);
        assert_eq!(plain.diagnostics, traced.diagnostics);
    }
}
