//! A case: a workbook and the steps taken on it, in the form of `scenario.json` (the engine corpus's
//! README). A failing case is therefore a scenario as it stands, which `cargo xtask scenario` replays and the
//! Excel job answers, and every scenario of the corpus is a case to start from.

use crate::scenario::{At, SCENARIO_FORMAT, cell_name, parse_cell};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// One sheet as it is built, before the first step.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sheet {
    pub name: String,
    /// Constants and formulas, each as `cells` writes it.
    pub cells: BTreeMap<At, Value>,
    /// Legacy array formulas: the range and the formula.
    pub arrays: Vec<(String, String)>,
    /// Tables: the name and the range, its header row included.
    pub tables: Vec<(String, String)>,
}

/// A workbook and its steps, each step as `steps` writes it: the operation, then its arguments.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Case {
    pub sheets: Vec<Sheet>,
    pub names: Vec<(String, String)>,
    pub steps: Vec<Vec<Value>>,
}

fn pairs(value: Option<&Value>, first: &str, second: &str) -> Option<Vec<(String, String)>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    value
        .as_array()?
        .iter()
        .map(|entry| {
            let member = |name: &str, place: usize| {
                let text = entry.get(name).or_else(|| entry.get(place))?.as_str()?;
                Some(text.to_owned())
            };
            Some((member(first, 0)?, member(second, 1)?))
        })
        .collect()
}

impl Case {
    /// Reads a scenario. `None` for one that a fuzzed case cannot hold: add-ins, clock and random values,
    /// what-if tables, iteration.
    pub fn read(document: &Value) -> Option<Case> {
        let given = |name: &str| document.get(name).is_some_and(|value| !value.is_null());
        if given("xll") || given("change_only_sheets") {
            return None;
        }
        // Excel's COUNTBLANK depends on how far the sheet has been used (dc-xeaub), which no formula follows.
        if document.to_string().contains("COUNTBLANK") {
            return None;
        }
        let book = document.get("workbook")?;
        if book.get("iteration").is_some_and(|value| !value.is_null()) {
            return None;
        }
        let mut case = Case {
            names: pairs(book.get("names"), "name", "refers_to")?,
            ..Case::default()
        };
        for sheet in book.get("sheets")?.as_array()? {
            if sheet.get("data_tables").is_some() {
                return None;
            }
            let name = sheet.get("name")?.as_str()?.to_owned();
            let mut cells = BTreeMap::new();
            if let Some(held) = sheet.get("cells") {
                for (at, value) in held.as_object()? {
                    cells.insert(parse_cell(at)?, value.clone());
                }
            }
            // A fill is the formula in its first cell, copied over the range.
            for (range, formula) in pairs(sheet.get("fill"), "", "")? {
                let first = range.split(':').next()?;
                cells.insert(parse_cell(first)?, Value::String(formula));
                let (from, to) = (format!("{name}!{first}"), format!("{name}!{range}"));
                case.steps.push(vec![json!("copy"), json!(from), json!(to)]);
            }
            case.sheets.push(Sheet {
                name,
                cells,
                arrays: pairs(sheet.get("arrays"), "", "")?,
                tables: pairs(sheet.get("tables"), "name", "ref")?,
            });
        }
        for step in document.get("steps")?.as_array()? {
            case.steps.push(step.as_array()?.clone());
        }
        Some(case)
    }

    /// The case as a scenario.
    pub fn to_json(&self, name: &str, description: &str) -> Value {
        let sheets: Vec<Value> = self
            .sheets
            .iter()
            .map(|sheet| {
                let cells: Map<String, Value> = sheet
                    .cells
                    .iter()
                    .map(|(at, value)| (cell_name(*at), value.clone()))
                    .collect();
                let mut out = Map::new();
                out.insert("name".into(), json!(sheet.name));
                out.insert("cells".into(), Value::Object(cells));
                if !sheet.arrays.is_empty() {
                    let arrays: Vec<Value> =
                        sheet.arrays.iter().map(|(r, f)| json!([r, f])).collect();
                    out.insert("arrays".into(), Value::Array(arrays));
                }
                if !sheet.tables.is_empty() {
                    let tables: Vec<Value> = sheet
                        .tables
                        .iter()
                        .map(|(name, range)| json!({"name": name, "ref": range}))
                        .collect();
                    out.insert("tables".into(), Value::Array(tables));
                }
                Value::Object(out)
            })
            .collect();
        let names: Vec<Value> = self
            .names
            .iter()
            .map(|(name, refers)| json!({"name": name, "refers_to": refers}))
            .collect();
        let mut workbook = json!({"sheets": sheets});
        if !names.is_empty() {
            workbook["names"] = Value::Array(names);
        }
        json!({
            "format": SCENARIO_FORMAT,
            "case": name,
            "shape": ["fuzz"],
            "description": description,
            "workbook": workbook,
            "steps": self.steps,
        })
    }

