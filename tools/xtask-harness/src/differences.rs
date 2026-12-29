//! `cargo xtask differences`: every case where DNA Calc and a recorded Excel answer disagree, each with a cause and
//! a decision (dc-1lmbf). How the lists are kept, by whom and when: docs/maintenance/RESULTS.md.
//!
//! Two files, one written by this program and one by whoever looks into a difference:
//!
//! | File | What it holds |
//! |---|---|
//! | [`LIST`] | One row for each case that differs today, from all three comparisons: the kept cell cases, the function bank and the workbook corpus. Only `measure` and `gather` write it |
//! | [`CAUSES`] | One entry for each cause: which cases it explains, what was decided, the bead that holds the work, and the sentence readers see |
//!
//! `measure FOLDER` runs the three comparisons on this commit, leaves their reports in FOLDER, and writes [`LIST`],
//! `witness-status.tsv` and the corpus count in `docs/plan/RELEASES.md`. `gather FOLDER` writes [`LIST`] from the reports that are there. `status` prints what needs
//! somebody, and `status --json` the same for a program. None of them gates a commit.
//!
//! A case belongs to the first cause whose `match` fits it. A case without one is *new*: nobody has looked yet.
use crate::cell_work::names_a_folder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub const LIST: &str = "crates/calc-func/differences.tsv";
pub const CAUSES: &str = "crates/calc-func/difference-causes.json";
/// Its line with the corpus count is measured here too.
const RELEASES: &str = "docs/plan/RELEASES.md";
const HEAD: &str = "cause\tfunction\tkind\tsource\tcase\tformula\texcel\tours";
const NEW: &str = "new";
/// A long formula is cut in the list; its case has it whole.
const SHOWN: usize = 240;
pub const USAGE: &str = "\
usage: cargo xtask differences status [--json]
       cargo xtask differences measure <folder> [--profile dev|release|perf]
       cargo xtask differences gather <folder>";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// Our code is wrong: `bead` holds the repair.
    Repair,
    /// We can't tell yet, or the recorded answer is in doubt: `bead` holds the question for Excel.
    Ask,
    /// Excel's versions differ: DNA Calc gives the answer of the version it is set to, and both are kept.
    Version,
    /// Excel's answer follows something outside the formula, such as what it calculated before.
    Varies,
    /// The recorded answer is at fault: asked again, Excel gives ours. `why` names the later answer. No page shows it.
    Recording,
    /// Understood and left as it is. `reader` says what happens and `why` the reason to leave it.
    Documented,
}

impl Decision {
    fn open(self) -> bool {
        matches!(self, Decision::Repair | Decision::Ask)
    }
}

/// Which cases a cause explains: every pattern given must fit, `*` standing for any text.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Match {
    source: Option<String>,
    kind: Option<String>,
    function: Option<String>,
    case: Option<String>,
    formula: Option<String>,
    excel: Option<String>,
    ours: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cause {
    id: String,
    decision: Decision,
    /// The functions at fault, whose pages show it; `-` for the calculation itself. A case that merely uses another function is not held against that one.
    functions: Vec<String>,
    #[serde(default)]
    bead: String,
    /// How many cases the decision was made on. More than that is news: a pattern must not hide a new fault.
    cases: usize,
    /// The day of the decision.
    decided: String,
    /// What a reader of the function's page is told.
    reader: String,
    /// What is known, and what was tried.
    #[serde(default)]
    why: String,
    r#match: Vec<Match>,
}

/// One case that differs.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Row {
    cause: String,
    function: String,
    kind: String,
    source: String,
    case: String,
    formula: String,
    excel: String,
    ours: String,
}

