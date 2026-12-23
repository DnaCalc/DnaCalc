//! `cargo xtask sweep [--skip <step>]...`: the slow and structural validation, run on purpose at a
//! milestone or on a schedule, never required for a commit. It runs every step even when an
//! earlier one fails, then prints one summary line per step and one result line.
//!
//! The steps, by the name `--skip` takes:
//! - `architecture`: four checks (`arch::run_all`): dependencies, os-imports, wasm-refusal and
//!   views;
//! - `name-tables`: flag separate worksheet-function name tables in shipped Rust sources;
//! - `licence-ledger`: the licence ledger (`licence::check`): every path it lists is a tracked file
//!   (the ledger lists exceptions only; a file it does not list counts as own work);
//! - `ceiling`: the dependency ceiling on the host and wasm32: the resolved closures (normal and
//!   build edges) of dna-onecalc and dna-formula-ui, the formula UI both apps show, hold neither
//!   calc-engine nor calc-host (calc-doc is allowed: OneCalc's file is a constrained workbook read
//!   and written through the CalcDoc codec), and dna-calc does not depend directly on dna-onecalc
//!   (what the apps share lives in dna-formula-ui); on the host, dna-onecalc-desktop, the shipped
//!   OneCalc executable, holds neither calc-host nor calc-engine, and dna-calc-desktop holds no
//!   dna-onecalc;
//! - `reader-fuzz`: seeded structure-aware fuzzing (`workbook_cases::readers::run_sweep_step`) across the
//!   xlsx/xlsm, xlsb, xls (BIFF2-8) and `vbaProject.bin` readers, asserting zero panics, hangs,
//!   or empty refusals;
//! - `wasm`: `cargo xtask ci wasm`, the portable packages' tests in headless Chrome and Firefox,
//!   with one line per package of where its tests ran; a test neither run in the browsers nor
//!   marked `Native-only:` fails the wasm job, and so this step;
//! - `app-smoke`: both applications' full browser smoke suites, including all case groups;
//! - `acceptance`: xtask's acceptance suite (`cargo test -p xtask --features acceptance --test
//!   acceptance`, one case at a time), which builds copies of the workspace and lane clones and
//!   takes hours. `infra_m0_1__independent_lanes` refuses a tree with uncommitted files, so run
//!   the sweep on a clean tree.
//! - `release`: one workspace release test run, plus oracle corpus and full function-bank runs
//!   in debug and release; per-workbook and per-function counts must be identical. Reports stay
//!   under `target/sweep/release`; committed evidence is untouched.
//!
//! Logs go to `target/sweep/`. The exit code is 1 when a step failed, 2 for a usage error.

use crate::arch;
use crate::cargo::{self, Resolved, Workspace};
use crate::ci;
use crate::licence;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::Instant;

pub const USAGE: &str = "usage: cargo xtask sweep [--skip architecture|name-tables|licence-ledger|ceiling|reader-fuzz|wasm|app-smoke|acceptance|release]...";

const STEPS: [&str; 9] = [
    "architecture",
    "name-tables",
    "licence-ledger",
    "ceiling",
    "reader-fuzz",
    "wasm",
    "app-smoke",
    "acceptance",
    "release",
];

/// The packages DNA OneCalc's ceiling covers, and the packages none of them may reach.
const CEILING_PACKAGES: [&str; 2] = ["dna-onecalc", "dna-formula-ui"];
const ABOVE_CEILING: [&str; 2] = ["calc-engine", "calc-host"];
/// OneCalc's desktop executable (native-only, so checked on the host) and what it may not reach.
const DESKTOP_CEILING_PACKAGES: [&str; 1] = ["dna-onecalc-desktop"];
const ABOVE_DESKTOP_CEILING: [&str; 2] = ["calc-engine", "calc-host"];

/// The shipped targets the ceiling is resolved for, besides the host.
const WASM_TARGET: &str = "wasm32-unknown-unknown";

struct Step {
    name: &'static str,
    passed: bool,
    summary: String,
    seconds: u64,
}

