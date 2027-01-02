//! `cargo xtask systems`: DNA Calc on every system, on GitHub's hosted machines (Govert, 2026-12-28;
//! docs/maintenance/EVERY_SYSTEM.md). `.github/workflows/every-system.yml` starts these commands and holds no test
//! logic of its own.
//!
//! - `tests --shard <i>/<n> --out <dir>` runs every test of its share of the packages and writes `tests.tsv` (one line a
//!   test with its state) and `failures.md`. A test that fails is run once more alone; when it then passes it is `flaky`.
//!   `--only` leaves out all other packages. A test program that writes nothing for half an hour is stopped, and what its threads
//!   were doing is in `tests.log`.
//! - `values --out <dir> [--only <topic>,...]` does the same work on every system and writes what came out, each cell to its last
//!   bit: the workbook fuzzer's cases, every workbook of this repository opened, calculated and saved, the engine cases, the
//!   oracle workbooks, the models that `tools/model-drive` drives through the C library, printed pages, and macros.
//! - `compare <dir> --out <dir>` reads what every system left in a folder of its own below `<dir>` and says where the
//!   systems differ: tests by state, and every `values/<topic>.tsv` (`key<TAB>value`) and `files/<topic>/<name>` value by value and byte by byte against Linux on
//!   Intel or AMD. It writes `summary.md` and `result.json`.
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

pub const USAGE: &str = "usage: cargo xtask systems tests --shard <i>/<n> [--only <package>,...] --out <dir>\n       cargo xtask systems values --out <dir> [--only <topic>,...]\n       cargo xtask systems compare <dir> --out <dir>";
/// The system the others are compared with.
const REFERENCE: &str = "linux-x64";
/// More failures than this are a broken build or machine; running each alone would only cost time.
const ALONE: usize = 40;
/// The longest a test program is silent before it counts as stuck.
const QUIET: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// Differences named in the summary, for each topic and system. All of them are in `differences.tsv`.
const NAMED: usize = 15;

/// Names this machine where the program can't tell, such as Windows on ARM running a program for Intel.
const NAME: &str = "DNACALC_SYSTEM";

