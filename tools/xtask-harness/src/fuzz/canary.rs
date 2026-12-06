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
//! The header's coverage lists every declared item and cell no row holds as a hole.
//!
//! `check --func F [<file>]` makes the four checks of a canary file: the coverage recomputes, every
//! id recomputes and every reading is listed (the decoder refuses a file otherwise), every reading
//! has an Excel key (reported; the key arrives with dc-t0kqx), and no protected identity is missing.

use crate::cargo::Workspace;
use crate::witness::{BankReading, full_bank};
use calc_verdict::portfolio::{self, Axes, Form, Row};
use calc_verdict::value::{CalcValue, CoreValue};
use calc_verdict::{ReadingSource, RowV2, WitnessRow, WitnessSet, decode_argument, decode_result};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "cargo xtask fuzz canary (select --func <F> [--candidates <set>]... [--seed <text>] [--out <path>] | check --func <F> [<file>])";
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
}

fn parse(raw: &[String]) -> Result<Options, String> {
    let mut options = Options {
        function: String::new(),
        candidates: Vec::new(),
        seed: DEFAULT_SEED.to_owned(),
        out: None,
        file: None,
    };
    let mut args = raw.iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--func" => options.function = value()?.to_ascii_uppercase(),
            "--candidates" => options.candidates.push(PathBuf::from(value()?)),
            "--seed" => options.seed = value()?,
            "--out" => options.out = Some(PathBuf::from(value()?)),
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

fn candidate(
    tokens: Vec<Value>,
    forms: Option<Vec<Form>>,
    expected: String,
    reading: ReadingSource,
) -> Result<Candidate, String> {
    let args = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| decode_argument(t, &format!("args[{i}]")))
        .collect::<Result<Vec<_>, _>>()?;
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
    let mut c = candidate(first.args, None, first.expected.clone(), env)?;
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
        let mut c = candidate(
            w.args.clone(),
            v2.forms.clone(),
            w.expected.clone(),
            reading.clone(),
        )?;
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

fn select(options: &Options) -> Result<ExitCode, String> {
    let root = root()?;
    let function = options.function.as_str();
    let axes = axes_of(&root, function)?;
    let names: Vec<String> = std::iter::once(function.to_owned())
        .chain(axes.iter().flat_map(|(a, _)| a.aliases().to_vec()))
        .collect();

    // Candidates, the identical invocation from two sources kept once (the bank's first).
    let (bank, evidence) = full_bank(&root, function)?;
    let bank_rows = bank.len();
    let mut candidates: Vec<Candidate> = Vec::new();
    for readings in bank {
        if let Some(c) = from_bank(readings)? {
            candidates.push(c);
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
    let mut candidates = kept;

    // Items and cells.
    let mut units = Units {
        names: Vec::new(),
        index: BTreeMap::new(),
    };
    let mut cell_rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, c) in candidates.iter_mut().enumerate() {
        let mut items: Vec<usize> = portfolio::typed_items(&c.args, c.forms.as_deref())
            .into_iter()
            .chain(portfolio::strata_items(&c.args))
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

    // 1. Protected rows; a historical cluster over the limit is sampled by cell.
    let mut chosen: BTreeSet<usize> = BTreeSet::new();
    let mut why: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let required = ledger(&root, &names)?;
    let mut clusters: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (n, c) in candidates.iter().enumerate() {
        if let Some(cluster) = &c.cluster {
            clusters.entry(cluster.as_str()).or_default().push(n);
        } else if c.protected() || required.iter().any(|(id, _)| *id == c.id) {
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

    // Order: greedy by new items and cells, protected first among equal gains, then hash.
    let mut rest: Vec<usize> = chosen.iter().copied().collect();
    let rank = |n: usize| (!candidates[n].protected(), candidates[n].hash.clone());
    rest.sort_by_key(|n| rank(*n));
    let mut order = Vec::with_capacity(rest.len());
    let mut seen_units: BTreeSet<usize> = BTreeSet::new();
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
                why: why.get(&n).into_iter().flatten().cloned().collect(),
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

/// Why no row holds a declared item: what the reading path cannot ask, or a request to make.
fn hole_reason(item: &str) -> &'static str {
    let words: Vec<&str> = item.split(' ').collect();
    if words.contains(&"missing") {
        "the reading path cannot omit an argument (touchstone/1 has no token for it)"
    } else if words[0] == "stratum" && (words[2] == "-0" || words[2].ends_with("subnormal")) {
        "arguments are written through Value2, which carries no -0 and no subnormal"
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
                .map(|a| decode_argument(a, &w.id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((
                args,
                w.v2.as_ref().and_then(|v| v.forms.clone()),
                decode_result(&w.expected)?,
            ))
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
        held.extend(portfolio::typed_items(args, forms.as_deref()));
        held.extend(portfolio::strata_items(args));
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

    #[test]
    fn holes_name_what_the_reading_path_cannot_ask() {
        assert!(hole_reason("kind 2 missing").contains("cannot omit"));
        assert!(hole_reason("pair 0 number 3 missing").contains("cannot omit"));
        assert!(hole_reason("stratum 1 -0").contains("Value2"));
        assert!(hole_reason("stratum 0 neg/subnormal").contains("Value2"));
        assert!(hole_reason("stratum 0 neg/below-1").contains("reading request"));
        assert!(hole_reason("cell k<0 | p=0 | n<=64 | mass").contains("reading request"));
        assert_eq!(cell_name(&["a".into(), "b".into()]), "cell a | b");
        assert!(discrete(&CalcValue::number(1.0)));
        assert!(!discrete(&CalcValue::number(0.5)));
    }
}
