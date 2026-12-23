//! How a case becomes smaller: steps, sheets, cells and definitions taken away, a formula replaced by a part
//! of itself, a value by a plain one, a step that enters something moved into the workbook.

use super::case::Case;
use crate::scenario::{At, parse_cell_ref};
use serde_json::{Value, json};
use smart_fuzz::Reduce;
use smart_fuzz::shrink::runs;

#[derive(Clone, Debug)]
pub(crate) enum Cut {
    Steps(usize, usize),
    Sheet(usize),
    Cells(usize, usize),
    Array(usize, usize),
    Table(usize, usize),
    Name(usize),
    /// The first steps, entries into cells that are there from the start, made part of the workbook.
    Settle(usize),
    /// A cell's or a step's entry replaced.
    Cell(usize, At, Value),
    Entry(usize, Value),
}

pub(crate) struct CaseCuts;

/// The pieces a formula can be replaced by: each argument of each call for the call, each side of an operator
/// for the whole, each call by 1. The largest pieces come last, the simplest first.
pub(crate) fn simpler_formulas(formula: &str) -> Vec<String> {
    let body = formula.strip_prefix('=').unwrap_or(formula);
    let bytes = body.as_bytes();
    let mut out = Vec::new();
    // The opening places, the places of commas at each depth, and the calls they make.
    let mut open: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut quoted: Option<u8> = None;
    for (at, byte) in bytes.iter().enumerate() {
        if let Some(quote) = quoted {
            if *byte == quote {
                quoted = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' => quoted = Some(*byte),
            b'(' => open.push((at, Vec::new())),
            b',' => {
                if let Some((_, commas)) = open.last_mut() {
                    commas.push(at);
                }
            }
            b')' => {
                let Some((first, commas)) = open.pop() else {
                    continue;
                };
                let name = bytes[..first]
                    .iter()
                    .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'.' || *b == b'_'))
                    .map_or(0, |before| before + 1);
                let with = |piece: &str| format!("={}{piece}{}", &body[..name], &body[at + 1..]);
                out.push(with("1"));
                let mut edges = vec![first];
                edges.extend(&commas);
                edges.push(at);
                for pair in edges.windows(2) {
                    let piece = &body[pair[0] + 1..pair[1]];
                    if !piece.is_empty() {
                        out.push(with(piece));
                    }
                    if piece.len() > 1 {
                        out.push(format!("={}1{}", &body[..=pair[0]], &body[pair[1]..]));
                    }
                }
                // One argument fewer, from the end.
                if let Some(comma) = commas.last() {
                    out.push(format!("={}{}", &body[..*comma], &body[at..]));
                }
            }
            b'+' | b'-' | b'*' | b'/' | b'&' | b'>' | b'<' | b'=' if open.is_empty() && at > 0 => {
                out.push(format!("={}", &body[..at]));
                out.push(format!("={}", &body[at + 1..]));
            }
            _ => {}
        }
    }
    out.sort_by_key(String::len);
    out.dedup();
    out.retain(|text| text.len() > 1 && text.len() < formula.len());
    out
}

fn simpler_values(value: &Value) -> Vec<Value> {
    match value {
        Value::String(text) if text.starts_with('=') => std::iter::once(json!(1))
            .chain(simpler_formulas(text).into_iter().map(Value::String))
            .collect(),
        Value::Null => Vec::new(),
        Value::String(_) => vec![json!(1), json!("a")],
        value if *value == json!(1) => Vec::new(),
        _ => vec![json!(1)],
    }
}

/// What the search makes smaller: the parts, then the length of their text, then how much of it is not `1`.
fn measure(case: &Case) -> (usize, usize, usize) {
    let mut parts = case.steps.len() * 2 + case.names.len() + case.sheets.len() * 4;
    let mut length = 0;
    let mut plain = 0;
    let mut text = |text: String| {
        length += text.len();
        plain += text.chars().filter(|c| *c != '1').count();
    };
    for sheet in &case.sheets {
        parts += sheet.cells.len() + sheet.arrays.len() + sheet.tables.len();
        sheet
            .cells
            .values()
            .for_each(|value| text(value.to_string()));
        sheet
            .arrays
            .iter()
            .for_each(|(range, formula)| text(format!("{range}{formula}")));
    }
    for step in &case.steps {
        text(Value::Array(step.clone()).to_string());
    }
    (parts, length, plain)
}

/// The sheet and cell a step enters something in, when the entry could have been there from the start.
fn entered(case: &Case, step: &[Value]) -> Option<(usize, At, Value)> {
    if !matches!(step.first()?.as_str()?, "set" | "formula") {
        return None;
    }
    let cell = parse_cell_ref(step.get(1)?.as_str()?).ok()?;
    let sheet = case
        .sheets
        .iter()
        .position(|sheet| sheet.name == cell.sheet)?;
    Some((sheet, cell.at, step.get(2)?.clone()))
}

