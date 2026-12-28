//! `cargo xtask excel-hangs`: the formulas that keep Excel busy without an end, or that end it (dc-gev3i.2).
//!
//! Such a formula has no answer to compare with, so it is kept apart from the recorded answers, in
//! `crates/calc-func/excel-hangs.json`: the formula and its cells, the pattern as far as it is known, close cases that
//! Excel does answer, and one reading for each time Excel was asked, with its version. DNA Calc does not copy the
//! behaviour: `ours` is the answer it gives at once, which a test holds it to.
//!
//! The list is public. A case that ends Excel stands in it by its pattern only, without formula, cells or our answer;
//! those are in a private file of the form `{"cases": [{"id", "formula", "cells"}]}`.
//!
//! `status` lists the cases and the versions each was asked on. `questions` writes those not yet asked on a version
//! as a cell-context set, which `tools/excel-session/cell-context-limited.ps1 -FreshExcel` asks one at a time in an
//! Excel of its own, and `record` adds a reading for each answer it wrote. `ours` writes DNA Calc's answers afresh.
//! `fuzz smart keep` writes what the function fuzzer finds to [`NEW`] in the run's folder, never to the list: a question
//! that got no answer may have ended Excel, which only the records of Windows tell.
use crate::cell_ask::set_case;
use crate::cell_context::FORMAT;
use crate::fuzz::smart::store::Record;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub const PATH: &str = "crates/calc-func/excel-hangs.json";
/// The fuzzer's finds that are not in the list, in the folder of its run.
pub const NEW: &str = "excel-hangs-new.json";
pub const USAGE: &str = "\
usage: cargo xtask excel-hangs status
       cargo xtask excel-hangs ours
       cargo xtask excel-hangs questions --not-on <Excel version> --out <set.json> [--withheld <private cases.json>]
       cargo xtask excel-hangs record --how <how it was asked> <answered set.json>";

const OUTCOMES: [&str; 5] = ["no-answer", "excel-ended", "slow", "quick-when-repeated", "not-a-hang"];

