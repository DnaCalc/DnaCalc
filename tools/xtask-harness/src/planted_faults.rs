//! `cargo xtask planted-faults`: measures the fuzzers with faults that were repaired once.
//!
//! Each fault is a patch in `tools/planted-faults`. It is applied to a copy of the committed sources under
//! `target/`, never to the sources themselves. The fuzzer built from that copy then runs, and a fault counts as
//! found when a finding of the run fails with the patch and holds without it.
//!
//! Where the faulty code makes a difference a patch says `PLANTED_FAULT_REACHED!()`, which stands for code that
//! creates the file named by the variable of that name. So a fault that was not found is told apart from one
//! that no case came to.
//!
//! With `--functions` it measures the function fuzzer, with the patches in `tools/planted-faults/functions`. There
//! a build without the patch answers for Excel, so every difference it finds is the fault.

use crate::workbook_fuzz;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime};

pub const USAGE: &str = "cargo xtask planted-faults list | run [--cover] [--seconds <S>] [--jobs <N>] \
[--seed <N>]... [--commit <C>] [--patches <dir>] [--out <dir>] [<fault>...] | run --functions [--visits <N>] ...";

const MARK: &str = "PLANTED_FAULT_REACHED!();";
const VARIABLE: &str = "PLANTED_FAULT_REACHED";
/// What [`MARK`] stands for: one line, so that the lines after it keep their numbers.
const MARK_CODE: &str = "{ static ONCE: std::sync::Once = std::sync::Once::new(); ONCE.call_once(|| \
if let Some(path) = std::env::var_os(\"PLANTED_FAULT_REACHED\") { let _ = std::fs::write(path, \"\"); }); }";
/// The engine scenarios every run starts from.
const START: &str = "crates/calc-host/tests/fixtures/engine";
/// A case that takes longer is stuck.
const LONGEST_CHECK: Duration = Duration::from_secs(60);

struct Fault {
    name: String,
    bead: String,
    what: String,
    /// The functions it is in, when it is a fault for the function fuzzer.
    functions: Vec<String>,
    patch: PathBuf,
}

impl Fault {
    fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))?;
        let head = |name: &str| {
            text.lines()
                .take_while(|line| !line.starts_with("diff "))
                .find_map(|line| line.strip_prefix(name))
                .map(|value| value.trim().to_owned())
                .ok_or_else(|| format!("{}: no line {name:?}", path.display()))
        };
        if !text
            .lines()
            .any(|line| line.starts_with('+') && line.contains(MARK))
        {
            return Err(format!("{}: adds no {MARK}", path.display()));
        }
        Ok(Fault {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            bead: head("Bead:")?,
            what: head("Fault:")?,
            functions: head("Functions:")
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            patch: path.to_owned(),
        })
    }
}

const WORKBOOKS: &str = "tools/planted-faults";
const FUNCTIONS: &str = "tools/planted-faults/functions";

fn faults(root: &Path, folder: &str) -> Result<Vec<Fault>, String> {
    let folder = root.join(folder);
    let mut paths: Vec<PathBuf> = fs::read_dir(&folder)
        .map_err(|why| format!("{}: {why}", folder.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "patch"))
        .collect();
    paths.sort();
    paths.iter().map(|path| Fault::read(path)).collect()
}

/// The files a patch changes.
fn changed(patch: &str) -> Vec<&str> {
    patch
        .lines()
        .filter_map(|line| line.strip_prefix("+++ b/"))
        .collect()
}

fn done(command: &mut Command) -> Result<(), String> {
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{command:?}: {status}")),
        Err(why) => Err(format!("{command:?}: {why}")),
    }
}

