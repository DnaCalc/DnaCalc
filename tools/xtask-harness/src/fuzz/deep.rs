//! `cargo xtask fuzz deep`: one deep visit of one function against Excel (dc-gp8ef, owner
//! 2026-12-11: every function compared with Excel on about a million inputs, then more).
//!
//! A visit is `(function, seed)`. It draws cases from the generators the steered fuzzer already
//! has (`domain.rs`, `spec_gen.rs` and the hints), evaluates ours in this process through the
//! witness route the fuzzer judges with, and asks Excel through Touchstone at bulk priority in
//! requests that start at 64, 256 and 1,024 calls and grow to at most 62,500 while the time
//! measured for the previous request predicts the next stays short. The visit stops at its
//! Excel-second budget (60 s by default, ramp and re-asks included) or on the first deadline kill
//! (a kill is never retried: six close the function to every lane for an hour).
//!
//! Every difference is asked again alone (one call per request) before it counts. Only confirmed
//! differences are kept, as bank rows (`dnacalc-witness-set/1`). The visit appends one line to
//! `progress.tsv`: function, time, seed, asked, compared, differed, confirmed, refused by us,
//! seconds of Excel, then the reason it stopped and the versions. A case that was not compared
//! is never counted as compared; a refusal by our engine (`fault:*`) is counted as ours.

use super::cluster::{DiscrepancyRow, RowOutcome, cluster_key_for, encode_witness_set_json_from};
use super::domain::DomainSpec;
use super::oracle::{JudgedRow, active_touchstone_invocation, ask_single_priority, connect_client};
use super::rng::{Rng, canonical_case_key};
use super::steer::FuzzCase;
use super::{FuzzConfig, utc_timestamp_now};
use calc_func::trace::RouteTrace;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;
use touchstone_client::{Client, Priority};

const USAGE: &str = "cargo xtask fuzz deep --func <F> [--seed <N>] [--cases <N>] [--excel-seconds <S>] \
[--skip <N>] [--wall-seconds <S>] [--out-dir <dir>] [--endpoint <path>] [--threads <N>] [--max-confirm <N>] \
[--max-request <N>] [--rev <REV>] [--recipe <file.gen> --batch <NAME> | --shapes <family> | --sheet] [--dry | --list]";

/// Excel requests never carry more calls than this (the plan's measured bulk request).
const MAX_REQUEST: usize = 62_500;
/// The first requests of every visit (smart-fuzzer-plan section 4.2's cost ramp).
const RAMP: [usize; 3] = [64, 256, 1_024];
/// A request is grown only while the previous one predicts it finishes within this many seconds.
const TARGET_REQUEST_SECONDS: f64 = 4.0;
/// Excel seconds held back from the case requests for the single re-asks.
const CONFIRM_RESERVE_SECONDS: f64 = 12.0;
/// At most this many differences of one cause (cluster key) are asked again alone per visit.
const CONFIRM_PER_CLUSTER: usize = 4;
/// Refused cases of a visit asked of Excel alone, per fault and per visit (`ask_refused`).
const REFUSED_ASKS_PER_FAULT: usize = 3;
const REFUSED_ASKS_PER_VISIT: usize = 8;

/// Our engine's refusals in a visit: per fault, the count and the first few cases, each with
/// Excel's answer once `ask_refused` has asked it.
type Refusals = BTreeMap<String, (usize, Vec<(FuzzCase, Option<String>)>)>;
/// dc-4pn60: functions on which Excel's worker has hung until the deadline killed it (the old
/// sweep: BETADIST 2,450 of 2,450 cases unread, GAMMA.DIST 91%, BETA.DIST 78%, ...). Measured on
/// 2026-12-11 with single calls: BETADIST(0.5, a, 2) answers in 0.2 s for a up to 1e200 and did not
/// answer in 120 s at a = 1e300; BETADIST(0.5, a, a) answers in 0.2 s up to a = 1e307. Our engine is
/// fast on all of them, so our time cannot flag these rows. Until the region is mapped, rows of
/// these functions with an argument of magnitude 1e250 or more are not sent, and are counted as held.
/// GAMMA.DIST and GAMMADIST also have a mapped rule (`gamma_hang_risk`), but taking them out of
/// this hold let a round-1 batch of seed 1212846 run past Excel's deadline (lane fxd1, 2026-12-12),
/// so a second hang among their large arguments is still unmapped.
const EXCEL_HANG_PRONE: &[&str] = &[
    "BETADIST",
    "BETA.DIST",
    "BETAINV",
    "BETA.INV",
    "GAMMADIST",
    "GAMMA.DIST",
    "GAMMAINV",
    "GAMMA.INV",
    "IRR",
    "MUNIT",
];
const EXCEL_HANG_MAGNITUDE: f64 = 1e250;
/// Loop counts Excel does not finish within the worker's deadline (lane fzb1, single calls with a
/// 120 s wait on 2026-12-11, each killed as excel-deadline): PERMUT(1.44e9, 1.03e9), VDB with an end
/// period of 1.16e23 and of 1e300, AMORDEGRC with a period of 5.18e10. PERMUT(1e5, 1e4) answered
/// #NUM! in 0.2 s. Our engine hangs on the same rows (dc-067ka, dc-y4ahp, dc-otqww). Provisional
/// bounds, far above any period or count a person types: an argument at the index at or past the
/// bound is held. (function, argument index, bound)
const EXCEL_LOOP_BOUNDS: &[(&str, usize, f64)] = &[
    ("PERMUT", 1, 1e6),
    ("PERMUTATIONA", 1, 1e6),
    ("VDB", 2, 1e7),
    ("VDB", 3, 1e7),
    ("VDB", 4, 1e7),
    ("AMORDEGRC", 4, 1e7),
    // MUNIT(n) spills n x n cells: past 64 x 64 Touchstone cannot read the answer back, and Excel
    // runs past the worker's deadline building it (MUNIT seed 1, 2026-12-12: a request
    // quarantined after two deadlines). Such rows could never be compared.
    ("MUNIT", 0, 65.0),
];

/// POISSON and POISSON.DIST cumulative with a negative mean (lane fzb1, 2026-12-12, Excel
/// 16.0.20625): Excel sums the series without the mean check, quickly for small terms
/// (POISSON.DIST(0.1, -0.125, TRUE) is 1.133 in 0.2 s) and past the worker's deadline for
/// (230.0000000000001, -2^53, TRUE) and (1.9e302, -3.2e-9, TRUE); a negative x is #NUM! at once.
/// Provisional bound: such a row with x past 1,000 or a mean below -1,000 is held.
fn poisson_hang_risk(function: &str, args: &[Value]) -> bool {
    if !matches!(function, "POISSON" | "POISSON.DIST") {
        return false;
    }
    let number = |i: usize| {
        args.get(i)
            .and_then(super::rng::parse_hex_bits)
            .map(f64::from_bits)
    };
    let cumulative = match args.get(2) {
        Some(Value::Bool(b)) => *b,
        Some(v) => super::rng::parse_hex_bits(v).is_some_and(|bits| f64::from_bits(bits) != 0.0),
        None => false,
    };
    match (number(0), number(1)) {
        (Some(x), Some(mean)) => {
            cumulative && mean < 0.0 && x >= 0.0 && (x > 1000.0 || mean < -1000.0)
        }
        _ => false,
    }
}

/// GAMMA.DIST and GAMMADIST cumulative at a huge shape and a small x / beta (lane fxd1, 2026-12-12,
/// Excel 16.0.20625.20174, single calls at bulk priority): the lower incomplete-gamma continued
/// fraction stops only at a step of exactly 1, and once the shape absorbs x / beta and the step count
/// each step is the shape times its stored reciprocal, which for some shapes is 1 - 2^-53. Excel then
/// loops past the worker's deadline: GAMMA.DIST(1.25e-49, a, 0.00207, TRUE) at a = 1e175 and
/// 7.86e186 (both a * st(1/a) = 1 - 2^-53), where a = 1e3 .. 1e160 answer at once (#NUM! from 1e20 to
/// 1e120, 0 at 1e140 and 1e160, as ours). The fuzzer's seed 1212721 met this at row 1,119 of round 0.
/// Provisional bound below the 1e250 cut: a cumulative row with shape at or above 1e130 and
/// x / beta below 1.1 is held.
fn gamma_hang_risk(function: &str, args: &[Value]) -> bool {
    if !matches!(function, "GAMMA.DIST" | "GAMMADIST") {
        return false;
    }
    let number = |i: usize| {
        args.get(i)
            .and_then(super::rng::parse_hex_bits)
            .map(f64::from_bits)
    };
    let cumulative = match args.get(3) {
        Some(Value::Bool(b)) => *b,
        Some(v) => super::rng::parse_hex_bits(v).is_some_and(|bits| f64::from_bits(bits) != 0.0),
        None => false,
    };
    match (number(0), number(1), number(2)) {
        (Some(x), Some(shape), Some(scale)) => {
            cumulative && shape >= 1e130 && scale > 0.0 && x >= 0.0 && x / scale < 1.1
        }
        _ => false,
    }
}

/// Whether Excel is known to hang on this call (dc-4pn60): such rows are held, not sent.
pub(crate) fn excel_hang_risk(function: &str, args: &[Value]) -> bool {
    if poisson_hang_risk(function, args) || gamma_hang_risk(function, args) {
        return true;
    }
    fn big(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(big),
            Value::Object(map) => map.values().any(big),
            _ => super::rng::parse_hex_bits(value)
                .is_some_and(|bits| f64::from_bits(bits).abs() >= EXCEL_HANG_MAGNITUDE),
        }
    }
    let looped = EXCEL_LOOP_BOUNDS.iter().any(|&(name, index, bound)| {
        name == function
            && args
                .get(index)
                .and_then(super::rng::parse_hex_bits)
                .is_some_and(|bits| f64::from_bits(bits).abs() >= bound)
    });
    looped || (EXCEL_HANG_PRONE.contains(&function) && args.iter().any(big))
}

/// Our engine's time above which a case is asked alone (dc-4pn60).
const SLOW_CASE_SECONDS: f64 = 0.05;
/// At most this many such single requests per visit.
const SLOW_CASES_PER_VISIT: usize = 16;
/// Past the single asks, slow cases go in small requests only while every single ask answered
/// within this many seconds (Excel is then not slow on them; ours is).
const SLOW_LANE_ALONE_SECONDS: f64 = 2.0;
/// Consecutive duplicate draws after which the generator counts as exhausted for this visit.
const MAX_DUPLICATE_DRAWS: usize = 2_000;

/// Functions whose answer is not a function of their arguments, or that read the sheet they sit
/// on: a grid answer cannot be compared with ours (dc-4pn60 (3); smart-fuzzer-plan 4.3).
pub(crate) fn deep_skip_reason(function: &str) -> Option<&'static str> {
    match function {
        "RAND" | "RANDBETWEEN" | "RANDARRAY" | "NOW" | "TODAY" => Some("volatile"),
        // ROWS, COLUMNS, AREAS and ISREF read only the shape or kind of their argument.
        "OFFSET" | "ISFORMULA" | "FORMULATEXT" | "PHONETIC" | "EUROCONVERT" | "ROW" | "COLUMN"
        | "SHEET" | "SHEETS" | "INDIRECT" => Some("needs-sheet"),
        // The Euro Currency Tools add-in's function: the bulk workers run without add-ins (Excel
        // answers #NAME?) and our catalogue has no entry (NotCatalogued), so nothing is compared
        // (dc-4pn60 (3): listed as not covered, never counted as cases).
        "_EUROTOOL.EUROCONVERT" => Some("add-in-not-loaded"),
        _ => None,
    }
}

