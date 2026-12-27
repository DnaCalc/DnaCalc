//! `cargo xtask compare --fixture <xlsx> --capture <capture.json> --out <dir> [--exact-target
//! <excel build>,<channel>,<compatibility>,<numeric environment>]`: one workbook's DNA Calc
//! calculation compared with its Excel capture, cell by cell, with every difference classified
//! (bead `dc-kt3l`).
//!
//! 1. It refuses (exit 1, nothing written) unless the capture record's `source` is `sha256:` and
//!    the SHA-256 of the fixture's bytes, and refuses a capture record `calc_verdict::judge`
//!    refuses on its own (an inventory failure, say) before opening the workbook.
//! 2. It opens the fixture's bytes with `calc_host::HostState::open` under calc-doc's default open
//!    policy. When the host refuses the package (`OpenFailure`), every inventory cell is missing,
//!    with the typed error as the reason, and the triage classes every cell `doc` under the
//!    error's variant.
//! 3. It recalculates with `calc_host::step` and an unlimited budget, showing a read observer every
//!    evaluation CalcFml's evaluator reports (its cell, revision, tick and what it returned), each
//!    catalogue call it ran and each run of cells it read. When the recalculation fails or is
//!    refused, the observer's evaluations are dropped, so nothing it saw proves a calculation, and
//!    the triage classes every cell `engine` under the failure's variant.
//! 4. It projects exactly the inventory's cells with `calc_host::project` and maps each projected
//!    value onto calc-verdict's provenance: calculated (tick, revision, and the context
//!    fingerprint below), file-cached (with the package's hash and the part), stale (with its
//!    cause and the last value or cache), not modelled (the typed refusal with what it concerns
//!    as the feature, such as `Evaluation:MissingInput (reads Calc!B1)`, and the refusal's text
//!    as the diagnostic), and an empty or literal cell, or a sheet the loaded workbook does not
//!    hold, as missing.
//! 5. It judges the inventory in-process with `calc_verdict::judge` against the version 2
//!    evaluation record built from the observer's evaluations (`InstrumentRecord`; this command is
//!    its only product writer), and writes `report.json` (the CellVerdict report) and
//!    `evaluations.json` (the evaluation record) to `--out`.
//! 6. It triages every inventory cell (`compare_triage.rs`) and writes `triage.json`, then prints a
//!    summary: the inventory and what was calculated, matched and mismatched, the classes, the
//!    mismatched cells by class, the not-modelled cells by the key of their root with the cells
//!    each root blocks, and the wall time of open, step, project and judge.
//!    With `--call-sites` (dc-dnbcq.1) each formula is also traced node by node, a mismatched cell
//!    whose expression is one direct catalogue call gets a proved `call_site` in `triage.json`
//!    (operands, result and the Excel value; `compare_site.rs`), and `call-sites.jsonl` holds the
//!    numeric and text pairs as witness trace rows for `cargo xtask witness reference`.
//!
//! The run's context fingerprint is the one `calc_verdict::CalculationContext::without_iteration`
//! gives for the date system and precision `HostState::recalc_context` reports the host applies,
//! never the capture's, with the iteration settings it applies (count and maximum change) when it
//! iterates (L3, dc-m3u). A version 1 capture names no context, so when the package
//! declares a date system the host does not apply (`HostState::declared_date1904`), the triage
//! classes every calculated cell `context` under the setting that differs. Under
//! `--exact-target` the host recalculates under that Exact numeric mode and the verdict certifies
//! against that target, so a strict-bit comparison is never of a value calculated under Fast; with
//! no Exact arithmetic in calc-func yet, such a run refuses every arithmetic site
//! (`ExactUnavailable`).
//!
//! Only the evaluations whose value differs from the capture's observation (by
//! `calc_verdict::compare`, the comparison `judge` uses) keep their calls and reads, so the memory
//! the observer holds grows with the differing cells, not with the workbook's reads; a read keeps
//! at most `compare_triage::READ_ENTRIES` runs per evaluation and counts the cells of the rest.
//! Paths are relative to the current directory.
//!
//! Exit codes: 0 when the three files were written, whatever they say; 1 when an input cannot be
//! read or is refused (the fixture's hash, the capture's consistency) or a file cannot be written;
//! 2 on a usage error; 3 when the capture's formula inventory is empty; 4 when the capture path
//! holds the absent-capture marker (the capture has not been taken).

use crate::compare_triage::{
    self, Call, Class, Dna, Read, Retained, RunEntry, WorkbookFailure, address_of, refusal_of,
    variant,
};
use crate::verdict::parse_target;
use calc_engine::ObservedEvaluation;
use calc_fml::ExecutedCall;
use calc_host::value::{
    ArrayShape, CalcArray, CalcValue, CellKey, GridArea, NumericMode, NumericTargetId, SheetId,
};
use calc_host::{
    CalcMode, CellRun, HostOptions, HostProgress, HostState, LoadError, MemorySource, OpenFailure,
    OpenPolicy, PackageRead, ProjectedValue, ProjectionRequest, ReadObserver, RecalcContext,
    RecalcFailed, WorkBudget, project, step,
};
use calc_verdict::{
    CalculationContext, CaptureRecord, CellAddress, CellResult, Evaluation, EvaluationRecord,
    FormulaKind, InstrumentRecord, InstrumentedEvaluation, JudgeError, MissingCapture, Observation,
    Provenance, ResultSet, RunIdentity, VerdictPolicy, judge, sha256_hex,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const USAGE: &str = "usage: cargo xtask compare --fixture <xlsx> (--capture <capture.json> | --dna-only) --out <dir> [--saved-excel <provenance.json>] [--trusted-code <manifest.json>] [--minimize] [--call-sites] [--lean] [--exact-target <excel build>,<channel>,<compatibility>,<numeric environment>]";

const EXIT_REFUSED: u8 = 1;
const EXIT_USAGE: u8 = 2;
const EXIT_EMPTY_INVENTORY: u8 = 3;
const EXIT_MISSING_CAPTURE: u8 = 4;

#[derive(Debug, PartialEq, Eq)]
struct Request {
    fixture: PathBuf,
    capture: Option<PathBuf>,
    saved_excel: Option<PathBuf>,
    trusted_code: Option<PathBuf>,
    trusted_code_sha256: Option<String>,
    minimize: bool,
    /// Trace each formula's nodes and join a mismatched direct call's operands (dc-dnbcq.1).
    call_sites: bool,
    inventory_only: bool,
    lean: bool,
    out: PathBuf,
    target: Option<NumericTargetId>,
}

/// Why nothing was written, and the exit code that says so.
#[derive(Debug, PartialEq, Eq)]
struct Failure {
    code: u8,
    message: String,
}

fn refused(message: String) -> Failure {
    Failure {
        code: EXIT_REFUSED,
        message,
    }
}

fn parse_args(args: &[String]) -> Result<Request, String> {
    let (mut fixture, mut capture, mut out, mut target, mut saved_excel) =
        (None, None, None, None, None);
    let (mut trusted_code, mut trusted_code_sha256) = (None, None);
    let (mut minimize, mut dna_only, mut inventory_only) = (false, false, false);
    let mut lean = false;
    let mut call_sites = false;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if flag == "--call-sites" {
            call_sites = true;
            continue;
        }
        if flag == "--minimize" {
            minimize = true;
            continue;
        }
        if flag == "--dna-only" {
            dna_only = true;
            continue;
        }
        if flag == "--inventory-only" {
            dna_only = true;
            inventory_only = true;
            continue;
        }
        if flag == "--lean" {
            lean = true;
            continue;
        }
        let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let slot = match flag.as_str() {
            "--fixture" => &mut fixture,
            "--capture" => &mut capture,
            "--saved-excel" => &mut saved_excel,
            "--trusted-code" => &mut trusted_code,
            "--trusted-code-sha256" => &mut trusted_code_sha256,
            "--out" => &mut out,
            "--exact-target" => &mut target,
            other => return Err(format!("unknown argument {other:?}")),
        };
        if slot.replace(value.clone()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if dna_only && capture.is_some() {
        return Err("--dna-only and --capture cannot be combined".into());
    }
    if !dna_only && capture.is_none() {
        return Err("--capture is required (or --dna-only without Excel observations)".into());
    }
    if trusted_code_sha256.is_some() && trusted_code.is_none() {
        return Err("--trusted-code-sha256 needs --trusted-code".into());
    }
    Ok(Request {
        fixture: PathBuf::from(fixture.ok_or("--fixture is required")?),
        capture: capture.map(PathBuf::from),
        saved_excel: saved_excel.map(PathBuf::from),
        trusted_code: trusted_code.map(PathBuf::from),
        trusted_code_sha256,
        minimize,
        call_sites,
        inventory_only,
        lean,
        out: PathBuf::from(out.ok_or("--out is required")?),
        target: target.as_deref().map(parse_target).transpose()?,
    })
}

fn read(path: &Path, what: &str) -> Result<Vec<u8>, Failure> {
    fs::read(path).map_err(|e| refused(format!("cannot read the {what} {}: {e}", path.display())))
}

fn judge_failure(error: JudgeError) -> Failure {
    let code = match &error {
        JudgeError::EmptyInventory { .. } => EXIT_EMPTY_INVENTORY,
        JudgeError::Inconsistent { .. } => EXIT_REFUSED,
    };
    Failure {
        code,
        message: format!("the inputs are refused: {error}"),
    }
}

/// One evaluation the read observer was shown: the formula cell, the calculation's revision and
/// tick, and what CalcFml's evaluator returned (`Err` with its fault).
struct Seen {
    at: CellKey,
    revision: u64,
    tick: u64,
    returned: Result<CalcValue, String>,
}

/// One area an evaluation read, as the observer is shown it: the area, the cells its runs
/// covered, the runs kept and the cells of the runs not kept.
struct ReadBuffer {
    area: GridArea,
    cells: u64,
    runs: Vec<RunEntry>,
    omitted: u64,
}

/// The calls and reads of one evaluation, and the nodes shown for it when call sites are traced.
type Kept = (Vec<ExecutedCall>, Vec<ReadBuffer>, Nodes);

/// The nodes the evaluator showed for one evaluation (`--call-sites`), kept up to
/// [`MAX_SITE_NODES`]; past it `truncated` is true and no site is joined.
#[derive(Debug, Default)]
struct Nodes {
    seen: Vec<crate::compare_site::NodeSeen>,
    truncated: bool,
}

/// The formula text of `at` as the engine compiled it, the text the nodes' spans index.
fn stored_formula(host: &HostState, at: CellKey) -> Option<String> {
    let calc_host::CellInput::Formula(text) = host.model().cell(at)? else {
        return None;
    };
    let source = match text.block() {
        Some(block) if text.member_at() == Some(at) => block.source().source(),
        _ => text.text(),
    };
    Some(String::from_utf16_lossy(source.utf16_code_units()))
}

/// The nodes one evaluation keeps for the call-site join: a direct call with its operands is far
/// fewer.
const MAX_SITE_NODES: usize = 512;

/// Sets [`CALL_SITES`] for a scope and restores the previous value when dropped, so one run's setting never
/// reaches the next run on the same thread.
struct CallSitesScope(bool);

impl CallSitesScope {
    fn set(on: bool) -> Self {
        Self(CALL_SITES.with(|cell| cell.replace(on)))
    }
}

impl Drop for CallSitesScope {
    fn drop(&mut self) {
        CALL_SITES.with(|cell| cell.set(self.0));
    }
}

thread_local! {
    /// Whether this run traces nodes (`--call-sites`): set by [`run_compare`] for its thread.
    static CALL_SITES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether nothing watches this run's reads, as in the application ([`as_the_application`]).
    static UNWATCHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `run` with nothing watching the reads. An observer that is shown every read keeps the engine to the
/// ordinary read of every range; without one, lookups share an index and sums a total
/// (`calc-engine/src/lines.rs`), as in the application.
fn as_the_application<T>(run: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            UNWATCHED.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(UNWATCHED.with(|cell| cell.replace(true)));
    run()
}

/// The first cells whose result in `other` is not that in `watched`, to the bit, and how many there are.
fn differing(watched: &[CellResult], other: &[CellResult]) -> Option<String> {
    let mut said = Vec::new();
    let mut count = 0;
    for (a, b) in watched.iter().zip(other) {
        let (a, b) = (format!("{a:?}"), format!("{b:?}"));
        if a != b {
            count += 1;
            if said.len() < 5 {
                said.push(format!("watched {a:.300}; as the application {b:.300}"));
            }
        }
    }
    if watched.len() != other.len() {
        said.push(format!("{} results watched, {} as the application", watched.len(), other.len()));
        count += 1;
    }
    (count > 0).then(|| format!("{count} results: {}", said.join(" | ")))
}

/// The read observer `step` is given: it records every evaluation the evaluator reports, and keeps
/// the calls and reads of an evaluation whose value differs from the capture's observation of its
/// cell. Minimisation also retains matching producers' bounded read traces.
struct Instrument<'c> {
    /// The capture's observation of each inventory cell on a sheet the workbook holds.
    expected: HashMap<CellKey, &'c CalcValue>,
    evaluations: Vec<Seen>,
    /// The index in `evaluations` of each cell's evaluation at a revision and tick. An iterating
    /// recalculation evaluates a formula on a circular reference once per pass, all at one tick;
    /// the record keeps the last, whose value is the one published (dc-10y).
    latest: HashMap<(CellKey, u64, u64), usize>,
    /// The formula whose evaluation the calls and reads below belong to.
    current: Option<CellKey>,
    calls: Vec<ExecutedCall>,
    reads: Vec<ReadBuffer>,
    nodes: Nodes,
    /// Whether nodes are wanted (`--call-sites`).
    trace_nodes: bool,
    /// Runs kept for the current evaluation, at most `compare_triage::READ_ENTRIES`.
    kept: usize,
    retained: HashMap<CellKey, Kept>,
    /// Only `--minimize` needs matching producers for shape-only dependencies.
    retain_matching: bool,
}

impl<'c> Instrument<'c> {
    fn new(expected: HashMap<CellKey, &'c CalcValue>) -> Self {
        Instrument {
            expected,
            evaluations: Vec::new(),
            latest: HashMap::new(),
            current: None,
            calls: Vec::new(),
            reads: Vec::new(),
            nodes: Nodes::default(),
            trace_nodes: false,
            kept: 0,
            retained: HashMap::new(),
            retain_matching: false,
        }
    }

    /// Makes `formula` the evaluation the next calls and reads belong to.
    fn begin(&mut self, formula: CellKey) {
        if self.current != Some(formula) {
            self.clear();
            self.current = Some(formula);
        }
    }

    fn clear(&mut self) {
        self.current = None;
        self.calls.clear();
        self.reads.clear();
        self.nodes = Nodes::default();
        self.kept = 0;
    }

    /// Drops everything recorded: the recalculation published nothing, so no evaluation it saw
    /// proves a calculated value.
    fn drop_all(&mut self) {
        self.clear();
        self.evaluations.clear();
        self.latest.clear();
        self.retained.clear();
    }

    fn keep(&mut self, entry: RunEntry, cells: u64) {
        let Some(read) = self.reads.last_mut() else {
            return;
        };
        if self.kept < compare_triage::READ_ENTRIES {
            read.runs.push(entry);
            self.kept += 1;
        } else {
            read.omitted += cells;
        }
    }
}

impl ReadObserver for Instrument<'_> {
    fn can_reuse_reads(&self) -> bool {
        true
    }

    fn observe(
        &mut self,
        formula: CellKey,
        area: GridArea,
        offset: u64,
        run: CellRun<'_>,
    ) -> ControlFlow<()> {
        self.begin(formula);
        if offset == 0 || self.reads.last().is_none_or(|read| read.area != area) {
            self.reads.push(ReadBuffer {
                area,
                cells: 0,
                runs: Vec::new(),
                omitted: 0,
            });
        }
        if let Some(read) = self.reads.last_mut() {
            read.cells += run.len();
        }
        match run {
            CellRun::Values(values) => {
                for value in values {
                    self.keep(RunEntry::Value(value.clone()), 1);
                }
            }
            CellRun::Blank(count) => self.keep(RunEntry::Blank(count), count),
            CellRun::Missing(count) => self.keep(RunEntry::Missing(count), count),
        }
        ControlFlow::Continue(())
    }

    fn called(&mut self, formula: CellKey, call: ExecutedCall) {
        self.begin(formula);
        self.calls.push(call);
    }

    fn wants_nodes(&self) -> bool {
        self.trace_nodes
    }

    fn node(&mut self, formula: CellKey, node: calc_fml::EvaluatedNode<'_>) {
        self.begin(formula);
        if self.nodes.seen.len() >= MAX_SITE_NODES {
            self.nodes.truncated = true;
            return;
        }
        let span = node.span();
        self.nodes.seen.push(crate::compare_site::NodeSeen {
            start: span.start,
            len: span.len,
            kind: node.kind(),
            value: node.value().clone(),
        });
    }

    /// The evaluation was discarded to wait for a cell: what it called and read is forgotten, so
    /// a retained difference shows only the evaluation that was published.
    fn deferred(&mut self, formula: CellKey, _cell: CellKey) {
        if self.current == Some(formula) {
            self.clear();
        }
    }

    fn evaluated(&mut self, evaluation: ObservedEvaluation<'_>) {
        let at = evaluation.formula();
        let calculation = evaluation.calculation();
        let returned = match evaluation.outcome() {
            Ok(value) => Ok(value.clone()),
            Err(fault) => Err(format!("CalcFml refused: {fault:?}")),
        };
        let differs = match (&returned, self.expected.get(&at)) {
            (Ok(value), Some(expected)) => calc_verdict::compare(expected, value).is_some(),
            _ => false,
        };
        if differs || self.retain_matching {
            let kept = if self.current == Some(at) {
                (
                    std::mem::take(&mut self.calls),
                    std::mem::take(&mut self.reads),
                    std::mem::take(&mut self.nodes),
                )
            } else {
                (Vec::new(), Vec::new(), Nodes::default())
            };
            self.retained.insert(at, kept);
        } else {
            self.retained.remove(&at);
        }
        let seen = Seen {
            at,
            revision: calculation.revision().get(),
            tick: calculation.tick().get(),
            returned,
        };
        match self.latest.get(&(at, seen.revision, seen.tick)) {
            Some(index) => self.evaluations[*index] = seen,
            None => {
                self.latest
                    .insert((at, seen.revision, seen.tick), self.evaluations.len());
                self.evaluations.push(seen);
            }
        }
        self.clear();
    }
}

/// A read observer that can drop everything it recorded, which [`recalculate`] does when the
/// recalculation publishes nothing.
#[cfg(test)]
trait Recorder: ReadObserver {
    fn drop_all(&mut self);
}

#[cfg(test)]
impl Recorder for Instrument<'_> {
    fn drop_all(&mut self) {
        Instrument::drop_all(self);
    }
}

