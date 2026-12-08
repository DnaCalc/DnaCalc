//! `cargo xtask fuzz canary` (PF.2a, dc-yd5jd): a function's canary file, chosen by range from
//! its candidates (design `docs/design/function-test-portfolio.md` section 3.3; format
//! `docs/reference/function-test-kit.md` section 8).
//!
//! `select --func F [--candidates <set>]... [--seed <text>] [--out <path>]` reads the candidates:
//! the full bank by the judge's own route (`witness::full_bank`), the function's canary file when
//! one exists (`crates/calc-func/tests/canaries/<F>.jsonl`, so its readings stay candidates), and
//! any further witness sets (version 1 or 2, such as the answers to reading requests). It keeps:
//!
//! 1. the protected rows: every former mismatch (a row of a `discrepancies/` bank file; a
//!    historical cluster of more than 256 rows is sampled to 256, stratified by cell), every
//!    conflicting reading (with the other readings in `other`), every cluster representative
//!    (`tests/witnesses/fuzz_representatives/<F>.json`), every row a candidate file marks
//!    `regression`, `representative`, `conflict`, `class-sensitive`, `lesson:` or `note:`, and
//!    every identity `protected.tsv` lists;
//! 2. rows that hold every typed item and every numeric stratum the candidates hold (`pair`);
//! 3. every declared regime cell the candidates hold, at its quota: 1 where every candidate there
//!    answers an error or an integer, 4 where a former mismatch lies, 2 otherwise (`cell`);
//! 4. 24 bank rows drawn by keyed hash (`random`).
//!
//! Inside a group of equal rows the one with the lowest SHA-256 of `seed|classifier|id` is taken,
//! so two runs on the same candidates write the same bytes. The order is greedy by new items and
//! cells held, protected rows first among equal gains; the first 120 rows are the pinned prefix.
//! The header's coverage lists every declared item and cell no row holds as a hole. Writing the
//! function's own canary file (no `--out`) appends its protected rows to `protected.tsv`.
//!
//! `requests --func F [--candidates <set>]... [--inputs <json>] [--ask] [--endpoint <socket>]
//! [--lane <name>] [--bank-rows-out <dir>] [--out <readings>]` writes reading requests for what no
//! candidate holds: a greedy cover of the missing kind pairs over a base row (every kind but an
//! omitted argument and arrays, dc-7r507), each classic error in every position, one row per
//! numeric stratum not held, and for each declared cell not held the first point of a landmark
//! grid that lands there (then a position at the product of two others); `--inputs` adds rows in
//! `witness read --inputs` form, and `--only-inputs` asks those rows alone. Predictions are frozen in `target/canary/` before Excel is asked;
//! `--ask` sends the rows through the fuzzer's Touchstone route at bulk priority, writes every
//! answer as a version 2 set (a candidate file for `select`) and banks the rows Excel answered
//! otherwise than predicted (`--bank-rows-out`), the rows calc-func refuses among them. Predictions
//! and readings carry the serving Excel's separators and user locale.
//!
//! `check --func F [<file>]` makes the four checks of a canary file: the coverage recomputes, every
//! id recomputes and every reading is listed (the decoder refuses a file otherwise), every reading
//! has an Excel key (reported; the key arrives with dc-t0kqx), and no protected identity is missing.

use crate::cargo::Workspace;
use crate::witness::{BankReading, full_bank};
use calc_verdict::portfolio::{self, Axes, Form, Row};
use calc_verdict::value::{CalcValue, CoreValue};
use calc_verdict::{
    ReadingSource, RowV2, WitnessRow, WitnessSet, decode_argument, decode_formed_argument,
    decode_result, token_forms,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "cargo xtask fuzz canary (select --func <F> [--candidates <set>]... [--seed <text>] [--out <path>] | requests --func <F> [--candidates <set>]... [--inputs <json> [--only-inputs]] [--ask] [--endpoint <socket>] [--lane <name>] [--bank-rows-out <dir>] [--out <readings.jsonl>] | check --func <F> [<file>])";
pub(crate) const DIR: &str = "crates/calc-func/tests/canaries";
const LEDGER: &str = "crates/calc-func/tests/canaries/protected.tsv";
const REPRESENTATIVES: &str = "crates/calc-func/tests/witnesses/fuzz_representatives";
const PINNED_PREFIX: usize = 120;
const RANDOM_ROWS: usize = 24;
const CLUSTER_LIMIT: usize = 256;
const DEFAULT_SEED: &str = "dnacalc-canary/1";
/// Reasons a candidate file may give that make a row protected.
const PROTECTED_WHY: [&str; 4] = [
    "regression",
    "representative",
    "conflict",
    "class-sensitive",
];

/// One candidate row: one invocation with Excel's answer.
struct Candidate {
    tokens: Vec<Value>,
    args: Vec<CalcValue>,
    forms: Option<Vec<Form>>,
    expected: String,
    result: CalcValue,
    reading: ReadingSource,
    other: Vec<(ReadingSource, String)>,
    from_bank: bool,
    /// Where the row was read: the bank file and its row id.
    locator: Option<String>,
    /// Reasons that travel with the row (protected history, edges, lessons, notes, usage).
    why: BTreeSet<String>,
    cluster: Option<String>,
    id: String,
    hash: String,
    items: Vec<usize>,
    cell: Option<usize>,
}

impl Candidate {
    fn protected(&self) -> bool {
        self.why.iter().any(|w| {
            PROTECTED_WHY.contains(&w.as_str())
                || w.starts_with("lesson:")
                || w.starts_with("note:")
        })
    }
}

struct Options {
    function: String,
    candidates: Vec<PathBuf>,
    seed: String,
    out: Option<PathBuf>,
    file: Option<PathBuf>,
    inputs: Option<PathBuf>,
    /// Ask only the `--inputs` rows (mapping a lesson over sibling functions).
    only_inputs: bool,
    ask: bool,
    endpoint: Option<PathBuf>,
    lane: String,
    bank_rows_out: Option<PathBuf>,
}

fn parse(raw: &[String]) -> Result<Options, String> {
    let mut options = Options {
        function: String::new(),
        candidates: Vec::new(),
        seed: DEFAULT_SEED.to_owned(),
        out: None,
        file: None,
        inputs: None,
        only_inputs: false,
        ask: false,
        endpoint: None,
        lane: "canary".to_owned(),
        bank_rows_out: None,
    };
    let mut args = raw.iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        if arg == "--ask" {
            options.ask = true;
            continue;
        }
        if arg == "--only-inputs" {
            options.only_inputs = true;
            continue;
        }
        match arg.as_str() {
            "--func" => options.function = value()?.to_ascii_uppercase(),
            "--candidates" => options.candidates.push(PathBuf::from(value()?)),
            "--seed" => options.seed = value()?,
            "--out" => options.out = Some(PathBuf::from(value()?)),
            "--inputs" => options.inputs = Some(PathBuf::from(value()?)),
            "--endpoint" => options.endpoint = Some(PathBuf::from(value()?)),
            "--lane" => options.lane = value()?,
            "--bank-rows-out" => options.bank_rows_out = Some(PathBuf::from(value()?)),
            other if !other.starts_with("--") && options.file.is_none() => {
                options.file = Some(PathBuf::from(other));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if options.function.is_empty() {
        return Err("--func is required".into());
    }
    Ok(options)
}

pub fn run(raw: &[String]) -> ExitCode {
    let result = match raw.split_first() {
        Some((verb, rest)) if verb == "select" => parse(rest).and_then(|o| select(&o)),
        Some((verb, rest)) if verb == "check" => parse(rest).and_then(|o| check(&o)),
        Some((verb, rest)) if verb == "requests" => parse(rest).and_then(|o| requests(&o)),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("xtask fuzz canary: {e}");
            ExitCode::from(2)
        }
    }
}

/// The canary file that holds `function`: its own, or the file of the function whose axes file
/// names it an alias; as its repository path and its set.
pub(crate) fn canary_set(
    root: &Path,
    function: &str,
) -> Result<Option<(String, WitnessSet)>, String> {
    let dir = root.join(DIR);
    let mut owner = function.to_owned();
    if !dir.join(format!("{function}.jsonl")).is_file() {
        let Ok(entries) = fs::read_dir(&dir) else {
            return Ok(None);
        };
        let mut found = None;
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(of) = name.strip_suffix(".axes.json") else {
                continue;
            };
            if let Ok(bytes) = fs::read(entry.path())
                && let Ok(axes) = Axes::decode(&bytes)
                && axes.aliases().iter().any(|a| a == function)
            {
                found = Some(of.to_owned());
            }
        }
        match found {
            Some(of) if dir.join(format!("{of}.jsonl")).is_file() => owner = of,
            _ => return Ok(None),
        }
    }
    let path = format!("{DIR}/{owner}.jsonl");
    let bytes = fs::read(root.join(&path)).map_err(|e| format!("{path}: {e}"))?;
    let set = WitnessSet::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
    Ok(Some((path, set)))
}

fn root() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    Ok(Workspace::load(&cwd)?.root)
}

/// The function's axes file and its SHA-256, when it has one.
fn axes_of(root: &Path, function: &str) -> Result<Option<(Axes, String)>, String> {
    let path = root.join(DIR).join(format!("{function}.axes.json"));
    let Ok(bytes) = fs::read(&path) else {
        return Ok(None);
    };
    let axes = Axes::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some((axes, calc_verdict::sha256_hex(&bytes))))
}

