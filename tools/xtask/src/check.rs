//! The check before a push. The changed files decide how much it does (light.rs); the nightly build (nightly.rs) runs
//! everything.
use crate::cargo::{self, Resolved, Workspace};
use crate::light::{self, Slow};
use crate::libraries;
use crate::test_output;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const USAGE: &str = "usage: cargo xtask check [--full | --dependents | --all] [--base <rev>]
       cargo xtask check --times [--all] [--base <rev>]
  Without an option the changed files choose the level: documents, part or full. It says which, and why.
  --full        every test of the changed packages, also when they passed before
  --dependents  builds the workspace and tests the changed packages and all that depend on them
  --all         builds the workspace and runs every test, as the nightly build does
  --times       times the tests of the changed packages (or all) and renews tools/xtask/slow-tests.tsv";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub full: bool,
    pub times: bool,
    pub dependents: bool,
    pub all: bool,
    pub base: Option<String>,
}
impl Options {
    pub fn parse(raw: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = raw.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--full" if !options.full => options.full = true,
                "--times" if !options.times => options.times = true,
                "--dependents" if !options.dependents => options.dependents = true,
                "--all" if !options.all => options.all = true,
                "--base" if options.base.is_none() => {
                    options.base = Some(
                        args.next()
                            .filter(|s| !s.starts_with('-'))
                            .ok_or(USAGE)?
                            .clone(),
                    );
                }
                _ => return Err(USAGE.into()),
            }
        }
        let modes = [options.all, options.dependents, options.full];
        if modes.into_iter().filter(|on| *on).count() > 1
            || options.times && (options.dependents || options.full)
        {
            return Err(USAGE.into());
        }
        Ok(options)
    }
    fn allow_known_red(&self) -> bool {
        !self.all && !self.dependents
    }
}

/// Both handles share one file cursor. Child writes arrive in their original order rather
/// than being regrouped by stream. Every command appends its duration to the same run log.
pub fn run_logged(
    root: &Path,
    command: &mut Command,
    log: &Path,
) -> Result<(Option<i32>, String), String> {
    run_watched(root, command, log, None)
}

/// [`run_logged`]; a test program that writes nothing for `quiet` is described in the log and stopped.
pub fn run_watched(
    root: &Path,
    command: &mut Command,
    log: &Path,
    quiet: Option<std::time::Duration>,
) -> Result<(Option<i32>, String), String> {
    command.current_dir(root);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|e| e.to_string())?;
    writeln!(file, "RUN {:?}", cargo::argv(command)).map_err(|e| e.to_string())?;
    let start = file.metadata().map_err(|e| e.to_string())?.len();
    let started = Instant::now();
    command.stdout(Stdio::from(file.try_clone().map_err(|e| e.to_string())?));
    command.stderr(Stdio::from(file.try_clone().map_err(|e| e.to_string())?));
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    let status = match quiet {
        Some(quiet) => crate::stuck::wait(&mut child, log, &mut file, quiet),
        None => child.wait(),
    }
    .map_err(|e| format!("cannot wait for {command:?}: {e}"))?;
    let bytes = fs::read(log).map_err(|e| e.to_string())?;
    let text = cargo::text(&bytes[start as usize..]);
    writeln!(
        file,
        "END exit {:?}; elapsed {:.3}s",
        status.code(),
        started.elapsed().as_secs_f64()
    )
    .map_err(|e| e.to_string())?;
    println!(
        "CHECK command exit {:?}; {:.3}s; log {}",
        status.code(),
        started.elapsed().as_secs_f64(),
        log.display()
    );
    Ok((status.code(), text))
}

fn cargo_command(verb: &str) -> Command {
    let mut command = Command::new(cargo::cargo_program());
    command.args([verb, "--locked"]);
    command
}

/// Compiles what the tests do not: the packages built on the changed ones, or the workspace.
fn build_command(options: &Options, dependents: &BTreeSet<String>) -> Command {
    if options.all || options.dependents {
        let mut build = cargo_command("build");
        build.arg("--workspace");
        return build;
    }

    let mut check = cargo_command("check");
    if dependents.is_empty() {
        // An unowned Rust source can be included by a workspace target.
        check.args(["--all-targets", "--workspace"]);
    } else {
        for package in dependents {
            check.args(["-p", package]);
        }
    }
    check
}

/// The packages with a window of their own on Linux and the Mac, behind the feature `window`. On Linux it links the
/// system's WebKitGTK, which not every machine has, so the workspace's build leaves it out.
const WINDOW_PACKAGES: [&str; 2] = ["calc-platform-desktop", "dna-calc-desktop"];

fn window_command() -> Command {
    let mut check = cargo_command("check");
    check.arg("--all-targets");
    for package in WINDOW_PACKAGES {
        check.args(["-p", package, "--features", &format!("{package}/window")]);
    }
    check
}

/// A Mac brings its WebKit.
fn has_window_libraries() -> bool {
    cfg!(target_os = "macos") || Command::new("pkg-config")
        .args(["--exists", "webkit2gtk-4.1"])
        .status()
        .is_ok_and(|status| status.success())
}

