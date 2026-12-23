//! `cargo xtask cells sweep`: takes the worksheet functions of the list through a review of their
//! code to a tick (dc-zqans). The list is `crates/calc-func/function-sweep.tsv`, one row a function;
//! only this program sets a state in it.
//!
//! | State | Meaning |
//! |---|---|
//! | open | Nobody has read the present code |
//! | repair | A reading asked for a clean-up or a rework; the note says what |
//! | check | The code was read and found reasonable; a second model has to agree |
//! | parked | Tried and not agreed on; the note says why. `--parked` takes it up again |
//! | deferred | Left out by the owner |
//! | ticked | A reviewer that did not write the code agreed with it |
//!
//! `landed` is for work a lane did outside this program: the functions it repaired go to `check`,
//! read by the model that wrote them, so another one has to agree. The change of the list is yours to commit.
//!
//! `leftovers` judges the kept Excel answers of ticked functions again, all or those named, writes their rows in
//! `crates/calc-func/function-leftovers.tsv` afresh and pushes that file. It is for lanes that add kept answers, such as
//! the function fuzzer. It changes no tick.
//!
//! `run` takes the functions in units of one family and gives each unit these steps:
//!
//! | Step | What it does |
//! |---|---|
//! | read | The reviewer reads the code of the open functions |
//! | ask | The questions the readers raised are put to Excel and kept as tests |
//! | repair | The repairer cleans up or reworks what a reading asked for, and commits |
//! | test | The kept Excel answers may be no worse than before, and `cargo xtask check` passes |
//! | check | Another model than the one that wrote (or first read) the code judges it |
//! | land | Pushes the repair, the kept answers and the ticks |
//!
//! A difference that is left does
//! not hold a tick: the checker sees it, and may refuse the tick for a wrong answer to ordinary
//! arguments; every other one goes to `crates/calc-func/function-leftovers.tsv` with the bead of its
//! family. A unit that fails is parked with its reason and the run goes on with the next.
//! `--recheck` takes the functions named with `--function` from the start, ticked or not.
//!
//! The agents are programs named in a JSON file, `{"NAME": {"argv": [...], "minutes": 60}}`. `{prompt}`,
//! `{request}` and `{result}` in `argv` stand for the task in words and the two files. An agent's answer is
//! the result file; one that can write no file has `"prints": true`, and what it prints must be the
//! same JSON and nothing else (`tools/xtask-harness/sweep-agents.json` holds the ones in use). An answer in another form is asked for once more, then left for later.
//!
//! Without `--repairer` a run only reads and checks: what needs a repair goes back to the list.
//!
//! `--again-after MINUTES` starts over when something waited, until nothing is left or three rounds
//! in a row tick and park nothing.
//!
//! Exit codes: 0 nothing is left to do; 2 wrong use; 3 the Excel service or an agent did not answer,
//! run it again later; 5 the clone needs a person.
use super::*;
use std::collections::BTreeSet;
use std::time::Instant;

pub const USAGE: &str = "cargo xtask cells sweep status | cargo xtask cells sweep landed <by> <note> <NAME>... | \
    cargo xtask cells sweep leftovers [<NAME>...] | \
    cargo xtask cells sweep run <folder> \
    --agents <json> --reviewer <name> --checker <name> [--repairer <name>] [--family <text>]... \
    [--function <NAME>]... [--size <n>] [--units <n>] [--parked] [--recheck] [--again-after <minutes>] \
    [--trailer <commit trailer>]...";
const LIST: &str = "crates/calc-func/function-sweep.tsv";
const LEFT: &str = "crates/calc-func/function-leftovers.tsv";
/// The readings of December 2026 the list names.
const REVIEWS: &str = "docs/research/function-sweep-2026-12";
const HEAD: &str = "function\tfamily\tstate\tread_by\tchecked_by\tcommit\tbead\tnote";
const LEFT_HEAD: &str = "function\tkind\tbead\tcase\tformula\texcel\tours";
const ROUNDS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Open,
    Repair,
    Check,
    Parked,
    Deferred,
    Ticked,
}

const STATES: [(State, &str); 6] = [
    (State::Open, "open"),
    (State::Repair, "repair"),
    (State::Check, "check"),
    (State::Parked, "parked"),
    (State::Deferred, "deferred"),
    (State::Ticked, "ticked"),
];

impl State {
    fn text(self) -> &'static str {
        STATES.iter().find(|(state, _)| *state == self).map_or("", |(_, text)| text)
    }
}

/// One function of the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Row {
    function: String,
    family: String,
    state: State,
    read_by: String,
    checked_by: String,
    commit: String,
    bead: String,
    note: String,
}

fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read_list(text: &str) -> Result<Vec<Row>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return Err(format!("the list does not start with {HEAD}"));
    }
    let (mut rows, mut seen) = (Vec::new(), BTreeSet::new());
    for line in lines.filter(|line| !line.is_empty()) {
        let cells: Vec<&str> = line.split('\t').collect();
        let [function, family, state, read_by, checked_by, commit, bead, note] = cells[..] else {
            return Err(format!("not eight columns: {line}"));
        };
        let state = STATES.iter().find(|(_, text)| *text == state);
        let (state, _) = *state.ok_or_else(|| format!("unknown state: {line}"))?;
        if !seen.insert(function) {
            return Err(format!("{function} is in the list twice"));
        }
        rows.push(Row {
            function: function.to_owned(),
            family: family.to_owned(),
            state,
            read_by: read_by.to_owned(),
            checked_by: checked_by.to_owned(),
            commit: commit.to_owned(),
            bead: bead.to_owned(),
            note: note.to_owned(),
        });
    }
    Ok(rows)
}

