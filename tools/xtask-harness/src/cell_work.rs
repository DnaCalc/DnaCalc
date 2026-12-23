//! `cargo xtask cells work FOLDER FUNCTION`: takes one function from questions to a landed repair
//! (dc-zqans). It has six steps, and `FOLDER/FUNCTION.json` always says which one is next:
//!
//! | Step | What it does |
//! |---|---|
//! | ask | Puts each waiting question to Excel in a workbook of its own ([`crate::cell_service`]) |
//! | record | Keeps the answered questions as a permanent test, as `cells ask --keep` does |
//! | compare | Builds this clone and compares its answers with Excel's |
//! | repair | Hands the differences to the repairer and takes back a commit |
//! | test | `cargo xtask check`, and the kept Excel answers of the functions the repair reaches, against the build before it |
//! | land | Commits the kept questions, pulls, checks what the pull changed, and pushes |
//!
//! The state is written after every change, so a stopped run goes on where it was. A person can
//! read it; nothing is decided from printed text.
//!
//! Questions are batches as `cells ask` reads them. `--evidence` questions are asked first and shown to
//! the repairer. `--fresh` ones stay closed until a repair agrees with all the evidence, and
//! only then are asked: a rule lands when it also gives answers that did not help choose it.
//! What the repairer has been shown is evidence from then on.
//!
//! The repairer is any program (`--repairer`), run in the clone with two paths: the request to read and
//! the result to write, `{"commit": "<hash>", "notes": "...", "reaches": ["<FUNCTION>", ...]}` or
//! `{"stop": "<why>"}`, or `{"again": "<why>"}` when a failed check is not the repair's. `reaches` names the functions the changed code serves; a repair of code every
//! function shares ([`shared`]) is judged on all of them, whatever it says. Without a repairer, or
//! when it writes nothing, the run ends with exit code 4 and a later run looks for the result again.
//!
//! Exit codes: 0 landed; 2 wrong use or a broken file; 3 the Excel service does not answer, run it
//! again later; 4 a repair is awaited; 5 stopped for a person to look, with the reason in the state.
use crate::cargo::{Workspace, cargo_program, git};
use crate::cell_ask::{self, QUEUE, SLOW, TOGETHER, add_slow_formula, book_sha, slow_formulas};
use crate::cell_context::{ANSWERS, CASES, spill_unread};
use crate::cell_never::never;
use crate::cell_service::{Failure, Question, Reading, ask};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;
use touchstone_client::Client;

pub const USAGE: &str = "cargo xtask cells work <folder> <FUNCTION> [--evidence <batch.txt>]... \
    [--fresh <batch.txt>]... [--bead <id>] [--repairer <program>] [--trailer <commit trailer>]...";
