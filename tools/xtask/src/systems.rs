//! `cargo xtask systems`: DNA Calc on every system, on GitHub's hosted machines (Govert, 2026-12-28;
//! docs/maintenance/EVERY_SYSTEM.md). `.github/workflows/every-system.yml` starts these commands and holds no test
//! logic of its own.
//!
//! - `tests --shard <i>/<n> --out <dir>` runs every test of its share of the packages and writes `tests.tsv` (one line a
//!   test with its state) and `failures.md`. A test that fails is run once more alone; when it then passes it is `flaky`.
//! - `compare <dir> --out <dir>` reads what every system left in a folder of its own below `<dir>` and says where the
//!   systems differ: tests by state, and every `values/<topic>.tsv` (`key<TAB>value`) value by value against Linux on Intel
//!   or AMD. It writes `summary.md` and `result.json`.
//!
//! Exit codes: 0 when all is well, 1 when a test failed or a value differs, 2 when the work could not be done.
use crate::cargo::{self, Workspace};
use crate::check::{self, Failure};
use crate::light;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub const USAGE: &str = "usage: cargo xtask systems tests --shard <i>/<n> --out <dir>\n       cargo xtask systems compare <dir> --out <dir>";
/// The system the others are compared with.
const REFERENCE: &str = "linux-x64";
/// More failures than this are a broken build or machine; running each alone would only cost time.
const ALONE: usize = 40;
/// Differences named in the summary, for each topic and system. All of them are in `differences.tsv`.
const NAMED: usize = 15;

/// This machine's name in every table: `windows-x64`, `mac-arm64` and so on.
pub fn system() -> String {
    let os = match std::env::consts::OS {
        "macos" => "mac",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}

pub fn run(args: &[String]) -> ExitCode {
    let done = match args.split_first() {
        Some((verb, rest)) if verb == "tests" => tests(rest),
        Some((verb, rest)) if verb == "compare" => compare(rest),
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(why) => {
            eprintln!("systems: {why}");
            ExitCode::from(2)
        }
    }
}

fn option(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == name)?;
    args.get(at + 1).cloned()
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// What the packages weigh: the size of their Rust sources, and the seconds of their slow tests.
fn weights(ws: &Workspace) -> BTreeMap<String, u64> {
    fn sources(dir: &Path) -> u64 {
        let Ok(entries) = fs::read_dir(dir) else { return 0 };
        entries
            .flatten()
            .map(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    if path.join("Cargo.toml").exists() { 0 } else { sources(&path) }
                } else if path.extension().is_some_and(|ending| ending == "rs") {
                    entry.metadata().map_or(0, |m| m.len())
                } else {
                    0
                }
            })
            .sum()
    }
    let mut weights: BTreeMap<_, _> =
        ws.members.iter().map(|member| (member.name.clone(), 5 + sources(&member.dir) / 20_000)).collect();
    for slow in light::slow_tests(&ws.root) {
        if let Some(weight) = weights.get_mut(&slow.package) {
            *weight += slow.seconds as u64;
        }
    }
    weights
}

/// Shares the packages out, the heaviest first, each to the share that has least.
fn share(weights: &BTreeMap<String, u64>, count: usize) -> Vec<BTreeSet<String>> {
    let mut order: Vec<_> = weights.iter().collect();
    order.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let mut shares = vec![(0, BTreeSet::new()); count];
    for (name, weight) in order {
        if let Some(least) = shares.iter_mut().min_by_key(|share| share.0) {
            least.0 += weight;
            least.1.insert(name.clone());
        }
    }
    shares.into_iter().map(|share| share.1).collect()
}

/// The part of a transcript that tells why `name` failed.
fn reason<'a>(text: &'a str, name: &str) -> &'a str {
    let head = format!("---- {name} stdout ----");
    let Some(at) = text.rfind(&head) else { return "" };
    let rest = &text[at + head.len()..];
    let end = rest.find("\n---- ").unwrap_or(rest.len()).min(rest.find("\nfailures:").unwrap_or(rest.len()));
    rest[..end].trim()
}