fn write_list(rows: &[Row]) -> String {
    let line = |r: &Row| {
        [&r.function, &r.family, r.state.text(), &r.read_by, &r.checked_by, &r.commit, &r.bead, &plain(&r.note)]
            .join("\t")
    };
    let mut lines = vec![HEAD.to_owned()];
    lines.extend(rows.iter().map(line));
    lines.join("\n") + "\n"
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Finding {
    /// Reasonable code for what Excel does: nothing to change.
    Fine,
    /// Sound, but to be tidied or freed of a special case.
    Clean,
    /// The way it computes is wrong or built to fit recorded answers.
    Rework,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Judgement {
    Ok,
    /// Something is still to be done; what was changed may stay.
    Again,
    /// What was changed must not land.
    Reject,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Opinion<V> {
    function: String,
    verdict: V,
    why: String,
}

/// What a reviewer or a checker writes back: an opinion on every function it was given.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Opinions<V> {
    functions: Vec<Opinion<V>>,
    /// Batches as `cells ask` reads them: cells, then one formula a line.
    #[serde(default)]
    questions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Repaired {
    Commit { commit: String, notes: String },
    /// No change is needed or possible; the checker reads why.
    Nothing { nothing: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum At {
    Read,
    Ask,
    Repair,
    Test,
    Check,
    Land,
    Revert,
}

/// The state of one unit: the file `FOLDER/UNIT.unit.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    name: String,
    /// The rows as this unit will leave them in the list.
    rows: Vec<Row>,
    at: At,
    base: Option<String>,
    commits: Vec<String>,
    /// What the repairer said of each round.
    notes: Vec<String>,
    /// Who wrote the present code, when this unit changed it.
    written_by: Option<String>,
    rounds: usize,
    failed: Vec<Check>,
    /// The commit the checks passed on.
    checked: Option<String>,
    /// The kept Excel answers this build gets wrong, for the unit's functions.
    differences: Vec<Value>,
    /// The questions the readers raised.
    questions: Work,
    /// The checker has seen the answers to its own questions.
    answered: bool,
}

/// What a unit does outside itself. The tests put a pretend one in its place.
trait Hands {
    fn save(&mut self, unit: &Unit) -> Result<(), String>;
    fn name(&self, role: Role) -> String;
    /// Runs the agent of `role`. `Err(End::Later)` when it gave no usable answer.
    fn agent(&mut self, role: Role, request: &Value) -> Result<Value, End>;
    /// Asks the open questions of `work` and keeps the answers.
    fn ask(&mut self, work: &mut Work) -> Result<(), End>;
    /// What the build of the base gets wrong, the questions asked since included.
    fn wrong(&mut self, unit: &Unit) -> Result<Vec<Value>, String>;
    /// The commit the clone is at, whose build is put aside, and what it gets wrong.
    fn baseline(&mut self, unit: &Unit) -> Result<(String, Vec<Value>), String>;
    fn accept(&mut self, unit: &Unit, commit: &str) -> Result<(), String>;
    /// The checks, the commit they were made on and what the build gets wrong now.
    fn test(&mut self, unit: &Unit) -> Result<(Vec<Check>, String, Vec<Value>), String>;
    fn revert(&mut self, unit: &Unit) -> Result<(), String>;
    fn land(&mut self, unit: &Unit) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Reviewer,
    Repairer,
    Checker,
}

const SHARED_RULE: &str = "The aim is good code for what Excel does, not the last bit. Excel's \
    functions are small programs someone typed. Code is wrong when it has a condition or a table \
    entry for recorded inputs, coefficients fitted to recorded answers, or branches no simple rule \
    explains. Published constants, measured limits that hold for a whole class of arguments, and \
    arithmetic order shown by Excel's answers are right and stay. Differences in the last bits and \
    for unusual argument combinations or extreme values are recorded for later and are no reason \
    against the code. Read docs/research/last-bit-guide.md where numbers are computed.";

fn task(role: Role) -> String {
    let own = match role {
        Role::Reviewer => "Read the present code of every listed function, with the shared code it runs \
            through. Change no file. Write to the result file {\"functions\": [{\"function\": \"NAME\", \
            \"verdict\": \"fine\"|\"clean\"|\"rework\", \"why\": \"...\"}], \"questions\": [\"<batch>\"]}: \
            fine, nothing to change; clean, sound but to be tidied or freed of a special case; rework, \
            the way it computes is wrong or built to fit answers. Name file and line, and say what to do.",
        Role::Repairer => "Clean up or rework the functions whose state is repair, as their notes and \
            the failed checks say. Prefer one simple rule, in the shared code where it belongs, and \
            take away more than you add. Add a test for behaviour you change. Do not chase last bits. \
            Change nothing under tools/xtask-harness or in the function-sweep and function-leftovers lists. Commit in this clone, do not push, and leave \
            no uncommitted change. Write to the result file {\"commit\": \"<full hash>\", \"notes\": \"<what \
            changed and why>\"}, or {\"nothing\": \"<why>\"} when no change is right.",
        Role::Checker => "You did not write this code. For every listed function read the present code \
            and the commits since the base, and judge it against the rule. Change no file. The \
            differences are Excel's kept answers this build gets wrong. Write to the result file \
            {\"functions\": [{\"function\": \"NAME\", \"verdict\": \"ok\"|\"again\"|\"reject\", \"why\": \"...\"}], \
            \"questions\": [\"<batch>\"]}: ok, the code is reasonable and may be ticked; again, more is \
            to be done, or it answers ordinary arguments wrongly; reject, the change must not land. \
            Name file and line.",
    };
    let batches = if role == Role::Repairer { "" } else {
        " A batch is text: lines like A1 = 3 or A2 = \"text\" fill the sheet, and each line that starts \
         with = is asked in a workbook of its own. Ask only what would change your verdict or makes a \
         good permanent test; leave the list empty otherwise."
    };
    format!("{SHARED_RULE} {own}{batches}")
}

/// The most differences an agent is shown for one function.
const SHOWN: usize = 40;

impl Unit {
    fn new(name: &str, rows: Vec<Row>) -> Unit {
        Unit {
            name: name.to_owned(),
            questions: Work::new(name, &rows[0].bead),
            rows,
            at: At::Read,
            base: None,
            commits: Vec::new(),
            notes: Vec::new(),
            written_by: None,
            rounds: 0,
            failed: Vec::new(),
            checked: None,
            differences: Vec::new(),
            answered: false,
        }
    }

    fn functions(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.function.clone()).collect()
    }

    fn any(&self, state: State) -> bool {
        self.rows.iter().any(|row| row.state == state)
    }

    fn request(&self, role: Role) -> Value {
        let rows: Vec<&Row> =
            self.rows.iter().filter(|row| role != Role::Reviewer || row.state == State::Open).collect();
        let shown: Map<String, Value> = rows
            .iter()
            .map(|row| {
                let all: Vec<&Value> = differences_of(&self.differences, &row.function).collect();
                let first: Vec<&&Value> = all.iter().take(SHOWN).collect();
                (row.function.clone(), json!({"count": all.len(), "first": first}))
            })
            .collect();
        json!({"task": task(role), "functions": rows, "base": self.base, "commits": self.commits,
            "repairer_notes": self.notes,
            "known_before_the_sweep": format!("{REVIEWS}/known.md: older differences by function, not judged again"), "failed_checks": self.failed, "differences": shown})
    }

    /// Takes the batches a reader raised. A batch that cannot be read is an error of the reader.
    fn add(&mut self, questions: &[String]) -> Result<(), String> {
        for text in questions {
            let name = format!("sweep-{}-{}", self.name, self.questions.batches.len() + 1);
            self.questions.add(name, Use::Evidence, text)?;
        }
        Ok(())
    }

    fn park(&mut self, only: impl Fn(&Row) -> bool, why: &str) {
        for row in self.rows.iter_mut().filter(|row| only(row)) {
            row.state = State::Parked;
            if !why.is_empty() {
                row.note = why.to_owned();
            }
        }
    }
}

/// The differences in cases of `function` and in formulas that call it.
fn differences_of<'a>(all: &'a [Value], function: &str) -> impl Iterator<Item = &'a Value> {
    let name = [function.to_owned()];
    all.iter().filter(move |row| crate::cell_context::judged(&name, row))
}

/// An agent's answer, with an opinion on exactly the functions of `wanted`.
fn opinions<V: serde::de::DeserializeOwned>(answer: Value, wanted: &[String]) -> Result<Opinions<V>, End> {
    let given: Opinions<V> =
        serde_json::from_value(answer).map_err(|e| End::Later(format!("the agent's result: {e}")))?;
    let mut names: Vec<&String> = given.functions.iter().map(|opinion| &opinion.function).collect();
    let mut wanted: Vec<&String> = wanted.iter().collect();
    names.sort();
    wanted.sort();
    if names != wanted {
        return Err(End::Later(format!("the agent judged {names:?}, not {wanted:?}")));
    }
    Ok(given)
}

/// Does the next steps of `unit` until it has landed or the run must end.
fn unit_on(unit: &mut Unit, hands: &mut dyn Hands) -> Result<(), End> {
    loop {
        hands.save(unit)?;
        unit.at = match unit.at {
            At::Read => {
                if unit.base.is_none() {
                    let (base, wrong) = hands.baseline(unit).map_err(End::Later)?;
                    (unit.base, unit.differences) = (Some(base), wrong);
                    hands.save(unit)?;
                }
                if unit.any(State::Open) {
                    read(unit, hands)?;
                }
                At::Ask
            }
            At::Ask => {
                let asked = !unit.questions.batches.is_empty();
                if asked {
                    hands.ask(&mut unit.questions)?;
                }
                if unit.rounds > 0 || !unit.any(State::Repair) {
                    At::Test
                } else if hands.name(Role::Repairer).is_empty() {
                    At::Land
                } else {
                    if asked {
                        unit.differences = hands.wrong(unit)?;
                    }
                    At::Repair
                }
            }
            At::Repair => repair(unit, hands)?,
            At::Test => {
                let (checks, commit, wrong) = hands.test(unit).map_err(End::Later)?;
                unit.differences = wrong;
                unit.failed = checks.into_iter().filter(|check| !check.passed).collect();
                if unit.failed.is_empty() {
                    unit.checked = Some(commit);
                    At::Check
                } else if unit.commits.is_empty() {
                    // Nothing was changed, so master itself fails: no unit can land on it.
                    return Err(End::Stopped(format!("{} fails without a change", unit.failed[0].name)));
                } else {
                    failed_round(unit)
                }
            }
            At::Check => check(unit, hands)?,
            At::Revert => {
                hands.revert(unit)?;
                unit.checked = None;
                unit.commits.clear();
                At::Land
            }
            At::Land => {
                hands.land(unit).map_err(End::Later)?;
                return Ok(());
            }
        };
    }
}

/// Where a unit goes whose last repair did not pass.
fn failed_round(unit: &mut Unit) -> At {
    if unit.rounds < ROUNDS {
        return At::Repair;
    }
    let why = format!("{ROUNDS} repairs did not pass: {}", unit.failed[0].name);
    unit.park(|_| true, &why);
    At::Revert
}

fn read(unit: &mut Unit, hands: &mut dyn Hands) -> Result<(), End> {
    let by = hands.name(Role::Reviewer);
    let open: Vec<String> =
        unit.rows.iter().filter(|r| r.state == State::Open).map(|r| r.function.clone()).collect();
    let answer = hands.agent(Role::Reviewer, &unit.request(Role::Reviewer))?;
    let given: Opinions<Finding> = opinions(answer, &open)?;
    unit.add(&given.questions).map_err(|e| End::Later(format!("the reviewer's question: {e}")))?;
    for opinion in given.functions {
        for row in unit.rows.iter_mut().filter(|row| row.function == opinion.function) {
            row.state = if opinion.verdict == Finding::Fine { State::Check } else { State::Repair };
            (row.read_by, row.note) = (by.clone(), opinion.why.clone());
        }
    }
    hands.save(unit)?;
    Ok(())
}

fn repair(unit: &mut Unit, hands: &mut dyn Hands) -> Result<At, End> {
    let answer = hands.agent(Role::Repairer, &unit.request(Role::Repairer))?;
    let repaired: Repaired =
        serde_json::from_value(answer).map_err(|e| End::Later(format!("the repairer's result: {e}")))?;
    let commit = match repaired {
        Repaired::Commit { commit, notes } => {
            // Also when it is refused: it is in the clone, and is taken back with the others.
            unit.commits.push(commit.clone());
            unit.notes.push(notes);
            commit
        }
        Repaired::Nothing { nothing } => {
            unit.notes.push(nothing);
            String::new()
        }
    };
    unit.written_by = Some(hands.name(Role::Repairer));
    unit.rounds += 1;
    unit.answered = false;
    if let Err(why) = hands.accept(unit, &commit) {
        unit.failed = vec![Check { name: "the commit".to_owned(), passed: false, detail: json!(why) }];
        return Ok(failed_round(unit));
    }
    Ok(At::Test)
}

fn check(unit: &mut Unit, hands: &mut dyn Hands) -> Result<At, End> {
    let by = hands.name(Role::Checker);
    let first = |row: &Row| unit.written_by.clone().unwrap_or_else(|| row.read_by.clone());
    if let Some(row) = unit.rows.iter().find(|row| first(row) == by) {
        return Err(End::Stopped(format!("{by} wrote or first read {}: name another checker", row.function)));
    }
    let answer = hands.agent(Role::Checker, &unit.request(Role::Checker))?;
    let given: Opinions<Judgement> = opinions(answer, &unit.functions())?;
    if !given.questions.is_empty() && !unit.answered {
        unit.add(&given.questions).map_err(|e| End::Later(format!("the checker's question: {e}")))?;
        // The checker judges once more, with the answers among the differences.
        unit.answered = true;
        return Ok(At::Ask);
    }
    let rejected = given.functions.iter().any(|opinion| opinion.verdict == Judgement::Reject);
    let head = unit.checked.clone().unwrap_or_default();
    let changed = !unit.commits.is_empty();
    for opinion in given.functions {
        for row in unit.rows.iter_mut().filter(|row| row.function == opinion.function) {
            row.note = opinion.why.clone();
            if opinion.verdict == Judgement::Ok {
                row.state = State::Ticked;
                (row.checked_by, row.commit) = (by.clone(), head.clone());
            } else {
                row.state = State::Repair;
            }
        }
    }
    if hands.name(Role::Repairer).is_empty() {
        // The next checker is another model than the one that objected.
        unit.rows.iter_mut().filter(|row| row.state == State::Repair).for_each(|row| row.read_by = by.clone());
        return Ok(At::Land);
    }
    if !unit.any(State::Repair) {
        return Ok(At::Land);
    }
    if unit.rounds < ROUNDS {
        return Ok(At::Repair);
    }
    if rejected && changed {
        // The opinions were given on code that is taken back now, the ticks among them.
        unit.park(|row| row.state == State::Ticked, "its unit was taken back; read it alone");
        unit.park(|row| row.state == State::Repair, "");
        return Ok(At::Revert);
    }
    unit.park(|row| row.state == State::Repair, "");
    Ok(At::Land)
}

/// Pulls. Another run may have ticked its functions meanwhile: where only the two lists conflict,
/// master's stand, and this unit's rows are written into them afterwards.
fn pull_lists(root: &Path) -> Result<(), String> {
    let Err(why) = git(root, &["pull", "-q", "--no-rebase", "--no-edit"]) else { return Ok(()) };
    let open = git(root, &["diff", "--name-only", "--diff-filter=U"])?;
    let mut files = open.lines().peekable();
    if files.peek().is_none() || files.any(|file| ![LIST, LEFT].contains(&file)) {
        let _ = git(root, &["merge", "--abort"]);
        return Err(why);
    }
    for file in open.lines() {
        git(root, &["checkout", "-q", "--theirs", "--", file])?;
        git(root, &["add", "--", file])?;
    }
    git(root, &["commit", "-q", "--no-edit"]).map(drop)
}

/// Whether two answers are numbers a few units in the last place apart.
fn last_bit(excel: &Value, ours: &Value) -> bool {
    let bits = |answer: &Value| {
        let bits = u64::from_str_radix(answer["value"].as_str()?.strip_prefix("0x")?, 16).ok()?;
        let whole = (bits & !(1 << 63)) as i64;
        Some(if bits >> 63 == 1 { -whole } else { whole })
    };
    let apart = |(a, b): (i64, i64)| a.abs_diff(b) <= 64;
    excel["spill"].is_null() && ours["spill"].is_null() && bits(excel).zip(bits(ours)).is_some_and(apart)
}

/// The leftovers file with the rows of `unit`'s ticked functions put afresh.
fn leftovers(old: &str, unit: &Unit) -> String {
    let ticked: Vec<&Row> = unit.rows.iter().filter(|row| row.state == State::Ticked).collect();
    let mut rows: BTreeSet<String> = old
        .lines()
        .skip(1)
        .filter(|line| !ticked.iter().any(|row| line.split('\t').next() == Some(&row.function)))
        .map(str::to_owned)
        .collect();
    for row in ticked {
        for wrong in differences_of(&unit.differences, &row.function) {
            let kind = if wrong["excel"]["outcome"].is_string() {
                "no-answer"
            } else if last_bit(&wrong["excel"], &wrong["dna_calc"]) {
                "last-bit"
            } else {
                "other"
            };
            let text = |value: &Value| plain(value.as_str().unwrap_or(&value.to_string()));
            let shown = |value: &Value| match text(value) {
                answer if names_a_folder(&answer) => "names a folder, not shown".to_owned(),
                answer => answer,
            };
            rows.insert(
                [&row.function, kind, &row.bead, &text(&wrong["id"]), &text(&wrong["formula"]),
                    &shown(&wrong["excel"]), &shown(&wrong["dna_calc"])]
                .join("\t"),
            );
        }
    }
    std::iter::once(LEFT_HEAD.to_owned()).chain(rows).collect::<Vec<_>>().join("\n") + "\n"
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Agent {
    argv: Vec<String>,
    minutes: u64,
    #[serde(default)]
    prints: bool,
}

/// The JSON an agent printed, with or without a code fence round it.
fn printed(text: &str) -> Result<Value, String> {
    let text = text.trim();
    let inner = text.strip_prefix("```json").or_else(|| text.strip_prefix("```"));
    let text = inner.and_then(|text| text.strip_suffix("```")).unwrap_or(text);
    serde_json::from_str(text).map_err(|e| format!("what it printed is not the JSON asked for: {e}"))
}

/// The clone, the Excel service and the agents.
struct Real {
    clone: Clone_,
    agents: BTreeMap<String, Agent>,
    roles: [String; 3],
    client: Option<Client>,
    calls: usize,
}

/// Runs `command` for at most `limit`; ends it with everything it started when that is over.
fn run_limited(command: &mut Command, limit: Duration) -> Result<bool, String> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    let mut child = command.spawn().map_err(|e| format!("{command:?}: {e}"))?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(status.success());
        }
        if started.elapsed() > limit {
            #[cfg(unix)]
            let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", child.id())]).status();
            let _ = child.kill();
            let _ = child.wait();
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

impl Real {
    fn open_changes(&self) -> Result<Vec<String>, String> {
        let status = git(&self.clone.root, &["status", "--porcelain", "--untracked-files=no"])?;
        Ok(status.lines().filter(|line| !line.contains(CASES)).map(str::to_owned).collect())
    }

    /// The repairs as patches, for a checker that cannot run git. Kept questions are not shown.
    fn changes(&self, commits: Option<&Vec<Value>>) -> Result<String, String> {
        let mut out = String::new();
        for commit in commits.into_iter().flatten().filter_map(Value::as_str) {
            let kept = format!(":(exclude){CASES}");
            out += &git(&self.clone.root, &["show", "--format=%H%n%B", commit, "--", ".", &kept])?;
        }
        Ok(out)
    }

    /// Puts uncommitted changes where `git stash list` shows them.
    fn put_aside(&self, label: &str) -> Result<(), String> {
        if !self.open_changes()?.is_empty() {
            git(&self.clone.root, &["stash", "push", "-q", "-m", label])?;
        }
        Ok(())
    }

    fn judged(&self, harness: &Path, unit: &Unit, all: bool, end: &str) -> Result<Value, String> {
        let functions = if all { Vec::new() } else { unit.functions() };
        self.clone.judge(harness, &functions, end)
    }

    /// Brings the list and the leftovers up to date on what master holds now, and pushes them.
    fn tick(&self, unit: &Unit) -> Result<(), String> {
        let root = &self.clone.root;
        let named = |state: State| {
            let rows = unit.rows.iter().filter(|row| row.state == state);
            rows.map(|row| row.function.as_str()).collect::<Vec<_>>().join(" ")
        };
        let message = format!("{}: function sweep: ticked [{}], parked [{}]", unit.rows[0].bead,
            named(State::Ticked), named(State::Parked));
        put(&self.clone, &[LIST, LEFT], &message, || {
            let mut rows = read_list(&file_text(root, LIST)?)?;
            for done in &unit.rows {
                let row = rows.iter_mut().find(|row| row.function == done.function);
                *row.ok_or_else(|| format!("{} is not in the list", done.function))? = done.clone();
            }
            put_text(root, LIST, &write_list(&rows))?;
            put_text(root, LEFT, &leftovers(&file_text(root, LEFT)?, unit))
        })
    }
}

fn file_text(root: &Path, file: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))
}