/// Recalculates `host` to the end with an unlimited budget, showing `recorder` every evaluation.
/// Prefix publications do not complete the command. On refusal or failure, conservatively
/// discard the run's evaluation records and count every formula under that engine failure;
/// certified prefix values may remain installed in the host, but never score as a successful run.
#[cfg(test)]
fn recalculate(host: &mut HostState, recorder: &mut impl Recorder) -> Option<WorkbookFailure> {
    let progress = loop {
        match step(host, WorkBudget::UNLIMITED, recorder) {
            HostProgress::Calculating { .. } => {}
            HostProgress::Published(delta) if delta.completion().is_none() => {}
            done => break done,
        }
    };
    match progress {
        HostProgress::Waiting { .. } => {
            recorder.drop_all();
            Some(WorkbookFailure {
                class: Class::Engine,
                key: "waiting_external".into(),
                message: "the comparison has no provider return to complete its admitted command"
                    .into(),
            })
        }
        HostProgress::Failed(failure) => {
            recorder.drop_all();
            Some(WorkbookFailure {
                class: Class::Engine,
                key: step_key(&failure),
                message: format!("the recalculation did not complete: {failure}"),
            })
        }
        HostProgress::Current
        | HostProgress::Manual
        | HostProgress::Cancelled
        | HostProgress::Published(_)
        | HostProgress::Calculating { .. } => None,
    }
}

/// The fingerprint of the context `applied` names: its date system, precision and, when it
/// iterates, its iteration count and maximum change.
pub(crate) fn run_context(applied: &RecalcContext) -> String {
    if applied.iteration {
        return CalculationContext {
            date1904: applied.date1904,
            iteration: true,
            max_iterations: applied.max_iterations,
            max_change: f64::from_bits(applied.max_change_bits),
            precision_as_displayed: applied.precision_as_displayed,
        }
        .fingerprint();
    }
    CalculationContext::without_iteration(applied.date1904, applied.precision_as_displayed)
        .fingerprint()
}

/// For a version 1 capture, which names no context, the key of the context settings the package
/// declares (`declared_date1904`) and `applied` does not apply; `None` when they agree or the
/// capture names its context (judge then compares the two).
fn declared_key(
    capture: &CaptureRecord,
    declared_date1904: bool,
    applied: &RecalcContext,
) -> Option<String> {
    (capture.session.is_none() && declared_date1904 != applied.date1904).then(|| {
        format!(
            "date1904: package declares {declared_date1904}, run applies {} (the version 1 capture names no context)",
            applied.date1904
        )
    })
}

/// Wall times of the run's stages; a stage that did not run has none.
#[derive(Debug, Default)]
struct Times {
    open: Duration,
    step: Option<Duration>,
    project: Option<Duration>,
    judge: Duration,
}

fn seconds(duration: Option<Duration>) -> String {
    duration.map_or_else(
        || "not run".to_owned(),
        |duration| format!("{:.3} s", duration.as_secs_f64()),
    )
}

/// What the run produced for the verdict and the triage.
struct Run {
    saved_reference: Option<(CaptureRecord, serde_json::Value)>,
    source_caches: serde_json::Value,
    model: Option<Arc<calc_host::ModelRoot>>,
    linked_inputs: Vec<serde_json::Value>,
    results: ResultSet,
    record: InstrumentRecord,
    dna: Vec<Dna>,
    retained: HashMap<CellAddress, Retained>,
    workbook: Option<WorkbookFailure>,
    /// [`declared_key`]'s key, when the package declares a context the run does not apply.
    declared: Option<String>,
    /// The date system the run applied (a witness trace row's `date_system`).
    date1904: bool,
    context: String,
    revision: u64,
    times: Times,
}

/// The key of a refused package: the failure's variant, and for a refused workbook the load
/// error's (and a refused cell's) variant.
pub(crate) fn open_key(failure: &OpenFailure) -> String {
    match failure {
        OpenFailure::Package(error) => format!("Package:{}", variant(error)),
        OpenFailure::Workbook(LoadError::Cell { error, .. }) => {
            format!("Workbook:Cell:{}", variant(error))
        }
        OpenFailure::Workbook(error) => format!("Workbook:{}", variant(error)),
        OpenFailure::Caches(_) => "Caches".to_owned(),
    }
}

/// The key of a failed recalculation: whether it was refused or failed, and the variant.
fn step_key(failure: &RecalcFailed) -> String {
    match failure {
        RecalcFailed::Refused(error) => format!("Refused:{}", variant(error)),
        RecalcFailed::Failed(failure) => format!("Failed:{}", variant(failure)),
    }
}

/// The locale profile of the Excel that took `capture`: its user culture with the decimal and
/// group separators it recorded, which the host's TEXT, VALUE and number text read with.
/// `None` when the capture records no culture or separators the profile table cannot hold.
pub(crate) fn capture_locale(capture: &CaptureRecord) -> Option<calc_host::FormatProfile> {
    let Some([culture, decimal, thousands]) = capture_locale_settings(capture) else {
        return dna_only_locale(capture);
    };
    locale_profile(culture, decimal, thousands)
}

/// The profile of a DNA-only run (a source inventory, `comparison_policy` recorded, no Excel
/// session): en-US, the profile DNA Calc itself defaults to, so TEXT, VALUE, DATEVALUE and number
/// text coercion calculate instead of being refused for want of a locale (dc-f35o, dc-3k5n). It is
/// a stated policy of the comparison, not an Excel observation. `None` for any other record.
fn dna_only_locale(capture: &CaptureRecord) -> Option<calc_host::FormatProfile> {
    let environment = capture.environment.as_ref()?;
    environment
        .settings
        .iter()
        .any(|(key, _)| key == "comparison_policy")
        .then(|| calc_host::FormatProfile::for_culture("en-US"))
        .flatten()
}