/// The protected identities `protected.tsv` lists for `names` (function, row id, reason).
fn ledger(root: &Path, names: &[String]) -> Result<Vec<(String, String)>, String> {
    let Ok(text) = fs::read_to_string(root.join(LEDGER)) else {
        return Ok(Vec::new());
    };
    Ok(text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut parts = l.split('\t');
            let (f, id, why) = (parts.next()?, parts.next()?, parts.next().unwrap_or(""));
            names
                .iter()
                .any(|n| n == f)
                .then(|| (id.to_owned(), why.to_owned()))
        })
        .collect())
}

fn sha(text: &str) -> String {
    calc_verdict::sha256_hex(text.as_bytes())
}

/// A candidate from its argument tokens, which carry each argument's form (`{"literal"}`,
/// `{"range"}`, a plain list for an array expression).
fn candidate(tokens: Vec<Value>, expected: String, reading: ReadingSource) -> Result<Candidate, String> {
    let args = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| decode_formed_argument(t, &format!("args[{i}]")).map(|(v, _)| v))
        .collect::<Result<Vec<_>, _>>()?;
    let forms = token_forms(&tokens, "args")?;
    let result = decode_result(&expected)?;
    Ok(Candidate {
        tokens,
        args,
        forms,
        expected,
        result,
        reading,
        other: Vec::new(),
        from_bank: false,
        locator: None,
        why: BTreeSet::new(),
        cluster: None,
        id: String::new(),
        hash: String::new(),
        items: Vec::new(),
        cell: None,
    })
}

fn from_bank(readings: Vec<BankReading>) -> Result<Option<Candidate>, String> {
    let mut readings = readings.into_iter();
    let Some(first) = readings.next() else {
        return Ok(None);
    };
    if first.index.is_some() {
        return Ok(None); // version 2 holds whole results
    }
    let mut env = first.env.clone();
    env.source = first.source.clone();
    let mut c = candidate(first.args, first.expected.clone(), env)?;
    c.from_bank = true;
    c.locator = Some(first.id.clone());
    let mut seen = BTreeSet::from([first.expected.clone()]);
    let mut paths = vec![first.source.clone()];
    for r in readings {
        paths.push(r.source.clone());
        if seen.insert(r.expected.clone()) {
            let mut env = r.env;
            env.source = r.source;
            c.other.push((env, r.expected));
        }
    }
    if !c.other.is_empty() {
        c.why.insert("conflict".into());
    }
    if let Some(path) = paths.iter().find(|p| p.contains("/discrepancies/")) {
        c.why.insert("regression".into());
        c.cluster = Some(path.clone());
    }
    Ok(Some(c))
}

fn from_set(set: &WitnessSet, path: &Path) -> Result<Vec<Candidate>, String> {
    let mut out = Vec::new();
    for w in &set.witnesses {
        if w.result_index.is_some() {
            continue; // version 2 holds whole results
        }
        let Some(reading) = set.readings.iter().find(|r| r.id == w.reading) else {
            return Err(format!("{}: row {} names no reading", path.display(), w.id));
        };
        let v2 = w.v2.clone().unwrap_or_default();
        let mut c = candidate(w.args.clone(), w.expected.clone(), reading.clone())?;
        for (r, expected) in &v2.other {
            let env = set
                .readings
                .iter()
                .find(|s| &s.id == r)
                .cloned()
                .ok_or_else(|| format!("{}: reading {r} is not listed", path.display()))?;
            c.other.push((env, expected.clone()));
        }
        c.why = v2
            .why
            .iter()
            .filter(|w| !matches!(w.as_str(), "pair" | "cell" | "random"))
            .cloned()
            .collect();
        c.locator = v2
            .provenance
            .as_ref()
            .and_then(|p| p.get("locator"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| (set.header.is_none()).then(|| format!("{} {}", path.display(), w.id)));
        out.push(c);
    }
    Ok(out)
}

/// The identity a candidate has in a version 2 file: its typed arguments, forms and context.
fn identify(function: &str, c: &mut Candidate, seed: &str) -> Result<(), String> {
    let typed = c
        .args
        .iter()
        .map(calc_verdict::typed_json)
        .collect::<Result<Vec<_>, _>>()?;
    let context = calc_verdict::context_json(c.reading.invocation.as_ref());
    c.id = calc_verdict::row_id(function, &typed, c.forms.as_deref(), &context)?;
    c.hash = sha(&format!("{seed}|{}|{}", portfolio::CLASSIFIER, c.id));
    Ok(())
}

struct Units {
    names: Vec<String>,
    index: BTreeMap<String, usize>,
}

impl Units {
    fn id(&mut self, name: String) -> usize {
        if let Some(i) = self.index.get(&name) {
            return *i;
        }
        self.names.push(name.clone());
        self.index.insert(name, self.names.len() - 1);
        self.names.len() - 1
    }
}

/// Whether two invocation contexts can describe the same call: no fact both record differs (a
/// reading that records fewer facts, as the older banks do, is compatible with one that records
/// more).
fn compatible(a: Option<&calc_verdict::WitnessInvocation>, b: Option<&calc_verdict::WitnessInvocation>) -> bool {
    let (a, b) = (calc_verdict::context_json(a), calc_verdict::context_json(b));
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return true;
    };
    a.iter().all(|(key, value)| b.get(key).is_none_or(|other| other == value))
}

/// The same arguments read in compatible contexts with different answers are one invocation that
/// Excel answered differently (a later build, dc-dpr8g): the latest build's reading is the row and
/// every other answer goes to `other` with `conflict`, as design section 8 has it. Readings in
/// contexts that differ in a recorded fact (separators, locale) stay rows of their own.
fn merge_conflicts(candidates: Vec<Candidate>) -> Vec<Candidate> {
    let key = |c: &Candidate| -> String {
        let args: Vec<Value> = c
            .args
            .iter()
            .map(|a| calc_verdict::typed_json(a).unwrap_or(Value::Null))
            .collect();
        format!("{}|{:?}", Value::Array(args), c.forms)
    };
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (n, c) in candidates.iter().enumerate() {
        groups.entry(key(c)).or_default().push(n);
    }
    let mut merged_into: BTreeMap<usize, usize> = BTreeMap::new();
    for members in groups.values().filter(|m| m.len() > 1) {
        let mut members = members.clone();
        members.sort_by_key(|n| {
            std::cmp::Reverse(crate::witness::build_order(&candidates[*n].reading.excel_build))
        });
        for (at, &n) in members.iter().enumerate() {
            if merged_into.contains_key(&n) {
                continue;
            }
            for &m in &members[at + 1..] {
                if !merged_into.contains_key(&m)
                    && candidates[n].expected != candidates[m].expected
                    && compatible(
                        candidates[n].reading.invocation.as_ref(),
                        candidates[m].reading.invocation.as_ref(),
                    )
                {
                    merged_into.insert(m, n);
                }
            }
        }
    }
    let mut out: Vec<Option<Candidate>> = candidates.into_iter().map(Some).collect();
    for (m, n) in &merged_into {
        let older = out[*m].take().expect("merged once");
        let row = out[*n].as_mut().expect("a kept row");
        row.why.insert("conflict".into());
        row.why.extend(older.why.iter().filter(|w| *w != "pair" && *w != "cell").cloned());
        if !row.other.iter().any(|(_, e)| *e == older.expected) {
            row.other.push((older.reading, older.expected));
        }
        row.other.extend(older.other);
    }
    out.into_iter().flatten().collect()
}

/// A row's arguments at the declared positions, with forms where the axes declare the literal form.
fn classified(
    axes: Option<&Axes>,
    args: &[CalcValue],
    forms: Option<&[Form]>,
) -> (Vec<CalcValue>, Option<Vec<Form>>) {
    match axes {
        Some(axes) => axes.project(args, forms),
        None => (args.to_vec(), None),
    }
}

fn cell_name(cell: &[String]) -> String {
    format!("cell {}", cell.join(" | "))
}

/// Integer or error answers make a cell discrete.
fn discrete(value: &CalcValue) -> bool {
    match value.core() {
        CoreValue::Error(_) => true,
        CoreValue::Number(x) => x.is_finite() && x.fract() == 0.0,
        _ => false,
    }
}

/// Every candidate of a function with its items and cell, and what they were read from.
struct Pool {
    root: PathBuf,
    axes: Option<(Axes, String)>,
    names: Vec<String>,
    candidates: Vec<Candidate>,
    units: Units,
    cell_rows: BTreeMap<usize, Vec<usize>>,
    evidence: String,
    bank_rows: usize,
}