fn read(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, list: &Value) -> Result<(), String> {
    let mut text = Vec::new();
    let mut lines = serde_json::Serializer::with_formatter(&mut text, serde_json::ser::PrettyFormatter::with_indent(b" "));
    serde::Serialize::serialize(list, &mut lines).map_err(|e| e.to_string())?;
    text.push(b'\n');
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn cases(list: &Value) -> &[Value] {
    list["cases"].as_array().map_or(&[], Vec::as_slice)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// The Excel versions a case was asked on, oldest reading first.
fn versions(case: &Value) -> Vec<&str> {
    let mut seen = BTreeSet::new();
    case["readings"].as_array().into_iter().flatten().map(|reading| text(reading, "excel")).filter(|v| seen.insert(*v)).collect()
}

/// The cells of a case; none if its formula is withheld.
fn cells(case: &Value) -> Option<Map<String, Value>> {
    case["formula"].is_string().then(|| case["cells"].as_object().cloned().unwrap_or_default())
}

/// DNA Calc's answer to a case, or none if its formula is withheld.
fn ours(case: &Value) -> Option<Value> {
    let cells = cells(case)?;
    let answer = || crate::fuzz::smart::ours_alone(&cells, text(case, "formula"), &Value::Null);
    Some(crate::cell_context::on_a_deep_stack(answer)["value"].clone())
}

/// The cases without a reading on `version` (`16.0.20625` stands for all its updates), as a cell-context set, and the
/// ids of those whose formula is in neither the list nor `withheld`, the private file.
fn questions(list: &Value, withheld: &Value, version: &str) -> (Value, Vec<String>) {
    let (mut layouts, mut asked, mut left) = (Map::new(), Vec::new(), Vec::new());
    for case in cases(list).iter().filter(|case| !versions(case).iter().any(|asked| asked.starts_with(version))) {
        let id = text(case, "id");
        let case = cases(withheld).iter().find(|case| case["id"] == id).unwrap_or(case);
        match cells(case) {
            None => left.push(id.to_owned()),
            Some(cells) => {
                asked.push(set_case(&cells, text(case, "formula"), id, id));
                layouts.insert(id.to_owned(), json!({"sheets": [{"name": "D", "cells": cells}], "names": {}}));
            }
        }
    }
    (json!({"format": FORMAT, "family": "excel-hangs", "layouts": layouts, "cases": asked}), left)
}

/// The Excel an answered set comes from, and its machine as far as the set tells.
fn asked_of(set: &Value) -> Option<(String, Value)> {
    let provenance = &set["capture_provenance"];
    let at = &provenance["environment"];
    let version = match (provenance["excel_build"].as_str(), at["excel_version"].as_str(), at["excel_build"].as_str()) {
        (Some(whole), ..) => whole.to_owned(),
        (None, Some(version), Some(build)) => format!("{version}.{build}"),
        _ => return None,
    };
    Some((version, json!({"processor": at["cpu"], "system": at["os"]})))
}

/// What an answered case says happened, as a reading.
fn reading(answered: &Value, excel: &str, machine: &Value, how: &str, date: &str) -> Value {
    let answer = &answered["answer"];
    let mut out = json!({"date": date, "excel": excel, "how": how, "machine": machine});
    match answer["outcome"].as_str() {
        Some(outcome) => {
            out["outcome"] = outcome.into();
            if !answer["limit_seconds"].is_null() {
                out["limit_seconds"] = answer["limit_seconds"].clone();
            }
        }
        None => {
            out["outcome"] = "answered".into();
            out["value"] = answer["value"].clone();
            out["seconds"] = answered["excel_timing"]["calculate_seconds"].clone();
        }
    }
    out
}

fn record(list: &mut Value, set: &Value, how: &str, date: &str) -> Result<usize, String> {
    let (excel, machine) = asked_of(set).ok_or("the answered set does not say which Excel answered (capture_provenance)")?;
    let mut added = 0;
    for answered in cases(set) {
        let id = text(answered, "id");
        let known = list["cases"].as_array_mut().and_then(|all| all.iter_mut().find(|case| case["id"] == id));
        let case = known.ok_or_else(|| format!("no case {id} in {PATH}"))?;
        if case["formula"].is_string() && case["formula"] != answered["formula"] {
            return Err(format!("{id}: the formula asked is not the one in {PATH}"));
        }
        let readings = case["readings"].as_array_mut().ok_or_else(|| format!("{id}: no readings"))?;
        readings.push(reading(answered, &excel, &machine, how, date));
        added += 1;
    }
    Ok(added)
}

/// What the function fuzzer found that the list doesn't have, each as a case to be read by a person.
fn new(list: &Value, found: &[Record]) -> Vec<Value> {
    let mut out = Vec::new();
    for record in found {
        let outcome = match record.finding.property.as_str() {
            "Excel answers in time" => "no-answer",
            "Excel stays alive" => "excel-ended",
            _ => continue,
        };
        let id = format!("{}-{}", record.function.to_lowercase().replace('.', "-"), record.found.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase());
        // A case written up by hand names the finding it came from.
        if cases(list).iter().any(|case| case["id"] == id.as_str() || case["found"].as_array().is_some_and(|all| all.contains(&json!(id)))) {
            continue;
        }
        out.push(json!({
            "id": id, "functions": [record.function], "outcome": outcome, "status": "preliminary",
            "formula": record.formula, "cells": record.cells, "pattern": "", "answers_nearby": [], "avoid": "",
            "ours": record.ours["value"], "bead": "dc-gev3i.2",
            "readings": [{"date": record.found.get(..10), "excel": record.settings["excel_build"], "how": "service, alone", "outcome": outcome}],
        }));
    }
    out
}

/// Writes [`new`] to the run's folder, for `fuzz smart keep`.
pub fn keep(root: &Path, folder: &Path, found: &[Record]) -> Result<(), String> {
    let new = new(&read(&root.join(PATH))?, found);
    if !new.is_empty() {
        println!("{} formulas that hang or end Excel are not in {PATH}; they are in {NEW} in the run's folder only", new.len());
        println!("look in the records of Windows whether Excel ended: only a hang goes into the public list with its formula");
    }
    write(&folder.join(NEW), &json!({"cases": new}))
}

fn option(args: &[String], name: &str) -> Result<String, String> {
    let at = args.iter().position(|arg| arg == name).ok_or(USAGE)?;
    args.get(at + 1).cloned().ok_or_else(|| USAGE.to_owned())
}

pub fn run(args: &[String]) -> ExitCode {
    let root = crate::corpus::repository_root();
    let done = (|| {
        let path = root.join(PATH);
        let mut list = read(&path)?;
        match args.first().map(String::as_str) {
            Some("status") => {
                println!("case\tfunctions\toutcome\tstatus\tasked on");
                for case in cases(&list) {
                    let functions: Vec<&str> = case["functions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    println!("{}\t{}\t{}\t{}\t{}", text(case, "id"), functions.join(" "), text(case, "outcome"), text(case, "status"), versions(case).join(", "));
                }
                Ok(())
            }
            Some("ours") => {
                for case in list["cases"].as_array_mut().into_iter().flatten() {
                    let started = std::time::Instant::now();
                    if let Some(answer) = ours(case) {
                        println!("{}\t{answer}\t{:.1} s", text(case, "id"), started.elapsed().as_secs_f64());
                        case["ours"] = answer;
                    }
                }
                write(&path, &list)
            }
            Some("questions") => {
                let withheld = option(args, "--withheld").map_or(Ok(Value::Null), |file| read(Path::new(&file)))?;
                let (set, left) = questions(&list, &withheld, &option(args, "--not-on")?);
                for id in left {
                    println!("{id} is left out: its formula is withheld, give the private file with --withheld");
                }
                println!("{} questions", cases(&set).len());
                crate::cell_ask::write_set(&PathBuf::from(option(args, "--out")?), &set)
            }
            Some("record") => {
                let how = option(args, "--how")?;
                let file = args.last().filter(|_| args.len() == 4).ok_or(USAGE)?;
                let set = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                let set = serde_json::from_str(set.trim_start_matches('\u{feff}')).map_err(|e| format!("{file}: {e}"))?;
                let added = record(&mut list, &set, &how, &crate::accept::utc_now()[..10])?;
                println!("{added} readings added");
                write(&path, &list)
            }
            _ => Err(USAGE.to_owned()),
        }
    })();
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Value {
        read(&crate::corpus::repository_root().join(PATH)).unwrap()
    }

    #[test]
    fn every_case_says_what_happened_and_where() {
        let list = list();
        let mut ids = BTreeSet::new();
        for case in cases(&list) {
            let id = text(case, "id");
            assert!(ids.insert(id), "{id} twice");
            assert!(OUTCOMES.contains(&text(case, "outcome")), "{id}: outcome");
            assert!(["repeated", "preliminary"].contains(&text(case, "status")), "{id}: status");
            assert!(!text(case, "pattern").is_empty() && !text(case, "bead").is_empty(), "{id}");
            let readings = case["readings"].as_array().unwrap();
            let ended = case["outcome"] == "excel-ended" || readings.iter().any(|reading| reading["outcome"] == "excel-ended");
            if ended {
                assert!(["formula", "cells", "ours"].iter().all(|key| case[key].is_null()), "{id}: this file is public, so a case that ends Excel has its pattern only");
            } else {
                assert!(text(case, "formula").starts_with('='), "{id}");
            }
            assert!(!readings.is_empty(), "{id}: no reading");
            for reading in readings {
                assert!(["date", "excel", "how", "outcome"].iter().all(|key| !text(reading, key).is_empty()), "{id}: {reading}");
            }
        }
    }

    #[test]
    fn dna_calc_answers_at_once_what_stops_excel() {
        let list = list();
        for case in cases(&list) {
            let (id, started) = (text(case, "id"), std::time::Instant::now());
            let Some(answer) = ours(case) else { continue };
            assert_eq!(answer, case["ours"], "{id}");
            // A machine that imitates an Intel processor took 33 seconds for the slowest with these unoptimised tests.
            assert!(started.elapsed().as_secs() < 90, "{id}: {:?}", started.elapsed());
        }
    }

    #[test]
    fn an_answer_on_a_new_version_becomes_a_reading() {
        let mut list = json!({"cases": [
            {"id": "a", "formula": "=PERMUT(9,8)", "readings": [{"excel": "1"}]},
            {"id": "b", "readings": [{"excel": "1"}]}]});
        assert!(cases(&questions(&list, &Value::Null, "1").0).is_empty());
        let (mut set, left) = questions(&list, &Value::Null, "2");
        assert_eq!((cases(&set).len(), left), (1, vec!["b".to_owned()]));
        let withheld = json!({"cases": [{"id": "b", "formula": "=B1", "cells": {"B1": {"value": 1}}}]});
        assert_eq!(cases(&questions(&list, &withheld, "2").0)[1]["formula"], "=B1");
        set["cases"][0]["answer"] = json!({"outcome": "no-answer", "limit_seconds": 120});
        assert!(record(&mut list, &set, "alone", "2027-01-02").is_err());
        set["capture_provenance"] = json!({"environment": {"excel_version": "16.0", "excel_build": "20900", "cpu": "a", "os": "b"}});
        assert_eq!(record(&mut list, &set, "alone", "2027-01-02"), Ok(1));
        assert_eq!(list["cases"][0]["readings"][1], json!({"date": "2027-01-02", "excel": "16.0.20900", "how": "alone",
            "machine": {"processor": "a", "system": "b"}, "outcome": "no-answer", "limit_seconds": 120}));
        assert!(cases(&questions(&list, &Value::Null, "16.0.20900").0).is_empty());
    }
}