/// Whether `text` fits `pattern`, in which `*` stands for any text.
fn fits(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else { return false };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else { return rest.is_empty() };
    for part in parts {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

impl Match {
    fn fits(&self, row: &Row) -> bool {
        [
            (&self.source, &row.source),
            (&self.kind, &row.kind),
            (&self.function, &row.function),
            (&self.case, &row.case),
            (&self.formula, &row.formula),
            (&self.excel, &row.excel),
            (&self.ours, &row.ours),
        ]
        .into_iter()
        .all(|(pattern, text)| pattern.as_deref().is_none_or(|pattern| fits(pattern, text)))
    }
}

fn calls(formula: &str, function: &str) -> bool {
    crate::cell_context::judged(&[function.to_owned()], &json!({"function": "", "formula": formula}))
}

/// Gives each row its cause, and holds it against the function at fault.
fn explain(rows: &mut [Row], causes: &[Cause]) {
    for row in rows {
        let Some(cause) = causes.iter().find(|cause| cause.r#match.iter().any(|m| m.fits(row))) else {
            row.cause = NEW.to_owned();
            continue;
        };
        row.cause.clone_from(&cause.id);
        if !cause.functions.contains(&row.function)
            && let Some(at_fault) = cause.functions.iter().find(|f| calls(&row.formula, f)).or(cause.functions.first())
        {
            row.function.clone_from(at_fault);
        }
    }
}

fn read_causes(text: &str) -> Result<Vec<Cause>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        causes: Vec<Cause>,
    }
    let File { causes } = serde_json::from_str(text).map_err(|e| format!("{CAUSES}: {e}"))?;
    let mut seen = BTreeSet::from([NEW.to_owned()]);
    for cause in &causes {
        let wrong = if !seen.insert(cause.id.clone()) {
            "has an id that is taken"
        } else if cause.functions.is_empty() {
            "names no function"
        } else if cause.decision.open() && cause.bead.is_empty() {
            "waits for work and names no bead that holds it"
        } else if cause.reader.trim().is_empty() {
            "has no sentence for readers"
        } else if matches!(cause.decision, Decision::Documented | Decision::Recording) && cause.why.trim().is_empty() {
            "is settled without a reason"
        } else if cause.r#match.is_empty() {
            "matches nothing"
        } else {
            continue;
        };
        return Err(format!("{CAUSES}: {} {wrong}", cause.id));
    }
    Ok(causes)
}

fn write_list(mut rows: Vec<Row>) -> String {
    rows.sort();
    rows.dedup();
    let line = |r: &Row| {
        [&r.cause, &r.function, &r.kind, &r.source, &r.case, &r.formula, &r.excel, &r.ours].map(String::as_str).join("\t")
    };
    std::iter::once(HEAD.to_owned()).chain(rows.iter().map(line)).collect::<Vec<_>>().join("\n") + "\n"
}

fn read_list(text: &str) -> Result<Vec<Row>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return Err(format!("{LIST} does not start with {HEAD}"));
    }
    let row = |line: &str| {
        let cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
        let [cause, function, kind, source, case, formula, excel, ours] =
            <[String; 8]>::try_from(cells).map_err(|_| format!("{LIST}: not eight columns: {line}"))?;
        Ok(Row { cause, function, kind, source, case, formula, excel, ours })
    };
    lines.map(row).collect()
}