/// Copies the sources of the commit `named` in the repository `root` to `tree`, unless they are there. Their times are
/// those of the copy, so that cargo sees them as changed.
fn copy(root: &Path, named: &str, tree: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .args(["rev-parse", "--verify", &format!("{named}^{{commit}}")])
        .current_dir(root)
        .output()
        .map_err(|why| format!("git: {why}"))?;
    if !output.status.success() {
        return Err(format!("{named} is no commit"));
    }
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stamp = tree.with_extension("commit");
    if tree.exists() && fs::read_to_string(&stamp).is_ok_and(|held| held == commit) {
        return Ok(commit);
    }
    let error = |why: std::io::Error| format!("{}: {why}", tree.display());
    let _ = fs::remove_file(&stamp);
    if tree.exists() {
        fs::remove_dir_all(tree).map_err(error)?;
    }
    fs::create_dir_all(tree).map_err(error)?;
    let archive = tree.with_extension("tar");
    done(
        Command::new("git")
            .args(["archive", "--output"])
            .arg(&archive)
            .arg(&commit)
            .current_dir(root),
    )?;
    done(
        Command::new("tar")
            .arg("-xmf")
            .arg(&archive)
            .arg("-C")
            .arg(tree),
    )?;
    fs::remove_file(&archive).map_err(error)?;
    // A fault may look like one that has a bead, and must be reported all the same.
    fs::write(tree.join("tools/workbook-cases/known.tsv"), "").map_err(error)?;
    // These were made from faults that are repaired now, and would give them away.
    for entry in fs::read_dir(tree.join(START)).map_err(error)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with("fuzz-") {
            fs::remove_dir_all(entry.path()).map_err(error)?;
        }
    }
    fs::write(&stamp, &commit).map_err(error)?;
    Ok(commit)
}

/// Applies the patch in `tree`; what the files held before, to put back.
fn plant(tree: &Path, fault: &Fault) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let patch = fs::read_to_string(&fault.patch).map_err(|why| why.to_string())?;
    let mut before = Vec::new();
    for file in changed(&patch) {
        let path = tree.join(file);
        let held = fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        before.push((path, held));
    }
    // The copy lies inside this repository, which git must not take for the place to patch.
    let above = tree.parent().unwrap_or(tree);
    let applied = done(
        // On Windows git would write the patched file with line ends of its own choice.
        Command::new("git")
            .args(["-c", "core.autocrlf=false", "apply"])
            .arg(&fault.patch)
            .current_dir(tree)
            .env("GIT_CEILING_DIRECTORIES", above),
    );
    let marked = applied.and_then(|()| {
        before.iter().try_for_each(|(path, _)| {
            let text = fs::read_to_string(path).map_err(|why| why.to_string())?;
            fs::write(path, text.replace(MARK, MARK_CODE)).map_err(|why| why.to_string())
        })
    });
    match marked {
        Ok(()) => Ok(before),
        Err(why) => {
            put_back(before)?;
            Err(format!(
                "the patch no longer fits the code, and has to be written again: {why}"
            ))
        }
    }
}

fn put_back(before: Vec<(PathBuf, Vec<u8>)>) -> Result<(), String> {
    before
        .into_iter()
        .try_for_each(|(path, held)| fs::write(&path, held))
        .map_err(|why| why.to_string())
}

/// Whether `case` holds in `program`; a case that ends the process or never ends does not.
fn holds(program: &Path, case: &Path, property: Option<&str>) -> Result<bool, String> {
    let mut command = Command::new(program);
    command.arg("check").arg(case);
    if let Some(property) = property {
        command.args(["--property", property]);
    }
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|why| format!("{}: {why}", program.display()))?;
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|why| why.to_string())? {
            return match status.code() {
                Some(0) => Ok(true),
                Some(2) => Err(format!("{} is no case the fuzzer can hold", case.display())),
                _ => Ok(false),
            };
        }
        if began.elapsed() > LONGEST_CHECK {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether `case` shows the fault: it holds in `clean` and not in `planted`. A thread's timing can hide a
/// fault, so `planted` gets three tries.
fn shows(
    clean: &Path,
    planted: &Path,
    case: &Path,
    property: Option<&str>,
) -> Result<bool, String> {
    let mut fails = false;
    for _ in 0..3 {
        fails = fails || !holds(planted, case, property)?;
    }
    Ok(fails && holds(clean, case, property)?)
}

/// The start cases, and those of them that show the fault by themselves: they are set aside for its runs.
fn telling_starts(tree: &Path, clean: &Path, planted: &Path) -> Vec<PathBuf> {
    let mut cases: Vec<PathBuf> = fs::read_dir(tree.join(START))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("scenario.json"))
        .filter(|path| path.exists())
        .collect();
    cases.sort();
    // One try each: these run on every fault. A case the fuzzer cannot hold is no start case.
    cases.retain(|case| {
        matches!(holds(planted, case, None), Ok(false))
            && matches!(holds(clean, case, None), Ok(true))
    });
    cases
}

