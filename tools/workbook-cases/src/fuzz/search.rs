//! The search: worker processes that make, check, keep and shrink cases, and the process that watches them.

use super::case::{Case, shape};
use super::cuts::CaseCuts;
use super::make::{arms, make};
use super::properties::{Checked, Failure, Property, check, quiet_panics};
use super::read_case;
use crate::scenario::{DEFAULT_ROOT, Standing};
use serde_json::{Value, json};
use smart_fuzz::shrink::minimize;
use smart_fuzz::{Arms, Corpus, Finding, Findings, Observation, Rng, cover, hash64};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// A case that is still being checked after this long is stuck. A shrink writes each case it tries, so this
/// is the time of one case.
const STUCK: Duration = Duration::from_secs(60);
/// The most cases a shrink tries, and for how long.
const SHRINK_TRIES: usize = 4_000;
const SHRINK_TIME: Duration = Duration::from_secs(20);
/// How long a try in a process of its own may take.
const LONGEST_TRY: Duration = Duration::from_secs(10);
/// A corpus case larger than this is not read: it would cost what a hundred small ones do.
const LARGEST_CASE: usize = 150;

pub(crate) struct Plan {
    pub seconds: u64,
    pub jobs: u64,
    pub seed: u64,
    pub out: PathBuf,
    pub corpus: Vec<PathBuf>,
}

pub(crate) struct Worker {
    pub index: u64,
    pub seconds: u64,
    pub seed: u64,
    pub out: PathBuf,
    pub corpus: Vec<PathBuf>,
}

/// The faults with a bead: `signature<TAB>bead`. They are counted and not reported as new.
pub(crate) fn known() -> BTreeMap<String, String> {
    include_str!("../../known.tsv")
        .lines()
        .filter(|line| !line.starts_with("# "))
        .filter_map(|line| line.split_once('\t'))
        .map(|(signature, bead)| (signature.to_owned(), bead.to_owned()))
        .collect()
}

/// The line of [`known`] that a signature belongs to.
pub(crate) fn known_as<'a>(
    known: &'a BTreeMap<String, String>,
    signature: &str,
) -> Option<(&'a str, &'a str)> {
    known
        .iter()
        .find(|(held, _)| match held.strip_suffix('*') {
            Some(start) => signature.starts_with(start),
            None => *held == signature,
        })
        .map(|(held, bead)| (held.as_str(), bead.as_str()))
}

/// What tells a shrunk case's fault from others: the property and how it failed. A message says by itself
/// what went wrong; a wrong value does not, so there the steps and the kinds of formula it takes count too.
pub(crate) fn signature(case: &Case, failure: &Failure) -> String {
    let (property, kind) = (failure.property.name(), &failure.kind);
    if [
        "no run",
        "calculation",
        "refused:",
        "refused one way:",
        "for no reason Excel has:",
        "panic",
        "died",
    ]
    .iter()
    .any(|said| kind.starts_with(said))
    {
        return format!("{property} | {kind}");
    }
    let steps: BTreeSet<&str> = case
        .steps
        .iter()
        .filter_map(|step| step[0].as_str())
        .collect();
    let shapes: BTreeSet<String> = case.formulas().map(shape).collect();
    let steps = steps.into_iter().collect::<Vec<_>>().join(" ");
    let shapes = shapes.into_iter().collect::<Vec<_>>().join(" ");
    format!("{property} | {kind} | {steps} | {shapes}")
}

/// Makes a failing case small. What fails must stay the same property and, for a panic or a refusal, the
/// same place; the value that is wrong may change its type on the way.
pub(crate) fn shrink(case: Case, failure: Failure) -> (Case, Failure) {
    let coarse = |failure: &Failure| {
        let kind = failure
            .kind
            .split(' ')
            .next()
            .unwrap_or_default()
            .to_owned();
        if kind == "panic" {
            failure.kind.clone()
        } else {
            kind
        }
    };
    let wanted = coarse(&failure);
    let began = Instant::now();
    let mut last = failure;
    let property = last.property;
    let small = minimize(CaseCuts, case, SHRINK_TRIES, |case| {
        if began.elapsed() > SHRINK_TIME {
            return false;
        }
        note_current(case, property);
        let found = check(case, &[property])
            .failures
            .into_iter()
            .find(|f| f.property == property && coarse(f) == wanted);
        let fails = found.is_some();
        if let Some(found) = found {
            last = found;
        }
        fails
    });
    (small, last)
}