fn pool(options: &Options) -> Result<Pool, String> {
    let root = root()?;
    let function = options.function.as_str();
    let axes = axes_of(&root, function)?;
    let names: Vec<String> = std::iter::once(function.to_owned())
        .chain(axes.iter().flat_map(|(a, _)| a.aliases().to_vec()))
        .collect();

    // Candidates, the identical invocation from two sources kept once (the bank's first).
    // The banks of the function and of its aliases (names Excel answers identically).
    let mut candidates: Vec<Candidate> = Vec::new();
    let (mut bank_rows, mut evidence) = (0, String::new());
    for name in &names {
        let (bank, revision) = full_bank(&root, name)?;
        bank_rows += bank.len();
        evidence = revision;
        for readings in bank {
            if let Some(c) = from_bank(readings)? {
                candidates.push(c);
            }
        }
    }
    let representatives = root.join(REPRESENTATIVES).join(format!("{function}.json"));
    let mut sets: Vec<(PathBuf, &str)> = Vec::new();
    if representatives.is_file() {
        sets.push((representatives, "representative"));
    }
    let own = root.join(DIR).join(format!("{function}.jsonl"));
    if own.is_file() {
        sets.push((own, ""));
    }
    for path in &options.candidates {
        sets.push((path.clone(), ""));
    }
    for (path, why) in &sets {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let set = WitnessSet::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if !names.contains(&set.function) {
            return Err(format!(
                "{}: a set of {}, not {function}",
                path.display(),
                set.function
            ));
        }
        for mut c in from_set(&set, path)? {
            if !why.is_empty() {
                c.why.insert((*why).to_owned());
            }
            candidates.push(c);
        }
    }
    let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
    let mut kept = Vec::new();
    for mut c in candidates {
        identify(function, &mut c, &options.seed)?;
        match by_id.get(&c.id) {
            Some(&at) => {
                let first: &mut Candidate = &mut kept[at];
                first.why.extend(c.why);
                if first.expected != c.expected
                    && !first.other.iter().any(|(_, e)| *e == c.expected)
                {
                    first.other.push((c.reading, c.expected));
                    first.why.insert("conflict".into());
                }
            }
            None => {
                by_id.insert(c.id.clone(), kept.len());
                kept.push(c);
            }
        }
    }
    let mut candidates = merge_conflicts(kept);

    // Items and cells.
    let mut units = Units {
        names: Vec::new(),
        index: BTreeMap::new(),
    };
    let mut cell_rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, c) in candidates.iter_mut().enumerate() {
        let (args, forms) = classified(axes.as_ref().map(|(a, _)| a), &c.args, c.forms.as_deref());
        let mut items: Vec<usize> = portfolio::typed_items(&args, forms.as_deref())
            .into_iter()
            .chain(portfolio::strata_items(&args))
            .map(|name| units.id(name))
            .collect();
        items.sort_unstable();
        c.items = items;
        if let Some((axes, _)) = &axes
            && let Some(cell) = axes.cell(&c.args)?
        {
            let id = units.id(cell_name(&cell));
            c.cell = Some(id);
            cell_rows.entry(id).or_default().push(n);
        }
    }
    Ok(Pool {
        root,
        axes,
        names,
        candidates,
        units,
        cell_rows,
        evidence,
        bank_rows,
    })
}