fn cut(text: &str, bytes: usize) -> &str {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// One line in a table of the summary.
fn id(test: &Failure) -> String {
    format!("{}\t{}\t{}", test.package, test.target, test.name)
}

fn tests(args: &[String]) -> Result<bool, String> {
    let out = PathBuf::from(option(args, "--out").ok_or(USAGE)?);
    let shard = option(args, "--shard").unwrap_or_else(|| "1/1".into());
    let (index, count) = shard
        .split_once('/')
        .and_then(|(i, n)| Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?)))
        .filter(|(i, n)| *i >= 1 && i <= n)
        .ok_or(USAGE)?;
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    let packages = share(&weights(&ws), count).swap_remove(index - 1);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let out = std::path::absolute(&out).map_err(|e| e.to_string())?;
    println!("SYSTEMS {} tests {shard}: {packages:?}", system());

    let log = out.join("tests.log");
    let mut test = Command::new(cargo::cargo_program());
    test.args(["test", "--locked", "--no-fail-fast", "--message-format=json-render-diagnostics"]);
    for package in &packages {
        test.args(["-p", package]);
    }
    test.args(["--", "--show-output"]);
    let (code, text) = check::run_logged(&ws.root, &mut test, &log)?;
    let mut states = check::states(&ws, &text);
    let mut report = String::new();

    let failed: Vec<Failure> =
        states.iter().filter(|(_, state)| *state == "FAILED").map(|(test, _)| test.clone()).collect();
    for failure in &failed {
        let mut why = reason(&text, &failure.name).to_owned();
        if failed.len() <= ALONE {
            let (code, again) = check::run_logged(&ws.root, &mut failure.command()?, &log)?;
            if code == Some(0) {
                states.insert(failure.clone(), "flaky".into());
            } else if !reason(&again, &failure.name).is_empty() {
                why = reason(&again, &failure.name).to_owned();
            }
        }
        report += &format!(
            "### {} {} `{}`: {}\n\n```text\n{}\n```\n\n",
            failure.package,
            failure.target,
            failure.name,
            states[failure],
            cut(&why, 3000)
        );
    }
    // A test program that crashed leaves its other tests without a result, and code that doesn't compile all of them.
    let mut broken: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("process didn't exit successfully") || line.contains("could not compile"))
        .collect();
    broken.dedup();
    if !broken.is_empty() {
        // A program with failed tests also exits unsuccessfully, always with 101.
        broken.retain(|line| !line.contains("(exit code: 101)") && !line.contains("(exit status: 101)"));
    }
    if states.is_empty() && code != Some(0) && broken.is_empty() {
        broken.push("no test ran");
    }
    for line in &broken {
        report += &format!("### Broken\n\n```text\n{line}\n```\n\n");
    }
    if broken.iter().any(|line| line.contains("could not compile")) {
        report += &format!("```text\n{}\n```\n", check::tail(&text, 120));
    }

    let table: String = states.iter().map(|(test, state)| format!("{}\t{state}\n", id(test))).collect();
    write(&out.join("tests.tsv"), &table)?;
    write(&out.join("failures.md"), &report)?;
    write(&out.join("system.json"), &json!({"system": system(), "broken": broken}).to_string())?;
    let count = |wanted: &str| states.values().filter(|state| *state == wanted).count();
    println!(
        "SYSTEMS {} tests {shard}: {} passed, {} failed, {} flaky, {} ignored, {} broken\n{report}",
        system(),
        count("ok"),
        count("FAILED"),
        count("flaky"),
        count("ignored"),
        broken.len()
    );
    Ok(count("FAILED") == 0 && broken.is_empty())
}

/// What one system left: its tests by name, its values by topic and key, and what broke.
#[derive(Debug, Default)]
struct Left {
    tests: BTreeMap<String, String>,
    values: BTreeMap<String, BTreeMap<String, String>>,
    broken: Vec<String>,
}