pub fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// The paths (relative to the root, `/` separators) changed since `base`: committed after it,
/// staged, unstaged or untracked.
pub fn changed_paths(root: &Path, base: &str) -> Result<BTreeSet<String>, String> {
    let mut paths = BTreeSet::new();
    let diff = cargo::git(root, &["diff", "--no-renames", "--name-only", "-z", base])?;
    let untracked = cargo::git(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in diff.split('\0').chain(untracked.split('\0')) {
        if !path.is_empty() {
            paths.insert(path.replace('\\', "/"));
        }
    }
    Ok(paths)
}

/// The members whose own dependencies are all that changed between two versions of Cargo.lock: a member that takes
/// another member or a locked package leaves every other build as it was. `None` when an outside package changed.
fn lock_changes(old: &str, new: &str) -> Option<BTreeSet<String>> {
    let blocks = |text: &str| -> BTreeSet<String> {
        text.replace('\r', "").split("\n\n").map(|block| block.trim().to_owned()).collect()
    };
    let (old, new) = (blocks(old), blocks(new));
    old.symmetric_difference(&new)
        .map(|block| {
            let name = block.lines().find_map(|line| line.strip_prefix("name = \""))?;
            let outside = block.lines().any(|line| line.starts_with("source = "));
            (!outside).then(|| name.trim_end_matches('"').to_owned())
        })
        .collect()
}

fn workspace_build_file(path: &str) -> bool {
    matches!(path, "Cargo.toml" | "Cargo.lock" | "rust-toolchain" | "rust-toolchain.toml")
        || path.starts_with(".cargo/")
}

/// The packages a change to `paths` touches: the deepest owning member and any package that
/// registers a direct include below, or every member for workspace-wide Cargo and toolchain files.
pub fn touched_packages(ws: &Workspace, paths: &BTreeSet<String>) -> BTreeSet<String> {
    let dirs: Vec<(String, &str)> = ws
        .members
        .iter()
        .map(|member| (ws.rel(&member.dir), member.name.as_str()))
        .collect();
    let mut touched = BTreeSet::new();
    for path in paths {
        if workspace_build_file(path) {
            touched.extend(ws.members.iter().map(|member| member.name.clone()));
            continue;
        }
        // A package's documents; Markdown below src or tests can be compiled in.
        if path.ends_with(".md") && !path.contains("/src/") && !path.contains("/tests/") {
            continue;
        }
        // Excel's kept questions are data that `cargo xtask cells judge` compares; no build or
        // test reads them.
        if path.starts_with("tools/xtask-harness/cell-context/") {
            continue;
        }
        // The function sweep's list and the list of differences: calc-func neither builds nor tests them.
        if matches!(path.as_str(), "crates/calc-func/function-sweep.tsv" | "crates/calc-func/differences.tsv") {
            continue;
        }
        if let Some((_, name)) = dirs
            .iter()
            .filter(|(dir, _)| path.starts_with(&format!("{dir}/")))
            .max_by_key(|(dir, _)| dir.len())
        {
            touched.insert((*name).to_owned());
        }
        // xtask-harness's app module includes these suites by path, outside Cargo's dependency graph.
        if matches!(
            path.as_str(),
            "apps/dna-calc-preview/tests/smoke/cases.rs" | "apps/dna-onecalc/tests/smoke/cases.rs"
        ) && dirs.iter().any(|(_, name)| *name == "xtask-harness")
        {
            touched.insert("xtask-harness".to_owned());
        }
    }
    touched
}

/// `touched` and every workspace member whose resolved dependency closure (normal, build and dev
/// edges) holds one of them.
fn with_dependents(
    ws: &Workspace,
    resolved: &Resolved,
    touched: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut packages = touched.clone();
    for member in &ws.members {
        let closure = resolved.reach(&member.id, |_| true, false);
        if closure.iter().any(|name| touched.contains(name)) {
            packages.insert(member.name.clone());
        }
    }
    packages
}

/// Whether a check that passed on `checked` says the same of `head`, a merge of it with what others
/// pushed: this clone's own changes against `base` touch no package that the merged changes touch or
/// that depends on one they touch, so a check would build and test the same sources again.
pub fn still_holds(ws: &Workspace, base: &str, checked: &str, head: &str) -> Result<bool, String> {
    let merged = cargo::git(&ws.root, &["diff", "--no-renames", "--name-only", "-z", checked, head])?;
    let merged = merged.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect();
    let theirs = touched_packages(ws, &merged);
    let ours = touched_packages(ws, &changed_paths(&ws.root, base)?);
    if theirs.is_empty() || ours.is_empty() {
        return Ok(true);
    }
    let resolved = Resolved::load(ws, &cargo::rustc_version()?.0)?;
    Ok(with_dependents(ws, &resolved, &theirs).is_disjoint(&ours))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Failure {
    pub package: String,
    /// lib, bin:<name>, test:<name>, example:<name> or doc.
    pub target: String,
    pub name: String,
}
impl Failure {
    pub fn json(&self) -> Value {
        json!({"package":self.package,"target":self.target,"name":self.name})
    }
    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            package: v["package"].as_str()?.into(),
            target: v["target"].as_str()?.into(),
            name: v["name"].as_str()?.into(),
        })
    }
    pub fn command(&self) -> Result<Command, String> {
        let mut command = cargo_command("test");
        command.args(["-p", &self.package]);
        if self.target == "lib" {
            command.arg("--lib");
        } else if self.target == "doc" {
            command.arg("--doc");
        } else if let Some((kind, name)) = self.target.split_once(':') {
            if !["test", "bin", "example", "bench"].contains(&kind) {
                return Err("unknown test target kind".into());
            }
            command.args([&format!("--{kind}"), name]);
        } else {
            return Err("unknown test target".into());
        }
        command.args(["--", "--exact", &self.name, "--show-output"]);
        Ok(command)
    }
}