fn put_text(root: &Path, file: &str, text: &str) -> Result<(), String> {
    std::fs::write(root.join(file), text).map_err(|e| format!("{file}: {e}"))
}

/// Pulls, lets `edit` change `files` as master has them, commits and pushes; from the start again when
/// another lane pushed meanwhile.
fn put(clone: &Clone_, files: &[&str], message: &str, edit: impl Fn() -> Result<(), String>) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..REPAIRS {
        pull_lists(&clone.root)?;
        edit()?;
        clone.commit(&clone.root, &files.iter().map(|file| (*file).to_owned()).collect::<Vec<_>>(), message)?;
        match git(&clone.root, &["push", "-q", "origin", "HEAD:master"]) {
            Ok(_) => return Ok(()),
            Err(why) => last = why,
        }
    }
    Err(format!("the push of the list was refused: {last}"))
}

/// The ticked functions of the list, or those of `names`, as a unit whose differences go into the leftovers.
fn ticked(rows: Vec<Row>, names: &[String]) -> Result<Unit, String> {
    let is_ticked = |name: &String| rows.iter().any(|row| row.function == *name && row.state == State::Ticked);
    if let Some(name) = names.iter().find(|name| !is_ticked(name)) {
        return Err(format!("{name} is not a ticked function: the sweep lists its differences when it ticks it"));
    }
    let wanted = |row: &Row| row.state == State::Ticked && (names.is_empty() || names.contains(&row.function));
    Ok(Unit::new("leftovers", rows.into_iter().filter(wanted).collect()))
}