fn table(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text.lines().filter_map(|line| line.rsplit_once('\t')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect())
}

fn read(dir: &Path) -> Result<BTreeMap<String, Left>, String> {
    let mut systems = BTreeMap::<String, Left>::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let folder = entry.path();
        let Ok(about) = fs::read_to_string(folder.join("system.json")) else { continue };
        let about: Value = serde_json::from_str(&about).map_err(|e| format!("{}: {e}", folder.display()))?;
        let left = systems.entry(about["system"].as_str().unwrap_or("unknown").to_owned()).or_default();
        left.broken.extend(about["broken"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_owned));
        if folder.join("tests.tsv").exists() {
            left.tests.extend(table(&folder.join("tests.tsv"))?);
        }
        for topic in fs::read_dir(folder.join("values")).into_iter().flatten().flatten() {
            let path = topic.path();
            if path.extension().is_some_and(|ending| ending == "tsv") {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                left.values.entry(name).or_default().extend(table(&path)?);
            }
        }
    }
    Ok(systems)
}

/// The summary, every difference as a line, and the result.
fn judge(systems: &BTreeMap<String, Left>) -> (String, String, Value) {
    let mut text = String::from("## Tests\n\n| System | Passed | Failed | Now and then | Left out | Broken |\n|---|---|---|---|---|---|\n");
    let mut lines = String::new();
    let mut failed = 0;
    let mut broken = 0;
    for (name, left) in systems.iter().filter(|(_, left)| !left.tests.is_empty() || !left.broken.is_empty()) {
        let count = |wanted: &str| left.tests.values().filter(|state| *state == wanted).count();
        failed += count("FAILED");
        broken += left.broken.len();
        text += &format!(
            "| {name} | {} | {} | {} | {} | {} |\n",
            count("ok"),
            count("FAILED"),
            count("flaky"),
            count("ignored"),
            left.broken.len()
        );
    }
    let mut bad = BTreeMap::<&str, BTreeMap<&str, Vec<&str>>>::new();
    for (name, left) in systems {
        for (test, state) in &left.tests {
            if matches!(state.as_str(), "FAILED" | "flaky") {
                bad.entry(test).or_default().entry(state).or_default().push(name);
            }
        }
        for line in &left.broken {
            text += &format!("\n- {name}: `{line}`");
        }
    }
    if !bad.is_empty() {
        text += "\n\n| Test | Fails on | Fails now and then on |\n|---|---|---|\n";
        for (test, states) in &bad {
            let on = |state: &str| states.get(state).map_or_else(String::new, |on| on.join(", "));
            text += &format!("| {} | {} | {} |\n", test.replace('\t', " "), on("FAILED"), on("flaky"));
        }
    }

    let mut differ = 0;
    let topics: BTreeSet<&String> = systems.values().flat_map(|left| left.values.keys()).collect();
    let empty = BTreeMap::new();
    if !topics.is_empty() {
        text += &format!("\n## Values, compared with {REFERENCE}\n\n| What | System | Values | The same | Differ | Only on one |\n|---|---|---|---|---|---|\n");
    }
    let mut named = String::new();
    for topic in topics {
        let reference = systems.get(REFERENCE).and_then(|left| left.values.get(topic)).unwrap_or(&empty);
        for (name, left) in systems.iter().filter(|(name, _)| *name != REFERENCE) {
            // A system that was to answer and has nothing for this topic counts as missing all of it.
            if left.values.is_empty() {
                continue;
            }
            let values = left.values.get(topic).unwrap_or(&empty);
            let keys: BTreeSet<&String> = reference.keys().chain(values.keys()).collect();
            let (mut same, mut other, mut one) = (0, 0, 0);
            for key in &keys {
                let (theirs, ours) = (reference.get(*key), values.get(*key));
                if theirs == ours {
                    same += 1;
                    continue;
                }
                if theirs.is_some() && ours.is_some() { other += 1 } else { one += 1 }
                let shown = |value: Option<&String>| value.map_or("(none)", |v| v.as_str()).to_owned();
                let line = format!("{topic}\t{name}\t{key}\t{}\t{}", shown(theirs), shown(ours));
                if other + one <= NAMED {
                    named += &format!("{}\n", cut(&line, 400));
                }
                lines += &format!("{line}\n");
            }
            differ += other + one;
            text += &format!("| {topic} | {name} | {} | {same} | {other} | {one} |\n", keys.len());
        }
    }
    if !named.is_empty() {
        text += &format!("\nThe first differences of each (what, system, where, {REFERENCE}, this system); all are in `differences.tsv`:\n\n```text\n{named}```\n");
    }
    let result = json!({
        "systems": systems.keys().collect::<Vec<_>>(),
        "failed": failed,
        "broken": broken,
        "different_values": differ,
        "passed": failed == 0 && broken == 0 && differ == 0,
    });
    (text, lines, result)
}