/// Every test of the text and its state (`ok`, `FAILED` or `ignored`). Cargo artifacts identify
/// executable/package/target without guessing from test names.
/// This also distinguishes integration targets with the same name in different packages.
pub fn states(ws: &Workspace, text: &str) -> BTreeMap<Failure, String> {
    read_tests(ws, text, |line| {
        let (name, state) = line.strip_prefix("test ")?.split_once(" ... ")?;
        let state = ["ok", "FAILED", "ignored"].into_iter().find(|s| state == *s || *s == "ignored" && state.starts_with("ignored,"))?;
        Some((name, state))
    })
}

/// Every test that `cargo test -- --list` names.
pub fn listed(ws: &Workspace, text: &str) -> Vec<Failure> {
    read_tests(ws, text, |line| Some((line.strip_suffix(": test")?, ""))).into_keys().collect()
}

fn read_tests(
    ws: &Workspace,
    text: &str,
    read: impl Fn(&str) -> Option<(&str, &'static str)>,
) -> BTreeMap<Failure, String> {
    let mut artifacts = BTreeMap::new();
    let mut current = None;
    let mut states = BTreeMap::new();
    for line in text.lines() {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if v["reason"] == "compiler-artifact"
                && let Some(exe) = v["executable"].as_str()
                && let Some(member) = ws.members.iter().find(|m| v["package_id"] == m.id)
            {
                let kinds = &v["target"]["kind"];
                let kind = kinds[0].as_str().unwrap_or("");
                let name = v["target"]["name"].as_str().unwrap_or("");
                let target = if matches!(
                    kind,
                    "lib" | "rlib" | "proc-macro" | "cdylib" | "dylib" | "staticlib"
                ) {
                    "lib".into()
                } else {
                    format!("{kind}:{name}")
                };
                let key = Path::new(exe)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                artifacts.insert(key, (member.name.clone(), target));
            }
        }
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Running ") {
            current = rest.rsplit_once('(').and_then(|(_, path)| {
                let path = path.trim_end_matches(')').replace('\\', "/");
                artifacts
                    .get(path.rsplit('/').next().unwrap_or(""))
                    .cloned()
            });
        } else if let Some(package) = trimmed.strip_prefix("Doc-tests ") {
            current = Some((package.trim().replace('_', "-"), "doc".into()));
        }
        if let Some((name, state)) = read(trimmed)
            && let Some((package, target)) = &current
        {
            states.insert(
                Failure {
                    package: package.clone(),
                    target: target.clone(),
                    name: name.into(),
                },
                state.to_owned(),
            );
        }
    }
    states
}

pub fn failures(ws: &Workspace, text: &str) -> Vec<Failure> {
    states(ws, text).into_iter().filter(|(_, state)| state == "FAILED").map(|(test, _)| test).collect()
}

pub fn platform() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

pub fn br(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new("br");
    command.current_dir(root).args(args);
    // br sync overflows the default main-thread stack on Windows (AGENTS.md).
    if std::env::var_os("RUST_MIN_STACK").is_none() {
        command.env("RUST_MIN_STACK", "67108864");
    }
    let out = command.output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(cargo::text(&out.stdout))
    } else {
        Err(format!("br failed: {}", cargo::text(&out.stderr)))
    }
}