struct Options {
    function: String,
    seed: u64,
    cases: usize,
    skip: usize,
    excel_seconds: f64,
    wall_seconds: f64,
    out_dir: PathBuf,
    endpoint: Option<PathBuf>,
    threads: usize,
    max_confirm: usize,
    max_request: usize,
    rev: String,
    /// A designed batch (`dnacalc-gen/1`) instead of the domain generators: the visit takes the
    /// batch's rows `skip..skip + cases` for the call to `function`.
    recipe: Option<(PathBuf, String)>,
    /// Evaluate ours only, no Excel: print the time distribution and the slowest cases.
    dry: bool,
    /// With `--dry`: print the drawn cases' arguments, one JSON line each, without evaluating
    /// them (to find the case that hangs a visit).
    list: bool,
    /// Designed range and array cases (`deep_shapes.rs`) instead of the domain generators.
    shapes: Option<String>,
    /// Sheet cases (`deep_sheets.rs`, dc-hxemv): probes over one laid-out sheet per visit.
    sheet: bool,
}

impl Options {
    fn parse(raw: &[String]) -> Result<Self, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
        let mut opts = Self {
            function: String::new(),
            seed: 1,
            cases: 100_000,
            skip: 0,
            excel_seconds: 60.0,
            wall_seconds: 900.0,
            out_dir: PathBuf::from(home).join("codex-runs/deep"),
            endpoint: None,
            threads: 6,
            max_confirm: 256,
            max_request: MAX_REQUEST,
            rev: "unknown".to_owned(),
            recipe: None,
            dry: false,
            list: false,
            shapes: None,
            sheet: false,
        };
        let mut recipe_file = None;
        let mut batch = None;
        let mut it = raw.iter();
        while let Some(flag) = it.next() {
            if flag == "--dry" {
                opts.dry = true;
                continue;
            }
            if flag == "--list" {
                opts.dry = true;
                opts.list = true;
                continue;
            }
            if flag == "--sheet" {
                opts.sheet = true;
                continue;
            }
            let value = it
                .next()
                .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?;
            let bad = |_: std::num::ParseIntError| format!("invalid {flag} {value}");
            let bad_f = |_: std::num::ParseFloatError| format!("invalid {flag} {value}");
            match flag.as_str() {
                "--func" => opts.function = value.to_ascii_uppercase(),
                "--seed" => opts.seed = value.parse().map_err(bad)?,
                "--cases" => opts.cases = value.parse().map_err(bad)?,
                "--skip" => opts.skip = value.parse().map_err(bad)?,
                "--excel-seconds" => opts.excel_seconds = value.parse().map_err(bad_f)?,
                "--wall-seconds" => opts.wall_seconds = value.parse().map_err(bad_f)?,
                "--out-dir" => opts.out_dir = value.into(),
                "--endpoint" => opts.endpoint = Some(value.into()),
                "--threads" => opts.threads = value.parse::<usize>().map_err(bad)?.max(1),
                "--max-confirm" => opts.max_confirm = value.parse().map_err(bad)?,
                "--max-request" => {
                    opts.max_request = value.parse::<usize>().map_err(bad)?.clamp(1, MAX_REQUEST)
                }
                "--rev" => opts.rev = value.clone(),
                "--recipe" => recipe_file = Some(PathBuf::from(value)),
                "--batch" => batch = Some(value.clone()),
                "--shapes" => opts.shapes = Some(value.clone()),
                _ => return Err(format!("unknown option {flag}\n{USAGE}")),
            }
        }
        if opts.function.is_empty() {
            return Err(format!("--func is required\n{USAGE}"));
        }
        opts.recipe = match (recipe_file, batch) {
            (Some(file), Some(batch)) => Some((file, batch)),
            (None, None) => None,
            _ => return Err(format!("--recipe and --batch go together\n{USAGE}")),
        };
        Ok(opts)
    }

    /// The progress line's seed column: the number, the designed batch's name, or
    /// `shapes/<family>/<seed>`.
    fn seed_label(&self) -> String {
        match (&self.recipe, &self.shapes) {
            (Some((_, batch)), _) => batch.clone(),
            (None, Some(family)) => format!("shapes/{family}/{}", self.seed),
            (None, None) if self.sheet => format!("sheet/{}", self.seed),
            (None, None) => self.seed.to_string(),
        }
    }
}

#[derive(Default)]
struct Counts {
    generated: usize,
    asked: usize,
    compared: usize,
    differed: usize,
    confirmed: usize,
    unstable: usize,
    refused: usize,
    unread: usize,
    /// Cases our engine was slow on, asked alone, and those left unasked after the cap or a kill.
    slow_asked: usize,
    slow_unasked: usize,
    /// Slow cases sent in small requests after the single asks (see `SLOW_LANE_ALONE_SECONDS`).
    slow_laned: usize,
    /// The longest single ask of a slow case, in seconds.
    slow_alone_max: f64,
    slow_note: Option<String>,
    /// Cases generated and evaluated but not asked: shaped rows past their half of the budget.
    unasked: usize,
    /// Rows held back because Excel is known to hang on them (`excel_hang_risk`).
    held: usize,
    held_examples: Vec<Value>,
    /// Rows Excel answered that could not be read, by reason.
    unread_reasons: BTreeMap<String, (usize, Vec<Value>)>,
    requests: usize,
    excel_seconds: f64,
    ours_seconds: f64,
}

/// Draws distinct cases from the function's regions in proportion to their base weights.
struct Drawer<'a> {
    spec: &'a DomainSpec,
    rng: Rng,
    total_weight: f64,
    seen: HashSet<u64, BuildHasherDefault<DefaultHasher>>,
    next_id: usize,
    exhausted: bool,
}

impl<'a> Drawer<'a> {
    fn new(spec: &'a DomainSpec, seed: u64) -> Self {
        Self {
            spec,
            rng: Rng::from_seed_and_tag(seed, &format!("deep|{}", spec.function)),
            total_weight: spec
                .regions
                .iter()
                .map(|r| r.base_weight.max(0.0))
                .sum::<f64>(),
            seen: HashSet::default(),
            next_id: 0,
            exhausted: false,
        }
    }

    fn draw(&mut self, want: usize) -> Vec<FuzzCase> {
        let mut out = Vec::with_capacity(want);
        let mut duplicates = 0usize;
        while out.len() < want && !self.exhausted {
            let mut pick = self.rng.next_f64() * self.total_weight;
            let mut region = &self.spec.regions[self.spec.regions.len() - 1];
            for r in &self.spec.regions {
                if pick < r.base_weight.max(0.0) {
                    region = r;
                    break;
                }
                pick -= r.base_weight.max(0.0);
            }
            let args = self.spec.generate(region.kind, &mut self.rng);
            let key = canonical_case_key(&self.spec.function, &args);
            let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(&key);
            if !self.seen.insert(hash) {
                duplicates += 1;
                if duplicates >= MAX_DUPLICATE_DRAWS {
                    self.exhausted = true;
                }
                continue;
            }
            duplicates = 0;
            self.next_id += 1;
            out.push(FuzzCase {
                id: format!("deep-{}-{:07}", self.spec.function, self.next_id),
                region: region.name.to_owned(),
                round: 0,
                args,
                prediction: String::new(),
                trace: RouteTrace::default(),
                outcome_class: String::new(),
            });
        }
        out
    }
}

/// The rows of one call of a designed batch, in index order.
struct RecipeRows {
    batch: calc_verdict::generator::Batch,
    call: usize,
    next: u64,
}

impl RecipeRows {
    fn open(file: &std::path::Path, name: &str, function: &str) -> Result<Self, String> {
        let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let batch = calc_verdict::generator::parse(&text)?
            .into_iter()
            .find(|b| b.name == name)
            .ok_or_else(|| format!("{} has no batch {name}", file.display()))?;
        let call = batch
            .calls
            .iter()
            .position(|c| c.function.eq_ignore_ascii_case(function))
            .ok_or_else(|| format!("batch {name} has no call to {function}"))?;
        Ok(Self {
            batch,
            call,
            next: 0,
        })
    }

    fn draw(&mut self, function: &str, want: usize) -> Result<Vec<FuzzCase>, String> {
        let end = self.batch.len().min(self.next.saturating_add(want as u64));
        let mut out = Vec::with_capacity((end - self.next) as usize);
        let region = self.batch.name.clone();
        self.batch.visit(self.next..end, self.call, |i, args| {
            out.push(FuzzCase {
                id: format!("deep-{function}-{region}-{i}"),
                region: region.clone(),
                round: 0,
                args: args.iter().map(recipe_arg_to_json).collect(),
                prediction: String::new(),
                trace: RouteTrace::default(),
                outcome_class: String::new(),
            });
            Ok(())
        })?;
        self.next = end;
        Ok(out)
    }
}

/// A recipe argument in the fuzzer's JSON argument form (`json_arg_to_touchstone`).
pub(super) fn recipe_arg_to_json(arg: &calc_verdict::generator::Argument) -> Value {
    use calc_verdict::generator::Argument;
    match arg {
        Argument::Number(bits) => Value::String(format!("0x{bits:016x}")),
        Argument::Logical(b) => Value::Bool(*b),
        Argument::Text(text) => Value::String(text.to_string_lossy()),
        Argument::Error(code) => {
            let variant = match code.as_str() {
                "#NULL!" => "Null",
                "#DIV/0!" => "Div0",
                "#VALUE!" => "Value",
                "#REF!" => "Ref",
                "#NAME?" => "Name",
                "#NUM!" => "Num",
                "#N/A" => "NA",
                other => other,
            };
            json!({ "error": variant })
        }
        Argument::Blank => Value::Null,
    }
}

enum Source<'a> {
    Domain(Drawer<'a>),
    Recipe(RecipeRows),
    Shapes {
        family: String,
        rng: Rng,
        next_id: usize,
    },
}

impl Source<'_> {
    fn new<'a>(opts: &Options, spec: &'a DomainSpec) -> Result<Source<'a>, String> {
        if let Some((file, name)) = &opts.recipe {
            let mut rows = RecipeRows::open(file, name, &opts.function)?;
            rows.next = (opts.skip as u64).min(rows.batch.len());
            return Ok(Source::Recipe(rows));
        }
        if let Some(family) = &opts.shapes {
            if !super::deep_shapes::family_has(family, &opts.function) {
                return Err(format!(
                    "shapes family {family} has no cases for {}",
                    opts.function
                ));
            }
            let tag = format!("deep-shapes|{family}|{}", opts.function);
            return Ok(Source::Shapes {
                family: family.clone(),
                rng: Rng::from_seed_and_tag(opts.seed, &tag),
                next_id: 0,
            });
        }
        Ok(Source::Domain(Drawer::new(spec, opts.seed)))
    }

    fn draw(&mut self, function: &str, want: usize) -> Result<Vec<FuzzCase>, String> {
        match self {
            Source::Domain(drawer) => Ok(drawer.draw(want)),
            Source::Recipe(rows) => rows.draw(function, want),
            Source::Shapes {
                family,
                rng,
                next_id,
            } => Ok((0..want)
                .map(|_| {
                    *next_id += 1;
                    FuzzCase {
                        id: format!("deep-{function}-{family}-{next_id}"),
                        region: format!("shapes/{family}"),
                        round: 0,
                        args: super::deep_shapes::generate(family, function, rng),
                        prediction: String::new(),
                        trace: RouteTrace::default(),
                        outcome_class: String::new(),
                    }
                })
                .collect()),
        }
    }
}