/// One line of text that names no folder of the Excel machine.
fn shown(value: &Value) -> String {
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    if names_a_folder(&text) {
        return "names a folder, not shown".to_owned();
    }
    cut(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn cut(text: &str) -> String {
    if text.chars().count() <= SHOWN {
        return text.to_owned();
    }
    text.chars().take(SHOWN).collect::<String>() + "…"
}

/// An answer as the list shows it: the value alone where nothing spilled.
fn answer(value: &Value) -> String {
    match (&value["value"], &value["spill"]) {
        (Value::String(text), Value::Null) => shown(&json!(text)),
        _ if value.is_null() => "-".to_owned(),
        _ => shown(value),
    }
}

/// Numbers as their distance in representable values, when both answers are finite numbers.
fn ulps(excel: &str, ours: &str) -> Option<u64> {
    let place = |text: &str| {
        let bits = u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()?;
        let size = i128::from(bits & !(1 << 63));
        f64::from_bits(bits).is_finite().then_some(if bits >> 63 == 1 { -size } else { size })
    };
    u64::try_from((place(excel)? - place(ours)?).unsigned_abs()).ok()
}

fn kind(excel: &str, ours: &str) -> &'static str {
    if ours.starts_with("fault:") || ours.starts_with("refused") {
        "refused"
    } else {
        match ulps(excel, ours) {
            Some(1..=16) => "last-bit",
            Some(_) => "number",
            None => "other",
        }
    }
}

/// The first function a formula calls.
fn outermost(formula: &str) -> String {
    let end = formula.find('(').unwrap_or(0);
    let start = formula[..end].rfind(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_').map_or(0, |at| at + 1);
    let name = formula[start..end].to_uppercase();
    let name = name.trim_start_matches("_XLFN.").trim_start_matches("_XLWS.");
    if name.is_empty() { "-".to_owned() } else { name.to_owned() }
}

/// What `cells judge --report` found.
fn from_cells(report: &Value) -> Vec<Row> {
    // Excel does not take the formula, and neither do we: the judge counts that apart, and it is no difference.
    let both_refuse = |case: &&Value| ["excel", "dna_calc"].iter().all(|side| case[side]["value"] == "entry:refused");
    let cases = report["differences"].as_array().into_iter().flatten().filter(|case| !both_refuse(case));
    cases
        .map(|case| {
            let formula = case["formula"].as_str().unwrap_or_default();
            let (excel, ours) = (answer(&case["excel"]), answer(&case["dna_calc"]));
            let named = case["function"].as_str().unwrap_or_default().to_uppercase();
            Row {
                function: if calls(formula, &named) { named } else { outermost(formula) },
                kind: if case["excel"]["outcome"].is_string() || case["excel"]["spill"]["unread"].is_string() {
                    "no-answer".to_owned()
                } else {
                    kind(&excel, &ours).to_owned()
                },
                source: "cells".to_owned(),
                case: shown(&case["id"]),
                formula: cut(formula),
                excel,
                ours,
                ..Row::default()
            }
        })
        .collect()
}

/// An argument of the function bank as it stands in a formula.
fn argument(value: &Value) -> String {
    let Some(text) = value.as_str() else { return value.to_string() };
    let bits = text.strip_prefix("0x").and_then(|hex| u64::from_str_radix(hex, 16).ok());
    if let Some(bits) = bits {
        return format!("{:?}", f64::from_bits(bits)).trim_end_matches(".0").to_owned();
    }
    match text.split_once(':') {
        Some(("text", text)) => format!("\"{}\"", text.replace('"', "\"\"")),
        Some((_, rest)) => rest.to_owned(),
        None => text.to_owned(),
    }
}

/// A row of the judge's trace that does not match, or none.
fn from_bank(row: &Value) -> Option<Row> {
    let (excel, ours) = (row["expected"].as_str()?, row["actual"].as_str()?);
    if excel == ours {
        return None;
    }
    let args: Vec<String> = row["args"].as_array()?.iter().map(argument).collect();
    let function = row["function"].as_str()?.to_owned();
    Some(Row {
        kind: if row["exclusion"].is_object() { "excluded" } else { kind(excel, ours) }.to_owned(),
        source: "bank".to_owned(),
        case: cut(&format!("{} {}", row["source"].as_str()?, row["id"].as_str()?)),
        formula: cut(&format!("={function}({})", args.join(","))),
        excel: shown(&row["expected"]),
        ours: shown(&row["actual"]),
        function,
        ..Row::default()
    })
}

/// What a corpus run left of one workbook: the cells that do not match, with their formulas.
fn from_workbook(name: &str, triage: &Value, capture: &Value, evaluations: &Value) -> Vec<Row> {
    let at = |cell: &Value| (cell["sheet"].to_string(), cell["row"].as_u64(), cell["column"].as_u64());
    let by_cell = |list: &Value| -> BTreeMap<_, Value> {
        list.as_array().into_iter().flatten().map(|cell| (at(cell), cell.clone())).collect()
    };
    let (formulas, excel, ours) =
        (by_cell(&capture["formulas"]), by_cell(&capture["observations"]), by_cell(&evaluations["evaluations"]));
    let cells = triage["cells"].as_array().into_iter().flatten();
    cells
        .filter_map(|cell| {
            let kind = match cell["verdict"].as_str()? {
                // The summary counts matched cells of a loop or of another workbook's cache apart; they are no difference.
                "matched" | "agreed_rejection" => return None,
                "circular_rule" => "circular",
                "external_link" => "link",
                "awaiting_capture" => "not-asked",
                "not_modeled" => "refused",
                _ => "other",
            };
            let formula = formulas.get(&at(cell)).and_then(|f| f["formula"].as_str()).unwrap_or_default();
            let value = |of: Option<&Value>, key: &str| of.map_or_else(|| "-".to_owned(), |v| shown(&v[key]));
            Some(Row {
                function: outermost(formula),
                kind: kind.to_owned(),
                source: "workbook".to_owned(),
                case: format!("{name} {} R{}C{}", cell["sheet"].as_str()?, cell["row"], cell["column"]),
                formula: cut(formula),
                excel: value(excel.get(&at(cell)), "excel_raw"),
                ours: value(ours.get(&at(cell)), "returned"),
                ..Row::default()
            })
        })
        .collect()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The cells of a corpus run that do not match.
fn from_corpus(root: &Path, corpus: &Path) -> Result<Vec<Row>, String> {
    let summary = read_json(&corpus.join("summary.json"))?;
    let mut rows = Vec::new();
    for workbook in summary["workbooks"].as_array().into_iter().flatten() {
        let counts = &workbook["counts"];
        if counts["fail"].as_u64() == Some(0) {
            continue;
        }
        let name = workbook["name"].as_str().unwrap_or_default();
        let label: String =
            name.chars().map(|c| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c } else { '_' }).take(96).collect();
        let folder = corpus.join("workbooks").join(format!("{label}-{}", workbook["sha256"].as_str().unwrap_or_default()));
        let mut runs: Vec<(PathBuf, PathBuf)> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let run = path.to_str()?.strip_suffix(".capture.json")?.into();
                Some((path, run))
            })
            .collect();
        runs.sort();
        if runs.is_empty()
            && let Some(kept) = workbook["capture"].as_str().and_then(|c| c.strip_prefix("committed capture "))
        {
            runs.push((root.join(kept), folder.clone()));
        }
        let mut found = 0;
        for (capture, run) in runs {
            let (triage, ours) = (run.join("triage.json"), run.join("evaluations.json"));
            if triage.is_file() {
                let new = from_workbook(name, &read_json(&triage)?, &read_json(&capture)?, &read_json(&ours)?);
                found += new.len() as u64;
                rows.extend(new);
            }
        }
        // Whole sections nobody has asked Excel for have no cells to show.
        let count = |key: &str| counts[key].as_u64().unwrap_or(0);
        let missing = count("awaiting_capture").min(count("fail").saturating_sub(found));
        if missing > 0 {
            rows.push(Row {
                function: "-".to_owned(),
                kind: "not-asked".to_owned(),
                source: "workbook".to_owned(),
                case: format!("{name}: {missing} cells"),
                formula: "-".to_owned(),
                excel: "-".to_owned(),
                ours: "-".to_owned(),
                ..Row::default()
            });
        }
    }
    Ok(rows)
}