const STATE: &str = "dnacalc-function-work/1";
/// How often a question is asked that fails for a reason of its own.
const TRIES: u32 = 3;
const REPAIRS: usize = 3;
/// After so many questions that kept Excel busy a run asks no more: the service closes for
/// everyone at six within the hour.
const SLOW_ONES: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Step {
    Ask,
    Record,
    Compare,
    Repair,
    Test,
    Land,
    Landed,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Use {
    /// Asked first, and shown to the repairer.
    Evidence,
    /// Not asked yet: kept for a rule that agrees with all the evidence.
    Closed,
    /// Asked after such a rule was found, and not shown to the repairer.
    Fresh,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
enum Asked {
    Waiting,
    Answered(Reading),
    /// It has no answer yet and is asked again.
    Failed { why: Failure, tries: u32 },
    /// It is not sent (again).
    Held { why: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Verdict {
    Same,
    Differs,
    /// Excel's spill was larger than the service reads back.
    NotMeasured,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Item {
    formula: String,
    #[serde(flatten)]
    asked: Asked,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ours: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verdict: Option<Verdict>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Batch {
    /// The name of its kept set, `functions-NAME.json`.
    name: String,
    #[serde(rename = "use")]
    used: Use,
    cells: Map<String, Value>,
    questions: Vec<Item>,
    /// Excel's settings and clock, as a kept set records them.
    #[serde(default)]
    settings: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Repair {
    commit: String,
    notes: String,
    /// The other functions the changed code serves.
    reaches: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Check {
    name: String,
    passed: bool,
    detail: Value,
}

/// The state of one function's work: the file `FOLDER/FUNCTION.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    format: String,
    function: String,
    bead: String,
    next: Step,
    /// Why the last run ended before the function landed.
    stopped: Option<String>,
    /// The commit of the clone before the first repair.
    base: Option<String>,
    repairs: Vec<Repair>,
    /// How many results the repairer has given: the number of the last request answered.
    #[serde(default)]
    results: usize,
    checks: Vec<Check>,
    /// The commit those checks passed on: any other is checked before it is pushed.
    checked: Option<String>,
    landed: Option<Value>,
    batches: Vec<Batch>,
}

/// What a repairer writes back.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Result_ {
    Commit { commit: String, notes: String, reaches: Vec<String> },
    Stop { stop: String },
    /// The failed check is not the repair's: check once more.
    Again { again: String },
}

/// How a run ends.
#[derive(Debug, PartialEq)]
enum End {
    Landed,
    /// The Excel service does not answer.
    Later(String),
    /// The repairer has not written its result.
    Awaits(String),
    Stopped(String),
}

impl From<String> for End {
    fn from(why: String) -> End {
        End::Stopped(why)
    }
}

/// How long to wait for the service: for one answer, and between `rounds` of asking again.
struct Patience {
    answer: Duration,
    pause: Duration,
    rounds: u32,
}

/// What the steps do to the clone. The tests put a pretend one in its place.
trait Bench {
    fn save(&mut self, work: &Work) -> Result<(), String>;
    fn slow_path(&self) -> PathBuf;
    fn record(&mut self, batch: &Batch) -> Result<(), String>;
    /// This clone's answers, built afresh, for every question of every batch.
    fn ours(&mut self, work: &Work) -> Result<Vec<Vec<Value>>, String>;
    /// The commit the clone is at. Its build is put aside, to judge the repair against.
    fn baseline(&mut self) -> Result<String, String>;
    fn has_result(&self, round: usize) -> bool;
    fn repair(&mut self, round: usize, request: &Value) -> Result<Option<Result_>, String>;
    /// Refuses a commit that is not a plain repair on top of the work's base.
    fn accept(&mut self, work: &Work, commit: &str) -> Result<(), String>;
    /// The checks, and the commit they were made on, which holds the kept questions too.
    fn test(&mut self, work: &Work) -> Result<(Vec<Check>, String), String>;
    fn land(&mut self, work: &Work) -> Result<Value, String>;
}

impl Work {
    fn new(function: &str, bead: &str) -> Work {
        Work {
            format: STATE.to_owned(),
            function: function.to_owned(),
            bead: bead.to_owned(),
            next: Step::Ask,
            stopped: None,
            base: None,
            repairs: Vec::new(),
            results: 0,
            checks: Vec::new(),
            checked: None,
            landed: None,
            batches: Vec::new(),
        }
    }

    fn add(&mut self, name: String, used: Use, text: &str) -> Result<(), String> {
        let (cells, formulas) = cell_ask::read_text(text)?;
        if formulas.is_empty() {
            return Err("the batch has no formulas".to_owned());
        }
        let questions = formulas
            .into_iter()
            .map(|formula| Item { formula, asked: Asked::Waiting, ours: None, verdict: None })
            .collect();
        self.batches.push(Batch { name, used, cells, questions, settings: Value::Null });
        if self.next == Step::Landed {
            self.base = None;
            self.repairs.clear();
            self.checks.clear();
            self.checked = None;
            self.next = Step::Ask;
        }
        if used == Use::Evidence {
            self.next = Step::Ask;
        }
        Ok(())
    }

    /// Reads a state back. An answer of another workbook than the question's is not one: the
    /// question waits again.
    fn read(text: &str) -> Result<Work, String> {
        let mut work: Work = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if work.format != STATE {
            return Err(format!("the format is {}, not {STATE}", work.format));
        }
        let mut dropped = false;
        for batch in &mut work.batches {
            for item in &mut batch.questions {
                if let Asked::Answered(reading) = &item.asked
                    && reading.book != book_sha(&batch.cells, &item.formula)
                {
                    (item.asked, item.ours, item.verdict) = (Asked::Waiting, None, None);
                    dropped = true;
                }
            }
        }
        if dropped {
            work.next = Step::Ask;
        }
        Ok(work)
    }

    fn items(&self, wanted: impl Fn(&Batch, &Item) -> bool) -> Vec<(&Batch, &Item)> {
        let all = self.batches.iter().flat_map(|batch| batch.questions.iter().map(move |i| (batch, i)));
        all.filter(|(batch, item)| wanted(batch, item)).collect()
    }

    fn differs(&self, used: Use) -> bool {
        !self.items(|b, i| b.used == used && i.verdict == Some(Verdict::Differs)).is_empty()
    }

    /// What the repairer is given: every question asked so far with both answers, and the failed
    /// checks of the last repair.
    fn request(&self) -> Value {
        let rows: Vec<Value> = self
            .items(|_, item| item.verdict.is_some())
            .into_iter()
            .map(|(batch, item)| {
                let Asked::Answered(reading) = &item.asked else { return Value::Null };
                json!({"formula": item.formula, "sheet": batch.name, "excel": reading.answer,
                    "ours": item.ours, "verdict": item.verdict})
            })
            .collect();
        let sheets: Map<String, Value> = self
            .batches
            .iter()
            .filter(|batch| batch.used != Use::Closed)
            .map(|batch| (batch.name.clone(), Value::from(batch.cells.clone())))
            .collect();
        let failed: Vec<&Check> = self.checks.iter().filter(|check| !check.passed).collect();
        json!({"function": self.function, "bead": self.bead, "base": self.base,
            "earlier_repairs": self.repairs, "failed_checks": failed, "sheets": sheets,
            "questions": rows,
            "task": "Find the one rule behind Excel's answers and commit it in this clone, with a \
                test that failed before. Add no condition for a recorded input. Change nothing under \
                tools/xtask-harness and do not push. Fresh questions, not listed here, are asked \
                afterwards. Then write the result file: {\"commit\": \"<full hash>\", \"notes\": \
                \"<the rule>\", \"reaches\": [\"<every other function the changed code serves>\"]} or {\"stop\": \"<why there is no repair>\"}, or {\"again\": \"<why>\"} \
                when a failed check is not caused by the repair."})
    }
}

/// Does the next steps until the function has landed or the run must end.
fn work_on(work: &mut Work, client: &Client, patience: &Patience, bench: &mut dyn Bench) -> Result<(), End> {
    work.stopped = None;
    // A request nobody has answered is made afresh: another lane may have landed the repair.
    let request = work.next == Step::Repair && work.repairs.is_empty();
    if request && !bench.has_result(work.results + 1) {
        (work.next, work.base) = (Step::Compare, None);
    }
    loop {
        bench.save(work)?;
        work.next = match work.next {
            Step::Ask => {
                ask_step(work, client, patience, bench)?;
                Step::Record
            }
            Step::Record => {
                for batch in &work.batches {
                    if batch.questions.iter().any(|item| matches!(item.asked, Asked::Answered(_))) {
                        bench.record(batch)?;
                    }
                }
                Step::Compare
            }
            Step::Compare => compare_step(work, bench)?,
            Step::Repair => repair_step(work, bench)?,
            Step::Test => {
                work.checked = None;
                if work.repairs.is_empty() {
                    Step::Land
                } else {
                    let (checks, commit) = bench.test(work)?;
                    work.checks = checks;
                    if work.checks.iter().all(|check| check.passed) {
                        work.checked = Some(commit);
                        Step::Land
                    } else {
                        Step::Repair
                    }
                }
            }
            Step::Land => {
                work.landed = Some(bench.land(work)?);
                Step::Landed
            }
            Step::Landed => return Err(End::Landed),
        };
    }
}

fn ask_step(work: &mut Work, client: &Client, patience: &Patience, bench: &mut dyn Bench) -> Result<(), End> {
    let slow = slow_formulas(&bench.slow_path());
    for batch in work.batches.iter_mut().filter(|batch| batch.used != Use::Closed) {
        let cells = &batch.cells;
        let mut waiting: Vec<&mut Item> = batch
            .questions
            .iter_mut()
            .filter(|item| matches!(item.asked, Asked::Waiting | Asked::Failed { .. }))
            .collect();
        for item in &mut waiting {
            let why = if slow.contains(&item.formula) {
                Some("it keeps Excel busy past its deadline".to_owned())
            } else {
                never(cells, &item.formula)
            };
            if let Some(why) = why {
                item.asked = Asked::Held { why };
            }
        }
        waiting.retain(|item| !matches!(item.asked, Asked::Held { .. }));
        if !waiting.is_empty() && let Some(why) = cell_ask::refused_sheet(cells) {
            for item in waiting {
                item.asked = Asked::Held { why: format!("a cell of the sheet would stop Excel: {why}") };
            }
        }
    }
    let (mut round, mut late) = (0, 0);
    loop {
        let trouble = ask_once(work, client, patience.answer, bench, &mut late)?;
        let open = |batch: &Batch, item: &Item| {
            batch.used != Use::Closed && matches!(item.asked, Asked::Waiting | Asked::Failed { .. })
        };
        if work.items(open).is_empty() && trouble.is_none() {
            break;
        }
        if late >= SLOW_ONES {
            return Err(End::Later("some questions kept Excel busy: the others are asked later".to_owned()));
        }
        if let Some(why) = trouble {
            round += 1;
            if round >= patience.rounds {
                return Err(End::Later(why.to_string()));
            }
            std::thread::sleep(patience.pause);
        }
    }
    if work.items(|_, item| matches!(item.asked, Asked::Answered(_))).is_empty() {
        return Err(End::Stopped("Excel answered none of the questions".to_owned()));
    }
    Ok(())
}

/// Asks every open question once, saving after each group; ends early at a trouble of the
/// service, which it returns, or once `late` answers have missed the deadline. A formula is a slow one
/// after its second missed deadline: at the first, Excel itself may have been stuck.
fn ask_once(
    work: &mut Work,
    client: &Client,
    wait: Duration,
    bench: &mut dyn Bench,
    late: &mut usize,
) -> Result<Option<Failure>, End> {
    for at in 0..work.batches.len() {
        if work.batches[at].used == Use::Closed {
            continue;
        }
        let open: Vec<usize> = (0..work.batches[at].questions.len())
            .filter(|i| {
                matches!(work.batches[at].questions[*i].asked, Asked::Waiting | Asked::Failed { .. })
            })
            .collect();
        for group in open.chunks(TOGETHER) {
            let batch = &work.batches[at];
            let questions: Vec<Question> = group
                .iter()
                .map(|i| Question { cells: &batch.cells, formula: &batch.questions[*i].formula })
                .collect();
            let answers = ask(client, &questions, wait);
            let (mut trouble, mut ended, mut under) = (None, None, Vec::new());
            for (i, answer) in group.iter().zip(answers) {
                let item = &mut work.batches[at].questions[*i];
                let tries = match item.asked {
                    Asked::Failed { tries, .. } => tries,
                    _ => 0,
                };
                let was_late = matches!(item.asked, Asked::Failed { why: Failure::Deadline(_), .. });
                item.asked = match answer {
                    Ok(reading) => {
                        under.push((*i, tries + 1, reading.environment.clone()));
                        Asked::Answered(reading)
                    }
                    Err(why) if why.of_the_service() => {
                        trouble = Some(why.clone());
                        Asked::Failed { why, tries }
                    }
                    Err(why @ Failure::Deadline(_)) => {
                        *late += 1;
                        if was_late {
                            add_slow_formula(&bench.slow_path(), &item.formula)?;
                            Asked::Held { why: why.to_string() }
                        } else {
                            Asked::Failed { why, tries }
                        }
                    }
                    Err(why) if why.never_again() || tries + 1 >= TRIES => {
                        if let Failure::ExcelEnded(_) = why {
                            ended = Some(item.formula.clone());
                        }
                        Asked::Held { why: why.to_string() }
                    }
                    Err(why) => Asked::Failed { why, tries: tries + 1 },
                };
            }
            let batch = &mut work.batches[at];
            if batch.settings.is_null() && !under.is_empty() {
                match cell_ask::clock(client, wait) {
                    Ok(settings) => batch.settings = settings,
                    // Without the set's settings these answers cannot be judged: they are asked again.
                    Err(why) => {
                        for (i, tries, _) in under.drain(..) {
                            batch.questions[i].asked = Asked::Failed { why: why.clone(), tries: tries - 1 };
                        }
                        trouble = trouble.or(Some(why));
                    }
                }
            }
            for (i, tries, environment) in under {
                if let Some(why) = cell_ask::other_settings(&environment, &batch.settings) {
                    batch.questions[i].asked = if tries >= TRIES {
                        Asked::Held { why: why.to_string() }
                    } else {
                        Asked::Failed { why, tries }
                    };
                }
            }
            bench.save(work)?;
            if let Some(formula) = ended {
                return Err(End::Stopped(format!(
                    "Excel ended on {formula}: look at it and at the cells of its sheet before asking more"
                )));
            }
            if trouble.is_some() || *late >= SLOW_ONES {
                return Ok(trouble);
            }
        }
    }
    Ok(None)
}

/// Whether an answer may name a folder of the Excel machine, which no public repository keeps.
pub(crate) fn names_a_folder(answer: &str) -> bool {
    let text = answer.to_lowercase();
    // In JSON a backslash is written twice, so four begin a network folder.
    text.contains(r":\") || text.contains(r"\\\\") || text.contains("users")
}

fn compare_step(work: &mut Work, bench: &mut dyn Bench) -> Result<Step, End> {
    let ours = bench.ours(work)?;
    let sizes = |batches: &[Batch]| batches.iter().map(|b| b.questions.len()).collect::<Vec<_>>();
    if ours.iter().map(Vec::len).collect::<Vec<_>>() != sizes(&work.batches) {
        return Err(End::Stopped("the build did not answer every question".to_owned()));
    }
    for (batch, answers) in work.batches.iter_mut().zip(ours) {
        for (item, ours) in batch.questions.iter_mut().zip(answers) {
            if let Asked::Answered(reading) = &item.asked {
                item.verdict = Some(if spill_unread(&reading.answer) {
                    Verdict::NotMeasured
                } else if reading.answer == ours {
                    Verdict::Same
                } else {
                    Verdict::Differs
                });
                item.ours = Some(ours);
            }
        }
    }
    if work.differs(Use::Evidence) || work.differs(Use::Fresh) {
        return Ok(Step::Repair);
    }
    let agreed = !work.items(|b, i| b.used == Use::Fresh && i.verdict == Some(Verdict::Same)).is_empty();
    if agreed {
        return Ok(Step::Test);
    }
    if let Some(batch) = work.batches.iter_mut().find(|batch| batch.used == Use::Closed) {
        batch.used = Use::Fresh;
        return Ok(Step::Ask);
    }
    if work.repairs.is_empty() {
        return Ok(Step::Test);
    }
    Err(no_fresh())
}

fn no_fresh() -> End {
    End::Stopped("no fresh questions are left to try a repair on: add some with --fresh".to_owned())
}

fn repair_step(work: &mut Work, bench: &mut dyn Bench) -> Result<Step, End> {
    let failed = work.checks.iter().any(|check| !check.passed);
    if !failed && !work.batches.iter().any(|batch| batch.used == Use::Closed) {
        return Err(no_fresh());
    }
    if work.repairs.len() >= REPAIRS {
        return Err(End::Stopped(format!("{REPAIRS} repairs did not find the rule")));
    }
    if work.base.is_none() {
        work.base = Some(bench.baseline()?);
        bench.save(work)?;
    }
    let round = work.results + 1;
    match bench.repair(round, &work.request())? {
        None => Err(End::Awaits(format!("the result of request {round} is awaited"))),
        Some(Result_::Again { again }) => {
            if work.repairs.is_empty() {
                return Err(End::Stopped(format!("there is no repair to check again: {again}")));
            }
            work.results = round;
            Ok(Step::Test)
        }
        Some(Result_::Stop { stop }) => Err(End::Stopped(format!("the repairer stopped: {stop}"))),
        Some(Result_::Commit { commit, notes, reaches }) => {
            bench.accept(work, &commit)?;
            // The repairer was shown every answer so far: they are evidence for the new rule.
            for batch in work.batches.iter_mut().filter(|batch| batch.used == Use::Fresh) {
                batch.used = Use::Evidence;
            }
            work.results = round;
            work.repairs.push(Repair { commit, notes, reaches });
            work.checks.clear();
            Ok(Step::Compare)
        }
    }
}

/// The kept Excel answers that `now` gets wrong and `before` did not, or gets wrong in another way.
fn worse(before: &Value, now: &Value) -> Vec<Value> {
    let rows = |report: &Value| report["differences"].as_array().cloned().unwrap_or_default();
    let known: BTreeMap<String, Value> = rows(before)
        .into_iter()
        .map(|row| (row["id"].to_string(), row["dna_calc"].clone()))
        .collect();
    rows(now)
        .into_iter()
        .filter(|row| known.get(&row["id"].to_string()) != Some(&row["dna_calc"]))
        .filter(|row| !spill_unread(&row["excel"]) && row["excel"]["outcome"].is_null())
        .collect()
}

/// Whether a changed file is code that functions of every kind run through: anything but a
/// catalogue area, a ported kernel, the declarations of the ported functions or a document.
fn shared(file: &str) -> bool {
    let area = [
        "crates/calc-func/src/catalogue/",
        "crates/calc-func/src/ported/",
        "crates/calc-catalogue/src/ported.rs",
    ];
    file.ends_with("/kit.rs")
        || file.ends_with(".rs") && !area.iter().any(|folder| file.starts_with(folder))
}

/// The clone this command runs in.
struct Clone_ {
    root: PathBuf,
    folder: PathBuf,
    function: String,
    repairer: Option<PathBuf>,
    trailers: Vec<String>,
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let partial = path.with_extension("partial");
    std::fs::write(&partial, text + "\n")
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))
}

impl Clone_ {
    fn file(&self, end: &str) -> PathBuf {
        self.folder.join(format!("{}.{end}", self.function))
    }

    /// Runs `command` in the clone with its output in `log`; whether it succeeded.
    fn run(&self, command: &mut Command, log: &Path) -> Result<bool, String> {
        let shown = |e: std::io::Error| format!("{}: {e}", log.display());
        let file = std::fs::File::create(log).map_err(shown)?;
        command
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stderr(file.try_clone().map_err(shown)?)
            .stdout(file);
        let status = command.status().map_err(|e| format!("{command:?}: {e}"))?;
        Ok(status.success())
    }

    /// The harness of the clone as it is now.
    fn build(&self) -> Result<PathBuf, String> {
        let log = self.file("build.log");
        let mut cargo = Command::new(cargo_program());
        if !self.run(cargo.args(["build", "-q", "-p", "xtask-harness"]), &log)? {
            return Err(format!("the clone does not build: {}", log.display()));
        }
        let name = format!("xtask-harness{}", std::env::consts::EXE_SUFFIX);
        Ok(Workspace::load(&self.root)?.target_dir().join("debug").join(name))
    }

    /// The kept Excel answers of `functions`, or of all when there are none, judged by `harness`.
    fn judge(&self, harness: &Path, functions: &[String], end: &str) -> Result<Value, String> {
        let (report, log) = (self.file(&format!("{end}.json")), self.file(&format!("{end}.log")));
        let _ = std::fs::remove_file(&report);
        let mut judge = Command::new(harness);
        judge.args(["cells", "judge", "--family", "functions", "--report"]).arg(&report);
        judge.args(functions.iter().flat_map(|name| ["--function", name]));
        if self.run(&mut judge, &log)? {
            return read_json(&report);
        }
        Err(format!("the judge failed: {}", log.display()))
    }

    /// The files changed after `base` by the commits up to `commit` that are not pushed yet: what
    /// other lanes landed meanwhile is not the repair's.
    fn changed(&self, base: &str, commit: &str) -> Result<Vec<String>, String> {
        let args = ["log", "--no-merges", "--format=", "--name-only", commit, "--not", base, "origin/master"];
        let mut files: Vec<String> = git(&self.root, &args)?.lines().map(str::to_owned).collect();
        files.retain(|file| !file.is_empty());
        Ok(files)
    }

    fn head(&self) -> Result<String, String> {
        Ok(git(&self.root, &["rev-parse", "HEAD"])?.trim().to_owned())
    }

    /// `cargo xtask check` of everything in the clone that is not pushed.
    fn check(&self) -> Result<Check, String> {
        let log = self.file("check.log");
        // Twice at most: some tests of the workspace fail when the machine is overloaded.
        let mut passed = false;
        for _ in 0..2 {
            let mut cargo = Command::new(cargo_program());
            passed = passed || self.run(cargo.args(["xtask", "check"]), &log)?;
        }
        Ok(Check { name: "cargo xtask check".to_owned(), passed, detail: json!({"log": log}) })
    }

    /// The files of the kept sets, in the clone and in the evidence repository.
    fn kept(&self, work: &Work) -> (Vec<String>, Vec<String>) {
        let names = work.batches.iter().filter(|batch| batch.used != Use::Closed);
        let files = names.map(|batch| format!("functions-{}.json", batch.name));
        let (mut here, mut there): (Vec<String>, Vec<String>) =
            files.map(|file| (format!("{CASES}/{file}"), format!("{ANSWERS}/{file}"))).unzip();
        here.retain(|file| self.root.join(file).exists());
        there.retain(|file| self.evidence().join(file).exists());
        here.push(format!("{CASES}/{SLOW}"));
        (here, there)
    }

    fn evidence(&self) -> PathBuf {
        crate::legacy::legacy_root(&self.root).path.join(crate::evidence::CHECKOUT)
    }

    /// Commits exactly `files`, when they changed.
    fn commit(&self, root: &Path, files: &[String], message: &str) -> Result<(), String> {
        let with = |start: &[&str]| -> Vec<String> {
            start.iter().map(|s| (*s).to_owned()).chain(["--".to_owned()]).chain(files.iter().cloned()).collect()
        };
        let run = |args: Vec<String>| git(root, &args.iter().map(String::as_str).collect::<Vec<_>>());
        run(with(&["add"]))?;
        if run(with(&["diff", "--cached", "--name-only"]))?.trim().is_empty() {
            return Ok(());
        }
        let mut args = vec!["commit", "-q", "-m", message];
        for trailer in &self.trailers {
            args.extend(["--trailer", trailer]);
        }
        run(with(&args)).map(drop)
    }

    /// Commits the kept questions in the clone.
    fn commit_kept(&self, work: &Work) -> Result<(), String> {
        self.commit(&self.root, &self.kept(work).0, &self.message(work))
    }

    fn message(&self, work: &Work) -> String {
        let answered = work.items(|_, item| matches!(item.asked, Asked::Answered(_))).len();
        format!("{}: {}: Excel's answers to {answered} questions, kept as a test", work.bead, work.function)
    }

    /// Pulls and pushes. `check` must pass on what is pushed, unless that is the commit `checked` or
    /// one that differs from it only where the check does not look: on a busy machine master would
    /// otherwise move on during every check.
    fn push(
        &self,
        root: &Path,
        checked: Option<&str>,
        mut check: impl FnMut() -> Result<(), String>,
    ) -> Result<String, String> {
        let (mut last, mut checked) = (String::new(), checked.map(str::to_owned));
        for _ in 0..REPAIRS {
            if let Err(why) = git(root, &["pull", "-q", "--no-rebase", "--no-edit"]) {
                let _ = git(root, &["merge", "--abort"]);
                return Err(format!("the pull in {} failed: {why}", root.display()));
            }
            let head = git(root, &["rev-parse", "HEAD"])?.trim().to_owned();
            if checked.as_ref() != Some(&head) {
                let holds = |checked: &String| {
                    let ws = Workspace::load(root)?;
                    crate::check::still_holds(&ws, "origin/master", checked, &head)
                };
                // Where that cannot be told, the check runs.
                if !checked.as_ref().is_some_and(|checked| holds(checked).unwrap_or(false)) {
                    check()?;
                }
                checked = Some(head.clone());
            }
            match git(root, &["push", "-q", "origin", "HEAD:master"]) {
                Ok(_) => return Ok(head),
                Err(why) => last = why,
            }
        }
        Err(format!("the push from {} was refused: {last}", root.display()))
    }
}

impl Bench for Clone_ {
    fn save(&mut self, work: &Work) -> Result<(), String> {
        write_json(&self.file("json"), work)
    }

    fn slow_path(&self) -> PathBuf {
        self.root.join(CASES).join(SLOW)
    }

    fn record(&mut self, batch: &Batch) -> Result<(), String> {
        let answers: BTreeMap<String, Value> = batch
            .questions
            .iter()
            .filter_map(|item| match &item.asked {
                Asked::Answered(reading) => Some((item.formula.clone(), reading.answer.clone())),
                _ => None,
            })
            .collect();
        // The evidence repository is public: an answer that names a folder of the machine is not kept.
        if let Some((formula, _)) = answers.iter().find(|(_, answer)| names_a_folder(&answer.to_string())) {
            return Err(format!("the answer to {formula} may name a folder of the Excel machine"));
        }
        let formulas: Vec<String> = batch.questions.iter().map(|item| item.formula.clone()).collect();
        let set = json!({"capture_provenance": batch.settings});
        cell_ask::keep(&self.root, &batch.name, &batch.cells, &formulas, &set, &answers)
    }

    fn ours(&mut self, _: &Work) -> Result<Vec<Vec<Value>>, String> {
        let (harness, out, log) = (self.build()?, self.file("ours.json"), self.file("ours.log"));
        let _ = std::fs::remove_file(&out);
        let mut child = Command::new(harness);
        child.args(["cells", "work", "--ours"]).arg(self.file("json")).arg(&out);
        if !self.run(&mut child, &log)? {
            return Err(format!("the build did not answer: {}", log.display()));
        }
        read_json(&out)
    }

    fn baseline(&mut self) -> Result<String, String> {
        let (harness, before) = (self.build()?, self.file("before"));
        std::fs::copy(&harness, &before).map_err(|e| format!("{}: {e}", before.display()))?;
        self.head()
    }

    fn has_result(&self, round: usize) -> bool {
        self.file(&format!("repair-{round}.result.json")).exists()
    }

    fn repair(&mut self, round: usize, request: &Value) -> Result<Option<Result_>, String> {
        let result = self.file(&format!("repair-{round}.result.json"));
        if !result.exists() {
            let path = self.file(&format!("repair-{round}.request.json"));
            let mut request = request.clone();
            request["result_file"] = json!(result);
            write_json(&path, &request)?;
            if let Some(repairer) = &self.repairer {
                let log = self.file(&format!("repair-{round}.log"));
                self.run(Command::new(repairer).arg(&path).arg(&result), &log)?;
            }
        }
        if result.exists() { read_json(&result).map(Some) } else { Ok(None) }
    }

    fn accept(&mut self, work: &Work, commit: &str) -> Result<(), String> {
        let base = work.base.as_deref().ok_or("no base commit")?;
        git(&self.root, &["merge-base", "--is-ancestor", base, commit])
            .and_then(|_| git(&self.root, &["merge-base", "--is-ancestor", commit, "HEAD"]))
            .map_err(|_| format!("{commit} is not a commit of this clone made after {base}"))?;
        // The kept sets of this function are written afresh from the state before each comparison.
        let (own, _) = self.kept(work);
        let mut changed = self.changed(base, commit)?;
        changed.retain(|file| !own.contains(file));
        if changed.is_empty() {
            return Err(format!("{commit} changes nothing"));
        }
        if let Some(file) = changed.iter().find(|file| file.starts_with("tools/xtask-harness/")) {
            return Err(format!("the repair changes {file}: a repair changes no question, answer or judge"));
        }
        let open = git(&self.root, &["status", "--porcelain", "--untracked-files=no"])?;
        match open.lines().find(|line| !line.contains(CASES)) {
            Some(line) => Err(format!("the clone holds an uncommitted change: {line}")),
            None => Ok(()),
        }
    }

    fn test(&mut self, work: &Work) -> Result<(Vec<Check>, String), String> {
        self.commit_kept(work)?;
        let base = work.base.as_deref().ok_or("no base commit")?;
        let last = &work.repairs.last().ok_or("no repair")?.commit;
        let mut functions = Vec::new();
        if !self.changed(base, last)?.iter().any(|file| shared(file)) {
            functions.push(work.function.clone());
            functions.extend(work.repairs.iter().flat_map(|repair| repair.reaches.clone()));
        }
        let before = self.judge(&self.file("before"), &functions, "judge-before")?;
        let now = self.judge(&self.build()?, &functions, "judge")?;
        let worse = worse(&before, &now);
        let kept = Check {
            name: "the kept Excel answers".to_owned(),
            passed: worse.is_empty(),
            detail: json!({"functions": functions, "newly_wrong": worse.len(), "rows": worse.into_iter().take(60).collect::<Vec<_>>()}),
        };
        Ok((vec![kept, self.check()?], self.head()?))
    }

    fn land(&mut self, work: &Work) -> Result<Value, String> {
        let evidence = self.evidence();
        self.commit(&evidence, &self.kept(work).1, &self.message(work))?;
        let evidence_commit = self.push(&evidence, None, || Ok(()))?;
        self.commit_kept(work)?;
        let commit = self.push(&self.root, work.checked.as_deref(), || {
            let check = self.check()?;
            check.passed.then_some(()).ok_or_else(|| format!("what would be pushed fails: {}", check.detail))
        })?;
        let _ = std::fs::remove_file(self.file("before"));
        Ok(json!({"commit": commit, "evidence_commit": evidence_commit, "at": crate::accept::utc_now()}))
    }
}

struct Options {
    folder: PathBuf,
    function: String,
    batches: Vec<(Use, PathBuf)>,
    bead: Option<String>,
    repairer: Option<PathBuf>,
    trailers: Vec<String>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let (mut plain, mut batches, mut trailers) = (Vec::new(), Vec::new(), Vec::new());
    let (mut bead, mut repairer) = (None, None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if !arg.starts_with("--") {
            plain.push(arg.clone());
            continue;
        }
        let value = it.next().ok_or_else(|| format!("{arg} needs a value"))?;
        let path = || std::path::absolute(value).map_err(|e| format!("{value}: {e}"));
        match arg.as_str() {
            "--evidence" => batches.push((Use::Evidence, path()?)),
            "--fresh" => batches.push((Use::Closed, path()?)),
            "--bead" => bead = Some(value.clone()),
            "--repairer" => repairer = Some(path()?),
            "--trailer" => trailers.push(value.clone()),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let [folder, function] = plain.as_slice() else {
        return Err("a folder and a function are required".to_owned());
    };
    let name = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'.';
    if function.is_empty() || !function.bytes().all(name) {
        return Err(format!("{function} is not the name of a function"));
    }
    Ok(Options {
        folder: std::path::absolute(folder).map_err(|e| format!("{folder}: {e}"))?,
        function: function.clone(),
        batches,
        bead,
        repairer,
        trailers,
    })
}

/// `cells work --ours STATE OUT`: this build's answers to the questions of a state file, a list a batch.
fn answer_state(state: &Path, out: &Path) -> Result<(), String> {
    let work: Work = read_json(state)?;
    let answers: Vec<Vec<Value>> = work
        .batches
        .iter()
        .map(|batch| {
            let formulas: Vec<String> = batch.questions.iter().map(|item| item.formula.clone()).collect();
            cell_ask::ours(&batch.cells, &formulas, &json!({"capture_provenance": batch.settings}))
        })
        .collect();
    write_json(out, &answers)
}

fn start(args: &[String]) -> Result<End, String> {
    let options = parse(args)?;
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    std::fs::create_dir_all(&options.folder).map_err(|e| e.to_string())?;
    let mut clone = Clone_ {
        root: ws.root.clone(),
        folder: options.folder,
        function: options.function,
        repairer: options.repairer,
        trailers: options.trailers,
    };
    if let Ok(log) = std::env::var("DNACALC_AGENT_LOG") {
        clone.trailers.push(format!("Agent-Log: {log}"));
    }
    // One run a clone and folder: the lock goes with the process, however it ends.
    let lock = std::fs::File::create(clone.folder.join("lock")).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| "another run works in this folder".to_owned())?;
    let path = clone.file("json");
    let mut work = if path.exists() {
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        Work::read(&text).map_err(|e| format!("{}: {e}", path.display()))?
    } else {
        Work::new(&clone.function, options.bead.as_deref().ok_or("a new function needs --bead")?)
    };
    for (used, file) in options.batches {
        let taken = |name: &str| {
            work.batches.iter().any(|batch| batch.name == name)
                || ws.root.join(CASES).join(format!("functions-{name}.json")).exists()
        };
        let name = (1..).map(|n| format!("work-{}-{n}", clone.function)).find(|name| !taken(name));
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        work.add(name.unwrap_or_default(), used, &text).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    if work.batches.is_empty() {
        return Err("a new function needs --evidence questions".to_owned());
    }
    let client = crate::fuzz::oracle::connect_client(None);
    let end = match client {
        Err(why) => End::Later(why),
        Ok(client) => {
            let patience =
                Patience { answer: QUEUE, pause: Duration::from_secs(60), rounds: 10 };
            work_on(&mut work, &client, &patience, &mut clone).err().unwrap_or(End::Landed)
        }
    };
    if let End::Later(why) | End::Awaits(why) | End::Stopped(why) = &end {
        work.stopped = Some(why.clone());
    }
    clone.save(&work)?;
    let held = work.items(|_, item| matches!(item.asked, Asked::Held { .. })).len();
    println!("{}: next {:?}; {end:?}; {held} questions held; {}", work.function, work.next, path.display());
    Ok(end)
}

pub fn run(args: &[String]) -> ExitCode {
    let done = match args {
        [ours, state, out] if ours == "--ours" => {
            answer_state(Path::new(state), Path::new(out)).map(|()| End::Landed)
        }
        _ => start(args),
    };
    match done {
        Ok(End::Landed) => ExitCode::SUCCESS,
        Ok(End::Later(_)) => ExitCode::from(3),
        Ok(End::Awaits(_)) => ExitCode::from(4),
        Ok(End::Stopped(_)) => ExitCode::from(5),
        Err(e) => {
            eprintln!("xtask cells work: {e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

pub mod sweep;

#[cfg(test)]
mod tests;
