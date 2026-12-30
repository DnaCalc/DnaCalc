//! What stays from one run to the next, in one folder: the findings, the cases Excel agreed on, what the arms
//! have been worth and when each function was visited. Excel's answers are kept only for the few cases that
//! settle a behaviour of our code; the rest can be asked again.

use super::case::Case;
use super::excel::Verdict;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use crate::cell_ask::set_case;
use crate::cell_context::FORMAT;
use serde_json::{Map, Value, json};
use smart_fuzz::{Arms, Finding};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

/// A case Excel agreed on and its answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Kept {
    pub case: Case,
    pub excel: Value,
    /// The name of the settings Excel had.
    pub settings: String,
}

/// A finding with all it takes to judge it again.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    #[serde(flatten)]
    pub finding: Finding,
    pub function: String,
    pub call: Case,
    pub cells: Map<String, Value>,
    pub formula: String,
    pub excel: Value,
    pub ours: Value,
    /// Excel's settings, as an answered set records them.
    pub settings: Value,
    /// Whether people type such numbers.
    pub ordinary: bool,
    pub found: String,
}

/// Raw counts from a visit. Unlike the weights in arms.tsv these never fade.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Way {
    /// All attempts, including failed sheets, cuts and confirmations.
    pub attempts: usize,
    /// The returned rows counted in Visit::asked.
    pub asked: usize,
    pub gained: usize,
    /// A shared sheet's time is divided equally among its rows.
    pub excel_seconds: f64,
}

/// One visit of a function.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Visit {
    pub function: String,
    pub at: String,
    /// The hash of the function's source file, to see that its code has changed.
    pub code: String,
    pub engine: String,
    pub looked: usize,
    pub asked: usize,
    /// The questions asked beside those to make differences simple.
    #[serde(default)]
    pub cuts: usize,
    pub agreed: usize,
    pub last_bits: usize,
    pub differed: usize,
    pub unread: usize,
    pub findings: usize,
    /// The behaviours of our code Excel has agreed on, and those seen.
    pub settled: usize,
    pub seen: usize,
    pub excel_seconds: f64,
    pub seconds: f64,
    pub note: String,
    /// The behaviours this visit settled first. None for a visit from before they were counted.
    #[serde(default)]
    pub gained: Option<usize>,
    /// What makes the function hard ([`super::traits`]).
    #[serde(default)]
    pub traits: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ways: BTreeMap<String, Way>,
}

impl Visit {
    pub fn way(&mut self, arm: &str) -> &mut Way {
        let name = arm.split('/').next().unwrap_or(arm);
        self.ways.entry(name.to_owned()).or_default()
    }
}

pub struct Store {
    pub folder: PathBuf,
}

fn failed(path: &std::path::Path, why: impl std::fmt::Display) -> String {
    format!("{}: {why}", path.display())
}

impl Store {
    pub fn open(folder: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(folder.join("kept")).map_err(|e| failed(&folder, e))?;
        Ok(Self { folder })
    }

    /// Keeps a second run out of the folder until the file is dropped, however this one ends.
    pub fn alone(&self) -> Result<std::fs::File, String> {
        let path = self.folder.join("lock");
        let lock = std::fs::File::create(&path).map_err(|e| failed(&path, e))?;
        lock.try_lock().map_err(|_| format!("another run works in {}", self.folder.display()))?;
        Ok(lock)
    }

    /// The lines of a file; one cut short by a stop is left out.
    fn lines<T: DeserializeOwned>(&self, name: &str) -> Vec<T> {
        let text = std::fs::read_to_string(self.folder.join(name)).unwrap_or_default();
        text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    fn append<T: Serialize>(&self, name: &str, items: &[T]) -> Result<(), String> {
        let path = self.folder.join(name);
        let mut text = String::new();
        for item in items {
            text += &(serde_json::to_string(item).map_err(|e| failed(&path, e))? + "\n");
        }
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&path);
        file.and_then(|mut file| file.write_all(text.as_bytes())).map_err(|e| failed(&path, e))
    }