/// The user culture and the decimal and group separators `capture` recorded.
pub(crate) fn capture_locale_settings(capture: &CaptureRecord) -> Option<[&str; 3]> {
    let environment = capture.environment.as_ref()?;
    let setting = |name: &str| {
        environment
            .settings
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    Some([
        setting("user_culture")?,
        setting("decimal_separator")?,
        setting("thousands_separator")?,
    ])
}

/// The clock Excel's calculation read for `capture`, as a serial date and time in the workbook's
/// date system. Where the inventory holds a cell whose formula is `=NOW()` alone, Excel's raw
/// value of that cell is the instant its calculation read (dc-jv0: an input Excel reports, as the
/// capture's own clock reading cannot be, since the worker reads the local clock before Excel
/// opens the workbook, seconds earlier); otherwise the setting calculation_clock (the local clock
/// when the capture's worker started, a 1900-system serial as binary64 bits in hex, which
/// calc-oracle-excel records when the run did not cross midnight), less 1462 days when the
/// setting date1904 is true. `None` when the capture records neither.
pub(crate) fn capture_clock(capture: &CaptureRecord) -> Option<f64> {
    let now_cell = capture.formulas.iter().find_map(|formula| {
        let text = formula.formula.as_deref()?;
        if !text.trim().eq_ignore_ascii_case("=NOW()") {
            return None;
        }
        capture
            .observations
            .iter()
            .find(|observed| observed.cell == formula.cell)
            .and_then(|observed| match &observed.observation {
                Observation::ExcelRaw(value) => value.as_number(),
                _ => None,
            })
    });
    if let Some(now) = now_cell.filter(|now| now.is_finite()) {
        return Some(now);
    }
    let environment = capture.environment.as_ref()?;
    let setting = |name: &str| {
        environment
            .settings
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let now = f64::from_bits(u64::from_str_radix(setting("calculation_clock")?, 16).ok()?);
    let now = if setting("date1904") == Some("true") {
        now - 1462.0
    } else {
        now
    };
    now.is_finite().then_some(now)
}

/// A capture setting of `capture`'s environment.
pub(crate) fn capture_setting<'c>(capture: &'c CaptureRecord, name: &str) -> Option<&'c str> {
    capture
        .environment
        .as_ref()?
        .settings
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// The comparison route without a trusted-code manifest never runs a file's own VBA project
/// (dc-0f1k.22): only `trusted_code.rs` holds a project grant (calc-host-vba's `ProjectGrant`), and only for a
/// package whose exact bytes its manifest lists. Captured macro policy is application-wide,
/// including linked source workbooks. A capture taken with macros disabled (AutomationSecurity 3)
/// is compared with the project held, not run. One whose Excel could run the project (1) is
/// refused here, naming the manifest route, and so is one that records no policy: not running the
/// project could not certify either.
pub(crate) fn refuse_untrusted_vba(
    host: &HostState,
    capture: &CaptureRecord,
) -> Result<(), WorkbookFailure> {
    if !host.loaded().has_vba_project() {
        return Ok(());
    }
    match capture_setting(capture, "automation_security") {
        Some("3") => Ok(()),
        Some("1") => Err(WorkbookFailure {
            class: Class::Context,
            key: "TrustedCodePolicy:dc-0f1k.22".into(),
            message: "the capture's Excel ran this workbook's VBA project (AutomationSecurity 1); a file's project runs here only for a workbook the trusted-code manifest lists (--trusted-code)".into(),
        }),
        _ => Err(WorkbookFailure {
            class: Class::Context,
            key: "VbaPolicy:dc-snz.15".into(),
            message: "the capture does not establish an enabled or disabled VBA project policy"
                .into(),
        }),
    }
}

/// The file Excel opened for `capture` (the setting workbook_path, its full name, dc-uar): its
/// folder with the trailing separator and its file name. `None` when the capture records none.
pub(crate) fn capture_file(capture: &CaptureRecord) -> Option<calc_fml::WorkbookFile> {
    let path = capture_setting(capture, "workbook_path")?;
    let cut = path.rfind('\\')?;
    Some(calc_fml::WorkbookFile {
        folder: Some(path[..=cut].to_owned()),
        name: path[cut + 1..].to_owned(),
    })
}

/// Excel's facts INFO reads, from `capture`'s environment (dc-uar): `release` the setting
/// excel_version, `osversion` operating_system, and `system` `pcdos` when that names Windows and
/// `mac` otherwise. The current folder is not recorded, so INFO("directory") stays refused.
pub(crate) fn capture_application(capture: &CaptureRecord) -> Option<calc_fml::ApplicationFacts> {
    let release = capture_setting(capture, "excel_version")?.to_owned();
    let os = capture_setting(capture, "operating_system")?.to_owned();
    let system = if os.starts_with("Windows") {
        "pcdos"
    } else {
        "mac"
    };
    Some(calc_fml::ApplicationFacts {
        release: Some(release),
        os_version: Some(os),
        system: Some(system.to_owned()),
        directory: None,
    })
}

/// The locale profile of a user culture with these separators ([`capture_locale`]).
pub(crate) fn locale_profile(
    culture: &str,
    decimal: &str,
    thousands: &str,
) -> Option<calc_host::FormatProfile> {
    calc_host::FormatProfile::for_culture(culture)?.with_separators(decimal, thousands)
}

/// The run of the workbook in `fixture` for `capture`: open, step, project. `name` is the
/// workbook's file name, by which INDIRECT's text may name it, as Excel opened it from the
/// capture's copy of the same name.
/// The array the published spill of the array formula anchored at `at` shows, its cells in
/// row-major order, when it fills more than its anchor and every cell of it projects as
/// calculated; `None` otherwise.
pub(crate) fn spilled_array(host: &HostState, at: CellKey) -> Option<CalcValue> {
    let area = host.spill_area(at)?;
    if area.cell_count() < 2 {
        return None;
    }
    let (first, last) = (area.first(), area.last());
    let mut cells = Vec::with_capacity(area.cell_count() as usize);
    for row in first.row()..=last.row() {
        for column in first.column()..=last.column() {
            cells.push(CellKey::new(at.sheet(), row, column).ok()?);
        }
    }
    let page = project(host, &ProjectionRequest { cells }).ok()?;
    let values = page
        .cells()
        .iter()
        .map(|cell| match cell.value() {
            ProjectedValue::Calculated { value, .. } => Some(value.clone()),
            _ => None,
        })
        .collect::<Option<Vec<CalcValue>>>()?;
    let shape = ArrayShape {
        rows: (last.row() - first.row() + 1) as usize,
        cols: (last.column() - first.column() + 1) as usize,
    };
    CalcArray::new(shape, values).map(CalcValue::array)
}

fn run_workbook(
    fixture: &[u8],
    name: Option<&str>,
    fixture_path: Option<&Path>,
    capture: &CaptureRecord,
    numeric: NumericMode,
    retain_matching: bool,
) -> Result<Run, Failure> {
    run_workbook_with_code(
        fixture,
        name,
        fixture_path,
        capture,
        numeric,
        retain_matching,
        None,
        None,
        None,
    )
}

#[cfg(test)]
fn run_workbook_with_saved(
    fixture: &[u8],
    name: Option<&str>,
    fixture_path: Option<&Path>,
    capture: &CaptureRecord,
    numeric: NumericMode,
    retain_matching: bool,
    saved_origin: Option<&serde_json::Value>,
) -> Result<Run, Failure> {
    run_workbook_with_code(
        fixture,
        name,
        fixture_path,
        capture,
        numeric,
        retain_matching,
        saved_origin,
        None,
        None,
    )
}

fn run_workbook_with_code(
    fixture: &[u8],
    name: Option<&str>,
    fixture_path: Option<&Path>,
    capture: &CaptureRecord,
    numeric: NumericMode,
    retain_matching: bool,
    saved_origin: Option<&serde_json::Value>,
    trusted: Option<&crate::trusted_code::Manifest>,
    capture_digest: Option<&str>,
) -> Result<Run, Failure> {
    // Native owners outlive every session/domain borrowing their callable adapters.
    let mut linked_code = Vec::new();
    let empty_record = || InstrumentRecord {
        case: capture.case.clone(),
        source: capture.source.clone(),
        evaluations: Vec::new(),
    };
    let started = Instant::now();
    let mut memory = MemorySource::new(fixture.to_vec());
    if let Some(name) = name {
        memory = memory.named(name);
    }
    let source: Arc<dyn PackageRead> = Arc::new(memory);
    let opened = HostState::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            excel_version: crate::cell_context::excel_version(capture_setting(capture, "excel_build_number")),
            numeric: numeric.clone(),
            formula_cell_budget: None,
            // The capture's Excel recalculates every formula (CalculateFullRebuild) whatever mode
            // the package declares, so the comparison calculates under the automatic mode too.
            calc_mode: Some(CalcMode::Automatic),
            calculate_before_save: None,
            precision_as_displayed: None,
            // A saved-value run may name the region it supposes the file was calculated in.
            locale: saved_origin
                .and_then(|origin| origin["culture"].as_str())
                .and_then(calc_host::FormatProfile::for_culture)
                .or_else(|| capture_locale(capture)),
            time_leading_zero: false,
        },
    );
    let opened = opened
        .map_err(|failure| WorkbookFailure {
            message: format!("HostState::open refused the package: {failure}"),
            key: open_key(&failure),
            class: Class::Doc,
        })
        .and_then(|host| {
            if let Some(trusted) = trusted {
                trusted
                    .prepare(
                        &host,
                        name.unwrap_or("Book1"),
                        capture,
                        &sha256_hex(fixture),
                        capture_digest,
                        false,
                    )
                    .map(|code| (host, Some(code)))
            } else {
                refuse_untrusted_vba(&host, capture).map(|()| (host, None))
            }
        });
    let open_time = started.elapsed();
    let (mut host, trusted_owner) = match opened {
        Ok(host) => host,
        Err(failure) => {
            let reason = failure.message.clone();
            let results = capture
                .formulas
                .iter()
                .map(|formula| CellResult {
                    cell: formula.cell.clone(),
                    provenance: Provenance::Missing {
                        reason: reason.clone(),
                    },
                    value: None,
                })
                .collect();
            // Workbook admission failed, so no result claims an applied calculation context.
            let context = "no-host: workbook admission refused".to_owned();
            return Ok(Run {
                saved_reference: None,
                source_caches: json!({"cells":[],"counts":{},"unavailable":reason}),
                model: None,
                linked_inputs: Vec::new(),
                results: ResultSet {
                    case: capture.case.clone(),
                    source: capture.source.clone(),
                    run: RunIdentity {
                        revision: 0,
                        context: context.clone(),
                    },
                    results,
                },
                record: empty_record(),
                dna: vec![Dna::OpenRefused; capture.formulas.len()],
                retained: HashMap::new(),
                workbook: Some(failure),
                declared: None,
                date1904: false,
                context,
                revision: 0,
                times: Times {
                    open: open_time,
                    ..Times::default()
                },
            });
        }
    };

    let source_caches = crate::compare_inventory::saved_caches(&host, capture);
    let model = Some(Arc::clone(host.loaded().model()));
    // The clock NOW, TODAY and a date read without a year use: the one Excel's calculation read
    // (the capture's setting calculation_clock); a capture without one leaves those refused.
    host.set_clock(capture_clock(capture).or_else(|| {
        saved_origin
            .filter(|origin| !origin.is_null())
            .and_then(|origin| crate::compare_saved::clock(fixture).or_else(|| origin["clock"].as_f64()))
    }));
    // dc-uar: the file Excel opened and Excel's own facts, which CELL and INFO read; a capture
    // without them leaves those refused.
    host.set_file(capture_file(capture).or_else(|| crate::compare_saved::file(saved_origin?)));
    host.set_application(capture_application(capture));
    let applied = host.recalc_context();
    let context = run_context(&applied);
    let declared = declared_key(capture, host.declared_date1904(), &applied);
    let names: HashMap<SheetId, String> = host
        .sheets()
        .iter()
        .map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy()))
        .collect();
    let ids: HashMap<&str, SheetId> = names
        .iter()
        .map(|(id, name)| (name.as_str(), *id))
        .collect();
    let key_of = |cell: &CellAddress| -> Option<CellKey> {
        let sheet = ids.get(cell.sheet())?;
        CellKey::new(*sheet, cell.row(), cell.column()).ok()
    };
    let expected: HashMap<CellKey, &CalcValue> = capture
        .observations
        .iter()
        .filter_map(|observed| Some((key_of(&observed.cell)?, observed.observation.expected()?)))
        .collect();

    let mut instrument = Instrument::new(expected);
    instrument.retain_matching = retain_matching;
    instrument.trace_nodes = CALL_SITES.with(|on| on.get());
    host.set_node_tracing(instrument.trace_nodes);
    let started = Instant::now();
    let options = host.options().clone();
    let mut domain = calc_host::CalculationDomain::new();
    let mut session = calc_host::HostSession::new(host);
    if let Some(code) = &trusted_owner {
        code.install(&mut session);
    }
    let root = domain
        .insert_session(session)
        .expect("new calculation domain");
    let linked_inputs = fixture_path
        .map(|path| {
            crate::linked_workbooks::load(
                &mut domain,
                root,
                path,
                &options,
                capture,
                trusted,
                capture_digest,
                &mut linked_code,
            )
        })
        .unwrap_or_default();
    let mut unobserved = calc_engine::Unobserved;
    let observer: &mut dyn ReadObserver =
        if UNWATCHED.with(|on| on.get()) { &mut unobserved } else { &mut instrument };
    let mut workbook = match domain.request_calculation(&[root], true) {
        Err(error) => Some(WorkbookFailure {
            class: Class::Engine,
            key: "linked_domain".into(),
            message: error.to_string(),
        }),
        Ok(()) => loop {
            match domain.advance_observed(WorkBudget::UNLIMITED, Some(root), &mut *observer) {
                calc_host::DomainProgress::Complete => break None,
                calc_host::DomainProgress::Advanced {
                    progress: HostProgress::Cancelled,
                    ..
                } => {
                    break Some(WorkbookFailure {
                        class: Class::Engine,
                        key: "linked_cancelled".into(),
                        message: "the linked-workbook calculation was cancelled".into(),
                    });
                }
                calc_host::DomainProgress::Advanced { .. } => {}
                calc_host::DomainProgress::Waiting { .. } => {
                    if let Some(code) = &trusted_owner {
                        match code.poll(&mut domain, root) {
                            Ok(true) => continue,
                            Err(error) => {
                                break Some(WorkbookFailure {
                                    class: Class::Engine,
                                    key: "XllReturn:dc-ztvv.13".into(),
                                    message: error,
                                });
                            }
                            Ok(false)
                                if code.has_async(&domain, root)
                                    && started.elapsed() < Duration::from_secs(20) =>
                            {
                                std::thread::sleep(Duration::from_millis(2));
                                continue;
                            }
                            Ok(false) => {}
                        }
                    }
                    break Some(WorkbookFailure {
                        class: Class::Engine,
                        key: "waiting_external".into(),
                        message: "a linked-workbook calculation awaits a provider return".into(),
                    });
                }
                calc_host::DomainProgress::Failed { error, .. } => {
                    break Some(WorkbookFailure {
                        class: Class::Engine,
                        key: step_key(&error),
                        message: error.to_string(),
                    });
                }
            }
        },
    };
    let ids = domain.workbook_ids().collect::<Vec<_>>();
    for id in ids {
        let failures = domain
            .session(id)
            .expect("loaded workbook")
            .workbook_event_failures();
        if !failures.failures.is_empty() || failures.omitted > 0 {
            workbook.get_or_insert_with(|| WorkbookFailure {
                class: Class::Engine,
                key: "VbaEvent:dc-hsa5.12".into(),
                message: format!(
                    "workbook VBA events failed: {:?}; omitted {}",
                    failures.failures, failures.omitted
                ),
            });
        }
    }
    if workbook.is_some() {
        instrument.drop_all();
    }
    let host = domain.host(root).expect("root workbook remains open");
    let step_time = started.elapsed();

    let keys: Vec<Option<CellKey>> = capture
        .formulas
        .iter()
        .map(|formula| key_of(&formula.cell))
        .collect();
    let request = ProjectionRequest {
        cells: keys.iter().flatten().copied().collect(),
    };
    let started = Instant::now();
    let page = project(&host, &request)
        .map_err(|e| refused(format!("the projection of the inventory was refused: {e}")))?;
    let project_time = started.elapsed();

    let address = |at: CellKey| address_of(&names, at);
    let mut projected = page.cells().iter();
    let mut results = Vec::with_capacity(capture.formulas.len());
    let mut dna = Vec::with_capacity(capture.formulas.len());
    let repaired: HashMap<_, _> = host
        .loaded()
        .repairs()
        .iter()
        .filter_map(|repair| match repair {
            calc_host::LoadRepair::RejectedFormulaValue { at, rule } => Some((*at, rule)),
            _ => None,
        })
        .collect();
    for (formula, key) in capture.formulas.iter().zip(&keys) {
        let cell = formula.cell.clone();
        if key.is_none() {
            results.push(CellResult {
                cell,
                provenance: Provenance::Missing {
                    reason: format!(
                        "the workbook as calc-doc loaded it holds no sheet named {:?}",
                        formula.cell.sheet()
                    ),
                },
                value: None,
            });
            dna.push(Dna::SheetNotLoaded);
            continue;
        }
        let projected = projected
            .next()
            .expect("the projection returns one cell per requested cell");
        // A rejected stored formula retains rejection provenance even when its saved scalar
        // became a constant in the repaired workbook.
        let rejected = key.and_then(|at| {
            repaired.get(&at).copied().or_else(|| match host.model().definitions().unloaded(at) {
                Some(calc_host::UnloadedCell::RejectedFormula { rule, .. }) => Some(rule),
                _ => None,
            })
        });
        if let Some(rule) = rejected {
            results.push(CellResult {
                cell,
                provenance: Provenance::Rejected { rule: rule.clone() },
                value: None,
            });
            dna.push(Dna::Rejected);
            continue;
        }
        // A formula Excel refuses at entry that the file holds as the cell's text, because Excel
        // cannot open a file that holds it (the jnt workbook, `jnt/entry-refused.txt`): the same
        // entry check the loader runs, on the text the capture names as the cell's formula.
        if let (ProjectedValue::Literal(literal), Some(asked)) =
            (projected.value(), formula.formula.as_deref())
            && let Some(text) = literal.as_text().map(|text| text.to_string_lossy())
            && let Some(body) = text.strip_prefix('=')
            && text.replace(calc_catalogue::FUTURE_FUNCTION_PREFIX, "")
                == asked.replace(calc_catalogue::FUTURE_FUNCTION_PREFIX, "")
            && let Err(rejection) = calc_fml::check_entry(&calc_fml::parse_formula(body), true)
            && rejection.rule.is_measured()
        {
            results.push(CellResult {
                cell,
                provenance: Provenance::Rejected {
                    rule: rejection.rule.to_string(),
                },
                value: None,
            });
            dna.push(Dna::Rejected);
            continue;
        }
        let (provenance, value, fact) = match projected.value() {
            ProjectedValue::Empty => (
                Provenance::Missing {
                    reason: "the workbook as calc-doc loaded it holds no input at this cell"
                        .to_owned(),
                },
                None,
                Dna::Empty,
            ),
            ProjectedValue::Literal(_) => (
                Provenance::Missing {
                    reason: "the workbook as calc-doc loaded it holds a literal, not a formula, at this cell".to_owned(),
                },
                None,
                Dna::Literal,
            ),
            ProjectedValue::FileCached(cache) => (
                Provenance::FileCached {
                    source: format!("{} {}", capture.source, cache.source().name()),
                },
                Some(cache.value().to_value()),
                Dna::FileCached,
            ),
            ProjectedValue::Calculated { value, calculation } => (
                // The value the circular-reference rule held with iteration off was not
                // evaluated (dc-y2o.1): the judge counts it apart, with no evaluation asked for.
                if calculation.held_by_circular_rule() {
                    Provenance::CircularRule {
                        tick: calculation.tick().get(),
                        revision: calculation.revision().get(),
                        context: context.clone(),
                        external_links: calculation.reads_external_links(),
                    }
                } else {
                    Provenance::Calculated {
                        tick: calculation.tick().get(),
                        revision: calculation.revision().get(),
                        context: context.clone(),
                        external_links: calculation.reads_external_links(),
                    }
                },
                // A dynamic array's anchor is compared by the whole array its spill shows, as the
                // capture records Excel's (dc-677); a legacy array's cells each by its own value.
                Some(match formula.kind {
                    FormulaKind::Ordinary | FormulaKind::SharedMaster { .. } | FormulaKind::SharedChild { .. } => {
                        key.and_then(|at| spilled_array(&host, at))
                            .unwrap_or_else(|| value.clone())
                    }
                    _ => value.clone(),
                }),
                Dna::Calculated,
            ),
            ProjectedValue::NotModeled {
                refusal: calc_host::NotModeled::Compile(calc_fml::CompileError::Rejected { rule, .. }),
                ..
            } => (
                Provenance::Rejected {
                    rule: rule.to_string(),
                },
                None,
                Dna::Rejected,
            ),
            ProjectedValue::NotModeled { refusal, .. } => {
                let triaged = refusal_of(refusal, &address);
                (
                    Provenance::NotModeled {
                        feature: triaged.feature.clone(),
                        diagnostic: refusal.to_string(),
                    },
                    None,
                    Dna::Refused(triaged),
                )
            }
            ProjectedValue::Stale(stale) => (
                Provenance::Stale {
                    last_calculated: stale.last_calculation().map(|c| c.tick().get()),
                    cause: format!("{:?}", stale.cause()),
                },
                stale
                    .last_value()
                    .cloned()
                    .or_else(|| stale.file_cache().map(|cache| cache.value().to_value())),
                Dna::Stale,
            ),
        };
        results.push(CellResult {
            cell,
            provenance,
            value,
        });
        dna.push(fact);
    }

    let record = InstrumentRecord {
        evaluations: instrument
            .evaluations
            .iter()
            .filter_map(|seen| {
                Some(InstrumentedEvaluation::new(
                    Evaluation {
                        cell: address(seen.at)?,
                        tick: seen.tick,
                        revision: seen.revision,
                        context: context.clone(),
                    },
                    seen.returned.clone(),
                ))
            })
            .collect(),
        ..empty_record()
    };
    // Failed Excel entry leaves a different authored input at that location.
    // Follow the existing application graph, including shape-only consumers,
    // so descendants are not blamed on ROWS/COLUMNS or on a valid calculation.
    let mut entry_failures = HashMap::new();
    for failure in capture
        .session
        .iter()
        .flat_map(|session| &session.failures)
        .filter(|failure| failure.stage == "entry")
    {
        let Some(root) = &failure.cell else {
            continue;
        };
        let Some(at) = key_of(root) else {
            continue;
        };
        let mut pending = std::collections::VecDeque::from([at]);
        while let Some(at) = pending.pop_front() {
            if entry_failures.contains_key(&at) {
                continue;
            }
            entry_failures.insert(at, root.clone());
            pending.extend(host.dependents(at));
        }
    }
    let instrument_trace = instrument.trace_nodes;
    let retained = instrument
        .retained
        .into_iter()
        .filter_map(|(at, (calls, reads, nodes))| {
            let kept = Retained {
                formula: instrument_trace.then(|| stored_formula(&host, at)).flatten(),
                nodes_truncated: nodes.truncated,
                nodes: nodes.seen,
                entry_failure: entry_failures.get(&at).cloned(),
                precedents: host.precedents(at).unwrap_or_default(),
                calls: calls
                    .into_iter()
                    .map(|call| {
                        let target = call.target();
                        Call {
                            id: target.id(),
                            spelling: target.spelling().to_owned(),
                            notation: format!("{:?}", target.notation()),
                            synthetic: call.synthetic(),
                        }
                    })
                    .collect(),
                reads: reads
                    .into_iter()
                    .filter_map(|read| {
                        let (first, last) = (read.area.first(), read.area.last());
                        Some(Read {
                            sheet: names.get(&read.area.sheet())?.clone(),
                            top: first.row(),
                            left: first.column(),
                            bottom: last.row(),
                            right: last.column(),
                            cells: read.cells,
                            runs: read.runs,
                            omitted: read.omitted,
                        })
                    })
                    .collect(),
            };
            Some((address(at)?, kept))
        })
        .collect();
    let revision = host.revision().get();
    Ok(Run {
        saved_reference: saved_origin.map(|origin| {
            crate::compare_saved::reference(
                fixture,
                &host,
                capture,
                (!origin.is_null()).then_some(origin),
            )
            .unwrap_or_else(|reason| crate::compare_saved::unavailable(capture, &reason))
        }),
        source_caches,
        model,
        linked_inputs,
        results: ResultSet {
            case: capture.case.clone(),
            source: capture.source.clone(),
            run: RunIdentity {
                revision,
                context: context.clone(),
            },
            results,
        },
        record,
        dna,
        retained,
        workbook,
        declared,
        date1904: applied.date1904,
        context,
        revision,
        times: Times {
            open: open_time,
            step: Some(step_time),
            project: Some(project_time),
            judge: Duration::ZERO,
        },
    })
}