/// Our engine's limit for one case (dc-4pn60: one slow case costs one case). A case past it is
/// our refusal (`fault:Timeout`); the thread computing it is left behind, and the visit ends
/// after the current request, since that thread keeps a core busy until the process exits.
/// MUNIT, the slowest honest case measured in a debug build, takes about 30 s.
const OURS_CASE_SECONDS: f64 = 60.0;

/// The work list of [`evaluate_ours`], shared with its worker threads.
struct OursWork {
    function: String,
    context: calc_verdict::WitnessInvocation,
    args: Vec<Vec<Value>>,
    state: std::sync::Mutex<OursState>,
    done: std::sync::Condvar,
}

struct OursState {
    next: usize,
    finished: usize,
    results: Vec<Option<(String, f64)>>,
    /// Per worker: the case it is on and when it started it.
    current: Vec<Option<(usize, Instant)>>,
    abandoned: Vec<bool>,
}

fn ours_worker(work: std::sync::Arc<OursWork>, worker: usize) {
    loop {
        let index = {
            let mut state = work
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.abandoned[worker] || state.next >= work.args.len() {
                return;
            }
            let index = state.next;
            state.next += 1;
            state.current[worker] = Some((index, Instant::now()));
            index
        };
        let started = Instant::now();
        let prediction = crate::witness::calculate_with_context(
            &work.function,
            &work.args[index],
            None,
            Some(&work.context),
            true,
        );
        let seconds = started.elapsed().as_secs_f64();
        let mut state = work
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.abandoned[worker] {
            return;
        }
        state.results[index] = Some((prediction, seconds));
        state.current[worker] = None;
        state.finished += 1;
        if state.finished == work.args.len() {
            work.done.notify_all();
        }
    }
}

/// Our answers for a chunk, on `threads` threads, through the witness route the fuzzer judges.
/// Returns the seconds our engine took for each case, and whether a case passed
/// [`OURS_CASE_SECONDS`] (its prediction is then `fault:Timeout`).
fn evaluate_ours(
    function: &str,
    cases: &mut [FuzzCase],
    context: &calc_verdict::WitnessInvocation,
    threads: usize,
) -> (Vec<f64>, bool) {
    use std::sync::{Arc, Condvar, Mutex, PoisonError};
    if cases.is_empty() {
        return (Vec::new(), false);
    }
    let threads = threads.max(1).min(cases.len());
    let work = Arc::new(OursWork {
        function: function.to_owned(),
        context: context.clone(),
        args: cases.iter().map(|case| case.args.clone()).collect(),
        state: Mutex::new(OursState {
            next: 0,
            finished: 0,
            results: vec![None; cases.len()],
            current: vec![None; threads],
            abandoned: vec![false; threads],
        }),
        done: Condvar::new(),
    });
    for worker in 0..threads {
        let work = Arc::clone(&work);
        std::thread::spawn(move || ours_worker(work, worker));
    }
    let mut timed_out = false;
    let mut state = work.state.lock().unwrap_or_else(PoisonError::into_inner);
    while state.finished < cases.len() {
        state = work
            .done
            .wait_timeout(state, std::time::Duration::from_millis(200))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        let mut replacements = Vec::new();
        for worker in 0..state.current.len() {
            let Some((index, started)) = state.current[worker] else {
                continue;
            };
            let seconds = started.elapsed().as_secs_f64();
            if state.abandoned[worker] || seconds < OURS_CASE_SECONDS {
                continue;
            }
            state.abandoned[worker] = true;
            state.current[worker] = None;
            state.results[index] = Some(("fault:Timeout".to_owned(), seconds));
            state.finished += 1;
            timed_out = true;
            replacements.push(state.current.len() + replacements.len());
        }
        for worker in replacements {
            state.current.push(None);
            state.abandoned.push(false);
            let work = Arc::clone(&work);
            std::thread::spawn(move || ours_worker(work, worker));
        }
    }
    let results = std::mem::take(&mut state.results);
    drop(state);
    let mut seconds = Vec::with_capacity(cases.len());
    for (case, result) in cases.iter_mut().zip(results) {
        let (prediction, time) = result.unwrap_or_else(|| ("fault:WitnessWorker".to_owned(), 0.0));
        case.prediction = prediction;
        seconds.push(time);
    }
    (seconds, timed_out)
}

fn excel_builds(envs: &BTreeMap<String, Value>) -> String {
    let builds: BTreeSet<&str> = envs
        .values()
        .filter_map(|env| env.get("file_version").and_then(Value::as_str))
        .collect();
    if builds.is_empty() {
        "unknown".to_owned()
    } else {
        builds.into_iter().collect::<Vec<_>>().join("+")
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// The kind of one case argument, for grouping refusals by cause (`--dry`).
fn arg_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "blank",
        Value::Bool(_) => "bool",
        Value::String(_) if super::rng::parse_hex_bits(value).is_some() => "num",
        Value::String(_) => "text",
        Value::Array(_) => "array",
        Value::Object(map) if map.contains_key("range") => "range",
        Value::Object(map) if map.contains_key("error") => "error",
        Value::Object(map) if map.contains_key("literal") => "literal",
        _ => "other",
    }
}

pub fn run(raw: &[String]) -> ExitCode {
    if let [flag, dir] = raw {
        if flag == "--rejudge" {
            return match rejudge(std::path::Path::new(dir)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("xtask fuzz deep --rejudge: {error}");
                    ExitCode::from(1)
                }
            };
        }
    }
    let opts = match Options::parse(raw) {
        Ok(opts) => opts,
        Err(error) => {
            eprintln!("xtask fuzz deep: {error}");
            return ExitCode::from(2);
        }
    };
    match visit(&opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask fuzz deep {}: {error}", opts.function);
            ExitCode::from(1)
        }
    }
}

fn visit(opts: &Options) -> Result<(), String> {
    if opts.dry {
        return dry(opts);
    }
    let started = Instant::now();
    fs::create_dir_all(&opts.out_dir).map_err(|e| format!("{}: {e}", opts.out_dir.display()))?;
    let mut counts = Counts::default();
    let mut envs: BTreeMap<String, Value> = BTreeMap::new();
    let mut differences: Vec<(FuzzCase, JudgedRow)> = Vec::new();
    let mut refusals: Refusals = BTreeMap::new();
    let (stop, confirmed_rows) = match prepare(opts) {
        Err(reason) => (reason, Vec::new()),
        Ok((_, client, cfg)) if opts.sheet => (
            run_sheets(opts, &client, &cfg, &mut counts, &mut envs),
            Vec::new(),
        ),
        Ok((spec, client, cfg)) => {
            let stop = run_cases(
                opts,
                &spec,
                &client,
                &cfg,
                &mut counts,
                &mut envs,
                &mut differences,
                &mut refusals,
            );
            let confirmed = if differences.is_empty() {
                (stop, Vec::new())
            } else {
                match confirm(opts, &client, &cfg, &differences, &mut counts, &mut envs) {
                    Ok(rows) => (stop, rows),
                    Err(error) => (
                        format!("{stop}; confirm-error:{}", one_line(&error)),
                        Vec::new(),
                    ),
                }
            };
            // A visit stopped by Excel (a deadline kill or an error) asks it nothing more.
            let excel_stopped =
                confirmed.0.starts_with("deadline") || confirmed.0.starts_with("excel-error");
            if !refusals.is_empty() && !excel_stopped {
                ask_refused(opts, &client, &cfg, &mut refusals, &mut counts, &mut envs);
            }
            confirmed
        }
    };
    let refusals = refusal_examples(&refusals);
    write_visit(
        opts,
        &counts,
        &envs,
        &confirmed_rows,
        &differences,
        &refusals,
        &stop,
        started,
    )
}

/// The visit file's refusal groups: per fault, the count and each kept case with our refusal and
/// Excel's answer when it was asked (`excel` null otherwise).
fn refusal_examples(refusals: &Refusals) -> BTreeMap<String, (usize, Vec<Value>)> {
    refusals
        .iter()
        .map(|(fault, (count, cases))| {
            let examples = cases
                .iter()
                .map(|(case, excel)| {
                    json!({"args": case.args, "ours": case.prediction, "excel": excel})
                })
                .collect();
            (fault.clone(), (*count, examples))
        })
        .collect()
}

/// Ask Excel, one call per request, the refused cases a visit kept (at most
/// `REFUSED_ASKS_PER_FAULT` per fault and `REFUSED_ASKS_PER_VISIT` in all). A refusal stays our
/// failure whatever Excel says; its answer goes in the visit file for the lane that fixes it
/// (dc-4pn60: subnormal results, dc-rdyv3).
fn ask_refused(
    opts: &Options,
    client: &Client,
    cfg: &FuzzConfig,
    refusals: &mut Refusals,
    counts: &mut Counts,
    envs: &mut BTreeMap<String, Value>,
) {
    let mut asked: Vec<(String, usize, FuzzCase)> = Vec::new();
    for (fault, (_, cases)) in refusals.iter() {
        for (index, (case, _)) in cases.iter().enumerate().take(REFUSED_ASKS_PER_FAULT) {
            if asked.len() < REFUSED_ASKS_PER_VISIT {
                let mut case = case.clone();
                // Not a `fault:` prediction, so the oracle sends it; never judged as a match.
                case.prediction = "refused-by-ours".to_owned();
                asked.push((fault.clone(), index, case));
            }
        }
    }
    let cases: Vec<FuzzCase> = asked.iter().map(|(_, _, case)| case.clone()).collect();
    let started = Instant::now();
    let reply = ask_single_priority(
        client,
        &opts.function,
        &cases,
        1,
        4,
        Priority::Bulk,
        Some(cfg),
    );
    counts.excel_seconds += started.elapsed().as_secs_f64();
    counts.requests += cases.len();
    let Ok(reply) = reply else {
        return;
    };
    envs.extend(reply.envs);
    for ((fault, index, _), judged) in asked.into_iter().zip(reply.rows) {
        if let (Some(answer), Some((_, cases))) = (judged.excel_encoded, refusals.get_mut(&fault)) {
            cases[index].1 = Some(answer);
        }
    }
}

type Prepared = (DomainSpec, Client, FuzzConfig);

