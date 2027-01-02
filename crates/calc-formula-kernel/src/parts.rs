//! Parts of the formula evaluated on their own: F9 on a selected part, and the evaluation trace
//! (the port of DnaOneCalc's X-Ray, dc-wr9), for whichever engine the owner has.
//!
//! Both ask the owner's one evaluator ([`PartEvaluator`]) for the value of a part of the formula
//! text over the same inputs, form, environment and functions as the whole formula. A part inside
//! LET is evaluated with the bindings the LET declares before it (the evaluated text is
//! `LET(name1,value1,...,part)`); a part that uses a LAMBDA parameter has no value until the
//! LAMBDA is called, and says so. The trace does not instrument the evaluator: each step is an
//! evaluation of that part again, so a volatile part (RAND) can differ between steps, and a part
//! an IF skips is still evaluated for its step.
//!
//! DNA OneCalc evaluates through its session, DNA Calc through its worker's host (a request over
//! the workbook transport); the wire types are `calc_skin::parts`.

use crate::display;
use crate::result;
use calc_fml::{FormatProfile, RecordedNode};
use calc_fml::assist::{LocalBinding, argument_spans, binding_form, call_at, local_bindings_at};
use calc_fml::parse_formula;
use calc_fml::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, SyntaxTree, Token, TokenKind, lex};
use calc_func::BindingForm;
use calc_func::value::{CalcValue, parameter_names_equal};

pub use calc_fml::RecordedNodes;
pub use calc_skin::parts::{MAX_TRACE_STEPS, PartValue, Trace, TraceStep};

/// What the owner calculates for a part: the value of formula text (with its leading `=`) over the
/// owner's inputs, or why there is none, and the profile values are shown with.
pub trait PartEvaluator {
    fn calculate(&mut self, text: &str) -> Result<CalcValue, String>;
    fn profile(&self) -> Option<FormatProfile>;

    /// The formula evaluated once with each node recorded as the evaluator ran it, when the owner
    /// can (dc-wupc4); None when it cannot, and the trace falls back to evaluating each part
    /// again.
    fn trace_pass(&mut self, formula: &str) -> Option<Result<RecordedNodes, String>> {
        let _ = formula;
        None
    }

    /// True when the pass [`PartEvaluator::trace_pass`] gave belongs to the result the owner shows: it is
    /// that evaluation, or one that drew the same numbers and came to the same result.
    fn pass_is_shown(&self) -> bool {
        false
    }

    /// The result the owner shows for the whole formula, for a formula it cannot evaluate again.
    fn shown_result(&self) -> Option<CalcValue> {
        None
    }
}

fn utf16_slice(units: &[u16], start: usize, len: usize) -> Option<String> {
    String::from_utf16(units.get(start..start.checked_add(len)?)?).ok()
}

/// The names that `text` takes from outside itself: not those that a LET or LAMBDA within it declares.
fn names_from_outside(text: &str) -> Vec<String> {
    let text = format!("={text}");
    let units: Vec<u16> = text.encode_utf16().collect();
    let tree = parse_formula(&text);
    let own = |token: &Token| {
        let (start, name) = (token.span().start, token.text());
        // The place where it is declared: each second argument of LET, and the first ones of LAMBDA.
        let declares = call_at(&tree, start).is_some_and(|site| {
            let spans = argument_spans(&tree, site.call_span);
            let alone = spans.get(site.active_argument).and_then(|span| utf16_slice(&units, span.start, span.len));
            alone.is_some_and(|alone| alone.trim().trim_start_matches('[').trim_end_matches(']').trim() == name)
                && site.active_argument + 1 < spans.len()
                && match binding_form(&site.callee) {
                    Some(BindingForm::Let) => site.active_argument % 2 == 0,
                    Some(_) => true,
                    None => false,
                }
        });
        declares || local_bindings_at(&tree, &text, start).iter().any(|binding| parameter_names_equal(&binding.name, name))
    };
    let tokens = lex(&text);
    tokens
        .iter()
        .filter(|token| token.kind() == TokenKind::Identifier && !own(token))
        .map(|token| token.text().to_owned())
        .collect()
}