pub fn issues(value: &Value) -> &[Value] {
    value
        .as_array()
        .or_else(|| value["issues"].as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// All failures must have an exact runnable identity before retries or known-red handling can
/// affect the result. Missing harnesses, build errors and crashes require a full rerun.
fn identified_failures(code: Option<i32>, text: &str, found: &[Failure]) -> bool {
    code == Some(101)
        && !found.is_empty()
        && found.len() as u64 == test_output::summarize(text).counts.failed
        && !text.lines().any(|l| {
            l.contains("could not compile")
                || l.contains("process didn't exit successfully")
                || l.contains("doctest failed")
                || (l.starts_with("error:")
                    && !l.starts_with("error: test failed,")
                    && !l.contains(" targets failed:")
                    && !l.contains(" target failed:"))
        })
}

/// Only open master-red records, and only exact platform/package/target/name rows.
pub fn known_red(value: &Value, platform: &str) -> BTreeMap<Failure, String> {
    let mut known = BTreeMap::new();
    for issue in issues(value) {
        if !matches!(issue["status"].as_str(), Some("open" | "in_progress"))
            || !issue["labels"]
                .as_array()
                .is_some_and(|labels| labels.iter().any(|l| l == "master-red"))
        {
            continue;
        }
        for line in issue["description"].as_str().unwrap_or("").lines() {
            if let Some(rest) = line.strip_prefix("failing: ") {
                let parts: Vec<_> = rest.split_whitespace().collect();
                if parts.len() == 4 && parts[0] == platform {
                    known.insert(
                        Failure {
                            package: parts[1].into(),
                            target: parts[2].into(),
                            name: parts[3].into(),
                        },
                        issue["id"].as_str().unwrap_or("unknown").into(),
                    );
                }
            }
        }
    }
    known
}

pub struct Report {
    pub passed: bool,
    pub failures: Vec<Failure>,
    pub errors: Vec<String>,
    pub identified_test_failures: bool,
    pub log: PathBuf,
    pub seconds: f64,
}
impl Report {
    pub fn json(&self) -> Value {
        json!({"passed":self.passed,"failures":self.failures.iter().map(Failure::json).collect::<Vec<_>>(),"errors":self.errors,"identified_test_failures":self.identified_test_failures,"log":self.log,"seconds":self.seconds})
    }
}

/// Runs the tests of `packages` and judges them: what failed, and whether all of it was known.
fn run_tests(
    ws: &Workspace,
    options: &Options,
    packages: &BTreeSet<String>,
    left: &[Slow],
    log: &Path,
    errors: &mut Vec<String>,
) -> Result<(Vec<Failure>, bool), String> {
    println!("CHECK testing packages {packages:?}");
    let mut test = cargo_command("test");
    test.args(["--no-fail-fast", "--message-format=json-render-diagnostics"]);
    for package in packages {
        test.args(["-p", package]);
    }
    test.args(["--", "--show-output"]);
    if !left.is_empty() {
        test.arg("--exact");
        for slow in left {
            test.args(["--skip", &slow.name]);
        }
    }
    let (code, text) = run_logged(&ws.root, &mut test, log)?;
    let found = failures(ws, &text);
    let mut identified = false;
    let summary = test_output::summarize(&text);
    println!(
        "CHECK tests: {} passed, {} failed, {} ignored, {} not run in {} harnesses",
        summary.counts.passed,
        summary.counts.failed,
        summary.counts.ignored,
        summary.not_run,
        summary.harnesses
    );
    if code != Some(0) || summary.counts.failed != 0 {
        let known = if options.allow_known_red() {
            match br(&ws.root, &["list", "--label", "master-red", "--json"]) {
                Ok(text) => known_red(
                    &serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())?,
                    platform(),
                ),
                Err(e) => {
                    println!("CHECK warning: cannot read known red tests: {e}");
                    BTreeMap::new()
                }
            }
        } else {
            BTreeMap::new()
        };
        for failure in &found {
            if let Some(bead) = known.get(failure) {
                println!("CHECK {:?}: failed, known red ({bead})", failure);
            } else {
                println!("CHECK failed {:?}", failure);
            }
        }
        // Compilation, process crashes, doctest or unparsed failures cannot be excused.
        identified = identified_failures(code, &text, &found);
        let only_known =
            identified && found.iter().all(|f| known.contains_key(f));
        if !only_known {
            errors.push("tests".into());
            println!("{}", tail(&text, 60));
        }
    }
    Ok((found, identified))
}

/// Times every test of `packages` and puts the slow ones in the list.
fn time_tests(ws: &Workspace, packages: &BTreeSet<String>, host: &str, log: &Path) -> Result<(), String> {
    if cfg!(windows) {
        return Err("--times needs Linux or a Mac: it starts the tests through `env`".into());
    }
    let mut slow = Vec::new();
    for package in packages {
        let mut test = cargo_command("test");
        test.args(["--no-fail-fast", "--all-targets", "-p", package, "--", "-Zunstable-options", "--report-time"]);
        // Only the test programs get the variable that lets the stable toolchain report times: cargo would compile
        // everything again with it.
        let runner = format!("CARGO_TARGET_{}_RUNNER", host.replace('-', "_").to_uppercase());
        test.env(runner, "env RUSTC_BOOTSTRAP=1");
        let (code, text) = run_logged(&ws.root, &mut test, log)?;
        let times = light::read_times(&text);
        println!("CHECK {package}: {} tests timed, exit {code:?}", times.len());
        slow.extend(times.into_iter().map(|(name, seconds)| Slow { package: package.clone(), seconds, name }));
    }
    let kept = light::write_slow_tests(&ws.root, packages, slow)?;
    println!("CHECK {} now lists {kept} slow tests", light::SLOW_TESTS);
    Ok(())
}

fn step(
    ws: &Workspace,
    command: &mut Command,
    log: &Path,
    name: &str,
    errors: &mut Vec<String>,
) -> Result<String, String> {
    let (code, text) = run_logged(&ws.root, command, log)?;
    if code != Some(0) {
        println!("CHECK failed {name}:\n{}", tail(&text, 60));
        errors.push(name.into());
    }
    Ok(text)
}

fn warn_logs(root: &Path) {
    if let Ok(text) = cargo::git(
        root,
        &[
            "log",
            "--no-merges",
            "--format=%h%x09%(trailers:key=Agent-Log,valueonly)",
            "origin/master..HEAD",
        ],
    ) {
        for line in text.lines().filter(|s| !s.trim().is_empty()) {
            if let Some((sha, trailer)) = line.split_once('\t')
                && trailer.trim().is_empty()
            {
                println!("CHECK warning: unpushed commit {sha} lacks an Agent-Log trailer");
            }
        }
    }
}

pub fn execute(ws: &Workspace, options: &Options) -> Result<Report, String> {
    let result = execute_checks(ws, options);
    crate::prune::after_check(&ws.root);
    result
}

fn execute_checks(ws: &Workspace, options: &Options) -> Result<Report, String> {
    let started = Instant::now();
    let dir = ws.root.join("target/check");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let log = dir.join(format!("{stamp}-{}.log", std::process::id()));
    let mut errors = Vec::new();
    warn_logs(&ws.root);
    let base = options
        .base
        .clone()
        .unwrap_or_else(|| new_text_base(&ws.root).0);
    let paths = changed_paths(&ws.root, &base)?;
    // The packages whose own files changed. A file of the workspace's build changes them all, below.
    let mut touched = touched_packages(ws, &paths.iter().filter(|path| !workspace_build_file(path)).cloned().collect());
    let mut build_files = paths.iter().any(|path| workspace_build_file(path));
    if build_files
        && !paths.iter().any(|path| path != "Cargo.lock" && workspace_build_file(path))
        && let Ok(old) = cargo::git(&ws.root, &["show", &format!("{base}:Cargo.lock")])
        && let Ok(new) = fs::read_to_string(ws.root.join("Cargo.lock"))
        && let Some(members) = lock_changes(&old, &new)
    {
        build_files = false;
        touched.extend(ws.members.iter().map(|m| m.name.clone()).filter(|name| members.contains(name)));
    }
    println!(
        "CHECK {} changed paths since {base}; touched packages {touched:?}",
        paths.len()
    );
    let host = cargo::rustc_version()?.0;
    let everything = || ws.members.iter().map(|m| m.name.clone()).collect::<BTreeSet<_>>();
    if options.times {
        let packages = if options.all { everything() } else { touched };
        time_tests(ws, &packages, &host, &log)?;
        return Ok(Report {
            passed: true,
            failures: Vec::new(),
            errors,
            identified_test_failures: false,
            log,
            seconds: started.elapsed().as_secs_f64(),
        });
    }
    let wide = options.all || options.dependents;
    let sources = |path: &&String| {
        workspace_build_file(path) || !touched_packages(ws, &BTreeSet::from([(*path).clone()])).is_empty()
    };
    let change = light::change(&ws.root, &paths.iter().filter(sources).cloned().collect())?;
    let (level, why) = light::choose(&touched, wide || options.full, build_files);
    println!("CHECK level: {}. {why}", level.name());
    let dependents = if options.all || build_files {
        everything()
    } else if touched.is_empty() {
        BTreeSet::new()
    } else {
        with_dependents(ws, &Resolved::load(ws, &host)?, &touched)
    };
    let packages = if wide || build_files || light::shared(&touched) { dependents.clone() } else { touched.clone() };
    if packages.is_empty() && !paths.iter().any(|path| path.ends_with(".rs")) {
        println!("CHECK note: no workspace package or build file changed; build and tests skipped");
        let report = Report {
            passed: errors.is_empty(),
            failures: Vec::new(),
            errors,
            identified_test_failures: false,
            log,
            seconds: started.elapsed().as_secs_f64(),
        };
        fs::write(dir.join("results.json"), report.json().to_string()).map_err(|e| e.to_string())?;
        println!(
            "CHECK RESULT {}: {:.3}s",
            if report.passed { "passed" } else { "failed" },
            report.seconds
        );
        return Ok(report);
    }
    let repeated = !wide && !options.full && light::passed_before(&ws.root, level, &change);
    if repeated {
        println!("CHECK this change passed before: it is compiled with what was merged since, its tests are not repeated (--full repeats them)");
    }
    // `cargo test` compiles every target of a package itself.
    if wide || packages.is_empty() || packages != dependents {
        let mut build = build_command(options, &dependents);
        step(ws, &mut build, &log, "workspace", &mut errors)?;
    }
    if repeated {
        let mut build = cargo_command("test");
        build.arg("--no-run");
        for package in &packages {
            build.args(["-p", package]);
        }
        step(ws, &mut build, &log, "the tests' compilation", &mut errors)?;
    }
    let mut left = Vec::new();
    if !wide && !repeated {
        let run;
        (run, left) = light::split_slow(light::slow_tests(&ws.root), level, &touched, &packages, &paths);
        println!(
            "CHECK slow tests: {} run, {} of parts that did not change are left to the nightly build",
            run.len(),
            left.len()
        );
    }
    let mut found = Vec::new();
    let mut identified_test_failures = false;
    if errors.is_empty() && !packages.is_empty() && !repeated {
        (found, identified_test_failures) = run_tests(ws, options, &packages, &left, &log, &mut errors)?;
    }
    if cfg!(any(target_os = "linux", target_os = "macos")) && WINDOW_PACKAGES.iter().any(|package| packages.contains(*package)) {
        if has_window_libraries() {
            step(ws, &mut window_command(), &log, "the window of Linux and the Mac", &mut errors)?;
        } else {
            println!(
                "CHECK note: DNA Calc's Linux window was not compiled; it needs the package libwebkit2gtk-4.1-dev"
            );
        }
    }
    if build_files && let Err(why) = libraries::stays_plain(&ws.root) {
        println!("CHECK {why}");
        errors.push("the JavaScript library's dependencies".into());
    }
    if cfg!(all(target_os = "linux", target_arch = "x86_64"))
        && !options.all
        && libraries::CRATES.iter().any(|package| touched.contains(*package))
    {
        let outcome = libraries::execute(ws, true)?;
        println!("CHECK libraries {}", outcome.line());
        if !outcome.failed.is_empty() {
            errors.push("the libraries' samples".into());
        }
    }
    if !wide {
        if cfg!(windows) && !touched.is_empty() {
            let out = Command::new("rustup")
                .args(["target", "list", "--installed"])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success()
                && cargo::text(&out.stdout)
                    .lines()
                    .any(|l| l == "x86_64-unknown-linux-gnu")
            {
                let mut command = cargo_command("check");
                command.args(["--all-targets", "--target", "x86_64-unknown-linux-gnu"]);
                for package in &touched {
                    command.args(["-p", &package]);
                }
                step(ws, &mut command, &log, "Linux cross check", &mut errors)?;
            } else {
                println!(
                    "CHECK note: Linux cross check skipped; x86_64-unknown-linux-gnu target is not installed"
                );
            }
        }
    }
    // The night compiles every portable package for the browser, the check before a push only the changed ones.
    let changed = if wide { &packages } else { &touched };
    let portable: Vec<_> = ws
        .members
        .iter()
        .filter(|m| m.is_portable() && changed.contains(&m.name))
        .collect();
    if !portable.is_empty() {
        let mut command = cargo_command("check");
        command.args(["--target", cargo::WASM_TARGET]);
        for member in portable {
            command.args(["-p", &member.name]);
        }
        step(ws, &mut command, &log, "wasm32", &mut errors)?;
    }
    let report = Report {
        passed: errors.is_empty(),
        failures: found,
        errors,
        identified_test_failures,
        log,
        seconds: started.elapsed().as_secs_f64(),
    };
    if report.passed {
        light::remember(&ws.root, level, &change)?;
    }
    fs::write(dir.join("results.json"), report.json().to_string()).map_err(|e| e.to_string())?;
    println!(
        "CHECK RESULT {}: {:.3}s; log {}",
        if report.passed { "passed" } else { "failed" },
        report.seconds,
        report.log.display()
    );
    Ok(report)
}

pub fn run(raw: &[String]) -> ExitCode {
    let options = match Options::parse(raw) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    match std::env::current_dir()
        .map_err(|e| e.to_string())
        .and_then(|cwd| Workspace::load(&cwd))
        .and_then(|ws| execute(&ws, &options))
    {
        Ok(report) => ExitCode::from(if report.passed { 0 } else { 1 }),
        Err(e) => {
            eprintln!("xtask check: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The commit new text is measured from: where `HEAD` meets `origin/master` (`HEAD` itself when
/// the repository has no `origin/master`), with how it was found.
pub fn new_text_base(root: &Path) -> (String, String) {
    match crate::cargo::git(root, &["merge-base", "HEAD", "origin/master"]) {
        Ok(base) => (
            base.trim().to_owned(),
            "where HEAD meets origin/master".to_owned(),
        ),
        Err(_) => (
            "HEAD".to_owned(),
            "HEAD (no origin/master: only uncommitted text is new)".to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cargo::Member;
    use std::path::PathBuf;

    fn member(name: &str, dir: &str) -> Member {
        Member {
            name: name.to_owned(),
            id: name.to_owned(),
            dir: PathBuf::from(format!("/w/{dir}")),
            portability: Some("portable".to_owned()),
            targets: Vec::new(),
        }
    }

    #[test]
    fn the_window_is_compiled_with_its_feature() {
        assert_eq!(
            cargo::argv(&window_command())[1..],
            [
                "check", "--locked", "--all-targets",
                "-p", "calc-platform-desktop", "--features", "calc-platform-desktop/window",
                "-p", "dna-calc-desktop", "--features", "dna-calc-desktop/window",
            ]
        );
    }

    #[test]
    fn a_lock_file_names_the_members_that_took_another_member() {
        let lock = |a: &str, serde: &str| {
            format!(
                "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.3.0\"\n{a}\n[[package]]\nname = \"serde\"\n\
                 version = \"{serde}\"\nsource = \"registry\"\n"
            )
        };
        let old = lock("", "1.0.0");
        assert_eq!(lock_changes(&old, &old), Some(BTreeSet::new()));
        assert_eq!(
            lock_changes(&old, &lock("dependencies = [\n \"serde\",\n]\n", "1.0.0")),
            Some(BTreeSet::from(["a".to_owned()]))
        );
        assert_eq!(lock_changes(&old, &lock("", "1.0.1")), None);
    }

    #[test]
    fn a_path_touches_the_package_whose_directory_holds_it() {
        let ws = Workspace {
            root: PathBuf::from("/w"),
            members: vec![
                member("calc-func", "crates/calc-func"),
                member("xtask", "tools/xtask"),
                member("nested", "crates/calc-func/nested"),
            ],
        };
        let paths = |list: &[&str]| -> BTreeSet<String> {
            list.iter().map(|path| (*path).to_owned()).collect()
        };
        assert_eq!(
            touched_packages(&ws, &paths(&["crates/calc-func/src/lib.rs", "docs/a.md"])),
            BTreeSet::from(["calc-func".to_owned()])
        );
        assert_eq!(
            touched_packages(&ws, &paths(&["crates/calc-func/function-sweep.tsv", "crates/calc-func/CONTRACT.md"])),
            BTreeSet::new()
        );
        assert_eq!(
            touched_packages(&ws, &paths(&["crates/calc-funcs/x.rs", "AGENTS.md"])),
            BTreeSet::new()
        );
        assert_eq!(
            touched_packages(&ws, &paths(&["crates/calc-func/nested/src/lib.rs"])),
            BTreeSet::from(["nested".to_owned()])
        );
        assert_eq!(
            touched_packages(&ws, &paths(&["Cargo.lock"])),
            touched_packages(&ws, &paths(&[".cargo/config.toml"]))
        );
        assert_eq!(
            touched_packages(&ws, &paths(&["Cargo.lock"])),
            BTreeSet::from([
                "calc-func".to_owned(),
                "xtask".to_owned(),
                "nested".to_owned()
            ])
        );
    }
    #[test]
    fn browser_smoke_case_sources_touch_the_app_and_harness() {
        let ws = Workspace {
            root: PathBuf::from("/w"),
            members: vec![
                member("dna-calc-preview", "apps/dna-calc-preview"),
                member("dna-onecalc", "apps/dna-onecalc"),
                member("xtask-harness", "tools/xtask-harness"),
            ],
        };
        for app in ["dna-calc-preview", "dna-onecalc"] {
            let path = format!("apps/{app}/tests/smoke/cases.rs");
            assert_eq!(
                touched_packages(&ws, &BTreeSet::from([path])),
                BTreeSet::from([app.to_owned(), "xtask-harness".to_owned()])
            );
        }
        let kept = "tools/xtask-harness/cell-context/functions-ABS.json".to_owned();
        assert_eq!(touched_packages(&ws, &BTreeSet::from([kept])), BTreeSet::new());
    }
    #[test]
    fn a_light_check_compiles_the_named_packages() {
        let touched = BTreeSet::from(["calc-func".to_owned()]);
        let args = |options| {
            cargo::argv(&build_command(&options, &touched))
                .into_iter()
                .skip(1)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            args(Options::default()),
            ["check", "--locked", "-p", "calc-func"]
        );
        assert_eq!(
            args(Options {
                dependents: true,
                ..Options::default()
            }),
            ["build", "--locked", "--workspace"]
        );
        assert_eq!(
            args(Options {
                all: true,
                ..Options::default()
            }),
            ["build", "--locked", "--workspace"]
        );
    }

    #[test]
    fn modes_and_explicit_baselines_are_independent() {
        let parse =
            |args: &[&str]| Options::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]).unwrap(), Options::default());
        assert!(parse(&[]).unwrap().allow_known_red());
        let dependent = parse(&["--base", "HEAD~2", "--dependents"]).unwrap();
        assert!(dependent.dependents);
        assert_eq!(dependent.base.as_deref(), Some("HEAD~2"));
        assert!(!dependent.allow_known_red());
        assert!(!parse(&["--all"]).unwrap().allow_known_red());
        assert!(parse(&["--full"]).unwrap().allow_known_red());
        assert!(parse(&["--times", "--all"]).unwrap().times);
        for args in [
            &["--base"][..],
            &["--all", "--dependents"],
            &["--all", "--full"],
            &["--times", "--full"],
            &["--all", "--all"],
            &["--base", "--all"],
            &["--other"],
        ] {
            assert!(parse(args).is_err());
        }
    }

    #[test]
    fn known_red_requires_an_open_master_red_bead_and_exact_platform_and_target() {
        let record = json!({"id":"dc-red","status":"open","labels":["master-red"],
            "description":"failing: linux a test:vba exact_name\nfailing: windows a test:vba other\nfailing: linux a test:vba too many words"});
        let failure = Failure {
            package: "a".into(),
            target: "test:vba".into(),
            name: "exact_name".into(),
        };
        let value = json!({"issues":[record.clone()]});
        assert_eq!(
            known_red(&value, "linux").get(&failure).map(String::as_str),
            Some("dc-red")
        );
        assert!(!known_red(&value, "windows").contains_key(&failure));
        assert!(!known_red(&value, "linux").contains_key(&Failure {
            target: "lib".into(),
            ..failure.clone()
        }));
        for (key, val) in [
            ("status", json!("closed")),
            ("labels", json!(["flaky"])),
        ] {
            let mut changed = record.clone();
            changed[key] = val;
            assert!(known_red(&json!([changed]), "linux").is_empty());
        }
    }

    #[test]
    fn cargo_artifacts_disambiguate_identically_named_integration_targets() {
        let ws = Workspace {
            root: PathBuf::from("/w"),
            members: vec![member("a", "a"), member("b", "b")],
        };
        let mut output = String::new();
        for pkg in ["a", "b"] {
            output.push_str(&json!({"reason":"compiler-artifact","package_id":pkg,"target":{"kind":["test"],"name":"same"},"executable":format!("/w/target/debug/deps/same-{pkg}")}).to_string());
            output.push('\n');
        }
        output.push_str("     Running tests/same.rs (target/debug/deps/same-a)\ntest exact ... FAILED\n     Running tests/same.rs (target/debug/deps/same-b)\ntest exact ... FAILED\n");
        let parsed = failures(&ws, &output);
        assert_eq!(parsed.len(), 2);
        let lib_output = format!(
            "{}\n Running unittests src/lib.rs (target/debug/deps/a-lib)\ntest library_case ... FAILED\n",
            json!({"reason":"compiler-artifact","package_id":"a","target":{"kind":["cdylib","rlib"],"name":"a"},"executable":"/w/target/debug/deps/a-lib"})
        );
        assert_eq!(failures(&ws, &lib_output)[0].target, "lib");
        assert_eq!(parsed[0].package, "a");
        assert_eq!(parsed[1].package, "b");
        assert_eq!(parsed[0].target, "test:same");
        let args: Vec<_> = parsed[0]
            .command()
            .unwrap()
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "test",
                "--locked",
                "-p",
                "a",
                "--test",
                "same",
                "--",
                "--exact",
                "exact",
                "--show-output"
            ]
        );
        assert_eq!(
            Failure::from_json(&parsed[0].json()),
            Some(parsed[0].clone())
        );
    }

    #[test]
    fn retries_cannot_hide_unidentified_crashed_or_uncompiled_harnesses() {
        let failure = Failure {
            package: "p".into(),
            target: "lib".into(),
            name: "a".into(),
        };
        let text = "test a ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\nerror: test failed, to rerun pass `-p p --lib`\nerror: 1 target failed:\n";
        assert!(identified_failures(Some(101), text, &[failure.clone()]));
        assert!(!identified_failures(Some(1), text, &[failure.clone()]));
        for extra in [
            "error: could not compile p",
            "error: process didn't exit successfully",
            "error: doctest failed",
            "error: unexpected infrastructure failure",
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out",
        ] {
            assert!(!identified_failures(
                Some(101),
                &format!("{text}\n{extra}"),
                &[failure.clone()]
            ));
        }
    }

    #[test]
    fn command_logs_keep_stream_order_and_command_timings() {
        let root = std::env::temp_dir().join(format!("xtask-streams-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let log = root.join("run.log");
        #[cfg(windows)]
        let mut command = {
            let mut c = Command::new("cmd");
            c.args(["/D", "/C", "echo first & echo second 1>&2 & echo third"]);
            c
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut c = Command::new("sh");
            c.args([
                "-c",
                "printf 'first\\n'; printf 'second\\n' >&2; printf 'third\\n'",
            ]);
            c
        };
        let (code, output) = run_logged(&root, &mut command, &log).unwrap();
        assert_eq!(code, Some(0));
        let lines: Vec<_> = output.lines().map(str::trim).collect();
        assert_eq!(lines, ["first", "second", "third"]);
        assert!(
            fs::read_to_string(&log)
                .unwrap()
                .contains("END exit Some(0); elapsed")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_paths_include_committed_staged_unstaged_untracked_and_deletions() {
        let root = std::env::temp_dir().join(format!("xtask-check-paths-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        cargo::git(&root, &["init"]).unwrap();
        cargo::git(&root, &["config", "user.name", "Fixture"]).unwrap();
        cargo::git(&root, &["config", "user.email", "fixture@example.invalid"]).unwrap();
        for name in ["committed", "staged", "unstaged", "deleted"] {
            fs::write(root.join(name), "old").unwrap();
        }
        cargo::git(&root, &["add", "."]).unwrap();
        cargo::git(&root, &["commit", "-m", "base"]).unwrap();
        let base = cargo::git(&root, &["rev-parse", "HEAD"]).unwrap();
        fs::write(root.join("committed"), "new").unwrap();
        cargo::git(&root, &["add", "committed"]).unwrap();
        cargo::git(&root, &["commit", "-m", "changed"]).unwrap();
        fs::write(root.join("staged"), "new").unwrap();
        cargo::git(&root, &["add", "staged"]).unwrap();
        fs::write(root.join("unstaged"), "new").unwrap();
        fs::write(root.join("untracked"), "new").unwrap();
        fs::remove_file(root.join("deleted")).unwrap();
        assert_eq!(
            changed_paths(&root, base.trim()).unwrap(),
            ["committed", "staged", "unstaged", "deleted", "untracked"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
        fs::remove_dir_all(root).unwrap();
    }
}