fn write(path: &Path, text: &str) -> Result<(), Failure> {
    fs::write(path, text).map_err(|e| refused(format!("cannot write {}: {e}", path.display())))
}

fn numeric_name(numeric: &NumericMode) -> String {
    match numeric.target() {
        None => "fast".to_owned(),
        Some(target) => format!(
            "exact {},{},{},{}",
            target.excel_build(),
            target.channel(),
            target.compatibility(),
            target.environment()
        ),
    }
}

/// The trusted-code route of a run: the manifest `--trusted-code` names, else the trust-all route
/// when `DNACALC_TRUST_ALL_MACROS=1` (`env` is its value), else none (dc-15dk).
fn trusted_manifest(
    request: &Request,
    env: Option<&str>,
) -> Result<Option<crate::trusted_code::Manifest>, Failure> {
    match &request.trusted_code {
        Some(path) => {
            crate::trusted_code::Manifest::read(path, request.trusted_code_sha256.as_deref())
                .map(Some)
                .map_err(refused)
        }
        None if calc_macro_security::env_pins(env) => Ok(Some(
            crate::trusted_code::Manifest::trust_all(calc_macro_security::TRUST_ENV),
        )),
        None => Ok(None),
    }
}

/// Reads the request's files, runs the workbook, judges and triages it, writes the three files and
/// prints the summary.
fn compare(request: &Request) -> Result<(), Failure> {
    let _call_sites = CallSitesScope::set(request.call_sites);
    let fixture = read(&request.fixture, "fixture")?;
    let trusted = trusted_manifest(
        request,
        std::env::var(calc_macro_security::TRUST_ENV)
            .ok()
            .as_deref(),
    )?;
    let mut capture_digest = None;
    let capture = if let Some(path) = &request.capture {
        let capture_bytes = read(path, "capture record")?;
        capture_digest = Some(sha256_hex(&capture_bytes));
        if let Some(missing) = MissingCapture::recognize(&capture_bytes) {
            return Err(Failure {
                code: EXIT_MISSING_CAPTURE,
                message: format!("{}: {missing}", path.display()),
            });
        }
        CaptureRecord::decode(&capture_bytes)
            .map_err(|e| refused(format!("the capture record is refused: {e}")))?
    } else {
        let name = request
            .fixture
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("workbook");
        fs::create_dir_all(&request.out).map_err(|e| refused(e.to_string()))?;
        let mut inventory = match crate::compare_inventory::source_record(&fixture, name) {
            Ok(record) => record,
            Err(error) => {
                let failure = json!({"format":"dnacalc-source-inventory-failure","version":1,
                    "source":format!("sha256:{}",sha256_hex(&fixture)),"key":error.key,"message":error.message});
                write(
                    &request.out.join("inventory-failure.json"),
                    &serde_json::to_string_pretty(&failure).expect("failure serializes"),
                )?;
                return Err(refused(format!(
                    "source formula inventory (dc-ztvv): {error}"
                )));
            }
        };
        if let Some(trusted) = &trusted {
            let policy = trusted.policy(&sha256_hex(&fixture));
            if let Some(environment) = &mut inventory.environment {
                for (key, value) in &mut environment.settings {
                    match key.as_str() {
                        "comparison_policy" => *value = "trusted-evidence-code-inventory".into(),
                        "automation_security" => {
                            *value = if policy["vba"] == true { "1" } else { "3" }.into()
                        }
                        "enable_events" => *value = (policy["events"] == true).to_string(),
                        _ => {}
                    }
                }
            }
        }
        write(
            &request.out.join("inventory.record.json"),
            &inventory.encode().map_err(|e| refused(e.to_string()))?,
        )?;
        inventory
    };
    if request.inventory_only {
        println!(
            "xtask compare: source inventory only; {} formula cells; no evaluation or Excel observation",
            capture.formulas.len()
        );
        return Ok(());
    }
    let workbook_hash = sha256_hex(&fixture);
    let input_hash = if request.capture.is_some() {
        calc_oracle_excel::capture_source_sha256(&request.fixture, &workbook_hash)
            .map_err(|e| refused(format!("invalid capture inputs: {e}")))?
    } else {
        workbook_hash.clone()
    };
    let digest = format!("sha256:{input_hash}");
    if capture.source != digest {
        return Err(refused(format!(
            "the fixture {} has the content hash {digest} and the capture record's source is {}: the capture is not of these bytes",
            request.fixture.display(),
            capture.source
        )));
    }
    let numeric = request
        .target
        .clone()
        .map_or(NumericMode::Fast, NumericMode::Exact);
    let policy = VerdictPolicy {
        numeric_mode: numeric.clone(),
        evidence: None,
    };
    // The capture record's own consistency, before the workbook is opened: judged against no
    // results, every cell is missing, and whatever judge refuses in the record is refused here.
    judge(
        &capture,
        &ResultSet {
            case: capture.case.clone(),
            source: capture.source.clone(),
            run: RunIdentity {
                revision: 0,
                context: "capture-check".to_owned(),
            },
            results: Vec::new(),
        },
        &EvaluationRecord {
            case: capture.case.clone(),
            source: capture.source.clone(),
            evaluations: Vec::new(),
        },
        &policy,
    )
    .map_err(judge_failure)?;

    let name = request.fixture.file_name().and_then(|name| name.to_str());
    let saved_provenance = request
        .saved_excel
        .as_ref()
        .map(|path| {
            let bytes = read(path, "Excel-save provenance")?;
            let value: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| refused(e.to_string()))?;
            if value["format"] != "dnacalc-excel-saved-provenance"
                || value["version"] != 1
                || !value["packages"].is_object()
            {
                return Err(refused("invalid Excel-save provenance manifest".into()));
            }
            Ok((
                value["packages"][sha256_hex(&fixture)].clone(),
                sha256_hex(&bytes),
            ))
        })
        .transpose()?;
    // The name CELL gives is the name INDIRECT must know, so the name the file had wins over the
    // name it is stored under here.
    let saved_file = saved_provenance.as_ref().and_then(|(origin, _)| crate::compare_saved::file(origin));
    let name = saved_file.as_ref().map(|file| file.name.as_str()).or(name);
    let calculate = || {
        run_workbook_with_code(
            &fixture,
            name,
            Some(&request.fixture),
            &capture,
            numeric.clone(),
            request.minimize,
            saved_provenance.as_ref().map(|(origin, _)| origin),
            trusted.as_ref(),
            capture_digest.as_deref(),
        )
    };
    let mut run = calculate()?;
    // Project code may do more than calculate, so it runs once.
    if !request.lean && trusted.is_none() && run.workbook.is_none() {
        let other = as_the_application(&calculate)?;
        if let Some(cells) = differing(&run.results.results, &other.results.results) {
            return Err(refused(format!(
                "the workbook calculates otherwise when nothing watches its reads, as in the application: {cells}"
            )));
        }
    }
    let started = Instant::now();
    let report = judge(&capture, &run.results, &run.record, &policy).map_err(judge_failure)?;
    run.times.judge = started.elapsed();
    let triage = compare_triage::triage(
        &capture,
        &report,
        &run.dna,
        &run.retained,
        run.workbook.as_ref(),
        run.declared.as_deref(),
    );

    let run_member = json!({
        "revision": run.revision,
        "context": run.context,
        "numeric_mode": numeric_name(&numeric),
        "workbook_failure": run.workbook.as_ref().map(|failure| json!({
            "class": failure.class.name(),
            "key": failure.key,
            "message": failure.message,
        })),
        "declared_context_not_applied": run.declared,
        "wall_time_s": {
            "open": run.times.open.as_secs_f64(),
            "step": run.times.step.map(|d| d.as_secs_f64()),
            "project": run.times.project.map(|d| d.as_secs_f64()),
            "judge": run.times.judge.as_secs_f64(),
        },
        "evaluator_calls": run.record.evaluations.len(),
        "evaluations_kept_with_reads": run.retained.len(),
    });
    fs::create_dir_all(&request.out)
        .map_err(|e| refused(format!("cannot create {}: {e}", request.out.display())))?;
    if !request.lean {
        let evaluations = run
            .record
            .encode()
            .map_err(|e| refused(format!("the evaluation record cannot be written: {e}")))?;
        write(&request.out.join("report.json"), &report.encode())?;
        write(&request.out.join("evaluations.json"), &evaluations)?;
        write(
            &request.out.join("linked-inputs.json"),
            &serde_json::to_string_pretty(&run.linked_inputs).expect("input records serialize"),
        )?;
        write(
            &request.out.join("source-caches.json"),
            &serde_json::to_string_pretty(&run.source_caches).expect("source caches serialize"),
        )?;
    }
    let mut triage_json: serde_json::Value =
        serde_json::from_str(&triage.encode(&report, run_member))
            .map_err(|e| refused(format!("cannot encode triage: {e}")))?;
    let source_classes: HashMap<_, _> = run.source_caches["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|cell| {
            (
                (
                    cell["sheet"].as_str().unwrap_or(""),
                    cell["row"].as_u64(),
                    cell["column"].as_u64(),
                ),
                &cell["class"],
            )
        })
        .collect();
    if let Some(cells) = triage_json["cells"].as_array_mut() {
        for cell in cells {
            let key = (
                cell["sheet"].as_str().unwrap_or(""),
                cell["row"].as_u64(),
                cell["column"].as_u64(),
            );
            if let Some(class) = source_classes.get(&key) {
                cell["source_cache"] = (*class).clone();
            }
        }
    }
    if request.call_sites {
        let cells = triage_json["cells"].as_array().map_or(&[][..], Vec::as_slice);
        let (rows, counts) = crate::compare_site::trace_rows(
            cells,
            &request.fixture.display().to_string(),
            run.date1904,
        );
        write(&request.out.join("call-sites.jsonl"), &rows)?;
        triage_json["call_sites"] = counts;
    }
    triage_json["source_cache_counts"] = run.source_caches["counts"].clone();
    triage_json["trusted_code_sha256"] = json!(trusted.as_ref().map(|manifest| &manifest.digest));
    triage_json["execution_policy"] = trusted
        .as_ref()
        .map(|manifest| manifest.policy(&workbook_hash))
        .unwrap_or_else(|| json!({"route":"captured-policy-or-disabled-inventory"}));
    triage_json["saved_excel_provenance_sha256"] =
        json!(saved_provenance.as_ref().map(|(_, digest)| digest));
    let is_offender = |verdict: &str| matches!(
        crate::corpus_summary::bucket(verdict),
        crate::corpus_summary::Bucket::Mismatched | crate::corpus_summary::Bucket::Refused
    );
    let mut saved_offenders = None;
    if request.saved_excel.is_some() {
        let mut saved_counts = json!({"reference_cells":0,"matched":0,"mismatched":0,"refused":0,"failed_or_missing":capture.formulas.len(),"external_links":0,"circular_rule":0});
        let fallback = {
            let mut reference = capture.clone();
            reference.acquisition = calc_verdict::Acquisition::FileCacheReplay;
            reference.observations.clear();
            (
                reference,
                json!({"unavailable":"workbook admission failed"}),
            )
        };
        let (reference, info) = run.saved_reference.as_ref().unwrap_or(&fallback);
        let mut metadata = info.clone();
        {
            let mut saved_report =
                judge(reference, &run.results, &run.record, &policy).map_err(judge_failure)?;
            let mut counts = BTreeMap::<String, u64>::new();
            let referenced: std::collections::BTreeSet<_> =
                reference.observations.iter().map(|o| &o.cell).collect();
            let mut disagreements = 0;
            for cell in &saved_report.cells {
                let has_reference = referenced.contains(&cell.formula.cell);
                if has_reference
                    && matches!(cell.verdict, calc_verdict::Verdict::Mismatched { .. })
                {
                    disagreements += 1;
                }
                let bucket = if !has_reference {
                    "failed_or_missing"
                } else if cell.circular_rule {
                    "circular_rule"
                } else if cell.external_links {
                    "external_links"
                } else {
                    match &cell.verdict {
                        calc_verdict::Verdict::Matched { .. } => "matched",
                        calc_verdict::Verdict::Mismatched { .. } => "mismatched",
                        calc_verdict::Verdict::NotModeled { .. } => "refused",
                        _ => "failed_or_missing",
                    }
                };
                *counts.entry(bucket.into()).or_default() += 1;
            }
            for key in [
                "matched",
                "mismatched",
                "refused",
                "failed_or_missing",
                "external_links",
                "circular_rule",
            ] {
                saved_counts[key] = json!(counts.get(key).copied().unwrap_or(0));
            }
            saved_counts["reference_cells"] = json!(reference.observations.len());
            let context = match info["workbook_context"].as_str() {
                Some("unqualified") if saved_report.cells.iter().any(|cell| cell.external_links) => {
                    "external_links"
                }
                Some(context) => context,
                None => "unknown",
            };
            metadata["workbook_context"] = json!(context);
            triage_json["saved_excel_workbook_context"] = json!(context);
            for (class, _) in crate::compare_saved::WORKBOOK_CONTEXTS {
                // The disjoint verdict buckets above keep their previous meaning. This
                // breakdown also counts disagreements in the external-link or held-value bucket.
                let count = if class == context { disagreements } else { 0 };
                saved_counts[format!("disagreements_{class}")] = json!(count);
            }
            if request.lean {
                saved_report.cells.retain(|cell| is_offender(cell.verdict.name()));
                let mut saved: Value = serde_json::from_str(&saved_report.encode())
                    .map_err(|e| refused(format!("cannot encode saved offenders: {e}")))?;
                saved_offenders = Some(saved["cells"].take());
            } else {
                write(
                    &request.out.join("saved-excel.record.json"),
                    &reference.encode().map_err(|e| refused(e.to_string()))?,
                )?;
                write(
                    &request.out.join("saved-excel.report.json"),
                    &saved_report.encode(),
                )?;
            }
        }
        metadata["counts"] = saved_counts.clone();
        write(
            &request.out.join("saved-excel.json"),
            &serde_json::to_string_pretty(&metadata).expect("metadata serializes"),
        )?;
        triage_json["saved_excel_counts"] = saved_counts;
    }
    let compared = crate::corpus_summary::read_triage(&triage_json).map_err(refused)?;
    if request.lean {
        let mut full_cells = triage_json["cells"].take();
        let cells = full_cells.as_array_mut().expect("triage has cells");
        cells.retain(|cell| cell["verdict"].as_str().is_some_and(is_offender));
        let offenders = json!({
            "format": "dnacalc-comparison-offenders",
            "version": 1,
            "source": capture.source,
            "cells": full_cells,
            "saved_excel_cells": saved_offenders,
        });
        write(&request.out.join("offenders.json"), &offenders.to_string())?;
        triage_json
            .as_object_mut()
            .expect("triage is an object")
            .remove("cells");
        triage_json["format"] = json!("dnacalc-lean-triage");
        triage_json["counts"] = json!(compared.counts);
        triage_json["causes"] = json!(compared.causes.iter().collect::<Vec<_>>());
    }
    write(
        &request.out.join("triage.json"),
        &serde_json::to_string_pretty(&triage_json).expect("triage serializes"),
    )?;
    if request.minimize {
        crate::compare_minimize::write_cases(
            &request.out,
            &capture,
            &report,
            &run.retained,
            run.model.as_deref(),
            &numeric,
        )
        .map_err(refused)?;
    }

    let summary = json!({"format":"dnacalc-comparison-summary","version":1,"source":capture.source,
        "rule":"pass requires a calculated value equal to live Excel; every other inventoried formula fails",
        "counts":compared.counts.json(),"evaluation_records":run.record.evaluations.len()});
    write(
        &request.out.join("summary.json"),
        &serde_json::to_string_pretty(&summary).expect("summary serializes"),
    )?;
    let counts = &compared.counts;
    println!(
        "xtask compare: {}: formula cells {}; matched {}; fail {} (mismatched {}, refused {}, failed or missing {}, external caches {}, held caches {}, awaiting capture {}); pass rate {}",
        report.case,
        counts.formula_cells,
        counts.pass,
        counts.fail(),
        counts.mismatched,
        counts.refused,
        counts.failed_or_missing,
        counts.external_links,
        counts.circular_rule,
        counts.awaiting_capture,
        crate::corpus_summary::rate(counts.pass, counts.formula_cells)
    );
    let c = &report.counts;
    if c.external_links > 0 {
        println!(
            "xtask compare: {} calculated cells read another workbook's link caches ({} of them matched); the corpus summary counts those matches apart from passes",
            c.external_links, c.matched_external_links
        );
    }
    if c.circular_rule > 0 {
        println!(
            "xtask compare: {} cells hold the circular-reference rule's value with iteration off ({} of them matched); the corpus summary counts those matches apart from passes",
            c.circular_rule, c.matched_circular_rule
        );
    }
    if let Some(failure) = &run.workbook {
        println!(
            "xtask compare: {}; every inventory cell is classed {} with key {}",
            failure.message,
            failure.class.name(),
            failure.key
        );
    }
    if let Some(declared) = &run.declared {
        println!(
            "xtask compare: the package declares a context the run does not apply ({declared}); every calculated cell is classed context"
        );
    }
    for line in triage.summary(&report) {
        println!("xtask compare: {line}");
    }
    println!(
        "xtask compare: wall time: open {}, step {}, project {}, judge {}",
        seconds(Some(run.times.open)),
        seconds(run.times.step),
        seconds(run.times.project),
        seconds(Some(run.times.judge))
    );
    println!(
        "xtask compare: run at revision {} under {} with context {}; {} evaluator calls recorded",
        run.revision,
        numeric_name(&numeric),
        run.context,
        run.record.evaluations.len()
    );
    println!("xtask compare: verdict: {}", report.summary());
    let outputs = if request.lean {
        "offenders.json and lean triage.json"
    } else {
        "report.json, evaluations.json and triage.json"
    };
    println!("xtask compare: wrote {outputs} to {}", request.out.display());
    Ok(())
}