/// The dependency ceiling's findings over the host's and wasm32's resolved graphs.
fn ceiling(ws: &Workspace) -> (bool, String) {
    let host = match cargo::rustc_version() {
        Ok((host, _)) => host,
        Err(e) => return (false, format!("not checked: {e}")),
    };
    let mut findings = Vec::new();
    for target in [host.as_str(), WASM_TARGET] {
        let resolved = match Resolved::load(ws, target) {
            Ok(resolved) => resolved,
            Err(e) => {
                findings.push(format!("[{target}] cannot resolve the graph: {e}"));
                continue;
            }
        };
        for package in CEILING_PACKAGES {
            let Some(member) = ws.member(package) else {
                findings.push(format!("{package} is not a workspace member"));
                continue;
            };
            let closure = resolved.reach(&member.id, |edge| edge.normal || edge.build, false);
            for above in ABOVE_CEILING {
                if closure.contains(above) {
                    findings.push(format!(
                        "[{target}] {package} has {above} in its dependency closure"
                    ));
                }
            }
        }
        if target == host.as_str() {
            for package in DESKTOP_CEILING_PACKAGES {
                let Some(member) = ws.member(package) else {
                    findings.push(format!("{package} is not a workspace member"));
                    continue;
                };
                let closure = resolved.reach(&member.id, |edge| edge.normal || edge.build, false);
                for above in ABOVE_DESKTOP_CEILING {
                    if closure.contains(above) {
                        findings.push(format!(
                            "[{target}] {package} has {above} in its dependency closure"
                        ));
                    }
                }
            }
            if let Some(desktop) = ws.member("dna-calc-desktop") {
                let closure = resolved.reach(&desktop.id, |edge| edge.normal || edge.build, false);
                if closure.contains("dna-onecalc") {
                    findings.push(format!(
                        "[{target}] dna-calc-desktop has dna-onecalc in its dependency closure; DNA Calc's executable does not carry the OneCalc application"
                    ));
                }
            }
        }
        if let Some(calc) = ws.member("dna-calc-preview") {
            let direct = resolved.reach(&calc.id, |edge| edge.normal || edge.build, true);
            if direct.contains("dna-onecalc") {
                findings.push(format!(
                    "[{target}] dna-calc-preview depends directly on dna-onecalc; what the apps share belongs in dna-formula-ui"
                ));
            }
        }
    }
    if findings.is_empty() {
        (
            true,
            format!(
                "{CEILING_PACKAGES:?} reach none of {ABOVE_CEILING:?}, {DESKTOP_CEILING_PACKAGES:?} reach none of {ABOVE_DESKTOP_CEILING:?} and dna-calc-desktop none of dna-onecalc, and dna-calc does not depend on dna-onecalc, on {host} and {WASM_TARGET}"
            ),
        )
    } else {
        (false, findings.join("; "))
    }
}

/// One line per portable package from the wasm job's record: where its tests ran.
fn print_browser_coverage(ws: &Workspace) {
    let path = ws
        .root
        .join("target")
        .join("ci")
        .join("wasm")
        .join(ci::MANIFEST_FILE);
    let record: Option<Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let Some(record) = record else {
        println!(
            "SWEEP wasm coverage: no readable record at {}",
            ws.rel(&path)
        );
        return;
    };
    for package in record["packages"].as_array().into_iter().flatten() {
        println!(
            "SWEEP wasm {}: {}",
            package["package"].as_str().unwrap_or("?"),
            package["coverage"]["summary"]
                .as_str()
                .unwrap_or("the record holds no coverage")
        );
    }
}

/// xtask's acceptance suite, one case at a time, logged to `log`.
fn acceptance(ws: &Workspace, log: &Path) -> (bool, String) {
    let mut command = Command::new(cargo::cargo_program());
    command
        .args([
            "test",
            "--locked",
            "-p",
            "xtask",
            "--features",
            "acceptance",
            "--test",
            "acceptance",
        ])
        .args(["--", "--test-threads=1", "--show-output"])
        .current_dir(&ws.root);
    let out = match cargo::output(&mut command) {
        Ok(out) => out,
        Err(e) => return (false, e),
    };
    let text = format!("{}{}", cargo::text(&out.stdout), cargo::text(&out.stderr));
    if let Err(e) = fs::write(log, &text) {
        return (false, format!("cannot write {}: {e}", log.display()));
    }
    let failing: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("test ") && line.ends_with("... FAILED"))
        .collect();
    let report = xtask::test_output::summarize(&text);
    let passed = out.status.success() && failing.is_empty() && report.counts.failed == 0;
    (
        passed,
        format!(
            "{} passed, {} failed, {} ignored, {} not run in {} harnesses; failing {failing:?}; log {}",
            report.counts.passed,
            report.counts.failed,
            report.counts.ignored,
            report.not_run,
            report.harnesses,
            ws.rel(log)
        ),
    )
}