/// The text to evaluate for the part `text` that starts at `start` in `formula`: the part itself,
/// or the part inside the LET bindings in scope there. A part that uses a LAMBDA parameter, or a name of a
/// LET whose value does, is refused.
fn evaluable(formula: &str, tree: &SyntaxTree, start: usize, text: &str) -> Result<String, String> {
    // Each name with its value, or with the parameter that the value takes. The last one of a name is in scope.
    let mut scope: Vec<(String, Result<String, String>)> = Vec::new();
    let waits = |scope: &[(String, Result<String, String>)], text: &str| {
        names_from_outside(text).iter().find_map(|name| {
            let (_, value) = scope.iter().rev().find(|(own, _)| parameter_names_equal(own, name))?;
            value.as_ref().err().cloned()
        })
    };
    for LocalBinding { name, value } in local_bindings_at(tree, formula, start) {
        let value = match value {
            None => Err(name.clone()),
            Some(value) => waits(&scope, &value).map_or(Ok(value), Err),
        };
        scope.push((name, value));
    }
    if let Some(parameter) = waits(&scope, text) {
        return Err(format!("{parameter} is a LAMBDA parameter: it has a value only when the LAMBDA is called"));
    }
    let used = names_from_outside(text);
    if !used.iter().any(|name| scope.iter().any(|(own, _)| parameter_names_equal(own, name))) {
        return Ok(format!("={text}"));
    }
    let mut wrapped = String::from("=LET(");
    for (name, value) in &scope {
        if let Ok(value) = value {
            wrapped.push_str(&format!("{name},{value},"));
        }
    }
    wrapped.push_str(text);
    wrapped.push(')');
    Ok(wrapped)
}

/// The value of the part of `formula` at `start`..`start + len` (UTF-16 code units).
pub fn evaluate_part(
    evaluator: &mut dyn PartEvaluator,
    formula: &str,
    start: usize,
    len: usize,
) -> Result<PartValue, String> {
    let units: Vec<u16> = formula.encode_utf16().collect();
    let tree = parse_formula(formula);
    let part = utf16_slice(&units, start, len).ok_or("The selection is outside the formula")?;
    let mut text = part.trim();
    if start == 0 {
        text = text.strip_prefix('=').unwrap_or(text).trim();
    }
    if text.is_empty() {
        return Err("Select the part of the formula to evaluate".to_owned());
    }
    // The selection's own start, past any leading space.
    let lead = part.encode_utf16().count() - part.trim_start().encode_utf16().count();
    let to_evaluate = evaluable(formula, &tree, start + lead, text)?;
    let value = evaluator.calculate(&to_evaluate)?;
    Ok(PartValue {
        literal: display::formula_literal(&value)?,
        shown: display::value(&value),
    })
}

/// Whether a node is a part worth a step of its own. A number, text or error constant is its own
/// value, so it has no step unless it is the whole formula.
fn steps_for(kind: SyntaxKind) -> bool {
    !matches!(
        kind,
        SyntaxKind::FormulaRoot
            | SyntaxKind::ArgumentList
            | SyntaxKind::NumberLiteralExpr
            | SyntaxKind::StringLiteralExpr
            | SyntaxKind::ErrorLiteralExpr
            | SyntaxKind::OmittedArgExpr
            | SyntaxKind::MissingExpr
            | SyntaxKind::UnsupportedExpr
    )
}