impl Reduce for CaseCuts {
    type Case = Case;
    type Cut = Cut;

    fn cuts(&self, case: &Case) -> Vec<Cut> {
        let mut cuts: Vec<Cut> = runs(case.steps.len())
            .map(|(first, count)| Cut::Steps(first, count))
            .collect();
        if case.sheets.len() > 1 {
            cuts.extend((0..case.sheets.len()).rev().map(Cut::Sheet));
        }
        cuts.extend(runs(case.cell_count()).map(|(first, count)| Cut::Cells(first, count)));
        cuts.extend((0..case.names.len()).map(Cut::Name));
        for (index, sheet) in case.sheets.iter().enumerate() {
            cuts.extend((0..sheet.arrays.len()).map(|array| Cut::Array(index, array)));
            cuts.extend((0..sheet.tables.len()).map(|table| Cut::Table(index, table)));
        }
        let leading = case
            .steps
            .iter()
            .take_while(|step| entered(case, step).is_some())
            .count();
        cuts.extend((1..=leading).rev().map(Cut::Settle));
        for (index, sheet) in case.sheets.iter().enumerate() {
            for (at, value) in &sheet.cells {
                cuts.extend(
                    simpler_values(value)
                        .into_iter()
                        .map(|value| Cut::Cell(index, *at, value)),
                );
            }
        }
        for (index, step) in case.steps.iter().enumerate() {
            if matches!(step[0].as_str(), Some("set" | "formula" | "type")) && step.len() == 3 {
                cuts.extend(
                    simpler_values(&step[2])
                        .into_iter()
                        .map(|value| Cut::Entry(index, value)),
                );
            }
        }
        cuts
    }

    fn apply(&self, case: &Case, cut: &Cut) -> Option<Case> {
        let mut next = case.clone();
        match cut {
            Cut::Steps(first, count) => {
                next.steps.drain(*first..first + count);
            }
            Cut::Sheet(index) => {
                next.sheets.remove(*index);
            }
            Cut::Cells(first, count) => {
                let mut place = 0;
                for sheet in &mut next.sheets {
                    sheet.cells.retain(|_, _| {
                        place += 1;
                        !(*first..first + count).contains(&(place - 1))
                    });
                }
            }
            Cut::Array(sheet, index) => {
                next.sheets[*sheet].arrays.remove(*index);
            }
            Cut::Table(sheet, index) => {
                next.sheets[*sheet].tables.remove(*index);
            }
            Cut::Name(index) => {
                next.names.remove(*index);
            }
            Cut::Settle(count) => {
                for step in next.steps.drain(..count).collect::<Vec<_>>() {
                    let (sheet, at, value) = entered(case, &step)?;
                    if value.is_null() {
                        next.sheets[sheet].cells.remove(&at);
                    } else {
                        next.sheets[sheet].cells.insert(at, value);
                    }
                }
            }
            Cut::Cell(sheet, at, value) => {
                next.sheets[*sheet].cells.insert(*at, value.clone());
            }
            Cut::Entry(index, value) => {
                let formula = value.as_str().is_some_and(|text| text.starts_with('='));
                next.steps[*index][0] = json!(if formula { "formula" } else { "set" });
                next.steps[*index][2] = value.clone();
            }
        }
        (measure(&next) < measure(case)).then_some(next)
    }

    fn name(&self, case: &Case) -> u64 {
        smart_fuzz::hash64(case.to_json("", "").to_string().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_is_cut_to_its_parts() {
        let parts = simpler_formulas("=SUM(A1,B1*2)+C1");
        for part in [
            "=A1+C1",
            "=B1*2+C1",
            "=1+C1",
            "=SUM(A1)+C1",
            "=C1",
            "=SUM(A1,B1*2)",
        ] {
            assert!(parts.contains(&part.to_owned()), "{part} in {parts:?}");
        }
        assert!(simpler_formulas("=\"a,(b\"").is_empty());
    }

    /// A made-up fault: a sheet with a SUM somewhere and any `sort` step.
    #[test]
    fn a_case_shrinks_to_the_fault() {
        let document: Value = serde_json::from_str(include_str!(
            "../../../../crates/calc-host/tests/fixtures/engine/random-ops-1/scenario.json"
        ))
        .unwrap();
        let case = Case::read(&document).unwrap();
        let fails = |case: &Case| {
            case.steps.iter().any(|step| step[0] == "sort")
                && case.formulas().any(|f| f.contains("SUM("))
        };
        assert!(fails(&case));
        let small = smart_fuzz::shrink::minimize(CaseCuts, case, 5_000, fails);
        assert_eq!(
            (small.sheets.len(), small.cell_count(), small.steps.len()),
            (1, 1, 1)
        );
        assert_eq!(small.formulas().collect::<Vec<_>>(), ["=SUM(1)"]);
    }
}