/// Writes the leftovers of ticked functions afresh from the kept Excel answers, which other lanes add to.
fn refresh(clone: &Clone_, names: &[String]) -> Result<(), String> {
    let named = if names.is_empty() { "all ticked functions".to_owned() } else { names.join(" ") };
    put(clone, &[LEFT], &format!("dc-mdn6p: what is left of {named}, judged again"), || {
        git(&clone.evidence(), &["pull", "-q", "--no-rebase", "--no-edit"])?;
        let mut unit = ticked(read_list(&file_text(&clone.root, LIST)?)?, names)?;
        let report = clone.judge(&clone.build()?, names, "judge")?;
        unit.differences = report["differences"].as_array().cloned().unwrap_or_default();
        put_text(&clone.root, LEFT, &leftovers(&file_text(&clone.root, LEFT)?, &unit))
    })
}

/// One run a clone, however its folder is called; the lock goes with the process.
fn alone(ws: &Workspace) -> Result<std::fs::File, String> {
    let lock = std::fs::File::create(ws.target_dir().join("cells-sweep.lock")).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| "another sweep works in this clone".to_owned())?;
    Ok(lock)
}

/// The log of the agent that runs this, for the commits.
fn own_log() -> Option<String> {
    std::env::var("DNACALC_AGENT_LOG").ok().map(|log| format!("Agent-Log: {log}"))
}