/// The parts a node's value is built from, in order: for a call, its arguments, except the names
/// a LET or LAMBDA declares.
fn operands(node: &SyntaxNode) -> Vec<&SyntaxNode> {
    match node.kind() {
        // The text of a name, a qualified or a 3-D reference, and an array constant is one value.
        SyntaxKind::QualifiedReferenceExpr
        | SyntaxKind::SheetSpan3DReferenceExpr
        | SyntaxKind::ArrayLiteralExpr
        | SyntaxKind::IdentifierExpr
        | SyntaxKind::QuotedIdentifierExpr => Vec::new(),
        SyntaxKind::CallExpr => {
            let form = node.children().first().and_then(|child| match child {
                SyntaxChild::Token(callee) => calc_fml::assist::binding_form(callee.text()),
                SyntaxChild::Node(_) => None,
            });
            let declares = form.is_some();
            let is_let = form == Some(calc_func::BindingForm::Let);
            let Some(arguments) = node
                .child_nodes()
                .find(|child| child.kind() == SyntaxKind::ArgumentList)
            else {
                return Vec::new();
            };
            let total = 1 + arguments
                .children()
                .iter()
                .filter(
                    |child| matches!(child, SyntaxChild::Token(t) if t.kind() == TokenKind::Comma),
                )
                .count();
            let mut index = 0;
            let mut found = Vec::new();
            for child in arguments.children() {
                match child {
                    SyntaxChild::Token(token) if token.kind() == TokenKind::Comma => index += 1,
                    SyntaxChild::Node(argument) => {
                        let name_slot =
                            declares && index + 1 < total && (!is_let || index % 2 == 0);
                        if !name_slot {
                            found.push(argument);
                        }
                    }
                    SyntaxChild::Token(_) => {}
                }
            }
            found
        }
        // `A1:B2`, `Sheet2!A1:B2`: the operands are references, not parts with values.
        SyntaxKind::RangeExpr
            if node.child_nodes().all(|child| {
                matches!(
                    child.kind(),
                    SyntaxKind::IdentifierExpr
                        | SyntaxKind::QuotedIdentifierExpr
                        | SyntaxKind::QualifiedReferenceExpr
                )
            }) =>
        {
            Vec::new()
        }
        _ => node.child_nodes().collect(),
    }
}

/// The evaluation trace of `formula`: every part with its value, innermost first.
pub fn trace(evaluator: &mut dyn PartEvaluator, formula: &str) -> Trace {
    let tree = parse_formula(formula);
    let mut result = Trace {
        steps: Vec::new(),
        note: "Each part of the formula with its value, worked out on its own from the same cells. RAND, NOW \
               and other changing parts can differ from the result shown, and a part that IF or CHOOSE \
               would skip still gets its value."
            .to_owned(),
    };
    if !tree.diagnostics().is_empty() {
        result.note = "The formula has a syntax error; there is nothing to trace.".to_owned();
        return result;
    }
    let Some(root) = tree.expression() else {
        return result;
    };
    if let Some(pass) = evaluator.trace_pass(formula) {
        return match pass {
            Ok(nodes) => single_pass(evaluator, formula, root.kind(), nodes),
            Err(reason) => {
                result.note = reason;
                result
            }
        };
    }
    let units: Vec<u16> = formula.encode_utf16().collect();
    // Post-order with an explicit stack: a node's step follows its operands' steps.
    let mut order: Vec<(&SyntaxNode, usize)> = Vec::new();
    let mut stack: Vec<(&SyntaxNode, usize, bool)> = vec![(root, 0, false)];
    while let Some((node, depth, done)) = stack.pop() {
        if done {
            order.push((node, depth));
            continue;
        }
        stack.push((node, depth, true));
        for operand in operands(node).into_iter().rev() {
            stack.push((operand, depth + 1, false));
        }
    }
    let only_a_constant = root.kind() != SyntaxKind::GroupingExpr && !steps_for(root.kind());
    let mut total = 0usize;
    for (node, depth) in order {
        if !steps_for(node.kind()) && !(only_a_constant && depth == 0) {
            continue;
        }
        total += 1;
        if result.steps.len() >= MAX_TRACE_STEPS {
            continue;
        }
        let span = node.span();
        let Some(text) = utf16_slice(&units, span.start, span.len) else {
            continue;
        };
        let text = text.trim().to_owned();
        let step = match evaluable(formula, &tree, span.start, &text)
            .and_then(|to_evaluate| value_for_step(evaluator, &to_evaluate))
        {
            Ok((kind, value)) => (kind, value),
            Err(reason) => match evaluator.shown_result().filter(|_| depth == 0) {
                Some(value) => value_for_step_value(evaluator, &value),
                None => ("none".to_owned(), reason),
            },
        };
        result.steps.push(TraceStep {
            start: span.start,
            len: span.len,
            depth,
            text,
            kind: step.0,
            value: step.1,
            skipped: false,
        });
    }
    if total > result.steps.len() {
        result.note.push_str(&format!(
            " The formula has {total} parts; the first {} are listed.",
            result.steps.len()
        ));
    }
    result
}