fn compare(args: &[String]) -> Result<bool, String> {
    let dir = args.first().filter(|arg| !arg.starts_with('-')).ok_or(USAGE)?;
    let out = PathBuf::from(option(args, "--out").ok_or(USAGE)?);
    let systems = read(Path::new(dir))?;
    if systems.is_empty() {
        return Err(format!("{dir} holds no system's results"));
    }
    let (text, lines, result) = judge(&systems);
    write(&out.join("summary.md"), &text)?;
    write(&out.join("differences.tsv"), &lines)?;
    write(&out.join("result.json"), &format!("{result}\n"))?;
    println!("{text}\nSYSTEMS RESULT {result}");
    Ok(result["passed"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn every_package_is_in_exactly_one_share() {
        let weights = BTreeMap::from([("a".into(), 90), ("b".into(), 50), ("c".into(), 45), ("d".into(), 5)]);
        let shares = share(&weights, 2);
        assert_eq!(shares[0], BTreeSet::from(["a".to_owned(), "d".to_owned()]));
        assert_eq!(shares[1], BTreeSet::from(["b".to_owned(), "c".to_owned()]));
    }

    #[test]
    fn a_changed_and_a_missing_value_are_differences() {
        let left = |values: &[(&str, &str)]| Left {
            values: BTreeMap::from([("cells".to_owned(), map(values))]),
            ..Left::default()
        };
        let mut systems = BTreeMap::from([
            (REFERENCE.to_owned(), left(&[("A1", "1"), ("A2", "2"), ("A3", "3")])),
            ("mac-arm64".to_owned(), left(&[("A1", "1"), ("A2", "2.0")])),
        ]);
        let (_, lines, result) = judge(&systems);
        assert_eq!(lines, "cells\tmac-arm64\tA2\t2\t2.0\ncells\tmac-arm64\tA3\t3\t(none)\n");
        assert_eq!((&result["different_values"], &result["passed"]), (&json!(2), &json!(false)));
        systems.insert("mac-arm64".into(), left(&[("A1", "1"), ("A2", "2"), ("A3", "3")]));
        assert_eq!(judge(&systems).2["passed"], true);
    }

    #[test]
    fn a_test_that_fails_on_one_system_is_named_with_it() {
        let left = |state: &str| Left { tests: map(&[("calc-doc\tlib\tzip::opens", state)]), ..Left::default() };
        let systems = BTreeMap::from([(REFERENCE.to_owned(), left("ok")), ("windows-x64".to_owned(), left("FAILED"))]);
        let (text, _, result) = judge(&systems);
        assert!(text.contains("| calc-doc lib zip::opens | windows-x64 |  |"), "{text}");
        assert_eq!(result["failed"], 1);
    }

    #[test]
    fn the_reason_of_a_failure_ends_where_the_next_begins() {
        let text = "---- a::b stdout ----\nleft: 1\n\n---- c stdout ----\nother\n\nfailures:\n";
        assert_eq!(reason(text, "a::b"), "left: 1");
        assert_eq!(reason(text, "c"), "other");
    }
}