impl Hands for Real {
    fn save(&mut self, unit: &Unit) -> Result<(), String> {
        write_json(&self.clone.file("unit.json"), unit)
    }

    fn name(&self, role: Role) -> String {
        self.roles[role as usize].clone()
    }

    fn agent(&mut self, role: Role, request: &Value) -> Result<Value, End> {
        let name = self.name(role);
        let agent = &self.agents[&name];
        let before = self.clone.head()?;
        let mut why = String::new();
        for _ in 0..2 {
            self.calls += 1;
            let stem = format!("{}-{}", crate::accept::utc_now().replace(':', ""), self.calls);
            let path = |end: &str| self.clone.file(&format!("{stem}.{name}.{end}"));
            let (asked, result, log) = (path("request.json"), path("result.json"), path("log"));
            let mut request = request.clone();
            if role == Role::Checker {
                request["changes"] = json!(self.changes(request["commits"].as_array())?);
            }
            if !why.is_empty() {
                request["last_result_refused"] = json!(why);
            }
            write_json(&asked, &request)?;
            let answer = if agent.prints {
                "Shell commands are refused and end your run: read and search files only with your file tools. \
                 There is no result file: your whole answer must be that JSON and nothing else.".to_owned()
            } else {
                format!("Write the result as JSON to {}.", result.display())
            };
            let prompt = format!("Work in the clone {}. Your task is in the JSON file {}. Read it in full and do it. {answer}",
                self.clone.root.display(), asked.display());
            let argv: Vec<String> = agent.argv.iter().map(|part| {
                part.replace("{prompt}", &prompt).replace("{request}", &asked.display().to_string())
                    .replace("{result}", &result.display().to_string())
            }).collect();
            let shown = |e: std::io::Error| format!("{}: {e}", log.display());
            let file = std::fs::File::create(&log).map_err(shown)?;
            let mut command = Command::new(&argv[0]);
            command.args(&argv[1..]).current_dir(&self.clone.root).stdin(Stdio::null());
            let own = || std::fs::File::create(&result).map_err(|e| format!("{}: {e}", result.display()));
            let out = if agent.prints { own()? } else { file.try_clone().map_err(shown)? };
            command.stderr(file).stdout(out);
            let ended = run_limited(&mut command, Duration::from_secs(agent.minutes * 60))?;
            if role != Role::Repairer {
                if self.clone.head()? != before {
                    return Err(End::Stopped(format!("{name} committed while it only had to read: {}", log.display())));
                }
                self.put_aside(&stem)?;
            }
            let given = if agent.prints {
                std::fs::read_to_string(&result).map_err(|e| e.to_string()).and_then(|text| printed(&text))
            } else {
                read_json::<Value>(&result)
            };
            match given {
                Ok(answer) => return Ok(answer),
                Err(e) => why = format!("{e}; the program ended well: {ended}"),
            }
        }
        Err(End::Later(format!("{name} gave no result: {why}")))
    }