/// The command's exit code for `args`, after printing what it did or why it did not.
fn run_code(args: &[String]) -> u8 {
    let request = match parse_args(args) {
        Ok(request) => request,
        Err(e) => {
            eprintln!("xtask compare: {e}\n{USAGE}");
            return EXIT_USAGE;
        }
    };
    match compare(&request) {
        Ok(_) => 0,
        Err(failure) => {
            eprintln!("xtask compare: {}", failure.message);
            failure.code
        }
    }
}

pub fn run(args: &[String]) -> ExitCode {
    ExitCode::from(run_code(args))
}

/// The dc-kt3l cases' workbook generator, shared with the unit tests below.
#[cfg(test)]
#[path = "../../xtask/tests/acceptance/dc_kt3l_package.rs"]
mod test_package;

#[cfg(test)]
mod tests {
    /// A run's call-site setting does not outlive its scope on the thread.
    #[test]
    fn call_sites_setting_is_restored_when_a_run_ends() {
        assert!(!super::CALL_SITES.with(|on| on.get()));
        {
            let _outer = super::CallSitesScope::set(true);
            {
                let _inner = super::CallSitesScope::set(false);
                assert!(!super::CALL_SITES.with(|on| on.get()));
            }
            assert!(super::CALL_SITES.with(|on| on.get()));
        }
        assert!(!super::CALL_SITES.with(|on| on.get()));
    }

    /// dc-dnbcq.1: through the route the comparison runs (host, engine, evaluator), a traced run
    /// retains the nodes of a direct call, and the join proves its operands and result; a wrapper
    /// is left out with its reason.
    #[test]
    fn call_sites_join_a_direct_calls_operands_and_leave_a_wrapper_out() {
        let mut book = calc_host::HostSession::open(
            std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
            &calc_host::OpenPolicy::default(),
            calc_host::HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for (row, text) in [(1, "2"), (2, "10"), (3, "=POWER(A1,A2)"), (4, "=POWER(A1,A2)+1")] {
            assert!(
                book.dispatch(calc_host::SkinIntent::EnterCell {
                    at: calc_host::value::CellKey::new(sheet, row, 1).unwrap(),
                    text: text.into(),
                })
                .accepted()
            );
        }
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
        let mut fixture = Vec::new();
        calc_host::save(book.host(), &calc_host::SavePolicy::default(), &mut fixture).unwrap();
        let capture =
            crate::compare_inventory::source_record(&fixture, "call-site-control").unwrap();
        let _call_sites = super::CallSitesScope::set(true);
        let run = super::run_workbook(
            &fixture,
            None,
            None,
            &capture,
            calc_host::value::NumericMode::Fast,
            true,
        )
        .unwrap();
        let sites: std::collections::BTreeMap<u32, _> = run
            .retained
            .iter()
            .map(|(cell, kept)| {
                let published = run
                    .results
                    .results
                    .iter()
                    .find(|result| &result.cell == cell)
                    .and_then(|result| result.value.clone())
                    .expect("the cell calculated");
                (
                    cell.row(),
                    crate::compare_site::join(
                        kept.formula.as_deref().expect("a traced run keeps the stored text"),
                        &kept.nodes,
                        kept.nodes_truncated,
                        &kept.calls,
                        &published,
                    ),
                )
            })
            .collect();
        let direct = sites[&3].as_ref().expect("POWER(A1,A2) is a direct call");
        assert_eq!(direct.function, "POWER");
        assert_eq!(
            direct.operands.iter().map(|o| o.value.clone()).collect::<Vec<_>>(),
            vec![
                Some(calc_host::value::CalcValue::number(2.0)),
                Some(calc_host::value::CalcValue::number(10.0)),
            ]
        );
        assert_eq!(direct.result, calc_host::value::CalcValue::number(1024.0));
        assert!(sites[&4].as_ref().unwrap_err().contains("BinaryExpr"));
    }

    /// dc-aaml4: through the route the comparison runs, a spilled dynamic-array anchor joins its call by the array
    /// its spill shows (the value the verdict compares), so a mismatch in a spilled output gets a call site.
    #[test]
    fn call_sites_join_a_spilled_anchor_by_its_published_array() {
        let mut book = calc_host::HostSession::open(
            std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
            &calc_host::OpenPolicy::default(),
            calc_host::HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        let anchor = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::EnterCell { at: anchor, text: "=SEQUENCE(3)".into() }).accepted());
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
        let shown = super::spilled_array(book.host(), anchor).expect("the spill fills three cells");
        let mut fixture = Vec::new();
        calc_host::save(book.host(), &calc_host::SavePolicy::default(), &mut fixture).unwrap();
        let capture = crate::compare_inventory::source_record(&fixture, "spill-site-control").unwrap();
        let _call_sites = super::CallSitesScope::set(true);
        let run =
            super::run_workbook(&fixture, None, None, &capture, calc_host::value::NumericMode::Fast, true).unwrap();
        let kept = run.retained.values().next().expect("the anchor is retained");
        let site = crate::compare_site::join(
            kept.formula.as_deref().expect("a traced run keeps the stored text"),
            &kept.nodes,
            kept.nodes_truncated,
            &kept.calls,
            &shown,
        )
        .expect("a spilled anchor joins by the array it shows");
        assert_eq!(site.function, "SEQUENCE");
        assert_eq!(site.result, shown);
    }