/// `--rejudge <dir>`: every bank row a deep visit kept (Excel's answer confirmed alone), judged
/// again against the current engine with the reading's settings, no Excel. First each row that does
/// not match (function, arguments, Excel's answer, ours), then one line per function: rows, rows that
/// still differ, rows our engine refuses for want of a setting, rows that now match. A refused row
/// says nothing about a fix.
fn rejudge(dir: &std::path::Path) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    let mut per: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for path in &paths {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let set = calc_verdict::WitnessSet::decode(&bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let entry = per.entry(set.function.clone()).or_default();
        for row in &set.witnesses {
            let mut invocation = set
                .readings
                .iter()
                .find(|reading| reading.id == row.reading)
                .and_then(|reading| reading.invocation.clone())
                .unwrap_or_else(super::steer::touchstone_bulk_context);
            // The one Excel that answers a deep visit runs under this culture; older rows hold
            // only its separators.
            if invocation.decimal_separator.is_some() {
                invocation.locale.get_or_insert_with(|| "en-ZA".to_owned());
            }
            let ours = crate::witness::calculate_with_context(
                &set.function,
                &row.args,
                row.result_index,
                Some(&invocation),
                true,
            );
            entry.0 += 1;
            if super::cluster::judge_pair(&row.expected, &ours).0 != calc_verdict::Severity::Exact {
                if ours == "fault:NotImplemented" {
                    entry.2 += 1;
                } else {
                    entry.1 += 1;
                }
                println!("{}\t{}\t{}\t{ours}", set.function, json!(row.args), row.expected);
            }
        }
    }
    println!("function\trows\tstill_differ\trefused\tnow_match");
    for (function, (rows, differ, refused)) in per {
        println!("{function}\t{rows}\t{differ}\t{refused}\t{}", rows - differ - refused);
    }
    Ok(())
}

/// `--dry`: our engine's time per case over the visit's cases, without Excel (dc-4pn60: which
/// inputs are slow). Prints the distribution and the 20 slowest cases as JSON lines.
fn dry(opts: &Options) -> Result<(), String> {
    if opts.sheet {
        // Our side of a sheet visit: one layout, cases of 256 probes, time and verdict forms.
        let mut rng = Rng::from_seed_and_tag(
            opts.seed,
            &format!("deep-sheet|{}|{}", opts.function, opts.skip),
        );
        let lay = super::deep_sheets::layout(&mut rng);
        let locale = calc_host::FormatProfile::for_culture("en-ZA")
            .and_then(|p| p.with_separators(".", " "));
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let started = Instant::now();
        let mut probes = 0usize;
        while probes < opts.cases {
            let (_, ours, formulas) = super::deep_sheets::case(
                &opts.function,
                &lay,
                super::deep_sheets::PROBES_PER_CASE,
                &mut rng,
            );
            let answers = crate::cell_context::evaluate_probes(&ours, locale.clone(), None)?;
            probes += formulas.len();
            for answer in answers {
                let value = answer["value"].as_str().unwrap_or("");
                let kind = value.split(':').next().unwrap_or("").to_owned();
                let kind = if value.starts_with("0x") {
                    "number".to_owned()
                } else {
                    kind
                };
                *kinds.entry(kind).or_default() += 1;
            }
        }
        println!(
            "{} sheet dry: {} probes in {:.1} s, {:?}",
            opts.function,
            probes,
            started.elapsed().as_secs_f64(),
            kinds
        );
        return Ok(());
    }
    let hints = super::hints::load_default_hints()?;
    let spec = DomainSpec::for_function_with_hints(&opts.function, &hints)?;
    // The live workers' settings (Application.International and the user culture), so typed
    // text is read as in a live visit; without a locale our engine refuses it.
    let context = calc_verdict::WitnessInvocation {
        decimal_separator: Some(".".to_owned()),
        thousands_separator: Some(" ".to_owned()),
        locale: Some("en-ZA".to_owned()),
        // A live visit takes Excel's TODAY(); the dry pass takes today's UTC date.
        capture_date: Some(utc_timestamp_now()[..10].to_owned()),
        ..super::steer::touchstone_bulk_context()
    };
    let mut source = Source::new(opts, &spec)?;
    // The same draws a live visit with this `--skip` makes, discarded unevaluated.
    if !matches!(source, Source::Recipe(_)) {
        let mut skipped = 0usize;
        while skipped < opts.skip {
            let drawn = source
                .draw(&opts.function, (opts.skip - skipped).min(MAX_REQUEST))?
                .len();
            if drawn == 0 {
                break;
            }
            skipped += drawn;
        }
    }
    let mut times: Vec<(f64, Vec<Value>, String)> = Vec::new();
    // Each case past OURS_CASE_SECONDS leaves a busy thread behind: stop after a few.
    let mut timeouts = 0usize;
    while times.len() < opts.cases && timeouts < 4 {
        let chunk = if opts.list { MAX_REQUEST } else { 2_000 };
        let mut cases = source.draw(&opts.function, (opts.cases - times.len()).min(chunk))?;
        if cases.is_empty() {
            break;
        }
        if opts.list {
            for (i, case) in cases.iter().enumerate() {
                println!(
                    "{}",
                    json!({"index": opts.skip + times.len() + i, "args": case.args})
                );
            }
            times.extend(cases.into_iter().map(|c| (0.0, c.args, c.prediction)));
            continue;
        }
        let (seconds, timed_out) =
            evaluate_ours(&opts.function, &mut cases, &context, opts.threads);
        timeouts += usize::from(timed_out);
        times.extend(
            seconds
                .into_iter()
                .zip(cases)
                .map(|(t, c)| (t, c.args, c.prediction)),
        );
    }
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    let n = times.len().max(1);
    let at = |q: f64| {
        times
            .get(((n as f64 * q) as usize).min(n - 1))
            .map_or(0.0, |t| t.0 * 1e3)
    };
    let refused = times.iter().filter(|t| t.2.starts_with("fault:")).count();
    println!(
        "{} dry: {} cases, refused {} (timeouts {}), ms max {:.2} p0.1% {:.2} p1% {:.2} p10% {:.3} median {:.4}, over 50 ms {}",
        opts.function,
        times.len(),
        refused,
        times.iter().filter(|t| t.2 == "fault:Timeout").count(),
        at(0.0),
        at(0.001),
        at(0.01),
        at(0.1),
        at(0.5),
        times.iter().filter(|t| t.0 > SLOW_CASE_SECONDS).count()
    );
    for (t, args, ours) in times.iter().take(20) {
        println!(
            "{}",
            // An array answer (MUNIT, SEQUENCE) can run to gigabytes: print its start only.
            json!({"ms": (t * 1e3 * 100.0).round() / 100.0, "args": args, "ours": ours.chars().take(200).collect::<String>()})
        );
    }
    // dc-4pn60 (2): a refusal by our engine is our failure. Group them by fault and argument
    // kinds, so each cause shows once with its count and a few examples.
    let mut refusals: BTreeMap<String, (usize, Vec<Value>)> = BTreeMap::new();
    for (_, args, ours) in times.iter().filter(|t| t.2.starts_with("fault:")) {
        let kinds: Vec<&str> = args.iter().map(arg_kind).collect();
        let entry = refusals
            .entry(format!("{ours} [{}]", kinds.join(",")))
            .or_default();
        entry.0 += 1;
        if entry.1.len() < 3 {
            entry.1.push(Value::Array(args.clone()));
        }
    }
    let mut refusals: Vec<_> = refusals.into_iter().collect();
    refusals.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    for (key, (count, examples)) in refusals {
        println!(
            "{}",
            json!({"refused": key, "count": count, "examples": examples})
        );
    }
    Ok(())
}