/// The trace of one evaluation: each node as the evaluator ran it, in the order it ran it, then
/// the nodes it never ran.
fn single_pass(
    evaluator: &mut dyn PartEvaluator,
    formula: &str,
    root: SyntaxKind,
    recorded: RecordedNodes,
) -> Trace {
    let RecordedNodes { nodes, truncated } = recorded;
    let mut result = Trace {
        steps: Vec::new(),
        note: "Each part of the formula with the value it gave. A part the formula did not need, such as the \
               branch IF did not take, is not evaluated. ".to_owned()
            + if evaluator.pass_is_shown() {
                "Together they give the result shown."
            } else {
                "This is a fresh evaluation: RAND, NOW and other changing parts can differ from the result \
                 shown."
            },
    };
    let units: Vec<u16> = formula.encode_utf16().collect();
    let only_a_constant = root != SyntaxKind::GroupingExpr && !steps_for(root);
    // Depth comes from the distinct parts of the formula, not from every run of them.
    let distinct: Vec<(usize, usize)> = nodes
        .iter()
        .map(|n| (n.span.start, n.span.end()))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let root_start = nodes_root_start(&nodes);
    let (mut hidden_reduce, mut hidden_repeat) = (false, false);
    let wanted: Vec<&RecordedNode> = nodes
        .iter()
        .filter(|node| {
            steps_for(node.kind) || (only_a_constant && node.span.start == root_start)
        })
        .filter(|node| {
            // REDUCE's body runs once per element with the running accumulator: those values are
            // never listed. Any other LAMBDA body is listed for its first run only.
            if node.lambda.iter().any(|run| run.caller.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("REDUCE"))) {
                hidden_reduce = true;
                return false;
            }
            if node.lambda.iter().any(|run| run.iteration > 0) {
                hidden_repeat = true;
                return false;
            }
            true
        })
        .collect();
    for node in &wanted {
        if result.steps.len() >= MAX_TRACE_STEPS {
            result.note.push_str(&format!(
                " The formula has {} parts; the first {} are listed.",
                wanted.len(),
                result.steps.len()
            ));
            break;
        }
        let Some(text) = utf16_slice(&units, node.span.start, node.span.len) else {
            continue;
        };
        let depth = distinct
            .iter()
            .filter(|&&(start, end)| {
                start <= node.span.start
                    && end >= node.span.end()
                    && (start, end) != (node.span.start, node.span.end())
            })
            .count();
        let (kind, value) = match &node.value {
            Some(value) => value_for_step_value(evaluator, value),
            None => ("none".to_owned(), "not evaluated".to_owned()),
        };
        let value = match &node.binding {
            Some(name) => format!("{value}  (stored as {name})"),
            None => value,
        };
        result.steps.push(TraceStep {
            start: node.span.start,
            len: node.span.len,
            depth,
            text: text.trim().to_owned(),
            kind,
            value,
            skipped: node.value.is_none(),
        });
    }
    if hidden_reduce {
        result.note.push_str(" The parts inside REDUCE's LAMBDA are not listed.");
    }
    if hidden_repeat {
        result.note.push_str(" A LAMBDA that ran more than once is listed for its first run only.");
    }
    if truncated {
        result.note.push_str(&format!(
            " The formula ran more than {} parts; these are the first of them.",
            nodes.len()
        ));
    }
    result
}