    #[test]
    fn minimisation_retains_matching_producer_reads_without_changing_results() {
        let mut book = calc_host::HostSession::open(
            std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
            &calc_host::OpenPolicy::default(),
            calc_host::HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for (column, text) in [(1, "1"), (2, "=A1+1")] {
            assert!(
                book.dispatch(calc_host::SkinIntent::EnterCell {
                    at: calc_host::value::CellKey::new(sheet, 1, column).unwrap(),
                    text: text.into(),
                })
                .accepted()
            );
        }
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
        let mut fixture = Vec::new();
        calc_host::save(book.host(), &calc_host::SavePolicy::default(), &mut fixture).unwrap();
        let capture =
            crate::compare_inventory::source_record(&fixture, "matching-producer-control").unwrap();
        let ordinary = super::run_workbook(
            &fixture,
            None,
            None,
            &capture,
            calc_host::value::NumericMode::Fast,
            false,
        )
        .unwrap();
        let minimising = super::run_workbook(
            &fixture,
            None,
            None,
            &capture,
            calc_host::value::NumericMode::Fast,
            true,
        )
        .unwrap();
        assert!(ordinary.retained.is_empty());
        let retained = minimising.retained.values().next().unwrap();
        assert!(!retained.reads.is_empty());
        assert!(!retained.precedents.is_empty());
        assert_eq!(ordinary.results, minimising.results);
        assert_eq!(
            ordinary.record.encode().unwrap(),
            minimising.record.encode().unwrap()
        );
    }

    use super::*;

    #[test]
    fn dna_only_macro_disabled_run_calculates_chains_and_keeps_saved_reference_separate() {
        let bytes = include_bytes!(
            "../../../crates/calc-engine/tests/fixtures/excel-calc-probes/P08/observer-cold-off-01.xlsm"
        );
        let capture =
            crate::compare_inventory::source_record(bytes, "observer-cold-off-01.xlsm").unwrap();
        assert_eq!(
            capture_setting(&capture, "comparison_policy"),
            Some("opened-with-macros-disabled")
        );
        let origin = json!({"application":"Microsoft Excel","app_version":"16.0300",
            "file_version":{"appName":"xl","lastEdited":"7","lowestEdited":"7","rupBuild":"30527","codeName":"{82680DD9-3F13-7979-5B5F-3D2375947C00}"},
            "evidence":{"record":"P08/saved-caches.json"}});
        let run = run_workbook_with_saved(
            bytes,
            Some("observer-cold-off-01.xlsm"),
            None,
            &capture,
            NumericMode::Fast,
            false,
            Some(&origin),
        )
        .unwrap();
        assert!(run.workbook.is_none());
        let live = judge(
            &capture,
            &run.results,
            &run.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        assert_eq!(live.counts.denominator, 2003);
        assert_eq!(live.counts.matched, 0);
        let (saved, _) = run.saved_reference.as_ref().unwrap();
        let report = judge(saved, &run.results, &run.record, &VerdictPolicy::default()).unwrap();
        assert_eq!(report.counts.matched, 2000);
        assert_eq!(report.counts.not_modeled, 3);
        assert_eq!(report.counts.strict_certified, 0);
        assert!(
            saved
                .observations
                .iter()
                .all(|o| matches!(o.observation, Observation::ExcelSavedCache(_)))
        );
        let host = HostState::open(
            Arc::new(MemorySource::new(bytes.to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(
            crate::compare_saved::reference(bytes, &host, &capture, None)
                .unwrap()
                .0
                .observations
                .is_empty()
        );
        let mut wrong = origin.clone();
        wrong["app_version"] = json!("wrong");
        assert!(
            crate::compare_saved::reference(bytes, &host, &capture, Some(&wrong))
                .unwrap()
                .0
                .observations
                .is_empty()
        );
    }

    #[test]
    fn saved_reference_excludes_volatile_names_lazy_calls_dirty_readers_and_spill_children() {
        // Authored control of the reader's exclusions, not new Excel evidence.
        let base = include_bytes!(
            "../../../crates/calc-engine/tests/fixtures/excel-calc-probes/P08/observer-cold-off-01.xlsm"
        );
        let parts = crate::oracle_cases::package_parts(base).unwrap();
        let workbook = String::from_utf8(parts["xl/workbook.xml"].clone()).unwrap()
            .replace("<calcPr", "<definedNames><definedName name=\"Pulse\">RAND()</definedName></definedNames><calcPr");
        let sheet = br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1">
            <c r="A1"><f>RAND()</f><v>0.5</v></c><c r="B1"><f>A1+1</f><v>1.5</v></c>
            <c r="C1"><f>Pulse+1</f><v>1.5</v></c><c r="D1"><f>IF(FALSE,RAND(),7)</f><v>7</v></c>
            <c r="E1"><f>1+1</f><v>2</v></c><c r="F1"><f ca="1">1+1</f><v>2</v></c>
            <c r="G1"><f>F1+1</f><v>3</v></c>
            <c r="H1" t="e" vm="1"><f>1+"x"</f><v>#VALUE!</v></c>
            <c r="J1" cm="1"><f t="array" ref="J1:J2">_xlfn.SEQUENCE(2,1,RAND())</f><v>0.5</v></c>
            <c r="K1"><f>J2+1</f><v>2.5</v></c></row><row r="2"><c r="J2"><v>1.5</v></c></row>
            </sheetData></worksheet>"#;
        let bytes = crate::oracle_cases::replace_package_parts(
            base,
            &BTreeMap::from([
                ("xl/workbook.xml".into(), workbook.into_bytes()),
                ("xl/worksheets/sheet1.xml".into(), sheet.to_vec()),
            ]),
        )
        .unwrap();
        let capture =
            crate::compare_inventory::source_record(&bytes, "authored-reader-control.xlsm")
                .unwrap();
        let origin = json!({"application":"Microsoft Excel","app_version":"16.0300",
            "file_version":{"appName":"xl","lastEdited":"7","lowestEdited":"7","rupBuild":"30527","codeName":"{82680DD9-3F13-7979-5B5F-3D2375947C00}"},"evidence":{"control":"authored test, not Excel provenance"}});
        let run = run_workbook_with_saved(
            &bytes,
            None,
            None,
            &capture,
            NumericMode::Fast,
            false,
            Some(&origin),
        )
        .unwrap();
        assert!(run.workbook.is_none());
        let (reference, _) = run.saved_reference.unwrap();
        assert_eq!(
            reference
                .observations
                .iter()
                .map(|o| o.cell.a1())
                .collect::<Vec<_>>(),
            ["E1"]
        );
        let report = judge(
            &reference,
            &run.results,
            &run.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        assert_eq!(report.counts.matched, 1);
    }

    #[test]
    fn saved_reference_reads_the_clock_from_the_saved_now_and_keeps_its_readers() {
        // Authored control of the reader, not new Excel evidence.
        let base = include_bytes!(
            "../../../crates/calc-engine/tests/fixtures/excel-calc-probes/P08/observer-cold-off-01.xlsm"
        );
        let run = |now: &str| {
            let sheet = format!(
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1">
            <c r="A1"><f ca="1">NOW()</f><v>{now}</v></c><c r="B1"><f ca="1">TODAY()+1</f><v>46001</v></c>
            <c r="C1"><f>YEAR(B1)</f><v>2025</v></c><c r="D1"><f ca="1">OFFSET(C1,0,0)</f><v>2025</v></c>
            <c r="E1"><f ca="1">RAND()</f><v>0.5</v></c><c r="F1"><f ca="1">TODAY()</f><v>46000</v></c></row></sheetData></worksheet>"#
            );
            let bytes = crate::oracle_cases::replace_package_parts(
                base,
                &BTreeMap::from([("xl/worksheets/sheet1.xml".into(), sheet.into_bytes())]),
            )
            .unwrap();
            let capture =
                crate::compare_inventory::source_record(&bytes, "authored-clock-control.xlsm")
                    .unwrap();
            let origin = json!({"application":"Microsoft Excel","app_version":"16.0300","culture":"de-DE",
                "file_version":{"appName":"xl","lastEdited":"7","lowestEdited":"7","rupBuild":"30527","codeName":"{82680DD9-3F13-7979-5B5F-3D2375947C00}"},"evidence":{"control":"authored test, not Excel provenance"}});
            let run = run_workbook_with_saved(
                &bytes,
                None,
                None,
                &capture,
                NumericMode::Fast,
                false,
                Some(&origin),
            )
            .unwrap();
            let (reference, info) = run.saved_reference.as_ref().unwrap();
            assert_eq!(info["culture"], "de-DE");
            let report = judge(
                reference,
                &run.results,
                &run.record,
                &VerdictPolicy::default(),
            )
            .unwrap();
            let seen = reference
                .observations
                .iter()
                .filter(|o| o.cell.sheet() == capture.formulas[0].cell.sheet())
                .map(|o| o.cell.a1())
                .collect::<Vec<_>>();
            (seen, report.counts.mismatched, info["clock"].clone())
        };
        let (seen, mismatched, clock) = run("46000.25");
        assert_eq!(seen, ["A1", "B1", "C1", "D1", "F1"]);
        assert_eq!((mismatched, clock), (0, json!(46000.25)));
        // NOW and TODAY saved in different calculations tell no clock.
        assert_eq!(run("45999.25").2, serde_json::Value::Null);
    }

    #[test]
    fn unavailable_saved_xml_metadata_preserves_the_application_results() {
        let bytes = include_bytes!("../../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsb");
        let capture = crate::compare_inventory::source_record(bytes, "features.xlsb").unwrap();
        let ordinary = run_workbook(bytes, None, None, &capture, NumericMode::Fast, false).unwrap();
        let optional = run_workbook_with_saved(
            bytes,
            None,
            None,
            &capture,
            NumericMode::Fast,
            false,
            Some(&json!({})),
        )
        .unwrap();
        assert!(optional.workbook.is_none());
        assert_eq!(optional.results, ordinary.results);
        assert_eq!(
            optional.record.encode().unwrap(),
            ordinary.record.encode().unwrap()
        );
        let (reference, info) = optional.saved_reference.unwrap();
        assert!(reference.observations.is_empty());
        assert!(info["unavailable"].is_string());
    }

    #[test]
    fn one_cell_array_proof_follows_the_retained_host_publication() {
        let bytes =
            include_bytes!("../../../crates/calc-func/tests/fixtures/fn2_questions/oracle.xlsx");
        let capture = CaptureRecord::decode(include_bytes!(
            "../../../crates/calc-func/tests/captures/fn2_questions/oracle.capture.json"
        ))
        .unwrap();
        let run = run_workbook(
            bytes,
            Some("oracle.xlsx"),
            None,
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        let report = judge(
            &capture,
            &run.results,
            &run.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        assert_eq!(report.evaluation_record_version, 2);
        let mut checked = 0;
        for cell in &report.cells {
            if !["fn2_q013", "fn2_q014"].contains(&cell.formula.cell.sheet()) {
                continue;
            }
            let evaluated = run
                .record
                .evaluations
                .iter()
                .find(|e| e.evaluation.cell == cell.formula.cell)
                .unwrap();
            let array = evaluated.returned.as_ref().unwrap().as_array().unwrap();
            assert_eq!(array.cell_count(), 1);
            let published = run
                .results
                .results
                .iter()
                .find(|r| r.cell == cell.formula.cell)
                .unwrap()
                .value
                .as_ref()
                .unwrap();
            assert!(published.as_array().is_none());
            assert_eq!(array.get(0, 0), Some(published));
            assert!(matches!(
                cell.verdict,
                calc_verdict::Verdict::Matched { .. }
            ));
            checked += 1;
        }
        assert_eq!(checked, 2);
    }

    #[test]
    fn zero_and_empty_spill_elements_are_proven_on_the_workbook_route() {
        let cases: [(&[u8], &[u8], &[usize]); 2] = [
            (
                include_bytes!("../../../tests/corpus-examples/formulas/tocol-scan-different/example.xlsx"),
                include_bytes!("../../../tests/corpus-examples/formulas/tocol-scan-different/oracle.capture.json"),
                &[3, 4],
            ),
            (
                include_bytes!("../../../tests/corpus-examples/formulas/unique-explicit-empty/example.xlsx"),
                include_bytes!("../../../tests/corpus-examples/formulas/unique-explicit-empty/oracle.capture.json"),
                &[3],
            ),
        ];
        for (bytes, captured, zero_indices) in cases {
            let capture = CaptureRecord::decode(captured).unwrap();
            let run = run_workbook(bytes, None, None, &capture, NumericMode::Fast, false).unwrap();
            assert_eq!(run.record.evaluations.len(), 1);
            let returned = run.record.evaluations[0]
                .returned
                .as_ref()
                .unwrap()
                .as_array()
                .unwrap();
            let published = run.results.results[0]
                .value
                .as_ref()
                .unwrap()
                .as_array()
                .unwrap();
            assert_eq!(returned.shape(), published.shape());
            let actual_empty: Vec<_> = returned
                .iter_row_major()
                .enumerate()
                .filter_map(|(i, value)| value.is_empty().then_some(i))
                .collect();
            // The returned array keeps its blanks; the cells show them as 0.
            assert_eq!(actual_empty, zero_indices);
            let mut cells: Vec<_> = published.iter_row_major().cloned().collect();
            for &i in zero_indices {
                assert_eq!(cells[i].as_number().unwrap().to_bits(), 0.0_f64.to_bits());
            }

            let policy = VerdictPolicy::default();
            let report = judge(&capture, &run.results, &run.record, &policy).unwrap();
            assert_eq!(report.evaluation_record_version, 2);
            assert_eq!(report.counts.denominator, 1);
            assert_eq!(report.counts.matched, 1, "{}", capture.case);
            assert_eq!(report.counts.unproven, 0);
            assert_eq!(report.counts.calculated_without_value_check, 0);

            cells[zero_indices[0]] = CalcValue::number(1.0);
            let mut wrong = run.results.clone();
            wrong.results[0].value = Some(CalcValue::array(
                CalcArray::new(published.shape(), cells).unwrap(),
            ));
            let report = judge(&capture, &wrong, &run.record, &policy).unwrap();
            assert_eq!(report.counts.unproven, 1);
        }
    }

    #[test]
    fn refused_excel_entries_are_agreed_rejections_and_their_observers_read_a_blank() {
        let bytes =
            include_bytes!("../../../crates/calc-func/tests/fixtures/fn2_questions/oracle.xlsx");
        let capture = CaptureRecord::decode(include_bytes!(
            "../../../crates/calc-func/tests/captures/fn2_questions/oracle.capture.json"
        ))
        .unwrap();
        let run = run_workbook(
            bytes,
            Some("oracle.xlsx"),
            None,
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        let report = judge(
            &capture,
            &run.results,
            &run.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        // dc-mx3x: Excel refused each of these entries and so does the run; the loader leaves each
        // without input, as Excel's cell holds nothing, so the observers, which Excel took, read a
        // blank cell and match Excel's values and spill shapes.
        let sources = [
            "fn2_q123", "fn2_q124", "fn2_q125", "fn2_q184", "fn2_q185", "fn2_q196", "fn2_q197",
        ];
        let mut checked = (0, 0);
        for cell in &report.cells {
            let sheet = cell.formula.cell.sheet();
            if sources.contains(&sheet) {
                assert!(
                    matches!(cell.verdict, calc_verdict::Verdict::AgreedRejection { .. }),
                    "{sheet}: {:?}",
                    cell.verdict
                );
                checked.0 += 1;
            } else if sources.contains(&sheet.replace("_o", "_q").as_str()) {
                assert!(
                    matches!(cell.verdict, calc_verdict::Verdict::Matched { .. }),
                    "{sheet}: {:?}",
                    cell.verdict
                );
                checked.1 += 1;
            }
        }
        assert_eq!(checked, (7, 21));
        assert_eq!(report.counts.agreed_rejection, 7);
    }

    #[test]
    fn trusted_file_project_uses_the_application_route_without_inventing_observations() {
        let bytes =
            include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let dir = std::env::temp_dir().join(format!("xtask-trusted-code-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let fixture = dir.join("local.xlsm");
        fs::write(&fixture, bytes).unwrap();
        let manifest = dir.join("trusted.json");
        fs::write(&manifest,serde_json::to_vec(&json!({"format":"dnacalc-trusted-evidence-code","version":1,
            "workbooks":{sha256_hex(bytes):{"vba":true,"events":false,"xlls":[],"evidence":"authored test control"}}})).unwrap()).unwrap();
        let trusted = crate::trusted_code::Manifest::read(&manifest, None).unwrap();
        let mut capture = crate::compare_inventory::source_record(bytes, "local.xlsm").unwrap();
        let disabled = run_workbook(
            bytes,
            Some("local.xlsm"),
            None,
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        let enabled = run_workbook_with_code(
            bytes,
            Some("local.xlsm"),
            None,
            &capture,
            NumericMode::Fast,
            false,
            None,
            Some(&trusted),
            None,
        )
        .unwrap();
        assert!(enabled.workbook.is_none());
        let b1 = |run: &Run| {
            run.results
                .results
                .iter()
                .find(|r| r.cell.sheet() == "Cases" && r.cell.a1() == "B1")
                .unwrap()
                .clone()
        };
        assert!(matches!(
            b1(&disabled).provenance,
            Provenance::NotModeled { .. }
        ));
        assert_eq!(b1(&enabled).value.unwrap().as_number(), Some(102.));
        let report = judge(
            &capture,
            &enabled.results,
            &enabled.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        assert_eq!(report.counts.matched, 0);
        assert!(report.counts.calculated > 0);
        compare(&Request {
            fixture,
            capture: None,
            saved_excel: None,
            trusted_code: Some(manifest.clone()),
            trusted_code_sha256: Some(trusted.digest.clone()),
            minimize: false,
            call_sites: false,
            inventory_only: false,
            lean: false,
            out: dir.join("out"),
            target: None,
        })
        .unwrap();
        let triage: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("out/triage.json")).unwrap()).unwrap();
        assert_eq!(triage["trusted_code_sha256"], trusted.digest);
        assert_eq!(triage["execution_policy"]["vba"], true);
        // Synthetic policy guard: this is not a new Excel observation or a scored pass.
        capture.observations.push(calc_verdict::CellObservation {
            cell: capture.formulas[0].cell.clone(),
            observation: Observation::ExcelRaw(CalcValue::number(102.)),
        });
        let blocked = run_workbook_with_code(
            bytes,
            None,
            None,
            &capture,
            NumericMode::Fast,
            false,
            None,
            Some(&trusted),
            None,
        )
        .unwrap();
        assert_eq!(
            blocked.workbook.unwrap().key,
            "TrustedCodePolicy:dc-ztvv.13"
        );
        assert!(blocked.record.evaluations.is_empty());
        assert!(crate::trusted_code::Manifest::read(&manifest, Some(&"0".repeat(64))).is_err());
    }

    /// `DNACALC_TRUST_ALL_MACROS=1` runs a workbook file's project with no manifest entry, for a
    /// DNA-only run and for a capture whose Excel ran with macros enabled; a capture taken with
    /// macros disabled still compares with the project held (dc-15dk).
    #[test]
    fn the_trust_all_variable_runs_a_file_project_without_a_manifest_entry() {
        let bytes =
            include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let mut capture = crate::compare_inventory::source_record(bytes, "local.xlsm").unwrap();
        let request = Request {
            fixture: PathBuf::new(),
            capture: None,
            saved_excel: None,
            trusted_code: None,
            trusted_code_sha256: None,
            minimize: false,
            call_sites: false,
            inventory_only: false,
            lean: false,
            out: PathBuf::new(),
            target: None,
        };
        assert!(trusted_manifest(&request, None).unwrap().is_none());
        assert!(trusted_manifest(&request, Some("0")).unwrap().is_none());
        let trust = trusted_manifest(&request, Some("1")).unwrap().unwrap();
        assert_eq!(trust.policy(&sha256_hex(bytes))["route"], "trust-all-macros");
        let b1 = |run: &Run| {
            run.results
                .results
                .iter()
                .find(|r| r.cell.sheet() == "Cases" && r.cell.a1() == "B1")
                .unwrap()
                .clone()
        };
        let run = |capture: &CaptureRecord, trust: Option<&crate::trusted_code::Manifest>| {
            run_workbook_with_code(
                bytes,
                Some("local.xlsm"),
                None,
                capture,
                NumericMode::Fast,
                false,
                None,
                trust,
                None,
            )
            .unwrap()
        };
        // No capture observations: the project runs.
        assert_eq!(b1(&run(&capture, Some(&trust))).value.unwrap().as_number(), Some(102.));
        // A capture whose Excel ran with macros disabled: the project stays held, as it does
        // without the variable.
        capture.environment = Some(calc_verdict::ExcelEnvironment {
            target: NumericTargetId::new("test", "test", "test", "test").unwrap(),
            settings: vec![("automation_security".into(), "3".into())],
        });
        capture.observations.push(calc_verdict::CellObservation {
            cell: capture.formulas[0].cell.clone(),
            observation: Observation::ExcelRaw(CalcValue::number(102.)),
        });
        let held = run(&capture, Some(&trust));
        assert!(held.workbook.is_none());
        assert!(matches!(b1(&held).provenance, Provenance::NotModeled { .. }));
    }

    #[test]
    fn captured_macro_policy_controls_file_execution_and_event_admission() {
        let bytes =
            include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let mut capture = CaptureRecord::decode(br#"{"format":"dnacalc-capture-record","version":1,"case":"vba-policy-control","source":"sha256:00","acquisition":{"kind":"file_cache_replay"},"environment":null,"sheets":[{"name":"Cases","visibility":"visible"}],"formulas":[{"sheet":"Cases","row":1,"column":2,"kind":"ordinary"}],"observations":[]}"#).unwrap();
        let unknown = run_workbook(
            bytes,
            Some("local.xlsm"),
            None,
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        assert_eq!(unknown.workbook.as_ref().unwrap().class, Class::Context);
        assert!(unknown.record.evaluations.is_empty());
        capture.environment = Some(calc_verdict::ExcelEnvironment {
            target: NumericTargetId::new("test", "test", "test", "test").unwrap(),
            settings: vec![("automation_security".into(), "3".into())],
        });
        let disabled = run_workbook(
            bytes,
            Some("local.xlsm"),
            None,
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        assert!(matches!(
            disabled.results.results[0].provenance,
            Provenance::NotModeled { .. }
        ));
        // A capture whose Excel ran the project (AutomationSecurity 1) is refused without the
        // trusted-code manifest, events or not: the file's project never runs (dc-0f1k.22).
        let dir = std::env::temp_dir().join(format!("xtask-untrusted-vba-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for enabled in [false, true] {
            capture.environment.as_mut().unwrap().settings = vec![
                ("automation_security".into(), "1".into()),
                ("enable_events".into(), enabled.to_string()),
            ];
            let refused = run_workbook(
                bytes,
                Some("local.xlsm"),
                None,
                &capture,
                NumericMode::Fast,
                false,
            )
            .unwrap();
            let failure = refused.workbook.as_ref().expect("refused before evaluation");
            assert_eq!(failure.key, "TrustedCodePolicy:dc-0f1k.22");
            assert_eq!(failure.class, Class::Context);
            assert!(refused.record.evaluations.is_empty());
            // A manifest that lists other bytes grants nothing: the project is held, not run.
            let other = dir.join(format!("other-{enabled}.json"));
            fs::write(&other, serde_json::to_vec(&json!({"format":"dnacalc-trusted-evidence-code","version":1,
                "workbooks":{"0".repeat(64):{"vba":true,"events":enabled,"xlls":[],"evidence":"authored test control"}}})).unwrap()).unwrap();
            let other = crate::trusted_code::Manifest::read(&other, None).unwrap();
            let unlisted = run_workbook_with_code(
                bytes,
                Some("local.xlsm"),
                None,
                &capture,
                NumericMode::Fast,
                false,
                None,
                Some(&other),
                None,
            )
            .unwrap();
            assert!(matches!(
                unlisted.results.results[0].provenance,
                Provenance::NotModeled { .. }
            ));
            // The explicit route: the manifest lists these exact bytes with the project enabled.
            let manifest = dir.join(format!("trusted-{enabled}.json"));
            fs::write(&manifest, serde_json::to_vec(&json!({"format":"dnacalc-trusted-evidence-code","version":1,
                "workbooks":{sha256_hex(bytes):{"vba":true,"events":enabled,"xlls":[],"evidence":"authored test control"}}})).unwrap()).unwrap();
            let trusted = crate::trusted_code::Manifest::read(&manifest, None).unwrap();
            let admitted = run_workbook_with_code(
                bytes,
                Some("local.xlsm"),
                None,
                &capture,
                NumericMode::Fast,
                false,
                None,
                Some(&trusted),
                None,
            )
            .unwrap();
            assert!(admitted.workbook.is_none());
            assert!(matches!(
                admitted.results.results[0].provenance,
                Provenance::Calculated { .. }
            ));
            assert_eq!(
                admitted.results.results[0]
                    .value
                    .as_ref()
                    .unwrap()
                    .as_number(),
                Some(102.)
            );
        }
        let host = HostState::open(
            Arc::new(MemorySource::new(bytes.to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        capture.environment.as_mut().unwrap().settings.pop();
        capture.environment.as_mut().unwrap().settings.pop();
        assert_eq!(
            refuse_untrusted_vba(&host, &capture).err().unwrap().key,
            "VbaPolicy:dc-snz.15"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The harness runs a workbook file's own VBA project only through the trusted-code manifest
    /// (dc-0f1k.22): `trusted_code.rs` is the one source file that uses calc-host-vba (so the one
    /// that can make a project grant or reach a file-project route), and the grant it makes is the
    /// manifest's.
    #[test]
    fn only_the_trusted_code_manifest_grants_a_file_project() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![src.clone()];
        let mut granting = Vec::new();
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            // Any use of the crate counts, however it is imported (the name is split here so that
            // this file does not count itself).
            if text.contains(concat!("calc_host", "_vba")) {
                granting.push(path.strip_prefix(&src).unwrap().to_string_lossy().into_owned());
                if path.file_name().is_some_and(|n| n == "trusted_code.rs") {
                    assert!(!text.contains("ProjectGrant::person_enabled"));
                    assert_eq!(text.matches("ProjectGrant::evidence_manifest").count(), 1);
                }
            }
        }
        assert_eq!(granting, ["trusted_code.rs"]);
    }

    /// Native-only: resolves actual linked package files through the comparison route.
    #[test]
    fn dc_ylr_available_source_is_calculated_and_missing_source_stays_qualified() {
        use calc_host::{HostSession, SheetChange, SkinIntent, WorkbookCommand};
        let dir = std::env::temp_dir().join(format!("xtask-linked-source-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Relocate every path alternative in this test copy. The measured
        // formulas, inputs and expected values stay unchanged; an original
        // absolute source left on the machine must not satisfy the missing case.
        let fixture = crate::oracle_cases::replace_package_parts(
            include_bytes!("../../../crates/calc-host/tests/fixtures/dc_ylr/oracle.xlsx"),
            &std::collections::BTreeMap::from([(
                "xl/externalLinks/_rels/externalLink1.xml.rels".into(),
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath" Target="ylr-source.xlsx" TargetMode="External"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath" Target="ylr-source.xlsx" TargetMode="External"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath" Target="ylr-source.xlsx" TargetMode="External"/></Relationships>"#.to_vec(),
            )]),
        )
        .unwrap();
        let fixture = fixture.as_slice();
        let path = dir.join("oracle.xlsx");
        fs::write(&path, fixture).unwrap();
        // Original source inputs, from make-dc-ylr-oracle.ps1:79-84. No expected
        // destination answer or imported source formula cache is used as an input.
        let mut source = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Manual),
                ..HostOptions::default()
            },
        )
        .unwrap();
        let sheet = source.host().sheets()[0].id();
        for (row, column, text) in [
            (1, 1, "1"),
            (2, 1, "2"),
            (3, 1, "3"),
            (1, 2, "x"),
            (2, 2, "TRUE"),
            (3, 2, "=NA()"),
            (1, 4, "=A1*10"),
        ] {
            assert!(
                source
                    .dispatch(SkinIntent::EnterCell {
                        at: CellKey::new(sheet, row, column).unwrap(),
                        text: text.into()
                    })
                    .accepted()
            );
        }
        assert!(
            source
                .dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
                    sheet: None,
                    change: SheetChange::Add {
                        name: "My Sheet".into()
                    }
                }))
                .accepted()
        );
        let other = source
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == "My Sheet")
            .unwrap()
            .id();
        assert!(
            source
                .dispatch(SkinIntent::EnterCell {
                    at: CellKey::new(other, 1, 1).unwrap(),
                    text: "10".into()
                })
                .accepted()
        );
        let mut bytes = Vec::new();
        source
            .prepare_save(&calc_host::SavePolicy::default())
            .unwrap()
            .write(&mut bytes)
            .unwrap();
        let source_path = dir.join("ylr-source.xlsx");
        fs::write(&source_path, bytes).unwrap();
        let capture = CaptureRecord::decode(include_bytes!(
            "../../../crates/calc-host/tests/captures/dc_ylr/oracle.capture.json"
        ))
        .unwrap();
        let run = run_workbook(
            fixture,
            Some("oracle.xlsx"),
            Some(&path),
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        assert!(run.workbook.is_none());
        let report = judge(
            &capture,
            &run.results,
            &run.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        assert_eq!(report.counts.denominator, 74);
        assert_eq!(report.counts.matched, 74, "{}", report.summary());
        assert_eq!(report.counts.external_links, 0);
        let canonical_source = source_path.canonicalize().unwrap();
        assert!(run.linked_inputs.iter().any(|record| {
            record.get("sha256").is_some()
                && record
                    .get("source")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|source| Path::new(source) == canonical_source)
        }));
        fs::remove_file(source_path).unwrap();
        let run = run_workbook(
            fixture,
            Some("oracle.xlsx"),
            Some(&path),
            &capture,
            NumericMode::Fast,
            false,
        )
        .unwrap();
        let report = judge(
            &capture,
            &run.results,
            &run.record,
            &VerdictPolicy::default(),
        )
        .unwrap();
        assert_eq!(report.counts.external_links, 73);
        assert!(
            run.linked_inputs
                .iter()
                .all(|record| record.get("sha256").is_none())
        );
        assert_eq!(
            report.counts.matched - report.counts.matched_external_links,
            1
        );
    }

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// A host opened on the dc-kt3l cases' workbook, and the key of its cell `Calc!<row,column>`.
    fn opened() -> (HostState, impl Fn(u32, u32) -> CellKey) {
        let source: Arc<dyn PackageRead> =
            Arc::new(MemorySource::new(super::test_package::workbook()));
        let host = HostState::open(source, &OpenPolicy::default(), HostOptions::default())
            .expect("the dc-kt3l workbook opens");
        let calc = host
            .sheets()
            .iter()
            .find(|sheet| sheet.name().text().to_string_lossy() == "Calc")
            .expect("the workbook has a sheet Calc")
            .id();
        (host, move |row, column| {
            CellKey::new(calc, row, column).unwrap()
        })
    }

    /// The instrument, stopping the recalculation at the first read after an evaluation's calls
    /// and reads were retained, and saying what it held then.
    struct Stopping<'c> {
        inner: Instrument<'c>,
        held_when_stopped: Option<(usize, usize)>,
    }

    impl ReadObserver for Stopping<'_> {
        fn observe(
            &mut self,
            formula: CellKey,
            area: GridArea,
            offset: u64,
            run: CellRun<'_>,
        ) -> ControlFlow<()> {
            if !self.inner.retained.is_empty() {
                self.held_when_stopped =
                    Some((self.inner.evaluations.len(), self.inner.retained.len()));
                return ControlFlow::Break(());
            }
            self.inner.observe(formula, area, offset, run)
        }

        fn called(&mut self, formula: CellKey, call: ExecutedCall) {
            self.inner.called(formula, call);
        }

        fn evaluated(&mut self, evaluation: ObservedEvaluation<'_>) {
            self.inner.evaluated(evaluation);
        }
    }

    impl Recorder for Stopping<'_> {
        fn drop_all(&mut self) {
            self.inner.drop_all();
        }
    }

    /// A recalculation that fails after evaluations were recorded (the observer stops it at a
    /// read, `RecalcFailure::ReadFailed`, through the public `calc_host::step`) drops every
    /// evaluation and every retained call and read, and is the run's engine failure.
    #[test]
    fn a_recalculation_failing_after_evaluations_drops_them() {
        let (mut host, at) = opened();
        // Calc!A1's expectation differs from the 7.75 it calculates, so its calls and reads are
        // retained before the stop.
        let wrong = CalcValue::number(7.0);
        let mut expected = HashMap::new();
        expected.insert(at(1, 1), &wrong);
        let mut recorder = Stopping {
            inner: Instrument::new(expected),
            held_when_stopped: None,
        };
        let failure = recalculate(&mut host, &mut recorder);
        let (evaluations, retained) = recorder
            .held_when_stopped
            .expect("the observer stopped the recalculation");
        assert!(
            evaluations >= 1 && retained == 1,
            "held {evaluations} evaluations and {retained} retained when stopped"
        );
        let failure = failure.expect("the stopped recalculation is the run's failure");
        assert_eq!(
            (failure.class, failure.key.as_str()),
            (Class::Engine, "Failed:ReadFailed")
        );
        assert!(
            failure
                .message
                .starts_with("the recalculation did not complete: the recalculation failed"),
            "{}",
            failure.message
        );
        assert!(recorder.inner.evaluations.is_empty());
        assert!(recorder.inner.retained.is_empty());
        // The same workbook recalculated without the stop publishes and keeps its evaluations.
        let (mut host, at) = opened();
        let mut expected = HashMap::new();
        expected.insert(at(1, 1), &wrong);
        let mut instrument = Instrument::new(expected);
        assert_eq!(recalculate(&mut host, &mut instrument), None);
        // The workbook is macro-enabled, so Calc!B1's call of a name no function holds is refused
        // and never compiled; the other four formulas evaluate once, B2 stopping at B1.
        let mut cells: Vec<CellKey> = instrument.evaluations.iter().map(|seen| seen.at).collect();
        cells.sort();
        assert_eq!(cells, [at(1, 1), at(2, 1), at(2, 2), at(3, 1)]);
        assert_eq!(instrument.retained.len(), 1);
    }

    /// A host that applies iterative calculation is named with its iteration count and maximum
    /// change (L3); one that does not is named by the fingerprint without iteration.
    #[test]
    fn an_iterating_context_is_named_with_its_limits() {
        let mut applied = RecalcContext {
            date1904: false,
            iteration: true,
            max_iterations: 50,
            max_change_bits: 0.01f64.to_bits(),
            precision_as_displayed: false,
            numeric: NumericMode::Fast,
        };
        assert_eq!(
            run_context(&applied),
            format!(
                "excel-calc-context/1;date1904=false;iteration=true;max_iterations=50;max_change={:016x};precision_as_displayed=false",
                0.01f64.to_bits()
            )
        );
        applied.iteration = false;
        applied.date1904 = true;
        assert_eq!(
            run_context(&applied),
            "excel-calc-context/1;date1904=true;iteration=false;max_iterations=100;max_change=3f50624dd2f1a9fc;precision_as_displayed=false"
        );
    }

    /// The package's declared date system is a context key only for a version 1 capture and only
    /// when the run does not apply it.
    #[test]
    fn a_declared_date_system_is_keyed_for_a_version_1_capture() {
        let applied = RecalcContext {
            date1904: false,
            iteration: false,
            max_iterations: 100,
            max_change_bits: 0.001f64.to_bits(),
            precision_as_displayed: false,
            numeric: NumericMode::Fast,
        };
        let mut capture = CaptureRecord::decode(
            br#"{"format": "dnacalc-capture-record", "version": 1, "case": "k", "source": "sha256:00", "acquisition": {"kind": "file_cache_replay"}, "environment": null, "sheets": [{"name": "S", "visibility": "visible"}], "formulas": [{"sheet": "S", "row": 1, "column": 1, "kind": "ordinary"}], "observations": []}"#,
        )
        .unwrap();
        assert_eq!(
            declared_key(&capture, true, &applied).as_deref(),
            Some(
                "date1904: package declares true, run applies false (the version 1 capture names no context)"
            )
        );
        assert_eq!(declared_key(&capture, false, &applied), None);
        capture.session = Some(calc_verdict::CaptureSession {
            revision: 0,
            operations: Vec::new(),
            context: "c".to_owned(),
            tool: "t".to_owned(),
            input_package: "sha256:00".to_owned(),
            output_package: None,
            failures: Vec::new(),
            shared_ranges: Vec::new(),
            saved: Vec::new(),
            reopened: Vec::new(),
        });
        assert_eq!(declared_key(&capture, true, &applied), None);
    }

    #[test]
    fn an_unwatched_run_shares_and_a_watched_one_does_not() {
        let fixture = crate::bench::growth::formulas_package(&["SUM(Sheet1!$C$1:$C$40)", "SUM(Sheet1!$C$1:$C$40)+1"]);
        let capture = crate::compare_inventory::source_record(&fixture, "sums.xlsx").unwrap();
        let run = || super::run_workbook(&fixture, None, None, &capture, NumericMode::Fast, false).unwrap();
        let _ = calc_engine::take_spill_work();
        let watched = run();
        assert_eq!(calc_engine::take_spill_work().shared_sums, 0);
        let other = as_the_application(run);
        assert!(calc_engine::take_spill_work().shared_sums > 0);
        assert_eq!(differing(&watched.results.results, &other.results.results), None);
        assert!(!watched.record.evaluations.is_empty() && other.record.evaluations.is_empty());
        let mut changed = other.results.results.clone();
        changed[0].value = Some(CalcValue::number(-0.0));
        assert!(differing(&watched.results.results, &changed).unwrap().starts_with("1 results"));
    }

    #[test]
    fn dna_only_calculates_the_real_fixture_without_scoring_an_excel_match() {
        let dir = std::env::temp_dir().join(format!("xtask-dna-only-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let fixture = dir.join("input.xlsx");
        fs::write(
            &fixture,
            include_bytes!("../../../crates/calc-engine/tests/fixtures/l3/oracle.xlsx"),
        )
        .unwrap();
        let out = dir.join("out");
        compare(&Request {
            fixture,
            capture: None,
            saved_excel: None,
            trusted_code: None,
            trusted_code_sha256: None,
            minimize: false,
            call_sites: false,
            inventory_only: false,
            lean: false,
            out: out.clone(),
            target: None,
        })
        .unwrap();
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap();
        assert_eq!(report["counts"]["denominator"], 112);
        assert_eq!(report["counts"]["matched"], 0);
        assert!(report["counts"]["calculated"].as_u64().unwrap() > 0);
        let inventory =
            CaptureRecord::decode(&fs::read(out.join("inventory.record.json")).unwrap()).unwrap();
        assert_eq!(
            inventory.acquisition,
            calc_verdict::Acquisition::FileCacheReplay
        );
        assert!(inventory.observations.is_empty());
        assert_eq!(
            capture_setting(&inventory, "automation_security"),
            Some("3")
        );
        let triage: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("triage.json")).unwrap()).unwrap();
        let counts = crate::corpus_summary::read_triage(&triage).unwrap().counts;
        assert_eq!(counts.pass, 0);
        assert_eq!(counts.fail(), 112);
    }

    #[test]
    fn lean_compare_keeps_counts_and_omits_full_cell_outputs() {
        let dir = std::env::temp_dir().join(format!("xtask-lean-compare-{}", std::process::id()));
        let fixture = dir.join("source.xlsx");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &fixture,
            include_bytes!("../../../crates/calc-engine/tests/fixtures/l3/oracle.xlsx"),
        )
        .unwrap();
        let provenance = dir.join("provenance.json");
        fs::write(&provenance, br#"{"format":"dnacalc-excel-saved-provenance","version":1,"packages":{}}"#).unwrap();
        let run = |out: &Path, lean: bool| {
            let mut args = vec![
                "--fixture".into(), fixture.display().to_string(),
                "--saved-excel".into(), provenance.display().to_string(),
                "--dna-only".into(), "--out".into(), out.display().to_string(),
            ];
            if lean {
                args.push("--lean".into());
            }
            compare(&parse_args(&args).unwrap()).unwrap();
            let triage = serde_json::from_slice(&fs::read(out.join("triage.json")).unwrap()).unwrap();
            crate::corpus_summary::read_triage(&triage).unwrap()
        };
        let full = run(&dir.join("full"), false);
        let lean_out = dir.join("lean");
        let lean = run(&lean_out, true);
        assert_eq!(lean.counts, full.counts);
        assert_eq!(lean.causes, full.causes);
        assert_eq!(lean.counts.formula_cells, 112);
        assert!(lean_out.join("offenders.json").is_file());
        assert!(lean_out.join("saved-excel.json").is_file());
        for omitted in ["report.json", "evaluations.json", "saved-excel.record.json", "saved-excel.report.json"] {
            assert!(!lean_out.join(omitted).exists(), "{omitted}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_disagreements_use_the_authored_workbook_context() {
        let base = include_bytes!("../../../crates/calc-engine/tests/fixtures/l3/oracle.xlsx");
        let linked = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_ylr/oracle.xlsx");
        let sheet = br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
            <row r="1"><c r="A1"><f>1+1</f><v>999</v></c></row>
            </sheetData></worksheet>"#;
        let dir = std::env::temp_dir().join(format!("xtask-saved-context-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let fixture = dir.join("source.xlsx");
        let provenance = dir.join("provenance.json");
        for (context, calc_pr, source, build) in [
            ("manual_calculation", r#"<calcPr calcMode="manual" iterate="1""#, &base[..], "30430"),
            ("iterative_calculation", r#"<calcPr iterate="1""#, &base[..], "30430"),
            ("unqualified", "<calcPr", &base[..], "30430"),
            ("external_links", "<calcPr", &linked[..], "30527"),
        ] {
            let parts = crate::oracle_cases::package_parts(source).unwrap();
            let workbook = std::str::from_utf8(&parts["xl/workbook.xml"]).unwrap();
            let bytes = crate::oracle_cases::replace_package_parts(
                source,
                &BTreeMap::from([
                    ("xl/workbook.xml".into(), workbook.replace("<calcPr", calc_pr).into_bytes()),
                    ("xl/worksheets/sheet1.xml".into(), sheet.to_vec()),
                ]),
            ).unwrap();
            let origin = json!({
                "application":"Microsoft Excel", "app_version":"16.0300",
                "file_version":{"appName":"xl","lastEdited":"7","lowestEdited":"7","rupBuild":build},
                "evidence":{"control":"authored saved-cache test"},
            });
            fs::write(&fixture, &bytes).unwrap();
            fs::write(&provenance, json!({
                "format":"dnacalc-excel-saved-provenance",
                "version":1, "packages":{(sha256_hex(&bytes)):origin},
            }).to_string()).unwrap();
            let out = dir.join(context);
            compare(&Request {
                fixture: fixture.clone(), capture: None, saved_excel: Some(provenance.clone()),
                trusted_code: None, trusted_code_sha256: None, minimize: false, call_sites: false,
                inventory_only: false, lean: true, out: out.clone(), target: None,
            }).unwrap();
            let saved: Value = serde_json::from_slice(&fs::read(out.join("saved-excel.json")).unwrap()).unwrap();
            let summary: Value = serde_json::from_slice(&fs::read(out.join("summary.json")).unwrap()).unwrap();
            let counts = &summary["counts"]["saved_excel_oracle"];
            assert!(counts["mismatched"].as_u64().unwrap() > 0, "{context}: {counts}");
            assert_eq!(saved["workbook_context"], context);
            assert_eq!(counts[format!("disagreements_{context}")], counts["mismatched"]);
            assert_eq!(summary["counts"]["pass"], 0);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn arguments_name_each_input_once() {
        let request = parse_args(&args(
            "--fixture f.xlsx --capture c.json --out dir --exact-target 20430,ch,co,x86-64",
        ))
        .unwrap();
        assert_eq!(request.fixture, PathBuf::from("f.xlsx"));
        assert_eq!(request.capture, Some(PathBuf::from("c.json")));
        assert_eq!(request.out, PathBuf::from("dir"));
        assert_eq!(
            request.target,
            NumericTargetId::new("20430", "ch", "co", "x86-64")
        );
        for (bad, refusal) in [
            ("--capture c.json --out d", "--fixture is required"),
            ("--fixture f.xlsx --out d", "--capture is required"),
            ("--fixture f.xlsx --capture c.json", "--out is required"),
            (
                "--fixture f --fixture g --capture c --out d",
                "--fixture is given twice",
            ),
            (
                "--fixture f --capture c --out d --results r",
                "unknown argument",
            ),
            ("--fixture f --capture c --out", "needs a value"),
            (
                "--fixture f --capture c --out d --exact-target 20430,ch",
                "is not <excel build>",
            ),
        ] {
            let error = parse_args(&args(bad)).unwrap_err();
            assert!(error.contains(refusal), "{bad}: {error}");
        }
        assert_eq!(run_code(&args("--fixture f.xlsx")), EXIT_USAGE);
    }

    /// A capture path holding the absent-capture marker exits 4; unreadable inputs exit 1; and
    /// nothing is written in either case.
    #[test]
    fn a_capture_not_taken_or_unreadable_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("xtask-compare-{}-absent", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("capture.json");
        fs::write(
            &marker,
            r#"{"format": "dnacalc-capture-absent", "version": 1, "case": "k", "artifact": "capture record", "fixture": "f.xlsx", "command": "cargo xtask capture --fixture f.xlsx --out capture.json"}"#,
        )
        .unwrap();
        let fixture = dir.join("f.xlsx");
        fs::write(&fixture, b"PK").unwrap();
        let out = dir.join("out");
        let failure = compare(&Request {
            fixture: fixture.clone(),
            capture: Some(marker),
            saved_excel: None,
            trusted_code: None,
            trusted_code_sha256: None,
            minimize: false,
            call_sites: false,
            inventory_only: false,
            lean: false,
            out: out.clone(),
            target: None,
        })
        .unwrap_err();
        assert_eq!(failure.code, EXIT_MISSING_CAPTURE, "{}", failure.message);
        let failure = compare(&Request {
            fixture: dir.join("absent.xlsx"),
            capture: Some(dir.join("absent.json")),
            saved_excel: None,
            trusted_code: None,
            trusted_code_sha256: None,
            minimize: false,
            call_sites: false,
            inventory_only: false,
            lean: false,
            out: out.clone(),
            target: None,
        })
        .unwrap_err();
        assert_eq!(failure.code, EXIT_REFUSED);
        assert!(
            failure.message.contains("cannot read the fixture"),
            "{}",
            failure.message
        );
        assert!(!out.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// INFO("directory") through the product route: the catalogue holds INFO and its kernel refuses
    /// the host facts it does not model, so the cell is not modelled under its owner, not a
    /// missing function.
    #[test]
    fn a_kernel_refusal_is_not_modelled_under_its_owner() {
        let calc = super::test_package::calc_sheet(
            r#"<c r="C1" t="e"><f>INFO("directory")</f><v>#VALUE!</v></c>"#,
        );
        let fixture = super::test_package::package(&super::test_package::inputs_sheet(""), &calc);
        let capture = CaptureRecord::decode(
            br#"{"format": "dnacalc-capture-record", "version": 1, "case": "k", "source": "sha256:00", "acquisition": {"kind": "file_cache_replay"}, "environment": null, "sheets": [{"name": "Inputs", "visibility": "visible"}, {"name": "Calc", "visibility": "visible"}], "formulas": [{"sheet": "Calc", "row": 1, "column": 3, "kind": "ordinary"}], "observations": []}"#,
        )
        .unwrap();
        let run = run_workbook(&fixture, None, None, &capture, NumericMode::Fast, false).unwrap();
        let Dna::Refused(refusal) = &run.dna[0] else {
            panic!("Calc!C1 is {:?}", run.dna[0]);
        };
        assert_eq!(
            (
                refusal.class,
                refusal.key.as_str(),
                refusal.owner.as_str(),
                refusal.refusal.as_str()
            ),
            (
                Class::NotModelled,
                "INFO",
                "exactness dc-zmk",
                "Evaluation:Function:NotImplemented"
            )
        );
    }

    /// The keys of a refused package and of a failed recalculation name the typed error's variant.
    #[test]
    fn workbook_failures_are_keyed_by_their_variant() {
        use calc_host::CellError;
        let failure = OpenFailure::Workbook(LoadError::Cell {
            part: "xl/worksheets/sheet1.xml".to_owned(),
            row: 1,
            column: 1,
            error: CellError::UnsupportedType {
                kind: "d".to_owned(),
            },
        });
        assert_eq!(open_key(&failure), "Workbook:Cell:UnsupportedType");
        assert_eq!(
            open_key(&OpenFailure::Workbook(LoadError::MissingPart {
                part: "p".to_owned()
            })),
            "Workbook:MissingPart"
        );
        assert_eq!(
            step_key(&RecalcFailed::Refused(calc_host::StartError::Cycle {
                cells: Vec::new()
            })),
            "Refused:Cycle"
        );
    }
}