    /// Every formula of the workbook and of the steps.
    pub fn formulas(&self) -> impl Iterator<Item = &str> {
        let held = self.sheets.iter().flat_map(|sheet| {
            sheet
                .cells
                .values()
                .filter_map(Value::as_str)
                .chain(sheet.arrays.iter().map(|(_, formula)| formula.as_str()))
        });
        let entered = self
            .steps
            .iter()
            .filter(|step| {
                matches!(
                    step[0].as_str(),
                    Some("formula" | "set" | "type" | "array" | "enter")
                )
            })
            .filter_map(|step| step.get(2)?.as_str());
        let named = self.names.iter().map(|(_, refers)| refers.as_str());
        held.chain(entered)
            .chain(named)
            .filter(|text| text.starts_with('='))
    }

    /// Whether a formula calls one of `functions`.
    pub fn calls(&self, functions: &[&str]) -> bool {
        self.formulas().any(|formula| {
            let formula = formula.to_ascii_uppercase();
            functions
                .iter()
                .any(|name| formula.contains(&format!("{name}(")))
        })
    }

    /// Whether a formula reads a span of sheets, such as `'S:Data'!A1`.
    pub fn spans_sheets(&self) -> bool {
        self.formulas().any(|formula| {
            formula.match_indices('!').any(|(at, _)| {
                let before = &formula[..at];
                let sheet = match before.strip_suffix('\'') {
                    Some(quoted) => &quoted[quoted.rfind('\'').map_or(0, |start| start + 1)..],
                    None => {
                        &before[before
                            .rfind(|c: char| "(,+-*/&=<> ".contains(c))
                            .map_or(0, |start| start + 1)..]
                    }
                };
                sheet.contains(':') && !sheet.contains('$')
            })
        })
    }

    pub fn cell_count(&self) -> usize {
        self.sheets.iter().map(|sheet| sheet.cells.len()).sum()
    }
}

/// A formula with its references as `R`, its numbers as `N` and its texts as `T`: what tells one kind of
/// formula from another. Function names stay.
pub(crate) fn shape(formula: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = formula.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c == '"' {
            at += 1;
            while at < chars.len() && chars[at] != '"' {
                at += 1;
            }
            at += 1;
            out.push('T');
        } else if c == '\'' {
            at += 1;
            while at < chars.len() && chars[at] != '\'' {
                at += 1;
            }
            at += 1;
        } else if c.is_ascii_digit()
            || c == '.' && chars.get(at + 1).is_some_and(char::is_ascii_digit)
        {
            while at < chars.len() && (chars[at].is_ascii_digit() || chars[at] == '.') {
                at += 1;
            }
            // A row range such as 1:5 is a reference like any other.
            out.push('N');
        } else if c.is_alphanumeric() || c == '_' || c == '$' || c == '!' {
            let start = at;
            while at < chars.len() && (chars[at].is_alphanumeric() || "_.$!".contains(chars[at])) {
                at += 1;
            }
            let word: String = chars[start..at].iter().collect();
            if chars.get(at) == Some(&'(') {
                out.push_str(&word);
            } else if word.eq_ignore_ascii_case("true") || word.eq_ignore_ascii_case("false") {
                out.push('B');
            } else {
                out.push('R');
            }
        } else {
            out.push(c);
            at += 1;
        }
    }
    out.replace("R:R", "R").replace("RR", "R")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_case_is_a_scenario_and_reads_back() {
        let mut sheet = Sheet {
            name: "In".into(),
            ..Sheet::default()
        };
        sheet.cells.insert((1, 1), json!(1.5));
        sheet.cells.insert((2, 1), json!("=A1*2"));
        sheet.arrays.push(("C1:C2".into(), "=A1:A2".into()));
        sheet.tables.push(("Sales".into(), "E1:F3".into()));
        let case = Case {
            sheets: vec![sheet],
            names: vec![("Rate".into(), "=In!$A$1".into())],
            steps: vec![vec![json!("set"), json!("In!A1"), json!(2)]],
        };
        assert_eq!(Case::read(&case.to_json("c", "d")), Some(case));
    }

    #[test]
    fn a_shape_keeps_what_a_formula_does() {
        assert_eq!(shape("=SUM('My S'!A1:$B$2)*2.5&\"x\""), "=SUM(R)*N&T");
        assert_eq!(shape("=IF(A1>1,Rate,T1!B2)"), "=IF(R>N,R,R)");
    }
}