fn nodes_root_start(nodes: &[RecordedNode]) -> usize {
    nodes.iter().map(|node| node.span.start).min().unwrap_or(0)
}

const MAX_STEP_LITERAL_CELLS: usize = 64;
const MAX_STEP_LITERAL_BYTES: usize = 1024;

fn value_for_step(
    evaluator: &mut dyn PartEvaluator,
    text: &str,
) -> Result<(String, String), String> {
    let value = evaluator.calculate(text)?;
    Ok(value_for_step_value(evaluator, &value))
}

fn value_for_step_value(evaluator: &mut dyn PartEvaluator, value: &CalcValue) -> (String, String) {
    let value = value.clone();
    let profile = evaluator.profile();
    let kind = match value.core() {
        calc_func::value::CoreValue::Error(_) => "error",
        _ => result::kind(&value),
    };
    let shown = match value.core() {
        calc_func::value::CoreValue::Array(array)
            if array.shape().rows.saturating_mul(array.shape().cols) <= MAX_STEP_LITERAL_CELLS =>
        {
            match display::formula_literal(&value) {
                Ok(literal) if literal.len() <= MAX_STEP_LITERAL_BYTES => literal,
                _ => result::shown(&value, profile.as_ref()),
            }
        }
        _ => result::shown(&value, profile.as_ref()),
    };
    (kind.to_owned(), shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::CalcArray;

    /// selected-name.md of the reviewer's findings: a name whose value takes a LAMBDA parameter waits for the call as well.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_part_is_evaluated_with_the_names_in_scope_there() {
        // Brackets mark the part.
        let read = |marked: &str| {
            let start = marked.find('[').unwrap();
            let len = marked.find(']').unwrap() - start - 1;
            let formula = marked.replace(['[', ']'], "");
            let at = formula[..start].encode_utf16().count();
            evaluable(&formula, &parse_formula(&formula), at, &formula[start..start + len])
                .map_err(|reason| reason.split(' ').next().unwrap().to_owned())
        };
        let waits = |name: &str| Err(name.to_owned());
        for (marked, expected) in [
            ("=LET(birds,29,LAMBDA(birds,LET(nests,birds,[nests]))(11))", waits("birds")),
            ("=LAMBDA(x,LET(a,x+1,b,a*2,c,7,[b+c]))(11)", waits("x")),
            ("=LAMBDA(x,LET(a,x+1,c,7,[c*2]))(11)", Ok("=LET(c,7,c*2)".to_owned())),
            // The name has its own value again.
            ("=LAMBDA(x,LET(a,x,LET(a,5,[a])))(11)", Ok("=LET(a,5,a)".to_owned())),
            // A parameter of the part's own, or of the name's own LAMBDA.
            ("=LAMBDA(x,LET(f,LAMBDA(x,x+1),[f(2)]))(11)", Ok("=LET(f,LAMBDA(x,x+1),f(2))".to_owned())),
            ("=LAMBDA(x,[LAMBDA(x,x+1)(2)]+x)(11)", Ok("=LAMBDA(x,x+1)(2)".to_owned())),
            ("=LAMBDA(x,[LET(x,3,x)]+x)(11)", Ok("=LET(x,3,x)".to_owned())),
            ("=LAMBDA(x,[LET(x,x,x)])(11)", waits("x")),
            // The same name in other capitals, as a person types it.
            ("=LET(été,11,[ÉTÉ])", Ok("=LET(été,11,ÉTÉ)".to_owned())),
            ("=LAMBDA(été,LET(nests,ÉTÉ,[nests]))(11)", waits("été")),
        ] {
            assert_eq!(read(marked), expected, "{marked}");
        }
    }

    struct StubEvaluator {
        array: CalcValue,
    }

    impl PartEvaluator for StubEvaluator {
        fn calculate(&mut self, text: &str) -> Result<CalcValue, String> {
            match text {
                "=scopeOrders" => Ok(self.array.clone()),
                _ => Ok(CalcValue::number(4_667_700.0)),
            }
        }

        fn profile(&self) -> Option<FormatProfile> {
            None
        }
    }

    /// A formula that calls a function its owner does not call again.
    struct NotAgain;

    impl PartEvaluator for NotAgain {
        fn calculate(&mut self, text: &str) -> Result<CalcValue, String> {
            if text.contains("Mine") { Err("not again".to_owned()) } else { Ok(CalcValue::number(2.0)) }
        }

        fn profile(&self) -> Option<FormatProfile> {
            None
        }

        fn shown_result(&self) -> Option<CalcValue> {
            Some(CalcValue::number(9.0))
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_formula_that_does_not_run_again_keeps_its_shown_result() {
        let steps = trace(&mut NotAgain, "=Mine(A1)+1").steps;
        let steps: Vec<_> = steps.iter().map(|s| (s.text.as_str(), s.value.as_str())).collect();
        assert_eq!(steps, [("A1", "2"), ("Mine(A1)", "not again"), ("Mine(A1)+1", "9")]);
    }

    struct Pass(Vec<RecordedNode>);

    impl PartEvaluator for Pass {
        fn calculate(&mut self, _: &str) -> Result<CalcValue, String> {
            Err("the single pass never evaluates a part again".to_owned())
        }

        fn profile(&self) -> Option<FormatProfile> {
            None
        }

        fn trace_pass(&mut self, _: &str) -> Option<Result<RecordedNodes, String>> {
            Some(Ok(RecordedNodes { nodes: std::mem::take(&mut self.0), truncated: false }))
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_single_pass_trace_lists_nodes_in_run_order_and_marks_skipped_ones() {
        use calc_fml::syntax::TextSpan;
        let node = |start, len, kind, value: Option<f64>| RecordedNode {
            span: TextSpan::new(start, len),
            kind,
            binding: None,
            value: value.map(CalcValue::number),
            lambda: Vec::new(),
        };
        let formula = "=IF(1,1,RAND())";
        let nodes = vec![
            node(1, 14, SyntaxKind::CallExpr, Some(1.0)),
            node(8, 6, SyntaxKind::CallExpr, None),
        ];
        let shown = trace(&mut Pass(nodes), formula);
        assert_eq!(shown.steps.len(), 2);
        assert_eq!(shown.steps[0].text, "IF(1,1,RAND())");
        assert_eq!(shown.steps[0].depth, 0);
        assert!(!shown.steps[0].skipped);
        assert_eq!(shown.steps[1].text, "RAND()");
        assert_eq!(shown.steps[1].depth, 1);
        assert!(shown.steps[1].skipped);
        assert_eq!(shown.steps[1].value, "not evaluated");
        assert!(!shown.note.contains("again"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trace_summarizes_large_arrays_and_keeps_small_literals() {
        let small = CalcValue::array(
            CalcArray::from_rows(vec![
                vec![CalcValue::number(1.0), CalcValue::number(2.0)],
                vec![CalcValue::number(3.0), CalcValue::number(4.0)],
            ])
            .unwrap(),
        );
        let mut small_eval = StubEvaluator { array: small };
        let small_trace = trace(&mut small_eval, "=SUM(scopeOrders)");
        let small_step = small_trace
            .steps
            .iter()
            .find(|step| step.text == "scopeOrders")
            .expect("small array step");
        assert_eq!(small_step.value, "{1,2;3,4}");

        let large = CalcValue::array(
            CalcArray::from_rows(vec![vec![CalcValue::number(1125.0); 6]; 4_147]).unwrap(),
        );
        let mut large_eval = StubEvaluator { array: large };
        let large_trace = trace(&mut large_eval, "=SUM(scopeOrders)");
        let large_step = large_trace
            .steps
            .iter()
            .find(|step| step.text == "scopeOrders")
            .expect("large array step");
        assert_eq!(large_step.value, "{4147x6 array}");
        assert!(large_step.value.len() < 1024);
    }
}