    /// Writes a file whole, so that a stop leaves the old one or the new one.
    fn replace(&self, name: &str, text: &str) -> Result<(), String> {
        let path = self.folder.join(name);
        let part = path.with_extension("part");
        std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| failed(&path, e))
    }

    pub fn findings(&self) -> Vec<Record> {
        self.lines("findings.jsonl")
    }

    pub fn add_findings(&self, records: &[Record]) -> Result<(), String> {
        self.append("findings.jsonl", records)
    }

    /// The signatures of the findings already kept as tests.
    pub fn published(&self) -> Vec<String> {
        self.lines("published.jsonl")
    }

    pub fn publish(&self, signatures: &[String]) -> Result<(), String> {
        self.append("published.jsonl", signatures)
    }

    /// The cases of a sheet that kept Excel busy, one of which did it, for a later visit to find.
    pub fn suspects(&self, function: &str) -> Vec<Case> {
        self.lines(&format!("suspects/{function}.jsonl"))
    }

    pub fn suspect(&self, function: &str, cases: &[Case]) -> Result<(), String> {
        std::fs::create_dir_all(self.folder.join("suspects")).map_err(|e| failed(&self.folder, e))?;
        self.append(&format!("suspects/{function}.jsonl"), cases)
    }

    pub fn clear_suspects(&self, function: &str) {
        let _ = std::fs::remove_file(self.folder.join(format!("suspects/{function}.jsonl")));
    }

    /// The functions with a sheet to look into.
    pub fn suspected(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.folder.join("suspects")).into_iter().flatten().flatten();
        let mut out: Vec<String> = files.filter_map(|file| Some(file.file_name().to_str()?.strip_suffix(".jsonl")?.to_owned())).collect();
        out.sort();
        out
    }

    pub fn visits(&self) -> Vec<Visit> {
        self.lines("visits.jsonl")
    }

    pub fn add_visit(&self, visit: &Visit) -> Result<(), String> {
        self.append("visits.jsonl", std::slice::from_ref(visit))
    }

    pub fn kept(&self, function: &str) -> Vec<Kept> {
        self.lines(&format!("kept/{function}.jsonl"))
    }

    pub fn keep(&self, function: &str, kept: &[Kept]) -> Result<(), String> {
        let lines: Result<Vec<String>, _> = kept.iter().map(serde_json::to_string).collect();
        self.replace(&format!("kept/{function}.jsonl"), &(lines.map_err(|e| e.to_string())?.join("\n") + "\n"))
    }

    pub fn arms(&self) -> Arms {
        let mut arms = Arms::default();
        if let Ok(text) = std::fs::read_to_string(self.folder.join("arms.tsv"))
            && let Err(why) = arms.load(&text)
        {
            eprintln!("arms.tsv is left aside: {why}");
        }
        arms
    }

    pub fn save_arms(&self, arms: &Arms) -> Result<(), String> {
        self.replace("arms.tsv", &arms.to_text())
    }
}

/// The findings as an answered cell-context set, each on a sheet of its own: the questions alone and with
/// Excel's answers. All must have been answered under the same settings.
pub fn as_set(name: &str, records: &[&Record]) -> (Value, Value) {
    let (mut layouts, mut questions, mut answers) = (Map::new(), Vec::new(), Vec::new());
    for (i, record) in records.iter().enumerate() {
        let layout = format!("{name} {i:04}");
        layouts.insert(layout.clone(), json!({"sheets": [{"name": "D", "cells": record.cells}], "names": {}}));
        let mut case = set_case(&record.cells, &record.formula, &layout, &layout);
        questions.push(case.clone());
        case["answer"] = record.excel.clone();
        answers.push(case);
    }
    let set = |cases: Vec<Value>| json!({"format": FORMAT, "family": "functions", "layouts": layouts, "cases": cases});
    let mut answered = set(answers);
    answered["capture_provenance"] = records.first().map_or(Value::Null, |record| record.settings.clone());
    (set(questions), answered)
}

/// What kind of answer it is, for telling differences apart.
pub fn kind(answer: &Value) -> String {
    let value = answer["value"].as_str().unwrap_or("none");
    let one = match value.split_once(':') {
        Some(("error" | "fault", _)) => value.split(' ').next().unwrap_or(value).to_owned(),
        Some((kind, _)) => kind.to_owned(),
        None if value.starts_with("0x") => if value.trim_start_matches("0x").bytes().all(|b| b == b'0') { "zero" } else { "number" }.to_owned(),
        None => value.to_owned(),
    };
    if answer["spill"].is_array() { format!("{one} array") } else { one }
}

/// What a difference looks like before it is shrunk.
pub fn sort_of(excel: &Value, ours: &Value, verdict: Verdict) -> String {
    format!("{verdict:?} {} for {}", kind(ours), kind(excel))
}

/// The kinds of a case's arguments: `whole, fraction, range, blank`.
pub fn shape(case: &Case) -> String {
    let one = |arg: &Value| match arg {
        Value::Null => "blank",
        Value::Bool(_) => "logical",
        Value::Array(_) => "array",
        Value::Object(map) if map.contains_key("range") => "range",
        Value::Object(_) => "error",
        _ => match crate::fuzz::rng::parse_hex_bits(arg).map(f64::from_bits) {
            None => "text",
            Some(0.0) => "zero",
            Some(x) if x.abs() >= 1e15 => "huge",
            Some(x) if x.abs() < 1e-9 => "tiny",
            Some(x) if x < 0.0 => "negative",
            Some(x) if x.fract() == 0.0 => "whole",
            Some(_) => "fraction",
        },
    };
    case.args.iter().map(|arg| arg.get("via").and_then(Value::as_str).unwrap_or_else(|| one(arg))).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_run_at_a_time_works_in_a_folder() {
        let folder = std::env::temp_dir().join(format!("smart-fuzz-lock-{}", std::process::id()));
        let store = Store::open(folder.clone()).unwrap();
        let first = store.alone().unwrap();
        assert!(store.alone().is_err());
        drop(first);
        assert!(store.alone().is_ok());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