/// The separators of a worker that answers at bulk priority. The probe waits 15 s; a busy bulk
/// queue can take longer, so it is asked up to four times.
fn probe(client: &Client) -> Result<Option<calc_verdict::WitnessInvocation>, String> {
    let mut last = String::new();
    for _ in 0..4 {
        match active_touchstone_invocation(client, Priority::Bulk) {
            Ok(Some(mut invocation)) => {
                invocation.capture_date = excel_today(client);
                return Ok(Some(invocation));
            }
            Ok(None) => return Ok(None),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Excel's own calendar date, TODAY() asked once at bulk priority: year-less date text such as
/// "3/4" or "4-22" takes its year from it (dc-4pn60 (2): without it our engine refused VALUE,
/// DATEVALUE, TIMEVALUE, NUMBERVALUE and the IM functions on such text, 20 to 70 cases in 20,000).
/// None when Excel does not answer, and such text stays refused.
fn excel_today(client: &Client) -> Option<String> {
    let mut request = touchstone_client::Request::new("TODAY", vec![Vec::new()]);
    request.priority = Some(Priority::Bulk);
    let reply = client
        .submit(request)
        .and_then(|handle| handle.wait_timeout(std::time::Duration::from_secs(60)))
        .ok()?;
    let touchstone_client::Answer::Number(bits) = reply.rows.first()? else {
        return None;
    };
    serial_date(f64::from_bits(*bits))
}

/// `YYYY-MM-DD` of a 1900-system serial after 1900-02-28 (serial 61 is 1900-03-01).
fn serial_date(serial: f64) -> Option<String> {
    if !(61.0..2_958_466.0).contains(&serial) {
        return None;
    }
    // Days since 1970-01-01, then the proleptic Gregorian civil date.
    let z = serial.floor() as i64 - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// The probe's answer, reused for 15 minutes from `<out>/probe-cache.json`: a visit's own heavy
/// requests (sheet cases) can keep the next visit's probe waiting past its four tries.
fn cached_probe(
    client: &Client,
    out_dir: &std::path::Path,
) -> Result<Option<calc_verdict::WitnessInvocation>, String> {
    let path = out_dir.join("probe-cache.json");
    let fresh = fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age.as_secs() < 900);
    if fresh
        && let Some(cached) = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    {
        if cached.is_null() {
            return Ok(None);
        }
        if let Ok(invocation) = calc_verdict::WitnessInvocation::decode(&cached, "probe-cache") {
            return Ok(Some(invocation));
        }
    }
    let invocation = probe(client)?;
    let value = invocation
        .as_ref()
        .map_or(Value::Null, calc_verdict::WitnessInvocation::to_json);
    let _ = fs::write(&path, value.to_string());
    Ok(invocation)
}

fn prepare(opts: &Options) -> Result<Prepared, String> {
    if let Some(reason) = deep_skip_reason(&opts.function) {
        return Err(format!("skipped:{reason}"));
    }
    let hints = super::hints::load_default_hints().map_err(|e| format!("error:hints {e}"))?;
    let spec = DomainSpec::for_function_with_hints(&opts.function, &hints)
        .map_err(|e| format!("error:spec {e}"))?;
    if let Some(reason) = spec.merged.sweep_static_skip_reason() {
        return Err(format!("skipped:{reason}"));
    }
    if spec.regions.is_empty() {
        return Err("skipped:no-generator".to_owned());
    }
    let client =
        connect_client(opts.endpoint.as_deref()).map_err(|e| format!("error:connect {e}"))?;
    let mut cfg = FuzzConfig::default_for(&opts.function);
    cfg.live_invocation =
        cached_probe(&client, &opts.out_dir).map_err(|e| format!("error:probe {e}"))?;
    Ok((spec, client, cfg))
}

#[allow(clippy::too_many_arguments)]
fn run_cases(
    opts: &Options,
    spec: &DomainSpec,
    client: &Client,
    cfg: &FuzzConfig,
    counts: &mut Counts,
    envs: &mut BTreeMap<String, Value>,
    differences: &mut Vec<(FuzzCase, JudgedRow)>,
    refusals: &mut Refusals,
) -> String {
    let context = super::oracle::invocation_for(cfg);
    let mut source = match Source::new(opts, spec) {
        Ok(source) => source,
        Err(error) => return format!("error:recipe {}", one_line(&error)),
    };
    // Resume a seed where an earlier visit stopped: the same draws, discarded unevaluated.
    if !matches!(source, Source::Recipe(_)) {
        let mut skipped = 0usize;
        while skipped < opts.skip {
            let drawn = match source.draw(&opts.function, (opts.skip - skipped).min(MAX_REQUEST)) {
                Ok(cases) => cases.len(),
                Err(error) => return format!("error:recipe {}", one_line(&error)),
            };
            if drawn == 0 {
                return "generator-exhausted".to_owned();
            }
            skipped += drawn;
        }
    }
    let wall = Instant::now();
    let mut slow_closed = false;
    let budget = (opts.excel_seconds - CONFIRM_RESERVE_SECONDS).max(opts.excel_seconds * 0.5);
    let mut size = RAMP[0].min(opts.max_request);
    let mut scalar_lane = Lane::new(false, opts.max_request);
    let mut shaped_lane = Lane::new(true, opts.max_request);
    loop {
        if counts.generated >= opts.cases {
            return "cases-reached".to_owned();
        }
        if wall.elapsed().as_secs_f64() >= opts.wall_seconds {
            return "wall-seconds".to_owned();
        }
        let want = size
            .saturating_mul(scalar_lane.in_flight())
            .min(opts.cases - counts.generated);
        let ours_started = Instant::now();
        let mut cases = match source.draw(&opts.function, want) {
            Ok(cases) => cases,
            Err(error) => return format!("error:recipe {}", one_line(&error)),
        };
        if cases.is_empty() {
            return "generator-exhausted".to_owned();
        }
        counts.generated += cases.len();
        let (ours, ours_timed_out) =
            evaluate_ours(&opts.function, &mut cases, &context, opts.threads);
        counts.ours_seconds += ours_started.elapsed().as_secs_f64();
        let mut sendable = Vec::with_capacity(cases.len());
        let mut slow = Vec::new();
        for (case, seconds) in cases.into_iter().zip(ours) {
            if excel_hang_risk(&opts.function, &case.args) {
                // Not sent: counted as held (not compared), a few kept as examples.
                counts.held += 1;
                counts.unread += 1;
                if counts.held_examples.len() < 3 {
                    counts.held_examples.push(Value::Array(case.args.clone()));
                }
            } else if seconds > SLOW_CASE_SECONDS && !sheet_work(&case.args) {
                // A shaped row is already asked in a small request; only scalar rows go alone.
                slow.push(case);
            } else if let Some(fault) = super::cluster::dna_fault_kind(&case.prediction) {
                counts.refused += 1;
                let entry = refusals.entry(fault.to_owned()).or_default();
                entry.0 += 1;
                if entry.1.len() < REFUSED_ASKS_PER_FAULT {
                    entry.1.push((case.clone(), None));
                }
            } else {
                sendable.push(case);
            }
        }
        // dc-4pn60: a case our engine is slow on is likely slow in Excel too, and a deadline kill
        // costs its whole request. Ask such cases alone, a few per visit, so one slow case costs
        // one case; after one kill the visit asks no more of them. When the single asks have all
        // answered quickly, the rest go in small requests sized by their measured cost (the
        // shaped lane), so a function slow in ours alone (BESSELJ at large orders: a quarter of
        // its cases over 50 ms in a debug build) is still compared rather than left unread.
        let mut slow_lane: Vec<FuzzCase> = Vec::new();
        for case in slow {
            if let Some(fault) = super::cluster::dna_fault_kind(&case.prediction) {
                counts.refused += 1;
                let entry = refusals.entry(fault.to_owned()).or_default();
                entry.0 += 1;
                if entry.1.len() < REFUSED_ASKS_PER_FAULT {
                    entry.1.push((case.clone(), None));
                }
                continue;
            }
            if !slow_closed
                && counts.slow_asked >= SLOW_CASES_PER_VISIT
                && counts.slow_alone_max < SLOW_LANE_ALONE_SECONDS
            {
                counts.slow_laned += 1;
                slow_lane.push(case);
                continue;
            }
            if slow_closed || counts.slow_asked >= SLOW_CASES_PER_VISIT {
                counts.slow_unasked += 1;
                counts.unread += 1;
                continue;
            }
            counts.slow_asked += 1;
            let asked_started = Instant::now();
            let reply = ask_single_priority(
                client,
                &opts.function,
                std::slice::from_ref(&case),
                1,
                1,
                Priority::Bulk,
                Some(cfg),
            );
            let alone_seconds = asked_started.elapsed().as_secs_f64();
            counts.excel_seconds += alone_seconds;
            counts.slow_alone_max = counts.slow_alone_max.max(alone_seconds);
            counts.requests += 1;
            counts.asked += 1;
            match reply {
                Ok(reply) => {
                    envs.extend(reply.envs);
                    if let Some(judged) = reply.rows.into_iter().next() {
                        tally(case, judged, counts, differences);
                    }
                }
                Err(error) => {
                    counts.unread += 1;
                    slow_closed = true;
                    counts.slow_note.get_or_insert_with(|| one_line(&error));
                }
            }
        }
        // Rows with a range or array argument are answered one call at a time by Excel, so
        // they go in their own requests, sized by their own measured cost and held to half of
        // the visit's Excel seconds; scalar rows set the chunk size.
        let (mut shaped, scalar): (Vec<FuzzCase>, Vec<FuzzCase>) = sendable
            .into_iter()
            .partition(|case| sheet_work(&case.args));
        shaped.extend(slow_lane);
        let scalar_rows = scalar.len();
        let mut chunk_unasked = 0usize;
        for (lane, rows) in [(&mut scalar_lane, scalar), (&mut shaped_lane, shaped)] {
            let mut rows = rows;
            while !rows.is_empty() {
                let lane_budget = if lane.shaped { budget * 0.5 } else { budget };
                let left = (lane_budget - lane.seconds).min(budget - counts.excel_seconds);
                if left <= 0.0 {
                    counts.unasked += rows.len();
                    chunk_unasked += rows.len();
                    break;
                }
                let take = if lane.shaped {
                    lane.size.min(rows.len())
                } else {
                    rows.len()
                };
                let batch: Vec<FuzzCase> = rows.drain(..take).collect();
                let per_request = lane.size.max(1).min(batch.len().max(1));
                let asked_started = Instant::now();
                let reply = ask_single_priority(
                    client,
                    &opts.function,
                    &batch,
                    per_request,
                    lane.in_flight(),
                    Priority::Bulk,
                    Some(cfg),
                );
                let elapsed = asked_started.elapsed().as_secs_f64();
                let requests = batch.len().div_ceil(per_request);
                counts.excel_seconds += lane.observe(per_request, requests, batch.len(), elapsed);
                counts.requests += requests;
                counts.asked += batch.len();
                let reply = match reply {
                    Ok(reply) => reply,
                    Err(error) => {
                        counts.unread += batch.len();
                        counts.unasked += rows.len();
                        let kind = if error.contains("deadline") {
                            "deadline"
                        } else {
                            "excel-error"
                        };
                        let shape = if lane.shaped { " shaped" } else { "" };
                        keep_failed_request(opts, &batch, &error);
                        return format!(
                            "{kind}:{} at {}{shape} calls",
                            one_line(&error),
                            batch.len()
                        );
                    }
                };
                envs.extend(reply.envs);
                for (case, judged) in batch.into_iter().zip(reply.rows) {
                    tally(case, judged, counts, differences);
                }
                lane.grow(opts.max_request);
            }
        }
        if ours_timed_out {
            // The thread left on the case keeps a core busy until this process ends.
            return format!("ours-timeout:{OURS_CASE_SECONDS} s");
        }
        if counts.excel_seconds >= budget {
            return "excel-seconds".to_owned();
        }
        // A function whose rows are mostly shaped stops when the shaped half is spent: drawing
        // on would only generate rows that are never asked (and a resumed seed skips them).
        if chunk_unasked > 0 && chunk_unasked >= scalar_rows {
            return "excel-seconds-shaped".to_owned();
        }
        // The next chunk's size follows the scalar lane, and never asks more than the visit's
        // Excel seconds have left room for.
        let left = budget - counts.excel_seconds;
        size = scalar_lane
            .size
            .min(((left / scalar_lane.per_call.max(1e-9)) as usize).max(1));
        if scalar_lane.step == 0 {
            // No scalar row yet (a function of shaped rows only): chunks follow the shaped lane.
            size = shaped_lane.size.max(RAMP[0]);
        }
    }
}

/// One kind of request (scalar rows, or rows with a range or array) and its cost ramp: 64, 256
/// and 1,024 calls, then by four while the measured time per call predicts the next request
/// stays under `TARGET_REQUEST_SECONDS`; halved while it does not.
struct Lane {
    shaped: bool,
    size: usize,
    step: usize,
    /// Excel's time per call: the slope between the fastest requests of the smallest and the
    /// largest size asked, or the time per call of the only size asked so far.
    per_call: f64,
    /// Excel seconds charged to this lane (`observe`).
    seconds: f64,
    /// The fastest time per request seen at each request size.
    fastest: BTreeMap<usize, f64>,
}

/// What a request costs Excel beyond its rows, on a quiet service (2026-12-11: ABS of one row and
/// MOD of 256 rows each answered in 0.2 to 0.25 s). Under load a request also waits in the bulk
/// queue (10 s and more while other lanes ask); waiting is not Excel's time, so it is neither
/// charged to the visit nor read as a cost per call (the coordinator's finding for the batch
/// tool, inbox 2026-12-11 04:56: the ramp had timed the queue).
const REQUEST_LATENCY_SECONDS: f64 = 0.25;

/// Shaped requests: Excel writes every cell of every call (about 100 ms a call for ranges of 30
/// cells), and the worker kills a batch past about 5 s plus the broker's estimate for the
/// function. A VLOOKUP request of 61 shaped calls was killed; they start at 8 and stay small.
const SHAPED_FIRST: usize = 8;
const SHAPED_MAX: usize = 64;
const SHAPED_TARGET_SECONDS: f64 = 1.5;

impl Lane {
    fn new(shaped: bool, max_request: usize) -> Self {
        Self {
            shaped,
            size: if shaped { SHAPED_FIRST } else { RAMP[0] }.min(max_request),
            step: 0,
            per_call: 0.0,
            seconds: 0.0,
            fastest: BTreeMap::new(),
        }
    }

    /// Record `requests` requests of `per_request` rows (`rows` in all) that took `elapsed`
    /// seconds, refit the cost per call, and return the Excel seconds charged: a latency per
    /// request plus the cost per call times the rows, never more than the time taken.
    fn observe(&mut self, per_request: usize, requests: usize, rows: usize, elapsed: f64) -> f64 {
        let each = elapsed / requests.max(1) as f64;
        let fastest = self
            .fastest
            .entry(per_request.max(1))
            .or_insert(f64::INFINITY);
        *fastest = fastest.min(each);
        let (&small, &t_small) = self.fastest.first_key_value().expect("one size recorded");
        let (&large, &t_large) = self.fastest.last_key_value().expect("one size recorded");
        // Two sizes give a slope that leaves the queue out. One size, or a slope at or below zero
        // (the times are the queue's), gives none: scalar rows are then taken as cheap (growth is
        // by four a step, each step measured again); shaped rows, which the worker kills past its
        // deadline, keep the plain time per call of the largest size, queue included.
        let slope = if large > small {
            (t_large - t_small) / (large - small) as f64
        } else {
            0.0
        };
        self.per_call = if slope > 0.0 {
            slope
        } else if large > small && !self.shaped {
            1e-6
        } else {
            t_large / large as f64
        }
        .max(1e-6);
        let charged =
            (requests as f64 * REQUEST_LATENCY_SECONDS + self.per_call * rows as f64).min(elapsed);
        self.seconds += charged;
        charged
    }

    /// Two requests in flight once the ramp has reached large scalar requests (the plan measured
    /// four), one otherwise: a shaped request or a short one gains nothing from a second.
    fn in_flight(&self) -> usize {
        if !self.shaped && self.step > RAMP.len() && self.size >= 16_384 {
            2
        } else {
            1
        }
    }

    /// The next request size from the fitted cost per call (`observe`).
    fn grow(&mut self, max_request: usize) {
        let per_call = self.per_call;
        self.step += 1;
        // One size measured cannot tell the queue from the cost: the next request is twice the
        // size when this one was within the target time, half of it otherwise (a request that
        // took long may be costly, and twice it could pass the worker's deadline); either gives
        // the slope.
        if self.fastest.len() < 2 {
            let target = if self.shaped {
                SHAPED_TARGET_SECONDS
            } else {
                TARGET_REQUEST_SECONDS
            };
            let took = self.fastest.values().next().copied().unwrap_or(0.0);
            self.size = if took <= target {
                self.size.saturating_mul(2).min(max_request)
            } else {
                self.size / 2
            }
            .max(1);
            return;
        }
        if self.shaped {
            let mut next = self.size.saturating_mul(2).min(SHAPED_MAX).min(max_request);
            while next > 1 && per_call * next as f64 > SHAPED_TARGET_SECONDS {
                next /= 2;
            }
            self.size = next.max(1);
            return;
        }
        let mut next = if self.step < RAMP.len() {
            RAMP[self.step]
        } else {
            self.size.saturating_mul(4)
        };
        next = next.min(max_request);
        while next > RAMP[0] && per_call * next as f64 > TARGET_REQUEST_SECONDS {
            next /= 2;
        }
        self.size = next.max(1);
    }
}

/// Whether a row is slow for Excel: a range or an array expression (answered one call at a
/// time), or a numeric array (written as cells per call). A VLOOKUP request of 30,343 rows with
/// array tables counted as scalar ran past the client's 300 s timeout.
fn sheet_work(args: &[Value]) -> bool {
    args.iter().any(|arg| {
        matches!(
            super::oracle::json_arg_to_touchstone(arg),
            Ok(touchstone_client::Arg::Range { .. }
                | touchstone_client::Arg::ArrayExpr { .. }
                | touchstone_client::Arg::Array { .. })
        )
    })
}

/// The rows of a request Excel did not answer (a deadline kill above all), with ours, so the
/// slow input can be found: `visits/<function>-<seed>-<skip>-failed.json`.
fn keep_failed_request(opts: &Options, batch: &[FuzzCase], error: &str) {
    let dir = opts.out_dir.join("visits");
    let path = dir.join(format!(
        "{}-{}-{}-failed.json",
        opts.function,
        opts.seed_label().replace('/', "_"),
        opts.skip
    ));
    // The first 256 rows only: a large request's slow row cannot be told apart anyway.
    let rows: Vec<Value> = batch
        .iter()
        .take(256)
        .map(|case| json!({"args": case.args, "ours": case.prediction}))
        .collect();
    let doc = json!({"function": opts.function, "error": error, "request_rows": batch.len(), "rows": rows});
    let written = fs::create_dir_all(&dir).and_then(|()| {
        fs::write(
            &path,
            serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n",
        )
    });
    if let Err(e) = written {
        eprintln!(
            "fuzz deep: cannot keep the failed request: {}: {e}",
            path.display()
        );
    }
}

/// One probe's verdict: Excel's answer in the result encoding (spill appended), ours likewise.
enum ProbeVerdict {
    Match,
    Differ { excel: String, ours: String },
    OursRefused(String),
    Unread(String),
}

fn sheet_form(form: &str) -> String {
    if form == "blank" {
        "empty".to_owned()
    } else {
        form.to_owned()
    }
}

fn spill_forms(spill: &Value) -> Option<Vec<Vec<String>>> {
    spill.as_array().map(|rows| {
        rows.iter()
            .map(|row| {
                row.as_array()
                    .into_iter()
                    .flatten()
                    .map(|cell| sheet_form(cell.as_str().unwrap_or("")))
                    .collect()
            })
            .collect()
    })
}

fn excel_spill_forms(spill: &touchstone_client::Answer) -> Result<Vec<Vec<String>>, String> {
    match spill {
        touchstone_client::Answer::Array { rows, cols, cells } if cells.len() == rows * cols => {
            let forms = cells
                .iter()
                .map(|cell| {
                    super::oracle::answer_to_encoded(cell, false)
                        .map_err(|_| "spill cell unread".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(forms
                .chunks((*cols).max(1))
                .map(<[String]>::to_vec)
                .collect())
        }
        touchstone_client::Answer::Unread { reason } => Err(reason.clone()),
        _ => Err("spill is not a matrix".to_owned()),
    }
}

fn probe_verdict(excel: &touchstone_client::ProbeAnswer, ours: &Value) -> ProbeVerdict {
    let ours_value = sheet_form(ours["value"].as_str().unwrap_or("fault:no value"));
    if ours_value.starts_with("fault:") {
        return ProbeVerdict::OursRefused(ours_value);
    }
    let ours_spill = spill_forms(&ours["spill"]);
    let (excel_value, excel_spill) = match excel {
        touchstone_client::ProbeAnswer::Refused(_) => ("entry:refused".to_owned(), None),
        touchstone_client::ProbeAnswer::Value { value, spill } => {
            let value = match super::oracle::answer_to_encoded(value, false) {
                Ok(value) => value,
                Err(RowOutcome::Unread { reason }) => return ProbeVerdict::Unread(reason),
                Err(_) => return ProbeVerdict::Unread("probe answer unread".to_owned()),
            };
            let spill = match spill {
                Some(spill) => match excel_spill_forms(spill) {
                    Ok(forms) if forms.len() > 1 || forms.first().is_some_and(|r| r.len() > 1) => {
                        Some(forms)
                    }
                    Ok(_) => None,
                    Err(reason) => return ProbeVerdict::Unread(reason),
                },
                None => None,
            };
            (value, spill)
        }
    };
    let anchor_same =
        super::cluster::judge_pair(&excel_value, &ours_value).0 == calc_verdict::Severity::Exact;
    if anchor_same && excel_spill == ours_spill {
        return ProbeVerdict::Match;
    }
    let show = |value: &str, spill: &Option<Vec<Vec<String>>>| match spill {
        Some(rows) => format!("{value} spill {}", json!(rows)),
        None => value.to_owned(),
    };
    ProbeVerdict::Differ {
        excel: show(&excel_value, &excel_spill),
        ours: show(&ours_value, &ours_spill),
    }
}

/// A sheet-case visit (dc-hxemv): one layout, cases of `PROBES_PER_CASE` probes of the visit's
/// function, Excel asked a few cases a request (cases of one layout together, so the worker
/// builds it once), every differing probe asked again alone in its own case before it counts.
fn run_sheets(
    opts: &Options,
    client: &Client,
    cfg: &FuzzConfig,
    counts: &mut Counts,
    envs: &mut BTreeMap<String, Value>,
) -> String {
    use super::deep_sheets as sheets;
    if !sheets::FUNCTIONS.contains(&opts.function.as_str()) {
        return format!(
            "error:recipe sheet cases have no probes for {}",
            opts.function
        );
    }
    let context = super::oracle::invocation_for(cfg);
    let locale =
        calc_host::FormatProfile::for_culture(context.locale.as_deref().unwrap_or("en-US"))
            .and_then(|profile| {
                profile.with_separators(
                    context.decimal_separator.as_deref().unwrap_or("."),
                    context.thousands_separator.as_deref().unwrap_or(","),
                )
            });
    let mut rng = Rng::from_seed_and_tag(
        opts.seed,
        &format!("deep-sheet|{}|{}", opts.function, opts.skip),
    );
    let lay = sheets::layout(&mut rng);
    let budget = (opts.excel_seconds - CONFIRM_RESERVE_SECONDS).max(opts.excel_seconds * 0.5);
    let wall = Instant::now();
    // Cases per request: two to start (a few seconds of Excel), at most 12.
    let mut per_request = 2usize;
    let mut differing: Vec<(String, String, String)> = Vec::new();
    let mut stop = String::new();
    while stop.is_empty() {
        if counts.generated >= opts.cases {
            stop = "cases-reached".to_owned();
            break;
        }
        if wall.elapsed().as_secs_f64() >= opts.wall_seconds {
            stop = "wall-seconds".to_owned();
            break;
        }
        let ours_started = Instant::now();
        let built: Vec<(Value, Value, Vec<String>)> = (0..per_request)
            .map(|_| sheets::case(&opts.function, &lay, sheets::PROBES_PER_CASE, &mut rng))
            .collect();
        // Each case is its own workbook: evaluated on up to `threads` threads at once.
        let results: Vec<Result<Vec<Value>, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = built
                .chunks(built.len().div_ceil(opts.threads.max(1)).max(1))
                .map(|chunk| {
                    let locale = locale.clone();
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|(_, ours_case, _)| {
                                crate::cell_context::evaluate_probes(
                                    ours_case,
                                    locale.clone(),
                                    None,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| vec![Err("our evaluation panicked".to_owned())])
                })
                .collect()
        });
        let mut excel_cases = Vec::new();
        let mut ours_answers = Vec::new();
        let mut formulas_all = Vec::new();
        for ((excel_case, _, formulas), result) in built.into_iter().zip(results) {
            counts.generated += formulas.len();
            match result {
                Ok(answers) => {
                    excel_cases.push(excel_case);
                    ours_answers.push(answers);
                    formulas_all.push(formulas);
                }
                Err(error) => {
                    // Our host refused the layout: every probe is ours to answer.
                    counts.refused += formulas.len();
                    counts
                        .slow_note
                        .get_or_insert(format!("layout refused by ours: {}", one_line(&error)));
                }
            }
        }
        counts.ours_seconds += ours_started.elapsed().as_secs_f64();
        if excel_cases.is_empty() {
            continue;
        }
        let probes: usize = formulas_all.iter().map(Vec::len).sum();
        let mut request = touchstone_client::Request::new(
            "_CASE",
            excel_cases
                .iter()
                .map(|case| vec![touchstone_client::Arg::SheetCase(case.clone())])
                .collect(),
        );
        request.priority = Some(Priority::Bulk);
        let asked_started = Instant::now();
        let reply = client
            .submit(request)
            .and_then(|handle| handle.wait_timeout(std::time::Duration::from_secs(300)));
        let seconds = asked_started.elapsed().as_secs_f64();
        counts.excel_seconds += seconds;
        counts.requests += 1;
        counts.asked += probes;
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => {
                counts.unread += probes;
                let error = error.to_string();
                let kind = if error.contains("deadline") {
                    "deadline"
                } else {
                    "excel-error"
                };
                stop = format!("{kind}:{} at {} cases", one_line(&error), excel_cases.len());
                break;
            }
        };
        for (env_id, env) in reply.envs {
            envs.entry(env_id).or_insert(env);
        }
        for (case_index, answer) in reply.rows.iter().enumerate() {
            let formulas = &formulas_all[case_index];
            let ours = &ours_answers[case_index];
            let touchstone_client::Answer::Case(probes) = answer else {
                counts.unread += formulas.len();
                let reason = match answer {
                    touchstone_client::Answer::Unread { reason } => reason.clone(),
                    other => format!("{other:?}").chars().take(120).collect(),
                };
                counts
                    .unread_reasons
                    .entry(one_line(&reason))
                    .or_default()
                    .0 += formulas.len();
                continue;
            };
            for (i, formula) in formulas.iter().enumerate() {
                let Some(excel) = probes.get(i) else {
                    counts.unread += 1;
                    continue;
                };
                match probe_verdict(excel, &ours[i]) {
                    ProbeVerdict::Match => counts.compared += 1,
                    ProbeVerdict::Differ { excel, ours } => {
                        counts.compared += 1;
                        counts.differed += 1;
                        differing.push((formula.clone(), excel, ours));
                    }
                    ProbeVerdict::OursRefused(fault) => {
                        counts.refused += 1;
                        let _ = fault;
                    }
                    ProbeVerdict::Unread(reason) => {
                        counts.unread += 1;
                        counts
                            .unread_reasons
                            .entry(one_line(&reason))
                            .or_default()
                            .0 += 1;
                    }
                }
            }
        }
        // Cases per request: double while the measured time predicts the next stays short.
        let per_case = seconds / excel_cases.len().max(1) as f64;
        if per_case * (per_request * 2) as f64 <= TARGET_REQUEST_SECONDS && per_request < 12 {
            per_request = (per_request * 2).min(12);
        } else if per_case * per_request as f64 > TARGET_REQUEST_SECONDS && per_request > 1 {
            per_request /= 2;
        }
        if counts.excel_seconds >= budget {
            stop = "excel-seconds".to_owned();
        }
    }
    // Every differing probe asked again alone, in its own case over the same layout: at most four
    // a function and 64 a visit, counted when the single answer equals the bulk one.
    let mut confirmed = Vec::new();
    let mut seen = BTreeMap::<String, usize>::new();
    let chosen: Vec<&(String, String, String)> = differing
        .iter()
        .filter(|(_, excel, ours)| {
            let kind = format!(
                "{}|{}",
                excel.split(':').next().unwrap_or(""),
                ours.split(':').next().unwrap_or("")
            );
            let n = seen.entry(kind).or_default();
            *n += 1;
            *n <= CONFIRM_PER_CLUSTER
        })
        .take(64)
        .collect();
    for (formula, bulk_excel, bulk_ours) in chosen {
        let (excel_case, ours_case) = sheets::single(&lay, formula);
        let mut request = touchstone_client::Request::new(
            "_CASE",
            vec![vec![touchstone_client::Arg::SheetCase(excel_case)]],
        );
        request.priority = Some(Priority::Bulk);
        let started = Instant::now();
        let reply = client
            .submit(request)
            .and_then(|handle| handle.wait_timeout(std::time::Duration::from_secs(120)));
        counts.excel_seconds += started.elapsed().as_secs_f64();
        counts.requests += 1;
        let Ok(reply) = reply else { continue };
        let Some(touchstone_client::Answer::Case(probes)) = reply.rows.first() else {
            continue;
        };
        let ours = crate::cell_context::evaluate_probes(&ours_case, locale.clone(), None);
        let (Some(excel), Ok(ours)) = (probes.first(), ours) else {
            continue;
        };
        match probe_verdict(excel, &ours[0]) {
            ProbeVerdict::Differ { excel, ours } if &excel == bulk_excel => {
                counts.confirmed += 1;
                confirmed.push(json!({"formula": formula, "excel": excel, "ours": ours, "bulk_ours": bulk_ours}));
            }
            ProbeVerdict::Match | ProbeVerdict::Differ { .. } => counts.unstable += 1,
            _ => {}
        }
    }
    if !differing.is_empty() {
        let dir = opts.out_dir.join("sheet-diffs");
        let label = format!("{}-{}-{}", opts.function, opts.seed, opts.skip);
        let doc = json!({
            "function": opts.function, "seed": opts.seed, "skip": opts.skip, "rev": opts.rev,
            "time": utc_timestamp_now(), "confirmed": confirmed,
            "differing": differing.iter().take(200).map(|(f, e, o)| json!({"formula": f, "excel": e, "ours": o})).collect::<Vec<_>>(),
            "differing_total": differing.len(),
            "layout": lay.touchstone_sheets(),
        });
        let written = fs::create_dir_all(&dir).and_then(|()| {
            fs::write(
                dir.join(format!("{label}.json")),
                serde_json::to_string(&doc).unwrap_or_default() + "\n",
            )
        });
        if let Err(error) = written {
            eprintln!("fuzz deep --sheet: cannot keep the differences: {error}");
        }
    }
    stop
}

fn tally(
    case: FuzzCase,
    judged: JudgedRow,
    counts: &mut Counts,
    differences: &mut Vec<(FuzzCase, JudgedRow)>,
) {
    match &judged.outcome {
        RowOutcome::Matched => counts.compared += 1,
        RowOutcome::Discrepancy { .. } => {
            counts.compared += 1;
            counts.differed += 1;
            differences.push((case, judged));
        }
        RowOutcome::HarnessFault { .. } => counts.refused += 1,
        RowOutcome::Unread { reason } => {
            counts.unread += 1;
            let entry = counts.unread_reasons.entry(one_line(reason)).or_default();
            entry.0 += 1;
            if entry.1.len() < 2 {
                entry.1.push(Value::Array(case.args.clone()));
            }
        }
        RowOutcome::Crashed { detail } => {
            counts.unread += 1;
            counts
                .unread_reasons
                .entry(format!("crashed: {}", one_line(detail)))
                .or_default()
                .0 += 1;
        }
    }
}

/// Ask each difference again alone (one call per request), at most `CONFIRM_PER_CLUSTER` per cause
/// and `max_confirm` per visit. A difference is confirmed when the single answer equals the bulk
/// answer and still differs from ours; a single answer unlike the bulk one is counted unstable.
fn confirm(
    opts: &Options,
    client: &Client,
    cfg: &FuzzConfig,
    differences: &[(FuzzCase, JudgedRow)],
    counts: &mut Counts,
    envs: &mut BTreeMap<String, Value>,
) -> Result<Vec<DiscrepancyRow>, String> {
    let mut per_cluster: BTreeMap<String, usize> = BTreeMap::new();
    let mut chosen: Vec<(FuzzCase, String, String)> = Vec::new();
    for (case, judged) in differences {
        let RowOutcome::Discrepancy {
            expected,
            severity,
            ulp,
        } = &judged.outcome
        else {
            continue;
        };
        let key = cluster_key_for(&opts.function, case, expected, *severity, *ulp);
        let seen = per_cluster.entry(key.clone()).or_default();
        if *seen >= CONFIRM_PER_CLUSTER || chosen.len() >= opts.max_confirm {
            continue;
        }
        *seen += 1;
        chosen.push((case.clone(), expected.clone(), key));
    }
    let cases: Vec<FuzzCase> = chosen.iter().map(|(case, _, _)| case.clone()).collect();
    let started = Instant::now();
    let reply = ask_single_priority(
        client,
        &opts.function,
        &cases,
        1,
        4,
        Priority::Bulk,
        Some(cfg),
    );
    counts.excel_seconds += started.elapsed().as_secs_f64();
    counts.requests += cases.len();
    let reply = reply?;
    envs.extend(reply.envs);
    let mut rows = Vec::new();
    for ((case, bulk_expected, key), judged) in chosen.into_iter().zip(reply.rows) {
        match judged.outcome {
            RowOutcome::Discrepancy {
                expected,
                severity,
                ulp,
            } if expected == bulk_expected => {
                counts.confirmed += 1;
                rows.push(DiscrepancyRow {
                    case,
                    expected,
                    severity,
                    ulp,
                    env_id: judged.env_id,
                    cluster_key: key,
                });
            }
            RowOutcome::Matched | RowOutcome::Discrepancy { .. } => counts.unstable += 1,
            _ => {}
        }
    }
    Ok(rows)
}

#[allow(clippy::too_many_arguments)]
fn write_visit(
    opts: &Options,
    counts: &Counts,
    envs: &BTreeMap<String, Value>,
    confirmed: &[DiscrepancyRow],
    differences: &[(FuzzCase, JudgedRow)],
    refusals: &BTreeMap<String, (usize, Vec<Value>)>,
    stop: &str,
    started: Instant,
) -> Result<(), String> {
    let now = utc_timestamp_now();
    let builds = excel_builds(envs);
    if !confirmed.is_empty() {
        let dir = opts.out_dir.join("bank-rows");
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(format!(
            "{}-{}-{}.json",
            opts.function,
            opts.seed_label().replace('/', "_"),
            opts.skip
        ));
        let cfg = FuzzConfig::default_for(&opts.function);
        let rows: Vec<&DiscrepancyRow> = confirmed.iter().collect();
        let text = encode_witness_set_json_from(
            &opts.function,
            "fzb1",
            &format!("deep seed {} rev {}", opts.seed_label(), opts.rev),
            "Touchstone deep-visit differences, each asked again alone",
            &now,
            envs,
            &super::oracle::invocation_for(&cfg),
            &rows,
            1,
        )?;
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    // One summary per visit with at least one difference or refusal: the causes, their counts and
    // one example each, for the person who files beads.
    if !differences.is_empty() || !refusals.is_empty() || counts.held > 0 || counts.unread > 0 {
        let dir = opts.out_dir.join("visits");
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut clusters: BTreeMap<String, (usize, usize, Value)> = BTreeMap::new();
        for (case, judged) in differences {
            if let RowOutcome::Discrepancy {
                expected,
                severity,
                ulp,
            } = &judged.outcome
            {
                let key = cluster_key_for(&opts.function, case, expected, *severity, *ulp);
                let entry = clusters.entry(key).or_insert_with(|| {
                    (
                        0,
                        0,
                        json!({"args": case.args, "ours": case.prediction, "excel": expected}),
                    )
                });
                entry.0 += 1;
            }
        }
        for row in confirmed {
            if let Some(entry) = clusters.get_mut(&row.cluster_key) {
                entry.1 += 1;
            }
        }
        let summary = json!({
            "function": opts.function,
            "seed": opts.seed_label(),
            "rev": opts.rev,
            "excel": builds,
            "time": now,
            "stop": stop,
            "clusters": clusters.iter().map(|(key, (n, confirmed, example))| json!({
                "key": key, "differed": n, "confirmed": confirmed, "example": example,
            })).collect::<Vec<_>>(),
            "refusals": refusals.iter().map(|(fault, (n, examples))| json!({
                "fault": fault, "count": n, "examples": examples,
            })).collect::<Vec<_>>(),
            "held": {"count": counts.held, "examples": counts.held_examples},
            "unread": counts.unread_reasons,
        });
        let path = dir.join(format!(
            "{}-{}-{}.json",
            opts.function,
            opts.seed_label().replace('/', "_"),
            opts.skip
        ));
        let text = serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?;
        fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let mut stop = stop.to_owned();
    if counts.slow_asked + counts.slow_unasked + counts.slow_laned > 0 {
        stop.push_str(&format!(
            "; slow alone {} asked {} laned {} not{}",
            counts.slow_asked,
            counts.slow_laned,
            counts.slow_unasked,
            counts
                .slow_note
                .as_deref()
                .map(|n| format!(" ({n})"))
                .unwrap_or_default()
        ));
    }
    if counts.unasked > 0 {
        stop.push_str(&format!("; {} shaped rows unasked", counts.unasked));
    }
    if counts.held > 0 {
        stop.push_str(&format!("; {} held (Excel hang region)", counts.held));
    }
    let progress = opts.out_dir.join("progress.tsv");
    let fresh = fs::metadata(&progress).map_or(true, |meta| meta.len() == 0);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&progress)
        .map_err(|e| format!("{}: {e}", progress.display()))?;
    let mut line = String::new();
    if fresh {
        line.push_str(concat!(
            "function\ttime\tseed\tasked\tcompared\tdiffered\tconfirmed\trefused_by_us\t",
            "excel_seconds\tunstable\tunread\tgenerated\trequests\tours_seconds\twall_seconds\t",
            "stop\trev\texcel\tskip\n"
        ));
    }
    line.push_str(&format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{}\t{}\t{}\t{}\t{:.1}\t{:.1}\t{}\t{}\t{}\t{}\n",
        opts.function,
        now,
        opts.seed_label(),
        counts.asked,
        counts.compared,
        counts.differed,
        counts.confirmed,
        counts.refused,
        counts.excel_seconds,
        counts.unstable,
        counts.unread,
        counts.generated,
        counts.requests,
        counts.ours_seconds,
        started.elapsed().as_secs_f64(),
        one_line(&stop),
        opts.rev,
        builds,
        opts.skip,
    ));
    file.write_all(line.as_bytes())
        .map_err(|e| format!("{}: {e}", progress.display()))?;
    print!("{line}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_parse_defaults_and_flags() {
        let raw: Vec<String> = ["--func", "binom.dist", "--seed", "7", "--cases", "1000"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let opts = Options::parse(&raw).expect("parse");
        assert_eq!(opts.function, "BINOM.DIST");
        assert_eq!(opts.seed, 7);
        assert_eq!(opts.cases, 1000);
        assert_eq!(opts.max_request, MAX_REQUEST);
        assert!(Options::parse(&[]).is_err());
    }

    #[test]
    fn ours_answers_every_case_in_order_on_more_threads_than_cases() {
        let spec = DomainSpec::for_function("ABS").expect("spec");
        let mut cases = Drawer::new(&spec, 3).draw(5);
        let context = super::super::steer::touchstone_bulk_context();
        let (seconds, timed_out) = evaluate_ours("ABS", &mut cases, &context, 8);
        assert!(!timed_out);
        assert_eq!(seconds.len(), cases.len());
        for case in &cases {
            let alone = crate::witness::calculate_with_context(
                "ABS",
                &case.args,
                None,
                Some(&context),
                true,
            );
            assert_eq!(case.prediction, alone);
        }
        assert_eq!(evaluate_ours("ABS", &mut [], &context, 4).0.len(), 0);
    }

    #[test]
    fn excel_serials_read_as_calendar_dates() {
        assert_eq!(serial_date(61.0).as_deref(), Some("1900-03-01"));
        assert_eq!(serial_date(25_569.0).as_deref(), Some("1970-01-01"));
        assert_eq!(serial_date(46_367.0).as_deref(), Some("2026-12-11"));
        assert_eq!(serial_date(46_387.75).as_deref(), Some("2026-12-31"));
        assert_eq!(serial_date(46_388.0).as_deref(), Some("2027-01-01"));
        assert_eq!(serial_date(60.0), None);
    }

    #[test]
    fn drawer_is_deterministic_and_distinct() {
        let spec = DomainSpec::for_function("BINOM.DIST").expect("spec");
        let a = Drawer::new(&spec, 11).draw(500);
        let b = Drawer::new(&spec, 11).draw(500);
        assert_eq!(a.len(), 500);
        let keys: Vec<String> = a
            .iter()
            .map(|c| canonical_case_key("BINOM.DIST", &c.args))
            .collect();
        let again: Vec<String> = b
            .iter()
            .map(|c| canonical_case_key("BINOM.DIST", &c.args))
            .collect();
        assert_eq!(keys, again);
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
    }

    /// A request that waited in the queue is charged Excel's cost, not its wait, and the queue
    /// does not hold the ramp at its first size (2026-12-11: 64-row requests waiting 10 s each).
    #[test]
    fn lane_charges_the_cost_model_and_grows_past_queue_waits() {
        let mut lane = Lane::new(false, MAX_REQUEST);
        // 64 rows after a 10 s wait: one size only, charged what it took; it took longer than
        // the target, so the next request is half of it.
        assert_eq!(lane.observe(64, 1, 64, 10.3), 10.3);
        lane.grow(MAX_REQUEST);
        assert_eq!(lane.size, 32);
        // 32 rows after the same wait: the slope (10 ms a call) leaves the wait out.
        let charged = lane.observe(32, 1, 32, 10.0);
        assert!(charged < 0.9, "{charged}");
        lane.grow(MAX_REQUEST);
        assert_eq!(lane.size, 256);
        // A quick first request is followed by twice its size.
        let mut quick = Lane::new(false, MAX_REQUEST);
        quick.observe(64, 1, 64, 0.3);
        quick.grow(MAX_REQUEST);
        assert_eq!(quick.size, 128);
        // A slower small request than large one gives no slope: queue only, scalar rows cheap.
        let mut noisy = Lane::new(false, MAX_REQUEST);
        noisy.observe(64, 1, 64, 10.0);
        noisy.observe(256, 1, 256, 2.0);
        assert_eq!(noisy.per_call, 1e-6);
        // Shaped requests stay small when their calls are slow, and shrink after a long first one.
        let mut shaped = Lane::new(true, MAX_REQUEST);
        shaped.observe(8, 1, 8, 1.0);
        shaped.observe(16, 1, 16, 3.0);
        shaped.grow(MAX_REQUEST);
        assert!(shaped.size <= 8, "{}", shaped.size);
        let mut waited = Lane::new(true, MAX_REQUEST);
        waited.observe(8, 1, 8, 85.0);
        waited.grow(MAX_REQUEST);
        assert_eq!(waited.size, 4);
    }

    /// A refusal group in the visit file keeps each case with our refusal and Excel's answer,
    /// null for a case Excel was not asked.
    #[test]
    fn refusal_examples_carry_excel_answers_where_asked() {
        let case = |x: &str| FuzzCase {
            id: x.to_owned(),
            region: "r".to_owned(),
            round: 0,
            args: vec![json!(x)],
            prediction: "fault:NotImplemented".to_owned(),
            trace: RouteTrace::default(),
            outcome_class: String::new(),
        };
        let mut refusals: Refusals = BTreeMap::new();
        refusals.insert(
            "fault:NotImplemented".to_owned(),
            (
                5,
                vec![
                    (case("a"), Some("0x0000000000000000".to_owned())),
                    (case("b"), None),
                ],
            ),
        );
        let groups = refusal_examples(&refusals);
        let (count, examples) = &groups["fault:NotImplemented"];
        assert_eq!(*count, 5);
        assert_eq!(examples[0]["excel"], json!("0x0000000000000000"));
        assert_eq!(examples[0]["ours"], json!("fault:NotImplemented"));
        assert_eq!(examples[1]["args"], json!(["b"]));
        assert!(examples[1]["excel"].is_null());
    }

    #[test]
    fn excel_hang_rows_are_held_for_prone_functions_only() {
        let huge = vec![
            json!("0x3ff0000000000000"),
            json!(format!("0x{:016x}", 1e300f64.to_bits())),
        ];
        let modest = vec![
            json!("0x3ff0000000000000"),
            json!(format!("0x{:016x}", 1e200f64.to_bits())),
        ];
        assert!(excel_hang_risk("BETADIST", &huge));
        assert!(!excel_hang_risk("BETADIST", &modest));
        assert!(!excel_hang_risk("SUM", &huge));
        assert!(excel_hang_risk(
            "IRR",
            &[json!({"range": [[huge[1].clone()]]})]
        ));
        let n = |x: f64| json!(format!("0x{:016x}", x.to_bits()));
        assert!(excel_hang_risk("PERMUT", &[n(1.44e9), n(1.03e9)]));
        let t = Value::Bool(true);
        assert!(excel_hang_risk("GAMMA.DIST", &[n(1.25e-49), n(1e175), n(0.00207), t.clone()]));
        assert!(!excel_hang_risk("GAMMA.DIST", &[n(1.25e-49), n(1e120), n(0.00207), t.clone()]));
        assert!(!excel_hang_risk("GAMMA.DIST", &[n(1.25e-49), n(1e175), n(0.00207), Value::Bool(false)]));
        assert!(!excel_hang_risk("GAMMA.DIST", &[n(5.0), n(1e175), n(1.0), t]));
        assert!(!excel_hang_risk("PERMUT", &[n(1e5), n(1e4)]));
        assert!(!excel_hang_risk("PERMUT", &[n(1e9), n(3.0)]));
        let vdb = [n(30.0), n(1e5), n(10.0), n(1.0), n(1.16e23)];
        assert!(excel_hang_risk("VDB", &vdb));
        assert!(!excel_hang_risk(
            "VDB",
            &[n(30.0), n(1e5), n(10.0), n(1.0), n(5.0)]
        ));
        assert!(excel_hang_risk("POISSON.DIST", &[n(230.0000000000001), n(-9007199254740992.0), n(356.0)]));
        assert!(excel_hang_risk("POISSON", &[n(1.9e302), n(-3.2e-9), json!(true)]));
        assert!(!excel_hang_risk("POISSON.DIST", &[n(0.1), n(-0.125), json!(true)]));
        assert!(!excel_hang_risk("POISSON.DIST", &[n(1.9e302), n(-3.2e-9), json!(false)]));
        assert!(!excel_hang_risk("POISSON.DIST", &[n(-1.5), n(-120.0), n(100.0)]));
        assert!(!excel_hang_risk("POISSON.DIST", &[n(1e15), n(1e15), json!(true)]));
        assert!(excel_hang_risk("MUNIT", &[n(65.0)]));
        assert!(!excel_hang_risk("MUNIT", &[n(64.0)]));
        let amor = [n(1e3), n(4e4), n(4.1e4), n(0.0), n(5.18e10), n(0.1)];
        assert!(excel_hang_risk("AMORDEGRC", &amor));
        assert!(!excel_hang_risk("AMORLINC", &amor));
    }

    #[test]
    fn add_in_functions_are_skipped() {
        assert_eq!(deep_skip_reason("_EUROTOOL.EUROCONVERT"), Some("add-in-not-loaded"));
    }

    #[test]
    fn volatile_and_sheet_functions_are_skipped() {
        assert_eq!(deep_skip_reason("RAND"), Some("volatile"));
        assert_eq!(deep_skip_reason("OFFSET"), Some("needs-sheet"));
        assert_eq!(deep_skip_reason("BINOM.DIST"), None);
    }
}