struct Plan {
    functions: bool,
    visits: u64,
    cover: bool,
    seconds: u64,
    jobs: u64,
    seeds: Vec<u64>,
    commit: String,
    /// Another folder to take the patches from.
    patches: Option<String>,
    out: PathBuf,
    names: BTreeSet<String>,
}

fn plan(args: &[String], root: &Path) -> Result<Plan, String> {
    let mut plan = Plan {
        functions: false,
        visits: 10,
        cover: false,
        seconds: 120,
        jobs: std::thread::available_parallelism().map_or(2, |n| n.get() as u64),
        seeds: Vec::new(),
        commit: "HEAD".to_owned(),
        patches: None,
        out: root.join("target/planted-faults"),
        names: BTreeSet::new(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--cover" {
            plan.cover = true;
            continue;
        }
        if arg == "--functions" {
            plan.functions = true;
            continue;
        }
        let Some(name) = arg.strip_prefix("--") else {
            plan.names.insert(arg.clone());
            continue;
        };
        let value = rest.next().ok_or_else(|| format!("{arg} needs a value"))?;
        let number = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{arg} needs a whole number"))
        };
        match name {
            "seconds" => plan.seconds = number()?,
            "visits" => plan.visits = number()?.max(1),
            "jobs" => plan.jobs = number()?.max(1),
            "seed" => plan.seeds.push(number()?),
            "commit" => plan.commit.clone_from(value),
            "patches" => plan.patches = Some(value.clone()),
            "out" => plan.out = std::path::absolute(value).map_err(|why| why.to_string())?,
            _ => return Err(format!("{arg} is no option")),
        }
    }
    if plan.seeds.is_empty() {
        plan.seeds = vec![1, 2];
    }
    Ok(plan)
}

