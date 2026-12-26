//! `cargo xtask cells versions <answered.json>...`: where Excel now answers otherwise than another version of Excel
//! did. Each answer of the given sets is held against every kept answer to the same formula over the same cells from
//! another build. Two answers are compared only under the same region and separators: an old session with a decimal
//! comma once looked like a change of seven functions (26 December 2026). A difference here is a candidate; what makes
//! it a change of version stands in docs/design/function-fuzzer.md.

use crate::cell_ask::{separator_in_force, shown};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) const USAGE: &str = "cargo xtask cells versions <answered.json>...    where Excel answers otherwise than another version did";

/// The settings an answer depends on beside the version, or `None` when the set does not record them.
fn settings(set: &Value) -> Option<(String, String, String)> {
    let at = &set["capture_provenance"]["calculation_settings"];
    let separator = |named: &str, listed: &str| {
        Some(separator_in_force(at[named].as_str()?, &at["international"][listed]).replace(['\u{a0}', '\u{202f}'], " "))
    };
    Some((
        at["user_culture"].as_str()?.to_owned(),
        separator("international_decimal_separator", "xlDecimalSeparator")?,
        separator("international_thousands_separator", "xlThousandsSeparator")?,
    ))
}

fn build(set: &Value) -> Option<&str> {
    set["capture_provenance"]["excel_build"].as_str().filter(|build| !build.is_empty())
}

/// Whether `formula` reads a cell, or may: a name outside quotes that is no function called, no logical and no error.
fn may_read_cells(formula: &str) -> bool {
    let (mut quoted, mut word) = (false, String::new());
    for c in formula.chars().chain([' ']) {
        if c == '"' {
            quoted = !quoted;
        }
        if quoted {
            continue;
        }
        if matches!(c, '!' | ':' | '\'') && !word.starts_with('#') {
            return true;
        }
        if c.is_alphanumeric() || matches!(c, '.' | '_' | '$' | '#' | '/') && (c != '/' || word.starts_with('#')) {
            word.push(c);
            continue;
        }
        let known = c == '('
            || word.is_empty()
            || word.starts_with(|first: char| first == '#' || first == '.' || first.is_ascii_digit())
            || matches!(word.as_str(), "TRUE" | "FALSE");
        if !known {
            return true;
        }
        word.clear();
    }
    false
}

/// What makes two questions the same: the formula, and its cells when it reads any.
fn question(case: &Value) -> Option<String> {
    let formula = case["formula"].as_str()?;
    Some(if may_read_cells(formula) { format!("{formula}\n{}", case["layout_sha"].as_str()?) } else { formula.to_owned() })
}

/// Whether `answer` is the formula's own: #SPILL! is what the cells beside it give.
fn measured(answer: &Value) -> bool {
    let none = |value: &str| value.starts_with("unread:") || value.starts_with("fault:") || value == "error:Spill";
    answer["spill"]["unread"].is_null() && answer["value"].as_str().is_some_and(|value| !none(value))
}

struct Kept {
    build: String,
    set: String,
    settings: Option<(String, String, String)>,
    answer: Value,
}

#[derive(Default)]
struct Seen {
    same: usize,
    changed: Vec<String>,
    other_settings: usize,
    alone: usize,
}

fn compare(new: &Value, kept: &BTreeMap<String, Vec<Kept>>) -> Result<Seen, String> {
    let now = build(new).ok_or("the set does not say which Excel answered it")?;
    let under = settings(new).ok_or("the set does not record the region and the separators")?;
    let mut seen = Seen::default();
    for case in new["cases"].as_array().into_iter().flatten().filter(|case| measured(&case["answer"])) {
        let before: Vec<&Kept> = question(case)
            .and_then(|question| kept.get(&question))
            .into_iter()
            .flatten()
            .filter(|kept| kept.build != now)
            .collect();
        let comparable: Vec<&&Kept> = before.iter().filter(|kept| kept.settings.as_ref() == Some(&under)).collect();
        if before.is_empty() {
            seen.alone += 1;
        } else if comparable.is_empty() {
            seen.other_settings += 1;
        } else if comparable.iter().all(|kept| kept.answer == case["answer"]) {
            seen.same += 1;
        } else {
            for kept in comparable.iter().filter(|kept| kept.answer != case["answer"]) {
                let formula = case["formula"].as_str().unwrap_or_default();
                seen.changed.push(format!(
                    "{formula} | {}: {} ({}) | {now}: {}",
                    kept.build, shown(&kept.answer), kept.set, shown(&case["answer"])
                ));
            }
        }
    }
    Ok(seen)
}