fn select(options: &Options) -> Result<ExitCode, String> {
    let Pool {
        root,
        axes,
        names,
        candidates,
        units,
        cell_rows,
        evidence,
        bank_rows,
    } = pool(options)?;
    let function = options.function.as_str();

    // 1. Protected rows; a historical cluster over the limit is sampled by cell.
    let mut chosen: BTreeSet<usize> = BTreeSet::new();
    let mut why: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let required = ledger(&root, &names)?;
    let mut clusters: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (n, c) in candidates.iter().enumerate() {
        let required_row = required.iter().any(|(id, _)| *id == c.id);
        if let Some(cluster) = &c.cluster {
            clusters.entry(cluster.clone()).or_default().push(n);
        } else if c.why.contains("conflict") && !required_row {
            // Readings that disagree, grouped by the sources that disagree: a wholesale change
            // between two builds (DATE: 5,042 inputs Excel 20430 and 20527 answer differently)
            // is bounded as a historical cluster is; every row stays in the bank's replay.
            let mut sources: Vec<&str> = std::iter::once(c.reading.source.as_str())
                .chain(c.other.iter().map(|(r, _)| r.source.as_str()))
                .collect();
            sources.sort_unstable();
            sources.dedup();
            clusters
                .entry(format!("conflict {}", sources.join(" | ")))
                .or_default()
                .push(n);
        } else if c.protected() || required_row {
            chosen.insert(n);
        }
    }
    let mut sampled_clusters = Vec::new();
    for (name, mut rows) in clusters {
        if rows.len() > CLUSTER_LIMIT {
            sampled_clusters.push(format!("{name}: {} rows, 256 kept", rows.len()));
            // Round robin over the cluster's cells, lowest hash first in each.
            let mut by_cell: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
            rows.sort_by(|a, b| candidates[*a].hash.cmp(&candidates[*b].hash));
            for n in rows {
                by_cell.entry(candidates[n].cell).or_default().push(n);
            }
            let mut queues: Vec<std::collections::VecDeque<usize>> =
                by_cell.into_values().map(Into::into).collect();
            queues.sort_by(|a, b| candidates[a[0]].hash.cmp(&candidates[b[0]].hash));
            let mut taken = Vec::new();
            while taken.len() < CLUSTER_LIMIT {
                let mut any = false;
                for q in &mut queues {
                    if taken.len() < CLUSTER_LIMIT
                        && let Some(n) = q.pop_front()
                    {
                        taken.push(n);
                        any = true;
                    }
                }
                if !any {
                    break;
                }
            }
            rows = taken;
        }
        chosen.extend(rows);
    }
    for &n in &chosen {
        why.entry(n)
            .or_default()
            .extend(candidates[n].why.iter().cloned());
        // A reason the ledger gives from the closed list travels with the row.
        for (_, reasons) in required.iter().filter(|(id, _)| *id == candidates[n].id) {
            for word in reasons.split([' ', ':']) {
                if PROTECTED_WHY.contains(&word) {
                    why.entry(n).or_default().insert(word.to_owned());
                }
            }
        }
    }
    for (id, _) in &required {
        if !candidates.iter().any(|c| c.id == *id) {
            return Err(format!(
                "protected identity {id} ({LEDGER}) is not among the candidates"
            ));
        }
    }

    // 2. Every typed item and stratum the candidates hold, greedily; groups of rows holding the
    // same items stand for one choice, the lowest hash among them.
    let mut groups: BTreeMap<&[usize], usize> = BTreeMap::new();
    for (n, c) in candidates.iter().enumerate() {
        groups
            .entry(c.items.as_slice())
            .and_modify(|best| {
                if c.hash < candidates[*best].hash {
                    *best = n;
                }
            })
            .or_insert(n);
    }
    let mut held: BTreeSet<usize> = chosen
        .iter()
        .flat_map(|n| candidates[*n].items.iter().copied())
        .collect();
    let mut todo: BTreeSet<usize> = candidates
        .iter()
        .flat_map(|c| c.items.iter().copied())
        .filter(|i| !held.contains(i))
        .collect();
    let mut group_list: Vec<(&[usize], usize)> = groups.into_iter().collect();
    group_list.sort_by(|a, b| candidates[a.1].hash.cmp(&candidates[b.1].hash));
    while !todo.is_empty() {
        let (gain, best) = group_list
            .iter()
            .map(|(items, n)| (items.iter().filter(|i| todo.contains(i)).count(), *n))
            .fold((0, usize::MAX), |acc, x| if x.0 > acc.0 { x } else { acc });
        if gain == 0 {
            break;
        }
        for i in &candidates[best].items {
            todo.remove(i);
            held.insert(*i);
        }
        chosen.insert(best);
        why.entry(best).or_default().insert("pair".into());
    }

    // 3. Declared cells at quota.
    let cluster_cells: BTreeSet<usize> = candidates
        .iter()
        .filter(|c| c.cluster.is_some() || c.why.contains("regression"))
        .filter_map(|c| c.cell)
        .collect();
    let declared: BTreeSet<String> = axes
        .iter()
        .flat_map(|(a, _)| a.declared_cells())
        .map(|c| cell_name(&c))
        .collect();
    for (cell, rows) in &cell_rows {
        if !declared.contains(&units.names[*cell]) {
            continue;
        }
        let quota = if cluster_cells.contains(cell) {
            4
        } else if rows.iter().all(|n| discrete(&candidates[*n].result)) {
            1
        } else {
            2
        };
        let mut in_cell: Vec<usize> = rows.clone();
        in_cell.sort_by(|a, b| candidates[*a].hash.cmp(&candidates[*b].hash));
        let mut have = in_cell.iter().filter(|n| chosen.contains(n)).count();
        for n in in_cell {
            if have >= quota {
                break;
            }
            if chosen.insert(n) {
                have += 1;
            }
            why.entry(n).or_default().insert("cell".into());
        }
    }

    // 4. The random control: bank rows by keyed hash.
    let mut draw: Vec<usize> = (0..candidates.len())
        .filter(|n| candidates[*n].from_bank)
        .collect();
    let key = |n: usize| sha(&format!("{}|random|{}", options.seed, candidates[n].id));
    draw.sort_by_cached_key(|n| key(*n));
    let draw: Vec<usize> = draw
        .into_iter()
        .filter(|n| !chosen.contains(n))
        .take(RANDOM_ROWS)
        .collect();
    for n in draw {
        chosen.insert(n);
        why.entry(n).or_default().insert("random".into());
    }

    // Order: the rows the ledger marks `prefix` (a witness of a past fix, a protected row that was
    // pinned) first, in ledger order; then greedy by new items and cells, protected first among
    // equal gains, then hash.
    let mut order: Vec<usize> = Vec::new();
    for (id, reasons) in &required {
        if reasons.split(' ').any(|w| w == "prefix")
            && let Some(n) = candidates.iter().position(|c| c.id == *id)
            && !order.contains(&n)
        {
            order.push(n);
        }
    }
    if order.len() > PINNED_PREFIX {
        return Err(format!(
            "{LEDGER} marks {} rows of {function} prefix, more than the {PINNED_PREFIX} the prefix holds",
            order.len()
        ));
    }
    let mut rest: Vec<usize> = chosen
        .iter()
        .copied()
        .filter(|n| !order.contains(n))
        .collect();
    let rank = |n: usize| (!candidates[n].protected(), candidates[n].hash.clone());
    rest.sort_by_key(|n| rank(*n));
    let mut seen_units: BTreeSet<usize> = order
        .iter()
        .flat_map(|n| {
            candidates[*n]
                .items
                .iter()
                .chain(candidates[*n].cell.iter())
                .copied()
        })
        .collect();
    while !rest.is_empty() {
        let gain = |n: usize| {
            let c = &candidates[n];
            c.items
                .iter()
                .chain(c.cell.iter())
                .filter(|u| !seen_units.contains(u))
                .count()
        };
        let (at, best_gain) = rest
            .iter()
            .enumerate()
            .map(|(at, n)| (at, gain(*n)))
            .fold((0, 0), |acc, x| if x.1 > acc.1 { x } else { acc });
        if best_gain == 0 {
            order.extend(rest.drain(..));
            break;
        }
        let n = rest.remove(at);
        seen_units.extend(candidates[n].items.iter().chain(candidates[n].cell.iter()));
        order.push(n);
    }

    // Readings: one per bank file or reading, in the order of first use.
    let mut readings: Vec<ReadingSource> = Vec::new();
    let mut reading_of = |env: &ReadingSource| -> String {
        let same = |r: &ReadingSource| {
            r.source == env.source
                && r.excel_build == env.excel_build
                && r.platform == env.platform
                && r.bitness == env.bitness
                && r.cpu == env.cpu
                && r.invocation == env.invocation
        };
        if let Some(r) = readings.iter().find(|r| same(r)) {
            return r.id.clone();
        }
        let mut r = env.clone();
        r.id = format!("r{}", readings.len() + 1);
        readings.push(r);
        readings.last().map(|r| r.id.clone()).unwrap_or_default()
    };
    let mut rows = Vec::with_capacity(order.len());
    for &n in &order {
        let c = &candidates[n];
        let reading = reading_of(&c.reading);
        let other = c
            .other
            .iter()
            .map(|(env, expected)| (reading_of(env), expected.clone()))
            .collect();
        let mut provenance = Map::new();
        if let Some(locator) = &c.locator {
            provenance.insert("locator".into(), json!(locator));
        }
        rows.push(WitnessRow {
            id: c.id.clone(),
            args: c.tokens.clone(),
            result_index: None,
            expected: c.expected.clone(),
            reading,
            calc_func: None,
            v2: Some(RowV2 {
                forms: c.forms.clone(),
                other,
                why: why
                    .get(&n)
                    .into_iter()
                    .flatten()
                    .chain(&c.why)
                    .cloned()
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .collect(),
                provenance: (!provenance.is_empty()).then_some(provenance),
            }),
        });
    }

    // Coverage and holes.
    let range = portfolio::measure(
        order.iter().map(|n| Row {
            args: &candidates[*n].args,
            forms: candidates[*n].forms.as_deref(),
            result: &candidates[*n].result,
        }),
        axes.as_ref().map(|(a, _)| a),
    )?;
    let arity = axes.as_ref().map_or_else(
        || {
            order
                .iter()
                .map(|n| candidates[*n].args.len())
                .max()
                .unwrap_or(0)
        },
        |(a, _)| a.arity(),
    );
    let literal = axes.as_ref().is_some_and(|(a, _)| a.literal_forms());
    let held_names: BTreeSet<&str> = order
        .iter()
        .flat_map(|n| {
            candidates[*n]
                .items
                .iter()
                .chain(candidates[*n].cell.iter())
        })
        .map(|u| units.names[*u].as_str())
        .collect();
    let mut holes: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for item in portfolio::declared_typed(arity, literal)
        .into_iter()
        .chain(portfolio::declared_strata(arity))
        .chain(declared.iter().cloned())
    {
        if !held_names.contains(item.as_str()) {
            holes.entry(hole_reason(&item)).or_default().push(item);
        }
    }
    let holes: Vec<Value> = holes
        .into_iter()
        .map(|(reason, what)| json!({"reason": reason, "what": what}))
        .collect();
    let hole_count: usize = holes
        .iter()
        .map(|h| h["what"].as_array().map_or(0, Vec::len))
        .sum();
    let mut coverage = Map::new();
    for (key, value) in [
        ("rows", range.rows),
        ("signatures", range.signatures),
        ("typed", range.typed),
        ("typed_declared", range.typed_declared),
        ("strata", range.strata),
        ("strata_declared", range.strata_declared),
    ] {
        coverage.insert(key.into(), json!(value));
    }
    if let Some((cells, cells_declared, _)) = range.cells {
        coverage.insert("cells".into(), json!(cells));
        coverage.insert("cells_declared".into(), json!(cells_declared));
    }
    coverage.insert("holes".into(), Value::Array(holes));
    let mut header = Map::new();
    header.insert("profile".into(), json!("canary/1"));
    header.insert(
        "aliases".into(),
        json!(names.iter().skip(1).collect::<Vec<_>>()),
    );
    header.insert("classifier".into(), json!(portfolio::CLASSIFIER));
    if let Some((_, digest)) = &axes {
        header.insert("axes".into(), json!(digest));
    }
    header.insert(
        "selection".into(),
        json!({"seed": options.seed, "tool": "cargo xtask fuzz canary select", "evidence": evidence}),
    );
    header.insert("coverage".into(), Value::Object(coverage));
    let set = WitnessSet {
        function: function.to_owned(),
        selection: String::new(),
        readings,
        witnesses: rows,
        header: Some(header),
    };
    let text = set.encode_v2()?;
    let out = options
        .out
        .clone()
        .unwrap_or_else(|| root.join(DIR).join(format!("{function}.jsonl")));
    fs::write(&out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    // The canary file itself: its protected rows join the append-only ledger.
    if options.out.is_none() {
        let listed: BTreeSet<String> = required.iter().map(|(id, _)| id.clone()).collect();
        let mut add = String::new();
        for &n in &order {
            let c = &candidates[n];
            if (c.protected() || c.cluster.is_some()) && !listed.contains(&c.id) {
                let reasons: Vec<&str> = c
                    .why
                    .iter()
                    .map(String::as_str)
                    .filter(|w| {
                        PROTECTED_WHY.contains(w)
                            || w.starts_with("lesson:")
                            || w.starts_with("note:")
                    })
                    .collect();
                add.push_str(&format!("{function}\t{}\t{}\n", c.id, reasons.join(" ")));
            }
        }
        if !add.is_empty() {
            let path = root.join(LEDGER);
            let mut text = fs::read_to_string(&path).unwrap_or_else(|_| {
                "# function\trow id\treason: the protected rows canary files keep (append-only; docs/reference/function-test-kit.md section 8)\n".to_owned()
            });
            text.push_str(&add);
            fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            println!(
                "xtask fuzz canary: {} protected rows added to {LEDGER}",
                add.lines().count()
            );
        }
    }
    let protected = order
        .iter()
        .filter(|n| candidates[**n].protected() || candidates[**n].cluster.is_some())
        .count();
    println!(
        "xtask fuzz canary: {function}: {} rows of {} candidates ({bank_rows} bank invocations at evidence {evidence}); {protected} protected; typed {} of {}, strata {} of {}{}; {} holes; {} bytes, {} a row; {}",
        set.witnesses.len(),
        candidates.len(),
        range.typed,
        range.typed_declared,
        range.strata,
        range.strata_declared,
        range
            .cells
            .map_or(String::new(), |(h, d, _)| format!(", cells {h} of {d}")),
        hole_count,
        text.len(),
        text.len() / set.witnesses.len().max(1),
        out.display()
    );
    for line in sampled_clusters {
        println!("xtask fuzz canary: historical cluster {line}");
    }
    Ok(ExitCode::SUCCESS)
}

// ---- reading requests -------------------------------------------------------------------------

/// The kinds a reading request asks for: every kind but an omitted argument (touchstone/1 has no
/// token for it; dc-p0pvr). Arrays are asked as ranges (`rRxC`, the cell form) and as array
/// expressions (`mRxC`, the literal form).
const ASKED_KINDS: [&str; 11] = [
    "number",
    "logical",
    "text-empty",
    "text-numeric",
    "text-other",
    "blank",
    "error",
    "array-1x1",
    "array-row",
    "array-column",
    "array-2d",
];

/// The literal kinds touchstone/1 can write in the formula: text (`S`), logicals (`B`) and array
/// expressions (`mRxC`); not a number or an error (dc-p0pvr).
const ASKED_LITERAL_KINDS: [&str; 8] = [
    "logical@literal",
    "text-empty@literal",
    "text-numeric@literal",
    "text-other@literal",
    "array-1x1@literal",
    "array-row@literal",
    "array-column@literal",
    "array-2d@literal",
];

/// The kinds requests ask for a function: with the literal kinds where its axes declare them.
fn asked_kinds(literal: bool) -> Vec<&'static str> {
    ASKED_KINDS
        .iter()
        .chain(ASKED_LITERAL_KINDS.iter().filter(|_| literal))
        .copied()
        .collect()
}