fn gather(root: &Path, folder: &Path) -> Result<(), String> {
    let causes = read_causes(&text_of(root, CAUSES)?)?;
    let mut rows = from_cells(&read_json(&folder.join("cells.json"))?);
    let trace = folder.join("bank.jsonl");
    let file = std::fs::File::open(&trace).map_err(|e| format!("{}: {e}", trace.display()))?;
    for line in std::io::BufReader::with_capacity(1 << 20, file).lines() {
        let row: Value = serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", trace.display()))?;
        rows.extend(from_bank(&row));
    }
    rows.extend(from_corpus(root, &folder.join("corpus"))?);
    explain(&mut rows, &causes);
    std::fs::write(root.join(LIST), write_list(rows)).map_err(|e| format!("{LIST}: {e}"))?;
    let counts = &read_json(&folder.join("corpus/summary.json"))?["totals"]["counts"];
    let commit = text_of(folder, "commit")?;
    let text = with_corpus_count(&text_of(root, RELEASES)?, counts, commit.trim())?;
    std::fs::write(root.join(RELEASES), text).map_err(|e| format!("{RELEASES}: {e}"))
}

/// The release plan with today's count of matching workbook cells, which dnacalc.com/status shows.
fn with_corpus_count(text: &str, counts: &Value, commit: &str) -> Result<String, String> {
    const COUNT: &str = " formula cells (commit ";
    let grouped = |key: &str| -> Result<String, String> {
        let digits = counts[key].as_u64().ok_or_else(|| format!("the corpus summary has no count {key}"))?.to_string();
        let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().filter_map(|part| std::str::from_utf8(part).ok()).collect();
        Ok(parts.join(","))
    };
    let line = text.lines().find(|line| line.contains(COUNT)).ok_or_else(|| format!("{RELEASES}: no line with{COUNT}"))?;
    let indent = &line[..line.len() - line.trim_start().len()];
    let short = commit.get(..9).unwrap_or(commit);
    Ok(text.replacen(line, &format!("{indent}{} of {}{COUNT}{short}).", grouped("pass")?, grouped("formula_cells")?), 1))
}

