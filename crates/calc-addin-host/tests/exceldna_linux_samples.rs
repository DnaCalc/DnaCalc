//! dc-5rwgm: the Excel-DNA samples that use RTD or async, built for Linux (`migration/exceldna-linux/samples.py`), run in
//! the add-in set with a workbook session as in `exceldna_linux_rtd` (support/live.rs). The cases and what each sample is
//! expected to do here are `migration/exceldna-linux/samples.json`; the run writes `$EXCELDNA_LINUX_BUILD/samples/run.tsv`
//! and fails when any sample's outcome differs from what the cases file records (`works`, or `fails` with the reason).
//!
//! Needs the Excel-DNA Linux build and the samples built (and network for the HTTP samples), so it is `#[ignore]`d:
//! `cargo test -p calc-addin-host --test exceldna_linux_samples -- --ignored --nocapture`.
#![cfg(target_os = "linux")]

#[path = "support/live.rs"]
mod live;
use calc_value::{CalcValue, CoreRef};
use live::Live;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

fn cases() -> Vec<serde_json::Value> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migration/exceldna-linux/samples.json");
    serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(path).unwrap()).unwrap()["samples"]
        .as_array()
        .unwrap()
        .clone()
}
/// A cell's value as the sample's checks spell it.
fn shown(value: &Option<CalcValue>) -> String {
    match value.as_ref().map(|v| v.core_ref()) {
        None => "<none>".into(),
        Some(CoreRef::Number(n)) => format!("{n}"),
        Some(CoreRef::Text(t)) => String::from_utf16_lossy(t.utf16_code_units()),
        Some(CoreRef::Logical(b)) => (if b { "TRUE" } else { "FALSE" }).into(),
        Some(CoreRef::Error(e)) => e.excel_spelling().into(),
        Some(CoreRef::Empty) => String::new(),
        Some(CoreRef::Array(a)) => shown(&a.iter_row_major().next().cloned()),
        Some(other) => format!("{other:?}"),
    }
}
fn cell(address: &str) -> (u32, u32) {
    let letters: String = address
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let column = letters.chars().fold(0, |n, c| {
        n * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1)
    });
    (address[letters.len()..].parse().unwrap(), column)
}

/// The child: one sample's steps against one load of its add-in. Panics with the first unmet expectation.
#[test]
#[ignore = "run by `samples` in a child process"]
fn sample() {
    let (Ok(name), Ok(xll)) = (std::env::var("SAMPLE_CASE"), std::env::var("SAMPLE_XLL")) else {
        return;
    };
    let case = cases()
        .into_iter()
        .find(|c| c["sample"] == name.as_str())
        .expect("a case");
    let mut live = Live::load(Path::new(&xll));
    let mut names: Vec<String> = live
        .addins
        .registrations()
        .into_iter()
        .map(|r| r.name)
        .collect();
    names.sort();
    eprintln!("registered: {names:?}");
    for step in case["steps"].as_array().unwrap() {
        if let Some(command) = step["run"].as_str() {
            live.addins
                .run(command, &[])
                .unwrap_or_else(|why| panic!("{command}: {why}"));
            live.turn();
            continue;
        }
        let at = cell(step["cell"].as_str().unwrap());
        // A step without a formula watches a cell a command writes.
        let formula = step["formula"].as_str().unwrap_or("(watched)");
        if let Some(text) = step["formula"].as_str() {
            live.enter(at.0, at.1, text);
        }
        let first = shown(&live.value(at.0, at.1));
        if let Some(expected) = step["first"].as_str() {
            assert_eq!(first, expected, "{formula}: the value at entry");
        }
        let wait = Duration::from_millis(step["wait_ms"].as_u64().unwrap_or(10_000));
        let until = |live: &Live| -> bool {
            let now = shown(&live.value(at.0, at.1));
            step["until"].as_str().is_none_or(|t| now == t)
                && step["until_prefix"]
                    .as_str()
                    .is_none_or(|t| now.starts_with(t))
                && step["until_not"].as_str().is_none_or(|t| now != t)
        };
        let changes = step["changes"].as_u64().unwrap_or(0) as usize;
        let seen = std::cell::RefCell::new(vec![first.clone()]);
        live.until(formula, wait, at, |live| {
            let now = shown(&live.value(at.0, at.1));
            let mut seen = seen.borrow_mut();
            if seen.last() != Some(&now) {
                seen.push(now);
            }
            until(live) && seen.len() > changes
        });
        eprintln!("{formula}: {:?}", seen.borrow());
    }
    if case["disconnect"].as_bool().unwrap_or(false) {
        for step in case["steps"].as_array().unwrap() {
            if let (Some(address), Some(_)) = (step["cell"].as_str(), step["formula"].as_str()) {
                let at = cell(address);
                live.enter(at.0, at.1, "");
            }
        }
        live.until(
            "every topic disconnected",
            Duration::from_secs(10),
            (1, 1),
            |live| live.rtd.connected_topics() == 0,
        );
    }
    live.close();
}

/// Native-only: starts a child process per sample that dlopens its Excel-DNA Linux add-in and starts CoreCLR.
#[test]
#[ignore = "needs the Excel-DNA Linux build and samples (migration/exceldna-linux/samples.py)"]
fn samples() {
    let dir = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"))
        .join("samples");
    let built: BTreeMap<String, (String, String)> = std::fs::read_to_string(dir.join("build.tsv"))
        .expect("samples/build.tsv: run migration/exceldna-linux/samples.py")
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            Some((
                fields.next()?.to_owned(),
                (fields.next()?.to_owned(), fields.next()?.to_owned()),
            ))
        })
        .collect();
    let mut rows = Vec::new();
    let mut differences = Vec::new();
    for case in cases() {
        let name = case["sample"].as_str().unwrap().to_owned();
        let build = case["build"].as_str().unwrap_or(&name).to_owned();
        let (outcome, detail) = match built.get(&build) {
            None => ("fails".to_owned(), "not built".to_owned()),
            Some((result, detail)) if result != "built" => {
                ("fails".to_owned(), format!("build: {detail}"))
            }
            Some((_, xll)) => {
                let output = std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "sample",
                        "--ignored",
                        "--nocapture",
                        "--test-threads=1",
                    ])
                    .env("SAMPLE_CASE", &name)
                    .env("SAMPLE_XLL", xll)
                    .output()
                    .unwrap();
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
                if output.status.success() && text.contains("test result: ok. 1 passed") {
                    (
                        "works".to_owned(),
                        text.lines()
                            .filter(|l| l.starts_with('='))
                            .collect::<Vec<_>>()
                            .join(" | "),
                    )
                } else {
                    let why = text
                        .lines()
                        .skip_while(|l| !l.contains("panicked at"))
                        .nth(1)
                        .or_else(|| text.lines().rev().find(|l| !l.trim().is_empty()))
                        .unwrap_or("")
                        .to_owned();
                    ("fails".to_owned(), why)
                }
            }
        };
        let expected = case["expect"].as_str().unwrap_or("works");
        if outcome != expected {
            differences.push(format!("{name}: expected {expected}, {outcome}: {detail}"));
        }
        println!("{name}\t{outcome}\t{detail}");
        rows.push(format!(
            "{name}\t{outcome}\t{}\t{detail}",
            case["note"].as_str().unwrap_or("")
        ));
    }
    std::fs::write(dir.join("run.tsv"), rows.join("\n") + "\n").unwrap();
    assert!(
        differences.is_empty(),
        "outcomes differ from samples.json:\n{}",
        differences.join("\n")
    );
}