/// Integers tried either side of a product of two positions (`k` beside `n p`).
const PRODUCT_OFFSETS: [f64; 9] = [0.0, 1.0, 2.0, 3.0, 5.0, 10.0, 30.0, 100.0, 300.0];

/// The most grid points a cell request evaluates.
const GRID_LIMIT: usize = 4_000_000;

/// Numbers a cell request tries at a numeric position, simplest first.
const LANDMARKS: [f64; 44] = [
    0.0,
    1.0,
    0.5,
    2.0,
    3.0,
    10.0,
    -1.0,
    0.25,
    0.75,
    0.1,
    0.9,
    4.0,
    9.0,
    11.0,
    2.9,
    9.5,
    10.5,
    -0.5,
    -2.5,
    0.3,
    0.99,
    20.0,
    63.0,
    64.0,
    65.0,
    100.0,
    1000.0,
    4095.0,
    4096.0,
    4097.0,
    1e5,
    1e6,
    2147483646.0,
    2147483647.0,
    2147483648.0,
    1e10,
    9007199254740992.0,
    1e300,
    -1e10,
    1.52587890625e-5,
    2.44140625e-4,
    0.999755859375,
    0.9999999999999999,
    8.673617379884035e-19,
];

/// The token that stands for `kind` at a position whose number is `base`. An array holds the
/// number with the text "2", TRUE and (in two dimensions) a blank, so a function that skips text,
/// logicals or blanks in an array shows it; its cell form is a range, its literal form an array
/// expression. A literal scalar is `{"literal": token}`.
fn kind_token(kind: &str, base: &Value) -> Option<Value> {
    if let Some(of) = kind.strip_suffix("@literal") {
        let token = kind_token(of, base)?;
        return Some(match token.get("range") {
            // An array written in the formula holds no blank: Excel reads a blank cell gathered
            // into an array expression as 0 (16.0.20625: AVERAGE of {blank,4} so gathered is 2,
            // over a range 4), so the literal form asks 0 where the range has a blank.
            Some(array) => {
                let mut array = array.clone();
                for row in array.as_array_mut().into_iter().flatten() {
                    for cell in row.as_array_mut().into_iter().flatten() {
                        if cell.is_null() {
                            *cell = json!("0x0000000000000000");
                        }
                    }
                }
                array
            }
            None => json!({ "literal": token }),
        });
    }
    let array = |rows: Value| Some(json!({ "range": rows }));
    match kind {
        "array-1x1" => return array(json!([[base]])),
        "array-row" => return array(json!([[base, "2", true]])),
        "array-column" => return array(json!([[base], ["2"], [true]])),
        "array-2d" => return array(json!([[base, "2"], [true, null]])),
        _ => {}
    }
    let number = || {
        decode_argument(base, "base")
            .ok()
            .and_then(|v| v.as_number())
            .unwrap_or(1.0)
    };
    Some(match kind {
        "number" => base.clone(),
        "logical" => json!(true),
        "text-empty" => json!(""),
        "text-numeric" => {
            let x = number();
            json!(if x == 0.0 || (1e-4..1e15).contains(&x.abs()) {
                format!("{x}")
            } else {
                format!("{x:e}")
            })
        }
        "text-other" => json!("x"),
        "blank" => Value::Null,
        "error" => json!({"error": "NA"}),
        _ => return None,
    })
}

/// One reading request: its arguments and why it is asked.
struct Request {
    id: String,
    args: Vec<Value>,
    why: Vec<String>,
}