fn text_of(root: &Path, file: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))
}

fn measure(root: &Path, folder: &Path, profile: &str) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let folder = std::path::absolute(folder).map_err(|e| e.to_string())?;
    let path = |name: &str| folder.join(name).display().to_string();
    // The function bank last: it writes a table in the clone, and the others name the commit they ran at.
    let runs = [
        vec!["cells".to_owned(), "judge".into(), "--report".into(), path("cells.json")],
        vec!["corpus".into(), "--oracle".into(), "--no-capture".into(), "--cache".into(), path("captures"), "--out".into(), path("corpus")],
        vec!["witness".into(), "judge".into(), "--bank".into(), "full".into(), "--trace".into(), path("bank.jsonl")],
    ];
    let program = xtask::harness::comparing_executable(&crate::cargo::Workspace::load(root)?, profile)?;
    let _copy = xtask::harness::CopyCleanup(program.clone());
    // The report each run must leave. A run that finds differences ends with a code of its own, so the code says little.
    for (args, report) in runs.iter().zip(["cells.json", "corpus/summary.json", "bank.jsonl"]) {
        let _ = std::fs::remove_file(folder.join(report));
        println!("DIFFERENCES {}", args.join(" "));
        let status = Command::new(&program)
            .args(args)
            .current_dir(root)
            .status()
            .map_err(|e| e.to_string())?;
        if !folder.join(report).is_file() {
            return Err(format!("{} left no report: {status}", args.join(" ")));
        }
    }
    let commit = crate::cargo::git(root, &["rev-parse", "HEAD"])?;
    std::fs::write(folder.join("commit"), commit.trim()).map_err(|e| e.to_string())?;
    gather(root, &folder)
}

/// A bead's state in the tracker's file: `None` when there is no such bead.
fn beads(root: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(root.join(".beads/issues.jsonl")).unwrap_or_default();
    let bead = |line: &str| {
        let bead: Value = serde_json::from_str(line).ok()?;
        Some((bead["id"].as_str()?.to_owned(), bead["status"].as_str()?.to_owned()))
    };
    text.lines().filter_map(bead).collect()
}

