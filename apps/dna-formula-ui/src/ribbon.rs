//! The Evaluation Ribbon's model (dc-eowoj): a trace laid out as parts with their values written
//! under them, arrays as small tables, and for an error result the line back to the part that
//! produced it. A pure function of the trace: the owner's evaluation (calc-fml's single pass, in
//! the order the evaluator ran) decides every value, order and skipped branch; nothing here
//! evaluates, and no coercion is shown, because Excel does not expose it.

use calc_skin::parts::Trace;

/// The largest array drawn as a table; a bigger one stays its literal (the trace already keeps a
/// literal only for small arrays).
const TABLE_ROWS: usize = 8;
const TABLE_COLS: usize = 8;

/// One part of the ribbon, in the order the evaluation ran it.
#[derive(Clone, Debug, PartialEq)]
pub struct RibbonPart {
    /// Index of the step in the trace (what Previous and Next walk).
    pub step: usize,
    pub text: String,
    pub kind: String,
    pub value: String,
    pub depth: usize,
    /// The evaluation never ran this part (the untaken branch).
    pub skipped: bool,
    /// An array value as rows of cell text, when it is small enough to draw as a table.
    pub table: Option<Vec<Vec<String>>>,
    /// The first part of the run to produce the error the formula ends in.
    pub origin: bool,
    /// A part on the line from the origin to the result (the origin included).
    pub on_flow: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ribbon {
    pub parts: Vec<RibbonPart>,
    /// For an error result: what the origin produced and where it flows, as one sentence.
    pub flow: Option<String>,
}

/// Rows of an array literal such as `{1,2;3,4}` or `{"a",TRUE;#N/A,2.5}`; None when the text is not
/// one, or is larger than the ribbon draws.
pub fn table_of(literal: &str) -> Option<Vec<Vec<String>>> {
    let inner = literal.strip_prefix('{')?.strip_suffix('}')?;
    let mut rows: Vec<Vec<String>> = vec![vec![]];
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => rows.last_mut()?.push(std::mem::take(&mut cell)),
            ';' if !quoted => {
                rows.last_mut()?.push(std::mem::take(&mut cell));
                rows.push(vec![]);
            }
            _ => cell.push(c),
        }
    }
    if quoted {
        return None;
    }
    rows.last_mut()?.push(cell);
    let width = rows[0].len();
    if rows.len() > TABLE_ROWS || width > TABLE_COLS || rows.iter().any(|row| row.len() != width) {
        return None;
    }
    Some(rows)
}

/// The ribbon of a trace.
pub fn ribbon(trace: &Trace) -> Ribbon {
    let steps = &trace.steps;
    // The result is the step that covers the whole formula: the outermost one, last in run order.
    let result = steps.iter().rposition(|step| step.depth == 0);
    let errored = |index: usize| steps[index].kind == "error" && !steps[index].skipped;
    let origin = result
        .filter(|&root| errored(root))
        .and_then(|_| (0..steps.len()).find(|&index| errored(index)));
    let contains = |outer: usize, inner: usize| {
        let (o, i) = (&steps[outer], &steps[inner]);
        o.start <= i.start && o.start + o.len >= i.start + i.len
    };
    let flow_of = |index: usize| origin.is_some_and(|from| index == from || (errored(index) && contains(index, from)));
    let parts: Vec<RibbonPart> = steps
        .iter()
        .enumerate()
        .map(|(index, step)| RibbonPart {
            step: index,
            text: step.text.clone(),
            kind: step.kind.clone(),
            value: step.value.clone(),
            depth: step.depth,
            skipped: step.skipped,
            table: (step.kind == "array").then(|| table_of(&step.value)).flatten(),
            origin: origin == Some(index),
            on_flow: flow_of(index),
        })
        .collect();
    let flow = origin.map(|from| {
        let route: Vec<&str> = parts.iter().filter(|p| p.on_flow && !p.origin).map(|p| p.text.as_str()).collect();
        if route.is_empty() {
            format!("{} is the result, and it is the part that produced it", steps[from].value)
        } else {
            format!(
                "{} came from {} and flows through {}",
                steps[from].value,
                steps[from].text,
                route.join(", then ")
            )
        }
    });
    Ribbon { parts, flow }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::parts::TraceStep;

    fn step(start: usize, len: usize, depth: usize, text: &str, kind: &str, value: &str, skipped: bool) -> TraceStep {
        TraceStep { start, len, depth, text: text.into(), kind: kind.into(), value: value.into(), skipped }
    }

    fn trace(steps: Vec<TraceStep>) -> Trace {
        Trace { steps, note: String::new() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_array_literal_becomes_a_table_and_quotes_and_errors_survive() {
        assert_eq!(
            table_of("{1,2;3,4}"),
            Some(vec![vec!["1".into(), "2".into()], vec!["3".into(), "4".into()]])
        );
        assert_eq!(
            table_of("{\"a,b\",TRUE;#N/A,\"say \"\"hi\"\"\"}"),
            Some(vec![
                vec!["a,b".into(), "TRUE".into()],
                vec!["#N/A".into(), "say \"hi\"".into()]
            ])
        );
        assert_eq!(table_of("{1,2;3}"), None, "ragged rows are not drawn as a table");
        assert_eq!(table_of("3 x 3 array"), None);
        assert_eq!(table_of(&format!("{{{}}}", vec!["1"; 9].join(","))), None, "too wide");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_error_result_points_back_to_the_first_part_that_made_it() {
        // =1+IF(TRUE,1/0,2*3): run order 1/0, IF(..), 1+IF(..); the 2*3 branch was skipped.
        let shown = ribbon(&trace(vec![
            step(8, 3, 2, "1/0", "error", "#DIV/0!", false),
            step(15, 3, 2, "2*3", "number", "not evaluated", true),
            step(3, 18, 1, "IF(TRUE,1/0,2*3)", "error", "#DIV/0!", false),
            step(1, 20, 0, "1+IF(TRUE,1/0,2*3)", "error", "#DIV/0!", false),
        ]));
        assert_eq!(shown.parts.iter().map(|p| p.origin).collect::<Vec<_>>(), [true, false, false, false]);
        assert_eq!(shown.parts.iter().map(|p| p.on_flow).collect::<Vec<_>>(), [true, false, true, true]);
        assert!(shown.parts[1].skipped);
        assert_eq!(
            shown.flow.as_deref(),
            Some("#DIV/0! came from 1/0 and flows through IF(TRUE,1/0,2*3), then 1+IF(TRUE,1/0,2*3)")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_result_that_is_not_an_error_has_no_flow_even_when_a_part_was_an_error() {
        // =IFERROR(1/0,7): the 1/0 step is an error, the result is 7.
        let shown = ribbon(&trace(vec![
            step(9, 3, 1, "1/0", "error", "#DIV/0!", false),
            step(1, 15, 0, "IFERROR(1/0,7)", "number", "7", false),
        ]));
        assert_eq!(shown.flow, None);
        assert!(shown.parts.iter().all(|p| !p.origin && !p.on_flow));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_error_that_is_the_whole_formula_is_its_own_origin() {
        let shown = ribbon(&trace(vec![step(1, 3, 0, "1/0", "error", "#DIV/0!", false)]));
        assert!(shown.parts[0].origin);
        assert_eq!(shown.flow.as_deref(), Some("#DIV/0! is the result, and it is the part that produced it"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_small_array_part_carries_its_table() {
        let shown = ribbon(&trace(vec![step(1, 9, 0, "{1,2;3,4}", "array", "{1,2;3,4}", false)]));
        assert_eq!(shown.parts[0].table.as_ref().map(Vec::len), Some(2));
    }
}