/// Rows that hold the typed items no candidate holds: a greedy cover of the missing pairs of asked
/// kinds over a base row, and one row of each error not held, in every position.
fn typed_requests(pool: &Pool, base: &[Value]) -> Vec<Request> {
    let arity = base.len();
    let asked = asked_kinds(pool.axes.as_ref().is_some_and(|(a, _)| a.literal_forms()));
    let held: BTreeSet<&str> = pool
        .candidates
        .iter()
        .flat_map(|c| c.items.iter())
        .map(|u| pool.units.names[*u].as_str())
        .collect();
    let mut todo: BTreeSet<(usize, usize, usize, usize)> = BTreeSet::new();
    for i in 0..arity {
        for j in i + 1..arity {
            for (a, ka) in asked.iter().enumerate() {
                for (b, kb) in asked.iter().enumerate() {
                    if !held.contains(format!("pair {i} {ka} {j} {kb}").as_str()) {
                        todo.insert((i, a, j, b));
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    while let Some(&(i, a, j, b)) = todo.iter().next() {
        let mut kinds: Vec<Option<usize>> = vec![None; arity];
        kinds[i] = Some(a);
        kinds[j] = Some(b);
        for p in 0..arity {
            if kinds[p].is_some() {
                continue;
            }
            let gain = |c: usize| {
                (0..arity)
                    .filter_map(|q| kinds[q].map(|k| (q, k)))
                    .filter(|&(q, k)| {
                        let pair = if q < p { (q, k, p, c) } else { (p, c, q, k) };
                        todo.contains(&pair)
                    })
                    .count()
            };
            let best = (0..asked.len())
                .max_by_key(|c| (gain(*c), std::cmp::Reverse(*c)))
                .unwrap_or(0);
            kinds[p] = Some(best);
        }
        let kinds: Vec<usize> = kinds.into_iter().map(|k| k.unwrap_or(0)).collect();
        for p in 0..arity {
            for q in p + 1..arity {
                todo.remove(&(p, kinds[p], q, kinds[q]));
            }
        }
        let args: Vec<Value> = kinds
            .iter()
            .zip(base)
            .map(|(k, b)| kind_token(asked[*k], b).unwrap_or(Value::Null))
            .collect();
        let name: Vec<&str> = kinds.iter().map(|k| asked[*k]).collect();
        out.push(Request {
            id: format!("typed:{}", name.join(",")),
            args,
            why: vec!["pair".into()],
        });
    }
    // One position has no pairs: ask each kind it does not hold on its own (COUNTBLANK).
    if arity == 1 {
        for kind in &asked {
            if !held.contains(format!("kind 0 {kind}").as_str())
                && let Some(token) = kind_token(kind, &base[0])
            {
                out.push(Request {
                    id: format!("typed:{kind}"),
                    args: vec![token],
                    why: vec!["pair".into()],
                });
            }
        }
    }
    for code in calc_verdict::value::WorksheetErrorCode::all() {
        let name = format!("{code:?}");
        let wire = calc_verdict::typed_json(&CalcValue::error(code))
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_owned))
            .unwrap_or_default();
        if !CELL_ERRORS.contains(&wire.as_str())
            || (0..arity).all(|i| held.contains(format!("error {i} {wire}").as_str()))
        {
            continue;
        }
        out.push(Request {
            id: format!("error:{wire}"),
            args: vec![json!({"error": name}); arity],
            why: vec!["pair".into()],
        });
    }
    out
}

/// Rows aimed at declared cells no candidate holds: the first point of a grid of landmark numbers
/// (0 and 1 at a flag) that lands in each such cell.
fn cell_requests(pool: &Pool) -> Result<Vec<Request>, String> {
    let Some((axes, _)) = &pool.axes else {
        return Ok(Vec::new());
    };
    let held: BTreeSet<&str> = pool
        .candidates
        .iter()
        .filter_map(|c| c.cell)
        .map(|u| pool.units.names[u].as_str())
        .collect();
    let mut wanted: BTreeSet<String> = axes
        .declared_cells()
        .into_iter()
        .map(|c| cell_name(&c))
        .filter(|c| !held.contains(c.as_str()))
        .collect();
    let arity = axes.arity();
    let flags = axes.flag_positions();
    let choices: Vec<Vec<f64>> = (0..arity)
        .map(|i| {
            if flags.contains(&i) {
                vec![0.0, 1.0]
            } else {
                LANDMARKS.to_vec()
            }
        })
        .collect();
    let total: usize = choices.iter().map(Vec::len).product();
    let point_at = |mut index: usize| -> Vec<f64> {
        choices
            .iter()
            .map(|c| {
                let v = c[index % c.len()];
                index /= c.len();
                v
            })
            .collect()
    };
    let mut out = Vec::new();
    // A variadic function's cells can depend on how many arguments there are: a grid at every
    // count up to the declared arity, fewest first.
    let shorter: Vec<Vec<Vec<f64>>> = if axes.variadic() {
        (1..arity).map(|c| choices[..c].to_vec()).collect()
    } else {
        Vec::new()
    };
    let mut try_point = |point: &[f64], wanted: &mut BTreeSet<String>| -> Result<(), String> {
        // A product of two landmarks can overflow; Excel's arguments are finite.
        if point.iter().any(|x| !x.is_finite()) {
            return Ok(());
        }
        let args: Vec<CalcValue> = point.iter().map(|x| CalcValue::number(*x)).collect();
        let Some(cell) = axes.cell(&args)? else {
            return Ok(());
        };
        if wanted.remove(&cell_name(&cell)) {
            out.push(Request {
                id: format!("cell:{}", cell.join("|")),
                args: point
                    .iter()
                    .map(|x| json!(format!("0x{:016x}", x.to_bits())))
                    .collect(),
                why: vec!["cell".into()],
            });
        }
        Ok(())
    };
    for grid in &shorter {
        let size: usize = grid.iter().map(Vec::len).product();
        for mut index in 0..size.min(GRID_LIMIT) {
            if wanted.is_empty() {
                break;
            }
            let point: Vec<f64> = grid
                .iter()
                .map(|c| {
                    let v = c[index % c.len()];
                    index /= c.len();
                    v
                })
                .collect();
            try_point(&point, &mut wanted)?;
        }
    }
    for index in 0..total.min(GRID_LIMIT) {
        if wanted.is_empty() {
            break;
        }
        try_point(&point_at(index), &mut wanted)?;
    }
    // Then a position at the product of two others (and the integers beside it): cells such as
    // "k near n p" that no landmark reaches alone.
    let numeric: Vec<usize> = (0..arity).filter(|i| !flags.contains(i)).collect();
    'outer: for &i in &numeric {
        for &j in &numeric {
            for &k in numeric.iter().filter(|k| **k > j) {
                if j == i || k == i {
                    continue;
                }
                for index in 0..total.min(GRID_LIMIT) {
                    if wanted.is_empty() {
                        break 'outer;
                    }
                    let mut point = point_at(index);
                    if point[i] != choices[i][0] {
                        continue; // each assignment of the other positions once
                    }
                    let product = point[j] * point[k];
                    let floor = product.floor();
                    for v in std::iter::once(product)
                        .chain(PRODUCT_OFFSETS.iter().flat_map(|d| [floor + d, floor - d]))
                    {
                        point[i] = v;
                        try_point(&point, &mut wanted)?;
                    }
                }
            }
        }
    }
    // Then a position equal to another, or beside it (`s = n`, `s2 = n - 1`).
    'copy: for &i in &numeric {
        for &j in numeric.iter().filter(|j| **j != i) {
            for index in 0..total.min(GRID_LIMIT) {
                if wanted.is_empty() {
                    break 'copy;
                }
                let mut point = point_at(index);
                if point[i] != choices[i][0] {
                    continue;
                }
                for d in [0.0, -1.0, 1.0, -2.0, 2.0] {
                    point[i] = point[j] + d;
                    try_point(&point, &mut wanted)?;
                }
            }
        }
    }
    Ok(out)
}

/// A number in each numeric stratum the reading path can write (no -0, no subnormal).
const STRATUM_VALUES: [(&str, f64); 15] = [
    ("+0", 0.0),
    ("neg/below-1", -0.5),
    ("neg/one", -1.0),
    ("neg/int-below-2^31", -3.0),
    ("neg/non-integer", -2.5),
    ("neg/int-2^31-2^53", -1099511627776.0),
    ("neg/2^53-2^1000", -1e20),
    ("neg/from-2^1000", -1e305),
    ("pos/below-1", 0.5),
    ("pos/one", 1.0),
    ("pos/int-below-2^31", 3.0),
    ("pos/non-integer", 2.5),
    ("pos/int-2^31-2^53", 1099511627776.0),
    ("pos/2^53-2^1000", 1e20),
    ("pos/from-2^1000", 1e305),
];

/// One row per numeric stratum no candidate holds at a position: the base row with that
/// position's number in the stratum.
fn strata_requests(pool: &Pool, base: &[Value]) -> Vec<Request> {
    let held: BTreeSet<&str> = pool
        .candidates
        .iter()
        .flat_map(|c| c.items.iter())
        .map(|u| pool.units.names[*u].as_str())
        .collect();
    let mut out = Vec::new();
    for i in 0..base.len() {
        for (stratum, x) in STRATUM_VALUES {
            if held.contains(format!("stratum {i} {stratum}").as_str()) {
                continue;
            }
            let mut args = base.to_vec();
            args[i] = json!(format!("0x{:016x}", x.to_bits()));
            out.push(Request {
                id: format!("stratum:{i}:{stratum}"),
                args,
                why: vec!["pair".into()],
            });
        }
    }
    out
}

/// Extra inputs, as `witness read --inputs` takes them: `{"function", "witnesses": [{"id",
/// "args", "why"?}]}`.
fn input_requests(path: &Path, names: &[String]) -> Result<Vec<Request>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if !doc["function"]
        .as_str()
        .is_some_and(|f| names.iter().any(|n| n == f))
    {
        return Err(format!("{}: inputs of another function", path.display()));
    }
    doc["witnesses"]
        .as_array()
        .ok_or_else(|| format!("{}: witnesses is a list", path.display()))?
        .iter()
        .map(|w| {
            Ok(Request {
                id: w["id"].as_str().unwrap_or_default().to_owned(),
                args: w["args"]
                    .as_array()
                    .cloned()
                    .ok_or_else(|| format!("{}: args is a list", path.display()))?,
                why: w["why"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|w| w.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_else(|| vec!["cell".into()]),
            })
        })
        .collect()
}

fn requests(options: &Options) -> Result<ExitCode, String> {
    let pool = pool(options)?;
    let function = options.function.as_str();
    // The base row: the lowest-hash candidate whose arguments are numbers and logicals and whose
    // answer is no error, of the declared arity where one is (else its last number repeated).
    let arity = pool.axes.as_ref().map_or_else(
        || {
            pool.candidates
                .iter()
                .map(|c| c.args.len())
                .max()
                .unwrap_or(0)
        },
        |(a, _)| a.arity(),
    );
    // Any answer but an error (ADDRESS answers text).
    let numeric = |c: &&Candidate| {
        !matches!(c.result.core(), CoreValue::Error(_) | CoreValue::Array(_))
            && c.args
                .iter()
                .all(|a| matches!(a.core(), CoreValue::Number(_) | CoreValue::Logical(_)))
    };
    let lowest = |of: Vec<&Candidate>| {
        of.into_iter()
            .min_by(|a, b| a.hash.cmp(&b.hash))
            .map(|c| c.tokens.clone())
    };
    let base = lowest(
        pool.candidates
            .iter()
            .filter(numeric)
            .filter(|c| c.args.len() == arity)
            .collect(),
    )
    .or_else(|| lowest(pool.candidates.iter().filter(numeric).collect()))
    .map(|mut tokens| {
        while tokens.len() < arity {
            tokens.push(tokens.last().cloned().unwrap_or(Value::Null));
        }
        tokens
    })
    .or_else(|| options.only_inputs.then(Vec::new))
    // A bank of array arguments alone (TRANSPOSE) gives no base row: the number 1 everywhere.
    .unwrap_or_else(|| vec![json!("0x3ff0000000000000"); arity.max(1)]);
    let mut asked = Vec::new();
    if !options.only_inputs {
        asked.extend(typed_requests(&pool, &base));
        asked.extend(strata_requests(&pool, &base));
    }
    let typed = asked.len();
    if !options.only_inputs {
        asked.extend(cell_requests(&pool)?);
    }
    let cells = asked.len() - typed;
    if let Some(path) = &options.inputs {
        asked.extend(input_requests(path, &pool.names)?);
    }
    // With --only-inputs the separator probe asks the first input row.
    let base = match asked.first() {
        Some(first) if options.only_inputs => first.args.clone(),
        _ => base,
    };
    let inputs = asked.len() - typed - cells;
    // Leave out what a candidate already holds, and repeats.
    // The context predictions are made in: the bulk layout, with the separators of the Excel the
    // service runs when Excel is to be asked (a BINOMDIST bank reading under en-ZA's U+00A0 and
    // today's "," read "1,234" differently).
    let mut context = super::steer::touchstone_bulk_context();
    let client = if options.ask {
        let client = super::oracle::connect_client(options.endpoint.as_deref())?;
        // The hello lists every environment the service has seen; one call shows which serves.
        let probe = super::steer::FuzzCase {
            id: "separator-probe".into(),
            region: "canary-request".into(),
            round: 0,
            args: base.clone(),
            prediction: String::new(),
            trace: Default::default(),
            outcome_class: String::new(),
        };
        let reply = super::oracle::ask_single_priority(
            &client,
            function,
            std::slice::from_ref(&probe),
            1,
            1,
            touchstone_client::Priority::Bulk,
            None,
        )?;
        let env = reply
            .rows
            .first()
            .and_then(|r| reply.envs.get(&r.env_id))
            .ok_or("the separator probe was not answered")?;
        let (decimal, thousands) = super::steer::touchstone_separators(env)
            .ok_or("the serving Excel's environment names no separators")?;
        context.decimal_separator = Some(decimal.to_owned());
        context.thousands_separator = Some(thousands.to_owned());
        // The Windows user locale Excel reads typed text in (GB.W's worker records it): text
        // such as "50%" or "2020-01-01" coerces by it, so predictions and readings carry it.
        context.locale = env
            .get("user_culture")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Some(client)
    } else {
        None
    };
    let known: BTreeSet<&str> = pool.candidates.iter().map(|c| c.id.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut fresh = Vec::new();
    for r in asked {
        let values = r
            .args
            .iter()
            .enumerate()
            .map(|(i, a)| decode_formed_argument(a, &format!("{}[{i}]", r.id)).map(|(v, _)| v))
            .collect::<Result<Vec<_>, _>>()?;
        let forms = token_forms(&r.args, &r.id)?;
        let typed = values
            .iter()
            .map(calc_verdict::typed_json)
            .collect::<Result<Vec<_>, _>>()?;
        let id = calc_verdict::row_id(
            function,
            &typed,
            forms.as_deref(),
            &calc_verdict::context_json(Some(&context)),
        )?;
        if !known.contains(id.as_str()) && seen.insert(id) {
            fresh.push(r);
        }
    }
    // Frozen predictions before Excel is asked.
    let cases: Vec<super::steer::FuzzCase> = fresh
        .iter()
        .map(|r| {
            let (prediction, trace, outcome_class) =
                super::steer::evaluate_traced(function, &r.args, &context);
            super::steer::FuzzCase {
                id: r.id.clone(),
                region: "canary-request".into(),
                round: 0,
                args: r.args.clone(),
                prediction,
                trace,
                outcome_class,
            }
        })
        .collect();
    let stamp = super::utc_timestamp_now();
    let scratch = pool.root.join("target/canary");
    let frozen = scratch.join(format!("{function}-requests.frozen.jsonl"));
    let digest =
        super::freeze_predictions_with_invocation(&frozen, function, &cases, Some(&context))?;
    println!(
        "xtask fuzz canary requests: {function}: {} requests ({typed} typed and strata, {cells} cells, {inputs} inputs), {} not yet held by a candidate; predictions frozen in {} (sha256 {digest})",
        typed + cells + inputs,
        cases.len(),
        frozen.display()
    );
    let Some(client) = client else {
        return Ok(ExitCode::SUCCESS);
    };
    // In chunks; a chunk Excel cannot finish (a call past the deadline) is asked again call by
    // call, and a call that still fails is left unread with the service's reason.
    // A row calc-func refuses is asked too: a refusal is a failure, so the canary holds Excel's
    // answer and the row is banked as a difference. Its frozen prediction keeps the fault.
    let sent: Vec<super::steer::FuzzCase> = cases
        .iter()
        .map(|c| match c.prediction.strip_prefix("fault:") {
            Some(kind) => super::steer::FuzzCase {
                prediction: format!("refused:{kind}"),
                ..c.clone()
            },
            None => c.clone(),
        })
        .collect();
    let reply = ask_in_chunks(&client, function, &sent, CHUNK)?;
    // Readings: one per Excel environment, with the bulk invocation and the capture date.
    let mut readings: Vec<ReadingSource> = Vec::new();
    let mut rows = Vec::new();
    let mut discrepancies = Vec::new();
    let (mut matched, mut differed, mut unread) = (0, 0, BTreeMap::<String, usize>::new());
    for ((case, judged), request) in sent.iter().zip(&reply.rows).zip(&fresh) {
        use super::cluster::RowOutcome;
        let expected = match &judged.outcome {
            RowOutcome::Matched => {
                matched += 1;
                case.prediction.clone()
            }
            RowOutcome::Discrepancy {
                expected,
                severity,
                ulp,
            } => {
                differed += 1;
                discrepancies.push(super::cluster::DiscrepancyRow {
                    case: case.clone(),
                    expected: expected.clone(),
                    severity: *severity,
                    ulp: *ulp,
                    env_id: judged.env_id.clone(),
                    cluster_key: format!("canary-request {function}"),
                });
                expected.clone()
            }
            other => {
                let what = match other {
                    RowOutcome::HarnessFault { fault } => format!("not sent, our {fault}"),
                    RowOutcome::Unread { reason } => format!("unread: {reason}"),
                    _ => "Excel crashed on it".to_owned(),
                };
                *unread.entry(what).or_default() += 1;
                continue;
            }
        };
        let env = reply.envs.get(&judged.env_id);
        if env
            .and_then(super::steer::touchstone_separators)
            .is_some_and(|(d, t)| {
                Some(d) != context.decimal_separator.as_deref()
                    || Some(t) != context.thousands_separator.as_deref()
            })
            || env.is_some_and(|e| {
                e.get("user_culture").and_then(Value::as_str) != context.locale.as_deref()
            })
        {
            *unread
                .entry("answered by an Excel with other separators or locale than predicted".into())
                .or_default() += 1;
            continue;
        }
        let field = |k: &str| {
            env.and_then(|e| e.get(k))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let mut invocation = context.clone();
        if let Some(env) = env
            && let Some((decimal, thousands)) = super::steer::touchstone_separators(env)
        {
            invocation.decimal_separator = Some(decimal.to_owned());
            invocation.thousands_separator = Some(thousands.to_owned());
        }
        invocation.capture_date = Some(stamp[..10].to_owned());
        let source = format!(
            "touchstone/1 env {} (lane {}, {stamp})",
            judged.env_id, options.lane
        );
        let reading = match readings.iter().find(|r| r.source == source) {
            Some(r) => r.id.clone(),
            None => {
                let id = format!("t{}", readings.len() + 1);
                readings.push(ReadingSource {
                    id: id.clone(),
                    source,
                    excel_build: field("build").or_else(|| field("version")),
                    platform: Some("Windows".into()),
                    bitness: field("machine").map(|m| {
                        if m.contains("64") {
                            "64-bit".into()
                        } else {
                            "32-bit".into()
                        }
                    }),
                    cpu: field("cpu"),
                    invocation: Some(invocation),
                });
                id
            }
        };
        rows.push(WitnessRow {
            id: String::new(),
            args: case.args.clone(),
            result_index: None,
            expected,
            reading,
            calc_func: None,
            v2: Some(RowV2 {
                forms: None,
                other: Vec::new(),
                why: request.why.clone(),
                provenance: Some(
                    [("locator".to_owned(), json!(request.id))]
                        .into_iter()
                        .collect(),
                ),
            }),
        });
    }
    let mut set = WitnessSet {
        function: function.to_owned(),
        selection: String::new(),
        readings,
        witnesses: Vec::new(),
        header: Some(
            [("profile".to_owned(), json!("readings/1"))]
                .into_iter()
                .collect(),
        ),
    };
    for mut row in rows {
        row.id = set.typed_row(&row)?.1;
        set.witnesses.push(row);
    }
    let out = options
        .out
        .clone()
        .unwrap_or_else(|| scratch.join(format!("{function}-requests.readings.jsonl")));
    fs::write(&out, set.encode_v2()?).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "xtask fuzz canary requests: Excel answered {} of {} ({matched} as we predicted, {differed} otherwise); {} not answered {:?}; readings in {}",
        matched + differed,
        cases.len(),
        unread.values().sum::<usize>(),
        unread,
        out.display()
    );
    if let Some(dir) = &options.bank_rows_out
        && !discrepancies.is_empty()
    {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(format!(
            "{function}-canary-requests-{}.json",
            stamp.replace([':', '-'], "")
        ));
        let refs: Vec<&super::cluster::DiscrepancyRow> = discrepancies.iter().collect();
        let text = super::cluster::encode_witness_set_json(
            function,
            &options.lane,
            &format!("{}", path.display()),
            "cargo xtask fuzz canary requests: Excel's answers that differ from the frozen prediction",
            &stamp,
            &reply.envs,
            &context,
            &refs,
        )?;
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        println!(
            "xtask fuzz canary requests: {} differing rows banked in {}",
            refs.len(),
            path.display()
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// The errors the Excel worker can write into an argument cell (its `Codes`).
const CELL_ERRORS: [&str; 7] = ["null", "div0", "value", "ref", "name", "num", "na"];

/// Calls per request when reading requests are asked.
const CHUNK: usize = 32;

fn ask_in_chunks(
    client: &touchstone_client::Client,
    function: &str,
    cases: &[super::steer::FuzzCase],
    chunk: usize,
) -> Result<super::oracle::BatchReplyAggregate, String> {
    let mut all = super::oracle::BatchReplyAggregate {
        rows: Vec::new(),
        envs: BTreeMap::new(),
        worker_calls: BTreeMap::new(),
        excel_seconds: 0.0,
    };
    for part in cases.chunks(chunk.max(1)) {
        let ask = |part: &[super::steer::FuzzCase]| {
            super::oracle::ask_single_priority(
                client,
                function,
                part,
                part.len(),
                1,
                touchstone_client::Priority::Bulk,
                None,
            )
        };
        let replies = match ask(part) {
            Ok(reply) => vec![reply],
            Err(_) if part.len() > 1 => part
                .iter()
                .map(|case| ask(std::slice::from_ref(case)).unwrap_or_else(|e| unread_reply(e)))
                .collect(),
            Err(e) => vec![unread_reply(e)],
        };
        for reply in replies {
            all.rows.extend(reply.rows);
            all.envs.extend(reply.envs);
            all.excel_seconds += reply.excel_seconds;
        }
    }
    Ok(all)
}

fn unread_reply(error: String) -> super::oracle::BatchReplyAggregate {
    let reason = error.split(':').take(2).collect::<Vec<_>>().join(":");
    super::oracle::BatchReplyAggregate {
        rows: vec![super::oracle::JudgedRow {
            outcome: super::cluster::RowOutcome::Unread { reason },
            excel_encoded: None,
            env_id: "unknown".into(),
        }],
        envs: BTreeMap::new(),
        worker_calls: BTreeMap::new(),
        excel_seconds: 0.0,
    }
}

/// Why no row holds a declared item: what the reading path cannot ask, or a request to make.
fn hole_reason(item: &str) -> &'static str {
    let words: Vec<&str> = item.split(' ').collect();
    if words.contains(&"missing") {
        "the reading path cannot omit an argument: touchstone/1 has no token for it (dc-p0pvr)"
    } else if words[0] == "stratum" && (words[2] == "-0" || words[2].ends_with("subnormal")) {
        "arguments are written through Value2, which carries no -0 and no subnormal (dc-p0pvr)"
    } else if words[0] == "error" && !CELL_ERRORS.contains(&words[2]) {
        "touchstone/1 writes only the seven classic errors into argument cells (dc-p0pvr)"
    } else if words.iter().any(|w| *w == "number@literal" || *w == "error@literal") {
        "touchstone/1 has no token for a number or an error written in the formula (dc-p0pvr)"
    } else {
        "no candidate holds it: a reading request"
    }
}

fn check(options: &Options) -> Result<ExitCode, String> {
    let root = root()?;
    let function = options.function.as_str();
    let path = options
        .file
        .clone()
        .unwrap_or_else(|| root.join(DIR).join(format!("{function}.jsonl")));
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    // Checks 2 and 3 (ids recompute, readings listed): the decoder refuses a file otherwise.
    let set = WitnessSet::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let header = set.header.clone().unwrap_or_default();
    let axes = axes_of(&root, function)?;
    let mut failures = Vec::new();
    if header.get("axes").and_then(Value::as_str) != axes.as_ref().map(|(_, d)| d.as_str()) {
        failures.push("the header's axes digest is not the axes file's".to_owned());
    }
    // Check 1: the coverage recomputes, holes included.
    let rows: Vec<(Vec<CalcValue>, Option<Vec<Form>>, CalcValue)> = set
        .witnesses
        .iter()
        .map(|w| {
            let args = w
                .args
                .iter()
                .map(|a| decode_formed_argument(a, &w.id).map(|(v, _)| v))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((args, token_forms(&w.args, &w.id)?, decode_result(&w.expected)?))
        })
        .collect::<Result<_, String>>()?;
    let range = portfolio::measure(
        rows.iter().map(|(args, forms, result)| Row {
            args,
            forms: forms.as_deref(),
            result,
        }),
        axes.as_ref().map(|(a, _)| a),
    )?;
    let written = &header["coverage"];
    let mut recomputed = vec![
        ("rows", range.rows),
        ("signatures", range.signatures),
        ("typed", range.typed),
        ("typed_declared", range.typed_declared),
        ("strata", range.strata),
        ("strata_declared", range.strata_declared),
    ];
    if let Some((cells, declared, _)) = range.cells {
        recomputed.push(("cells", cells));
        recomputed.push(("cells_declared", declared));
    }
    for (key, value) in &recomputed {
        if written[*key].as_u64() != Some(*value as u64) {
            failures.push(format!(
                "coverage {key}: the header says {}, the rows give {value}",
                written[*key]
            ));
        }
    }
    let mut held: BTreeSet<String> = BTreeSet::new();
    for (args, forms, _) in &rows {
        let (projected, pforms) = classified(axes.as_ref().map(|(a, _)| a), args, forms.as_deref());
        held.extend(portfolio::typed_items(&projected, pforms.as_deref()));
        held.extend(portfolio::strata_items(&projected));
        if let Some((a, _)) = &axes
            && let Some(cell) = a.cell(args)?
        {
            held.insert(cell_name(&cell));
        }
    }
    let arity = axes.as_ref().map_or_else(
        || rows.iter().map(|r| r.0.len()).max().unwrap_or(0),
        |(a, _)| a.arity(),
    );
    let literal = axes.as_ref().is_some_and(|(a, _)| a.literal_forms());
    let holes: BTreeSet<String> = portfolio::declared_typed(arity, literal)
        .into_iter()
        .chain(portfolio::declared_strata(arity))
        .chain(
            axes.iter()
                .flat_map(|(a, _)| a.declared_cells())
                .map(|c| cell_name(&c)),
        )
        .filter(|item| !held.contains(item))
        .collect();
    let listed: BTreeSet<String> = written["holes"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|h| h["what"].as_array().into_iter().flatten())
        .filter_map(|w| w.as_str().map(str::to_owned))
        .collect();
    if holes != listed {
        failures.push(format!(
            "holes: {} listed, {} recomputed, {} differ",
            listed.len(),
            holes.len(),
            listed.symmetric_difference(&holes).count()
        ));
    }
    // Check 3: readings without an Excel key are reported.
    let unkeyed: Vec<&str> = header["readings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r.get("excel_key").is_none())
        .filter_map(|r| r["id"].as_str())
        .collect();
    // Check 4: no protected identity is missing.
    let names: Vec<String> = std::iter::once(function.to_owned())
        .chain(
            header["aliases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a.as_str().map(str::to_owned)),
        )
        .collect();
    let ids: BTreeSet<&str> = set.witnesses.iter().map(|w| w.id.as_str()).collect();
    for (id, why) in ledger(&root, &names)? {
        if !ids.contains(id.as_str()) {
            failures.push(format!("protected identity {id} ({why}) is missing"));
        }
    }
    println!(
        "xtask fuzz canary check: {}: {} rows; every id recomputes and every reading is listed; coverage {}; readings without an Excel key (dc-t0kqx): {}; {}",
        path.display(),
        set.witnesses.len(),
        recomputed
            .iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>()
            .join(", "),
        if unkeyed.is_empty() {
            "none".to_owned()
        } else {
            format!(
                "{} of {}",
                unkeyed.len(),
                header["readings"].as_array().map_or(0, Vec::len)
            )
        },
        if failures.is_empty() {
            "every check holds".to_owned()
        } else {
            failures.join("; ")
        }
    );
    Ok(if failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// dc-dpr8g: DATE's arguments read on Excel 20430 (no locale recorded) and on 20527 (en-ZA)
    /// with different answers are one invocation; contexts that record different separators are not.
    #[test]
    fn readings_in_compatible_contexts_conflict_and_different_contexts_stay_apart() {
        let old = calc_verdict::WitnessInvocation {
            input_transport: Some("cell_value2_bulk".into()),
            compatibility_version: Some("2".into()),
            ..Default::default()
        };
        let new = calc_verdict::WitnessInvocation {
            locale: Some("en-ZA".into()),
            decimal_separator: Some(".".into()),
            ..old.clone()
        };
        let comma = calc_verdict::WitnessInvocation {
            decimal_separator: Some(",".into()),
            ..new.clone()
        };
        assert!(compatible(Some(&old), Some(&new)));
        assert!(compatible(None, Some(&new)));
        assert!(!compatible(Some(&new), Some(&comma)));
        let reading = |build: &str, invocation: &calc_verdict::WitnessInvocation| ReadingSource {
            id: String::new(),
            source: build.into(),
            excel_build: Some(build.into()),
            platform: None,
            bitness: None,
            cpu: None,
            invocation: Some(invocation.clone()),
        };
        let args = vec![json!("0xc1e0000000200002"), json!("0x402a000000000000"), json!("0x3ff0000000000000")];
        let a = candidate(args.clone(), "0x4076f00000000000".into(), reading("20430", &old)).unwrap();
        let b = candidate(args.clone(), "error:Num".into(), reading("20527", &new)).unwrap();
        let c = candidate(args, "0x4076f00000000000".into(), reading("20625", &comma)).unwrap();
        let merged = merge_conflicts(vec![a, b, c]);
        assert_eq!(merged.len(), 2);
        let row = merged.iter().find(|c| c.expected == "error:Num").unwrap();
        assert!(row.why.contains("conflict"));
        assert_eq!(row.other.len(), 1);
        assert_eq!(row.other[0].1, "0x4076f00000000000");
    }

    #[test]
    fn holes_name_what_the_reading_path_cannot_ask() {
        assert!(hole_reason("kind 2 missing").contains("cannot omit"));
        assert!(hole_reason("pair 0 number 3 missing").contains("cannot omit"));
        assert!(hole_reason("stratum 1 -0").contains("Value2"));
        assert!(hole_reason("stratum 0 neg/subnormal").contains("Value2"));
        assert!(hole_reason("stratum 0 neg/below-1").contains("reading request"));
        assert!(hole_reason("cell k<0 | p=0 | n<=64 | mass").contains("reading request"));
        assert!(hole_reason("error 1 spill").contains("seven classic errors"));
        assert!(hole_reason("error 1 num").contains("reading request"));
        assert!(hole_reason("pair 0 array-row 1 number").contains("reading request"));
        assert!(hole_reason("pair 0 number@literal 1 number").contains("formula (dc-p0pvr)"));
        assert!(hole_reason("kind 3 error@literal").contains("formula (dc-p0pvr)"));
        assert_eq!(
            kind_token("text-numeric@literal", &json!("0x3ff0000000000000")),
            Some(json!({"literal": "1"}))
        );
        assert_eq!(
            kind_token("array-row", &json!("0x3ff0000000000000")),
            Some(json!({"range": [["0x3ff0000000000000", "2", true]]}))
        );
        assert_eq!(
            kind_token("array-row@literal", &json!("0x3ff0000000000000")),
            Some(json!([["0x3ff0000000000000", "2", true]]))
        );
        assert_eq!(
            kind_token("array-2d@literal", &json!("0x3ff0000000000000")),
            Some(json!([["0x3ff0000000000000", "2"], [true, "0x0000000000000000"]]))
        );
        assert_eq!(cell_name(&["a".into(), "b".into()]), "cell a | b");
        assert!(discrete(&CalcValue::number(1.0)));
        assert!(!discrete(&CalcValue::number(0.5)));
    }
}