/// What needs somebody, one line each: new cases by function, causes whose bead is gone, causes nothing shows any more.
fn needs(rows: &[Row], causes: &[Cause], beads: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut new: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows.iter().filter(|row| !causes.iter().any(|cause| cause.id == row.cause)) {
        new.entry(&row.function).or_default().push(row);
    }
    for (function, rows) in new {
        out.push(format!("{function}: {} new, nobody has looked: {} ({})", rows.len(), rows[0].formula, rows[0].case));
    }
    for cause in causes {
        let cases = rows.iter().filter(|row| row.cause == cause.id).count();
        let state = beads.get(&cause.bead).map(String::as_str);
        if cases == 0 {
            out.push(format!("{}: no case shows it any more: take it out{}", cause.id,
                if cause.decision.open() { format!(" and close its part of {}", cause.bead) } else { String::new() }));
        } else if cases > cause.cases {
            out.push(format!("{}: {cases} cases, and it was decided on {}: look at the others", cause.id, cause.cases));
        } else if cause.decision.open() && matches!(state, None | Some("closed" | "tombstone")) {
            out.push(format!("{}: {cases} cases still differ, and its bead {} is {}", cause.id, cause.bead, state.unwrap_or("not in the tracker")));
        }
    }
    out
}

fn status(root: &Path, as_json: bool) -> Result<(), String> {
    let causes = read_causes(&text_of(root, CAUSES)?)?;
    let mut rows = read_list(&text_of(root, LIST)?)?;
    explain(&mut rows, &causes);
    let needs = needs(&rows, &causes, &beads(root));
    let measured = crate::cargo::git(root, &["log", "-1", "--format=%cs", "--", "crates/calc-func/witness-status.tsv"]).unwrap_or_default();
    let count = |id: &str| rows.iter().filter(|row| row.cause == id).count();
    if as_json {
        let causes: Vec<Value> = causes
            .iter()
            .map(|c| json!({"id": c.id, "decision": c.decision, "functions": c.functions, "bead": c.bead, "decided": c.decided, "cases": count(&c.id)}))
            .collect();
        println!("{}", json!({"measured": measured.trim(), "cases": rows.len(), "new": count(NEW), "causes": causes, "needs": needs}));
        return Ok(());
    }
    println!("{} cases differ, {} of them new (compared on {})", rows.len(), count(NEW), measured.trim());
    let mut order: Vec<&Cause> = causes.iter().collect();
    order.sort_by_key(|cause| (cause.decision, std::cmp::Reverse(count(&cause.id))));
    for cause in order {
        let decision = format!("{:?}", cause.decision).to_lowercase();
        println!("{decision:<11} {:>5}  {:<34} {:<13} {}", count(&cause.id), cause.id, cause.bead, cause.functions.join(" "));
    }
    println!("{} things need somebody", needs.len());
    for line in needs {
        println!("  {line}");
    }
    Ok(())
}

fn start(args: &[String]) -> Result<(), String> {
    let root = crate::cargo::Workspace::load(&std::env::current_dir().map_err(|e| e.to_string())?)?.root;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["status"] => status(&root, false),
        ["status", "--json"] => status(&root, true),
        ["gather", folder] => gather(&root, Path::new(folder)).and_then(|()| status(&root, false)),
        ["measure", folder] => measure(&root, Path::new(folder), "release").and_then(|()| status(&root, false)),
        ["measure", folder, "--profile", profile] => {
            measure(&root, Path::new(folder), profile).and_then(|()| status(&root, false))
        }
        _ => Err(USAGE.to_owned()),
    }
}

pub fn run(args: &[String]) -> ExitCode {
    start(args).map_or_else(
        |e| {
            eprintln!("xtask differences: {e}");
            ExitCode::from(2)
        },
        |()| ExitCode::SUCCESS,
    )
}

#[cfg(test)]
#[path = "differences_tests.rs"]
mod tests;