/// Counts and workbook identities, without timings or executable provenance. Compare each
/// workbook as well as the totals so opposite changes cannot cancel each other out.
pub(crate) fn corpus_counts(report: &Value) -> Result<Value, String> {
    let mut totals = report
        .get("totals")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or("corpus report has no totals")?;
    if totals["workbooks"].as_u64().unwrap_or(0) == 0
        || totals["counts"]["formula_cells"].as_u64().unwrap_or(0) == 0
    {
        return Err("corpus report contains no counted workbooks/formulas".into());
    }
    totals.as_object_mut().unwrap().remove("wall_time_s");
    let workbooks = report["workbooks"]
        .as_array()
        .ok_or("corpus report has no workbooks")?;
    let rows: Vec<Value> = workbooks
        .iter()
        .map(|w| {
            json!({
                "name": w["name"], "sha256": w["sha256"], "status": w["status"],
                "inventory_formula_cells": w["inventory_formula_cells"], "counts": w["counts"],
            })
        })
        .collect();
    Ok(json!({"totals": totals, "workbooks": rows}))
}

fn read_report(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn run_release_command(
    ws: &Workspace,
    command: &mut Command,
    log: &Path,
) -> Result<String, String> {
    command.current_dir(&ws.root);
    let out = cargo::output(command)?;
    let text = format!("{}{}", cargo::text(&out.stdout), cargo::text(&out.stderr));
    fs::write(log, &text).map_err(|e| format!("cannot write {}: {e}", log.display()))?;
    if !out.status.success() {
        return Err(format!(
            "{:?} exited with {}; log {}\n{}",
            cargo::argv(command),
            out.status,
            ws.rel(log),
            text.lines()
                .rev()
                .take(20)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    Ok(text)
}

/// The periodic release test run and the same corpus and full function bank in both profiles.
/// Bank reports are read-only; none of the committed witness records are refreshed here.
fn release_checks(ws: &Workspace, dir: &Path) -> Result<String, String> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut problems = Vec::new();
    let mut test = Command::new(cargo::cargo_program());
    test.args([
        "test",
        "--workspace",
        "--release",
        "--locked",
        "--no-fail-fast",
        "--",
        "--show-output",
    ]);
    let test_counts = match run_release_command(ws, &mut test, &dir.join("tests.log")) {
        Ok(text) => {
            let report = xtask::test_output::summarize(&text);
            println!(
                "SWEEP release tests: {} passed, {} failed, {} ignored, {} not run in {} harnesses",
                report.counts.passed,
                report.counts.failed,
                report.counts.ignored,
                report.not_run,
                report.harnesses
            );
            if report.counts.failed != 0 || report.counts.passed == 0 {
                problems.push("release tests did not pass a nonempty test inventory".to_owned());
            }
            json!({"passed": report.counts.passed, "failed": report.counts.failed,
                "ignored": report.counts.ignored, "not_run": report.not_run, "harnesses": report.harnesses})
        }
        Err(e) => {
            problems.push(e);
            Value::Null
        }
    };
    let mut reports = serde_json::Map::new();
    for (mode, profile) in [("debug", "dev"), ("release", "release")] {
        let program = xtask::harness::profile_executable(ws, profile)?;
        let _copy = xtask::harness::CopyCleanup(program.clone());
        let mode_dir = dir.join(mode);
        fs::create_dir_all(&mode_dir).map_err(|e| e.to_string())?;
        let mut corpus = Command::new(&program);
        corpus
            .args(["corpus", "--oracle", "--no-capture", "--out"])
            .arg(mode_dir.join("corpus"))
            .arg("--cache")
            .arg(dir.join("capture-cache"));
        match run_release_command(ws, &mut corpus, &mode_dir.join("corpus.log"))
            .and_then(|_| read_report(&mode_dir.join("corpus/summary.json")))
            .and_then(|v| corpus_counts(&v))
        {
            Ok(counts) => {
                println!("SWEEP {mode} corpus: {}", counts["totals"]);
                reports.insert(format!("{mode}_corpus"), counts);
            }
            Err(e) => problems.push(format!("{mode} corpus: {e}")),
        }
        let mut bank = Command::new(&program);
        bank.args(["witness", "judge", "--bank", "full", "--report"])
            .arg(mode_dir.join("bank.json"));
        match run_release_command(ws, &mut bank, &mode_dir.join("bank.log"))
            .and_then(|_| read_report(&mode_dir.join("bank.json")))
        {
            Ok(counts) if counts["totals"]["rows"].as_u64().unwrap_or(0) > 0 => {
                println!("SWEEP {mode} function bank: {}", counts["totals"]);
                reports.insert(format!("{mode}_bank"), counts);
            }
            Ok(_) => problems.push(format!("{mode} bank: report contains no counted rows")),
            Err(e) => problems.push(format!("{mode} bank: {e}")),
        }
    }
    for name in ["corpus", "bank"] {
        let debug = reports.get(&format!("debug_{name}"));
        let release = reports.get(&format!("release_{name}"));
        let identical = debug.is_some() && release.is_some() && debug == release;
        println!(
            "SWEEP release {name}: debug/release counts {}",
            if identical {
                "identical"
            } else {
                "differ or missing"
            }
        );
        reports.insert(format!("{name}_identical"), json!(identical));
        if !identical {
            problems.push(format!("{name} debug/release counts differ or are missing"));
        }
    }
    reports.insert("release_tests".into(), test_counts);
    reports.insert("problems".into(), json!(problems));
    fs::write(
        dir.join("comparison.json"),
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    if problems.is_empty() {
        Ok(format!(
            "workspace release tests passed; corpus and full function bank counts identical to debug; reports {}",
            ws.rel(dir)
        ))
    } else {
        Err(problems.join("; "))
    }
}

pub fn run(raw: &[String]) -> ExitCode {
    let mut skip = Vec::new();
    let mut args = raw.iter();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--skip", Some(step)) if STEPS.contains(&step.as_str()) => skip.push(step.clone()),
            _ => {
                eprintln!("xtask sweep: unknown arguments {raw:?}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let started = Instant::now();
    let ws = match std::env::current_dir()
        .map_err(|e| format!("no current directory: {e}"))
        .and_then(|cwd| Workspace::load(&cwd))
    {
        Ok(ws) => ws,
        Err(e) => {
            eprintln!("xtask sweep: cannot read the workspace: {e}");
            return ExitCode::from(1);
        }
    };
    let log_dir = ws.root.join("target").join("sweep");
    if let Err(e) = fs::create_dir_all(&log_dir) {
        eprintln!("xtask sweep: cannot create {}: {e}", log_dir.display());
        return ExitCode::from(1);
    }
    let mut steps: Vec<Step> = Vec::new();
    for name in STEPS {
        if skip.iter().any(|skipped| skipped == name) {
            println!("SWEEP skipped {name} (--skip)");
            continue;
        }
        println!("SWEEP running {name}");
        let at = Instant::now();
        let (passed, summary) = match name {
            "architecture" => {
                let checks = arch::run_all(&ws, &log_dir.join("arch"));
                let mut lines = Vec::new();
                let mut passed = true;
                for check in checks {
                    println!(
                        "SWEEP {} architecture {}: {}",
                        if check.passed { "passed" } else { "failed" },
                        check.name,
                        check.summary
                    );
                    for finding in &check.findings {
                        println!("  {finding}");
                    }
                    passed &= check.passed;
                    lines.push(format!(
                        "{} {}",
                        check.name,
                        if check.passed { "passed" } else { "failed" }
                    ));
                }
                (passed, lines.join(", "))
            }
            "name-tables" => crate::name_tables::check(&ws.root),
            "licence-ledger" => {
                let result = licence::check(&ws.root);
                for finding in &result.findings {
                    println!("  {finding}");
                }
                (result.passed, result.summary)
            }
            "ceiling" => ceiling(&ws),
            "reader-fuzz" => workbook_cases::readers::run_sweep_step(&ws.root, &log_dir.join("reader-fuzz")),
            "wasm" => {
                let passed = ci::run(&["wasm".to_owned()]) == ExitCode::SUCCESS;
                print_browser_coverage(&ws);
                (passed, "record target/ci/wasm".to_owned())
            }
            "app-smoke" => {
                let mut passed = true;
                for application in &crate::app::APPS {
                    passed &= crate::app::smoke(
                        &ws,
                        application,
                        crate::app::SmokeTarget::Bundle(None),
                        None,
                        None,
                    ) == ExitCode::SUCCESS;
                }
                (
                    passed,
                    "Full app suites; group timings printed above".into(),
                )
            }
            "release" => match release_checks(&ws, &log_dir.join("release")) {
                Ok(summary) => (true, summary),
                Err(why) => (false, why),
            },
            _ => acceptance(&ws, &log_dir.join("acceptance.log")),
        };
        steps.push(Step {
            name,
            passed,
            summary,
            seconds: at.elapsed().as_secs(),
        });
    }
    println!("SWEEP summary:");
    for step in &steps {
        println!(
            "SWEEP {} {} ({} min {} s): {}",
            if step.passed { "passed" } else { "failed" },
            step.name,
            step.seconds / 60,
            step.seconds % 60,
            step.summary
        );
    }
    let failed: Vec<&str> = steps
        .iter()
        .filter(|step| !step.passed)
        .map(|step| step.name)
        .collect();
    let took = started.elapsed().as_secs();
    if failed.is_empty() {
        println!(
            "SWEEP RESULT passed: {} steps, {} skipped ({} min {} s)",
            steps.len(),
            skip.len(),
            took / 60,
            took % 60
        );
        ExitCode::SUCCESS
    } else {
        println!(
            "SWEEP RESULT failed: {} ({} min {} s)",
            failed.join(", "),
            took / 60,
            took % 60
        );
        ExitCode::from(1)
    }
}