/// How a case ends the process that checks it, or `None` when it does not.
fn ends_process(program: &Path, folder: &Path, case: &Case) -> Option<String> {
    let path = folder.join("trying.json");
    fs::write(&path, case.to_json("trying", "").to_string()).ok()?;
    let quiet = std::process::Stdio::null;
    let mut child = Command::new(program)
        .arg("check")
        .arg(&path)
        .stdout(quiet())
        .stderr(quiet())
        .spawn()
        .ok()?;
    let began = Instant::now();
    loop {
        match child.try_wait().ok()? {
            // The command itself ends with 0, 1 or 2.
            Some(status) => {
                return status
                    .code()
                    .is_none_or(|code| code > 2)
                    .then(|| format!("died: {status}"));
            }
            None if began.elapsed() > LONGEST_TRY => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// Makes a case small that ends its process, trying each smaller case in a process of its own. Without a
/// result when the case ends no process by itself.
pub(crate) fn shrink_outside(program: &Path, folder: &Path, case: Case) -> Option<(Case, Failure)> {
    let kind = ends_process(program, folder, &case)?;
    let began = Instant::now();
    let small = minimize(CaseCuts, case, SHRINK_TRIES, |case| {
        began.elapsed() < SHRINK_TIME
            && ends_process(program, folder, case).is_some_and(|how| how == kind)
    });
    let _ = fs::remove_file(folder.join("trying.json"));
    let detail = format!("checking this case ends the process ({kind})");
    Some((
        small,
        Failure {
            property: Property::Sound,
            kind,
            detail,
        },
    ))
}

/// A finding's file: the shrunk case, with what fails.
pub(crate) fn document(case: &Case, failure: &Failure, seed: u64, arm: &str) -> String {
    let signature = signature(case, failure);
    let name = format!("fuzz-{:016x}", hash64(signature.as_bytes()));
    let mut out = case.to_json(&name, &failure.detail);
    let finding = Finding {
        format: smart_fuzz::finding::FORMAT.to_owned(),
        fuzzer: "workbooks".to_owned(),
        property: failure.property.name().to_owned(),
        signature,
        case: name,
        detail: failure.detail.clone(),
        engine: option_env!("DNACALC_COMMIT").unwrap_or_default().to_owned(),
        seed,
        arm: arm.to_owned(),
        ..Finding::default()
    };
    out["fuzz"] = serde_json::to_value(finding).expect("plain data");
    serde_json::to_string_pretty(&out).expect("plain data") + "\n"
}

thread_local! {
    static CURRENT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Writes the case being checked, for the watching process to find when this one dies or hangs.
fn note_current(case: &Case, property: Property) {
    CURRENT.with(|path| {
        if let Some(path) = &*path.borrow() {
            let mut text = case.to_json("current", "");
            text["fuzz"] = json!({"property": property.name()});
            let _ = fs::write(path, text.to_string());
        }
    });
}

/// What a case showed, apart from the code it reached: which steps did what, and what each kind of formula gave.
fn behaviours(case: &Case, checked: &Checked) -> Vec<u64> {
    let mut out = Vec::new();
    let mut add = |text: String| out.push(hash64(text.as_bytes()) | 1 << 63);
    let mut before = String::new();
    for (k, state) in checked.states.iter().enumerate() {
        let op = k
            .checked_sub(1)
            .and_then(|k| case.steps[k][0].as_str())
            .unwrap_or("build");
        let recalculated: usize = state
            .book
            .sheets
            .iter()
            .flat_map(|s| s.cells.values())
            .filter(|c| c.recalculated)
            .count();
        let size = recalculated.checked_ilog2().unwrap_or(0);
        add(format!(
            "{op} {:?} {size} {} {}",
            state.refused, state.book.manual, state.circular
        ));
        add(format!("{before} then {op}"));
        before = op.to_owned();
        for cell in state
            .book
            .sheets
            .iter()
            .flat_map(|sheet| sheet.cells.values())
        {
            let Some(formula) = &cell.formula else {
                continue;
            };
            let value = cell.value.as_deref().unwrap_or("none");
            let class = if value.starts_with("e:") {
                value
            } else {
                &value[..1]
            };
            let standing = match &cell.standing {
                Standing::Refused(why) => why.clone(),
                other => format!("{:?}", std::mem::discriminant(other)),
            };
            add(format!(
                "{} {class} {standing} {}",
                shape(formula),
                cell.spill.is_some()
            ));
        }
    }
    out
}

fn cases_in(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|kind| kind == "json")
                && path
                    .file_name()
                    .is_none_or(|name| name != "excel.json" && name != "summary.json")
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

struct Search {
    worker: Worker,
    corpus: Corpus<Case>,
    findings: Findings,
    known: BTreeMap<String, String>,
    /// How often each unshrunk kind of failure came up.
    raw: BTreeMap<String, u64>,
    read: BTreeSet<PathBuf>,
    refusals: BTreeMap<String, u64>,
    cases: u64,
    compared: u64,
    skipped: u64,
    /// Cases too slow to check every property of.
    slow: u64,
}

impl Search {
    /// Checks one case; the new findings and new behaviours it gave.
    fn one(&mut self, case: Case, arm: &str, keep: bool) -> (u64, u64) {
        note_current(&case, Property::Sound);
        cover::clear();
        let checked = check(&case, &Property::ALL);
        self.slow += u64::from(checked.slow);
        let mut shown = behaviours(&case, &checked);
        // How often a place was reached is left out: in an engine this large nearly every case would be new by some
        // count, and the corpus would keep them all.
        shown.extend(cover::reached().into_iter().map(cover::place));
        self.cases += 1;
        self.compared += checked.compared as u64;
        self.skipped += checked.skipped as u64;
        for state in &checked.states {
            for cell in state
                .book
                .sheets
                .iter()
                .flat_map(|sheet| sheet.cells.values())
            {
                if let Standing::Refused(why) = &cell.standing {
                    *self.refusals.entry(why.clone()).or_insert(0) += 1;
                }
            }
        }
        let mut new = 0;
        for failure in checked.failures {
            let raw = format!("{} {}", failure.property.name(), failure.kind);
            let count = self.raw.entry(raw).or_insert(0);
            *count += 1;
            // One kind can be many faults, so it is looked at again, ever more rarely.
            if !count.is_power_of_two() {
                continue;
            }
            let (small, failure) = shrink(case.clone(), failure);
            let signature = signature(&small, &failure);
            let known = known_as(&self.known, &signature);
            let first = self
                .findings
                .see(known.map_or(&signature, |(held, _)| held));
            if first && known.is_none() {
                new += 1;
                let text = document(&small, &failure, self.worker.seed, arm);
                let name = hash64(signature.as_bytes());
                let _ = fs::write(
                    self.worker.out.join(format!("findings/{name:016x}.json")),
                    text,
                );
            }
        }
        let name = hash64(case.to_json("", "").to_string().as_bytes());
        let text = keep.then(|| {
            case.to_json(&format!("corpus-{name:016x}"), arm)
                .to_string()
        });
        let fresh = self.corpus.offer(case, shown);
        if let Some(text) = text.filter(|_| fresh > 0) {
            let path = self.worker.out.join(format!("corpus/{name:016x}.json"));
            let _ = fs::write(&path, text);
            self.read.insert(path);
        }
        (new, fresh as u64)
    }

    /// Takes in cases that others kept, for at most `time`.
    fn take_in(&mut self, folders: &[PathBuf], time: Duration) {
        let began = Instant::now();
        let mut rng = Rng::tagged(self.worker.seed, "order");
        let mut paths: Vec<PathBuf> = folders
            .iter()
            .flat_map(|folder| cases_in(folder))
            .filter(|path| !self.read.contains(path))
            .collect();
        while began.elapsed() < time && !paths.is_empty() {
            let path = paths.swap_remove(rng.below(paths.len()));
            if let Ok(case) = read_case(&path.to_string_lossy())
                && case.cell_count() <= LARGEST_CASE
            {
                self.one(case, "corpus", false);
            }
            self.read.insert(path);
        }
    }

    fn status(&self, seconds: f64) -> Value {
        let findings: BTreeMap<&str, Value> = self
            .findings
            .iter()
            .filter(|(_, count)| *count > 0)
            .map(|(signature, count)| {
                (
                    signature,
                    json!({"seen": count, "bead": self.known.get(signature)}),
                )
            })
            .collect();
        json!({
            "seconds": seconds, "cases": self.cases, "comparisons": self.compared, "left_out": self.skipped, "slow": self.slow,
            "kept": self.corpus.len(), "behaviours": self.corpus.behaviours(), "coverage": cover::places() > 0,
            "failures": self.raw, "findings": findings, "refusals": self.refusals,
        })
    }
}

/// One worker process.
pub(crate) fn work(worker: &Worker) -> Result<bool, String> {
    quiet_panics();
    let Worker {
        index,
        seconds,
        seed,
        out,
        corpus,
    } = worker;
    CURRENT.with(|path| *path.borrow_mut() = Some(out.join(format!("current-{index}.json"))));
    let worker = Worker {
        index: *index,
        seconds: *seconds,
        seed: *seed,
        out: out.clone(),
        corpus: corpus.clone(),
    };
    let mut search = Search {
        worker,
        corpus: Corpus::default(),
        findings: Findings::default(),
        known: known(),
        raw: BTreeMap::new(),
        read: BTreeSet::new(),
        refusals: BTreeMap::new(),
        cases: 0,
        compared: 0,
        skipped: 0,
        slow: 0,
    };
    let mut learned = Arms::default();
    arms().iter().for_each(|arm| learned.declare(arm));
    let arms_path = out.join(format!("arms/{index}.txt"));
    if let Ok(text) = fs::read_to_string(&arms_path) {
        learned.load(&text)?;
    }
    let began = Instant::now();
    let end = Duration::from_secs(*seconds);
    let shared = out.join("corpus");
    let folders: Vec<PathBuf> = std::iter::once(shared.clone())
        .chain(corpus.iter().cloned())
        .collect();
    search.take_in(&folders, end / 5);
    let status_path = out.join(format!("status-{index}.json"));
    let mut rng = Rng::tagged(*seed, "search");
    while began.elapsed() < end {
        for (arm, count) in learned.next(64) {
            let started = Instant::now();
            let mut seen = Observation::default();
            for _ in 0..count {
                let mut own = Rng::from_seed(rng.next_u64());
                let held = search
                    .corpus
                    .pick(&mut own)
                    .cloned()
                    .zip(search.corpus.any(&mut own).cloned());
                let case = make(
                    &arm,
                    held.as_ref().map(|(case, other)| (case, other)),
                    &mut own,
                );
                let (findings, behaviours) = search.one(case, &arm, true);
                seen.cases += 1;
                seen.findings += findings;
                seen.behaviours += behaviours;
                if began.elapsed() > end {
                    break;
                }
            }
            seen.seconds = started.elapsed().as_secs_f64();
            learned.observe(&arm, seen);
        }
        search.take_in(std::slice::from_ref(&shared), end / 20);
        let status = search.status(began.elapsed().as_secs_f64());
        fs::write(
            &status_path,
            serde_json::to_string_pretty(&status).expect("plain data"),
        )
        .and_then(|()| fs::write(&arms_path, learned.to_text()))
        .map_err(|error| format!("{}: {error}", out.display()))?;
    }
    let _ = fs::remove_file(out.join(format!("current-{index}.json")));
    Ok(true)
}

struct Watched {
    index: u64,
    child: Child,
    /// The time its current case was last written.
    moved: Instant,
    stamp: Option<std::time::SystemTime>,
}

/// Starts the workers, turns the death or the hanging of one into a finding and starts another in its place,
/// and reports. Whether nothing new was found.
pub(crate) fn run(plan: &Plan) -> Result<bool, String> {
    let error = |error: std::io::Error| format!("{}: {error}", plan.out.display());
    for folder in ["corpus", "arms", "findings"] {
        fs::create_dir_all(plan.out.join(folder)).map_err(error)?;
    }
    let program = std::env::current_exe().map_err(error)?;
    let engine = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(DEFAULT_ROOT);
    let began = Instant::now();
    let end = Duration::from_secs(plan.seconds);
    let start = |index: u64, life: u64| -> Result<Watched, String> {
        let left = end.saturating_sub(began.elapsed()).as_secs().max(1);
        // Runs with seeds side by side share no worker.
        let seed =
            (plan.seed.wrapping_mul(1_000).wrapping_add(index)).wrapping_add(life * 1_000_003);
        let mut command = Command::new(&program);
        command.args([
            "worker",
            "--index",
            &index.to_string(),
            "--seconds",
            &left.to_string(),
        ]);
        command
            .args(["--seed", &seed.to_string(), "--out"])
            .arg(&plan.out);
        for folder in plan.corpus.iter().chain([&engine]) {
            command.arg("--corpus").arg(folder);
        }
        let child = command
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(error)?;
        Ok(Watched {
            index,
            child,
            moved: Instant::now(),
            stamp: None,
        })
    };
    let mut workers = (0..plan.jobs.max(1))
        .map(|index| start(index, 0))
        .collect::<Result<Vec<_>, _>>()?;
    let mut lives = 0;
    let mut dead: BTreeMap<String, u64> = BTreeMap::new();
    while !workers.is_empty() {
        std::thread::sleep(Duration::from_millis(200));
        let mut kept = Vec::new();
        for mut worker in workers {
            let current = plan.out.join(format!("current-{}.json", worker.index));
            let stamp = fs::metadata(&current).and_then(|data| data.modified()).ok();
            if stamp != worker.stamp {
                (worker.stamp, worker.moved) = (stamp, Instant::now());
            }
            let ended = worker.child.try_wait().map_err(error)?;
            let how = match ended {
                Some(status) if status.success() => continue,
                Some(status) => format!("died: {status}"),
                None if worker.moved.elapsed() > STUCK => {
                    let _ = worker.child.kill();
                    let _ = worker.child.wait();
                    "stuck".to_owned()
                }
                None => {
                    kept.push(worker);
                    continue;
                }
            };
            if let Ok(text) = fs::read_to_string(&current) {
                let name = hash64(text.as_bytes());
                let kind = how.split(':').next().unwrap_or_default();
                fs::write(
                    plan.out.join(format!("findings/{kind}-{name:016x}.json")),
                    text,
                )
                .map_err(error)?;
            }
            *dead.entry(how).or_insert(0) += 1;
            lives += 1;
            if began.elapsed() + Duration::from_secs(2) < end {
                kept.push(start(worker.index, lives)?);
            }
        }
        workers = kept;
    }
    let ended = fs::read_dir(plan.out.join("findings"))
        .map_err(error)?
        .flatten();
    for path in ended
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().contains("died-"))
    {
        let Some((small, failure)) = read_case(&path.to_string_lossy())
            .ok()
            .and_then(|case| shrink_outside(&program, &plan.out, case))
        else {
            continue;
        };
        let name = hash64(signature(&small, &failure).as_bytes());
        fs::write(
            plan.out.join(format!("findings/{name:016x}.json")),
            document(&small, &failure, plan.seed, ""),
        )
        .and_then(|()| fs::remove_file(&path))
        .map_err(error)?;
    }
    report(plan, &dead)
}

/// Writes the cases that between them show the most, as engine scenarios for Excel to answer
/// (`tools/excel-session/scenario-job.ps1`); `cargo xtask scenario --root` then judges them.
pub(crate) fn questions(folders: &[PathBuf], count: usize, out: &Path) -> Result<bool, String> {
    quiet_panics();
    let mut held: Vec<(Case, BTreeSet<u64>)> = Vec::new();
    for path in folders.iter().flat_map(|folder| cases_in(folder)) {
        let Ok(case) = read_case(&path.to_string_lossy()) else {
            continue;
        };
        let unasked =
            |step: &Vec<Value>| step[0].as_str().is_some_and(crate::scenario::only_fuzzed);
        if case.cell_count() > LARGEST_CASE || case.steps.iter().any(unasked) {
            continue;
        }
        let checked = check(&case, &[Property::Sound]);
        // What depends on the way there is no question about the answer.
        let settled = checked
            .states
            .iter()
            .all(|state| !state.circular && state.trouble.is_none());
        if settled && checked.failures.is_empty() {
            let shown = behaviours(&case, &checked).into_iter().collect();
            held.push((case, shown));
        }
    }
    let mut asked = 0;
    while asked < count {
        let Some(best) = (0..held.len()).max_by_key(|index| held[*index].1.len()) else {
            break;
        };
        let (case, shown) = held.swap_remove(best);
        if shown.is_empty() {
            break;
        }
        held.iter_mut()
            .for_each(|(_, others)| others.retain(|one| !shown.contains(one)));
        let name = format!(
            "fuzz-{:016x}",
            hash64(case.to_json("", "").to_string().as_bytes())
        );
        let folder = out.join(&name);
        let text =
            serde_json::to_string_pretty(&case.to_json(&name, "made by the workbook fuzzer"))
                .expect("plain data");
        fs::create_dir_all(&folder)
            .and_then(|()| fs::write(folder.join("scenario.json"), text + "\n"))
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        asked += 1;
    }
    println!("{asked} cases for Excel in {}", out.display());
    Ok(true)
}

/// Adds the workers' counts up and prints them.
fn report(plan: &Plan, dead: &BTreeMap<String, u64>) -> Result<bool, String> {
    let mut totals: BTreeMap<&str, u64> = BTreeMap::new();
    let mut findings: BTreeMap<String, (u64, Option<String>)> = BTreeMap::new();
    let mut refusals: BTreeMap<String, u64> = BTreeMap::new();
    let mut coverage = false;
    for index in 0..plan.jobs.max(1) {
        let Ok(text) = fs::read_to_string(plan.out.join(format!("status-{index}.json"))) else {
            continue;
        };
        let status: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        coverage |= status["coverage"] == true;
        for name in [
            "cases",
            "comparisons",
            "left_out",
            "slow",
            "kept",
            "behaviours",
        ] {
            *totals.entry(name).or_insert(0) += status[name].as_u64().unwrap_or(0);
        }
        for (signature, seen) in status["findings"].as_object().into_iter().flatten() {
            let entry = findings.entry(signature.clone()).or_default();
            entry.0 += seen["seen"].as_u64().unwrap_or(0);
            entry.1 = seen["bead"].as_str().map(str::to_owned);
        }
        for (why, count) in status["refusals"].as_object().into_iter().flatten() {
            *refusals.entry(why.clone()).or_insert(0) += count.as_u64().unwrap_or(0);
        }
    }
    let how = if coverage { "with" } else { "without" };
    println!(
        "workbook-fuzz: {} s, {} workers, seed {}, {how} code coverage",
        plan.seconds, plan.jobs, plan.seed
    );
    for (name, count) in &totals {
        println!("  {name}: {count}");
    }
    let mut refused: Vec<_> = refusals.into_iter().collect();
    refused.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    println!("  formulas DNA Calc does not model, by reason (cells over all states):");
    for (why, count) in refused.iter().take(12) {
        println!("    {count:>8}  {why}");
    }
    for (how, count) in dead {
        println!("  {count} workers {how}");
    }
    let new = findings.values().filter(|(_, bead)| bead.is_none()).count();
    println!(
        "  findings: {} ({new} without a bead), in {}",
        findings.len(),
        plan.out.join("findings").display()
    );
    for (signature, (seen, bead)) in &findings {
        println!(
            "    {seen:>4}  {}  {signature}",
            bead.as_deref().unwrap_or("new")
        );
    }
    Ok(new == 0 && dead.is_empty())
}
