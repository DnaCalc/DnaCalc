//! The call site of a mismatched cell (dc-dnbcq.1): the exact operands and the result of the one
//! catalogue call the formula returns, joined from the nodes CalcFml's evaluator showed
//! (`cargo xtask compare --call-sites`), so the Excel answer recorded for the cell can be paired
//! with operands as typed values for the witness reference tool.
//!
//! Only a *direct* call is proved: the formula's expression is one call of a catalogue function,
//! every argument node the formula's text has was shown with a value (or is an omitted argument),
//! and the call node's value is the value the cell published. Then the Excel value captured for
//! the cell is that call's answer on those operands: nothing is evaluated around the call. A
//! formula whose expression is anything else (an operator, a wrapper, a LET, an array literal) or a
//! nested call is not joined: the capture holds no Excel answer for the inner call, so the site is
//! reported with the reason it was left out.

use crate::compare_triage::{Call, value_json};
use calc_fml::syntax::{SyntaxKind, SyntaxNode};
use calc_host::value::{CalcValue, CoreValue};
use serde_json::{Value, json};

/// A node the evaluator showed for one evaluation: its text range in UTF-16 code units, its kind
/// and the value it produced.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeSeen {
    pub(crate) start: usize,
    pub(crate) len: usize,
    pub(crate) kind: SyntaxKind,
    pub(crate) value: CalcValue,
}

/// One operand of the call, as the formula writes it and as the evaluator held it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Operand {
    pub(crate) text: String,
    /// `None` for an argument left empty (`IF(A1,,2)`).
    pub(crate) value: Option<CalcValue>,
}

/// The proved call site of a mismatched cell: the function, the operands in order and the result
/// the evaluator returned (the published value).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CallSite {
    pub(crate) formula: String,
    pub(crate) function: String,
    pub(crate) operands: Vec<Operand>,
    pub(crate) result: CalcValue,
}

/// A witness argument as `reference.py` reads it: a number as `0x` and sixteen hex digits of its
/// bits, text as text, a logical as a logical, an array as rows of those. `None` for what the
/// reference tool has no encoding for (an error, a reference, a blank).
pub(crate) fn witness_argument(value: &CalcValue) -> Option<Value> {
    match value.core() {
        CoreValue::Number(number) => Some(json!(format!("0x{:016x}", number.to_bits()))),
        CoreValue::Text(text) => Some(json!(text.to_string_lossy())),
        CoreValue::Logical(logical) => Some(json!(logical)),
        CoreValue::Array(array) => {
            let shape = array.shape();
            let mut rows = Vec::new();
            for row in 0..shape.rows {
                let mut cells = Vec::new();
                for column in 0..shape.cols {
                    cells.push(witness_argument(array.get(row, column)?)?);
                }
                rows.push(Value::Array(cells));
            }
            Some(Value::Array(rows))
        }
        _ => None,
    }
}

impl CallSite {
    /// The site as `triage.json` writes it. `args` is the witness encoding when every operand has
    /// one; `expected` and `actual` are added by the difference that holds the site.
    pub(crate) fn json(&self) -> Value {
        let args: Option<Vec<Value>> = self
            .operands
            .iter()
            .map(|operand| operand.value.as_ref().and_then(witness_argument))
            .collect();
        json!({
            "proved": true,
            "formula": self.formula,
            "function": self.function,
            "operands": self.operands.iter().map(|operand| json!({
                "text": operand.text,
                "value": operand.value.as_ref().map(value_json),
            })).collect::<Vec<_>>(),
            "witness_args": args,
            "result": value_json(&self.result),
        })
    }
}

/// The name a call is written with, without a file-format prefix (`_xlfn.`, `_xlws.`).
fn written_name(call: &SyntaxNode) -> Option<String> {
    let token = call.tokens().into_iter().next()?;
    let text = token.text();
    // `_xlfn.FORECAST.ETS.STAT` is the file's spelling of `FORECAST.ETS.STAT`; `_xlfn._xlws.FILTER` carries two
    // prefixes and `_XLFN.` any case: the catalogue's one prefix rule, not a second copy.
    let name = calc_catalogue::file_unprefixed(text);
    Some(name.to_ascii_uppercase())
}