    fn ask(&mut self, work: &mut Work) -> Result<(), End> {
        let Some(client) = &self.client else {
            return Err(End::Later("the Excel service is not connected".to_owned()));
        };
        let patience = Patience { answer: QUEUE, pause: Duration::from_secs(60), rounds: 10 };
        let mut asked = Ok(());
        for _ in 0..REPAIRS {
            asked = ask_step(work, client, &patience, &mut self.clone);
            // An Excel that ended is a find, held and named in the state; the others are asked.
            if !matches!(asked, Err(End::Stopped(_))) {
                break;
            }
        }
        // What was answered is kept whatever happened to the rest.
        for batch in &work.batches {
            if batch.questions.iter().any(|item| matches!(item.asked, Asked::Answered(_))) {
                self.clone.record(batch)?;
            }
        }
        match asked {
            Err(End::Stopped(_)) => Ok(()),
            other => other,
        }
    }

    fn baseline(&mut self, unit: &Unit) -> Result<(String, Vec<Value>), String> {
        if let Some(line) = self.open_changes()?.first() {
            return Err(format!("the clone holds an uncommitted change: {line}"));
        }
        git(&self.clone.root, &["pull", "-q", "--no-rebase", "--no-edit"])?;
        let evidence = self.clone.evidence();
        git(&evidence, &["pull", "-q", "--no-rebase", "--no-edit"])?;
        let base = Bench::baseline(&mut self.clone)?;
        Ok((base, self.wrong(unit)?))
    }

    fn wrong(&mut self, unit: &Unit) -> Result<Vec<Value>, String> {
        let report = self.judged(&self.clone.file("before"), unit, false, "judge-start")?;
        Ok(report["differences"].as_array().cloned().unwrap_or_default())
    }

    fn accept(&mut self, unit: &Unit, commit: &str) -> Result<(), String> {
        if commit.is_empty() {
            return match self.open_changes()?.first() {
                Some(line) => Err(format!("the repairer left an uncommitted change: {line}")),
                None => Ok(()),
            };
        }
        let mut work = unit.questions.clone();
        work.base = unit.base.clone();
        Bench::accept(&mut self.clone, &work, commit)?;
        let changed = self.clone.changed(unit.base.as_deref().unwrap_or_default(), commit)?;
        match changed.iter().find(|file| [LIST, LEFT].contains(&file.as_str())) {
            Some(file) => Err(format!("the repair changes {file}")),
            None => Ok(()),
        }
    }

    fn test(&mut self, unit: &Unit) -> Result<(Vec<Check>, String, Vec<Value>), String> {
        self.clone.commit_kept(&unit.questions)?;
        let base = unit.base.as_deref().ok_or("no base commit")?;
        let head = self.clone.head()?;
        let all = self.clone.changed(base, &head)?.iter().any(|file| shared(file));
        let before = self.judged(&self.clone.file("before"), unit, all, "judge-before")?;
        let now = self.judged(&self.clone.build()?, unit, all, "judge")?;
        let worse = worse(&before, &now);
        let kept = Check {
            name: "the kept Excel answers".to_owned(),
            passed: worse.is_empty(),
            detail: json!({"newly_wrong": worse.len(), "rows": worse.into_iter().take(60).collect::<Vec<_>>()}),
        };
        let mut checks = vec![kept];
        if !unit.commits.is_empty() {
            checks.push(self.clone.check()?);
        }
        Ok((checks, head, now["differences"].as_array().cloned().unwrap_or_default()))
    }