/// One run of the fuzzer on the planted build. It ends as soon as a finding shows the fault.
fn trial(
    plan: &Plan,
    seed: u64,
    clean: &Path,
    planted: &Path,
    folder: &Path,
) -> Result<Value, String> {
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(|why| why.to_string())?;
    }
    fs::create_dir_all(folder).map_err(|why| why.to_string())?;
    let mark = folder.join("reached");
    let log = fs::File::create(folder.join("run.log")).map_err(|why| why.to_string())?;
    let began = SystemTime::now();
    let mut command = Command::new(planted);
    command
        .arg("run")
        .args(["--seconds", &plan.seconds.to_string()])
        .args(["--jobs", &plan.jobs.to_string()])
        .args(["--seed", &seed.to_string(), "--out"])
        .arg(folder)
        .env(VARIABLE, &mark)
        .stdout(log);
    // A group of its own, so that the workers can be ended with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut fuzzer = command
        .spawn()
        .map_err(|why| format!("{}: {why}", planted.display()))?;
    let mut judged = BTreeSet::new();
    let found = loop {
        let ended = fuzzer.try_wait().map_err(|why| why.to_string())?.is_some();
        let found = judge(folder, clean, planted, &mut judged);
        if ended || !matches!(found, Ok(None)) {
            break found;
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    #[cfg(unix)]
    if fuzzer.try_wait().is_ok_and(|ended| ended.is_none()) {
        let group = format!("-{}", fuzzer.id());
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
    }
    let _ = fuzzer.wait();
    let mut cases = 0;
    for index in 0..plan.jobs {
        let status = fs::read_to_string(folder.join(format!("status-{index}.json")));
        let status: Value = serde_json::from_str(&status.unwrap_or_default()).unwrap_or_default();
        cases += status["cases"].as_u64().unwrap_or(0);
    }
    let mut result = if let Some((when, path, finding)) = found? {
        json!({
            "outcome": "found", "after": when.duration_since(began).unwrap_or_default().as_secs(),
            "property": finding["property"], "arm": finding["arm"], "case": path,
        })
    } else if mark.exists() {
        json!({"outcome": "reached, not noticed"})
    } else {
        json!({"outcome": "never reached"})
    };
    result["findings"] = json!(judged.len());
    // Workers count every few seconds, so a run that ended early has a few more.
    result["cases"] = json!(cases);
    Ok(result)
}

/// The first finding in the run's folder, of those not `judged` before, that shows the fault: when it was
/// written, its path and what it says of itself.
fn judge(
    folder: &Path,
    clean: &Path,
    planted: &Path,
    judged: &mut BTreeSet<PathBuf>,
) -> Result<Option<(SystemTime, PathBuf, Value)>, String> {
    let mut findings: Vec<(SystemTime, PathBuf)> = fs::read_dir(folder.join("findings"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .filter(|(_, path)| !judged.contains(path))
        .collect();
    findings.sort();
    for (when, path) in findings {
        // One that is still being written is read the next time.
        let Some(case) = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        else {
            continue;
        };
        judged.insert(path.clone());
        if shows(clean, planted, &path, case["fuzz"]["property"].as_str())? {
            return Ok(Some((when, path, case["fuzz"].clone())));
        }
    }
    Ok(None)
}

/// The planted faults the plan names, or all of its kind.
fn chosen(plan: &Plan, root: &Path) -> Result<Vec<Fault>, String> {
    let usual = if plan.functions { FUNCTIONS } else { WORKBOOKS };
    let folder = plan.patches.as_deref().unwrap_or(usual);
    let mut chosen = faults(root, folder)?;
    if let Some(name) = plan
        .names
        .iter()
        .find(|name| !chosen.iter().any(|fault| fault.name == **name))
    {
        return Err(format!("{name} is no planted fault in {folder}"));
    }
    chosen.retain(|fault| plan.names.is_empty() || plan.names.contains(&fault.name));
    Ok(chosen)
}

/// Adds `result` to the results, with what it was measured on.
fn record(plan: &Plan, fault: &Fault, commit: &str, mut result: Value) -> Result<(), String> {
    result["fault"] = json!(fault.name);
    result["bead"] = json!(fault.bead);
    result["commit"] = json!(commit);
    let mut results = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(plan.out.join("results.jsonl"))
        .map_err(|why| why.to_string())?;
    writeln!(results, "{result}").map_err(|why| why.to_string())
}

fn measure(plan: &Plan, root: &Path) -> Result<(), String> {
    let chosen = chosen(plan, root)?;
    let tree = plan.out.join("tree");
    let commit = copy(root, &plan.commit, &tree)?;
    let programs = plan.out.join("programs");
    fs::create_dir_all(&programs).map_err(|why| why.to_string())?;
    let how = match (plan.functions, plan.cover) {
        (true, _) => "functions",
        (false, true) => "cover",
        (false, false) => "plain",
    };
    let make = |name: &str| -> Result<PathBuf, String> {
        let built = if plan.functions {
            build_function_fuzzer(&tree)?
        } else {
            workbook_fuzz::build(&tree, &plan.out.join("build"), plan.cover)?
        };
        let kept = programs.join(format!("{name}-{how}{}", std::env::consts::EXE_SUFFIX));
        fs::copy(&built, &kept).map_err(|why| why.to_string())?;
        Ok(kept)
    };
    let clean = make("clean")?;
    for fault in &chosen {
        let built = plant(&tree, fault).and_then(|before| {
            let built = make(&fault.name);
            put_back(before)?;
            built
        });
        let planted = match built {
            Ok(planted) => planted,
            Err(why) => {
                println!("{:<42} not measured: {why}", fault.name);
                continue;
            }
        };
        let runs = plan.out.join("runs");
        if plan.functions {
            let folder = runs.join(format!("{}-{how}", fault.name));
            let result = visits(plan, fault, &clean, &planted, &folder)?;
            println!(
                "{:<42} {}{}",
                fault.name,
                result["outcome"].as_str().unwrap_or_default(),
                result["visit"]
                    .as_u64()
                    .map_or(String::new(), |visit| format!(
                        " in visit {visit}, {}",
                        result["case"].as_str().unwrap_or_default()
                    ))
            );
            record(plan, fault, &commit, result)?;
            continue;
        }
        let aside = telling_starts(&tree, &clean, &planted);
        let hidden = |case: &Path| case.with_extension("aside");
        for case in &aside {
            fs::rename(case, hidden(case)).map_err(|why| why.to_string())?;
        }
        let trials = plan.seeds.iter().try_for_each(|seed| {
            let folder = runs.join(format!("{}-{how}-{seed}", fault.name));
            let mut result = trial(plan, *seed, &clean, &planted, &folder)?;
            println!(
                "{:<42} seed {seed}: {}{}",
                fault.name,
                result["outcome"].as_str().unwrap_or_default(),
                result["after"]
                    .as_u64()
                    .map_or(String::new(), |after| format!(
                        " after {after} s, {}",
                        result["property"].as_str().unwrap_or("stuck or ended")
                    ))
            );
            result["coverage"] = json!(plan.cover);
            result["seed"] = json!(seed);
            result["seconds"] = json!(plan.seconds);
            result["jobs"] = json!(plan.jobs);
            result["starts_aside"] = json!(aside.len());
            record(plan, fault, &commit, result)
        });
        for case in &aside {
            fs::rename(hidden(case), case).map_err(|why| why.to_string())?;
        }
        trials?;
    }
    println!("results: {}", plan.out.join("results.jsonl").display());
    Ok(())
}

/// Builds the harness of the copy as `cargo xtask fuzz smart` does, with counters in CalcFunc and CalcFml.
fn build_function_fuzzer(tree: &Path) -> Result<PathBuf, String> {
    // Asking for the state of a run that is not there only builds it.
    done(
        Command::new("cargo")
            .args(["xtask", "fuzz", "smart", "status", "--folder"])
            .arg(tree.with_extension("none"))
            .current_dir(tree)
            .env_remove("CARGO_TARGET_DIR")
            .stdout(Stdio::null()),
    )?;
    let covered = tree.join("target/covered/release/xtask-harness");
    if covered.exists() {
        Ok(covered)
    } else {
        Err("the covered build needs Linux".to_owned())
    }
}

/// Lets the function fuzzer visit the functions of the fault, until it reports a difference from `clean`.
fn visits(
    plan: &Plan,
    fault: &Fault,
    clean: &Path,
    planted: &Path,
    folder: &Path,
) -> Result<Value, String> {
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(|why| why.to_string())?;
    }
    fs::create_dir_all(folder).map_err(|why| why.to_string())?;
    let mark = folder.join("reached");
    let began = Instant::now();
    for visit in 1..=plan.visits {
        let log = fs::File::create(folder.join(format!("visit-{visit}.log")))
            .map_err(|why| why.to_string())?;
        let status = Command::new(planted)
            .args(["fuzz", "smart", "run", "--against"])
            .arg(clean)
            .arg("--folder")
            .arg(folder)
            .args(["--seed", &visit.to_string()])
            .args(&fault.functions)
            .env(VARIABLE, &mark)
            .stdout(log)
            .status()
            .map_err(|why| format!("{}: {why}", planted.display()))?;
        let findings = fs::read_to_string(folder.join("findings.jsonl")).unwrap_or_default();
        let found = findings
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|finding| finding["property"] == "same answer as Excel");
        if let Some(finding) = found {
            return Ok(json!({
                "outcome": "found", "visit": visit, "after": began.elapsed().as_secs(), "case": finding["case"],
                "detail": finding["detail"],
            }));
        }
        // Another finding makes the run end with 1.
        if !matches!(status.code(), Some(0 | 1)) {
            return Err(format!(
                "the function fuzzer ended with {status}, see {}",
                folder.display()
            ));
        }
    }
    let outcome = if mark.exists() {
        "reached, not noticed"
    } else {
        "never reached"
    };
    Ok(json!({"outcome": outcome, "visits": plan.visits, "after": began.elapsed().as_secs()}))
}

pub fn run(args: &[String]) -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ran = root
        .canonicalize()
        .map_err(|why| why.to_string())
        .and_then(|root| match args.split_first() {
            Some((verb, [])) if verb == "list" => {
                for folder in [WORKBOOKS, FUNCTIONS] {
                    println!("{folder}");
                    for fault in faults(&root, folder)? {
                        println!("  {:<40} {:<14} {}", fault.name, fault.bead, fault.what);
                    }
                }
                Ok(())
            }
            Some((verb, rest)) if verb == "run" => measure(&plan(rest, &root)?, &root),
            _ => Err(format!("usage: {USAGE}")),
        });
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("planted-faults: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a patch still fits is not checked here: the code moves on, and `run` says so.
    #[test]
    fn every_planted_fault_reads_and_none_is_in_the_sources() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut faults = faults(&root, WORKBOOKS).unwrap();
        assert!(!faults.is_empty() && faults.iter().all(|fault| fault.functions.is_empty()));
        let functions = super::faults(&root, FUNCTIONS).unwrap();
        assert!(!functions.is_empty() && functions.iter().all(|fault| !fault.functions.is_empty()));
        faults.extend(functions);
        for fault in &faults {
            let patch = fs::read_to_string(&fault.patch).unwrap();
            assert!(!changed(&patch).is_empty(), "{}", fault.name);
            for file in changed(&patch) {
                if let Ok(text) = fs::read_to_string(root.join(file)) {
                    assert!(!text.contains(VARIABLE), "{file} holds a planted fault");
                }
            }
        }
    }

    #[test]
    fn a_patch_changes_the_copy_and_is_taken_back() {
        let out = std::env::temp_dir().join(format!("planted-faults-{}", std::process::id()));
        let tree = out.join("tree");
        fs::create_dir_all(&tree).unwrap();
        let source = tree.join("a.rs");
        fs::write(&source, "one\ntwo\nthree\n").unwrap();
        let patch = out.join("two-is-gone.patch");
        fs::write(
            &patch,
            format!(
                "Bead: dc-1\nFault: two is gone\n\ndiff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n\
                 @@ -1,3 +1,3 @@\n one\n-two\n+{MARK}\n three\n"
            ),
        )
        .unwrap();
        let fault = Fault::read(&patch).unwrap();
        assert_eq!(
            (fault.name.as_str(), fault.bead.as_str()),
            ("two-is-gone", "dc-1")
        );
        let before = plant(&tree, &fault).unwrap();
        assert_eq!(
            fs::read_to_string(&source).unwrap(),
            format!("one\n{MARK_CODE}\nthree\n")
        );
        // It fits only once.
        assert!(plant(&tree, &fault).is_err());
        assert_eq!(
            fs::read_to_string(&source).unwrap(),
            format!("one\n{MARK_CODE}\nthree\n")
        );
        put_back(before).unwrap();
        assert_eq!(fs::read_to_string(&source).unwrap(), "one\ntwo\nthree\n");
        fs::remove_dir_all(&out).unwrap();
    }
}