/// This machine's name in every table: `windows-x64`, `mac-arm64` and so on.
pub fn system() -> String {
    if let Ok(name) = std::env::var(NAME)
        && !name.is_empty()
    {
        return name;
    }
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
        Some((verb, rest)) if verb == "values" => values(rest),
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
    let said = &rest[..end];
    // What a test printed before it failed can be longer than a report has room for.
    said.rfind("\nthread '").map_or(said, |at| &said[at..]).trim()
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

/// The command that runs one test again. It names all the packages of the share: with fewer of them cargo chooses other features
/// for the libraries below and compiles them once more, which took twelve minutes a test on Windows.
fn alone(test: &Failure, packages: &BTreeSet<String>) -> Result<Command, String> {
    let one = test.command()?;
    let mut command = Command::new(one.get_program());
    for word in one.get_args() {
        if word == "--" {
            for package in packages.iter().filter(|package| **package != test.package) {
                command.args(["-p", package]);
            }
        }
        command.arg(word);
    }
    Ok(command)
}

/// Windows on ARM, which runs the program for Intel.
const EMULATED: &str = "windows-arm64-as-x64";
/// Tests that hold our copies of a processor or of Windows' C runtime against the machine's own. That machine imitates an Intel one
/// with 53 bits in its x87 and has another runtime, so they say nothing there (tools/mac-numerics/run.sh leaves out the same).
const OF_THE_MACHINE: [&str; 13] = [
    "soft87::hardware", "excel_numeric::x87::tests", "software_x87_arithmetic_matches_the_x87_hardware",
    "chains_on_the_hardware_backend_equal_the_x87_assembly", "software_chains_against_the_hardware",
    "gamma_seed_agrees_on_hardware_and_software_x87", "extended_bands_equal_on_the_software_x87",
    "hybrid_backends_give_the_soft_backends_bits", "the_windows_runtime",
    // They name the processor that calculates, which is the software one there.
    "engines_name_their_platform_class", "this_process_names_its_backend_and_host",
    // Their stand-in for Excel starts too slowly there for the time they give it.
    "infra_m1_2__untrusted_workbook", "a_timeout_before_the_excel_pid_lists_new_excel_processes",
];

fn tests(args: &[String]) -> Result<bool, String> {
    let out = PathBuf::from(option(args, "--out").ok_or(USAGE)?);
    let shard = option(args, "--shard").unwrap_or_else(|| "1/1".into());
    let (index, count) = shard
        .split_once('/')
        .and_then(|(i, n)| Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?)))
        .filter(|(i, n)| *i >= 1 && i <= n)
        .ok_or(USAGE)?;
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    let mut weights = weights(&ws);
    if let Some(only) = option(args, "--only").filter(|only| !only.is_empty()) {
        let only: BTreeSet<&str> = only.split(',').collect();
        weights.retain(|name, _| only.contains(name.as_str()));
    }
    let packages = share(&weights, count).swap_remove(index - 1);
    if packages.is_empty() {
        return Err("no package of this workspace is left for this share".into());
    }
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
    if system() == EMULATED {
        test.args(OF_THE_MACHINE.iter().flat_map(|name| ["--skip", name]));
    }
    let (code, text) = check::run_watched(&ws.root, &mut test, &log, Some(QUIET))?;
    let mut states = check::states(&ws, &text);
    let mut report = String::new();

    let failed: Vec<Failure> =
        states.iter().filter(|(_, state)| *state == "FAILED").map(|(test, _)| test.clone()).collect();
    for failure in &failed {
        let mut why = reason(&text, &failure.name).to_owned();
        if failed.len() <= ALONE {
            let (code, again) = check::run_watched(&ws.root, &mut alone(failure, &packages)?, &log, Some(QUIET))?;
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
    for line in text.lines().filter(|line| line.starts_with("STUCK ")) {
        report += &format!("### Stuck\n\n```text\n{}\n```\n\n", cut(line, 2000));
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

/// The programs of `values`, built once, optimised and with the engine's own checks on.
struct Programs {
    root: PathBuf,
    folder: PathBuf,
    out: PathBuf,
    broken: Vec<String>,
}

const PROFILE: &str = "fuzz";
const PROGRAMS: [&str; 5] = ["xtask-harness", "workbook-cases", "model-drive", "calc-hosting-ffi", "dnacalc"];
/// The fuzzer's made cases; the same number and seed on every system.
const CASES: &str = "6000";
/// The models' sizes: the large ones take minutes each and show nothing that the others don't.
const SIZES: &str = "s,m";
/// What `values` works through, each in a table or a folder of its own.
const TOPICS: [(&str, fn(&mut Programs) -> Result<(), String>); 7] = [
    ("fuzzer", Programs::fuzzer),
    ("workbooks", Programs::workbooks),
    ("engine", Programs::engine),
    ("oracles", Programs::oracles),
    ("models", Programs::models),
    ("pages", Programs::pages),
    ("macros", Programs::macros),
];

fn hash(bytes: &[u8]) -> String {
    use std::hash::Hasher;
    #[allow(deprecated, reason = "the hash must be the same on every machine, which this one's fixed algorithm is")]
    let mut hasher = std::hash::SipHasher::new();
    hasher.write(bytes);
    format!("{:016x}", hasher.finish())
}

/// The leaves of `value` as `path<TAB>text`, without the members that say how long something took or where it lay.
fn leaves(path: &str, value: &Value, out: &mut String) {
    match value {
        Value::Object(members) => {
            for (name, value) in members {
                let passing = name.ends_with("_s") || name.contains("time") || name.contains("path") || name == "threads";
                if !passing {
                    leaves(&format!("{path}/{name}"), value, out);
                }
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                leaves(&format!("{path}/{index}"), value, out);
            }
        }
        _ => *out += &format!("{}\t{}\n", path.replace(['\t', '\n', '\r'], " "), value.to_string().replace('\t', " ")),
    }
}

/// The files below `dir` with one of `endings`, relative to it with `/`, in name order.
fn below(dir: &Path, endings: &[&str]) -> Vec<String> {
    fn walk(dir: &Path, at: &str, endings: &[&str], found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if at.is_empty() { name.clone() } else { format!("{at}/{name}") };
            if entry.path().is_dir() {
                walk(&entry.path(), &path, endings, found);
            } else if endings.iter().any(|ending| name.ends_with(ending)) {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, "", endings, &mut found);
    found.sort();
    found
}

impl Programs {
    fn program(&self, name: &str) -> Command {
        let mut command = Command::new(self.folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)));
        command.current_dir(&self.root);
        command
    }

    fn values(&self, topic: &str) -> PathBuf {
        self.out.join("values").join(format!("{topic}.tsv"))
    }

    /// A folder for what only this machine needs.
    fn work(&self, topic: &str) -> Result<PathBuf, String> {
        let folder = self.root.join("target/systems-work").join(topic);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(folder)
    }

    /// Runs a program whose exit code may be one of `good`; its output goes to the job's log only when it fails.
    fn run(&self, command: &mut Command, good: &[i32]) -> Result<String, String> {
        let out = cargo::output(command)?;
        let said = format!("{}{}", cargo::text(&out.stdout), cargo::text(&out.stderr));
        if out.status.code().is_some_and(|code| good.contains(&code)) {
            return Ok(cargo::text(&out.stdout));
        }
        let words = cargo::argv(command);
        let name = Path::new(&words[0]).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Err(format!("{name} {} ended with {}\n{}", words[1..].join(" "), out.status, check::tail(&said, 40)))
    }

    /// The workbooks of this repository, all of them public already.
    fn books(&self) -> Result<Vec<String>, String> {
        let list = cargo::git(&self.root, &["ls-files", "-z", "*.xlsx", "*.xlsm", "*.xlsb", "*.xls", "*.xltx", "*.xltm", "*.xlam"])?;
        Ok(list.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect())
    }

    fn fuzzer(&mut self) -> Result<(), String> {
        let cases = self.root.join("tools/workbook-cases/cases");
        let mut command = self.program("workbook-fuzz");
        command.arg("values").args(below(&cases, &[".json"]).iter().map(|name| cases.join(name)));
        command.args(["--count", CASES, "--out"]).arg(self.values("fuzzer"));
        self.run(&mut command, &[0]).map(|_| ())
    }

    fn workbooks(&mut self) -> Result<(), String> {
        let books = self.books()?;
        let list = self.work("workbooks")?.join("list.txt");
        write(&list, &books.join("\n"))?;
        let out = self.values("workbooks");
        let begun = |text: &str| text.lines().filter(|line| line.ends_with("/begun\t-")).count();
        let mut from = 0;
        // A workbook that ends the process, such as by an overflowing stack, is one line of the result.
        while from < books.len() {
            let mut command = self.program("workbook-fuzz");
            command.arg("books").arg(&list).args(["--from", &from.to_string(), "--out"]).arg(&out);
            let ended = self.run(&mut command, &[0]);
            let mut text = fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let read = begun(&text);
            if let Err(why) = ended {
                if read <= from {
                    return Err(why);
                }
                println!("SYSTEMS {} ended the process: {}", books[read - 1], cut(&why, 600));
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                write(&out, &format!("{text}{}/ends\tthe process\n", books[read - 1]))?;
            } else if read != books.len() {
                return Err(format!("{read} of {} workbooks were read", books.len()));
            }
            from = read;
        }
        Ok(())
    }

    /// Every JSON file below `dir` as leaves in one table.
    fn documents(&self, topic: &str, dir: &Path, names: &[&str]) -> Result<(), String> {
        let mut text = String::new();
        for name in below(dir, names) {
            let path = dir.join(&name);
            let document = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let document = serde_json::from_slice(&document).map_err(|e| format!("{}: {e}", path.display()))?;
            leaves(&name, &document, &mut text);
        }
        if text.is_empty() {
            return Err(format!("{topic} wrote nothing"));
        }
        write(&self.values(topic), &text)
    }

    fn engine(&mut self) -> Result<(), String> {
        let work = self.work("engine")?;
        self.run(self.program("xtask-harness").args(["scenario", "--out"]).arg(&work), &[0])?;
        self.documents("engine", &work, &[".json"])
    }

    fn oracles(&mut self) -> Result<(), String> {
        let work = self.work("oracles")?;
        self.run(self.program("xtask-harness").args(["corpus", "--oracle", "--no-capture", "--out"]).arg(&work), &[0])?;
        self.documents("oracles", &work.join("workbooks"), &["report.json"])
    }

    fn models(&mut self) -> Result<(), String> {
        let work = self.work("models")?;
        self.run(self.program("xtask-harness").args(["bench", "--models", "--sizes", SIZES, "--save"]).arg(&work), &[0])?;
        // The files themselves are to be the same too.
        let mut made = String::new();
        for name in below(&work, &["x", "m"]) {
            made += &format!("{name}\t{}\n", hash(&fs::read(work.join(&name)).map_err(|e| e.to_string())?));
        }
        write(&self.values("models"), &made)?;
        let library = format!("{}dnacalc{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        let answers = self.out.join("files/models");
        for route in ["lib", "model"] {
            let out = answers.join(route);
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            self.run(
                self.program("model-drive").arg("run").arg(&work).args(["--route", route, "--repeat", "2", "--processor", "3"])
                    .arg("--library").arg(self.folder.join(&library)).arg("--out").arg(&out),
                &[0],
            )?;
            for name in below(&out, &[".times.json"]) {
                let _ = fs::remove_file(out.join(name));
            }
        }
        Ok(())
    }

    /// Pages as pictures, of the workbooks with charts, shapes, styles and controls.
    fn pages(&mut self) -> Result<(), String> {
        let out = self.out.join("files/pages");
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let mut said = String::new();
        for book in self.books()?.iter().filter(|book| PRINTED.iter().any(|folder| book.starts_with(folder))) {
            let name = book.replace('/', "~");
            for (ending, size) in [("pdf", &[] as &[&str]), ("png", &["--dpi", "96"])] {
                let printed = self.run(
                    self.program("dnacalc").env("DNACALC_OWN_FONTS", "1").args(["print", book]).args(size).arg("--out").arg(out.join(format!("{name}.{ending}"))),
                    &[0],
                );
                if let Err(why) = printed {
                    said += &format!("{book}/{ending}\t{}\n", check::tail(&why, 1).replace('\t', " "));
                }
            }
        }
        write(&self.values("pages"), &said)
    }

    /// Every public macro of the repository's workbooks, compiled on Intel and AMD, by the interpreter on ARM: the answers are the same.
    fn macros(&mut self) -> Result<(), String> {
        let mut text = String::new();
        for book in self.books()?.iter().filter(|book| book.ends_with(".xlsm") && !book.contains("excel-calc-probes") && !BY_THE_CLOCK.iter().any(|name| book.ends_with(name))) {
            let mut command = self.program("dnacalc");
            command.args(["run", book, "--all", "--fixtures", "--json", "--macro-level", "guarded", "--steps", "2000000"]);
            match self.run(&mut command, &[0, 1, 2]) {
                Ok(said) => match serde_json::from_str::<Value>(&said) {
                    Ok(mut document) => {
                        if let Some(calls) = document["invocations"].as_array_mut() {
                            calls.retain(|call| !CHANCE.iter().any(|name| call["entry"] == *name));
                        }
                        if let Some(macros) = document["macros"].as_object_mut() {
                            macros.remove("engine");
                        }
                        leaves(book, &document, &mut text);
                    }
                    Err(_) => text += &format!("{book}\t{}\n", check::tail(&said, 1).replace('\t', " ")),
                },
                Err(why) => text += &format!("{book}/ends\t{}\n", check::tail(&why, 1).replace('\t', " ")),
            }
        }
        write(&self.values("macros"), &text)
    }
}

/// Macros that answer differently each time.
const CHANCE: [&str; 1] = ["WebHelpers.CreateNonce"];

/// Workbooks whose macro waits by the clock: how many steps that takes, and so whether the limit of steps stops it, depends on the
/// machine's speed (an Intel Mac finished it, 2 January 2027).
const BY_THE_CLOCK: [&str; 1] = ["/macro-slow.xlsm"];
/// The folders whose workbooks `pages` prints.
const PRINTED: [&str; 3] = ["crates/calc-doc/tests/fixtures/drawing/", "crates/calc-host/tests/fixtures/ui", "apps/dna-calc-preview/tests/fixtures/"];

fn values(args: &[String]) -> Result<bool, String> {
    let out = std::path::absolute(option(args, "--out").ok_or(USAGE)?).map_err(|e| e.to_string())?;
    let only = option(args, "--only");
    let only: Option<Vec<&str>> = only.as_deref().map(|text| text.split(',').collect());
    if let Some(name) = only.iter().flatten().find(|name| TOPICS.iter().all(|topic| topic.0 != **name)) {
        return Err(format!("{name:?} is no topic; there are {}", TOPICS.map(|topic| topic.0).join(", ")));
    }
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    fs::create_dir_all(out.join("values")).map_err(|e| e.to_string())?;
    // The library and the program `dnacalc` both write dnacalc.pdb on Windows, and side by side one of them fails to.
    let (libraries, others): (Vec<&str>, Vec<&str>) = PROGRAMS.iter().partition(|package| **package == "calc-hosting-ffi");
    let (mut code, mut said) = (Some(0), String::new());
    for packages in [others, libraries] {
        let mut build = Command::new(cargo::cargo_program());
        build.args(["build", "--locked", "--profile", PROFILE]);
        for package in packages {
            build.args(["-p", package]);
        }
        if code == Some(0) {
            (code, said) = check::run_logged(&ws.root, &mut build, &out.join("build.log"))?;
        }
    }
    let mut programs = Programs { root: ws.root.clone(), folder: ws.target_dir().join(PROFILE), out: out.clone(), broken: Vec::new() };
    if code == Some(0) {
        for (name, topic) in TOPICS.iter().filter(|topic| only.as_ref().is_none_or(|only| only.contains(&topic.0))) {
            let started = std::time::Instant::now();
            let done = topic(&mut programs);
            println!("SYSTEMS {} {name}: {} s", system(), started.elapsed().as_secs());
            if let Err(why) = done {
                println!("{why}");
                programs.broken.push(format!("{name}: {}", cut(&why, 1500)));
            }
        }
    } else {
        programs.broken.push("the programs do not compile".into());
        // Warnings of what was still being compiled follow the error.
        let error = said.find("\nerror").map_or("", |at| &said[at..]);
        println!("{}\n{}", cut(error, 6000), check::tail(&said, 40));
    }
    write(&out.join("system.json"), &json!({"system": system(), "broken": programs.broken}).to_string())?;
    Ok(programs.broken.is_empty())
}

/// What one system left: its tests by name, its values by topic and key, and what broke.
#[derive(Debug, Default)]
struct Left {
    tests: BTreeMap<String, String>,
    values: BTreeMap<String, BTreeMap<String, String>>,
    /// Where each file of `files/` lies, which `values` has by its hash.
    files: BTreeMap<String, PathBuf>,
    broken: Vec<String>,
}

/// The lines of a file by their keys. A key that comes again is numbered, so that no line is lost.
fn table(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (mut lines, mut seen) = (BTreeMap::new(), BTreeMap::<&str, usize>::new());
    for (key, value) in text.lines().filter_map(|line| line.rsplit_once('\t')) {
        let times = seen.entry(key).or_default();
        *times += 1;
        let key = if *times == 1 { key.to_owned() } else { format!("{key} ({times})") };
        lines.insert(key, value.to_owned());
    }
    Ok(lines)
}

fn read(dir: &Path) -> Result<BTreeMap<String, Left>, String> {
    let mut systems = BTreeMap::<String, Left>::new();
    let folders = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().map(|entry| entry.path());
    // GitHub puts the files of a single job beside each other and not in a folder of their own.
    for folder in folders.chain([dir.to_owned()]) {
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
        for name in below(&folder.join("files"), &[""]) {
            let path = folder.join("files").join(&name);
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let topic = name.split('/').next().unwrap_or_default();
            left.values.entry(format!("{topic}, files")).or_default().insert(name.clone(), hash(&bytes));
            left.files.insert(name, path);
        }
    }
    Ok(systems)
}

/// The first line in which two files differ, or how long they are when they are no text.
fn first_difference(theirs: &Path, ours: &Path) -> (String, String) {
    let read = |path: &Path| fs::read(path).unwrap_or_default();
    let (theirs, ours) = (read(theirs), read(ours));
    let (Ok(a), Ok(b)) = (std::str::from_utf8(&theirs), std::str::from_utf8(&ours)) else {
        return (format!("{} bytes", theirs.len()), format!("{} bytes", ours.len()));
    };
    let (mut a, mut b) = (a.lines(), b.lines());
    for number in 1.. {
        let (theirs, ours) = (a.next(), b.next());
        if theirs != ours || theirs.is_none() {
            let line = |line: Option<&str>| format!("line {number}: {}", cut(line.unwrap_or("(none)"), 150).replace('\t', " "));
            return (line(theirs), line(ours));
        }
    }
    unreachable!("a file has an end")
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
                let files = systems.get(REFERENCE).and_then(|left| left.files.get(*key)).zip(left.files.get(*key));
                let (theirs, ours) = match files {
                    Some((theirs, ours)) if topic.ends_with(", files") => first_difference(theirs, ours),
                    _ => (shown(theirs), shown(ours)),
                };
                let line = format!("{topic}\t{name}\t{key}\t{theirs}\t{ours}");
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
    fn a_key_that_comes_twice_is_compared_twice() {
        let at = std::env::temp_dir().join(format!("systems-twice-{}.tsv", std::process::id()));
        let left = |lines: &str| {
            fs::write(&at, lines).unwrap();
            Left { values: BTreeMap::from([("cells".to_owned(), table(&at).unwrap())]), ..Left::default() }
        };
        let mut systems = BTreeMap::from([(REFERENCE.to_owned(), left("a/B1\t16\na/B1\t28\n"))]);
        for (lines, passed, differences) in [
            ("a/B1\t16\na/B1\t28\n", true, ""),
            ("a/B1\t19\na/B1\t28\n", false, "cells\tmac-arm64\ta/B1\t16\t19\n"),
            ("a/B1\t16\n", false, "cells\tmac-arm64\ta/B1 (2)\t28\t(none)\n"),
        ] {
            systems.insert("mac-arm64".into(), left(lines));
            let (_, found, result) = judge(&systems);
            assert_eq!((found.as_str(), &result["passed"]), (differences, &json!(passed)));
        }
        fs::remove_file(&at).unwrap();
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
    fn a_test_run_again_keeps_the_packages_of_its_share() {
        let test = Failure { package: "b".into(), target: "lib".into(), name: "x::y".into() };
        let command = alone(&test, &BTreeSet::from(["a".to_owned(), "b".to_owned()])).unwrap();
        let words: Vec<_> = command.get_args().map(|word| word.to_str().unwrap()).collect();
        let from = words.iter().position(|word| *word == "-p").unwrap();
        assert_eq!(words[from..], ["-p", "b", "--lib", "-p", "a", "--", "--exact", "x::y", "--show-output"]);
    }

    #[test]
    fn the_reason_of_a_failure_ends_where_the_next_begins() {
        let text = "---- a::b stdout ----\nleft: 1\n\n---- c stdout ----\nother\n\nfailures:\n";
        assert_eq!(reason(text, "a::b"), "left: 1");
        assert_eq!(reason(text, "c"), "other");
        assert_eq!(reason("---- a stdout ----\nlong\nthread 'a' (1) panicked at x.rs:1:2:\nno\n", "a"), "thread 'a' (1) panicked at x.rs:1:2:\nno");
    }
}