    fn revert(&mut self, unit: &Unit) -> Result<(), String> {
        self.put_aside(&unit.name)?;
        let base = unit.base.as_deref().ok_or("no base commit")?;
        let args = ["log", "--no-merges", "--format=%H", "HEAD", "--not", base, "origin/master"];
        for commit in git(&self.clone.root, &args)?.lines() {
            let files = git(&self.clone.root, &["show", "--format=", "--name-only", commit])?;
            // Excel's kept answers stay.
            if files.lines().all(|file| file.is_empty() || file.starts_with(CASES)) {
                continue;
            }
            git(&self.clone.root, &["revert", "--no-edit", commit]).inspect_err(|_| {
                let _ = git(&self.clone.root, &["revert", "--abort"]);
            })?;
        }
        Ok(())
    }

    fn land(&mut self, unit: &Unit) -> Result<(), String> {
        let mut work = unit.questions.clone();
        work.checked = unit.checked.clone();
        if !unit.commits.is_empty() || !work.batches.is_empty() {
            Bench::land(&mut self.clone, &work)?;
        }
        self.tick(unit)?;
        let _ = std::fs::remove_file(self.clone.file("before"));
        std::fs::rename(self.clone.file("unit.json"), self.clone.file("done.json")).map_err(|e| e.to_string())
    }
}

#[derive(Default)]
struct Wanted {
    families: Vec<String>,
    functions: Vec<String>,
    size: usize,
    parked: bool,
    recheck: bool,
    /// Nobody is there to repair.
    reads_only: bool,
    checker: String,
}

/// The next unit: functions of one family in one state, in the order of the list. A function that
/// waits for a repair or a check comes before one nobody has read.
fn next_unit(rows: &[Row], wanted: &Wanted, tried: &BTreeSet<String>) -> Vec<Row> {
    let fits = |row: &&Row| {
        let family = row.family.to_lowercase();
        (wanted.families.is_empty() || wanted.families.iter().any(|f| family.contains(&f.to_lowercase())))
            && (wanted.functions.is_empty() || wanted.functions.contains(&row.function))
            && !tried.contains(&row.function)
    };
    if wanted.recheck {
        let first = rows.iter().find(|row| fits(row));
        let same = |row: &&Row| first.is_some_and(|first| row.family == first.family);
        let mut unit: Vec<Row> = rows.iter().filter(fits).filter(same).take(wanted.size).cloned().collect();
        unit.iter_mut().for_each(|row| row.state = State::Open);
        return unit;
    }
    // A checker does not judge what it read first.
    let own = |row: &&Row| row.state == State::Check && row.read_by == wanted.checker;
    let states = [State::Check, State::Repair, State::Open, State::Parked];
    for state in states.iter().take(if wanted.parked { 4 } else { 3 }) {
        let mut left = rows.iter().filter(fits).filter(|row| row.state == *state && !own(row));
        if wanted.reads_only && matches!(state, State::Repair | State::Parked) {
            continue;
        }
        if let Some(first) = left.next() {
            let same = left.filter(|row| row.family == first.family);
            let mut unit: Vec<Row> = std::iter::once(first).chain(same).take(wanted.size).cloned().collect();
            for row in &mut unit {
                if row.state == State::Parked {
                    row.state = State::Repair;
                }
            }
            return unit;
        }
    }
    Vec::new()
}

fn status(rows: &[Row]) -> String {
    let count = |of: &dyn Fn(&Row) -> bool| rows.iter().filter(|row| of(row)).count();
    let mut out = format!("{} of {} functions ticked\n", count(&|r| r.state == State::Ticked), rows.len());
    for (state, text) in STATES {
        out += &format!("{text:<9} {:>4}\n", count(&|r| r.state == state));
    }
    for row in rows.iter().filter(|row| row.state != State::Ticked) {
        out += &format!("{:<9} {:<26} {:<28} {}\n", row.state.text(), row.function, row.family,
            row.note.chars().take(100).collect::<String>());
    }
    out
}

/// Puts `names`, repaired elsewhere by the model `by`, before the second model.
fn landed(rows: &mut [Row], by: &str, note: &str, names: &[String]) -> Result<(), String> {
    for name in names {
        let row = rows.iter_mut().find(|row| row.function == *name).ok_or(format!("{name} is not in the list"))?;
        if matches!(row.state, State::Ticked | State::Deferred) {
            return Err(format!("{name} is {}", row.state.text()));
        }
        (row.state, row.read_by, row.note) = (State::Check, by.to_owned(), note.to_owned());
    }
    Ok(())
}

