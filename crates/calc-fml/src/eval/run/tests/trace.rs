//! The single-pass evaluation trace (dc-wupc4): the evaluator shows an observer each node it
//! evaluated, as it evaluated it, with the node's span, kind and value; a node it never ran
//! (the untaken branch of IF, IFERROR's fallback) is in the plan's traced nodes but never shown.

use super::*;
use crate::syntax::SyntaxKind;
use crate::{EvaluatedNode, compile_traced};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, PartialEq)]
struct Seen {
    text: String,
    span: (usize, usize),
    kind: SyntaxKind,
    value: CalcValue,
    binding: Option<String>,
}

#[derive(Default)]
struct Nodes {
    seen: Vec<Seen>,
    formula: Vec<u16>,
}

impl EvaluationObserver for Nodes {
    fn called(&mut self, _: ExecutedCall) {}

    fn evaluated(&mut self, node: EvaluatedNode<'_>) {
        let span = node.span();
        self.seen.push(Seen {
            text: String::from_utf16(&self.formula[span.start..span.end()]).unwrap(),
            span: (span.start, span.end()),
            kind: node.kind(),
            value: node.value().clone(),
            binding: node.binding().map(str::to_owned),
        });
    }

    fn returned(&mut self, _: EvaluationReport<'_>) {}
}

struct Counting(Rc<RefCell<usize>>);

impl RandomSource for Counting {
    fn next_unit(&mut self) -> f64 {
        *self.0.borrow_mut() += 1;
        0.25
    }
}

/// Evaluates `formula` with a trace; the nodes shown, the draws taken and the nodes the plan
/// traces that were never shown (their texts).
fn traced(formula: &str) -> (Vec<Seen>, usize, Vec<String>, CalcValue) {
    let anchor = observed_anchor();
    let plan = compile_traced(
        &parse_formula(formula),
        ReferenceNotation::A1,
        anchor,
        &NoSheets,
        FormulaForm::Legacy,
        None,
    )
    .unwrap();
    let instance = instantiate(&plan, anchor);
    let mut reader = Everywhere(CalcValue::number(3.0), 0);
    let mut scratch = EvalScratch::new();
    let draws = Rc::new(RefCell::new(0));
    let mut random = Counting(draws.clone());
    let mut nodes = Nodes {
        formula: formula.encode_utf16().collect(),
        ..Nodes::default()
    };
    let value = evaluate(
        EvalFrame::new(&instance, &mut scratch),
        &mut FormulaEvaluationContext::new(
            &NumericMode::Fast,
            &mut reader,
            None,
            None,
            crate::ReadRequest::DEPENDENCY,
        )
        .with_random(&mut random)
        .observed_by(&mut nodes),
    )
    .unwrap();
    let units: Vec<u16> = formula.encode_utf16().collect();
    let skipped = plan
        .traced_nodes()
        .filter(|node| {
            !nodes
                .seen
                .iter()
                .any(|seen| seen.span == (node.span().start, node.span().end()))
        })
        .map(|node| String::from_utf16(&units[node.span().start..node.span().end()]).unwrap())
        .collect();
    let drawn = *draws.borrow();
    (nodes.seen, drawn, skipped, value)
}

fn texts(seen: &[Seen]) -> Vec<&str> {
    seen.iter().map(|s| s.text.as_str()).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn nodes_arrive_in_evaluation_order_with_values() {
    let (seen, _, skipped, value) = traced("=1+2*3");
    assert_eq!(value, CalcValue::number(7.0));
    assert_eq!(texts(&seen), ["1", "2", "3", "2*3", "1+2*3"]);
    assert_eq!(seen[3].value, CalcValue::number(6.0));
    assert_eq!(seen[4].value, CalcValue::number(7.0));
    assert!(skipped.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rand_is_evaluated_once() {
    let (seen, drawn, _, _) = traced("=RAND()+RAND()");
    assert_eq!(drawn, 2);
    assert_eq!(seen.iter().filter(|s| s.text == "RAND()").count(), 2);
    let (seen, drawn, _, _) = traced("=LET(r,RAND(),r+r)");
    assert_eq!(drawn, 1);
    assert_eq!(seen.iter().filter(|s| s.text == "RAND()").count(), 1);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn if_skips_its_untaken_branch() {
    let (seen, _, skipped, value) = traced("=IF(TRUE,1,RAND())");
    assert_eq!(value, CalcValue::number(1.0));
    assert_eq!(skipped, ["RAND()"]);
    assert!(!texts(&seen).contains(&"RAND()"));
    let (_, drawn, skipped, _) = traced("=IFERROR(4,RAND()/0)");
    assert_eq!(drawn, 0);
    assert!(skipped.contains(&"RAND()/0".to_owned()));
}

/// dc-yf9sc M6: a part that occurs twice is skipped by position, not by its text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_skipped_part_that_occurs_twice_is_reported_skipped() {
    let (seen, drawn, skipped, _) = traced("=IF(TRUE,RAND(),RAND())");
    assert_eq!(drawn, 1);
    assert_eq!(seen.iter().filter(|s| s.text == "RAND()").count(), 1);
    assert_eq!(skipped, ["RAND()"]);
}

/// dc-yf9sc M6: CHOOSE runs the chosen argument only.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn choose_runs_only_the_chosen_argument() {
    let (seen, drawn, skipped, value) = traced("=CHOOSE(2,RAND(),7,RAND())");
    assert_eq!(value, CalcValue::number(7.0));
    assert_eq!(drawn, 0);
    assert!(!texts(&seen).contains(&"RAND()"));
    assert_eq!(skipped, ["RAND()", "RAND()"]);
}

/// dc-yf9sc L1: when the near-zero rule snaps a final subtraction, the root is still shown, with
/// the value the formula gives.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_root_of_a_near_zero_subtraction_is_shown() {
    for formula in ["=1-1", "=0.5-0.4-0.1"] {
        let (seen, _, _, value) = traced(formula);
        let root = seen.last().expect("a node");
        assert_eq!(root.text, &formula[1..], "{formula}");
        assert_eq!(root.value, value, "{formula}");
        assert_eq!(value, CalcValue::number(0.0), "{formula}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn let_bindings_are_named_and_lambda_bodies_traced() {
    let (seen, _, _, value) = traced("=LET(x,2,x*10)");
    assert_eq!(value, CalcValue::number(20.0));
    let bound: Vec<_> = seen.iter().filter(|s| s.binding.is_some()).collect();
    assert_eq!(bound.len(), 1);
    assert_eq!(bound[0].binding.as_deref(), Some("x"));
    assert_eq!(bound[0].value, CalcValue::number(2.0));
    assert!(texts(&seen).contains(&"x*10"));
    let (seen, _, _, value) = traced("=LAMBDA(a,a+1)(4)");
    assert_eq!(value, CalcValue::number(5.0));
    let body = seen.iter().find(|s| s.text == "a+1").expect("the body is traced");
    assert_eq!(body.value, CalcValue::number(5.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_origin_of_an_error_is_the_first_node_with_one() {
    let (seen, _, _, _) = traced("=1+(1/0)*2");
    let first = seen
        .iter()
        .find(|s| matches!(s.value.core_ref(), CoreRef::Error(_)))
        .expect("an error node");
    assert_eq!(first.text, "1/0");
}