/// Joins the nodes of a mismatched cell's evaluation to its one direct call. `Err` names why the
/// site was left out.
pub(crate) fn join(
    formula: &str,
    nodes: &[NodeSeen],
    truncated: bool,
    calls: &[Call],
    published: &CalcValue,
) -> Result<CallSite, String> {
    if truncated {
        return Err("the node record was cut at its limit".into());
    }
    let tree = calc_fml::syntax::parse_formula(formula);
    if !tree.diagnostics().is_empty() {
        return Err("the formula text does not parse".into());
    }
    let Some(root) = tree.expression() else {
        return Err("the formula has no expression".into());
    };
    if root.kind() != SyntaxKind::CallExpr {
        return Err(format!(
            "the formula's expression is {:?}, not one call of a function: the capture holds no Excel answer for a call inside it",
            root.kind()
        ));
    }
    let name = written_name(root).ok_or("the call has no name")?;
    let called = calls.iter().rev().find(|call| !call.synthetic);
    if called.is_none_or(|call| !call.spelling.eq_ignore_ascii_case(&name)) {
        return Err(format!(
            "the last call the evaluator ran is not {name}: the call is user code or ran no catalogue entry"
        ));
    }
    let shown = |node: &SyntaxNode| {
        nodes
            .iter()
            .rev()
            .find(|seen| {
                seen.kind == node.kind()
                    && seen.start == node.span().start
                    && seen.len == node.span().len
            })
    };
    let result = shown(root).ok_or("the call node was not shown to the observer")?;
    if calc_verdict::compare(published, &result.value).is_some() {
        return Err("the call node's value is not the value the cell published".into());
    }
    let list = root
        .child_nodes()
        .find(|child| child.kind() == SyntaxKind::ArgumentList)
        .ok_or("the call has no argument list")?;
    let mut operands = Vec::new();
    for argument in list.child_nodes() {
        if argument.kind() == SyntaxKind::OmittedArgExpr {
            operands.push(Operand {
                text: String::new(),
                value: None,
            });
            continue;
        }
        let Some(seen) = shown(argument) else {
            return Err(format!(
                "the argument `{}` was not shown to the observer (not evaluated, or not traced)",
                argument.text()
            ));
        };
        operands.push(Operand {
            text: argument.text(),
            value: Some(seen.value.clone()),
        });
    }
    Ok(CallSite {
        formula: formula.to_owned(),
        function: name,
        operands,
        result: result.value.clone(),
    })
}

/// The first element (row-major) in which a spilled result differs from the array Excel's capture holds for the
/// anchor, as the 1-based `[row, column]` the witness rows' `result_index` uses, with the two elements. `None` when
/// either is not an array, the shapes differ (the spill's extent is then the difference, not one call element)
/// or every element agrees.
pub(crate) fn first_differing_member(ours: &CalcValue, excel: &CalcValue) -> Option<((usize, usize), CalcValue, CalcValue)> {
    let (ours, excel) = (ours.as_array()?, excel.as_array()?);
    if ours.shape() != excel.shape() {
        return None;
    }
    let (rows, columns) = (ours.shape().rows as usize, ours.shape().cols as usize);
    for row in 0..rows {
        for column in 0..columns {
            let (a, e) = (ours.get(row, column)?, excel.get(row, column)?);
            if calc_verdict::compare(e, a).is_some() {
                return Some(((row + 1, column + 1), e.clone(), a.clone()));
            }
        }
    }
    None
}

/// A result as `reference.py` reads an Excel or DNA answer: a number as `0x` and its bits, text as
/// `text:` and the text; `None` for the rest (arrays, errors, logicals), which the tool has no
/// comparison for.
fn witness_answer(value: &Value) -> Option<String> {
    if let Some(bits) = value["number"].as_str() {
        return Some(format!("0x{bits}"));
    }
    value["text"].as_str().map(|text| format!("text:{text}"))
}