fn start(args: &[String]) -> Result<ExitCode, String> {
    let ws = Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?;
    let list = || {
        let text = std::fs::read_to_string(ws.root.join(LIST)).map_err(|e| format!("{LIST}: {e}"))?;
        read_list(&text)
    };
    if args.first().is_some_and(|verb| verb == "status") && args.len() == 1 {
        print!("{}", status(&list()?));
        return Ok(ExitCode::SUCCESS);
    }
    if let [verb, by, note, names @ ..] = args
        && verb == "landed"
        && !names.is_empty()
    {
        let mut rows = list()?;
        landed(&mut rows, by, note, names)?;
        std::fs::write(ws.root.join(LIST), write_list(&rows)).map_err(|e| format!("{LIST}: {e}"))?;
        return Ok(ExitCode::SUCCESS);
    }
    if let [verb, names @ ..] = args
        && verb == "leftovers"
    {
        let _lock = alone(&ws)?;
        let folder = ws.target_dir().join("cells-leftovers");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let trailers = own_log().into_iter().collect();
        let clone = Clone_ { root: ws.root.clone(), folder, function: String::new(), repairer: None, trailers };
        refresh(&clone, names)?;
        return Ok(ExitCode::SUCCESS);
    }
    let [verb, folder, options @ ..] = args else { return Err("a verb is required".to_owned()) };
    if verb != "run" || folder.starts_with("--") {
        return Err(format!("unknown verb {verb}, or no folder"));
    }
    let mut wanted = Wanted { size: 4, ..Wanted::default() };
    let (mut agents, mut units, mut trailers) = (None, usize::MAX, Vec::new());
    let mut again: Option<usize> = None;
    let mut roles: [Option<String>; 3] = [None, None, None];
    let mut it = options.iter();
    while let Some(arg) = it.next() {
        if arg == "--parked" || arg == "--recheck" {
            if arg == "--parked" { wanted.parked = true } else { wanted.recheck = true }
            continue;
        }
        let value = it.next().ok_or_else(|| format!("{arg} needs a value"))?.clone();
        let number = || value.parse::<usize>().ok().filter(|n| *n > 0).ok_or(format!("{arg} {value}: not a count"));
        match arg.as_str() {
            "--agents" => agents = Some(read_json::<BTreeMap<String, Agent>>(Path::new(&value))?),
            "--reviewer" => roles[0] = Some(value),
            "--repairer" => roles[1] = Some(value),
            "--checker" => roles[2] = Some(value),
            "--family" => wanted.families.push(value),
            "--function" => wanted.functions.push(value),
            "--size" => wanted.size = number()?,
            "--units" => units = number()?,
            "--again-after" => again = Some(number()?),
            "--trailer" => trailers.push(value),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let agents = agents.ok_or("--agents is required")?;
    let [Some(reviewer), repairer, Some(checker)] = roles else {
        return Err("--reviewer and --checker are required".to_owned());
    };
    wanted.reads_only = repairer.is_none();
    let repairer = repairer.unwrap_or_default();
    if checker == reviewer || checker == repairer {
        return Err("the checker must be another model than the reviewer and the repairer".to_owned());
    }
    if wanted.recheck && wanted.functions.is_empty() {
        return Err("--recheck needs the functions, with --function".to_owned());
    }
    wanted.checker = checker.clone();
    let roles = [reviewer, repairer, checker];
    if let Some(name) = roles.iter().find(|name| !name.is_empty() && agents.get(*name).is_none_or(|agent| agent.argv.is_empty())) {
        return Err(format!("the agents file has no program for {name}"));
    }
    let known = list()?;
    if let Some(name) = wanted.functions.iter().find(|name| !known.iter().any(|row| row.function == **name)) {
        return Err(format!("{name} is not in the list"));
    }
    let folder = std::path::absolute(folder).map_err(|e| format!("{folder}: {e}"))?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let _lock = alone(&ws)?;
    trailers.extend(own_log());
    let client = crate::fuzz::oracle::connect_client(None).map_err(|why| eprintln!("Excel: {why}")).ok();
    let clone = Clone_ { root: ws.root.clone(), folder, function: String::new(), repairer: None, trailers };
    let mut hands = Real { clone, agents, roles, client, calls: 0 };
    let mut idle = 0;
    loop {
        let before = write_list(&list()?);
        let (code, done) = round(&mut hands, &wanted, &list, units)?;
        units = units.saturating_sub(done);
        idle = if write_list(&list()?) == before { idle + 1 } else { 0 };
        let Some(minutes) = again.filter(|_| code == 3 && units > 0 && idle < 3) else {
            return Ok(ExitCode::from(code));
        };
        std::thread::sleep(Duration::from_secs(minutes as u64 * 60));
    }
}

/// Goes once through what is to be done: the exit code, and how many units landed.
fn round(
    hands: &mut Real,
    wanted: &Wanted,
    list: &dyn Fn() -> Result<Vec<Row>, String>,
    units: usize,
) -> Result<(u8, usize), String> {
    let (mut tried, mut later, mut done) = (BTreeSet::new(), false, 0);
    // What a stopped run left is finished first: its commits are in this clone.
    let left: Vec<PathBuf> = std::fs::read_dir(&hands.clone.folder).map_err(|e| e.to_string())?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.to_string_lossy().ends_with(".unit.json"))
        .collect();
    let mut left: Vec<Unit> = left.iter().map(|path| read_json(path)).collect::<Result<_, _>>()?;
    left.sort_by_key(|unit| (!unit.commits.is_empty(), std::cmp::Reverse(unit.name.clone())));
    for _ in 0..units {
        let mut unit = if let Some(unit) = left.pop() {
            unit
        } else {
            let rows = next_unit(&list()?, wanted, &tried);
            let Some(first) = rows.first() else { break };
            let name = format!("{}-{}", first.function, crate::accept::utc_now()[..16].replace([':', '-'], ""));
            Unit::new(&name, rows)
        };
        tried.extend(unit.functions());
        hands.clone.function = unit.name.clone();
        let end = unit_on(&mut unit, hands);
        println!("{}: {:?}: {}", unit.name, unit.at,
            unit.rows.iter().map(|r| format!("{} {}", r.function, r.state.text())).collect::<Vec<_>>().join(", "));
        match end {
            Ok(()) => done += 1,
            Err(End::Later(why) | End::Awaits(why)) => {
                println!("  not on master yet: {why}");
                later = true;
                // Its commits are in the clone, so nothing else may start on top of them; and
                // where the clone could not be made ready, the next unit would fail too.
                if !unit.commits.is_empty() || unit.base.is_none() {
                    break;
                }
            }
            Err(End::Stopped(why)) => {
                println!("  stopped: {why}");
                return Ok((5, done));
            }
            Err(End::Landed) => return Err("a unit ended as a function does".to_owned()),
        }
    }
    Ok((if later { 3 } else { 0 }, done))
}

pub fn run(args: &[String]) -> ExitCode {
    start(args).unwrap_or_else(|e| {
        eprintln!("xtask cells sweep: {e}\n{USAGE}");
        ExitCode::from(2)
    })
}

#[cfg(test)]
mod tests;