fn read(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args.iter().any(|arg| arg.starts_with("--")) {
        return Err("name the answered sets".to_owned());
    }
    let sets = args.iter().map(|path| read(Path::new(path))).collect::<Result<Vec<_>, _>>()?;
    let wanted: BTreeSet<String> = sets
        .iter()
        .flat_map(|set| set["cases"].as_array().into_iter().flatten().filter_map(question))
        .collect();
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let folder: PathBuf = crate::legacy::legacy_root(&crate::cargo::Workspace::load(&here)?.root)
        .path
        .join(crate::evidence::CHECKOUT)
        .join(crate::cell_context::ANSWERS);
    let mut kept: BTreeMap<String, Vec<Kept>> = BTreeMap::new();
    let entries = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for path in entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|x| x == "json")) {
        let set = read(&path)?;
        let Some(build) = build(&set) else { continue };
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        for case in set["cases"].as_array().into_iter().flatten().filter(|case| measured(&case["answer"])) {
            if let Some(question) = question(case).filter(|question| wanted.contains(question)) {
                kept.entry(question).or_default().push(Kept {
                    build: build.to_owned(),
                    set: name.clone(),
                    settings: settings(&set),
                    answer: case["answer"].clone(),
                });
            }
        }
    }
    for (path, set) in args.iter().zip(&sets) {
        let seen = compare(set, &kept).map_err(|why| format!("{path}: {why}"))?;
        for line in &seen.changed {
            println!("{line}");
        }
        println!(
            "{path}: {} answered as before, {} answers of another version differ, {} asked before only under other settings, {} not asked of another version",
            seen.same, seen.changed.len(), seen.other_settings, seen.alone
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(build: &str, decimal: &str, formula: &str, value: &str) -> Value {
        json!({"capture_provenance": {"excel_build": build, "calculation_settings": {"user_culture": "en-ZA",
            "international_decimal_separator": decimal, "international_thousands_separator": "\u{a0}"}},
            "cases": [{"formula": formula, "layout_sha": build, "answer": {"value": value, "spill": null}}]})
    }

    fn against(old: &Value, new: &Value) -> Seen {
        let case = &old["cases"][0];
        let one = Kept {
            build: build(old).unwrap().to_owned(),
            set: "old".to_owned(),
            settings: settings(old),
            answer: case["answer"].clone(),
        };
        compare(new, &BTreeMap::from([(question(case).unwrap(), vec![one])])).unwrap()
    }

    #[test]
    fn a_change_needs_the_same_question_under_the_same_settings_from_another_build() {
        let formula = "=FIELDVALUE(NA(),\"x\")";
        let old = set("16.0.20625.20232", ".", formula, "error:Field");
        let changed = against(&old, &set("16.0.20729.20116", ".", formula, "error:NA"));
        assert_eq!(changed.changed.len(), 1);
        assert_eq!(against(&old, &set("16.0.20729.20116", ".", formula, "error:Field")).same, 1);
        assert_eq!(against(&old, &set("16.0.20625.20232", ".", formula, "error:NA")).alone, 1);
        let comma = set("16.0.20625.20232", ",", "=LEFT(1.5,2)", "text:1,");
        let seen = against(&comma, &set("16.0.20729.20116", ".", "=LEFT(1.5,2)", "text:1."));
        assert_eq!((seen.changed.len(), seen.other_settings), (0, 1));
        // A formula that reads cells is the same question only over the same cells.
        let cells = set("16.0.20625.20232", ".", "=SUM(A1)", "error:NA");
        assert_eq!(against(&cells, &set("16.0.20729.20116", ".", "=SUM(A1)", "0x0")).alone, 1);
    }

    #[test]
    fn constants_and_functions_read_no_cells() {
        for formula in ["=SUM(1,2E+3,#N/A,TRUE)", "=LEFT(\"A1:B2\",2)", "=IF(1/2>.5,#DIV/0!,{1;-2})"] {
            assert!(!may_read_cells(formula), "{formula}");
        }
        for formula in ["=SUM(A1)", "=SUM($2:$2)", "=rate*2", "=ABS(D!B2)", "=LAMBDA(x,x)(1)"] {
            assert!(may_read_cells(formula), "{formula}");
        }
    }
}