/// The proved call sites of a triage's cells as witness trace rows, one JSON object per line (the
/// shape `cargo xtask witness judge --trace` writes and `cargo xtask witness reference` reads), and
/// the counts: sites proved, left out by reason, proved but with no witness encoding. `source` names
/// the workbook the sites are of; `date_1904` is its date system.
pub(crate) fn trace_rows(cells: &[Value], source: &str, date_1904: bool) -> (String, Value) {
    let mut rows = String::new();
    let (mut proved, mut written, mut unencodable) = (0u64, 0u64, 0u64);
    let mut omitted = std::collections::BTreeMap::<String, u64>::new();
    for cell in cells {
        let Some(site) = cell.get("difference").and_then(|d| d.get("call_site")) else {
            continue;
        };
        if site["proved"] != true {
            let reason = site["omitted"].as_str().unwrap_or("unknown").to_owned();
            *omitted.entry(reason).or_default() += 1;
            continue;
        }
        proved += 1;
        // A spilled anchor whose array differs in one element: that element is the call's answer to its operands.
        let member = site.get("spill_member");
        let (excel_value, ours_value) = match member {
            Some(member) => (&member["excel"], &member["result"]),
            None => (&site["excel"], &site["result"]),
        };
        let (Some(args), Some(excel), Some(ours)) =
            (site["witness_args"].as_array(), witness_answer(excel_value), witness_answer(ours_value))
        else {
            unencodable += 1;
            continue;
        };
        let function = site["function"].as_str().unwrap_or_default();
        let (sheet, row, column) = (&cell["sheet"], &cell["row"], &cell["column"]);
        let row = json!({
            "function": function,
            "id": format!("{source}!{}!R{row}C{column}", sheet.as_str().unwrap_or("")),
            "args": args,
            "result_index": member.map(|m| m["index"].clone()),
            "expected": excel,
            "actual": ours,
            "source": source,
            "reading": {
                "platform": "Windows",
                "invocation": { "date_system": if date_1904 { "1904" } else { "1900" } },
            },
        });
        rows.push_str(&row.to_string());
        rows.push('\n');
        written += 1;
    }
    (
        rows,
        json!({
            "proved": proved,
            "trace_rows": written,
            "proved_without_witness_encoding": unencodable,
            "omitted": omitted,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: f64) -> CalcValue {
        CalcValue::number(value)
    }

    fn call(name: &str) -> Call {
        Call {
            id: calc_func::FunctionId::from_raw(7),
            spelling: name.to_owned(),
            notation: "Call".to_owned(),
            synthetic: false,
        }
    }

    fn node(start: usize, len: usize, kind: SyntaxKind, value: CalcValue) -> NodeSeen {
        NodeSeen {
            start,
            len,
            kind,
            value,
        }
    }

    /// `POWER(A1,A2)`: the arguments are the nodes at 6..8 and 9..11, the call is 0..12.
    fn power() -> Vec<NodeSeen> {
        vec![
            node(6, 2, SyntaxKind::IdentifierExpr, number(2.0)),
            node(9, 2, SyntaxKind::IdentifierExpr, number(10.0)),
            node(0, 12, SyntaxKind::CallExpr, number(1024.0)),
        ]
    }

    /// A dotted catalogue name keeps its dots; only a file-format prefix is dropped (dc-5d0v1).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_dotted_name_and_a_prefixed_name_keep_their_catalogue_spelling() {
        for (formula, spelling) in [
            ("FORECAST.ETS.SEASONALITY(A1,A2)", "FORECAST.ETS.SEASONALITY"),
            ("_xlfn.FORECAST.ETS.STAT(A1,A2)", "FORECAST.ETS.STAT"),
            ("_xlfn.CONCAT(A1,A2)", "CONCAT"),
            ("_xlfn._xlws.FILTER(A1,A2)", "FILTER"),
            ("_XLFN.CONCAT(A1,A2)", "CONCAT"),
            ("_XLFN._XLWS.SORT(A1,A2)", "SORT"),
        ] {
            let nodes = vec![
                node(formula.find('(').unwrap() + 1, 2, SyntaxKind::IdentifierExpr, number(2.0)),
                node(formula.find(',').unwrap() + 1, 2, SyntaxKind::IdentifierExpr, number(3.0)),
                node(0, formula.len(), SyntaxKind::CallExpr, number(5.0)),
            ];
            let site = join(formula, &nodes, false, &[call(spelling)], &number(5.0))
                .unwrap_or_else(|why| panic!("{formula}: {why}"));
            assert_eq!(site.function, spelling);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_direct_call_joins_its_operands_and_result() {
        let site = join("POWER(A1,A2)", &power(), false, &[call("POWER")], &number(1024.0))
            .expect("a direct call");
        assert_eq!(site.function, "POWER");
        assert_eq!(site.operands.len(), 2);
        assert_eq!(site.operands[0].text, "A1");
        assert_eq!(site.operands[1].value, Some(number(10.0)));
        let json = site.json();
        assert_eq!(
            json["witness_args"],
            json!(["0x4000000000000000", "0x4024000000000000"])
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_wrapper_a_missing_operand_and_a_stale_result_are_left_out() {
        let calls = [call("POWER")];
        let wrapped = join("POWER(A1,A2)+1", &power(), false, &calls, &number(1025.0));
        assert!(wrapped.unwrap_err().contains("BinaryExpr"));
        let missing = join("POWER(A1,A2)", &power()[1..], false, &calls, &number(1024.0));
        assert!(missing.is_err());
        let skipped = join("POWER(A1,A2)", &power()[..2], false, &calls, &number(1024.0));
        assert!(skipped.unwrap_err().contains("call node"));
        let other = join("POWER(A1,A2)", &power(), false, &calls, &number(5.0));
        assert!(other.unwrap_err().contains("published"));
        let renamed = join("POWER(A1,A2)", &power(), false, &[call("SUM")], &number(1024.0));
        assert!(renamed.unwrap_err().contains("not POWER"));
        let cut = join("POWER(A1,A2)", &power(), true, &calls, &number(1024.0));
        assert!(cut.unwrap_err().contains("cut"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_omitted_argument_has_no_value_and_no_witness_encoding() {
        let site = join("IF(A1,,2)", &[
            node(3, 2, SyntaxKind::IdentifierExpr, number(1.0)),
            node(7, 1, SyntaxKind::NumberLiteralExpr, number(2.0)),
            node(0, 9, SyntaxKind::CallExpr, number(1.0)),
        ], false, &[call("IF")], &number(1.0))
        .expect("IF with an omitted argument");
        assert_eq!(site.operands[1].value, None);
        assert_eq!(site.json()["witness_args"], Value::Null);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn proved_numeric_sites_become_trace_rows_and_the_rest_is_counted() {
        let site = join("POWER(A1,A2)", &power(), false, &[call("POWER")], &number(1024.0))
            .unwrap();
        let mut proved = site.json();
        proved["excel"] = value_json(&number(1023.9999999999998));
        let cell = |site: Value| {
            json!({"sheet": "Sheet1", "row": 3, "column": 1, "difference": {"call_site": site}})
        };
        let cells = [
            cell(proved),
            cell(json!({"proved": false, "omitted": "wrapper"})),
            cell(json!({"proved": false, "omitted": "wrapper"})),
        ];
        let (rows, counts) = trace_rows(&cells, "book.xlsx", false);
        let lines: Vec<Value> = rows.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["function"], "POWER");
        assert_eq!(lines[0]["args"], json!(["0x4000000000000000", "0x4024000000000000"]));
        assert_eq!(lines[0]["actual"], "0x4090000000000000");
        assert_eq!(lines[0]["expected"], format!("0x{:016x}", 1023.9999999999998f64.to_bits()));
        assert_eq!(counts["proved"], 1);
        assert_eq!(counts["omitted"]["wrapper"], 2);
    }

    fn column(values: &[f64]) -> CalcValue {
        CalcValue::array(
            calc_host::value::CalcArray::from_rows(values.iter().map(|v| vec![number(*v)]).collect()).unwrap(),
        )
    }

    /// dc-aaml4: a spilled anchor whose array differs from Excel's in one element names that element (1-based, as
    /// the witness rows' `result_index`), and the trace row carries the element, not the array.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_spilled_anchor_names_its_differing_member_for_the_trace_row() {
        let ours = column(&[1.0, 2.0, 3.0]);
        let excel = column(&[1.0, 2.0, 3.0000000000000004]);
        let (index, e, a) = first_differing_member(&ours, &excel).expect("the third element differs");
        assert_eq!(index, (3, 1));
        assert_eq!((e, a), (number(3.0000000000000004), number(3.0)));
        assert!(first_differing_member(&ours, &ours).is_none());
        assert!(first_differing_member(&ours, &column(&[1.0, 2.0])).is_none(), "a different extent is no element");

        let site = join("POWER(A1,A2)", &power(), false, &[call("POWER")], &number(1024.0)).unwrap();
        let mut proved = site.json();
        proved["excel"] = value_json(&excel);
        proved["result"] = value_json(&ours);
        proved["spill_member"] =
            json!({"index": [index.0, index.1], "excel": value_json(&number(3.0000000000000004)), "result": value_json(&number(3.0))});
        let cells = [json!({"sheet": "Sheet1", "row": 1, "column": 1, "difference": {"call_site": proved}})];
        let (rows, counts) = trace_rows(&cells, "book.xlsx", false);
        let line: Value = serde_json::from_str(rows.lines().next().expect("one row")).unwrap();
        assert_eq!(line["result_index"], json!([3, 1]));
        assert_eq!(line["actual"], "0x4008000000000000");
        assert_eq!(counts["trace_rows"], 1);
        assert_eq!(counts["proved_without_witness_encoding"], 0);
    }
}
