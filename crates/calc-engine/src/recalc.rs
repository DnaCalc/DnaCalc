//! Recalculation (plan 6): [`begin_recalc`] binds each unbound node's formula through CalcFml and
//! orders the dirty closure, [`step`] evaluates the ordered nodes through CalcFml a budget at a
//! time. [`publish_ready`] can install certified interested scalar units during pure work;
//! [`finish`] installs the remaining results and each complete spill. Cancellation or failure
//! leaves already installed units in place and unfinished targets pending.
//!
//! Work package L2 (dc-0k9) adds what the order of the graph's edges alone cannot decide:
//!
//! - **Dynamic dependencies.** An evaluation may read cells no placed reference names (INDIRECT's
//!   text, OFFSET's result, a spilled range `#` names). When it reads a formula cell this
//!   recalculation has yet to evaluate, its result is discarded, never staged, and the formula
//!   waits for that cell and is evaluated again once it is evaluated. A formula that would wait
//!   on itself, directly or through others waiting, is on a circular reference (below). Every
//!   area an evaluation read beyond its placed references is
//!   filed in the one graph as a dynamic prerequisite when the recalculation publishes, so a
//!   change to such a cell makes the formula stale and the next recalculation orders it after
//!   the formulas it read.
//! - **Spills.** A dynamic-array formula's result spills from its anchor (`spill.rs`); the cells
//!   its spill fills or would fill are dynamic prerequisites of the anchor, so a cell entered
//!   into them blocks the spill and a blocking cell cleared releases it. When an anchor's filled
//!   area changes, the formulas that read the cells it gained or lost and were already evaluated,
//!   or are not calculated by this recalculation, are calculated again in a further wave, with
//!   their dirty closure, until the areas settle. A result waits for an anchor not calculated yet
//!   whose old spill is in its way. Where that anchor in turn waits for the result, the result
//!   takes that spill as it stands: only waits for values make a circular reference.
//! - **Volatile functions.** A formula that calls one is calculated by every recalculation.
//! - **Random numbers.** RAND, RANDBETWEEN and RANDARRAY draw from a stream keyed by the state's
//!   seed, the recalculation's tick and the formula's cell (`random.rs`).
//!
//! Work package L3 (dc-m3u) adds circular references. The formulas on a cycle of placed
//! references are found when the order is made (strongly connected components, by OxCalc's
//! iterative Tarjan of `src/oxcalc-core/src/grid/machine/workbook_coordinator.rs`,
//! `cycle_groups`, at commit 1bd514ef, rewritten on this engine's graph); those on a cycle that
//! only an evaluation finds (INDIRECTs naming each other) are found when they would wait on each
//! other. The workbook's iteration settings ([`calc_doc_model::IterationSettings`]) decide what
//! happens to them:
//!
//! - **Iteration off.** Excel calculates no formula whose evaluation meets the circular reference,
//!   nor one that reads such a formula: each keeps the value its cell held, and a formula entered
//!   (or entered again) shows 0 (Excel 16.0, 2026-10-23 and 2026-10-25: with A1 `=B1+1` and B1
//!   `=A1+1` entered one after the other, A1 shows 1 and B1 0, and G1 `=A1*10` 0, through
//!   `CalculateFull`, `CalculateFullRebuild` and edits of inputs the readers also read; a file's
//!   stored values stay as stored; `=IF(TRUE,"x",F5)` in F5, which never reads F5, is calculated).
//!   So the formulas on a cycle the order finds are evaluated like any other, and those whose
//!   evaluations wait on each other, or read one of them, are left uncalculated (dc-10y, `keep`):
//!   one entered since its last result is published as 0, one this engine calculated before keeps
//!   that value, and one it never calculated keeps the value the file stored, or an empty text
//!   when the file stored none (dc-y2o.1, Excel 16.0.20527 2026-10-30, tests/fixtures/dc_y2o).
//!   Manual formula entry is a separate calculation. A formula reading its own cell there
//!   takes numeric zero as input and can leave a scalar or spill for the next command to hold
//!   (dc-mlhgn, Excel 20625). Each is published as the circular-reference rule's value, marked so
//!   ([`Calculation::held_by_circular_rule`]) that a comparison counts it apart from a calculated
//!   pass. Every recalculation calculates them again, as Excel does (it saves each with
//!   `ca="1"`). The other formulas are calculated.
//! - **Iteration on.** The formulas of the order are evaluated in passes, each formula on a cycle
//!   reading the value the other formulas on it had at the end of the last pass, or, once
//!   evaluated in this pass, their new value (the members of a cycle in cell order: Excel
//!   evaluates A1 before B1, A5 before A6 and B5 before C5, and the sheets by name, letter case
//!   ignored, whatever the order the formulas were entered in, the saved calc chain, the tab order
//!   or the sheet IDs; dc-86f, Excel 16.0.20527 2026-10-30, tests/fixtures/dc_86f). The formulas
//!   whose calculation reads a cycle, directly or through others, are in the same sweep, each at
//!   its own cell's place ([`Sweep`], dc-h25d7.3). The current
//!   stopping policy compares evaluated scalar values, including downstream readers, and every
//!   cell of an array on a cycle (Excel 16.0.20729, engine cases ms-dotorder-c*), after a
//!   complete sweep and stops when the largest change is strictly below MaxChange, or
//!   MaxIterations sweeps have run. P14's partial 2026-11-03 recordings confirm strict equality,
//!   downstream amplifier influence and the recorded text/error outputs. Observer counts,
//!   intermediate caches and the remaining command/topology variants remain open. Excel
//!   16.0 (2026-10-23, 100 iterations, maximum change 0.001) added 200 to A1 `=B1+1` and B1
//!   `=A1+1` and 100 to C1 `=C1+1` on each recalculation, and converged D3 `=E3/2+1` with E3
//!   `=D3` to 2 and F3 `=F3*0.5+5` to 10. Every recalculation calculates the formulas on a cycle
//!   again, as Excel's did each time a formula elsewhere was entered. A formula on a cycle starts
//!   from the value its cell holds, as Excel's iteration does: its last calculated value in this
//!   engine, before that the value the file stored (Excel 16.0.20430, 2026-10-25: A1 `=B1+1` and
//!   B1 `=A1+1` stored as 77 and 55 and opened without calculating read 254 and 255 after one full
//!   recalculation of 100 iterations, from B1's 55), else 0 (dc-10y). The stored value only seeds
//!   the first pass; what is published is what the passes calculate.
//!
//! The waiting formulas, the ready queue and the waves follow OxCalc's recalculation tracker
//! (`src/oxcalc-core/src/recalc.rs`, `Stage1RecalcTracker`: a node reads only published or
//! verified values, and one whose dependency shape changed re-enters the schedule) and its spill
//! invalidation (`src/oxcalc-core/src/grid/machine.rs`, `grid_vacated_spill_extent_dirty_seeds`),
//! at OxCalc commit 1bd514ef, rewritten on this engine's one graph; OxCalc's own reference
//! language and consumer layer are left behind.

use crate::contract::*;
use crate::graph::{AxisInterval, Prerequisite, ReadGroup};
use crate::random::RandomStream;
use crate::read::{
    NodeStanding, ObservedEvaluation, Progress, ReadObserver, RecalcView, SnapshotCatalog,
    WorkbookReader,
};
#[cfg(feature = "schedule-trace")]
use crate::schedule_trace::{self, ScheduleStep};
use crate::result::{
    CalcTick, Calculation, FormulaResult, NotModeled, ResultDifferences, SpillChange, ValueChange,
    ValueDelta,
};
use crate::spill::{self, Spill, SpillIndex, SpillOutcome};
use crate::state::{ArrayRole, Binding, EngineState};
use calc_doc_model::{
    ArrayKind, AuthoredRevision, Axis, CellInput, FormulaText, IterationSettings, ModelRoot,
};
use calc_fml::reference::{
    CellRun, FormulaAnchor, ReferenceNotation, ReferenceReader, ReferenceShape, formula_template,
};
use calc_fml::{
    CompiledPlan, EvalFault, EvalScratch, EvaluationObserver, EvaluationReport, ExecutedCall,
    FormulaEvaluationContext, FormulaForm, FormulaInstance, ResolvedReference,
    compile_loaded_with_bindings, instantiate, parse_formula,
};
use calc_value::{CalcValue, CellKey, CoreRef, ExcelText, GridArea, NodeId, NumericMode, SheetId};
use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::hash::BuildHasherDefault;
use std::ops::ControlFlow;
use std::sync::Arc;

/// How many waves one recalculation runs at least before it refuses the formulas whose spills have not
/// settled ([`wave_limit`]).
const FEWEST_WAVES: u32 = 32;

/// How many waves one recalculation runs before it refuses the formulas whose spills have not settled. Where each
/// spill reads the second cell of the next, each takes a wave to grow (Excel has no such limit, engine cases
/// gc-wave-*). Waves that only repeat are not run ([`skip_repeats`]).
fn wave_limit(state: &EngineState) -> u32 {
    /// A long chain calculates each formula as often as there are waves.
    const MOST_WAVES: usize = 1024;
    let spills = u32::try_from((state.bindings.spill_count() + 2).min(MOST_WAVES)).expect("at most the limit");
    spills.max(FEWEST_WAVES)
}

/// P04, Excel 16.0.20527: a volatile dynamic array whose size keeps changing is
/// evaluated at most eight times. This is per anchor, separate from graph repair.
const MAX_SIZING_EVALUATIONS: u32 = 8;

/// Why [`begin_recalc`] refused to start. A refused recalculation evaluates and publishes
/// nothing; its pending nodes stay pending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// A scope whose Excel calculation policy is not implemented. No target
    /// result is produced; the named work package owns the missing profile.
    NotModeledScope {
        /// Unsupported construct encountered at admission.
        construct: &'static str,
        /// Work package responsible for the construct.
        owner: &'static str,
    },
    /// An exact scope is empty or names a sheet outside the workbook.
    InvalidScope {
        /// Unavailable sheet, when the scope error identifies one.
        sheet: Option<SheetId>,
    },
    /// The caller must transform the admitted scope after moving worksheet addresses.
    ScopeTransformRequired,
    /// The input snapshot is not at the engine state's revision.
    StaleInputs {
        /// Authored revision held by the engine.
        engine: AuthoredRevision,
        /// Authored revision of the supplied inputs.
        inputs: AuthoredRevision,
    },
    /// The input snapshot holds no formula at the anchor of `node`: it is not the snapshot of
    /// the state's revision.
    ForeignInputs {
        /// Formula node with a foreign input.
        node: NodeId,
        /// Cell holding the formula.
        at: CellKey,
    },
    /// The dirty closure has a cycle. `cells` are the formula cells that cannot be ordered, those
    /// on a cycle and those that read one, in the order of the cells (sheet ID, then row, then
    /// column). [`begin_recalc`] no longer gives it: since L3 (dc-m3u) the formulas on a cycle
    /// are refused one by one or calculated iteratively, as the workbook's iteration settings
    /// say, and the others are calculated.
    Cycle {
        /// Cells that participate in the reported cycle.
        cells: Vec<CellKey>,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::NotModeledScope { construct, owner } => {
                write!(f, "{construct} is not modelled ({owner})")
            }
            StartError::ScopeTransformRequired => {
                f.write_str("the scoped successor needs an address transform (dc-hsa5)")
            }
            StartError::InvalidScope { sheet: None } => {
                f.write_str("the calculation scope contains no areas")
            }
            StartError::InvalidScope { sheet: Some(sheet) } => {
                write!(f, "the calculation scope names an unknown sheet {sheet:?}")
            }
            StartError::StaleInputs { engine, inputs } => write!(
                f,
                "the input snapshot is at revision {}, the engine state at {}",
                inputs.get(),
                engine.get()
            ),
            StartError::ForeignInputs { node, at } => write!(
                f,
                "the input snapshot holds no formula at {at:?}, the anchor of {node:?}"
            ),
            StartError::Cycle { cells } => write!(
                f,
                "{} formula cells are on or read a circular reference",
                cells.len()
            ),
        }
    }
}

impl std::error::Error for StartError {}

/// Why a recalculation published nothing. Its pending nodes stay pending and the published
/// generation is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecalcFailure {
    /// The result belongs to a different publication destination.
    WrongDestination,
    /// The callable bindings changed since admission.
    CallableBindingMismatch,
    /// The external input version changed since admission.
    ExternalInputMismatch,
    /// A scope interaction discovered during evaluation has no measured profile.
    NotModeledScope {
        /// Unsupported construct encountered in calculation.
        construct: &'static str,
        /// Work package responsible for the construct.
        owner: &'static str,
    },
    /// A read of `area` by the evaluation of the formula at `formula` did not complete, so the
    /// evaluation's result was discarded: the read observer stopped the recalculation there
    /// ([`ReadObserver::observe`]), or the reads broke CalcFml's reader contract, which the
    /// engine's own reader keeps. This is a failure of the recalculation, not a result of the
    /// formula.
    ReadFailed {
        /// Cell holding the formula that tried to spill.
        formula: CellKey,
        /// Requested output region for the spill.
        area: GridArea,
    },
    /// The evaluation of the formula at `formula` read the formula cell `cell`, which one of
    /// the formula's own placed references names and which this recalculation calculates, had
    /// not yet evaluated and was not waiting for another cell: the order missed an edge of the
    /// graph. Its old value was not handed out. A cell read through a reference the evaluation
    /// computed is waited for instead ([`step`]).
    UnscheduledRead {
        /// Cell holding the formula that tried to spill.
        formula: CellKey,
        /// Cell blocking the requested spill.
        cell: CellKey,
    },
    /// The engine state or the input snapshot is no longer at the revision the recalculation
    /// began on (`revision`), or another recalculation published after it began.
    Superseded {
        /// Authored revision attached to the calculation being finished.
        revision: AuthoredRevision,
    },
    /// [`finish`] was called while `remaining` nodes were still to be evaluated.
    Incomplete {
        /// Work still outstanding at the attempted finish.
        remaining: usize,
    },
    /// The result failed validation against its read certificate.
    InvalidCertificate {
        /// Cell whose result failed certificate validation.
        at: CellKey,
    },
    /// A changed result falls outside the admitted scope.
    ScopeViolation {
        /// Cell outside the admitted scope.
        at: CellKey,
    },
}

impl fmt::Display for RecalcFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecalcFailure::NotModeledScope { construct, owner } => {
                write!(f, "{construct} is not modelled ({owner})")
            }
            RecalcFailure::WrongDestination => {
                f.write_str("the result destination differs from its admitted owner")
            }
            RecalcFailure::ReadFailed { formula, area } => write!(
                f,
                "a read of {area:?} by the formula at {formula:?} did not complete"
            ),
            RecalcFailure::ExternalInputMismatch => {
                write!(f, "the external input view differs from its admitted cut")
            }
            RecalcFailure::CallableBindingMismatch => {
                f.write_str("the executable callable table differs from its admitted bindings")
            }
            RecalcFailure::UnscheduledRead { formula, cell } => write!(
                f,
                "the formula at {formula:?} read {cell:?}, which this recalculation had not evaluated yet"
            ),
            RecalcFailure::Superseded { revision } => write!(
                f,
                "the recalculation began on revision {}, and the state or its inputs have changed since",
                revision.get()
            ),
            RecalcFailure::ScopeViolation { at } => write!(
                f,
                "the target {at:?} is outside the admitted calculation scope"
            ),
            RecalcFailure::InvalidCertificate { at } => {
                write!(f, "the read certificate for {at:?} no longer validates")
            }
            RecalcFailure::Incomplete { remaining } => {
                write!(f, "{remaining} nodes were still to be evaluated")
            }
        }
    }
}

impl std::error::Error for RecalcFailure {}

/// Where a recalculation stands after a [`step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecalcProgress {
    /// `remaining` nodes are still to be evaluated.
    Pending {
        /// Amount of work still pending.
        remaining: usize,
    },
    /// No runnable work remains before an observation fence awaiting provider input.
    Waiting {
        /// Amount of work still pending while awaiting an external return.
        remaining: usize,
    },
    /// Every node is evaluated; [`finish`] publishes.
    Complete,
    /// The recalculation failed; [`finish`] returns why and publishes nothing.
    Failed,
}

/// How many activation quanta one [`step`] may evaluate. Finite steps retain the root instruction
/// stream and cooperative kernel state inside a cell. Other nested calls remain non-preemptible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkBudget {
    evaluations: usize,
}

impl WorkBudget {
    /// No limit: the step evaluates every remaining node.
    pub const UNLIMITED: WorkBudget = WorkBudget {
        evaluations: usize::MAX,
    };

    /// Create a budget measured in formula evaluations.
    pub const fn evaluations(count: usize) -> Self {
        WorkBudget { evaluations: count }
    }
}

/// Values by node, kept at the node's slot (dc-10d9: in place of a BTreeMap from node, which each
/// evaluation of a recalculation inserted into twice). No two live nodes share a slot while a
/// recalculation runs, since a commit cancels it.
#[derive(Debug)]
struct BySlot<T> {
    entries: crate::slots::Slots<(NodeId, T)>,
}

#[cfg(test)]
mod scheduling_slot_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn scheduling_metadata_keeps_slot_order_and_rejects_a_replaced_generation() {
        for dense in [false, true] {
            let mut map = BySlot::new(1_000_003, 3);
            let low = NodeId::from_parts(2, 3);
            let high = NodeId::from_parts(1_000_002, 2);
            map.insert(high, 20);
            map.insert(low, 10);
            if dense {
                map.reserve_slots(1_000_003);
            }
            for (_, value) in map.iter_mut() {
                *value += 1;
            }
            assert_eq!(
                map.iter()
                    .map(|(node, value)| (*node, *value))
                    .collect::<Vec<_>>(),
                vec![(low, 11), (high, 21)]
            );
            let replacement = NodeId::from_parts(high.slot(), high.generation() + 1);
            map.insert(replacement, 30);
            assert_eq!(map.get(high), None);
            assert_eq!(map.get_mut(&high), None);
            *map.get_mut(&replacement).unwrap() += 1;
            assert_eq!(
                map.into_entries().collect::<Vec<_>>(),
                vec![(low, 11), (replacement, 31)]
            );
        }
    }
}

impl<T> Default for BySlot<T> {
    fn default() -> Self {
        BySlot {
            entries: crate::slots::Slots::default(),
        }
    }
}

impl<T> BySlot<T> {
    fn new(slots: usize, expected: usize) -> Self {
        Self {
            entries: crate::slots::Slots::new(slots, expected),
        }
    }
    fn get(&self, node: impl std::borrow::Borrow<NodeId>) -> Option<&T> {
        let node = *node.borrow();
        self.entries
            .get(node.slot())
            .filter(|(held, _)| *held == node)
            .map(|(_, value)| value)
    }
    fn get_mut(&mut self, node: &NodeId) -> Option<&mut T> {
        self.entries
            .get_mut(node.slot())
            .filter(|(held, _)| held == node)
            .map(|(_, value)| value)
    }
    fn iter(&self) -> impl Iterator<Item = (&NodeId, &T)> {
        self.entries.iter().map(|(node, value)| (node, value))
    }
    fn iter_mut(&mut self) -> impl Iterator<Item = (&NodeId, &mut T)> {
        self.entries.iter_mut().map(|(node, value)| (&*node, value))
    }
    fn reserve_slots(&mut self, slots: usize) {
        self.entries.reserve_dense(slots);
    }
    fn insert(&mut self, node: NodeId, value: T) {
        self.entries.insert(node.slot(), (node, value));
    }
    fn remove(&mut self, node: NodeId) {
        if self.get(node).is_some() {
            self.entries.remove(node.slot());
        }
    }
    fn into_entries(self) -> impl Iterator<Item = (NodeId, T)> {
        self.entries.into_values()
    }
}

/// Where a node stands in the first wave of a recalculation.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// Its place in the order of reference.
    rank: usize,
    /// The part between two calls that nothing passes, by its number.
    segment: usize,
}

/// One recalculation in progress: the nodes it evaluates in their order, the formulas waiting for
/// a cell it has yet to evaluate, and the results, spills and dynamic prerequisites it has
/// staged. It holds no borrow of the engine state, which [`step`] and [`finish`] check has not
/// moved on since [`begin_recalc`].
#[derive(Debug)]
pub struct RecalcWork {
    linked_workbooks: Arc<crate::linked::LinkedWorkbooks>,
    linked_input_version: u64,
    external_input_version: u64,
    external_inputs: Option<std::rc::Rc<dyn calc_fml::RtdCut>>,
    rtd_connector: Option<std::rc::Rc<dyn calc_fml::RtdConnector>>,
    /// The sheet and cell the person has active, which a VBA function's `ActiveSheet` and
    /// `Selection` answer (dc-hsa5.12); `None` for a host that models neither.
    user_view: Option<calc_fml::UserView>,
    async_waits: BTreeMap<NodeId, AsyncToken>,
    async_resumed: BTreeSet<NodeId>,
    evaluations: BTreeMap<NodeId, (u64, ReevaluationReason)>,
    /// One provisional reference callback before the first iterative sweep.
    preliminary: BTreeSet<NodeId>,
    semantic_waits: BTreeSet<NodeId>,
    functions: Option<calc_fml::CallableTable>,
    references: Option<ReferenceSource>,
    callable_bindings: calc_fml::CallableBindings,
    root_reason: ReevaluationReason,
    admission: AdmissionReceipt,
    pass: CalcPassId,
    requirements: RequirementCut,
    facts_version: u64,
    events: Vec<CalcEvent>,
    execution: Option<crate::contract::ExecutionObservation>,
    iteration_reads: IterativeReads,
    last_iteration: Option<crate::contract::IterationObservation>,
    reused: usize,
    repairing_certificates: bool,
    invalidated_outside: BTreeSet<NodeId>,
    revision: AuthoredRevision,
    generation: u64,
    /// The root it was admitted with, and the state's count of format edits then.
    edition: u64,
    format_edits: u64,
    coordinates: u64,
    calculation: Calculation,
    environment: Option<calc_fml::CalcEnvironment>,
    random_seed: u64,
    workbook_facts: Option<Arc<dyn calc_fml::WorkbookFacts>>,
    volatile_input_version: u64,
    /// The current wave's nodes in their order, and the next to take.
    order: Vec<NodeId>,
    next: usize,
    /// Nodes whose awaited cell has been evaluated, taken before the order's next.
    ready: VecDeque<NodeId>,
    /// The waiting nodes by the node they wait for, and each waiting node's awaited node.
    waiting: BTreeMap<NodeId, Vec<NodeId>>,
    waits_on: BTreeMap<NodeId, Wait>,
    /// The formulas of this wave that take the cells other results fill as they stand, without waiting for
    /// those to be calculated ([`settle_placement`]).
    settled: BTreeSet<NodeId>,
    /// Which nodes it calculates and has evaluated, and what it staged.
    progress: Progress,
    /// The active spills of the anchors evaluated, and each evaluated anchor's filled area.
    spills: SpillIndex,
    blocked_spills: BTreeMap<CellKey, GridArea>,
    filled: BySlot<Option<GridArea>>,
    /// Each evaluated node's dynamic prerequisites.
    dynamic: BySlot<Vec<Prerequisite>>,
    /// Nodes to calculate again in the next wave.
    rewave: BTreeSet<NodeId>,
    /// The formulas of [`hold_way_back`].
    held_through: BTreeSet<NodeId>,
    waves: u32,
    /// How an earlier wave began ([`skip_repeats`]).
    wave_start: Option<WaveStart>,
    sizing: BTreeMap<NodeId, Sizing>,
    /// The storage one evaluation works in, kept between evaluations ([`EvalLocal`]).
    pub(crate) local: EvalLocal,
    boundary_caches: crate::read::BoundarySnapshot,
    interest: Vec<GridArea>,
    preferred: BTreeSet<NodeId>,
    precedents: Precedents,
    places: BySlot<Place>,
    segment_index: RefCell<SegmentIndex>,
    segment_scheduling: bool,
    parallel_scheduling: bool,
    has_fences: bool,
    /// Whether other cells may calculate while a call waits, when no spill wave and no cycle stands.
    overlap_scheduling: bool,
    /// Whether a call has waited while others may calculate: from then on nodes are chosen by what
    /// they read ([`choose_node`]) and no longer in sequence alone.
    overlapping: bool,
    /// Nothing can calculate before a waiting call returns. Meaningful while `async_waits` is not empty.
    external_idle: bool,
    /// The array whose placement no longer waits for earlier arrays ([`place_value`]).
    place_now: Option<NodeId>,
    preferred_quanta: usize,
    urgent_interest: bool,
    service_clock: u64,
    last_service: BySlot<u64>,
    suspended: BTreeMap<NodeId, EvalLocal>,
    early_published: BTreeMap<NodeId, Option<Arc<crate::contract::ResultStamp>>>,
    publication_fences: bool,
    fence_flush: Option<usize>,
    publication_sequence: u64,
    failure: Option<RecalcFailure>,
    /// The workbook's iteration settings.
    iteration: IterationSettings,
    /// The formulas on a cycle.
    cyclic: BTreeSet<NodeId>,
    /// Manual iterative Range targets whose calculation is not established.
    /// They retain their old results and unmet requirements, outside Progress.
    range_refused: BTreeSet<NodeId>,
    /// Those of `range_refused` that are worked out all the same, and keep their result only when the way through
    /// the formula reads a refused value: `=IF(B1,A4+1,4)` in A4 is 4 while B1 is 0, `=SMALL(A3:A4,B1)` `#VALUE!`
    /// while B1 is a text (Excel 16.0.20729, engine cases cw-loopoff-range, ms-distedit-small, ms-flowedit-partial).
    range_trials: BTreeSet<NodeId>,
    /// Whether a formula of this recalculation got the value it had: only then can a reader keep its result.
    same_values: bool,
    /// With iteration on, the formulas of the sweep and their values.
    iterates: Sweep,
    /// With iteration on, the formulas that are circular by what they name and those below them, while their
    /// evaluations show which wait for themselves ([`RecalcWork::seek`]).
    sought: Option<Sought>,
    /// The formulas the ordering found below a cycle: they take the places of the sweep, and one of
    /// them may read another that comes later.
    below: BTreeSet<NodeId>,
    /// With iteration on, the evaluated formulas' values when the current pass began.
    /// Downstream formulas participate in stopping without becoming cyclic read seeds.
    pass_start: BTreeMap<NodeId, PassStart>,
    /// How many passes over the order have ended.
    passes: u32,
    /// The final sweep's stopping decision has run. A yield after its last cell must still
    /// retain that decision as pending work; staged cells alone cannot complete the session.
    iteration_complete: bool,
    /// With iteration off, the formulas a circular reference left uncalculated (dc-10y): those on
    /// a cycle that their evaluations met, and those whose evaluation read one of them.
    kept: BTreeSet<NodeId>,
    /// Whether a formula of `kept` fills cells that it did not fill before this recalculation.
    kept_spread: bool,
    /// The formulas each what-if table's input cells reach (dc-o2rgq).
    pub(crate) table_sets: crate::data_table::AffectedSets,
}

#[derive(Debug, Default)]
struct Sizing {
    evaluations: u32,
    changing: bool,
    exhausted: bool,
    previous: Option<GridArea>,
}

/// A pass's WEEKNUM state for one evaluation (calc_fml::WeekState, dc-amhpx): no week start
/// until a WEEKNUM or ISOWEEKNUM of the evaluation leaves one.
#[derive(Clone, Debug, Default)]
pub(crate) struct PassWeek {
    /// What the last call left; `None` before any.
    left: Option<Option<Option<u8>>>,
    /// Whether a call read the fresh state (no call before it left anything).
    read_fresh: Cell<bool>,
    /// Whether a later call left a week start (or an unknown state) after such a read.
    set_after_fresh_read: bool,
}

impl PassWeek {
    fn history_dependent(&self) -> bool {
        self.set_after_fresh_read
    }
}

impl calc_fml::WeekState for PassWeek {
    fn week_start(&self) -> Option<Option<u8>> {
        match self.left {
            Some(left) => left,
            None => {
                self.read_fresh.set(true);
                Some(None)
            }
        }
    }
    fn set_week_start(&mut self, start: Option<Option<u8>>) {
        if self.read_fresh.get() && matches!(start, Some(Some(_)) | None) {
            self.set_after_fresh_read = true;
        }
        self.left = Some(start);
    }
}

/// The storage one evaluation works in (dc-2m0: each thread of a parallel recalculation has its
/// own; a one-thread recalculation keeps one in its work): the evaluator's scratch, the areas the
/// evaluation read, the reader's gathering storage, and whether it read a formula of `kept`.
#[derive(Debug, Default)]
pub(crate) struct EvalLocal {
    /// The most recent dispatch entered a formula or data-table evaluation.
    entered_evaluator: bool,
    iteration_reads: IterativeReads,
    external_cache: bool,
    effects: calc_fml::UserFunctionEffects,
    semantic_prerequisite: Option<(CellKey, NodeId)>,
    references: Option<std::rc::Rc<calc_fml::reference::ReferenceView>>,
    rtd_connector: Option<std::rc::Rc<dyn calc_fml::RtdConnector>>,
    observation: Option<crate::CachedReadLease>,
    observation_reads: Vec<(calc_fml::ReadRequest, GridArea)>,
    invocation: Option<calc_fml::UserInvocationFrame>,
    scratch: EvalScratch,
    activation: Option<calc_fml::EvalContinuation>,
    placement: Option<(CalcValue, Vec<Prerequisite>, Calculation)>,
    random: Option<RandomStream>,
    /// The WEEKNUM state of this formula's evaluation when it is alone with WEEKNUM in the
    /// workbook (dc-amhpx), kept with its activation.
    week: Option<PassWeek>,
    quantum: usize,
    facts: SharedFacts,
    read_stamps: Vec<ReadSpan>,
    /// The reads of a formula calculated by [`over_single_cells`], in place of `read_stamps`.
    cell_reads: Option<crate::contract::CellReads>,
    /// The reads of `read_stamps`, and how many of `value_reads` have been stamped: a formula that
    /// waits thousands of times goes on from there (dc-h25d7.6).
    stamped: Distinct<(calc_fml::ReadRequest, GridArea)>,
    stamped_reads: usize,
    name_reads: Vec<calc_fml::reference::NameBindingProof>,
    footprint: Footprint,
    fact_reads: Vec<calc_fml::FactRead>,
    value_reads: Vec<(calc_fml::ReadRequest, GridArea)>,
    blank_reads: Vec<(GridArea, BlankRun)>,
    current_node: Cell<Option<NodeId>>,
    boundary_read: Cell<Option<calc_fml::ReadDenial>>,
    boundary_used: Cell<bool>,
    read_batch: Vec<CalcValue>,
    kept_read: Cell<bool>,
    /// See [`crate::ReadDetails::read_past`].
    read_past: Cell<bool>,
    /// A provisional read of this formula's own anchor during entry or spill placement.
    spill_anchor_read: Cell<bool>,
    /// A cell still blank before a circular spill expanded over it.
    prior_blank_read: Cell<bool>,
    /// Destination and source of a final reference blocked before its values are read.
    blocked_reference: Cell<Option<(GridArea, GridArea)>>,
    /// What a pending read means for the final reference's destination.
    reference_wait: Cell<ReferenceWait>,
    /// See [`cell_by_cell`].
    own_cells: Option<Spill>,
}

impl EvalLocal {
    /// Forgets what an evaluation read, before one from the start.
    fn forget_reads(&mut self) {
        self.effects = calc_fml::UserFunctionEffects::default();
        self.observation = None;
        self.observation_reads.clear();
        self.invocation = None;
        self.fact_reads.clear();
        self.value_reads.clear();
        self.read_stamps.clear();
        self.cell_reads = None;
        self.stamped.clear();
        self.stamped_reads = 0;
        self.name_reads.clear();
        self.blank_reads.clear();
        self.footprint.clear();
        self.boundary_read.set(None);
        self.boundary_used.set(false);
        self.kept_read.set(false);
        self.read_past.set(false);
        self.spill_anchor_read.set(false);
        self.prior_blank_read.set(false);
        self.blocked_reference.set(None);
    }
}

/// Makes one read of reads that follow each other: a spill over its own anchor reads its area cell by cell, up to a
/// whole column (dc-v3ikr.58). The reads before `from` are left as they are.
fn join_reads(reads: &mut Vec<(calc_fml::ReadRequest, GridArea)>, from: usize) {
    let mut kept = from;
    for at in from..reads.len() {
        let (request, mut area) = reads[at];
        while kept > from
            && reads[kept - 1].0 == request
            && let Some(both) = reads[kept - 1].1.joined(area)
        {
            area = both;
            kept -= 1;
        }
        reads[kept] = (request, area);
        kept += 1;
    }
    reads.truncate(kept);
}

/// The blanks of the reads, one for wholly blank areas that follow each other.
fn join_blanks(reads: &[(GridArea, BlankRun)]) -> Vec<(GridArea, BlankRun)> {
    let whole = |area: GridArea, blank: BlankRun| blank.offset == 0 && blank.len == area.cell_count();
    let mut kept: Vec<(GridArea, BlankRun)> = Vec::new();
    for &(mut area, mut blank) in reads {
        while whole(area, blank)
            && let Some(&(before, run)) = kept.last()
            && whole(before, run)
            && let Some(both) = before.joined(area)
        {
            area = both;
            blank.len = both.cell_count();
            kept.pop();
        }
        kept.push((area, blank));
    }
    kept
}

/// The one sweep in which Excel evaluates, with iteration on, every formula whose calculation
/// reaches a cycle, in cell order: the formulas on the cycles, and those that read one of the
/// sweep when they are evaluated, through INDIRECT or a branch of an IF they take included (Excel
/// 16.0.20625.20108, engine case iteration-dynamic-readers; dc-h25d7.3).
///
/// A formula reads one after it in cell order, and itself, as the sweep began, and one before it as
/// this sweep leaves it, for which it waits. So the values are those of the sweep in cell order
/// whatever order the engine evaluates in, which it needs: whether a formula is in the sweep is
/// known only once it is evaluated, and a formula before it may read it.
#[derive(Debug, Default)]
pub(crate) struct Sweep {
    held: BTreeMap<NodeId, SweepValue>,
    /// The place of each sheet in the order of the sheets.
    ranks: BTreeMap<calc_value::SheetId, usize>,
}

/// See [`RecalcWork::seek`].
#[derive(Clone, Debug)]
struct Sought {
    cyclic: BTreeSet<NodeId>,
    below: BTreeSet<NodeId>,
    /// Those of both that are sure to wait, in order ([`surely_wait`]).
    sure: Vec<NodeId>,
}

/// The value of a formula of the [`Sweep`]; `None` when its result is no value.
#[derive(Debug)]
pub(crate) struct SweepValue {
    /// Its value now: of this sweep once evaluated in it.
    pub(crate) now: Option<CalcValue>,
    /// Its value when this sweep began.
    pub(crate) start: Option<CalcValue>,
}

impl Sweep {
    pub(crate) fn contains(&self, node: NodeId) -> bool {
        self.held.contains_key(&node)
    }

    pub(crate) fn get(&self, node: NodeId) -> Option<&SweepValue> {
        self.held.get(&node)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (NodeId, &SweepValue)> {
        self.held.iter().map(|(node, value)| (*node, value))
    }

    /// Whether the formula at `reader` reads the one of the sweep at `at` as the sweep began.
    pub(crate) fn reads_start(&self, at: CellKey, reader: CellKey) -> bool {
        if at.sheet() == reader.sheet() {
            (at.row(), at.column()) >= (reader.row(), reader.column())
        } else {
            place_of(&self.ranks, at) >= place_of(&self.ranks, reader)
        }
    }

    fn add(&mut self, node: NodeId, value: Option<CalcValue>) {
        self.held.entry(node).or_insert_with(|| SweepValue {
            now: value.clone(),
            start: value,
        });
    }

    fn begin(&mut self) {
        for value in self.held.values_mut() {
            value.start.clone_from(&value.now);
        }
    }
}

/// The place of each sheet when sheets are ordered by name, case ignored.
fn sheet_ranks(inputs: &ModelRoot) -> BTreeMap<calc_value::SheetId, usize> {
    let mut sheets: Vec<(String, usize, calc_value::SheetId)> = inputs
        .sheets()
        .iter()
        .enumerate()
        .map(|(position, sheet)| {
            let name = sheet.name().text().to_string_lossy();
            (calc_value::fold_workbook_name(&name), position, sheet.id())
        })
        .collect();
    sheets.sort();
    sheets
        .iter()
        .enumerate()
        .map(|(rank, (_, _, id))| (*id, rank))
        .collect()
}

/// The place of a cell in cell order: by sheet, row and column.
fn place_of(ranks: &BTreeMap<calc_value::SheetId, usize>, at: CellKey) -> (usize, u32, u32) {
    let sheet = ranks.get(&at.sheet()).copied().unwrap_or(usize::MAX);
    (sheet, at.row(), at.column())
}

#[derive(Debug, Default)]
pub(crate) struct IterativeReads {
    entries: BTreeSet<crate::contract::IterationRead>,
    limited: bool,
}

impl IterativeReads {
    pub(crate) fn record(&mut self, entry: crate::contract::IterationRead) {
        const LIMIT: usize = 200;
        if self.entries.len() < LIMIT {
            self.entries.insert(entry);
        } else if !self.entries.contains(&entry) {
            self.limited = true;
        }
    }

    fn append(&mut self, other: Self) {
        for entry in other.entries {
            self.record(entry);
        }
        self.limited |= other.limited;
    }
}

/// What every evaluation of one recalculation reads of its work, and nothing it writes (dc-2m0):
/// the results it staged, its spills, the values of an iterating cycle, the formulas a cycle left
/// uncalculated, the formulas waiting, those on a cycle, and its calculation. Built from the work
/// for each evaluation of a one-thread recalculation, and for each level of a parallel one, when
/// all of it is only read.
#[derive(Debug)]
enum ReferenceSource {
    Live(std::rc::Rc<calc_fml::reference::ReferenceTracker>),
    Pinned(std::rc::Rc<calc_fml::reference::ReferenceView>),
}
impl ReferenceSource {
    fn pin(&self) -> std::rc::Rc<calc_fml::reference::ReferenceView> {
        match self {
            Self::Live(tracker) => tracker.pin(),
            Self::Pinned(view) => view.clone(),
        }
    }
}

pub(crate) struct EvalShared<'a> {
    linked_workbooks: &'a Arc<crate::linked::LinkedWorkbooks>,
    linked_input_version: u64,
    selection: EvalSelection,
    parallel_scheduling: bool,
    overlapping: bool,
    place_now: Option<NodeId>,
    places: &'a BySlot<Place>,
    destination: ResultDestination,
    pass: CalcPassId,
    root_reason: ReevaluationReason,
    evaluations: &'a BTreeMap<NodeId, (u64, ReevaluationReason)>,
    preliminary: &'a BTreeSet<NodeId>,
    requirements: &'a RequirementCut,
    facts_version: u64,
    volatile_inputs: u64,
    boundary_caches: &'a crate::read::BoundarySnapshot,
    scope: &'a CalcScope,
    range_refused: &'a BTreeSet<NodeId>,
    same_values: bool,
    pub(crate) calculation: &'a Calculation,
    pub(crate) environment: Option<calc_fml::CalcEnvironment>,
    pub(crate) random_seed: u64,
    external_inputs: Option<&'a dyn calc_fml::RtdCut>,
    user_view: Option<&'a calc_fml::UserView>,
    pub(crate) workbook_facts: Option<&'a Arc<dyn calc_fml::WorkbookFacts>>,
    pub(crate) progress: &'a Progress,
    pub(crate) spills: &'a SpillIndex,
    pub(crate) iterates: Option<&'a Sweep>,
    sought: Option<&'a BTreeSet<NodeId>>,
    below: &'a BTreeSet<NodeId>,
    pub(crate) kept: Option<&'a BTreeSet<NodeId>>,
    kept_spread: bool,
    waits_on: &'a BTreeMap<NodeId, Wait>,
    settled: &'a BTreeSet<NodeId>,
    /// Released from waiting and not evaluated yet, so a formula that reads one of them waits for it.
    ready: &'a VecDeque<NodeId>,
    pub(crate) cyclic: &'a BTreeSet<NodeId>,
    table_sets: &'a crate::data_table::AffectedSets,
}

impl<'a> EvalShared<'a> {
    fn manual_workbook(&self) -> bool {
        matches!(self.scope, CalcScope::Workbook)
            && self.workbook_facts.and_then(|facts| facts.calculation_mode())
                == Some(calc_fml::CalculationMode::Manual)
    }

    fn placing(&self) -> Placing<'a> {
        Placing { waits_on: self.waits_on, settled: self.settled }
    }

    /// Whether all of a host's workbook is calculated, in any calculation mode.
    fn whole_workbook(&self) -> bool {
        matches!(self.scope, CalcScope::Workbook)
            && self.workbook_facts.and_then(|facts| facts.calculation_mode()).is_some()
    }

    fn automatic_workbook(&self) -> bool {
        matches!(self.scope, CalcScope::Workbook)
            && self.workbook_facts.and_then(|facts| facts.calculation_mode())
                == Some(calc_fml::CalculationMode::Automatic)
    }

    /// An edit can leave a newly authored Manual formula unevaluated
    /// until the workbook command. Its first self-read still sees zero.
    fn manual_entry(&self, state: &EngineState, node: NodeId) -> bool {
        state.entered.contains(&node)
            && (self.selection == EvalSelection::FormulaEntry || self.manual_workbook())
    }

    fn uses_displayed_precision(&self) -> bool {
        self.user_view
            .as_ref()
            .and_then(|view| view.settings)
            .is_some_and(|settings| settings.precision_as_displayed)
    }

    fn round_cell_result(&self, cell: CellKey, value: CalcValue) -> Result<CalcValue, NotModeled> {
        if self.uses_displayed_precision()
            && let CoreRef::Number(number) = value.core_ref()
            && number.is_finite()
        {
            let rounded = self
                .workbook_facts
                .and_then(|facts| facts.displayed_precision_number(cell, number))
                .ok_or_else(|| {
                    precision_refusal("PrecisionAsDisplayed for this cell number format")
                })?;
            if rounded.to_bits() != number.to_bits() {
                return Ok(CalcValue::number(rounded));
            }
        }
        Ok(value)
    }

    /// The view an evaluation's reader reads through, with `local`'s flag for a read of a kept
    /// formula.
    fn view(
        &self,
        state: &'a EngineState,
        inputs: &'a ModelRoot,
        local: &'a EvalLocal,
    ) -> RecalcView<'a> {
        RecalcView {
            linked_workbooks: self.linked_workbooks,
            cached_observation: false,
            displayed_values: false,
            inputs,
            state,
            progress: self.progress,
            spills: self.spills,
            workbook_facts: self.workbook_facts,
            caller: local.current_node.get(),
            scope: Some(self.scope),
            range_refused: Some(self.range_refused),
            boundary: Some(&local.boundary_read),
            boundary_caches: Some(self.boundary_caches),
            boundary_used: Some(&local.boundary_used),
            iterates: self.iterates,
            sought: self.sought,
            kept: self.kept.map(|kept| (kept, &local.kept_read)),
            own_cells: local.own_cells.as_ref(),
        }
    }
}

/// [`EvalShared`] of `work`, borrowing only the fields it names, so that `work.local` can be
/// borrowed beside it.
macro_rules! shared_of {
    ($work:expr) => {
        EvalShared {
            linked_workbooks: &$work.linked_workbooks,
            linked_input_version: $work.linked_input_version,
            selection: $work.admission.selection,
            parallel_scheduling: $work.parallel_scheduling && $work.waves == 0,
            overlapping: $work.overlapping && $work.can_overlap_async(),
            place_now: $work.place_now,
            places: &$work.places,
            destination: $work.admission.destination,
            pass: $work.pass,
            root_reason: $work.root_reason,
            evaluations: &$work.evaluations,
            preliminary: &$work.preliminary,
            requirements: &$work.requirements,
            facts_version: $work.facts_version,
            volatile_inputs: $work.volatile_input_version,
            scope: &$work.admission.scope,
            range_refused: &$work.range_refused,
            same_values: $work.same_values,
            boundary_caches: &$work.boundary_caches,
            calculation: &$work.calculation,
            environment: $work.environment,
            random_seed: $work.random_seed,
            external_inputs: $work.external_inputs.as_deref(),
            user_view: $work.user_view.as_ref(),
            workbook_facts: $work.workbook_facts.as_ref(),
            progress: &$work.progress,
            spills: &$work.spills,
            iterates: $work.iterating().then_some(&$work.iterates),
            sought: $work.sought.as_ref().map(|sought| &sought.cyclic),
            below: &$work.below,
            kept: (!$work.iteration.enabled()).then_some(&$work.kept),
            kept_spread: $work.kept_spread,
            waits_on: &$work.waits_on,
            settled: &$work.settled,
            ready: &$work.ready,
            cyclic: &$work.cyclic,
            table_sets: &$work.table_sets,
        }
    };
}

impl RecalcWork {
    /// What its certificates are checked with.
    #[cfg(test)]
    pub(crate) fn reads_for_test(&self) -> (&Progress, &RequirementCut) {
        (&self.progress, &self.requirements)
    }

    /// The scheduler's tables after `step`.
    #[cfg(feature = "schedule-trace")]
    pub(crate) fn schedule_record(&self, step: ScheduleStep) -> crate::ScheduleRecord {
        use schedule_trace::slots;
        let outside = [
            (self.iteration.enabled(), "iteration"),
            (!self.range_refused.is_empty(), "a refused range target"),
            (self.has_fences || !self.interest.is_empty(), "viewport interest"),
            (!self.semantic_waits.is_empty(), "a user function evaluated again"),
            (!self.async_waits.is_empty(), "an asynchronous call"),
        ]
        .into_iter()
        .find_map(|(holds, why)| holds.then_some(why));
        crate::ScheduleRecord {
            step,
            left: slots(&self.order[self.next.min(self.order.len())..]),
            ready: slots(&self.ready),
            waits: (self.waits_on.iter())
                .map(|(node, wait)| (node.slot(), wait.on.slot()))
                .collect(),
            again: slots(&self.rewave),
            outside,
        }
    }

    fn already_published(&self, node: NodeId, result: &FormulaResult) -> bool {
        let Some(published) = self.early_published.get(&node) else {
            return false;
        };
        match (published.as_ref(), result.shared_stamp()) {
            (Some(published), Some(staged)) => Arc::ptr_eq(published, staged) || published == staged,
            (None, None) => true,
            _ => false,
        }
    }

    /// Retain bounded execution evidence from this admission without changing its scheduling.
    pub fn with_execution_observation(mut self) -> Self {
        self.execution = Some(crate::contract::ExecutionObservation::default());
        self
    }

    /// Whether the owner asked this calculation to retain evaluator entries.
    pub fn observes_execution(&self) -> bool {
        self.execution.is_some()
    }

    /// The owner admitted, after a step, only the values connections returned to reads of this
    /// work. Those reads already saw them (the connection's value is what the add-in's RTD
    /// call returned), so the work continues under the new cut instead of being superseded:
    /// a suspended activation is not thrown away and its user functions are not entered again,
    /// as Excel does not enter a function again because ConnectData's value was returned to it.
    /// The caller checks the work was current before the admission.
    pub fn adopt_connected_inputs(
        &mut self,
        state: &EngineState,
        inputs: std::rc::Rc<dyn calc_fml::RtdCut>,
    ) {
        self.external_input_version = state.contract.external_inputs;
        self.volatile_input_version = state.volatile_input_version;
        if inputs.version() != self.external_input_version {
            self.failure = Some(RecalcFailure::ExternalInputMismatch);
        }
        self.external_inputs = Some(inputs);
    }
    /// Whether this work calculates `node` and has not read another value of the topic for it.
    pub(crate) fn reads_as_admitted(
        &self,
        node: NodeId,
        topic: &calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
    ) -> bool {
        self.progress.is_scheduled(node)
            && self.progress.staged(node).is_none_or(|result| {
                result
                    .rtd_reads()
                    .iter()
                    .all(|read| read.topic != *topic || (read.lease == lease && read.sequence == sequence))
            })
    }
    /// Supply an immutable RTD input cut for this request.
    pub fn with_external_inputs(mut self, inputs: std::rc::Rc<dyn calc_fml::RtdCut>) -> Self {
        if inputs.version() != self.external_input_version {
            self.failure = Some(RecalcFailure::ExternalInputMismatch);
        }
        self.external_inputs = Some(inputs);
        self
    }
    /// Live hosts admit a successor for a new clock/random/input cut. The raw engine can
    /// finish a historical clock-pinned pass, whose unmet current requirements remain stale.
    pub fn live_inputs_current(&self, state: &EngineState) -> bool {
        self.inputs_current(state)
            && self.volatile_input_version == state.volatile_input_version
            && state.environment == self.environment.map(Into::into)
    }
    /// Whether the supplied calculation inputs still match the engine state.
    pub fn inputs_current(&self, state: &EngineState) -> bool {
        self.external_input_version == state.contract.external_inputs
            && self.linked_input_version == state.linked_input_version
    }
    /// Supply the host service that tracks retained references.
    pub fn with_reference_tracker(
        mut self,
        references: std::rc::Rc<calc_fml::reference::ReferenceTracker>,
    ) -> Self {
        self.references = Some(ReferenceSource::Live(references));
        self
    }
    /// Supply the view used for retained reference reads.
    pub fn with_reference_view(
        mut self,
        references: std::rc::Rc<calc_fml::reference::ReferenceView>,
    ) -> Self {
        self.references = Some(ReferenceSource::Pinned(references));
        self
    }

    /// The owner's capability to join or start RTD topics while this work evaluates.
    pub fn with_rtd_connector(
        mut self,
        connector: std::rc::Rc<dyn calc_fml::RtdConnector>,
    ) -> Self {
        self.rtd_connector = Some(connector);
        self
    }
    /// The sheet and cell the person has active while this work evaluates (VBA's `ActiveSheet`
    /// and `Selection`).
    pub fn with_user_view(mut self, view: Option<calc_fml::UserView>) -> Self {
        self.user_view = view;
        self
    }
    /// Whether this work rounds each result to its cell's number format.
    pub(crate) fn uses_displayed_precision(&self) -> bool {
        self.user_view
            .as_ref()
            .and_then(|view| view.settings)
            .is_some_and(|settings| settings.precision_as_displayed)
    }
    /// Capture callable bindings for this calculation.
    pub fn with_functions(mut self, functions: &calc_fml::CallableTable) -> Self {
        if self.callable_bindings != functions.bindings() {
            self.failure = Some(RecalcFailure::CallableBindingMismatch);
        } else {
            self.functions = Some(functions.clone());
        }
        self
    }
    /// Whether the request's callable bindings still match the engine state.
    pub fn callables_current(&self, state: &EngineState) -> bool {
        self.callable_bindings == state.callables
    }
    /// Record why the request starts a new semantic evaluation.
    pub fn with_reevaluation_reason(mut self, reason: ReevaluationReason) -> Self {
        self.root_reason = reason;
        self
    }

    /// Request installation handoffs before crossing observation fences. A caller
    /// using this route must drain `publish_ready` between `step` calls.
    pub fn enable_publication_fences(&mut self) {
        self.publication_fences = true;
    }
    /// Select the measured Manual ForceAll-range profile before admission is delivered.
    pub fn with_manual_range_poststate(mut self) -> Self {
        assert!(
            self.admission_pending()
                && matches!(self.admission.scope, CalcScope::Range(_))
                && self.admission.selection.forces_all(),
            "Manual range post-state is fixed at range admission"
        );
        self.admission.range_post_state = crate::contract::RangePostState::StillRequired;
        for event in &mut self.events {
            if let CalcEvent::Admitted(admission) = event {
                admission.range_post_state = self.admission.range_post_state;
            }
        }
        self
    }
    /// The entries the static precedents hold (dc-4au75).
    #[cfg(test)]
    fn precedent_entries(&self) -> usize {
        self.precedents.entry_count()
    }

    /// Prioritize existing targets and their prerequisite cone inside each pure segment.
    /// Callback-bearing bindings and unresolved macro calls separate the segments. Pure volatile scalars
    /// keep their command/pass draw identity when interest changes.
    pub fn set_interest(&mut self, state: &EngineState, inputs: &ModelRoot, areas: &[GridArea]) {
        if self.interest == areas {
            return;
        }
        self.urgent_interest =
            self.next != 0 || !self.ready.is_empty() || !self.suspended.is_empty();
        self.interest = areas.to_vec();
        self.preferred.clear();
        if !self.segment_scheduling || !self.cyclic.is_empty() {
            return;
        }
        let producers = scheduling_precedents(state, inputs, &self.order);
        for &node in &self.order {
            let footprint = published_areas(state, inputs, node);
            if areas.iter().any(|area| {
                area.contains(live_anchor(state, node))
                    || footprint
                        .iter()
                        .any(|filled| crate::contract::meets(*area, *filled))
            }) {
                self.preferred.insert(node);
            }
        }
        let mut stack: Vec<_> = self.preferred.iter().copied().collect();
        let mut seen = vec![false; producers.groups.len()];
        while let Some(reader) = stack.pop() {
            producers.each_producer(reader, &mut seen, |producer| {
                if self.preferred.insert(producer) {
                    stack.push(producer);
                }
            });
        }
        self.precedents = producers;
    }

    /// The place of `node` in the order of reference: last, for one the first wave did not hold.
    fn rank(&self, node: NodeId) -> usize {
        self.places.get(node).map_or(usize::MAX, |place| place.rank)
    }

    fn segment(&self, node: NodeId) -> Option<usize> {
        self.places.get(node).map(|place| place.segment)
    }

    /// Bring only an admitted pure prerequisite cone to a waiting activation's segment.
    /// Its pinned observations stay unchanged; another callback never crosses the fence.
    fn admit_waiting_prerequisites(
        &mut self,
        state: &EngineState,
        inputs: &ModelRoot,
        node: NodeId,
        on: NodeId,
    ) {
        let Some(segment) = self.segment(node) else {
            return;
        };
        if self.segment(on).is_none_or(|own| own <= segment) {
            return;
        }
        if self.precedents.is_empty() {
            self.precedents = scheduling_precedents(state, inputs, &self.order);
        }
        let mut cone = BTreeSet::new();
        let mut stack = vec![on];
        let mut seen = vec![false; self.precedents.groups.len()];
        while let Some(producer) = stack.pop() {
            if self.progress.is_evaluated(producer) || !cone.insert(producer) {
                continue;
            }
            if producer == node
                || !matches!(state.bindings.get(&producer),
                Some(Binding::Placed(instance, _)) if !instance.plan().has_user_calls())
            {
                return;
            }
            self.precedents
                .each_producer(producer, &mut seen, |producer| stack.push(producer));
        }
        for producer in cone {
            if let Some(own) = self.places.get_mut(&producer) {
                own.segment = own.segment.min(segment);
            }
        }
        self.segment_index.get_mut().built = false;
    }

    /// Inspect progress of the currently active continuation.
    pub fn continuation_progress(&self) -> Option<calc_fml::ContinuationProgress> {
        self.local
            .activation
            .as_ref()
            .map(calc_fml::EvalContinuation::progress)
            .or_else(|| {
                self.suspended.values().find_map(|local| {
                    local
                        .activation
                        .as_ref()
                        .map(calc_fml::EvalContinuation::progress)
                })
            })
    }

    /// Whether admission work remains before evaluation can proceed.
    pub fn admission_pending(&self) -> bool {
        self.events.iter().any(|event|matches!(event,CalcEvent::Admitted(receipt) if receipt.command==self.admission.command))
    }
    /// Correlates admission with the accepted host command before it is emitted.
    pub fn with_source(mut self, source: CommandId) -> Self {
        assert!(
            self.admission_pending(),
            "an emitted admission is immutable"
        );
        self.admission.source = source;
        for event in &mut self.events {
            if let CalcEvent::Admitted(receipt) = event {
                if receipt.command == self.admission.command {
                    receipt.source = source;
                }
            }
        }
        self
    }
    /// Borrow the receipt for the admitted request.
    pub fn admission(&self) -> &AdmissionReceipt {
        &self.admission
    }
    /// Return the identity of the active pass.
    pub fn pass(&self) -> CalcPassId {
        self.pass
    }
    /// Return the number of prior results reused by this calculation.
    pub fn reused(&self) -> usize {
        self.reused
    }
    /// Drain lifecycle events collected so far.
    pub fn take_events(&mut self) -> Vec<CalcEvent> {
        std::mem::take(&mut self.events)
    }
    /// A candidate is unpublished work; reading it does not turn it into an application value.
    pub fn candidate(&self, node: NodeId) -> Option<&FormulaResult> {
        self.progress.staged(node)
    }

    fn open_pass(&mut self, reason: PassReason) {
        self.pass = CalcPassId {
            command: self.pass.command,
            ordinal: self
                .pass
                .ordinal
                .checked_add(1)
                .expect("pass ordinal exhausted"),
            reason,
        };
    }
    fn coverage(&self) -> ScopeCoverage {
        let mut coverage = ScopeCoverage {
            required: self.progress.scheduled() + self.range_refused.len(),
            refused: self.range_refused.len(),
            ..ScopeCoverage::default()
        };
        for (_, result) in self.progress.staged_results() {
            count_covered(&mut coverage, result);
        }
        coverage
    }
    /// Build the completion receipt for the supplied terminal outcome.
    pub fn completion(
        &self,
        outcome: CompletionOutcome,
        results: ReadViewId,
        after_publication: Option<PublicationUnitId>,
    ) -> CompletionReceipt {
        self.completion_with(self.coverage(), outcome, results, after_publication)
    }
    fn completion_with(
        &self,
        coverage: ScopeCoverage,
        outcome: CompletionOutcome,
        results: ReadViewId,
        after_publication: Option<PublicationUnitId>,
    ) -> CompletionReceipt {
        CompletionReceipt {
            destination: self.admission.destination,
            command: self.admission.command,
            scope: self.admission.scope.clone(),
            admitted: self.admission.admitted,
            outcome,
            coverage,
            results,
            after_publication: after_publication.or_else(|| {
                (self.publication_sequence != 0).then_some(PublicationUnitId {
                    command: self.admission.command,
                    sequence: self.publication_sequence,
                })
            }),
        }
    }

    /// The authored revision the recalculation calculates.
    pub fn revision(&self) -> AuthoredRevision {
        self.revision
    }

    /// Return the calculation tick assigned to this work.
    pub fn tick(&self) -> CalcTick {
        self.calculation.tick()
    }

    /// How many nodes it evaluates: those its first ordering scheduled, and those a later wave
    /// added.
    pub fn scheduled(&self) -> usize {
        self.progress.scheduled()
    }

    /// How many nodes it still has to evaluate.
    pub fn remaining(&self) -> usize {
        (self.order.len() - self.next)
            + self.ready.len()
            + self.waits_on.len()
            + self.rewave.len()
            + self.async_waits.len()
            + usize::from(self.iterating() && !self.iteration_complete)
    }

    fn progress(&self) -> RecalcProgress {
        if self.failure.is_some() {
            RecalcProgress::Failed
        } else if self.is_waiting_external() {
            RecalcProgress::Waiting {
                remaining: self.remaining(),
            }
        } else if self.remaining() > 0 {
            RecalcProgress::Pending {
                remaining: self.remaining(),
            }
        } else {
            RecalcProgress::Complete
        }
    }

    /// Whether the formulas on a cycle are calculated iteratively.
    fn iterating(&self) -> bool {
        self.iteration.enabled() && !self.cyclic.is_empty() && !self.iterative_range()
    }

    fn iterative_range(&self) -> bool {
        self.iteration.enabled()
            && matches!(self.admission.scope, CalcScope::Range(_))
            && !self.admission.selection.enters_cycles()
    }

    /// Makes `nodes` formulas on a cycle, each starting from its last calculated value in `state`
    /// (0 when it has none) when iteration is on.
    fn add_cyclic(&mut self, state: &EngineState, nodes: impl IntoIterator<Item = NodeId>) {
        for node in nodes {
            if self.cyclic.insert(node) && self.iteration.enabled() && !self.iterative_range() {
                self.iteration_complete = false;
                let start = starting_value(state, node);
                self.iterates.add(node, Some(start.clone()));
                self.pass_start.insert(node, PassStart { value: Some(start), fill: starting_fill(state, node) });
            }
        }
    }

    /// Begins with the formulas `cyclic`, circular by what they name, and `below`, those that name one of them.
    ///
    /// Excel calculates in the order of what each formula reads, and only what then waits for itself is swept: with
    /// `=C1` in B1 and `=IF(TRUE,A1,B1)` in C1, B1 shows the new A1 after one pass (Excel 16.0.20729, engine cases
    /// ms-rollgrid-* and cw-loopoff-*). So they are evaluated as formulas off a circle first, and those left waiting
    /// are the circle ([`Self::sweep_what_waits`]). Calls of user functions are counted, and a range's calculation has
    /// its own rules: both sweep at once.
    fn seek(&mut self, state: &EngineState, cyclic: BTreeSet<NodeId>, below: BTreeSet<NodeId>) {
        let calls = |node: &NodeId| {
            !matches!(state.bindings.get(node), Some(Binding::Placed(instance, _)) if !instance.plan().has_user_calls())
        };
        if !cyclic.is_empty()
            && self.iteration.enabled()
            && self.cyclic.is_empty()
            && !matches!(self.admission.scope, CalcScope::Range(_))
            && !cyclic.iter().chain(&below).any(calls)
        {
            self.below.clear();
            let open = |node: &NodeId| self.progress.is_scheduled(*node) && !self.progress.is_evaluated(*node);
            let sure = surely_wait(state, cyclic.union(&below).copied().filter(open).collect());
            self.sought = Some(Sought { cyclic, below, sure });
        } else {
            self.add_cyclic(state, cyclic);
            self.below = below;
        }
    }

    /// Sweeps the formulas that wait for themselves and those that wait for them, in the order they have.
    fn sweep_what_waits(&mut self, state: &EngineState, sought: Sought) {
        let progress = &self.progress;
        let open = |node: &NodeId| progress.is_scheduled(*node) && !progress.is_evaluated(*node);
        let Sought { mut cyclic, mut below, sure } = sought;
        debug_assert!(sure.iter().all(open), "each waited");
        cyclic.retain(open);
        below.retain(open);
        self.order.retain(open);
        if cyclic.is_empty() {
            cyclic.extend(self.waits_on.keys().copied());
        }
        self.waits_on.clear();
        self.waiting.clear();
        self.next = 0;
        self.below = below;
        self.add_cyclic(state, cyclic);
    }

    /// Takes `node`, which read a formula of the sweep, into the sweep: with the value of the last
    /// sweep, or before the first the one its cell holds.
    fn join_sweep(&mut self, state: &EngineState, node: NodeId) {
        if !self.iterates.contains(node) {
            let held = match self.progress.staged(node) {
                Some(result) => result.calculated().map(|(value, _)| value.clone()),
                None => Some(starting_value(state, node)),
            };
            self.iterates.add(node, held);
        }
    }
}

/// The formulas among `nodes`, in order and not calculated yet, that wait for themselves or for one that does,
/// whatever the cells hold: each surely reads another of them.
fn surely_wait(state: &EngineState, mut nodes: Vec<NodeId>) -> Vec<NodeId> {
    let mut reads = vec![0u32; nodes.len()];
    let mut edges: Vec<(usize, usize)> = Vec::with_capacity(nodes.len());
    for (reader, node) in nodes.iter().enumerate() {
        if let Some(Binding::Placed(instance, ArrayRole::Cell)) = state.bindings.get(node) {
            instance.surely_reads(&mut |cell| {
                if let Some(read) = state.node_at(cell).and_then(|read| nodes.binary_search(&read).ok()) {
                    edges.push((read, reader));
                    reads[reader] += 1;
                }
            });
        }
    }
    edges.sort_unstable();
    // Those that read none of the others may be calculated, and then those that read only these.
    let mut free: Vec<usize> = (0..nodes.len()).filter(|at| reads[*at] == 0).collect();
    while let Some(read) = free.pop() {
        let from = edges.partition_point(|edge| edge.0 < read);
        for &(_, reader) in edges[from..].iter().take_while(|edge| edge.0 == read) {
            reads[reader] -= 1;
            if reads[reader] == 0 {
                free.push(reader);
            }
        }
    }
    let mut reads = reads.into_iter();
    nodes.retain(|_| reads.next().is_some_and(|reads| reads > 0));
    nodes
}

/// The value a formula on a cycle starts iterating from: the value the cell holds, as Excel's
/// iteration starts (dc-10y, see the module documentation). That is its last calculated value;
/// before this engine has calculated it, the value the file stored for it, or an empty text where
/// the file stored none, as Excel loads such a cell: a sum with itself is #VALUE! and stays so
/// (Excel 16.0.20729, 2026-12-27). A formula entered (or entered again) since its last result
/// starts from 0, whatever its cell held before: the result of a formula the cell no longer holds is no seed (Excel 16.0.20430, 2026-10-25,
/// iteration on, at most 1 iteration: C1 `=C1+1` stored as 100, entered as `=C1+2`, gives 2, and
/// E1 `=E1+1` stored as 100 and entered again gives 1, while D1 `=D1+1` gives 101). The stored
/// value only seeds the first pass: what is published is what the passes calculate from it.
fn starting_value(state: &EngineState, node: NodeId) -> CalcValue {
    if state.entered.contains(&node) {
        return CalcValue::number(0.0);
    }
    let at = live_anchor(state, node);
    match state.result(at) {
        Some(FormulaResult::Calculated { value, .. }) => value.clone(),
        Some(FormulaResult::FileCached(cache)) => cache.value().to_value(),
        None => CalcValue::text(calc_value::ExcelText::from_utf16_code_units(Vec::new())),
        Some(FormulaResult::NotModeled { .. }) => CalcValue::number(0.0),
    }
}

/// The cells an array formula on a cycle fills as the iteration starts, its [`starting_value`] the first of them.
fn starting_fill(state: &EngineState, node: NodeId) -> Option<Spill> {
    if state.entered.contains(&node) {
        return None;
    }
    let at = live_anchor(state, node);
    let stored = || {
        matches!(state.result(at), Some(FormulaResult::FileCached(_))).then(|| state.cached_arrays.get(at)).flatten()
    };
    state.spills.get(at).or_else(stored).cloned()
}

/// Begins a recalculation of the snapshot `inputs`, at the state's revision, under `mode`.
///
/// - Each pending node without a plan is bound: its formula text, read from the snapshot, is
///   parsed and compiled once through CalcFml (the plan shared through the state's plan cache by
///   its normal form) and placed at its anchor; its prerequisites, filed with
///   [`EngineState::set_prerequisites`], are the cells, rectangles and whole rows or columns its
///   placed references name. A reference that cannot be placed (`#REF!`) reads no cell. A formula
///   CalcFml refuses to compile reads nothing and is published as not modelled. An array formula
///   compiles in CalcFml's dynamic-array form; any other formula in the legacy form.
/// - The dirty closure is the pending nodes, the nodes whose formulas call a volatile function,
///   and every node that reads, directly or through other nodes, the anchor of one of them or a
///   cell its spill fills (or, before the engine has calculated it, the file's area of its array
///   formula). When `mode` differs from the numeric mode of the published generation, the
///   closure is every formula node instead: a published generation is calculated under one mode,
///   and a result calculated under another is never read as an input (plan 3.4).
/// - The closure is ordered by a ready queue with maintained prerequisite counts: a node is ready
///   once every node of the closure whose anchor or spill it reads is ordered, and of the ready
///   nodes the one whose anchor comes first (sheet ID, then row, then column) is ordered next.
///   When the dynamic prerequisites close a cycle that the placed references do not, the closure
///   is ordered by the placed references alone, and a formula that then reads a cell evaluated
///   later waits for it ([`step`]). A closure the placed references alone cannot order has a
///   cycle, and the recalculation is refused.
///
/// The recalculation takes the state's next tick.
pub fn begin_recalc(
    state: &mut EngineState,
    inputs: &ModelRoot,
    mode: NumericMode,
) -> Result<RecalcWork, StartError> {
    begin_with_scope(
        state,
        inputs,
        mode,
        CalcScope::Workbook,
        EvalSelection::DirtyAndVolatile,
        false,
        RangePostState::Satisfied,
    )
}

/// Exact SliceV1 scope. Ordinary scalar boundary caches are pinned and qualified; imported
/// caches never acquire producing invocations or freshness. Arrays require complete cached topology.
pub fn begin_recalc_scoped(
    state: &mut EngineState,
    inputs: &ModelRoot,
    mode: NumericMode,
    scope: CalcScope,
    selection: EvalSelection,
) -> Result<RecalcWork, StartError> {
    begin_recalc_scoped_with_poststate(
        state,
        inputs,
        mode,
        scope,
        selection,
        RangePostState::Satisfied,
    )
}

/// The owner supplies the admitted range post-state before scheduling. StillRequired
/// selects the measured Manual range profile; it cannot be inferred from file caches.
pub fn begin_recalc_scoped_with_poststate(
    state: &mut EngineState,
    inputs: &ModelRoot,
    mode: NumericMode,
    scope: CalcScope,
    selection: EvalSelection,
    poststate: RangePostState,
) -> Result<RecalcWork, StartError> {
    assert!(
        poststate == RangePostState::Satisfied
            || (matches!(scope, CalcScope::Range(_)) && selection.forces_all()),
        "StillRequired belongs to an admitted forced range request"
    );
    begin_with_scope(state, inputs, mode, scope, selection, false, poststate)
}

fn begin_with_scope(
    state: &mut EngineState,
    inputs: &ModelRoot,
    mode: NumericMode,
    scope: CalcScope,
    requested_selection: EvalSelection,
    empty_successor: bool,
    poststate: RangePostState,
) -> Result<RecalcWork, StartError> {
    if requested_selection == EvalSelection::FormulaEntry
        && !matches!(&scope, CalcScope::Range(areas) if areas.len() == 1 && areas[0].cell_count() == 1)
    {
        return Err(StartError::InvalidScope { sheet: None });
    }
    if requested_selection == EvalSelection::SinglePass && !matches!(&scope, CalcScope::Range(_)) {
        return Err(StartError::InvalidScope { sheet: None });
    }
    let sheets: Vec<_> = match &scope {
        CalcScope::Workbook => Vec::new(),
        CalcScope::Sheet(sheet) => vec![*sheet],
        CalcScope::Range(areas) if areas.is_empty() && !empty_successor => {
            return Err(StartError::InvalidScope { sheet: None });
        }
        CalcScope::Range(areas) => areas.iter().map(|area| area.sheet()).collect(),
    };
    if let Some(sheet) = sheets
        .into_iter()
        .find(|sheet| inputs.sheet_by_id(*sheet).is_none())
    {
        return Err(StartError::InvalidScope { sheet: Some(sheet) });
    }
    let revision = state.revision();
    if inputs.revision() != revision {
        return Err(StartError::StaleInputs {
            engine: revision,
            inputs: inputs.revision(),
        });
    }
    // The calculation after the one that switching a filter off started no longer sees that filter.
    state.filter_left = match state.filter_left {
        Some((sheet, false)) => Some((sheet, true)),
        _ => None,
    };
    if state.name_templates_dirty {
        state
            .templates
            .retain(|_, plan| crate::contract::name_bindings_valid(inputs, plan.name_bindings()));
        state.plans.evict_expired();
        state.name_templates_dirty = false;
    }
    // Manual CalcRange keeps a separate obligation for the next authorized command. Admit
    // it now, only inside this scope; unrelated clean targets remain untouched (P02).
    let redemand: BTreeSet<_> = state
        .range_redemand
        .iter()
        .copied()
        .filter(|node| {
            state
                .node(*node)
                .is_some_and(|node| scope.contains(node.anchor()))
        })
        .collect();
    if !redemand.is_empty() {
        state.range_redemand.retain(|node| !redemand.contains(node));
        if !requested_selection.forces_all() && !state.contract.force_all {
            let affected = dirty_closure(state, inputs, redemand, &|node| {
                invalidation_areas(state, inputs, node)
            })
            .members()
            .to_vec();
            state.contract.invalidate(affected.iter().copied());
            state.pending.extend(affected);
        }
    }
    // Required versions are authoritative demand, including transitive invalidation that
    // arrived before the next scheduler cut. A stale producer cannot remain unscheduled.
    let invalid = state.certificates_in_doubt(inputs).fallen(state, inputs, |node| {
        let requirement = state.contract.requirement(node);
        requirement.required == requirement.satisfied
    });
    state.certificate_candidates.clear();
    state.origin_changed.clear();
    #[cfg(debug_assertions)]
    {
        let empty = Progress::new(0);
        let expected: BTreeSet<_> = state
            .nodes()
            .filter_map(|node| {
                let requirement = state.contract.requirement(node.id());
                (requirement.required == requirement.satisfied
                    && state
                        .results
                        .of(node.id())
                        .and_then(FormulaResult::stamp)
                        .is_some_and(|stamp| {
                            !certificate_valid(state, inputs, &empty, stamp, state.contract.facts)
                        }))
                .then_some(node.id())
            })
            .collect();
        debug_assert_eq!(
            invalid, expected,
            "certificate candidates cover every invalid clean result"
        );
    }
    state.certificate_context = Some((state.contract.environment, state.contract.bindings));
    if !invalid.is_empty() {
        // A formula entry under Manual calculates only the entered cell, so an invalidated
        // producer can stay unsatisfied after this command. Its readers still hold stamps that
        // read it: they stay candidates for the next command (dc-hpng4).
        let readers = dirty_closure(state, inputs, invalid.clone(), &|node| {
            invalidation_areas(state, inputs, node)
        });
        state.certificate_candidates.extend(readers.members().iter().copied());
        // What makes a certificate invalid is looked at again before its result is kept.
        let epoch = state.contract.advance();
        state.contract.reach_at(invalid, epoch);
    }
    // One entered formula is calculated alone, whatever else is due: only what follows from it can lead
    // back to it. With iteration on it also matters whether it stands below another cycle.
    let alone = requested_selection == EvalSelection::FormulaEntry
        && !inputs.definitions().iteration().enabled()
        && !state.tables_deferred;
    let demanded = if alone { Default::default() } else { state.contract.demanded.clone() };
    let changed = state.table_waits.in_question().then(|| state.pending.clone());
    let mut unbound: Vec<(NodeId, CellKey, Option<&FormulaText>)> = Vec::new();
    for &node in &state.pending {
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        if state.bindings.contains_key(&node) {
            continue;
        }
        let at = live_anchor(state, node);
        match inputs.cell(at) {
            Some(CellInput::Formula(text)) => unbound.push((node, at, Some(text))),
            None if crate::data_table::is_table_cell(inputs, at) => unbound.push((node, at, None)),
            _ => return Err(StartError::ForeignInputs { node, at }),
        }
    }
    let mut repeated_sources = HashMap::new();
    for (node, at, text) in unbound {
        match text {
            Some(text) => bind(state, inputs, node, at, text, &mut repeated_sources),
            None => bind_table_cell(state, inputs, node, at),
        }
    }
    // A clock or random-seed change requires the volatile formulas again (the facility roots);
    // what that reaches is the volatile cone ([`cone_closure`]).
    let unread_arguments = state.callables.any_unread_references();
    let facility_roots = std::mem::take(&mut state.contract.facility_roots);
    // One walk for all of them: each root's own would visit the same formulas again (dc-h25d7.9).
    if let Some(version) =
        (facility_roots.iter()).map(|root| state.contract.requirement(*root).required).max()
    {
        let members = cone_closure(state, inputs, &facility_roots)
            .members()
            .to_vec();
        state.contract.require_at(facility_roots, version);
        state.contract.reach_at(members, version);
    }
    let volatile_roots: BTreeSet<_> = state
        .volatile
        .iter()
        .copied()
        .filter(|node| scope.contains(live_anchor(state, *node)))
        .collect();
    // The volatile cone: the volatile formulas and what their recalculation reaches. It does not
    // reach a reader through a reference that reader's user call receives unread
    // ([`reads_unread_only`]), and neither does an edit through a member of the cone.
    let mut volatile_cone = BTreeSet::new();
    if !volatile_roots.is_empty() {
        let members = cone_closure(state, inputs, &volatile_roots)
            .members()
            .to_vec();
        if unread_arguments {
            volatile_cone.extend(members.iter().copied());
        }
        let epoch = state.contract.advance();
        state.contract.require_at(volatile_roots.iter().copied(), epoch);
        state.contract.reach_at(members.iter().copied(), epoch);
        state.pending.extend(members);
    }
    if state
        .published_mode
        .as_ref()
        .is_some_and(|published| *published != mode)
    {
        state.contract.invalidate(state.by_anchor.values().copied());
        state.pending.extend(state.by_anchor.values().copied());
    }
    let selection = if requested_selection.enters_cycles() {
        // Entry, or one pass over a range, cannot consume a pending workbook-wide rebuild demand.
        requested_selection
    } else if std::mem::take(&mut state.contract.force_all) {
        EvalSelection::ForceAll
    } else {
        requested_selection
    };
    // Everything is asked for by its requirement alone: no list of all formulas is made where their order is kept.
    let everything = selection.forces_all() && scope == CalcScope::Workbook && !state.tables_deferred;
    if everything {
        state.contract.invalidate(state.by_anchor.values().copied());
    }
    let force_roots: BTreeSet<NodeId> = match &scope {
        _ if everything || !selection.forces_all() => BTreeSet::new(),
        CalcScope::Range(areas) => areas.iter().flat_map(|area| state.nodes_anchored_in(*area)).collect(),
        _ => (state.nodes())
            .filter(|node| scope.contains(node.anchor()))
            .map(|node| node.id())
            .collect(),
    };
    if !force_roots.is_empty() {
        let affected = if force_roots.len() == state.node_count() {
            // Every live participant is already a root; expansion adds no member.
            force_roots.iter().copied().collect()
        } else {
            dirty_closure(state, inputs, force_roots.clone(), &|node| {
                invalidation_areas(state, inputs, node)
            })
            .members()
            .to_vec()
        };
        state.contract.invalidate(affected.iter().copied());
        state.pending.extend(affected);
    }
    let iteration = match inputs.definitions().iteration() {
        settings if selection == EvalSelection::SinglePass => IterationSettings::new(true, 1, settings.max_change()),
        settings => settings,
    };
    if iteration.enabled() && !selection.forces_all() && !matches!(scope, CalcScope::Workbook) {
        // The cycles here go on by themselves: what reads them elsewhere shows an earlier value then.
        let cycles: BTreeSet<_> = state
            .cycle_members
            .iter()
            .copied()
            .filter(|node| state.node(*node).is_some() && scope.contains(live_anchor(state, *node)))
            .collect();
        if !cycles.is_empty() {
            let affected = dirty_closure(state, inputs, cycles, &|node| invalidation_areas(state, inputs, node))
                .members()
                .to_vec();
            state.contract.invalidate(affected.iter().copied());
            state.pending.extend(affected);
        }
    }
    let renewed = selection.forces_all() && scope == CalcScope::Workbook
        || state.published_mode.as_ref().is_some_and(|published| *published != mode);
    if let Some(changed) = &changed {
        crate::table_waits::settle(state, inputs, changed, renewed, requested_selection == EvalSelection::FormulaEntry);
    }
    // Where nothing but the edits is due, they reach what they reached before while no formula changed.
    let edits_alone = !alone
        && !everything
        && state.published_mode.as_ref().is_none_or(|published| *published == mode)
        && volatile_roots.is_empty()
        && state.cycle_members.is_empty()
        && !state.tables_deferred
        && !state.table_waits.any()
        && force_roots.is_empty();
    let kept = edits_alone.then(|| state.readers_cache.route(state, inputs, &state.pending)).flatten().filter(|kept| {
        kept.order.iter().filter(|node| state.contract.demanded.contains(**node)).count() == state.contract.demanded.len()
    });
    let kept = kept.map(|kept| (kept.ordered, kept.order.to_vec()));
    let (known, members) = match kept {
        None if everything => (state.readers_cache.everything(state, inputs).map(<[NodeId]>::to_vec), None),
        Some((true, order)) => (Some(order), None),
        Some((false, members)) => (None, Some(members)),
        None => (None, None),
    };
    let from = members.is_some().then(|| state.pending.clone());
    let mut roots = match &state.published_mode {
        _ if alone || known.is_some() => BTreeSet::new(),
        _ if everything => state.by_anchor.values().copied().collect(),
        _ if members.is_some() => members.iter().flatten().copied().collect(),
        Some(published) if *published != mode => state.by_anchor.values().copied().collect(),
        _ => {
            let mut roots = state.pending.clone();
            roots.extend(demanded.iter().copied());
            roots.extend(volatile_roots.iter().copied());
            if state.tables_deferred {
                // The table cells the recalculation would reach stay pending, for the
                // recalculation that calculates tables.
                state.tables_deferred = false;
                let cone_reach = |node: NodeId, reader: NodeId| {
                    !volatile_cone.contains(&node)
                        || !reads_unread_only(state, inputs, node, reader)
                };
                let reached: Vec<NodeId> = reached(
                    state,
                    inputs,
                    &roots,
                    &|node| published_areas(state, inputs, node),
                    (!volatile_cone.is_empty())
                        .then_some(&cone_reach as &dyn Fn(NodeId, NodeId) -> bool),
                )
                .members()
                .iter()
                .copied()
                .filter(|node| crate::data_table::is_table_cell(inputs, live_anchor(state, *node)))
                .collect();
                state.tables_deferred = true;
                state.pending.extend(reached);
                roots.retain(|node| {
                    !crate::data_table::is_table_cell(inputs, live_anchor(state, *node))
                });
            }
            // The formulas on a cycle, and with iteration off those that read one, are calculated
            // by every recalculation.
            // Those of a sheet or a range go on only with iteration on: with iteration off they have the values
            // they had, and their readers elsewhere stay calculated (dc-v3ikr.61).
            if iteration.enabled() || matches!(scope, CalcScope::Workbook) {
                roots.extend(
                    state
                        .cycle_members
                        .iter()
                        .copied()
                        .filter(|node| state.node(*node).is_some()),
                );
            }
            roots
        }
    };
    roots.extend(force_roots);
    if state.table_waits.any() {
        roots.retain(|node| !state.table_waits.keeps(*node));
    }
    let cone_reach = |node: NodeId, reader: NodeId| {
        !volatile_cone.contains(&node) || !reads_unread_only(state, inputs, node, reader)
    };
    let reach: ReachFilter<'_> =
        (!volatile_cone.is_empty()).then_some(&cone_reach as &dyn Fn(NodeId, NodeId) -> bool);
    let closed = known.is_some() || members.is_some();
    if !closed && (roots.len() != state.node_count() || roots.iter().any(|node| state.node(*node).is_none())) {
        let areas = |node| invalidation_areas(state, inputs, node);
        roots = match reach {
            None => reached(state, inputs, &roots, &areas, None),
            Some(_) => {
                let limit = Some(state.closure_edge_limit);
                Reached(bounded_closure(state, inputs, &roots, None, &areas, reach, limit)?.members)
            }
        }
        .members()
        .iter()
        .copied()
        .collect();
    }
    let mut cache = std::mem::take(&mut state.readers_cache);
    let cone_reach = |node: NodeId, reader: NodeId| {
        !volatile_cone.contains(&node) || !reads_unread_only(state, inputs, node, reader)
    };
    let schedule_anew = |cache: &mut ReadersCache, members| schedule(
        state,
        inputs,
        members,
        Some(cache),
        &|node| published_areas(state, inputs, node),
        (!volatile_cone.is_empty()).then_some(&cone_reach as &dyn Fn(NodeId, NodeId) -> bool),
        Some(state.closure_edge_limit),
        // A Manual range calculation refuses the cycles and evaluates their readers once.
        iteration.enabled()
            && (!matches!(&scope, CalcScope::Range(_)) || selection.enters_cycles()),
    );
    let scheduled = match known {
        Some(order) => Ok(Scheduled { order, cyclic: BTreeSet::new(), swept: BTreeSet::new() }),
        None => {
            cache.validate(state, inputs, roots.len());
            schedule_anew(&mut cache, roots)
        }
    };
    if let (Some(from), Ok(found)) = (from, &scheduled) && found.cyclic.is_empty() {
        cache.keep_route(state, inputs, from, &found.order, true);
    }
    state.readers_cache = cache;
    let Scheduled {
        mut order,
        mut cyclic,
        mut swept,
    } = scheduled?;
    // Manual `Range.Calculate` on some cells of a circle works each out once, from what the others hold. A whole
    // circle in the range stays as it is (Excel 16.0.20729, engine cases other-ic-range-* and other-ic-interest-partial).
    if iteration.enabled()
        && selection == EvalSelection::ForceAll
        && poststate == RangePostState::StillRequired
        && matches!(&scope, CalcScope::Range(_))
        && divides_cycles(state, inputs, &scope, &cyclic)
    {
        return begin_with_scope(state, inputs, mode, scope, EvalSelection::SinglePass, empty_successor, poststate);
    }
    #[cfg(debug_assertions)]
    if alone {
        let mut due: BTreeSet<_> = state.pending.iter().chain(state.contract.demanded.iter()).copied().collect();
        due.retain(|node| state.node(*node).is_some());
        due.extend(&order);
        let areas = |node| published_areas(state, inputs, node);
        if let Ok(all) = schedule(state, inputs, due, None, &areas, None, Some(state.closure_edge_limit), false) {
            let here = |node: &&NodeId| scope.contains(live_anchor(state, **node));
            debug_assert!(all.order.iter().filter(here).eq(order.iter().filter(here)), "the entered formula alone");
            debug_assert!(all.cyclic.iter().filter(here).eq(cyclic.iter().filter(here)), "its cycle");
        }
    }
    order.retain(|node| scope.contains(live_anchor(state, *node)));
    cyclic.retain(|node| scope.contains(live_anchor(state, *node)));
    swept.retain(|node| scope.contains(live_anchor(state, *node)));
    let (mut range_refused, mut range_trials) = (BTreeSet::new(), BTreeSet::new());
    if iteration.enabled()
        && !cyclic.is_empty()
        && matches!(&scope, CalcScope::Range(_))
        && !selection.enters_cycles()
    {
        if poststate != RangePostState::StillRequired {
            return Err(iterative_range_refusal());
        }
        // The measured scalar Manual profile includes cached callback readers.
        // A reader is refused only if its executed path requests a refused value.
        if order
            .iter()
            .any(|node| !measured_range_scalar(state, inputs, *node))
        {
            return Err(iterative_range_refusal());
        }
        range_refused.extend(cyclic.iter().copied());
        range_trials.extend(cyclic.iter().copied().filter(|node| pure_range_scalar(state, inputs, *node)));
        order.retain(|node| !range_refused.contains(node) || range_trials.contains(node));
    }
    if cyclic.is_empty()
        && selection.forces_all()
        && let CalcScope::Range(areas) = &scope
    {
        order = range_reference_order(state, inputs, order, areas);
    }
    if cyclic.is_empty()
        && selection.forces_all()
        && scope == CalcScope::Workbook
        && !inputs.definitions().iteration().enabled()
        && inputs.definitions().data_tables().is_empty()
    {
        order = full_observation_order(state, inputs, order);
    }
    let mut progress = Progress::with_capacity(state.nodes.len(), order.len());
    for node in order.iter().filter(|node| !range_trials.contains(node)) {
        progress.schedule(*node);
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
    }
    // The storage of what the first wave stages, made at once when the wave holds a good share
    // of the nodes (dc-dxm); a small wave grows it as it stages.
    let (mut filled, mut dynamic) = (BySlot::default(), BySlot::default());
    if order.len() * 4 >= state.nodes.len() {
        let slots = state.nodes.len();
        progress.reserve_slots(slots);
    }
    state.begin_tick();
    let command = CalcCommandId {
        domain_incarnation: state.contract.workbook.document,
        sequence: state.last_tick,
    };
    let pass = CalcPassId {
        command,
        ordinal: 0,
        reason: PassReason::Initial,
    };
    let admission = AdmissionReceipt {
        destination: state.destination,
        command,
        source: CommandId {
            client_session: command.domain_incarnation,
            sequence: command.sequence,
        },
        pass,
        scope,
        range_post_state: poststate,
        selection,
        admitted: AdmissionFrontier {
            model: revision,
            external_through: state.volatile_input_version,
        },
        predecessor: None,
    };
    let boundary_caches =
        crate::read::BoundarySnapshot::capture(state, inputs, &admission.scope, &range_refused);
    let overlap_scheduling = selection != EvalSelection::FormulaEntry
        && !iteration.enabled()
        && inputs.definitions().data_tables().is_empty();
    let segment_scheduling = overlap_scheduling
        && !order.iter().any(|node| {
            state.volatile.contains(node)
                && matches!(
                    state.bindings.get(node),
                    Some(Binding::Placed(_, ArrayRole::Spill))
                )
        });
    let mut segment = 0;
    let mut parallel = false;
    let mut places = BySlot::new(state.nodes.len(), order.len());
    for (rank, &node) in order.iter().enumerate() {
        let fence = match state.bindings.get(&node) {
            Some(Binding::Placed(instance, role)) => {
                let allowed = segment_scheduling
                    && matches!(role, ArrayRole::Cell | ArrayRole::Spill)
                    && instance
                        .plan()
                        .parallel_call_limit(&state.callables)
                        .is_some();
                parallel |= allowed && instance.plan().has_user_calls();
                instance.plan().has_user_calls()
                    && !allowed
                    && !(overlap_scheduling
                        && instance.plan().allows_concurrent_async(&state.callables))
            }
            Some(Binding::Refused(NotModeled::Compile(calc_fml::CompileError::NotModelled {
                gap: calc_fml::Gap::UnknownFunction { .. },
                ..
            }))) => inputs.definitions().macro_enabled(),
            _ => false,
        };
        if fence {
            segment += 1;
        }
        let own = segment;
        if fence {
            segment += 1;
        }
        places.insert(node, Place { rank, segment: own });
    }
    // An iterating recalculation, which can run many passes, has no use for it.
    if overlap_scheduling {
        progress.keep_journal();
    }
    Ok(RecalcWork {
        execution: None,
        iteration_reads: IterativeReads::default(),
        last_iteration: None,
        interest: Vec::new(),
        preferred: BTreeSet::new(),
        precedents: if parallel {
            scheduling_precedents(state, inputs, &order)
        } else {
            Precedents::default()
        },
        places,
        segment_index: RefCell::default(),
        has_fences: segment != 0,
        overlap_scheduling,
        overlapping: false,
        external_idle: false,
        place_now: None,
        segment_scheduling,
        parallel_scheduling: parallel && segment_scheduling,
        preferred_quanta: 0,
        urgent_interest: false,
        service_clock: 0,
        last_service: BySlot::default(),
        linked_workbooks: state.linked_workbooks.clone(),
        linked_input_version: state.linked_input_version,
        external_input_version: state.contract.external_inputs,
        external_inputs: None,
        async_waits: BTreeMap::new(),
        async_resumed: BTreeSet::new(),
        evaluations: BTreeMap::new(),
        preliminary: BTreeSet::new(),
        semantic_waits: BTreeSet::new(),
        suspended: BTreeMap::new(),
        early_published: BTreeMap::new(),
        publication_fences: false,
        fence_flush: None,
        publication_sequence: 0,
        functions: None,
        references: None,
        rtd_connector: None,
        user_view: None,
        callable_bindings: state.callables.clone(),
        root_reason: if selection == EvalSelection::FormulaEntry {
            ReevaluationReason::FormulaEntry
        } else {
            ReevaluationReason::NewCommandDemand
        },
        boundary_caches,
        admission: admission.clone(),
        pass,
        requirements: state.contract.snapshot(),
        facts_version: state.contract.facts,
        events: vec![CalcEvent::Admitted(admission)],
        reused: 0,
        repairing_certificates: false,
        invalidated_outside: BTreeSet::new(),
        revision,
        generation: state.generation,
        edition: inputs.edition(),
        format_edits: state.format_edits,
        coordinates: state.contract.coordinates,
        calculation: Calculation::new(revision, CalcTick::new(state.last_tick), mode),
        environment: state.environment(),
        random_seed: state.random_seed,
        workbook_facts: state.workbook_facts.clone(),
        volatile_input_version: state.volatile_input_version,
        progress,
        order,
        next: 0,
        ready: VecDeque::new(),
        waiting: BTreeMap::new(),
        waits_on: BTreeMap::new(),
        settled: BTreeSet::new(),
        spills: SpillIndex::default(),
        blocked_spills: BTreeMap::new(),
        filled,
        dynamic,
        rewave: BTreeSet::new(),
        held_through: BTreeSet::new(),
        waves: 0,
        wave_start: None,
        sizing: BTreeMap::new(),
        local: EvalLocal::default(),
        failure: None,
        iteration,
        cyclic: BTreeSet::new(),
        range_refused,
        range_trials,
        same_values: false,
        iterates: Sweep {
            ranks: if iteration.enabled() {
                sheet_ranks(inputs)
            } else {
                BTreeMap::new()
            },
            ..Sweep::default()
        },
        sought: None,
        below: BTreeSet::new(),
        pass_start: BTreeMap::new(),
        passes: 0,
        iteration_complete: false,
        kept: BTreeSet::new(),
        kept_spread: false,
        table_sets: Default::default(),
    })
    .map(|mut work| {
        work.seek(state, cyclic, swept);
        if work.iterating()
            && selection.forces_all()
            && work
                .cyclic
                .iter()
                .all(|node| measured_range_scalar(state, inputs, *node))
        {
            // P14 eng16: direct reference callbacks get a provisional entry before
            // the scalar SCC sweeps, even when the file holds warm seed values.
            for &node in &work.order {
                if work.cyclic.contains(&node) {
                    continue;
                }
                let Some(Binding::Placed(instance, _)) = state.bindings.get(&node) else {
                    continue;
                };
                if !instance.plan().only_cached_user_calls(&state.callables)
                    || instance
                        .plan()
                        .name_bindings()
                        .iter()
                        .any(|proof| proof.resolved.is_some())
                {
                    continue;
                }
                let references = instance.plan().provisional_references(&state.callables);
                if references.iter().any(|&index| {
                    instance.areas()[index].is_ok_and(|area| {
                        work.cyclic
                            .iter()
                            .any(|producer| area.contains(live_anchor(state, *producer)))
                    })
                }) {
                    work.preliminary.insert(node);
                }
            }
            let prefix: Vec<_> = work
                .order
                .iter()
                .copied()
                .filter(|node| work.preliminary.contains(node))
                .collect();
            work.order.splice(0..0, prefix);
        }
        if !work.range_refused.is_empty() {
            work.events.push(CalcEvent::TargetsRefused {
                command: work.admission.command,
                targets: work
                    .range_refused
                    .iter()
                    .map(|node| live_anchor(state, *node))
                    .collect(),
                construct: "cyclic targets in a Manual range calculation",
                owner: "dc-y2o",
            });
        }
        #[cfg(feature = "schedule-trace")]
        schedule_trace::record(&work, || ScheduleStep::Begin(wave_limit(state)));
        work
    })
}

fn iterative_range_refusal() -> StartError {
    StartError::NotModeledScope {
        construct: "iterative range calculation with circular formulas",
        owner: "dc-y2o",
    }
}

fn dynamic_range_failure() -> RecalcFailure {
    RecalcFailure::NotModeledScope {
        construct: "a dynamic circular reference in an iterative range calculation",
        owner: "dc-y2o",
    }
}

fn mixed_range_spill_failure() -> RecalcFailure {
    RecalcFailure::NotModeledScope {
        construct: "multi-cell spill placement in an iterative mixed range calculation",
        owner: "dc-y2o",
    }
}

/// An edit opens a successor. Candidate reads are checked against the new requirements, not
/// merely against cached values. Effects, volatiles and the legacy session boundaries are not
/// eligible for this pure-result reuse path.
///
/// This entry keeps an exact scope's coordinates only across ordinary cell edits. After an
/// address move, use `supersede_recalc_scoped` with the explicitly transformed scope. A caller
/// expressing cut/move as replacement cell edits must also supply that transformed scope.
pub fn supersede_recalc(
    state: &mut EngineState,
    inputs: &ModelRoot,
    previous: RecalcWork,
    mode: NumericMode,
) -> Result<RecalcWork, StartError> {
    if !matches!(previous.admission.scope, CalcScope::Workbook)
        && previous.coordinates != state.contract.coordinates
    {
        return Err(StartError::ScopeTransformRequired);
    }
    let scope = previous.admission.scope.clone();
    let selection = previous.admission.selection;
    supersede_recalc_scoped(state, inputs, previous, mode, scope, selection)
}

/// Replaces work with an explicitly requested scope/selection. SliceV1 salvages only dirty
/// successors: an inherited or newly requested ForceAll evaluates its pure targets again.
pub fn supersede_recalc_scoped(
    state: &mut EngineState,
    inputs: &ModelRoot,
    mut previous: RecalcWork,
    mode: NumericMode,
    scope: CalcScope,
    selection: EvalSelection,
) -> Result<RecalcWork, StartError> {
    let predecessor = previous.admission.command;
    let mut events = previous.take_events();
    previous.progress.spans.clear();
    // A result rounded to its cell's number format does not say so in its certificate.
    let rounded_before =
        previous.uses_displayed_precision() && previous.format_edits != state.format_edits;
    // A newly discovered dynamic read may not have been published into the graph yet.
    // Its certificate still invalidates that candidate and the graph's existing readers.
    let changed: BTreeSet<NodeId> = previous
        .progress
        .staged_results()
        .filter_map(|(node, result)| {
            let stamp = result.stamp()?;
            (rounded_before || !certificate_valid(
                state,
                inputs,
                &previous.progress,
                stamp,
                state.contract.facts,
            ))
            .then_some(node)
        })
        .filter(|node| state.node(*node).is_some())
        .collect();
    if !changed.is_empty() {
        let affected = dirty_closure(state, inputs, changed, &|node| {
            invalidation_areas(state, inputs, node)
        })
        .members()
        .to_vec();
        state.contract.invalidate(affected);
    }
    let poststate = if matches!(scope, CalcScope::Range(_)) && selection.forces_all() {
        previous.admission.range_post_state
    } else {
        RangePostState::Satisfied
    };
    let mut next = begin_with_scope(state, inputs, mode, scope, selection, true, poststate)?;
    if previous.admission.range_post_state == crate::contract::RangePostState::StillRequired
        && matches!(next.admission.scope, CalcScope::Range(_))
        && next.admission.selection.forces_all()
    {
        next = next.with_manual_range_poststate();
    }
    next.admission.predecessor = Some(predecessor);
    let terminal = previous.completion(
        CompletionOutcome::Superseded {
            by: next.admission.command,
        },
        ReadViewId(state.generation),
        None,
    );
    events.push(CalcEvent::Superseded(terminal));
    events.push(CalcEvent::Admitted(next.admission.clone()));
    events.extend(
        next.events
            .drain(..)
            .filter(|event| !matches!(event, CalcEvent::Admitted(_))),
    );
    next.events = events;
    let force = next.admission.selection.forces_all();
    // Live data came in between and nothing else did: an add-in's function that doesn't read it isn't called again.
    let only_inputs = previous.revision == state.revision() && previous.callables_current(state);
    let mut candidates: BTreeMap<NodeId, FormulaResult> = std::mem::take(&mut previous.progress)
        .into_staged()
        .collect();
    let mut ordered = previous.order.clone();
    ordered.extend(
        candidates
            .keys()
            .filter(|node| !previous.order.contains(node))
            .copied(),
    );
    for node in ordered {
        let Some(mut result) = candidates.remove(&node) else {
            continue;
        };
        let Some(stamp) = result.stamp().cloned() else {
            continue;
        };
        let at = stamp.locus;
        let eligible = !force
            && previous.failure.is_none()
            && !previous.cyclic.contains(&node)
            && next.progress.is_scheduled(node)
            && !state.volatile.contains(&node)
            && !stamp.reads.legacy_boundary
            && !stamp.reads.uses_boundary_cache
            && !stamp.reads.uses_imported_cache
            && result.calculated().is_some_and(|(_, calculation)| {
                !calculation.held_by_circular_rule()
                    && !calculation.reads_external_links()
                    && calculation.mode() == next.calculation.mode()
            })
            && matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if only_inputs || !instance.plan().has_user_calls());
        let output_region = previous
            .spills
            .get(at)
            .map(Spill::area)
            .or_else(|| previous.blocked_spills.get(&at).copied());
        let output_ok = output_region.is_none_or(|region| {
            // Reuse does not choose a winner against another unresolved spill producer.
            !state.bindings.spill_iter().any(|(&other, binding)| {
                other != node
                    && next.progress.is_scheduled(other)
                    && !next.progress.is_evaluated(other)
                    && matches!(binding, Binding::Placed(_, ArrayRole::Spill))
                    && state.node(other).is_some_and(|record| {
                        record.anchor().sheet() == region.sheet()
                            && record.anchor().row() <= region.last().row()
                            && record.anchor().column() <= region.last().column()
                    })
            })
        });
        if !eligible
            || !output_ok
            || !certificate_valid(state, inputs, &next.progress, &stamp, next.facts_version)
        {
            next.events.push(CalcEvent::Rejected { at });
            continue;
        }
        let computed_by = match stamp.origin {
            StampOrigin::Evaluated { .. } => stamp.made.pass.command,
            _ => {
                next.events.push(CalcEvent::Rejected { at });
                continue;
            }
        };
        let mut certified = stamp;
        certified.certified = Some(Arc::new(PassFacts {
            pass: next.pass,
            observed: ObservationFrontier {
                model: next.admission.admitted.model,
                results: ReadViewId(state.generation),
                inputs: next.admission.admitted.external_through,
            },
            ..*certified.made
        }));
        certified.required = state.contract.requirement(node).required;
        result.set_stamp(certified);
        let done = Done {
            result,
            spill: previous.spills.get(at).cloned(),
            blocked: previous.blocked_spills.get(&at).copied(),
            dynamic: previous.dynamic.get(node).cloned().unwrap_or_default(),
        };
        stage(state, inputs, &mut next, node, done);
        next.reused += 1;
        next.events.push(CalcEvent::Reused {
            at,
            computed_by,
            certified_for: next.admission.command,
        });
    }
    carry_waiting_calls(state, inputs, &mut previous, &mut next);
    Ok(next)
}

/// Evaluates up to `budget` of the recalculation's remaining nodes, each through CalcFml's
/// evaluator reading through the engine's reader, with `observer` shown every run the evaluation
/// receives and what the evaluator reports of each call it runs, each reference it resolves from
/// text and the outcome it returns (see [`ReadObserver`]), and stages each result:
///
/// - a value a cell holds (a finite number, a text, a logical or an error) is staged as
///   calculated, by this recalculation's tick, at its revision and under its mode; an array
///   formula's anchor is staged with the value it shows, and its spill beside it;
/// - a formula CalcFml refused to compile, a typed refusal of the evaluation (a function fault,
///   an input the reader cannot supply, a range where one value is needed, a final sum near zero)
///   and any other value are staged as not modelled;
/// - an evaluation that read a cell this recalculation has yet to calculate (a formula cell, or a
///   cell the spill of a formula not yet evaluated may fill) is discarded, and the formula waits
///   for that cell ([`ReadObserver::deferred`]); one that would wait on itself is staged as not
///   modelled;
/// - a read the observer stops, a read that breaks the reader contract, or a read of a formula
///   cell one of the formula's own placed references names, which the order should have
///   evaluated first, fails the recalculation.
///
/// A literal cell's value is read from the snapshot's page. A formula cell's value is read from
/// what this recalculation staged for it, or else from the published result when that was
/// calculated; a file cache or a result not modelled is read as a cell the reader cannot supply.
/// A cell that holds no input reads as the value a staged or published spill fills it with,
/// and otherwise as blank, or as not available when it is an unloaded cell or lies in the
/// file's area of an array formula whose result is not calculated. The observer cannot change
/// any of these (see [`ReadObserver`]). A step after a failure, or against a state or snapshot
/// that has moved on, evaluates nothing.
pub fn step(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    budget: WorkBudget,
    observer: &mut dyn ReadObserver,
) -> RecalcProgress {
    if work.admission.destination != state.destination {
        work.failure = Some(RecalcFailure::WrongDestination);
    }
    work.progress.spans.begin();
    let view = crate::span_memo::SpanView::of(state, Some(&work.requirements));
    work.progress.settle_under(view);
    if work.failure.is_none()
        && (state.revision() != work.revision
            || inputs.revision() != work.revision
            || inputs.edition() != work.edition
            || state.generation != work.generation
            || !work.inputs_current(state)
            || !work.callables_current(state)
            || state.environment != work.environment.map(Into::into))
    {
        work.failure = Some(RecalcFailure::Superseded {
            revision: work.revision,
        });
    }
    work.local.quantum = if budget == WorkBudget::UNLIMITED {
        usize::MAX
    } else {
        1024
    };
    #[cfg(not(target_arch = "wasm32"))]
    if budget == WorkBudget::UNLIMITED && parallel::eligible(state, inputs, work, &*observer) {
        parallel::evaluate_levels(state, inputs, work, &mut *observer);
    }
    let mut evaluations = 0;
    while work.failure.is_none() && evaluations < budget.evaluations {
        // `publish_ready` publishes nothing while a cycle stands or a rewave is queued, so a fence cannot
        // be flushed then; stopping here would leave the step without progress for ever (a workbook
        // with a macro call to separate segments and a circular reference never completed).
        if work.publication_fences
            && work.has_fences
            && work.segment_scheduling
            && work.waves == 0
            && work.cyclic.is_empty()
            && work.rewave.is_empty()
            && let Some(segment) = active_segment(work)
            && unpublished_before(work, segment)
        {
            work.fence_flush = Some(segment);
            break;
        }
        let Some(node) = next_node(state, inputs, work) else {
            #[cfg(feature = "schedule-trace")]
            schedule_trace::record(work, || ScheduleStep::Spent);
            if !work.async_waits.is_empty() {
                break;
            }
            if queue_certificate_repairs(state, inputs, work) {
                #[cfg(feature = "schedule-trace")]
                schedule_trace::record(work, || ScheduleStep::Repair);
                continue;
            }
            break;
        };
        #[cfg(feature = "schedule-trace")]
        schedule_trace::record(work, || ScheduleStep::Take(node.slot()));
        evaluations += 1;
        process(state, inputs, work, node, &mut *observer);
        // A newly promoted scalar gets a publication opportunity before another off-interest
        // continuation resumes, even when the caller supplied a larger finite budget.
        if budget != WorkBudget::UNLIMITED
            && work.urgent_interest
            && work.preferred.contains(&node)
            && work.progress.is_evaluated(node)
            && matches!(
                state.bindings.get(&node),
                Some(Binding::Placed(_, ArrayRole::Cell))
            )
        {
            break;
        }
    }
    if work.failure.is_none()
        && work.remaining() == 0
        && queue_certificate_repairs(state, inputs, work)
    {
        #[cfg(feature = "schedule-trace")]
        schedule_trace::record(work, || ScheduleStep::Repair);
    }
    if work.failure.is_none() && !work.async_waits.is_empty() {
        work.external_idle =
            !work.overlapping || !work.can_overlap_async() || choose_node(state, work).is_none();
    }
    let progress = work.progress();
    if let RecalcProgress::Pending { remaining } = progress {
        work.events.push(CalcEvent::Yielded {
            pass: work.pass,
            remaining,
        });
    }
    progress
}

/// Evaluates `node` on this thread and stages what it gives: a result, a formula a cycle leaves
/// uncalculated, a wait, or the recalculation's failure.
fn process(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    node: NodeId,
    observer: &mut dyn ReadObserver,
) {
    work.service_clock = work
        .service_clock
        .checked_add(1)
        .expect("service age exhausted");
    let quantum = work.local.quantum;
    if (work.local.activation.is_some() || work.local.placement.is_some())
        && work.local.current_node.get() != Some(node)
    {
        let previous = work
            .local
            .current_node
            .get()
            .expect("a suspended activation has a target");
        work.suspended
            .insert(previous, std::mem::take(&mut work.local));
    }
    if let Some(local) = work.suspended.remove(&node) {
        work.local = local;
    }
    work.local.quantum = quantum;
    if work.local.placement.is_none()
        && let Some((limit, held)) = parallel_reservations(state, work)
        && !held.contains(&node)
        && matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if instance.plan().has_user_calls())
        && parallel_limit(state, node).is_none_or(|own| held.len() >= limit.min(own))
    {
        let done = refused(
            work,
            NotModeled::Evaluation(EvalFault::NotModelled {
                construct: "a scalar callback admission without an available pool slot",
                owner: "dc-snz.23",
            }),
        );
        stage(state, inputs, work, node, done);
        return;
    }
    let attempt = evaluate_node(state, inputs, work, node, &mut *observer);
    let reads = std::mem::take(&mut work.local.iteration_reads);
    if !reads.entries.is_empty() {
        work.join_sweep(state, node);
    }
    work.iteration_reads.append(reads);
    if work.local.entered_evaluator
        && let Some(trace) = &mut work.execution
    {
        trace.observe(work.pass.ordinal, false, [live_anchor(state, node)]);
    }
    apply(state, inputs, work, node, attempt, observer);
    // The age of a node counts only while it waits for another turn.
    if !work.progress.is_evaluated(node) {
        work.last_service.insert(node, work.service_clock);
    }
}

/// Retain the finished invocation before admitting a semantic reevaluation.
fn record_reevaluation(
    state: &EngineState,
    work: &mut RecalcWork,
    node: NodeId,
    reason: ReevaluationReason,
) {
    let previous = root_invocation(state, &shared_of!(work), node);
    let invocations = work
        .local
        .effects
        .invocations()
        .iter()
        .map(|record| {
            let mut identity = previous.clone();
            identity.call_site = record.call_site;
            identity.occurrence = record.occurrence.clone();
            CallInvocation {
                identity,
                runtime: record.id,
                parent: record.parent,
                callable: record.callable,
                completed: record.completed,
                non_preemptible: record.non_preemptible,
            }
        })
        .collect();
    work.evaluations.insert(
        node,
        (
            previous
                .evaluation
                .checked_add(1)
                .expect("evaluation ordinal exhausted"),
            reason,
        ),
    );
    let next = root_invocation(state, &shared_of!(work), node);
    work.events.push(CalcEvent::Reevaluated {
        previous,
        next,
        invocations,
    });
    work.local = EvalLocal::default();
}

fn finish_preliminary(work: &mut RecalcWork, node: NodeId) {
    if !work.preliminary.remove(&node) {
        return;
    }
    let position = work.order[..work.next]
        .iter()
        .position(|entry| *entry == node)
        .expect("provisional prefix was selected");
    work.order.remove(position);
    work.next -= 1;
}

/// Stages what an evaluation of `node` gave.
fn apply(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    node: NodeId,
    attempt: Result<Attempt, RecalcFailure>,
    observer: &mut dyn ReadObserver,
) {
    match attempt {
        Ok(Attempt::Suspended) => {
            work.ready.push_front(node);
            #[cfg(feature = "schedule-trace")]
            schedule_trace::record(work, || ScheduleStep::Yield(node.slot()));
        }
        Ok(Attempt::NeedsOwner) => unreachable!("only a level worker returns NeedsOwner"),
        Ok(Attempt::AwaitExternal) => {
            let local = std::mem::take(&mut work.local);
            await_external(state, inputs, work, node, local);
        }
        Ok(Attempt::Done(done)) if work.preliminary.contains(&node) => {
            // The provisional entry ends without publishing its temporary value.
            // Its ordinary position remains in the first sweep and has a new identity.
            finish_preliminary(work, node);
            record_reevaluation(state, work, node, ReevaluationReason::ProvisionalArguments);
            if !matches!(done.result, FormulaResult::Calculated { .. }) || done.spill.is_some() {
                work.failure = Some(RecalcFailure::NotModeledScope {
                    construct: "an iterative provisional callback without a scalar result",
                    owner: "dc-y2o",
                });
            }
        }
        Ok(Attempt::Done(done)) => {
            if work.range_trials.contains(&node) && !admit_range_trial(work, node, &done) {
                return;
            }
            stage(state, inputs, work, node, done);
            if work.async_resumed.remove(&node) {
                work.open_pass(PassReason::AsyncDependents);
            }
        }
        Ok(Attempt::Reevaluate { on, cell, reason }) => {
            finish_preliminary(work, node);
            record_reevaluation(state, work, node, reason);
            work.semantic_waits.insert(node);
            // The previous invocation has ended. Its next evaluation and known consumers
            // follow the unresolved producer and the surviving observation fences. Install
            // that prefix before admitting the new cached view; never certify staged inputs
            // against an older installed frontier.
            let moved: BTreeSet<_> = dirty_closure(state, inputs, [node].into(), &|n| {
                invalidation_areas(state, inputs, n)
            })
            .members()
            .iter()
            .copied()
            .collect();
            let mut ranks: BTreeMap<_, usize> = work
                .places
                .iter()
                .map(|(node, place)| ((moved.contains(node), place.segment), 0))
                .collect();
            for (rank, value) in ranks.values_mut().enumerate() {
                *value = rank;
            }
            for (node, place) in work.places.iter_mut() {
                place.segment = ranks[&(moved.contains(node), place.segment)];
            }
            work.segment_index.get_mut().built = false;
            observer.deferred(live_anchor(state, node), cell);
            defer(state, inputs, work, node, on);
        }
        Ok(Attempt::EvaluatedHold(done)) => {
            work.kept.insert(node);
            work.add_cyclic(state, [node]);
            let extent = done.spill.as_ref().map(Spill::area);
            stage(state, inputs, work, node, done);
            if let Some(extent) = extent {
                hold_way_back(state, inputs, work, node, extent);
            }
        }
        Ok(Attempt::Kept) => keep(state, inputs, work, node),
        Ok(Attempt::RangeRefused) => exclude_range_reader(state, work, node),
        Ok(Attempt::Waits { on, cell }) => {
            // A prerequisite before callback entry retires the provisional
            // position too: dynamically discovered SCCs require unique members.
            finish_preliminary(work, node);
            if work.parallel_scheduling && parallel_limit(state, node).is_some() {
                // Static prerequisites were checked before entry. A callback's
                // additional prerequisite cannot consume an unreserved worker,
                // be retried as the same invocation, or be labelled circular.
                // The activation, its random stream and WEEKNUM state leave together (dc-cou15).
                work.local = EvalLocal::default();
                let done = refused(
                    work,
                    NotModeled::Evaluation(EvalFault::NotModelled {
                        construct: "a dynamic prerequisite inside a concurrent scalar callback",
                        owner: "dc-snz.23",
                    }),
                );
                stage(state, inputs, work, node, done);
                return;
            }
            observer.deferred(live_anchor(state, node), cell);
            defer(state, inputs, work, node, on);
        }
        Err(failure) => work.failure = Some(failure),
    }
}

/// Let `node` wait for the external answer its activation asks for, under a token of this work. Other
/// cells calculate meanwhile where they can.
fn await_external(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork, node: NodeId, local: EvalLocal) {
    let (runtime, request) = local
        .activation
        .as_ref()
        .and_then(calc_fml::EvalContinuation::pending_external)
        .expect("external wait owns a callable frame");
    let record = local
        .effects
        .invocations()
        .iter()
        .find(|r| r.id == runtime)
        .expect("admitted callable");
    let mut invocation = root_invocation(state, &shared_of!(work), node);
    invocation.call_site = record.call_site;
    invocation.occurrence = record.occurrence.clone();
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT
        .fetch_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |n| n.checked_add(1),
        )
        .expect("async token identity exhausted");
    let token = AsyncToken {
        destination: work.admission.destination,
        id,
        invocation,
        runtime,
        request,
        provider: record.callable,
        target: EvaluationTarget {
            workbook: state.contract.workbook,
            origin_revision: work.revision,
            formula_generation: state.contract.generation(node),
            node,
            locus: live_anchor(state, node),
        },
        required: work.requirements.get(&node).map_or(1, |r| r.required),
    };
    work.events.push(CalcEvent::AwaitingAsync(token.clone()));
    work.async_waits.insert(node, token);
    work.suspended.insert(node, local);
    if !work.overlapping && work.can_overlap_async() {
        work.overlapping = true;
        if work.precedents.is_empty() {
            work.precedents = scheduling_precedents(state, inputs, &work.order);
        }
    }
}

/// The calls of `previous` that wait for an answer, or have one they have not used yet, go on waiting in
/// `next` when what they read still stands, and so does the formula `previous` was in the middle of. New
/// external inputs replace a calculation while such a call waits (another cell's pushed value,
/// dc-26wtr.7), and the call must be neither made again nor lost.
fn carry_waiting_calls(state: &EngineState, inputs: &ModelRoot, previous: &mut RecalcWork, next: &mut RecalcWork) {
    if previous.failure.is_some()
        || previous.revision != state.revision()
        || next.admission.selection.forces_all()
        || !next.can_overlap_async()
        || !previous.callables_current(state)
        || state.environment != previous.environment.map(Into::into)
        // What the formula has worked out so far, and the arguments it passed, are of that processor.
        || previous.calculation.mode() != next.calculation.mode()
    {
        return;
    }
    let same_draws = previous.random_seed == next.random_seed
        && previous.environment.and_then(|environment| environment.now)
            == next.environment.and_then(|environment| environment.now);
    let waiting = std::mem::take(&mut previous.async_waits);
    let mut halfway = None;
    if let Some(node) = previous.local.current_node.get()
        && previous.local.activation.is_some()
    {
        halfway = Some(node);
        previous.suspended.insert(node, std::mem::take(&mut previous.local));
    }
    for (node, local) in std::mem::take(&mut previous.suspended) {
        let answered = previous.async_resumed.contains(&node) && local.placement.is_none();
        let halfway = halfway == Some(node) && local.placement.is_none() && !waiting.contains_key(&node);
        let stands = (waiting.contains_key(&node) || answered || halfway)
            && next.progress.is_scheduled(node)
            && !next.progress.is_evaluated(node)
            && !local.effects.volatile()
            // A function it called earlier may have taken the formula from the volatile ones, though what it
            // reads now is the time.
            && (same_draws
                || !matches!(state.bindings.get(&node),
                    Some(Binding::Placed(instance, _)) if instance.plan().reads_volatile_inputs()))
            && previous.requirements.get(&node).map_or(1, |held| held.required)
                == state.contract.requirement(node).required
            && local.effects.external_inputs().iter().all(|read| state.contract.external_read_stands(read))
            && reads_stand(state, inputs, &next.progress, &next.requirements, previous.facts_version, node, &local);
        if !stands {
            continue;
        }
        if answered || halfway {
            if answered {
                next.async_resumed.insert(node);
            }
            next.suspended.insert(node, local);
            next.ready.push_back(node);
        } else {
            await_external(state, inputs, next, node, local);
        }
    }
}

/// Whether the cells, names and facts that a suspended activation has read are as it read them.
fn reads_stand(
    state: &EngineState,
    inputs: &ModelRoot,
    progress: &Progress,
    requirements: &RequirementCut,
    facts_version: u64,
    node: NodeId,
    local: &EvalLocal,
) -> bool {
    local
        .read_stamps
        .iter()
        .all(|read| span_versions_at(state, progress, read.region, Some(requirements), Some(node)) == read.versions)
        && local
            .fact_reads
            .iter()
            .all(|read| fact_version(state, *read, facts_version) == fact_version(state, *read, state.contract.facts))
        && crate::contract::name_bindings_valid(inputs, &local.name_reads)
}

/// Retains an executed reader's historical result and releases its pure waiters.
/// Refusal does not establish SCC membership or satisfy a target requirement.
fn exclude_range_reader(state: &EngineState, work: &mut RecalcWork, node: NodeId) {
    exclude_range_target(
        state,
        work,
        node,
        "an executed reader of a refused cyclic value in a Manual range calculation",
    );
}

/// Takes the result of a formula on a circle whose way this time read no refused value. The others on circles are
/// tried again, for they may read this one. A refusal, and a result of several cells, leave the formula as it was.
fn admit_range_trial(work: &mut RecalcWork, node: NodeId, done: &Done) -> bool {
    let several = |area: GridArea| area.cell_count() > 1;
    if matches!(done.result, FormulaResult::NotModeled { .. })
        || done.spill.as_ref().is_some_and(|spill| several(spill.area()))
        || done.blocked.is_some_and(several)
    {
        work.local = EvalLocal::default();
        return false;
    }
    work.range_trials.remove(&node);
    work.range_refused.remove(&node);
    work.progress.schedule(node);
    for &other in &work.range_trials {
        if !work.waits_on.contains_key(&other) && !work.ready.contains(&other) {
            work.ready.push_back(other);
        }
    }
    true
}

fn exclude_range_target(
    state: &EngineState,
    work: &mut RecalcWork,
    node: NodeId,
    construct: &'static str,
) {
    if !work.range_refused.insert(node) {
        work.local = EvalLocal::default();
        return;
    }
    work.progress.exclude(node);
    work.local = EvalLocal::default();
    work.suspended.remove(&node);
    work.dynamic.remove(node);
    work.filled.remove(node);
    let at = live_anchor(state, node);
    work.spills.remove(at);
    work.blocked_spills.remove(&at);
    work.sizing.remove(&node);
    work.rewave.remove(&node);
    work.semantic_waits.remove(&node);
    work.ready.retain(|held| *held != node);
    if let Some(Wait { on, .. }) = work.waits_on.remove(&node)
        && let Some(waiters) = work.waiting.get_mut(&on)
    {
        waiters.retain(|held| *held != node);
    }
    if let Some(waiters) = work.waiting.remove(&node) {
        for waiter in waiters {
            if work.waits_on.remove(&waiter).is_some_and(|wait| wait.on == node)
                && !work.range_refused.contains(&waiter)
                && !work.ready.contains(&waiter)
            {
                work.ready.push_back(waiter);
            }
        }
    }
    work.events.push(CalcEvent::TargetsRefused {
        command: work.admission.command,
        targets: vec![at],
        construct,
        owner: "dc-y2o",
    });
}

/// Parallel evaluation of a recalculation's first wave on native platforms (dc-2m0).
///
/// The order the recalculation was given (the ready queue's) is cut into levels: a node's level is
/// one more than the highest level of the nodes of the closure it reads, by the readers the
/// ordering found (the readers cache), so no node reads, through an edge of the graph, a node of
/// its own level or a later one. Each level is evaluated on several threads through the one
/// evaluator ([`evaluate_with`]), every evaluation reading only what earlier levels staged
/// ([`EvalShared`], which no thread writes while a level runs) and writing only its own thread's
/// storage ([`EvalLocal`]); then this thread stages the results in the level's order of the
/// recalculation, which is where every write to the recalculation is made (`stage`, as the
/// one-thread route does). An evaluation that did not finish (it read a formula cell this
/// recalculation has yet to calculate, through a reference no edge knew of, or met a formula a
/// cycle left uncalculated) is dropped, and the formula is evaluated again on this thread in its
/// place in that order, with everything staged before it, as the one-thread route would at that
/// point; formulas released from waiting are evaluated before the next level, as the one-thread
/// route takes them before the order's next. A level of fewer formulas than the state's parallel
/// minimum (64 by default) is evaluated on this thread, and so is a first wave of fewer than
/// 1,024.
///
/// Array formulas (dc-dxm): the area an array formula fills or spills into decides what other
/// formulas read there, and which of two competing spills fills its area depends on which is
/// evaluated first. So each array formula of the order (a legacy array filling its area, or a
/// dynamic array that spills) is evaluated on this thread at its own place in the order, and the
/// levels are cut there: the formulas of the order before it, in their levels, are all staged
/// before it, those after it after it, and with them the formulas they released from waiting.
/// Each array formula is so evaluated with exactly the formulas before it in the order staged, as
/// on the one-thread route, and every other formula with every array formula before it staged and
/// none after it. When an array formula has to wait (its spill area holds a formula cell, or a
/// spill whose anchor, not yet evaluated, may move), the rest of the recalculation runs on one
/// thread from the formula after it.
///
/// A recalculation is evaluated this way only when nothing else in it depends on the order of
/// evaluation beyond its values: no circular reference and no iteration, no what-if data table, an
/// observer that observes nothing ([`ReadObserver::is_silent`]: an observer is shown evaluations
/// in order), and every node's readers known. Any other recalculation, and every one on wasm32,
/// runs on one thread. The values published are those of the one-thread route: each formula's
/// value depends only on the values it reads, and every value it reads was staged before its
/// level, or it is evaluated again on this thread.
#[cfg(not(target_arch = "wasm32"))]
mod parallel {
    use super::*;
    use crate::Unobserved;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// How many formulas a thread takes from a level at a time.
    const CHUNK: usize = 32;

    pub(super) fn eligible(
        state: &EngineState,
        inputs: &ModelRoot,
        work: &RecalcWork,
        observer: &dyn ReadObserver,
    ) -> bool {
        state.threads > 1
            && !work.has_fences
            && work.suspended.is_empty()
            && work.local.activation.is_none()
            && work.local.placement.is_none()
            && observer.is_silent()
            && work.failure.is_none()
            && work.next == 0
            && work.waves == 0
            && work.ready.is_empty()
            && work.waits_on.is_empty()
            && work.order.len() >= state.parallel_minimum.wave
            && !work.iteration.enabled()
            && work.cyclic.is_empty()
            && work.spills.is_empty()
            && inputs.definitions().data_tables().is_empty()
    }

    /// The positions of `order` grouped by level, or `None` when a node's readers are not known.
    pub(super) fn levels(state: &EngineState, order: &[NodeId]) -> Option<Levels> {
        const NONE: u32 = u32::MAX;
        let mut position = vec![NONE; state.nodes.len()];
        for (at, node) in order.iter().enumerate() {
            position[node.slot() as usize] = at as u32;
        }
        let cache = &state.readers_cache;
        let mut level = vec![0u32; order.len()];
        // The groups each position is read through (dc-1nbp.10), and, as (reader position,
        // group) pairs in position order, the groups each position reads.
        let mut ids: HashMap<ReadGroup, u32, BuildHasherDefault<crate::graph::BlockHasher>> =
            HashMap::default();
        // For each group the one that follows it, as in [`Closure::larger`].
        let mut larger: Vec<u32> = Vec::new();
        let mut produced: Vec<(u32, u32)> = Vec::new();
        let mut reads: Vec<(u32, u32)> = Vec::new();
        for (at, node) in order.iter().enumerate() {
            let (_, groups) = cache.get(*node, live_anchor(state, *node))?;
            for group in groups {
                // The group and those that follow it, as far as they are new.
                let mut next = Some(*group);
                let mut smaller: Option<u32> = None;
                while let Some(group) = next {
                    let known = ids.get(&group).copied();
                    let id = match known {
                        Some(id) => id,
                        None => {
                            let id = u32::try_from(ids.len()).expect("fewer than 2^32 groups");
                            reads.extend(
                                cache
                                    .group(group)?
                                    .iter()
                                    .map(|reader| position[reader.slot() as usize])
                                    .filter(|to| *to != NONE)
                                    .map(|to| (to, id)),
                            );
                            ids.insert(group, id);
                            larger.push(NO_GROUP);
                            id
                        }
                    };
                    match smaller {
                        Some(smaller) => larger[smaller as usize] = id,
                        None => produced.push((at as u32, id)),
                    }
                    smaller = Some(id);
                    next = if known.is_none() { state.index.larger_group(group) } else { None };
                }
            }
        }
        reads.sort_unstable();
        // The highest level, plus one, of the positions ordered so far that each group is read
        // through.
        let mut through = vec![0u32; ids.len()];
        let (mut read, mut made) = (0, 0);
        for (at, node) in order.iter().enumerate() {
            while read < reads.len() && reads[read].0 as usize == at {
                level[at] = level[at].max(through[reads[read].1 as usize]);
                read += 1;
            }
            let (readers, _) = cache.get(*node, live_anchor(state, *node))?;
            let next = level[at] + 1;
            for reader in readers {
                let to = position[reader.slot() as usize];
                // A reader the order puts first reads the node through an edge the order left
                // out (an order around a cycle keeps only the edges placed references make): it
                // waits for the node if it reads it before the node is staged. A group's reader
                // takes the levels of the group's producers ordered before it alone.
                if to != NONE && to as usize > at {
                    let held = &mut level[to as usize];
                    *held = (*held).max(next);
                }
            }
            while made < produced.len() && produced[made].0 as usize == at {
                // A group is read through each producer of the groups it follows: its level is
                // never below theirs, so the first that is high enough ends the walk.
                let mut group = produced[made].1;
                while group != NO_GROUP && through[group as usize] < next {
                    through[group as usize] = next;
                    group = larger[group as usize];
                }
                made += 1;
            }
        }
        let count = level.iter().max().map_or(0, |max| *max as usize + 1);
        let mut starts = vec![0usize; count + 1];
        for held in &level {
            starts[*held as usize + 1] += 1;
        }
        for at in 1..=count {
            starts[at] += starts[at - 1];
        }
        let mut grouped = vec![0usize; level.len()];
        let mut next = starts.clone();
        for (at, held) in level.iter().enumerate() {
            grouped[next[*held as usize]] = at;
            next[*held as usize] += 1;
        }
        Some(Levels {
            level,
            starts,
            grouped,
        })
    }

    /// Whether `node` is an array formula: a legacy one filling its area, or a dynamic one that
    /// spills.
    fn is_array(state: &EngineState, node: NodeId) -> bool {
        matches!(
            state.bindings.get(&node),
            Some(Binding::Placed(
                _,
                ArrayRole::LegacyFill(_) | ArrayRole::Spill
            ))
        )
    }

    pub(super) fn evaluate_levels(
        state: &EngineState,
        inputs: &ModelRoot,
        work: &mut RecalcWork,
        observer: &mut dyn ReadObserver,
    ) {
        // The levels of the order of every formula are kept with it (dc-dxm).
        let found;
        let kept = &state.readers_cache;
        let levels = if kept.full_order.as_ref() == Some(&work.order) {
            kept.full_levels
                .get_or_init(|| levels(state, &work.order))
                .as_ref()
        } else {
            found = levels(state, &work.order);
            found.as_ref()
        };
        let Some(levels) = levels else {
            return;
        };
        let mut locals: Vec<EvalLocal> = (0..state.threads).map(|_| EvalLocal::default()).collect();
        let arrays: Vec<usize> = if inputs.definitions().arrays().next().is_none() {
            Vec::new()
        } else {
            (0..work.order.len())
                .filter(|at| is_array(state, work.order[*at]))
                .collect()
        };
        if arrays.is_empty() {
            for held in 0..levels.starts.len() - 1 {
                let positions = &levels.grouped[levels.starts[held]..levels.starts[held + 1]];
                run_level(state, inputs, work, positions, &mut locals, &mut *observer);
            }
        } else {
            let mut from = 0;
            let mut positions = Vec::new();
            for &array in arrays.iter().chain(std::iter::once(&work.order.len())) {
                // The formulas between two array formulas, by level, each level in the order's
                // order.
                let between = &levels.level[from..array];
                if let (Some(low), Some(high)) = (between.iter().min(), between.iter().max()) {
                    let mut starts = vec![0usize; (high - low) as usize + 2];
                    for held in between {
                        starts[(held - low) as usize + 1] += 1;
                    }
                    for at in 1..starts.len() {
                        starts[at] += starts[at - 1];
                    }
                    positions.clear();
                    positions.resize(between.len(), 0);
                    let mut next = starts.clone();
                    for (offset, held) in between.iter().enumerate() {
                        let bucket = (held - low) as usize;
                        positions[next[bucket]] = from + offset;
                        next[bucket] += 1;
                    }
                    for bucket in 0..starts.len() - 1 {
                        let level = &positions[starts[bucket]..starts[bucket + 1]];
                        run_level(state, inputs, work, level, &mut locals, &mut *observer);
                    }
                }
                if work.failure.is_some() || array == work.order.len() {
                    break;
                }
                let node = work.order[array];
                if !work.progress.is_evaluated(node) && !work.waits_on.contains_key(&node) {
                    process(state, inputs, work, node, &mut *observer);
                    drain(state, inputs, work, &mut *observer);
                }
                if work.waits_on.contains_key(&node) {
                    // The one-thread route goes on from the formula after it.
                    work.next = array + 1;
                    return;
                }
                from = array + 1;
            }
        }
        // Every node of the order was evaluated or waits; the one-thread route takes what is
        // left (the waits, the formulas a cycle left waiting).
        work.next = work.order.len();
    }

    type LevelAttempt = (Result<Attempt, RecalcFailure>, bool);

    /// Evaluates one level's formulas (`positions` of the order, in its order), on several threads
    /// when there are enough of them, stages each in that order, and then evaluates the formulas
    /// they released from waiting.
    fn run_level(
        state: &EngineState,
        inputs: &ModelRoot,
        work: &mut RecalcWork,
        positions: &[usize],
        locals: &mut [EvalLocal],
        observer: &mut dyn ReadObserver,
    ) {
        if work.failure.is_some() {
            return;
        }
        if positions.len() < state.parallel_minimum.level {
            for &at in positions {
                if work.failure.is_some() {
                    break;
                }
                let node = work.order[at];
                if released_first(state, inputs, work, node, observer) {
                    process(state, inputs, work, node, &mut *observer);
                }
            }
        } else {
            let attempts = evaluate_level(state, inputs, work, positions, locals);
            if let Some(trace) = &mut work.execution {
                let entries = positions
                    .iter()
                    .zip(&attempts)
                    .filter(|(_, attempt)| attempt.get().is_some_and(|(_, entered)| *entered))
                    .map(|(&position, _)| live_anchor(state, work.order[position]));
                trace.observe(work.pass.ordinal, locals.len() > 1, entries);
            }
            for (at, attempt) in positions.iter().zip(attempts) {
                let (attempt, _) = attempt
                    .into_inner()
                    .expect("every formula of the level was evaluated");
                if work.failure.is_some() {
                    break;
                }
                let node = work.order[*at];
                if !released_first(state, inputs, work, node, observer) {
                    continue;
                }
                match attempt {
                    Ok(Attempt::Done(done)) => stage(state, inputs, work, node, done),
                    // Evaluated again here, in its place in the order.
                    _ => process(state, inputs, work, node, &mut *observer),
                }
            }
        }
        drain(state, inputs, work, observer);
    }

    /// Evaluates the formulas an earlier formula of the level released, before `node`: `node` may read one of
    /// them, which then waits on `node` (a circular reference only the evaluations find). Whether `node` is still
    /// to be evaluated.
    fn released_first(
        state: &EngineState,
        inputs: &ModelRoot,
        work: &mut RecalcWork,
        node: NodeId,
        observer: &mut dyn ReadObserver,
    ) -> bool {
        drain(state, inputs, work, observer);
        work.failure.is_none() && !work.progress.is_evaluated(node) && !work.waits_on.contains_key(&node)
    }

    /// Evaluates the formulas released from waiting, as the one-thread route takes them before
    /// the order's next.
    fn drain(
        state: &EngineState,
        inputs: &ModelRoot,
        work: &mut RecalcWork,
        observer: &mut dyn ReadObserver,
    ) {
        while work.failure.is_none()
            && let Some(node) = work.ready.pop_front()
        {
            process(state, inputs, work, node, &mut *observer);
        }
    }

    /// The attempts of a level's formulas, in `positions`' order, evaluated on `locals.len()`
    /// threads against what earlier levels staged: each thread sets the attempts of the formulas
    /// it takes, at their places.
    fn evaluate_level(
        state: &EngineState,
        inputs: &ModelRoot,
        work: &RecalcWork,
        positions: &[usize],
        locals: &mut [EvalLocal],
    ) -> Vec<OnceLock<LevelAttempt>> {
        let shared = shared_of!(work);
        let order = &work.order;
        let cursor = AtomicUsize::new(0);
        let owner_depth = calc_fml::call_depth_limit();
        let attempts: Vec<OnceLock<LevelAttempt>> =
            positions.iter().map(|_| OnceLock::new()).collect();
        let worker = |local: &mut EvalLocal| {
            let mut silent = Unobserved;
            loop {
                let from = cursor.fetch_add(CHUNK, Ordering::Relaxed);
                if from >= positions.len() {
                    break;
                }
                for index in from..(from + CHUNK).min(positions.len()) {
                    let node = order[positions[index]];
                    local.entered_evaluator = false;
                    // A worker has no callable table: user calls run on the owner.
                    let attempt = if matches!(
                        state.bindings.get(&node),
                        Some(Binding::Placed(instance, _)) if needs_functions(state, instance.plan())
                    ) {
                        Ok(Attempt::NeedsOwner)
                    } else {
                        evaluate_with(
                            state,
                            inputs,
                            &shared,
                            local,
                            node,
                            None,
                            None,
                            None,
                            &mut silent,
                        )
                    };
                    let entered = local.entered_evaluator;
                    // The owner may have a stack for more nested calls than a worker.
                    let attempt = match attempt {
                        Ok(Attempt::Done(done)) if calc_fml::call_depth_limit() < owner_depth && done.is_too_deep() => {
                            Ok(Attempt::NeedsOwner)
                        }
                        attempt => attempt,
                    };
                    // Unfinished speculative work is replayed by process on the owner.
                    // Its continuation belongs to this node, never the worker's next one.
                    if !matches!(&attempt, Ok(Attempt::Done(_))) {
                        *local = EvalLocal::default();
                    } else {
                        debug_assert!(local.activation.is_none() && local.placement.is_none());
                    }
                    if attempts[index].set((attempt, entered)).is_err() {
                        unreachable!("each formula of a level is taken once");
                    }
                }
            }
        };
        // Merge once per worker. No shared counter on the cell read path.
        #[cfg(feature = "growth-counts")]
        let workers = std::sync::Mutex::new(crate::GrowthWork::default());
        std::thread::scope(|scope| {
            // Thread-bound callable activations stay on their owner. Pure workers create
            // their own scratch on entry; no activation is transferred across threads.
            for _ in 1..locals.len() {
                let worker = &worker;
                #[cfg(feature = "growth-counts")]
                let workers = &workers;
                scope.spawn(move || {
                    let mut local = EvalLocal::default();
                    worker(&mut local);
                    #[cfg(feature = "growth-counts")]
                    workers.lock().unwrap().merge(crate::take_growth_work());
                });
            }
            let own = locals.first_mut().expect("at least one thread");
            worker(own);
        });
        #[cfg(feature = "growth-counts")]
        workers.into_inner().unwrap().record();
        attempts
    }
}

/// Install interested scalars, or the completed prefix before an observation fence.
/// Prefix spills install values, ownership and removals in the same publication unit.
/// An unprovable prefix stops the command before any later callback can enter.
pub fn publish_ready(
    state: &mut EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
) -> Option<ValueDelta> {
    if work.admission.destination != state.destination {
        work.failure = Some(RecalcFailure::WrongDestination);
        return None;
    }
    work.progress.spans.clear();
    let flush = work.fence_flush;
    // While only waiting calls are left, everything that is finished shows.
    let waiting = work.publication_fences && work.overlapping && work.is_waiting_external();
    if work.failure.is_some()
        || work.preferred.is_empty() && flush.is_none() && !waiting
        || work.waves != 0
        || !work.rewave.is_empty()
        || work.iterating()
        || !work.cyclic.is_empty()
        || state.revision() != work.revision
        || inputs.revision() != work.revision
        || inputs.edition() != work.edition
        || state.generation != work.generation
        || !work.inputs_current(state)
        || !work.callables_current(state)
        || state.environment != work.environment.map(Into::into)
    {
        return None;
    }
    let before = crate::read::ObservationVersion::of(state);
    let in_prefix = |node| {
        flush.is_some_and(|segment| work.places.get(node).is_some_and(|own| own.segment < segment))
    };
    let mut candidates: Vec<_> = work
        .preferred
        .iter()
        .copied()
        .filter(|&node| work.progress.staged(node).is_some())
        .collect();
    if let Some(segment) = flush {
        // Every staged result before `unpublished` is published already.
        let index = segment_index(work);
        let end = segment.min(index.nodes.len());
        candidates.extend(
            index.nodes[index.unpublished.min(end)..end]
                .iter()
                .flatten()
                .copied()
                .filter(|node| {
                    !work.preferred.contains(node) && work.progress.staged(*node).is_some()
                }),
        );
    }
    if waiting {
        let held: BTreeSet<_> = candidates.iter().copied().collect();
        candidates.extend(
            work.progress
                .staged_results()
                .filter(|(node, result)| {
                    !held.contains(node) && !work.already_published(*node, result)
                })
                .map(|(node, _)| node),
        );
    }
    candidates.sort_by_key(|node| work.rank(*node));
    let empty = Progress::new(0);
    let mut changes = Vec::new();
    let mut differences = state
        .observe_result_differences
        .then(ResultDifferences::default);
    let mut spill_differences = crate::result::SpillDifferences::default();
    let mut spill_changes = Vec::new();
    let mut installed = Vec::new();
    let mut blocked_prefix = None;
    for node in candidates {
        let prefix = in_prefix(node);
        let at = live_anchor(state, node);
        if !prefix
            && (inputs.definitions().array(at).is_some_and(|array| {
                // One value in its own cell changes nothing about which cells are filled.
                !(waiting
                    && matches!(array.kind(), ArrayKind::Dynamic { .. })
                    && array.area().cell_count() == 1)
            })
                || state.spills.get(at).is_some()
                || work.spills.get(at).is_some())
        {
            continue;
        }
        let result = work
            .progress
            .staged(node)
            .expect("candidate came from staged results")
            .clone();
        let stamp = result.stamp();
        if work.already_published(node, &result) {
            continue;
        }
        let valid = stamp.is_some_and(|stamp| {
            certificate_valid_at(
                state,
                inputs,
                &empty,
                stamp,
                work.facts_version,
                Some(&work.requirements),
                work.volatile_input_version,
                &|_| false,
                // The call that waits for this prefix may itself fill an empty cell read here. Its readers are
                // calculated again when it does.
                &|at| {
                    prefix
                        && state.node_at(at).is_some_and(|producer| {
                            work.progress.is_scheduled(producer) && !work.progress.is_evaluated(producer)
                        })
                },
            )
        });
        let permitted = if prefix {
            valid || stamp.is_none() && matches!(result, FormulaResult::NotModeled { .. })
        } else {
            valid
                && stamp.is_some_and(|stamp| {
                    !stamp.reads.legacy_boundary
                        && !stamp.reads.external_cache
                        && !stamp.reads.uses_boundary_cache
                        && !stamp.reads.uses_imported_cache
                        && stamp.reads.absences.is_empty()
                })
                && matches!(result, FormulaResult::Calculated { ref calculation, .. } if !calculation.held_by_circular_rule())
        };
        if !permitted {
            if prefix {
                blocked_prefix = Some(at);
            }
            continue;
        }
        let previous_spill = state.take_spill(at);
        let before = previous_spill.as_ref().map(Spill::area);
        let after = work.spills.get(at).cloned();
        let after_area = after.as_ref().map(Spill::area);
        if let Some(spill) = after {
            state.spills.insert(spill);
        }
        if before != after_area {
            spill_changes.push(SpillChange {
                anchor: at,
                before,
                after: after_area,
            });
        }
        state.blocked_spills.remove(&at);
        if let Some(extent) = work.blocked_spills.get(&at) {
            state.blocked_spills.insert(at, *extent);
        }
        if let Some(stamp) = stamp {
            state
                .index
                .set_name_bindings(node, stamp.reads.names.clone());
        }
        state.contract.satisfy(node, stamp, work.pass);
        work.early_published.insert(node, result.shared_stamp().cloned());
        if let Some(volatile) = result
            .stamp()
            .and_then(|stamp| stamp.reads.udf_volatility)
            .map(|request| formula_volatile(state, node, request))
        {
            if volatile {
                state.volatile.insert(node);
            } else {
                state.volatile.remove(&node);
            }
        }
        if let Some(evidence) = &mut differences {
            let previous = state.result_of(node, at);
            evidence.record(at, previous, Some(&result));
            spill_differences.stage(previous_spill, previous, after_area);
        }
        state.publish_result(node, at, result);
        state.pending.remove(&node);
        state.entered.remove(&node);
        if work.admission.range_post_state == crate::contract::RangePostState::StillRequired {
            state.range_redemand.insert(node);
        } else {
            state.range_redemand.remove(&node);
        }
        if let Some(dynamic) = work.dynamic.get(node) {
            state.set_dynamic(node, dynamic.clone());
        }
        installed.push(node);
        changes.push(ValueChange::Published { at, node });
    }
    if changes.is_empty() {
        if let Some(at) = blocked_prefix {
            work.failure = Some(RecalcFailure::InvalidCertificate { at });
        }
        return None;
    }
    if !spill_changes.is_empty() {
        state.spill_epoch = state
            .spill_epoch
            .checked_add(1)
            .expect("occupancy version exhausted");
        for change in &spill_changes {
            for area in change.before.iter().chain(change.after.iter()) {
                state.contract.record_occupancy(*area, state.spill_epoch);
            }
        }
    }
    // Published certificates describe the installed topology. Keep their staged copies
    // identical, so finish neither installs them twice nor certifies old occupancy versions.
    for node in installed {
        if let Some(result) = state.results.of_mut(node) {
            result.rebase_occupancy(|region| state.contract.occupancy(region));
            work.early_published.insert(node, result.shared_stamp().cloned());
            work.progress.stage(node, result.clone());
        }
    }
    if !spill_changes.is_empty() && !work.invalidated_outside.is_empty() {
        let invalidated = std::mem::take(&mut work.invalidated_outside);
        state.contract.invalidate(invalidated.iter().copied());
        work.progress.observation_changes(invalidated.iter().copied());
        state.pending.extend(invalidated);
    }
    if blocked_prefix.is_none() {
        work.fence_flush = None;
    }
    state.advance_view();
    work.progress
        .advance_observation_view(before, crate::read::ObservationVersion::of(state));
    work.generation = state.generation;
    state.published_mode = Some(work.calculation.mode().clone());
    state.displayed_precision = work.uses_displayed_precision();
    work.publication_sequence = work
        .publication_sequence
        .checked_add(1)
        .expect("publication identity exhausted");
    let unit = PublicationUnitId {
        command: work.admission.command,
        sequence: work.publication_sequence,
    };
    changes.sort_by_key(|change| match change {
        ValueChange::Published { at, .. } | ValueChange::Removed { at, .. } => *at,
    });
    spill_changes.sort_by_key(|change| change.anchor);
    if let Some(evidence) = &mut differences {
        spill_differences.record(evidence, state, inputs);
    }
    let mut events = vec![CalcEvent::Published(unit)];
    if let Some(trace) = &work.execution {
        events.push(CalcEvent::ExecutionObserved(trace.clone()));
    }
    Some(
        ValueDelta::new(work.revision, work.calculation.tick(), changes)
            .with_differences(differences)
            .with_spill_changes(spill_changes)
            .with_events(events),
    )
}

/// Adds one calculated formula to what a recalculation covered.
fn count_covered(coverage: &mut ScopeCoverage, result: &FormulaResult) {
    match result {
        FormulaResult::Calculated { calculation, .. }
            if calculation.held_by_circular_rule() =>
        {
            coverage.held += 1
        }
        FormulaResult::Calculated { .. } => {
            coverage.calculated += 1;
            if let Some(stamp) = result.stamp() {
                coverage.boundary_cached += usize::from(stamp.reads.uses_boundary_cache);
                coverage.imported_cached += usize::from(stamp.reads.uses_imported_cache);
            }
            if result.stamp().is_none_or(|stamp| {
                stamp.reads.legacy_boundary || stamp.reads.external_cache
            }) {
                coverage.uncertified += 1;
            }
        }
        _ => coverage.refused += 1,
    }
}

/// Publishes a completed recalculation: each evaluated node's staged result replaces its published
/// one, with its spill and its dynamic prerequisites; the results and spills of formulas removed
/// since the last publication are removed, the evaluated nodes are no longer pending, and the
/// published generation's numeric mode is the recalculation's. Returns what changed. A
/// failed, incomplete or superseded work installs no further unit; earlier units stay installed.
pub fn finish(
    state: &mut EngineState,
    inputs: &ModelRoot,
    work: RecalcWork,
) -> Result<ValueDelta, RecalcFailure> {
    finish_or_keep(state, inputs, work).map_err(|kept| kept.0)
}

/// [`finish`], which gives the work back with the failure, for a receipt of what it had done.
pub fn finish_or_keep(
    state: &mut EngineState,
    inputs: &ModelRoot,
    mut work: RecalcWork,
) -> Result<ValueDelta, Box<(RecalcFailure, RecalcWork)>> {
    match can_install(state, inputs, &mut work) {
        Ok(()) => Ok(install(state, inputs, work)),
        Err(failure) => Err(Box::new((failure, work))),
    }
}

/// Whether the results of `work` are all there and proved for `state` as it is now.
fn can_install(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork) -> Result<(), RecalcFailure> {
    if work.admission.destination != state.destination {
        return Err(RecalcFailure::WrongDestination);
    }
    if let Some(failure) = &work.failure {
        return Err(failure.clone());
    }
    work.progress.spans.clear();
    let remaining = work.remaining();
    if remaining > 0 {
        return Err(RecalcFailure::Incomplete { remaining });
    }
    if state.revision() != work.revision
        || inputs.revision() != work.revision
        || inputs.edition() != work.edition
        || state.generation != work.generation
        || !work.inputs_current(state)
        || !work.callables_current(state)
        || state.environment != work.environment.map(Into::into)
    {
        return Err(RecalcFailure::Superseded {
            revision: work.revision,
        });
    }
    for node in results_to_prove(state, inputs, work) {
        if let Some(stamp) = work.progress.staged(node).and_then(FormulaResult::stamp) {
            if !certificate_valid_at(
                state,
                inputs,
                &work.progress,
                stamp,
                work.facts_version,
                Some(&work.requirements),
                work.volatile_input_version,
                &|_| false,
                &|_| false,
            ) {
                return Err(RecalcFailure::InvalidCertificate {
                    at: stamp.locus,
                });
            }
        }
    }
    Ok(())
}

/// Puts the proved results of `work` in the place of those before them.
fn install(state: &mut EngineState, inputs: &ModelRoot, mut work: RecalcWork) -> ValueDelta {
    // The state writes to its requirements below: without another holder of them, in place.
    work.requirements = RequirementCut::default();
    // The formulas are counted as they are installed: a look at each of them before would cost as much again.
    let mut coverage = ScopeCoverage {
        required: work.progress.scheduled() + work.range_refused.len(),
        refused: work.range_refused.len(),
        ..ScopeCoverage::default()
    };
    let unit = PublicationUnitId {
        command: work.admission.command,
        sequence: work
            .publication_sequence
            .checked_add(1)
            .expect("publication identity exhausted"),
    };
    // Validation is complete. Reserve the same globally unique view for the installed
    // results and their receipt, even when another destination advanced the sequence.
    state.advance_view();
    state.displayed_precision = work.uses_displayed_precision();
    // Each change is of a distinct cell: a published node's anchor, or a retired anchor whose
    // published result no live node there replaced. They are sorted by cell at the end.
    let mut changes: Vec<(CellKey, ValueChange)> = Vec::with_capacity(work.progress.scheduled());
    let mut differences = state
        .observe_result_differences
        .then(ResultDifferences::default);
    let mut spill_differences = crate::result::SpillDifferences::default();
    let mut spill_changes = Vec::new();
    let mut installed = Vec::new();
    // Those that read blank cells: which of them are blank is proved by the arrays as they are now.
    let mut read_blanks = Vec::new();
    let mut published = crate::slots::Slots::new(state.nodes.len(), work.progress.scheduled());
    for (node, result) in std::mem::take(&mut work.progress).into_staged() {
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        count_covered(&mut coverage, &result);
        published.insert(node.slot(), ());
        let at = live_anchor(state, node);
        installed.push(node);
        if result.stamp().is_some_and(|stamp| !stamp.reads.absences.is_empty()) {
            read_blanks.push(node);
        }
        if work.already_published(node, &result) {
            continue;
        }
        let previous_spill = state.take_spill(at);
        let before = previous_spill.as_ref().map(Spill::area);
        let after = work.spills.get(at).cloned();
        let after_area = after.as_ref().map(Spill::area);
        if let Some(spill) = after {
            state.spills.insert(spill);
        }
        if before != after_area {
            spill_changes.push(SpillChange {
                anchor: at,
                before,
                after: after_area,
            });
        }
        state.blocked_spills.remove(&at);
        if let Some(extent) = work.blocked_spills.get(&at) {
            state.blocked_spills.insert(at, *extent);
        }
        if let Some(stamp) = result.stamp() {
            state
                .index
                .set_name_bindings(node, stamp.reads.names.clone());
        }
        state.contract.satisfy(node, result.stamp(), work.pass);
        if let Some(volatile) = result
            .stamp()
            .and_then(|stamp| stamp.reads.udf_volatility)
            .map(|request| formula_volatile(state, node, request))
        {
            if volatile {
                state.volatile.insert(node);
            } else {
                state.volatile.remove(&node);
            }
        }
        if let Some(evidence) = &mut differences {
            let previous = state.result_of(node, at);
            evidence.record(at, previous, Some(&result));
            spill_differences.stage(previous_spill, previous, after_area);
        }
        state.publish_result(node, at, result);
        changes.push((at, ValueChange::Published { at, node }));
    }
    state
        .range_redemand
        .retain(|node| published.get(node.slot()).is_none());
    if work.admission.range_post_state == crate::contract::RangePostState::StillRequired {
        state.range_redemand.extend(installed.iter().copied());
    }
    // The published nodes are no longer pending, nor entered since the last publication: each set
    // is built anew from the nodes that stay, in node order, which builds it in one pass (dc-dxm),
    // rather than by removing the published nodes one at a time.
    let stays = |node: &NodeId| {
        state.contract.requirement(*node).required != state.contract.requirement(*node).satisfied
            || published.get(node.slot()).is_none()
    };
    state.pending = std::mem::take(&mut state.pending)
        .into_iter()
        .filter(stays)
        .collect();
    if state.volatile_input_version != work.volatile_input_version {
        state.pending.extend(state.volatile.iter().copied());
    }
    state.entered = std::mem::take(&mut state.entered)
        .into_iter()
        .filter(stays)
        .collect();
    // A circular Manual entry supplied a display for subsequent entries,
    // but no certificate. Keep it pending until a workbook calculation
    // resolves the cycle or publishes the hold. It is no longer a new
    // entry, so the next command can use its displayed value.
    if work.admission.selection == EvalSelection::FormulaEntry {
        state.pending.extend(work.kept.iter().copied());
    }
    for (node, dynamic) in std::mem::take(&mut work.dynamic).into_entries() {
        state.set_dynamic(node, dynamic);
    }
    for at in std::mem::take(&mut state.retired) {
        state.blocked_spills.remove(&at);
        if let Some((node, previous)) = state.results.take_orphan(at) {
            let spill = state.take_spill(at);
            let before = spill.as_ref().map(Spill::area);
            if let Some(evidence) = &mut differences {
                evidence.record(at, Some(&previous), None);
                spill_differences.stage(spill, Some(&previous), None);
            }
            if let Some(before) = before {
                spill_changes.push(SpillChange {
                    anchor: at,
                    before: Some(before),
                    after: None,
                });
            }
            changes.push((at, ValueChange::Removed { at, node }));
        }
    }
    state.released_spills.clear();
    if !spill_changes.is_empty() {
        state.spill_epoch = state
            .spill_epoch
            .checked_add(1)
            .expect("occupancy version exhausted");
    }
    for change in &spill_changes {
        for area in change.before.iter().chain(change.after.iter()) {
            state.contract.record_occupancy(*area, state.spill_epoch);
        }
    }
    for node in read_blanks {
        if let Some(result) = state.results.of_mut(node) {
            result.rebase_occupancy(|region| state.contract.occupancy(region));
        }
    }
    if !work.invalidated_outside.is_empty() {
        state
            .contract
            .invalidate(work.invalidated_outside.iter().copied());
        state.pending.extend(std::mem::take(&mut work.invalidated_outside));
    }
    let outcome = if coverage.refused == 0 && coverage.held == 0 && coverage.uncertified == 0 {
        CompletionOutcome::Complete
    } else {
        CompletionOutcome::Incomplete
    };
    let completion = work.completion_with(
        coverage,
        outcome,
        state.result_view(),
        Some(unit),
    );
    if work.iteration.enabled() {
        circles_excel_sees(state, inputs, &mut work.cyclic);
    }
    let was_circular = state.circular_cells();
    // With iteration off, a member whose evaluation never met the cycle (`=IF(C1>5,I1+1,7)` with C1 = 1)
    // was calculated, not held: Excel does not list it (dc-y2o.1, Q20).
    let unmet: BTreeSet<NodeId> = if work.iteration.enabled() {
        BTreeSet::new()
    } else {
        work.cyclic.difference(&work.kept).copied().collect()
    };
    if matches!(work.admission.scope, CalcScope::Workbook) {
        state.cycle_unmet = unmet;
        state.cycle_members = work.cyclic;
    } else {
        // Outside the scope, or in it and not calculated: with iteration off a sheet's circular cells keep
        // their values, and are circular still.
        let left_alone = |state: &EngineState, node: NodeId| {
            published.get(node.slot()).is_none()
                || !work.admission.scope.contains(live_anchor(state, node))
        };
        let mut outside_unmet = std::mem::take(&mut state.cycle_unmet);
        outside_unmet.retain(|node| {
            state.node(*node).is_some() && left_alone(state, *node)
        });
        outside_unmet.extend(unmet);
        state.cycle_unmet = outside_unmet;
        // A narrow command cannot discharge the known cyclic demand elsewhere.
        let outside = state
            .cycle_members
            .iter()
            .copied()
            .filter(|node| {
                state.node(*node).is_some() && left_alone(state, *node)
            })
            .collect::<BTreeSet<_>>();
        state.cycle_members = outside;
        state.cycle_members.extend(work.cyclic);
    }
    if work.admission.selection == EvalSelection::FormulaEntry {
        state.circular_before_entries.get_or_insert(was_circular);
        state.circular_reported = state.circular_reported.filter(|at| state.circular_cells().binary_search(at).is_ok());
    } else {
        let was_circular = state.circular_before_entries.take().unwrap_or(was_circular);
        update_circular_reported(state, &was_circular, &work.kept);
    }
    state.table_waits.calculated(|node: NodeId| published.get(node.slot()).is_some());
    // A narrower command, as the entry of one formula, leaves tables that are still to be calculated.
    if matches!(work.admission.scope, CalcScope::Workbook) {
        crate::table_waits::watch(state, inputs);
    }
    // One pass over a range says nothing about how the workbook's cycles were calculated.
    if work.admission.selection != EvalSelection::SinglePass {
        state.last_calculation_iterated = work.iteration.enabled();
    }
    state.published_mode = Some(work.calculation.mode().clone());
    spill_changes.sort_by_key(|change| change.anchor);
    if let Some(evidence) = &mut differences {
        spill_differences.record(evidence, state, inputs);
    }
    changes.sort_by_key(|(at, _)| *at);
    debug_assert!(
        changes.windows(2).all(|pair| pair[0].0 != pair[1].0),
        "one change per cell"
    );
    if let Some(iteration) = work.last_iteration.take() {
        work.events.push(CalcEvent::IterationObserved(iteration));
    }
    if let Some(trace) = work.execution.take() {
        work.events.push(CalcEvent::ExecutionObserved(trace));
    }
    work.events.push(CalcEvent::Published(unit));
    work.events.push(CalcEvent::Completed(completion.clone()));
    ValueDelta::new(
        work.revision,
        work.calculation.tick(),
        changes.into_iter().map(|(_, change)| change).collect(),
    )
    .with_differences(differences)
    .with_spill_changes(spill_changes)
    .with_completion(completion)
    .with_events(work.events)
}

/// Chooses the cell a host names as the circular reference after a publication (dc-y2o.1;
/// Worksheet.CircularReference): a single entry closing the first direct reference ring reports
/// the caller of the repeated read in the observed three- and four-cell rings (Q19 b3, Q23).
/// Otherwise a newly circular entry takes precedence, then the previous name while it stays
/// circular, then the first held member in saved chain order or cell order. Q19 a3 reports J1
/// after open and rebuild because I1, earlier in the saved chain, evaluates without a cycle.
/// Q19 b still has unresolved ordering after entries and breaks in sessions with multiple cycles,
/// and for closing a two-cell cycle.
fn update_circular_reported(
    state: &mut EngineState,
    was_circular: &[CellKey],
    kept: &BTreeSet<NodeId>,
) {
    let now = state.circular_cells();
    let entries = std::mem::take(&mut state.entry_log);
    let on_cycle = |at: &CellKey| now.binary_search(at).is_ok();
    state.circular_reported = if now.is_empty() {
        None
    } else if let Some(closer) = entries
        .iter()
        .rev()
        .find(|at| on_cycle(at) && was_circular.binary_search(at).is_err())
    {
        let caller = if entries.len() == 1 && was_circular.is_empty() {
            direct_ring_caller(state, *closer, kept)
        } else {
            None
        };
        Some(caller.unwrap_or(*closer))
    } else if let Some(named) = state.circular_reported.filter(on_cycle) {
        Some(named)
    } else {
        let held: BTreeSet<CellKey> = kept
            .iter()
            .filter(|node| state.node(**node).is_some())
            .map(|node| live_anchor(state, *node))
            .collect();
        state
            .calc_chain
            .iter()
            .flatten()
            .find(|at| held.contains(at) && on_cycle(at))
            .copied()
            .or_else(|| now.first().copied())
    };
}

/// Starting at the new entry, follow each held member's sole direct precedent back to the entry.
/// The caller is the cell immediately before the one that reads the entry again. A self-reference
/// has no such caller and the observed two-cell cycles need the calculation order as well.
fn direct_ring_caller(
    state: &EngineState,
    entry: CellKey,
    kept: &BTreeSet<NodeId>,
) -> Option<CellKey> {
    let mut reader = entry;
    let mut caller = None;
    for _ in 0..kept.len() {
        let node = state.node_at(reader).filter(|node| kept.contains(node))?;
        let [Prerequisite::Cell(precedent)] = state.node(node)?.prerequisites()? else {
            return None;
        };
        if *precedent == entry {
            return caller.filter(|caller| *caller != entry);
        }
        if precedent.sheet() != entry.sheet() {
            return None;
        }
        caller = Some(reader);
        reader = *precedent;
    }
    None
}

/// A copy of `state` in which every formula is bound, for what a formula reads before anything was calculated.
pub(crate) fn bound_copy(state: &EngineState, inputs: &ModelRoot) -> EngineState {
    let mut state = state.snapshot_for_save(crate::contract::CommandId { client_session: 0, sequence: 0 });
    let mut repeated_sources = HashMap::new();
    let nodes: Vec<(NodeId, CellKey)> = state.by_anchor.iter().map(|(at, node)| (*node, *at)).collect();
    for (node, at) in nodes {
        if state.bindings.contains_key(&node) {
            continue;
        }
        match inputs.cell(at) {
            Some(CellInput::Formula(text)) => bind(&mut state, inputs, node, at, text, &mut repeated_sources),
            _ if crate::data_table::is_table_cell(inputs, at) => bind_table_cell(&mut state, inputs, node, at),
            _ => {}
        }
    }
    state
}

pub(crate) fn live_anchor(state: &EngineState, node: NodeId) -> CellKey {
    state
        .node(node)
        .expect("a pending or scheduled node is live at the work's revision")
        .anchor()
}

/// Compiles and places the formula of `node`, anchored at `at`, and files its prerequisites. The
/// document holds a formula's text as a file stores it ([`FormulaText`]), so it is compiled as
/// such ([`compile_loaded_with`]). An array formula compiles in the dynamic-array form, which
/// lifts: a legacy (Ctrl+Shift+Enter) one fills its fixed area, a dynamic one spills.
fn bind<'a>(
    state: &mut EngineState,
    inputs: &ModelRoot,
    node: NodeId,
    at: CellKey,
    text: &'a FormulaText,
    repeated_sources: &mut HashMap<(SheetId, FormulaForm, &'a ExcelText), Arc<CompiledPlan>>,
) {
    let anchor = FormulaAnchor::new(at);
    let (form, role) = match inputs.definitions().array(at) {
        None => (
            text.form(),
            match text.form() {
                FormulaForm::Legacy => ArrayRole::Cell,
                FormulaForm::Dynamic => ArrayRole::Spill,
            },
        ),
        Some(array) => match array.kind() {
            ArrayKind::Legacy if array.area().cell_count() == 1 => {
                (FormulaForm::Dynamic, ArrayRole::LegacyCell)
            }
            ArrayKind::Legacy => (FormulaForm::Dynamic, ArrayRole::LegacyFill(array.area())),
            ArrayKind::Dynamic { .. } => (FormulaForm::Dynamic, ArrayRole::Spill),
        },
    };
    // A formula whose template was compiled before (a copy of a filled or shared formula) is
    // placed from that plan without being parsed; the plan is the one compiling it would give.
    // The stored UTF-16 text decoded into characters once (dc-dxm), for the template and, when
    // the template is new, the compilation; an unpaired surrogate refuses it.
    let (source, source_anchor) = match text.block() {
        Some(block) if text.member_at() == Some(at) => (
            block.source().source(),
            FormulaAnchor::new(block.source().anchor()),
        ),
        _ => (text.text(), anchor),
    };
    let name_trace = RefCell::new(Vec::new());
    let spelling = (at.sheet(), form, source);
    // A formula with a qualifier unbound at entry compiles against its own view of the sheets,
    // so it shares no plan with another formula of the same text (dc-s2nf4).
    let unbound = !text.unbound_sheets().is_empty();
    let binding = match repeated_sources.get(&spelling).filter(|_| !unbound) {
        Some(plan) => Binding::Placed(instantiate(plan, anchor), role),
        None => {
            let mut position_independent = false;
            let decoded: Result<Vec<char>, _> =
                char::decode_utf16(source.utf16_code_units().iter().copied()).collect();
            match decoded {
                Err(_) => Binding::Refused(NotModeled::FormulaText),
                Ok(chars) => {
                    let key = formula_template(&chars, source_anchor).map(|template| {
                        // `[Qty]` is read in the table around the formula, so that table is part
                        // of the key, and the text alone never stands for the plan (dc-05w1k).
                        position_independent =
                            template.position_independent && !template.reads_own_table;
                        let mut normalized = template.key;
                        if template.reads_own_table {
                            normalized.push_str(&own_table_key(inputs, source_anchor.cell()));
                        }
                        (
                            at.sheet(),
                            calc_doc_model::SemanticTemplateKey {
                                normalized_ir: normalized.into(),
                                placement: calc_doc_model::TemplatePlacement::Cell,
                                evaluation: form,
                            },
                        )
                    });
                    let prior = key
                        .as_ref()
                        .filter(|_| !unbound)
                        .and_then(|key| state.templates.get(key))
                        .filter(|plan| {
                            crate::contract::name_bindings_valid(inputs, plan.name_bindings())
                                && plan
                                    .callable_bindings()
                                    .iter()
                                    .all(|proof| state.callables.validates(proof))
                        });
                    #[cfg(feature = "growth-counts")]
                    if prior.is_none() || state.trace_nodes {
                        crate::GrowthWork {
                            visited: 0,
                            compiled: 1,
                        }
                        .record();
                    }
                    let plan = match prior {
                        Some(plan) if !state.trace_nodes => Ok(Arc::clone(plan)),
                        _ if state.trace_nodes => calc_fml::compile_loaded_traced_with_bindings(
                            &parse_formula(&chars.iter().collect::<String>()),
                            ReferenceNotation::A1,
                            source_anchor,
                            &SnapshotCatalog::traced(inputs, &name_trace).for_formula(text),
                            form,
                            &state.callables,
                        ),
                        _ => compile_loaded_with_bindings(
                            &parse_formula(&chars.iter().collect::<String>()),
                            ReferenceNotation::A1,
                            source_anchor,
                            &SnapshotCatalog::traced(inputs, &name_trace).for_formula(text),
                            &mut state.plans,
                            form,
                            &state.callables,
                        )
                        .inspect(|plan| {
                            if let Some(key) = key.filter(|_| !unbound) {
                                state.templates.insert(key, Arc::clone(plan));
                            }
                        }),
                    };
                    match plan {
                        Ok(plan) => {
                            // Inputs and callable bindings are fixed for this whole binding batch.
                            // Bound this fast lookup even if every formula has a different source.
                            if position_independent && !unbound && repeated_sources.len() < 4096 {
                                repeated_sources.insert(spelling, Arc::clone(&plan));
                            }
                            Binding::Placed(instantiate(&plan, anchor), role)
                        }
                        Err(error) => Binding::Refused(NotModeled::Compile(error)),
                    }
                }
            }
        }
    };
    let mut prerequisites = match &binding {
        Binding::Placed(instance, _) => {
            let plan = instance.plan();
            // Until the formula is evaluated its volatility is unknown: a name's body may carry
            // the token, and the evaluation decides (formula_volatile).
            if plan.reads_volatile_inputs() {
                state.volatile.insert(node);
            }
            // A subtotal that a name computes is no nested one: with InnerTotal `=SUBTOTAL(9,Grid!$A$1:$A$2)`
            // in A3, `=SUBTOTAL(9,A1:A3)` counts A3, a named LAMBDA alike, where a LAMBDA in the cell is left
            // out (Excel 16.0.20729, engine cases creator-subtotal-* and creator-aggregate-name).
            if plan.own_calls().any(|target| target.traits().is_subtotal) {
                state.subtotal_cells.insert(at);
            }
            let mut placed = prerequisites(instance, |area| is_table_data(inputs, area));
            // A call of a function nobody publishes compiles to #NAME? without its arguments, and the
            // formula still names their cells (dc-6c98a).
            if calls_unknown(plan) {
                for written in written_prerequisites(inputs, text, source, source_anchor, anchor) {
                    if !placed.contains(&written) {
                        placed.push(written);
                    }
                }
            }
            placed
        }
        // The same where such a call, anything else not modelled or a reference that leads nowhere, such as a table of
        // a workbook that isn't open, leaves the formula without a value.
        Binding::Refused(NotModeled::Compile(_)) => {
            written_prerequisites(inputs, text, source, source_anchor, anchor)
        }
        Binding::Refused(_) | Binding::DataTable(_) => Vec::new(),
    };
    let proofs = match &binding {
        Binding::Placed(instance, _) => instance.plan().name_bindings().to_vec(),
        _ => name_trace.into_inner(),
    };
    for bound in proofs.iter().filter_map(|proof| proof.resolved) {
        let edge = Prerequisite::Name(bound.id);
        if !prerequisites.contains(&edge) {
            prerequisites.push(edge);
        }
    }
    state.index.set_name_bindings(node, proofs);
    state
        .set_prerequisites(inputs, node, prerequisites)
        .expect("the snapshot is at the state's revision, the node is live, and every sheet came from the snapshot");
    state.bindings.insert(node, binding);
}

/// The table that holds the formula at `at`, as a part of its template key: the area, which no two
/// tables of a sheet share, or nothing outside every table.
pub(crate) fn own_table_key(inputs: &ModelRoot, at: CellKey) -> String {
    let tables = inputs.definitions().tables();
    match tables.iter().find(|table| table.area.contains(at)) {
        Some(table) => {
            let (first, last) = (table.area.first(), table.area.last());
            format!(
                "\u{2}{},{}:{},{}",
                first.row(),
                first.column(),
                last.row(),
                last.column()
            )
        }
        None => "\u{2}".to_owned(),
    }
}

/// Binds the cell `at` of a what-if data table: it reads its formula cell, the cells its row and
/// column values stand in, and its table's input cells.
fn bind_table_cell(state: &mut EngineState, inputs: &ModelRoot, node: NodeId, at: CellKey) {
    let table = *inputs
        .definitions()
        .data_table_containing(at)
        .expect("a table cell lies in a table");
    let mut prerequisites = Vec::new();
    if let Some((_, pairs)) = table.what_if(at).filter(|_| table.deleted() == [false; 2]) {
        // The input cell is no precedent of the table to Excel, and a change of one formula calculates the whole
        // table again (Excel 16.0.20729, engine cases trialdue-unread and other-trialform-control).
        prerequisites.extend(crate::table_waits::formulas(&table).map(|area| match area.cell_count() {
            1 => Prerequisite::Cell(area.first()),
            _ => Prerequisite::Area(area),
        }));
        for (_, from) in pairs {
            let prerequisite = Prerequisite::Cell(from);
            if !prerequisites.contains(&prerequisite) {
                prerequisites.push(prerequisite);
            }
        }
    }
    state
        .set_prerequisites(inputs, node, prerequisites)
        .expect("the snapshot is at the state's revision and the node is live");
    state.bindings.insert(node, Binding::DataTable(table));
}

/// What a placed formula reads: distinct placed references and bound definition identities.
///
/// Of a table's column a formula of that table's rows reads only the cell in its own row (`[@Qty]`), so a
/// change of one row reaches that row's formulas alone, and a row that builds on the row above makes no
/// circular reference.
/// `is_table_data` says which areas are rows of a table.
fn prerequisites(instance: &FormulaInstance, is_table_data: impl Fn(GridArea) -> bool) -> Vec<Prerequisite> {
    let own_row = instance.plan().own_row_references();
    let row = instance.anchor().cell().row();
    let mut out: Vec<Prerequisite> = Vec::with_capacity(instance.areas().len());
    for proof in instance.plan().name_bindings() {
        if let Some(bound) = proof.resolved {
            let edge = Prerequisite::Name(bound.id);
            if !out.contains(&edge) {
                out.push(edge);
            }
        }
    }
    for (index, (operand, placed)) in instance.plan().references().iter().zip(instance.areas()).enumerate() {
        let Ok(area) = placed else {
            continue;
        };
        let own = own_row.contains(&index)
            && (area.first().row()..=area.last().row()).contains(&row)
            && is_table_data(*area);
        let prerequisite = if own {
            area_prerequisite(own_row_of(*area, row))
        } else {
            shaped_prerequisite(&operand.shape, *area)
        };
        if !out.contains(&prerequisite) {
            out.push(prerequisite);
        }
    }
    out
}

/// Whether `area` is all data rows of one or more columns of a table.
fn is_table_data(inputs: &ModelRoot, area: GridArea) -> bool {
    inputs.definitions().tables().iter().any(|table| {
        table.sheet == area.sheet()
            && table.area.first().row() + table.header_rows == area.first().row()
            && table.area.last().row() - table.totals_rows == area.last().row()
            && (table.area.first().column()..=table.area.last().column()).contains(&area.first().column())
            && area.last().column() <= table.area.last().column()
    })
}

/// The cells of `area` in `row`, one of its rows.
fn own_row_of(area: GridArea, row: u32) -> GridArea {
    let cell = |column| CellKey::new(area.sheet(), row, column).expect("a cell of a placed area lies on the grid");
    GridArea::new(cell(area.first().column()), cell(area.last().column())).expect("one row of a placed area is an area")
}

/// Whether the plan holds a call of a function nobody publishes.
fn calls_unknown(plan: &CompiledPlan) -> bool {
    plan.callable_bindings().iter().any(|proof| proof.bound.is_none())
}

/// Those of a node's `placed` prerequisites its evaluation can read: not the cells named only in the
/// arguments of an unknown call, which make no circular reference in Excel (dc-6c98a).
fn read_prerequisites<'p>(
    state: &EngineState,
    node: NodeId,
    placed: &'p [Prerequisite],
) -> std::borrow::Cow<'p, [Prerequisite]> {
    match state.bindings.get(&node) {
        Some(Binding::Placed(instance, _)) if calls_unknown(instance.plan()) => {
            prerequisites(instance, |area| !placed.contains(&area_prerequisite(area))).into()
        },
        _ => placed.into(),
    }
}

/// The cells a formula's text names, read as `source` stands at `source_anchor` and placed at `anchor`.
fn written_prerequisites(
    inputs: &ModelRoot,
    text: &FormulaText,
    source: &ExcelText,
    source_anchor: FormulaAnchor,
    anchor: FormulaAnchor,
) -> Vec<Prerequisite> {
    let tree = parse_formula(&source.to_string_lossy());
    let snapshot = SnapshotCatalog::new(inputs);
    let catalog = snapshot.for_formula(text);
    let mut out = Vec::new();
    for site in calc_fml::bind_references(&tree, ReferenceNotation::A1, source_anchor, &catalog) {
        let Ok(operand) = site.binding else { continue };
        let Ok(area) = operand.instantiate(anchor) else { continue };
        let row = anchor.cell().row();
        let prerequisite = if site.this_row && (area.first().row()..=area.last().row()).contains(&row) {
            area_prerequisite(own_row_of(area, row))
        } else {
            shaped_prerequisite(&operand.shape, area)
        };
        if !out.contains(&prerequisite) {
            out.push(prerequisite);
        }
    }
    out
}

/// What a formula reads through one placed reference.
fn shaped_prerequisite(shape: &ReferenceShape, area: GridArea) -> Prerequisite {
    match shape {
        ReferenceShape::Rows { .. } => Prerequisite::AxisValue(axis_of(area, Axis::Rows)),
        ReferenceShape::Columns { .. } => Prerequisite::AxisValue(axis_of(area, Axis::Columns)),
        ReferenceShape::Cell(_) | ReferenceShape::Area { .. } | ReferenceShape::Deleted => area_prerequisite(area),
    }
}

/// One cell's prerequisite, or a rectangle's.
fn area_prerequisite(area: GridArea) -> Prerequisite {
    if area.cell_count() == 1 {
        Prerequisite::Cell(area.first())
    } else {
        Prerequisite::Area(area)
    }
}

/// The whole rows or columns of a placed area that spans every column or every row.
fn axis_of(area: GridArea, axis: Axis) -> AxisInterval {
    let (first, last) = match axis {
        Axis::Rows => (area.first().row(), area.last().row()),
        Axis::Columns => (area.first().column(), area.last().column()),
    };
    AxisInterval::new(area.sheet(), axis, first, last)
        .expect("a placed area's rows and columns lie on the grid")
}

/// The areas beside a node's anchor whose readers read the node's result: the area its published
/// spill fills, and the file's area of its array formula, which the engine may not have
/// calculated yet.
pub(crate) fn published_areas(
    state: &EngineState,
    inputs: &ModelRoot,
    node: NodeId,
) -> Vec<GridArea> {
    let at = live_anchor(state, node);
    let mut areas = Vec::new();
    if let Some(spill) = state.spills.get(at) {
        areas.push(spill.area());
    }
    if let Some(array) = inputs.definitions().array(at)
        && array.area().cell_count() > 1
        && !areas.contains(&array.area())
    {
        areas.push(array.area());
    }
    areas
}

/// Puts into `out`, in ID order and each once, the nodes that read the anchor of `node` or a cell
/// of one of `areas`. A formula that reads its own anchor is among them, a cycle; one that reads
/// only the cells its own result fills is not (its spill's own dynamic prerequisites are those
/// cells), and an evaluation that reads them finds the circular reference itself. Through the
/// unknown-shape reach of a dynamic array ([`invalidation_areas`]) only a reader that may read a
/// blank cell of it counts ([`may_read_blank_in`]).
fn readers_into(
    state: &EngineState,
    inputs: &ModelRoot,
    node: NodeId,
    areas: &[GridArea],
    out: &mut Vec<NodeId>,
) {
    out.clear();
    let anchor = live_anchor(state, node);
    for area in areas {
        if *area == unknown_shape_reach(anchor) {
            let mut reached = Vec::new();
            state.index.dependents_of_area(inputs, *area, &mut reached);
            reached.sort_unstable();
            reached.dedup();
            out.extend(
                reached
                    .into_iter()
                    .filter(|reader| may_read_blank_in(state, inputs, *reader, *area)),
            );
        } else {
            state.index.dependents_of_area(inputs, *area, out);
        }
    }
    out.retain(|reader| *reader != node);
    state
        .index
        .dependents_of_cell(inputs, live_anchor(state, node), out);
    if state.tables_deferred || state.table_waits.any() {
        out.retain(|reader| !state.table_cell_waits(inputs, *reader, live_anchor(state, *reader)));
    }
    out.sort_unstable();
    out.dedup();
}

/// [`readers_into`]'s readers of `node` as the reverse index keeps them (dc-1nbp.10): into
/// `direct`, in ID order and each once, the nodes that read a cell of one of `areas` (not `node`
/// itself) or the anchor through a cell edge; into `groups`, in order and each once, the shared
/// reads that cover the anchor (rectangles, whole rows or columns, 3-D spans), less those that
/// follow one given ([`crate::graph::ReverseIndex::larger_group`], [`with_larger`]), whose readers
/// [`group_readers_into`] gives. A reader may be among the direct ones and a group's, or among
/// several groups'.
fn grouped_readers_into(
    state: &EngineState,
    inputs: &ModelRoot,
    node: NodeId,
    areas: &[GridArea],
    direct: &mut Vec<NodeId>,
    groups: &mut Vec<ReadGroup>,
    blankless: &mut Blankless,
) {
    direct.clear();
    groups.clear();
    let anchor = live_anchor(state, node);
    for area in areas {
        if *area == unknown_shape_reach(anchor) {
            let mut reached = Vec::new();
            state.index.dependents_of_area(inputs, *area, &mut reached);
            reached.sort_unstable();
            reached.dedup();
            direct.extend(reached.into_iter().filter(|reader| {
                let none =
                    *blankless.entry(*reader).or_insert_with(|| reads_no_blank(state, inputs, *reader));
                debug_assert!(!none || !may_read_blank_in(state, inputs, *reader, *area));
                !none && may_read_blank_in(state, inputs, *reader, *area)
            }));
        } else {
            state.index.dependents_of_area(inputs, *area, direct);
        }
    }
    direct.retain(|reader| *reader != node);
    state.index.cell_dependents(anchor, direct);
    if state.tables_deferred || state.table_waits.any() {
        direct.retain(|reader| !state.table_cell_waits(inputs, *reader, live_anchor(state, *reader)));
    }
    direct.sort_unstable();
    direct.dedup();
    state.index.groups_of_cell(inputs, anchor, groups);
    groups.sort_unstable();
    groups.dedup();
}

/// Adds to `groups`, as [`grouped_readers_into`] gives them, the shared reads that follow them.
fn with_larger(state: &EngineState, groups: &mut Vec<ReadGroup>) {
    for at in 0..groups.len() {
        let mut next = state.index.larger_group(groups[at]);
        while let Some(group) = next {
            groups.push(group);
            next = state.index.larger_group(group);
        }
    }
    groups.sort_unstable();
    groups.dedup();
}

/// Puts into `out`, in ID order and each once, the nodes that read `group`, without data-table
/// cells while tables wait ([`readers_into`]).
fn group_readers_into(
    state: &EngineState,
    inputs: &ModelRoot,
    group: ReadGroup,
    out: &mut Vec<NodeId>,
) {
    out.clear();
    state.index.group_readers(group, out);
    if state.tables_deferred || state.table_waits.any() {
        out.retain(|reader| !state.table_cell_waits(inputs, *reader, live_anchor(state, *reader)));
    }
    out.sort_unstable();
    out.dedup();
}

/// Where a closure member's readers lie: its direct readers in [`Closure::edges`] and its groups
/// in [`Closure::member_groups`], each a start and a count.
#[derive(Clone, Copy, Debug)]
struct MemberEdges {
    start: u32,
    count: u32,
    groups_start: u32,
    groups_count: u32,
}

/// No group, in [`Closure::larger`].
const NO_GROUP: u32 = u32::MAX;

/// The dirty closure of a set of roots: its members, and each member's readers, kept by the
/// member's slot (dc-10d9: in place of a map from node to readers, which ordering a closure of
/// every formula built anew for every recalculation). A closure built without a reach filter
/// keeps the readers of a shared read once, as a group (dc-1nbp.10): a member's readers are its
/// direct readers and the readers of its groups, so a range that N formulas read gives its M
/// cells M group entries and the group N readers, not M x N edges.
pub(crate) struct Closure {
    slots: usize,
    /// The members, in ID order.
    members: Vec<NodeId>,
    /// Where each member's readers lie, at the member's slot; nothing at any other slot.
    readers: crate::slots::Slots<MemberEdges>,
    /// Every member's direct readers, each member's run in ID order, one after the other.
    edges: Vec<NodeId>,
    /// Every member's groups, as indices into `groups`, each member's run one after the other.
    member_groups: Vec<u32>,
    /// Where each group's readers lie in `group_edges` (start and count).
    groups: Vec<(u32, u32)>,
    /// The shared read each group is.
    group_keys: Vec<ReadGroup>,
    /// For each group the one that follows it, [`NO_GROUP`] for none: its shared read covers every
    /// cell the group's does, and a member is given the first of such groups alone, so a member's
    /// readers are also those of each group that follows one of its own (dc-h25d7.6).
    larger: Vec<u32>,
    /// Every group's readers, each group's run in ID order, one after the other; every one a
    /// member.
    group_edges: Vec<NodeId>,
}

impl Closure {
    /// The members, in ID order.
    pub(crate) fn members(&self) -> &[NodeId] {
        &self.members
    }

    fn edges_of(&self, node: NodeId) -> MemberEdges {
        *self.readers.get(node.slot()).expect("a closure member")
    }

    /// The direct readers of the member `node`, in ID order.
    fn readers(&self, node: NodeId) -> &[NodeId] {
        let edges = self.edges_of(node);
        &self.edges[edges.start as usize..(edges.start + edges.count) as usize]
    }

    /// The groups the member `node` is read through.
    fn groups_of(&self, node: NodeId) -> &[u32] {
        let edges = self.edges_of(node);
        &self.member_groups
            [edges.groups_start as usize..(edges.groups_start + edges.groups_count) as usize]
    }

    /// The groups the member `node` is read through with those that follow them, each perhaps more
    /// than once.
    fn every_group_of(&self, node: NodeId) -> impl Iterator<Item = u32> + '_ {
        let following = move |group: &u32| Some(self.larger[*group as usize]).filter(|next| *next != NO_GROUP);
        self.groups_of(node)
            .iter()
            .flat_map(move |group| std::iter::successors(Some(*group), following))
    }

    /// The readers of the group `group`, in ID order.
    fn group_readers(&self, group: u32) -> &[NodeId] {
        let (start, count) = self.groups[group as usize];
        &self.group_edges[start as usize..(start + count) as usize]
    }

    /// The closure without the edges `left_out`, from a member to readers of it.
    fn without(mut self, left_out: &BTreeMap<NodeId, BTreeSet<NodeId>>) -> Closure {
        for (node, out) in left_out {
            if self.readers.get(node.slot()).is_none() {
                continue;
            }
            let mut readers = self.all_readers(*node);
            readers.retain(|reader| !out.contains(reader));
            let bounded = |length: usize| u32::try_from(length).expect("no more edges than the closure");
            let (start, count) = (bounded(self.edges.len()), bounded(readers.len()));
            self.edges.extend(readers);
            let none = MemberEdges { start, count, groups_start: 0, groups_count: 0 };
            self.readers.insert(node.slot(), none);
        }
        self
    }

    /// Every reader of the member `node`, direct or through a group, in ID order and each once.
    fn all_readers(&self, node: NodeId) -> Vec<NodeId> {
        let mut readers = self.readers(node).to_vec();
        for group in self.every_group_of(node) {
            readers.extend_from_slice(self.group_readers(group));
        }
        if !self.groups_of(node).is_empty() {
            readers.sort_unstable();
            readers.dedup();
        }
        readers
    }

    /// The members with all their readers, as a map: groups expanded.
    #[cfg(test)]
    fn to_map(&self) -> BTreeMap<NodeId, Vec<NodeId>> {
        self.members
            .iter()
            .map(|node| (*node, self.all_readers(*node)))
            .collect()
    }

    /// The entries the closure holds: direct reader edges, group entries and group readers.
    #[cfg(test)]
    fn entry_count(&self) -> usize {
        self.edges.len() + self.member_groups.len() + self.group_edges.len()
    }
}

/// The dirty closure of `roots`: the roots and every node that reads the anchor of one, or a cell
/// of one of the areas `areas` gives for it, directly or through other nodes, each with the
/// nodes that read it. `inputs` is the snapshot at the state's revision.
/// Unknown dynamic-array shapes may reach any currently blank cell southeast of the anchor.
/// This widens invalidation/demand only; dependency ordering still uses actual graph edges.
pub(crate) fn invalidation_areas(
    state: &EngineState,
    inputs: &ModelRoot,
    node: NodeId,
) -> Vec<GridArea> {
    let mut areas = published_areas(state, inputs, node);
    let at = live_anchor(state, node);
    if inputs
        .definitions()
        .array(at)
        .is_some_and(|array| matches!(array.kind(), ArrayKind::Dynamic { .. }))
    {
        let reach = unknown_shape_reach(at);
        if !areas.contains(&reach) {
            areas.push(reach);
        }
    }
    areas
}

/// The area southeast of a dynamic array's anchor its next result may spill into.
pub(crate) fn unknown_shape_reach(at: CellKey) -> GridArea {
    let end = CellKey::new(at.sheet(), calc_value::MAX_ROWS, calc_value::MAX_COLUMNS)
        .expect("the grid corner");
    GridArea::new(at, end).expect("a southeast area")
}

/// Whether a cell of `area` may hold neither a constant nor a formula, so that a spill can fill it.
pub(crate) fn may_hold_blank(inputs: &ModelRoot, area: GridArea) -> bool {
    /// Above this many cells an area is taken to hold a blank one without counting.
    const COUNTED: u64 = 1 << 16;
    let count = area.cell_count();
    count > COUNTED
        || inputs
            .cells(area)
            .is_none_or(|cells| (cells.count() as u64) < count)
}

/// Whether `reader` may read a blank cell of `reach`, one a spill can fill. A cell that holds a
/// constant or a formula stops a spill (#SPILL!) and keeps its own value, so a reader of such
/// cells alone is not reached through a spill's unknown shape: Excel's X7 probe (VOLATILITY.md
/// section 6) recalculated neither `A3 =C1+0` nor its reader `=Cnt(A3&"")` with `A1 =VSeq()`
/// volatile, though `C1` lies southeast of `A1`. Whole rows or columns, 3D spans, an unbound
/// reader and a large area count as reaching a blank cell.
fn may_read_blank_in(
    state: &EngineState,
    inputs: &ModelRoot,
    reader: NodeId,
    reach: GridArea,
) -> bool {
    let Some(node) = state.node(reader) else {
        return true;
    };
    let Some(prerequisites) = node.prerequisites() else {
        return true;
    };
    prerequisites
        .iter()
        .chain(node.dynamic_prerequisites())
        .any(|prerequisite| match *prerequisite {
            Prerequisite::Name(_) => false,
            Prerequisite::Cell(at) => reach.contains(at) && inputs.cell(at).is_none(),
            Prerequisite::Area(area) => area
                .intersection(reach)
                .is_some_and(|area| may_hold_blank(inputs, area)),
            Prerequisite::AxisValue(_) | Prerequisite::SheetSpan(_) => {
                prerequisite.meets_area(reach)
            }
        })
}

/// For each reader asked about, whether it reads no blank cell at all ([`reads_no_blank`]), kept while
/// readers are gathered from one state: each dynamic array asks about every reader below and beside it
/// (dc-h25d7.6).
type Blankless = HashMap<NodeId, bool, BuildHasherDefault<crate::graph::BlockHasher>>;

/// Whether `reader` surely reads no blank cell, so that [`may_read_blank_in`] is false for any reach.
fn reads_no_blank(state: &EngineState, inputs: &ModelRoot, reader: NodeId) -> bool {
    let Some(node) = state.node(reader) else {
        return false;
    };
    let Some(prerequisites) = node.prerequisites() else {
        return false;
    };
    prerequisites
        .iter()
        .chain(node.dynamic_prerequisites())
        .all(|prerequisite| match *prerequisite {
            Prerequisite::Name(_) => true,
            Prerequisite::Cell(at) => inputs.cell(at).is_some(),
            Prerequisite::Area(area) => !may_hold_blank(inputs, area),
            Prerequisite::AxisValue(_) | Prerequisite::SheetSpan(_) => false,
        })
}

pub(crate) fn dirty_closure(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: BTreeSet<NodeId>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
) -> Reached {
    reached(state, inputs, &roots, areas, None)
}

/// The members of a dirty closure, without the edges between them ([`Closure`]): in ID order as they are found,
/// in the order of their calculation when they are kept from an earlier change.
pub(crate) struct Reached(Vec<NodeId>);

impl Reached {
    pub(crate) fn members(&self) -> &[NodeId] {
        &self.0
    }
}

/// The members of the closure [`closure_with`] gives for the same arguments.
///
/// Without a filter it follows no edge to a member already found, and what dynamic arrays may
/// spill into waits until nothing else is left (dc-h25d7.8): of the areas southeast of their
/// anchors only those inside no other are looked through, where a closure with its edges looks
/// through the readers below and beside every one of them.
pub(crate) fn reached(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: &BTreeSet<NodeId>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
    reach: ReachFilter<'_>,
) -> Reached {
    if reach.is_some() {
        return Reached(closure_with(state, inputs, roots, None, areas, reach).members);
    }
    let mut member = crate::slots::Slots::new(state.nodes.len(), roots.len());
    let mut members: Vec<NodeId> = roots.iter().copied().collect();
    for node in roots {
        member.insert(node.slot(), ());
    }
    let mut stack = members.clone();
    let mut groups_met: HashSet<ReadGroup, BuildHasherDefault<crate::graph::BlockHasher>> =
        HashSet::default();
    let mut blankless = Blankless::default();
    // The anchors of the arrays whose reach waits, and those whose reach was looked through.
    let mut waiting: Vec<CellKey> = Vec::new();
    let mut looked: Vec<CellKey> = Vec::new();
    let (mut found, mut keys) = (Vec::new(), Vec::new());
    let table_cell = |reader: NodeId| {
        (state.tables_deferred || state.table_waits.any())
            && state.table_cell_waits(inputs, reader, live_anchor(state, reader))
    };
    loop {
        found.clear();
        if let Some(node) = stack.pop() {
            #[cfg(feature = "growth-counts")]
            crate::work_count::visit(1);
            let anchor = live_anchor(state, node);
            for area in areas(node) {
                if area == unknown_shape_reach(anchor) {
                    waiting.push(anchor);
                } else {
                    state.index.dependents_of_area(inputs, area, &mut found);
                }
            }
            state.index.cell_dependents(anchor, &mut found);
            keys.clear();
            state.index.groups_of_cell(inputs, anchor, &mut keys);
            for key in &keys {
                let mut next = Some(*key);
                while let Some(key) = next.filter(|key| groups_met.insert(*key)) {
                    state.index.group_readers(key, &mut found);
                    next = state.index.larger_group(key);
                }
            }
        } else if !waiting.is_empty() {
            // In cell order, so an anchor comes after every one whose reach holds its own.
            waiting.sort_unstable();
            for anchor in waiting.drain(..) {
                let inside = |other: &CellKey| {
                    other.sheet() == anchor.sheet()
                        && other.row() <= anchor.row()
                        && other.column() <= anchor.column()
                };
                if looked.iter().any(inside) {
                    continue;
                }
                looked.push(anchor);
                let area = unknown_shape_reach(anchor);
                let mut readers: Vec<NodeId> = state
                    .index
                    .readers_of_area(inputs, area)
                    .filter(|reader| member.get(reader.slot()).is_none())
                    .collect();
                readers.sort_unstable();
                readers.dedup();
                found.extend(readers.into_iter().filter(|reader| {
                    !*blankless
                        .entry(*reader)
                        .or_insert_with(|| reads_no_blank(state, inputs, *reader))
                        && may_read_blank_in(state, inputs, *reader, area)
                }));
            }
        } else {
            break;
        }
        for &reader in &found {
            if member.get(reader.slot()).is_none() && !table_cell(reader) {
                member.insert(reader.slot(), ());
                members.push(reader);
                stack.push(reader);
            }
        }
    }
    members.sort_unstable();
    #[cfg(debug_assertions)]
    if let Ok(closure) =
        bounded_closure(state, inputs, roots, None, areas, None, Some(state.closure_edge_limit))
    {
        debug_assert_eq!(closure.members(), members, "the members without their edges");
    }
    Reached(members)
}

/// An edge filter of a closure: whether the dirtiness of `node` reaches its reader `reader`.
type ReachFilter<'a> = Option<&'a dyn Fn(NodeId, NodeId) -> bool>;

/// The volatile cone of `roots`: they and what their recalculation reaches, which is not a reader
/// that receives a member unread ([`reads_unread_only`]).
pub(crate) fn cone_closure(state: &EngineState, inputs: &ModelRoot, roots: &BTreeSet<NodeId>) -> Reached {
    let unread_only =
        |node: NodeId, reader: NodeId| !reads_unread_only(state, inputs, node, reader);
    reached(
        state,
        inputs,
        roots,
        &|node| invalidation_areas(state, inputs, node),
        state
            .callables
            .any_unread_references()
            .then_some(&unread_only as &dyn Fn(NodeId, NodeId) -> bool),
    )
}

/// What an edit's `roots` make stale ([`dirty_closure`] with the invalidation areas), except a
/// reader that receives a member of the volatile cone unread ([`reads_unread_only`]): Excel's
/// recalculation probe edited `A1`, which the volatile `B16 =StableVolProbe(A1)` reads, and
/// `B17 =PlainProbe(17,B16)` stayed uncalculated through the same-input and changed-input stages,
/// while `B3 =PlainProbe(3,A3)` with the nonvolatile `A3 =A1*0` was calculated at both.
pub(crate) fn edit_closure(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: BTreeSet<NodeId>,
) -> Reached {
    let areas = |node| invalidation_areas(state, inputs, node);
    if !state.callables.any_unread_references() || state.volatile.is_empty() {
        if let Some(kept) = state.readers_cache.route(state, inputs, &roots) {
            return Reached(kept.order.to_vec());
        }
        return dirty_closure(state, inputs, roots, &areas);
    }
    let volatile: BTreeSet<NodeId> = state
        .volatile
        .iter()
        .copied()
        .filter(|node| state.node(*node).is_some())
        .collect();
    let cone: BTreeSet<NodeId> = cone_closure(state, inputs, &volatile)
        .members()
        .iter()
        .copied()
        .collect();
    let reach = |node: NodeId, reader: NodeId| {
        !cone.contains(&node) || !reads_unread_only(state, inputs, node, reader)
    };
    reached(state, inputs, &roots, &areas, Some(&reach))
}

/// [`edit_closure`], kept for the calculation that follows and for the next edit of the same cells.
pub(crate) fn edit_closure_kept(state: &mut EngineState, inputs: &ModelRoot, roots: &BTreeSet<NodeId>) -> Reached {
    let found = edit_closure(state, inputs, roots.clone());
    let whole = !state.callables.any_unread_references() || state.volatile.is_empty();
    if whole && !state.readers_cache.routes.iter().any(|route| route.roots == *roots) {
        let mut cache = std::mem::take(&mut state.readers_cache);
        cache.keep_route(state, inputs, roots.clone(), found.members(), false);
        state.readers_cache = cache;
    }
    found
}

/// Takes out of `cyclic`, the formulas just iterated, those on a circle only through cells that INDEX or XLOOKUP picks
/// by a list: `=IF(A1,INDEX(B1:B2,{1;2})+{0;1},{1;2})` in B1:B2. Excel does not see such a circle. It calculates the
/// formula once for each edit and each full calculation, and not again at F9 (Excel 16.0.20729, engine cases
/// ms-dotorder-index*, -lookup, -opposite, -independent and -refresh). With INDIRECT or OFFSET in INDEX it sees it.
fn circles_excel_sees(state: &EngineState, inputs: &ModelRoot, cyclic: &mut BTreeSet<NodeId>) {
    /// More formulas than this on the circles are left as they are.
    const FEW: usize = 256;
    if cyclic.len() > FEW {
        return;
    }
    let picked: BTreeMap<NodeId, Vec<usize>> = cyclic.iter().filter_map(|&node| {
        let Some(Binding::Placed(instance, _)) = state.bindings.get(&node) else { return None };
        let several = |index: usize| {
            instance.areas().get(index).is_some_and(|area| area.as_ref().is_ok_and(|area| area.cell_count() > 1))
        };
        let picked = instance.plan().picked_from_references(&several);
        (!picked.is_empty()).then_some((node, picked))
    }).collect();
    if picked.is_empty() {
        return;
    }
    let reads = |reader: NodeId, producer: NodeId| {
        let at = live_anchor(state, producer);
        let mut filled = published_areas(state, inputs, producer);
        filled.push(GridArea::cell(at));
        if state.node(reader).is_some_and(|node| {
            // A formula watches the other cells of its own spill without reading them.
            node.dynamic_prerequisites().iter().any(|read| {
                (reader != producer || read.covers(at)) && filled.iter().any(|area| read.meets_area(*area))
            })
        }) {
            return true;
        }
        let Some(Binding::Placed(instance, _)) = state.bindings.get(&reader) else { return true };
        let passed = picked.get(&reader);
        instance.areas().iter().enumerate().any(|(index, area)| {
            !passed.is_some_and(|passed| passed.contains(&index))
                && area.as_ref().is_ok_and(|area| filled.iter().any(|filled| crate::contract::meets(*area, *filled)))
        })
    };
    // What reads none of the others, or is read by none, is on no circle.
    loop {
        let left: Vec<NodeId> = cyclic.iter().copied().filter(|&node| {
            !cyclic.iter().any(|&other| reads(node, other)) || !cyclic.iter().any(|&other| reads(other, node))
        }).collect();
        if left.is_empty() {
            return;
        }
        for node in left {
            cyclic.remove(&node);
        }
    }
}

/// Whether `reader` reads `producer` only through single-cell references written alone as
/// arguments its user calls receive unread ([`calc_fml::CompiledPlan::unread_reference_arguments`]:
/// a VBA `Variant` parameter gets a `Range` and the worksheet reads nothing). Excel does not
/// recalculate such a reader when `producer` is recalculated because it is volatile or reads a
/// volatile cell, whether or not an edit also dirtied `producer` (VOLATILITY.md section 1: X7
/// `=Cnt(A1)` and `=Cnt(F5)`, instr; the 23-cell recalculation probe: B5, B15 and B17 hold through
/// every Calculate, also after B17's volatile precedent read an edited cell).
fn reads_unread_only(
    state: &EngineState,
    inputs: &ModelRoot,
    producer: NodeId,
    reader: NodeId,
) -> bool {
    let Some(Binding::Placed(instance, _)) = state.bindings.get(&reader) else {
        return false;
    };
    let plan = instance.plan();
    // A defined name's body is not measured; it keeps the ordinary reach.
    if !plan.has_user_calls() || plan.has_names() {
        return false;
    }
    let unread = plan.unread_reference_arguments(&state.callables);
    if unread.is_empty() {
        return false;
    }
    let anchor = live_anchor(state, producer);
    let footprint = invalidation_areas(state, inputs, producer);
    if state.node(reader).is_some_and(|node| {
        node.dynamic_prerequisites().iter().any(|prerequisite| {
            prerequisite.covers(anchor)
                || footprint.iter().any(|area| prerequisite.meets_area(*area))
        })
    }) {
        return false;
    }
    let mut through_unread = false;
    for (index, area) in instance.areas().iter().enumerate() {
        let Ok(area) = *area else {
            continue;
        };
        if area.contains(anchor)
            || footprint
                .iter()
                .any(|filled| crate::contract::meets(area, *filled))
        {
            if area.cell_count() != 1 || !unread.contains(&index) {
                return false;
            }
            through_unread = true;
        }
    }
    through_unread
}

/// What the readers of every node depend on beside the node itself: the graph's edges, the
/// published spills' areas and the nodes' anchors, the snapshot's array formulas (the
/// definitions, shared unchanged from one revision to the next until an edit changes them), the
/// sheet order (a span's sheets) and whether data tables wait.
#[derive(Debug, Clone)]
pub(crate) struct ReadersKey {
    index_epoch: u64,
    spill_epoch: u64,
    /// Counts the nodes added and removed (dc-dxm): a node with no edges (a formula of
    /// constants) changes no edge.
    anchor_epoch: u64,
    definitions: Arc<calc_doc_model::Definitions>,
    sheets: Vec<calc_value::SheetId>,
    tables_deferred: bool,
    /// Counts the changes to which tables keep their values.
    table_waits: u64,
}

impl ReadersKey {
    pub(crate) fn of(state: &EngineState, inputs: &ModelRoot) -> Self {
        ReadersKey {
            index_epoch: state.index.epoch(),
            spill_epoch: state.spill_epoch,
            definitions: Arc::clone(inputs.definitions()),
            sheets: inputs.sheets().iter().map(|sheet| sheet.id()).collect(),
            tables_deferred: state.tables_deferred,
            table_waits: state.table_waits.epoch(),
            anchor_epoch: state.anchor_epoch,
        }
    }
}

impl PartialEq for ReadersKey {
    fn eq(&self, other: &Self) -> bool {
        self.index_epoch == other.index_epoch
            && self.spill_epoch == other.spill_epoch
            && self.anchor_epoch == other.anchor_epoch
            && Arc::ptr_eq(&self.definitions, &other.definitions)
            && self.sheets == other.sheets
            && self.tables_deferred == other.tables_deferred
            && self.table_waits == other.table_waits
    }
}

/// Each node's readers, as [`grouped_readers_into`] found them with the published areas of the
/// node, by the node's slot, with the node and its anchor (dc-10d9), and each group's readers
/// (dc-1nbp.10). Ordering a closure of every formula asked the reverse index for every formula's
/// readers anew each recalculation; while the key (everything the readers depend on beside the
/// node: [`ReadersKey`]) is unchanged, the readers found before stand, and a recalculation after a
/// change of literal inputs, or a full one, reads them from here. Any change of the key empties
/// it. A debug build checks every member's readers it hands out, groups expanded, against the
/// reverse index.
#[derive(Debug, Default)]
pub(crate) struct ReadersCache {
    key: Option<ReadersKey>,
    entries: crate::slots::Slots<CachedReaders>,
    /// Each group's readers, as [`group_readers_into`] found them.
    groups: HashMap<ReadGroup, Box<[NodeId]>, BuildHasherDefault<crate::graph::BlockHasher>>,
    /// Each live node's place in cell order (sheet ID, then row, then column), by slot: the ready
    /// queue orders by it (dc-dxm: a u32 compares faster than a cell, and the order is the same).
    /// Empty until a closure is large enough to gain from it.
    ranks: Vec<u32>,
    /// The order of the last recalculation of every formula, when it found no cycle (dc-dxm):
    /// with the key unchanged, the next one of every formula has the same closure and the same
    /// order.
    full_order: Option<Vec<NodeId>>,
    /// The closures of the last few sets of changed formulas in the order they were calculated, the latest last: a
    /// model whose inputs are set again and again has the same ones each time. Only those without a cycle.
    routes: Vec<Route>,
    /// The levels of `full_order` (dc-dxm), found by the first parallel recalculation of every
    /// formula that needs them, and kept with the order.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    full_levels: std::sync::OnceLock<Option<Levels>>,
}

/// The positions of an order grouped by level (dc-2m0): a node's level is one more than the
/// highest level of the nodes of the order it reads. `grouped[starts[l]..starts[l + 1]]` are the
/// positions of level `l`, in the order's order.
#[derive(Debug)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) struct Levels {
    /// Each position's level.
    level: Vec<u32>,
    starts: Vec<usize>,
    grouped: Vec<usize>,
}

impl ReadersCache {
    /// Empties the cache unless it was filled under what `state` and `inputs` now hold, for a closure
    /// of `expected` nodes.
    pub(crate) fn validate(&mut self, state: &EngineState, inputs: &ModelRoot, expected: usize) {
        let key = ReadersKey::of(state, inputs);
        if self.key.as_ref() != Some(&key) {
            self.entries = crate::slots::Slots::new(state.nodes.len(), expected);
            self.groups.clear();
            self.full_order = None;
            self.routes.clear();
            self.full_levels = std::sync::OnceLock::new();
            self.ranks.clear();
            self.key = Some(key);
        }
    }

    /// The order of all formulas, when it is kept.
    fn everything(&self, state: &EngineState, inputs: &ModelRoot) -> Option<&[NodeId]> {
        let kept = self.full_order.as_deref()?;
        if self.key.as_ref() != Some(&ReadersKey::of(state, inputs)) {
            return None;
        }
        #[cfg(debug_assertions)]
        {
            let every = state.by_anchor.values().copied().collect();
            let areas = |node| published_areas(state, inputs, node);
            if let Ok(fresh) = schedule(state, inputs, every, None, &areas, None, Some(state.closure_edge_limit), false) {
                debug_assert_eq!(fresh.order, kept, "the kept order of everything stands");
            }
        }
        Some(kept)
    }

    /// What changes of `roots` reach, when it is kept.
    fn route(&self, state: &EngineState, inputs: &ModelRoot, roots: &BTreeSet<NodeId>) -> Option<&Route> {
        let kept = self.routes.iter().find(|route| route.roots == *roots)?;
        if self.key.as_ref() != Some(&ReadersKey::of(state, inputs)) {
            return None;
        }
        #[cfg(debug_assertions)]
        {
            let found = reached(state, inputs, roots, &|node| invalidation_areas(state, inputs, node), None);
            let areas = |node| published_areas(state, inputs, node);
            let limit = Some(state.closure_edge_limit);
            if !kept.ordered {
                debug_assert_eq!(found.members(), &kept.order[..], "the kept closure of {roots:?} stands");
            } else if let Ok(fresh) =
                schedule(state, inputs, found.members().iter().copied().collect(), None, &areas, None, limit, false)
            {
                debug_assert_eq!(fresh.order[..], kept.order[..], "the kept order of {roots:?} stands");
                debug_assert!(fresh.cyclic.is_empty());
            }
        }
        Some(kept)
    }

    /// Keeps the closure of `roots`, unless finding it again costs next to nothing. A dynamic array may reach
    /// further once a cell below it is empty, which the key does not say.
    fn keep_route(&mut self, state: &EngineState, inputs: &ModelRoot, roots: BTreeSet<NodeId>, order: &[NodeId], ordered: bool) {
        // A build with checks keeps every one, and compares each that is used.
        const WORTH: usize = if cfg!(debug_assertions) { 1 } else { 64 };
        if order.len() < WORTH
            || inputs.definitions().arrays().next().is_some()
            || self.key.as_ref() != Some(&ReadersKey::of(state, inputs))
        {
            return;
        }
        self.routes.retain(|route| route.roots != roots);
        self.routes.push(Route { roots, order: order.into(), ordered });
        // All of them together hold no more than twice the formulas of the workbook.
        let mut room = 2 * state.node_count();
        let fits = self.routes.iter().rev().take(16).take_while(|route| {
            let fits = route.order.len() <= room;
            room = room.saturating_sub(route.order.len());
            fits
        });
        let gone = self.routes.len() - fits.count();
        self.routes.drain(..gone);
    }

    /// Whether [`Self::rank`] answers: always for a closure of a good share of the nodes. For a few
    /// nodes numbering them all costs more than comparing cells.
    fn ranks(&mut self, state: &EngineState, members: usize) -> bool {
        if self.ranks.is_empty() && members >= state.node_count() / 16 {
            self.ranks.resize(state.nodes.len(), u32::MAX);
            for (rank, node) in state.by_anchor.values().enumerate() {
                self.ranks[node.slot() as usize] =
                    u32::try_from(rank).expect("fewer than 2^32 formula nodes");
            }
        }
        !self.ranks.is_empty()
    }

    /// The place of the live node `node` in cell order.
    fn rank(&self, node: NodeId) -> u32 {
        self.ranks[node.slot() as usize]
    }

    /// The direct readers and the groups of `node` at `anchor`, when found before.
    fn get(&self, node: NodeId, anchor: CellKey) -> Option<(&[NodeId], &[ReadGroup])> {
        match self.entries.get(node.slot()) {
            Some(held) if held.node == node && held.anchor == anchor => {
                Some((&held.direct, &held.groups))
            }
            _ => None,
        }
    }

    fn insert(&mut self, node: NodeId, anchor: CellKey, direct: &[NodeId], groups: &[ReadGroup]) {
        let (direct, groups) = (direct.into(), groups.into());
        self.entries.insert(node.slot(), CachedReaders { node, anchor, direct, groups });
    }

    /// The readers of `group`, when found before.
    fn group(&self, group: ReadGroup) -> Option<&[NodeId]> {
        self.groups.get(&group).map(|readers| &readers[..])
    }
}

/// One closure in a [`ReadersCache`].
#[derive(Debug)]
struct Route {
    roots: BTreeSet<NodeId>,
    order: Box<[NodeId]>,
    /// Whether `order` is the order of calculation, or that of the IDs.
    ordered: bool,
}

/// One node's readers in a [`ReadersCache`].
#[derive(Debug)]
struct CachedReaders {
    node: NodeId,
    anchor: CellKey,
    direct: Box<[NodeId]>,
    groups: Box<[ReadGroup]>,
}

/// Puts into `direct` and `groups` the readers of `node`, from `cache` when it holds them and
/// from the reverse index otherwise ([`grouped_readers_into`]), filling `cache`.
fn member_readers(
    state: &EngineState,
    inputs: &ModelRoot,
    cache: Option<&mut ReadersCache>,
    node: NodeId,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
    direct: &mut Vec<NodeId>,
    groups: &mut Vec<ReadGroup>,
    blankless: &mut Blankless,
) {
    let anchor = live_anchor(state, node);
    if let Some((held, held_groups)) = cache.as_deref().and_then(|cache| cache.get(node, anchor)) {
        direct.clear();
        direct.extend_from_slice(held);
        groups.clear();
        groups.extend_from_slice(held_groups);
        #[cfg(debug_assertions)]
        {
            let mut expanded = direct.clone();
            let mut readers = Vec::new();
            let mut every = groups.clone();
            with_larger(state, &mut every);
            for group in every.iter() {
                match cache.as_deref().and_then(|cache| cache.group(*group)) {
                    Some(held) => expanded.extend_from_slice(held),
                    None => {
                        group_readers_into(state, inputs, *group, &mut readers);
                        expanded.extend_from_slice(&readers);
                    }
                }
            }
            expanded.sort_unstable();
            expanded.dedup();
            let mut fresh = Vec::new();
            readers_into(state, inputs, node, &areas(node), &mut fresh);
            debug_assert_eq!(expanded, fresh, "the cached readers of {node:?} stand");
        }
        return;
    }
    grouped_readers_into(state, inputs, node, &areas(node), direct, groups, blankless);
    if let Some(cache) = cache {
        cache.insert(node, anchor, direct, groups);
    }
}

/// Puts into `out` the readers of `group`, from `cache` when it holds them and from the reverse
/// index otherwise ([`group_readers_into`]), filling `cache`.
fn readers_of_group(
    state: &EngineState,
    inputs: &ModelRoot,
    cache: Option<&mut ReadersCache>,
    group: ReadGroup,
    out: &mut Vec<NodeId>,
) {
    if let Some(held) = cache.as_deref().and_then(|cache| cache.group(group)) {
        out.clear();
        out.extend_from_slice(held);
        #[cfg(debug_assertions)]
        {
            let mut fresh = Vec::new();
            group_readers_into(state, inputs, group, &mut fresh);
            debug_assert_eq!(*out, fresh, "the cached readers of {group:?} stand");
        }
        return;
    }
    group_readers_into(state, inputs, group, out);
    if let Some(cache) = cache {
        cache.groups.insert(group, out.as_slice().into());
    }
}

/// [`dirty_closure`], reading and filling `cache` when one is given, which only the ordering of a
/// recalculation's first wave does, with the published areas as `areas`.
fn closure_with(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: &BTreeSet<NodeId>,
    cache: Option<&mut ReadersCache>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
    reach: ReachFilter<'_>,
) -> Closure {
    match bounded_closure(state, inputs, roots, cache, areas, reach, None) {
        Ok(closure) => closure,
        Err(ClosureTooLarge) => unreachable!("an unbounded closure has no limit"),
    }
}

/// The most entries a recalculation's closure may hold (dc-1nbp.10): some 1 GiB of node IDs, with
/// as many again in the readers cache. Past it the recalculation is refused before memory runs
/// out. Expanded, a range that other formulas share gave each of its cells one edge to each of
/// them (px1, 2026-11-21: 100M edges at 10k rows of `=B[r]/SUM(B$1:B$N)`, which calculated; some
/// 900M at 30k rows, which aborted allocating); kept as a group it gives each cell one entry and
/// the group one per reader. What is still expanded, and the refusal, are dc-4au75's.
pub(crate) const CLOSURE_EDGE_LIMIT: usize = 1 << 27;

/// A closure that would hold more reader edges than its limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ClosureTooLarge;

impl From<ClosureTooLarge> for StartError {
    fn from(_: ClosureTooLarge) -> Self {
        StartError::NotModeledScope {
            construct: "a dependency closure with more reader edges than the engine holds",
            owner: "dc-4au75",
        }
    }
}

/// How a closure holds one group: kept, at an index of [`Closure::groups`], or expanded into the
/// readers of each member it covers, at an index of the closure's expanded readers.
#[derive(Clone, Copy, Debug)]
enum GroupSlot {
    Kept(u32),
    Expanded(u32),
}

/// Whether no reach filter holds `reader` back from a producer whose anchor `group` covers, that
/// is whether [`reads_unread_only`] is false for every such producer (dc-4au75). It is when the
/// reader's user calls receive no reference unread, and when the reader reads the group's whole
/// subject through a dynamic prerequisite or a placed area of more than one cell: either is met
/// before the function could find the producer read through a lone single-cell reference alone.
/// A 3-D span's reader that may hold a producer back is not decided here.
fn always_reached_through(state: &EngineState, group: ReadGroup, reader: NodeId) -> bool {
    let Some(Binding::Placed(instance, _)) = state.bindings.get(&reader) else {
        return true;
    };
    let plan = instance.plan();
    if !plan.has_user_calls()
        || plan.has_names()
        || plan.unread_reference_arguments(&state.callables).is_empty()
    {
        return true;
    }
    let Some(subject) = group.subject() else {
        return false;
    };
    state.node(reader).is_some_and(|node| {
        node.dynamic_prerequisites()
            .iter()
            .any(|prerequisite| prerequisite.contains_area(subject))
    }) || instance.areas().iter().any(|area| {
        area.is_ok_and(|area| {
            area.cell_count() > 1 && area.contains(subject.first()) && area.contains(subject.last())
        })
    })
}

/// [`closure_with`] that stops once its entries ([`Closure`]'s direct edges, group entries and
/// group readers) would pass `limit`. The closure keeps shared reads as groups; with a reach
/// filter, which decides per producer and reader, a group is kept only when no reader of it can
/// be held back ([`always_reached_through`]), and expanded into each member's readers otherwise.
fn bounded_closure(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: &BTreeSet<NodeId>,
    mut cache: Option<&mut ReadersCache>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
    reach: ReachFilter<'_>,
    limit: Option<usize>,
) -> Result<Closure, ClosureTooLarge> {
    let slots = state.nodes.len();
    let mut member = crate::slots::Slots::new(slots, roots.len());
    let mut readers = crate::slots::Slots::new(slots, roots.len());
    let mut edges: Vec<NodeId> = Vec::new();
    let mut member_groups: Vec<u32> = Vec::new();
    let mut group_index: HashMap<
        ReadGroup,
        GroupSlot,
        BuildHasherDefault<crate::graph::BlockHasher>,
    > = HashMap::default();
    let mut expanded_groups: Vec<Vec<NodeId>> = Vec::new();
    let mut groups: Vec<(u32, u32)> = Vec::new();
    let mut group_keys: Vec<ReadGroup> = Vec::new();
    let mut group_edges: Vec<NodeId> = Vec::new();
    let mut larger: Vec<u32> = Vec::new();
    let mut members: Vec<NodeId> = Vec::with_capacity(roots.len());
    for node in roots {
        member.insert(node.slot(), ());
        members.push(*node);
    }
    let mut stack = members.clone();
    let mut found = Vec::new();
    let mut keys = Vec::new();
    let mut group_found = Vec::new();
    let mut held_back = false;
    let mut blankless = Blankless::default();
    while let Some(node) = stack.pop() {
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        member_readers(
            state,
            inputs,
            cache.as_deref_mut(),
            node,
            areas,
            &mut found,
            &mut keys,
            &mut blankless,
        );
        // The filter decides group by group.
        if reach.is_some() {
            with_larger(state, &mut keys);
        }
        let groups_start = member_groups.len();
        // A group whose readers the reach filter may hold back is expanded into this member's
        // readers, which the filter decides one by one; any other group is kept (dc-4au75).
        let mut expanded = false;
        for key in &keys {
            // The slot of `key` and, without a filter, of each group that follows it.
            let mut slot = None;
            let mut follows: Option<u32> = None;
            let mut next = Some(*key);
            while let Some(key) = next {
                let known = group_index.get(&key).copied();
                let found_slot = known.unwrap_or_else(|| {
                    readers_of_group(state, inputs, cache.as_deref_mut(), key, &mut group_found);
                    let slot = if reach.is_none()
                        || group_found
                            .iter()
                            .all(|reader| always_reached_through(state, key, *reader))
                    {
                        for &reader in &group_found {
                            if member.get(reader.slot()).is_none() {
                                member.insert(reader.slot(), ());
                                members.push(reader);
                                stack.push(reader);
                            }
                        }
                        let index = u32::try_from(groups.len()).expect("fewer than 2^32 groups");
                        let start = u32::try_from(group_edges.len())
                            .expect("fewer than 2^32 group readers in a closure");
                        let count = u32::try_from(group_found.len())
                            .expect("fewer than 2^32 readers of a group");
                        groups.push((start, count));
                        group_keys.push(key);
                        larger.push(NO_GROUP);
                        group_edges.extend_from_slice(&group_found);
                        GroupSlot::Kept(index)
                    } else {
                        let index =
                            u32::try_from(expanded_groups.len()).expect("fewer than 2^32 groups");
                        expanded_groups.push(std::mem::take(&mut group_found));
                        GroupSlot::Expanded(index)
                    };
                    group_index.insert(key, slot);
                    slot
                });
                slot.get_or_insert(found_slot);
                let GroupSlot::Kept(index) = found_slot else { break };
                if let Some(smaller) = follows {
                    larger[smaller as usize] = index;
                }
                if known.is_some() || reach.is_some() {
                    break;
                }
                follows = Some(index);
                next = state.index.larger_group(key);
            }
            let slot = slot.expect("the slot of the member's group");
            match slot {
                GroupSlot::Kept(index) => member_groups.push(index),
                GroupSlot::Expanded(index) => {
                    found.extend_from_slice(&expanded_groups[index as usize]);
                    expanded = true;
                }
            }
        }
        if expanded {
            found.sort_unstable();
            found.dedup();
        }
        for &reader in &found {
            let slot = reader.slot();
            if member.get(slot).is_none() {
                if reach.is_some_and(|reach| !reach(node, reader)) {
                    held_back = true;
                    continue;
                }
                member.insert(slot, ());
                members.push(reader);
                stack.push(reader);
            }
        }
        if limit.is_some_and(|limit| {
            edges.len() + found.len() + member_groups.len() + group_edges.len() > limit
        }) {
            return Err(ClosureTooLarge);
        }
        let start = u32::try_from(edges.len()).expect("fewer than 2^32 edges in a closure");
        let count = u32::try_from(found.len()).expect("fewer than 2^32 readers of a node");
        let groups_start = u32::try_from(groups_start).expect("fewer than 2^32 group entries");
        let groups_count = u32::try_from(member_groups.len())
            .expect("fewer than 2^32 group entries")
            - groups_start;
        readers.insert(
            node.slot(),
            MemberEdges {
                start,
                count,
                groups_start,
                groups_count,
            },
        );
        edges.extend_from_slice(&found);
    }
    if held_back {
        // A reader the filter held back stays out unless another member reached it; the edges
        // to readers that stayed out go. A filtered closure has no groups.
        let mut kept = Vec::with_capacity(edges.len());
        for node in &members {
            let held = *readers.get(node.slot()).expect("a closure member");
            let first = u32::try_from(kept.len()).expect("fewer than 2^32 edges in a closure");
            kept.extend(
                edges[held.start as usize..(held.start + held.count) as usize]
                    .iter()
                    .copied()
                    .filter(|reader| member.get(reader.slot()).is_some()),
            );
            let count = u32::try_from(kept.len()).expect("fewer than 2^32 edges") - first;
            readers.insert(
                node.slot(),
                MemberEdges {
                    start: first,
                    count,
                    ..held
                },
            );
        }
        edges = kept;
    }
    members.sort_unstable();
    Ok(Closure {
        slots,
        members,
        readers,
        edges,
        member_groups,
        groups,
        group_keys,
        larger,
        group_edges,
    })
}

/// The order a recalculation evaluates its nodes in, the nodes on a cycle, and with iteration on the
/// nodes below one, which the sweep evaluates in cell order with them ([`sweep_in_cell_order`]).
struct Scheduled {
    order: Vec<NodeId>,
    cyclic: BTreeSet<NodeId>,
    swept: BTreeSet<NodeId>,
}

/// The dirty closure of `roots`, in the order of the ready queue; when the dynamic prerequisites
/// close a cycle, in the order of the placed references alone ([`placed_closure`]); and when the
/// placed references close one too, the strongly connected components in the order of the ready
/// queue, each one's members in cell order, with the members of each cycle, or, when the
/// recalculation `sweeps` the cycles, in the order of [`sweep_in_cell_order`].
fn schedule(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: BTreeSet<NodeId>,
    cache: Option<&mut ReadersCache>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
    reach: ReachFilter<'_>,
    limit: Option<usize>,
    sweeps: bool,
) -> Result<Scheduled, ClosureTooLarge> {
    let acyclic = |order| Scheduled {
        order,
        cyclic: BTreeSet::new(),
        swept: BTreeSet::new(),
    };
    let every = roots.len() == state.node_count();
    let (closure, ordered) = match cache {
        Some(cache) => {
            if every && let Some(kept) = &cache.full_order {
                #[cfg(debug_assertions)]
                {
                    let closure = closure_with(state, inputs, &roots, None, areas, None);
                    let fresh = order(
                        &closure,
                        |node| live_anchor(state, node),
                        |node| live_anchor(state, node),
                    );
                    debug_assert_eq!(fresh.as_ref(), Ok(kept), "the kept order stands");
                }
                return Ok(acyclic(kept.clone()));
            }
            let closure =
                bounded_closure(state, inputs, &roots, Some(&mut *cache), areas, reach, limit)?;
            let cell = |node| live_anchor(state, node);
            let ordered = if cache.ranks(state, closure.members.len()) {
                order(&closure, |node| cache.rank(node), cell)
            } else {
                order(&closure, cell, cell)
            };
            if every && let Ok(kept) = &ordered {
                cache.full_order = Some(kept.clone());
                cache.full_levels = std::sync::OnceLock::new();
            }
            (closure, ordered)
        }
        None => {
            let closure = bounded_closure(state, inputs, &roots, None, areas, reach, limit)?;
            let ordered = order(
                &closure,
                |node| live_anchor(state, node),
                |node| live_anchor(state, node),
            );
            (closure, ordered)
        }
    };
    Ok(match ordered {
        Ok(order) => acyclic(order),
        Err(_) => {
            let placed = placed_closure(state, &closure, areas);
            let key = |node| live_anchor(state, node);
            match order(&placed, key, key) {
                Ok(order) => acyclic(order),
                Err(_) => {
                    let own = crate::table_waits::own_edges(state, inputs);
                    let placed = if own.is_empty() { placed } else { placed.without(&own) };
                    match order(&placed, key, key) {
                        Ok(order) if !own.is_empty() => acyclic(order),
                        _ => order_with_cycles(state, inputs, &placed, sweeps),
                    }
                }
            }
        }
    })
}

/// The formulas of circular references among `roots` and what they reach, by what their formulas name.
pub(crate) fn cyclic(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: BTreeSet<NodeId>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
) -> BTreeSet<NodeId> {
    // Without a limit a closure is never too large.
    schedule(state, inputs, roots, None, areas, None, None, false).map(|scheduled| scheduled.cyclic).unwrap_or_default()
}

/// The formulas after `roots` in the order a calculation comes to them.
pub(crate) fn calculation_order(
    state: &EngineState,
    inputs: &ModelRoot,
    roots: BTreeSet<NodeId>,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
) -> Vec<NodeId> {
    // Without a limit a closure is never too large.
    schedule(state, inputs, roots, None, areas, None, None, false).map(|scheduled| scheduled.order).unwrap_or_default()
}

/// Whether one of the placed references of `reader` reads the cell `anchor` or a cell of `areas`.
fn placed_reads(
    state: &EngineState,
    reader: NodeId,
    anchor: CellKey,
    areas: &[GridArea],
) -> bool {
    state
        .node(reader)
        .and_then(|record| record.prerequisites())
        .is_some_and(|placed| {
            read_prerequisites(state, reader, placed)
                .iter()
                .any(|prerequisite| {
                    prerequisite.covers(anchor)
                        || areas.iter().any(|area| prerequisite.meets_area(*area))
                })
        })
}

/// Whether every edge the reverse index holds for `reader` is one a placed reference makes, so
/// that none needs the test of [`placed_reads`]: it has no dynamic prerequisite, no call of an
/// unknown function ([`read_prerequisites`]), and no 3-D span, whose middle sheets
/// [`Prerequisite::covers`] leaves out.
fn reads_only_placed(state: &EngineState, reader: NodeId) -> bool {
    state.node(reader).is_some_and(|record| {
        record.dynamic_prerequisites().is_empty()
            && record.prerequisites().is_some_and(|placed| {
                !placed
                    .iter()
                    .any(|prerequisite| matches!(prerequisite, Prerequisite::SheetSpan(_)))
            })
    }) && !matches!(
        state.bindings.get(&reader),
        Some(Binding::Placed(instance, _)) if calls_unknown(instance.plan())
    )
}

/// `closure` with only the edges a placed reference makes: a dynamic prerequisite may be stale
/// (it is what the last evaluation read), and a formula that reads a cell evaluated later waits
/// for it at evaluation. A shared read stays a group, without the readers that read it only
/// dynamically (dc-h25d7.1: every cell of a range was tested again against every reader of it).
///
/// A reader left out of a group loses no edge a placed reference makes: that reference is in the
/// reverse index too, so the cell gives the reader directly or through the reference's own group.
/// The one exception is a cell whose result fills an area: the index leaves out a formula that
/// reads only the cells its own result fills, so its readers left out of a group are tested.
fn placed_closure(
    state: &EngineState,
    closure: &Closure,
    areas: &dyn Fn(NodeId) -> Vec<GridArea>,
) -> Closure {
    let mut only_placed = crate::slots::Slots::new(closure.slots, closure.members.len());
    for node in &closure.members {
        only_placed.insert(node.slot(), reads_only_placed(state, *node));
    }
    let steady = |reader: NodeId| only_placed.get(reader.slot()) == Some(&true);
    let bounded = |length: usize| u32::try_from(length).expect("no more edges than the closure");
    let mut groups = Vec::with_capacity(closure.groups.len());
    let mut group_edges = Vec::with_capacity(closure.group_edges.len());
    let mut left_out: Vec<Vec<NodeId>> = Vec::with_capacity(closure.groups.len());
    for (group, key) in closure.group_keys.iter().enumerate() {
        let start = group_edges.len();
        let mut out = Vec::new();
        for &reader in closure.group_readers(bounded(group)) {
            let reads = steady(reader)
                || state
                    .node(reader)
                    .and_then(|record| record.prerequisites())
                    .is_some_and(|placed| {
                        read_prerequisites(state, reader, placed)
                            .iter()
                            .any(|prerequisite| prerequisite.group() == Some(*key))
                    });
            if reads {
                group_edges.push(reader);
            } else {
                out.push(reader);
            }
        }
        groups.push((bounded(start), bounded(group_edges.len() - start)));
        left_out.push(out);
    }
    let mut readers = crate::slots::Slots::new(closure.slots, closure.members.len());
    let mut edges = Vec::with_capacity(closure.edges.len());
    let mut member_groups = Vec::with_capacity(closure.member_groups.len());
    for &node in &closure.members {
        let anchor = live_anchor(state, node);
        let filled = areas(node);
        let (start, groups_start) = (edges.len(), member_groups.len());
        edges.extend(
            closure
                .readers(node)
                .iter()
                .copied()
                .filter(|reader| steady(*reader) || placed_reads(state, *reader, anchor, &filled)),
        );
        for &group in closure.groups_of(node) {
            let covered = closure.group_keys[group as usize].placed_covers(anchor);
            if covered && (groups[group as usize].1 > 0 || closure.larger[group as usize] != NO_GROUP) {
                member_groups.push(group);
            }
        }
        if !filled.is_empty() {
            for group in closure.every_group_of(node) {
                let covered = closure.group_keys[group as usize].placed_covers(anchor);
                let untested = if covered {
                    &left_out[group as usize][..]
                } else {
                    closure.group_readers(group)
                };
                edges.extend(
                    untested
                        .iter()
                        .copied()
                        .filter(|reader| placed_reads(state, *reader, anchor, &filled)),
                );
            }
        }
        if !filled.is_empty() {
            edges[start..].sort_unstable();
            let mut kept = start;
            for at in start..edges.len() {
                if at == start || edges[at] != edges[kept - 1] {
                    edges[kept] = edges[at];
                    kept += 1;
                }
            }
            edges.truncate(kept);
        }
        readers.insert(
            node.slot(),
            MemberEdges {
                start: bounded(start),
                count: bounded(edges.len() - start),
                groups_start: bounded(groups_start),
                groups_count: bounded(member_groups.len() - groups_start),
            },
        );
    }
    Closure {
        slots: closure.slots,
        members: closure.members.clone(),
        readers,
        edges,
        member_groups,
        groups,
        group_keys: closure.group_keys.clone(),
        larger: closure.larger.clone(),
        group_edges,
    }
}

/// A closure's graph as integers, for Tarjan: its members in ID order, then its groups. A member
/// reaches its direct readers and its groups, a group its readers, so that each edge the closure
/// holds is one edge here, and members reach one another as they do with the groups expanded.
struct Vertices {
    /// How many of the vertices are members; the rest are groups.
    members: usize,
    /// Where each vertex's edges begin in `targets`, and where the last one's end.
    starts: Vec<u32>,
    targets: Vec<u32>,
}

impl Vertices {
    /// The graph of `closure`, whose members are in ID order, with one more edge from a member to
    /// a reader when `awaited` gives one.
    fn of(closure: &Closure, awaited: Option<(NodeId, NodeId)>) -> Self {
        let members = closure.members.len();
        let mut place = crate::slots::Slots::new(closure.slots, members);
        for (at, node) in closure.members.iter().enumerate() {
            place.insert(node.slot(), u32::try_from(at).expect("fewer than 2^32 nodes"));
        }
        let place = |node: &NodeId| *place.get(node.slot()).expect("a closure reader");
        let first_group = u32::try_from(members).expect("fewer than 2^32 nodes");
        let mut starts = Vec::with_capacity(members + closure.groups.len() + 1);
        let mut targets = Vec::with_capacity(
            closure.edges.len() + closure.member_groups.len() + closure.group_edges.len() + 1,
        );
        let end = |targets: &Vec<u32>| u32::try_from(targets.len()).expect("fewer than 2^32 edges");
        for node in &closure.members {
            starts.push(end(&targets));
            targets.extend(closure.readers(*node).iter().map(&place));
            targets.extend(closure.groups_of(*node).iter().map(|group| first_group + group));
            if let Some((from, to)) = awaited
                && from == *node
            {
                targets.push(place(&to));
            }
        }
        for group in 0..closure.groups.len() {
            starts.push(end(&targets));
            let next = closure.larger[group];
            let group = u32::try_from(group).expect("fewer than 2^32 groups");
            targets.extend(closure.group_readers(group).iter().map(&place));
            targets.extend((next != NO_GROUP).then(|| first_group + next));
        }
        starts.push(end(&targets));
        Vertices {
            members,
            starts,
            targets,
        }
    }

    fn len(&self) -> usize {
        self.starts.len() - 1
    }

    /// The vertices `vertex` reaches by one edge.
    fn reached(&self, vertex: usize) -> &[u32] {
        &self.targets[self.starts[vertex] as usize..self.starts[vertex + 1] as usize]
    }
}

/// The members of `closure` with its cycles: each strongly connected component (found by an
/// iterative Tarjan, ported from OxCalc's `cycle_groups`) in the order of the ready queue over
/// the components, a component ready once every component it reads is ordered and the one whose
/// first anchor comes first ordered next, its members in cell order; and the members of the
/// components that are cycles (more than one node, or a node that reads itself). A group that no
/// cycle runs through is a component without members: it is done the moment its last producer is
/// ordered, as in [`order`]. When `iterating`, the order is [`sweep_in_cell_order`]'s.
fn order_with_cycles(
    state: &EngineState,
    inputs: &ModelRoot,
    closure: &Closure,
    iterating: bool,
) -> Scheduled {
    let graph = Vertices::of(closure, None);
    let component = tarjan(&graph);
    let count = component.iter().copied().max().map_or(0, |max| max + 1);
    // The vertices of each component, members before groups.
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (vertex, comp) in component.iter().enumerate() {
        held[*comp].push(vertex);
    }
    let members_of = |comp: usize| {
        let vertices = &held[comp];
        &vertices[..vertices.partition_point(|vertex| *vertex < graph.members)]
    };
    let mut cyclic = BTreeSet::new();
    for comp in 0..count {
        let members = members_of(comp);
        let reads_itself = members.len() == 1
            && (held[comp].len() > 1
                || graph
                    .reached(members[0])
                    .iter()
                    .any(|to| *to as usize == members[0]));
        if members.len() > 1 || reads_itself {
            cyclic.extend(members.iter().map(|member| closure.members[*member]));
        }
    }
    if iterating {
        let (order, swept) = sweep_in_cell_order(state, inputs, closure, &graph, &cyclic);
        return Scheduled { order, cyclic, swept };
    }
    let mut waiting = vec![0u32; count];
    for vertex in 0..graph.len() {
        for to in graph.reached(vertex) {
            let to = component[*to as usize];
            if to != component[vertex] {
                waiting[to] += 1;
            }
        }
    }
    let first_anchor = |comp: usize| {
        members_of(comp)
            .iter()
            .map(|member| live_anchor(state, closure.members[*member]))
            .min()
            .expect("a component has a member")
    };
    let mut ready: BinaryHeap<Reverse<(CellKey, usize)>> = BinaryHeap::new();
    // The components done and not yet taken from what waits for them.
    let mut done = Vec::new();
    for comp in 0..count {
        if waiting[comp] == 0 {
            if members_of(comp).is_empty() {
                done.push(comp);
            } else {
                ready.push(Reverse((first_anchor(comp), comp)));
            }
        }
    }
    let mut order = Vec::with_capacity(closure.members.len());
    loop {
        while let Some(comp) = done.pop() {
            for vertex in &held[comp] {
                for to in graph.reached(*vertex) {
                    let to = component[*to as usize];
                    if to == comp {
                        continue;
                    }
                    waiting[to] -= 1;
                    if waiting[to] == 0 {
                        if members_of(to).is_empty() {
                            done.push(to);
                        } else {
                            ready.push(Reverse((first_anchor(to), to)));
                        }
                    }
                }
            }
        }
        let Some(Reverse((_, comp))) = ready.pop() else {
            break;
        };
        let mut nodes: Vec<NodeId> = members_of(comp)
            .iter()
            .map(|member| closure.members[*member])
            .collect();
        if nodes.len() > 1 {
            sort_members(state, inputs, &mut nodes);
        }
        order.extend(nodes);
        done.push(comp);
    }
    debug_assert_eq!(order.len(), closure.members.len(), "the components form no cycle");
    Scheduled { order, cyclic, swept: BTreeSet::new() }
}

/// The order with iteration on, and the formulas below a cycle and on none.
///
/// Excel sweeps every formula on a cycle or below one in cell order, all cycles in one sweep,
/// whatever reads what: a formula ahead of what it reads takes the value the last sweep left there,
/// one behind it the new value, and none is evaluated again after the last sweep (Excel
/// 16.0.20625.20108, engine cases iteration-reader, iteration-two-circles,
/// iteration-two-circles-sheets, iteration-accumulate and iteration-accumulate-read; dc-01coz,
/// dc-h25d7.3, dc-9a6gq). A formula placed below a cycle may turn out not to read it: [`Sweep`]
/// decides what each one reads, and this order spares most of the waits.
///
/// The other formulas keep the order of the ready queue: each comes after what it reads and before
/// what the sweep reads of it, the first ready cell next. So one that turns out to read a cycle
/// (INDIRECT) comes as near its own place in the sweep as its order allows. `graph` is the graph of
/// `closure`.
fn sweep_in_cell_order(
    state: &EngineState,
    inputs: &ModelRoot,
    closure: &Closure,
    graph: &Vertices,
    cyclic: &BTreeSet<NodeId>,
) -> (Vec<NodeId>, BTreeSet<NodeId>) {
    let members = graph.members;
    let mut below = vec![false; graph.len()];
    let mut stack = Vec::new();
    for (vertex, node) in closure.members.iter().enumerate() {
        if cyclic.contains(node) {
            below[vertex] = true;
            stack.push(vertex);
        }
    }
    while let Some(vertex) = stack.pop() {
        for to in graph.reached(vertex).iter().map(|to| *to as usize) {
            if !std::mem::replace(&mut below[to], true) {
                stack.push(to);
            }
        }
    }
    let vertex_of = |node: &NodeId| closure.members.binary_search(node).expect("a member");
    let mut cells = closure.members.clone();
    sort_members(state, inputs, &mut cells);
    let cells: Vec<usize> = cells.iter().map(vertex_of).collect();
    let mut place = vec![0; members];
    for (at, vertex) in cells.iter().enumerate() {
        place[*vertex] = at;
    }
    let sweep: Vec<usize> = cells.iter().copied().filter(|vertex| below[*vertex]).collect();
    // What a formula of the sweep gives holds nothing back; each waits for the one before it.
    let swept = |vertex: usize| vertex < members && below[vertex];
    let mut waiting = vec![0u32; graph.len()];
    for vertex in (0..graph.len()).filter(|vertex| !swept(*vertex)) {
        for to in graph.reached(vertex) {
            waiting[*to as usize] += 1;
        }
    }
    let mut after = vec![None; members];
    for pair in sweep.windows(2) {
        after[pair[0]] = Some(pair[1]);
        waiting[pair[1]] += 1;
    }
    let mut done: Vec<usize> = (members..graph.len()).filter(|group| waiting[*group] == 0).collect();
    let mut ready: BinaryHeap<Reverse<usize>> = (0..members)
        .filter(|vertex| waiting[*vertex] == 0)
        .map(|vertex| Reverse(place[vertex]))
        .collect();
    let mut order = Vec::with_capacity(members);
    loop {
        while let Some(vertex) = done.pop() {
            let reached = if swept(vertex) { &[][..] } else { graph.reached(vertex) };
            let next = after.get(vertex).copied().flatten();
            for to in reached.iter().map(|to| *to as usize).chain(next) {
                waiting[to] -= 1;
                if waiting[to] == 0 {
                    if to < members {
                        ready.push(Reverse(place[to]));
                    } else {
                        done.push(to);
                    }
                }
            }
        }
        let Some(Reverse(at)) = ready.pop() else {
            break;
        };
        order.push(closure.members[cells[at]]);
        done.push(cells[at]);
    }
    debug_assert_eq!(order.len(), members, "the formulas above the cycles form none");
    let swept = sweep
        .iter()
        .map(|vertex| closure.members[*vertex])
        .filter(|node| !cyclic.contains(node))
        .collect();
    (order, swept)
}

/// Sorts the members of a cycle into the order Excel evaluates them in (dc-86f, Excel 16.0.20527,
/// 2026-10-30, tests/fixtures/dc_86f): their sheets by name, letter case ignored (a sheet named
/// b before one named C, and A before b, whatever their tab order, sheet IDs or the order they
/// were made in), then by row, then by column. The order the formulas were entered in and the
/// order of the file's saved calc chain play no part. Names that fold equal keep their workbook
/// order.
fn sort_members(state: &EngineState, inputs: &ModelRoot, members: &mut [NodeId]) {
    let ranks = sheet_ranks(inputs);
    members.sort_by_key(|member| place_of(&ranks, live_anchor(state, *member)));
}

/// The strongly connected component of each vertex of `graph`, numbered from 0, by Tarjan's
/// algorithm on an explicit stack.
fn tarjan(graph: &Vertices) -> Vec<usize> {
    const UNSEEN: usize = usize::MAX;
    let n = graph.len();
    let mut index = vec![UNSEEN; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut component = vec![UNSEEN; n];
    let mut next_index = 0;
    let mut next_component = 0;
    for root in 0..n {
        if index[root] != UNSEEN {
            continue;
        }
        // Each frame: a vertex and the position of its next edge.
        let mut frames: Vec<(usize, usize)> = vec![(root, 0)];
        index[root] = next_index;
        low[root] = next_index;
        next_index += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(&mut (vertex, ref mut edge)) = frames.last_mut() {
            if let Some(&to) = graph.reached(vertex).get(*edge) {
                let to = to as usize;
                *edge += 1;
                if index[to] == UNSEEN {
                    index[to] = next_index;
                    low[to] = next_index;
                    next_index += 1;
                    stack.push(to);
                    on_stack[to] = true;
                    frames.push((to, 0));
                } else if on_stack[to] {
                    low[vertex] = low[vertex].min(index[to]);
                }
                continue;
            }
            frames.pop();
            if let Some(&(parent, _)) = frames.last() {
                low[parent] = low[parent].min(low[vertex]);
            }
            if low[vertex] == index[vertex] {
                loop {
                    let member = stack.pop().expect("the component's vertices are stacked");
                    on_stack[member] = false;
                    component[member] = next_component;
                    if member == vertex {
                        break;
                    }
                }
                next_component += 1;
            }
        }
    }
    component
}

/// P08's seeded Full profile: independent pure work precedes cached observers.
/// Callback order stays fixed; other callbacks remain barriers to moving pure work.
fn full_observation_order(
    state: &EngineState,
    inputs: &ModelRoot,
    previous: Vec<NodeId>,
) -> Vec<NodeId> {
    if !previous.iter().any(|node| {
        matches!(state.bindings.get(node), Some(Binding::Placed(instance, _))
        if instance.plan().only_cached_user_calls(&state.callables))
    }) {
        return previous;
    }
    let mut segment = 0usize;
    let mut observers = false;
    let keys: BTreeMap<_, _> = previous
        .iter()
        .enumerate()
        .map(|(rank, node)| {
            let (observer, barrier) = match state.bindings.get(node) {
                Some(Binding::Placed(instance, _)) => {
                    let observer = instance.plan().only_cached_user_calls(&state.callables);
                    (
                        observer,
                        instance.plan().has_user_calls()
                            && !observer
                            && !instance.plan().permits_early_execution(&state.callables),
                    )
                }
                Some(Binding::Refused(NotModeled::Compile(
                    calc_fml::CompileError::NotModelled {
                        gap: calc_fml::Gap::UnknownFunction { .. },
                        ..
                    },
                ))) => (false, inputs.definitions().macro_enabled()),
                _ => (false, false),
            };
            observers |= observer;
            if barrier {
                segment += 1;
            }
            let key = (segment, observer, rank);
            if barrier {
                segment += 1;
            }
            (*node, key)
        })
        .collect();
    if !observers {
        return previous;
    }
    let roots = previous.iter().copied().collect();
    let areas = |node| published_areas(state, inputs, node);
    let closure = closure_with(state, inputs, &roots, None, &areas, None);
    order(
        &closure,
        |node| keys[&node],
        |node| live_anchor(state, node),
    )
    .unwrap_or(previous)
}

/// For each node of `previous` whose plan binds no defined name, the references a provisional
/// (cached-read) call receives.
fn provisional_of(state: &EngineState, previous: &[NodeId]) -> BTreeMap<NodeId, Vec<usize>> {
    previous
        .iter()
        .filter_map(|node| {
            let Binding::Placed(instance, _) = state.bindings.get(node)? else {
                return None;
            };
            instance
                .plan()
                .name_bindings()
                .iter()
                .all(|proof| proof.resolved.is_none())
                .then(|| {
                    (
                        *node,
                        instance.plan().provisional_references(&state.callables),
                    )
                })
        })
        .collect()
}

/// Whether a forced range calculation orders `reader` after `producer` (P01/P03): unless every
/// reference of the reader that meets the producer's anchor or `footprint` is one a provisional
/// call receives ([`provisional_of`]).
fn range_reference_keeps(
    state: &EngineState,
    provisional: &BTreeMap<NodeId, Vec<usize>>,
    producer: NodeId,
    footprint: &[GridArea],
    reader: NodeId,
) -> bool {
    let Some(indices) = provisional
        .get(&reader)
        .filter(|indices| !indices.is_empty())
    else {
        return true;
    };
    let Some(Binding::Placed(instance, _)) = state.bindings.get(&reader) else {
        return true;
    };
    let mut direct = false;
    for (index, area) in instance.areas().iter().enumerate() {
        if area.is_ok_and(|area| {
            area.contains(live_anchor(state, producer))
                || footprint
                    .iter()
                    .any(|filled| crate::contract::meets(area, *filled))
        }) {
            if !indices.contains(&index) {
                return true;
            }
            direct = true;
        }
    }
    !direct
}

/// Whether [`range_reference_keeps`] keeps `reader` after every producer whose anchor `group`
/// covers (dc-4au75): it does when no provisional call of the reader receives a reference, and
/// when a reference no provisional call receives covers the group's whole subject, which the
/// function meets before it could find the producer read through provisional references alone.
fn range_reference_keeps_group(
    state: &EngineState,
    provisional: &BTreeMap<NodeId, Vec<usize>>,
    group: ReadGroup,
    reader: NodeId,
) -> bool {
    let Some(indices) = provisional
        .get(&reader)
        .filter(|indices| !indices.is_empty())
    else {
        return true;
    };
    let Some(Binding::Placed(instance, _)) = state.bindings.get(&reader) else {
        return true;
    };
    let Some(subject) = group.subject() else {
        return false;
    };
    instance.areas().iter().enumerate().any(|(index, area)| {
        !indices.contains(&index)
            && area
                .is_ok_and(|area| area.contains(subject.first()) && area.contains(subject.last()))
    })
}

/// P01/P03: requested areas order independent work and eligible provisional callbacks.
/// Pure dependencies and expression arguments still precede their consumers.
fn range_reference_order(
    state: &EngineState,
    inputs: &ModelRoot,
    previous: Vec<NodeId>,
    areas: &[GridArea],
) -> Vec<NodeId> {
    let closure = range_reference_closure(state, inputs, &previous);
    order(
        &closure,
        |node| {
            let at = live_anchor(state, node);
            (
                areas
                    .iter()
                    .position(|area| area.contains(at))
                    .unwrap_or(usize::MAX),
                at,
            )
        },
        |node| live_anchor(state, node),
    )
    .unwrap_or(previous)
}

/// The closure [`range_reference_order`] orders: the nodes of `previous`, each with its readers
/// among them, less a reader that reads it only through references a provisional (cached-read)
/// call receives.
fn range_reference_closure(
    state: &EngineState,
    inputs: &ModelRoot,
    previous: &[NodeId],
) -> Closure {
    let members: BTreeSet<_> = previous.iter().copied().collect();
    let provisional = provisional_of(state, previous);
    let mut readers = crate::slots::Slots::new(state.nodes.len(), members.len());
    let mut edges = Vec::new();
    let mut member_groups: Vec<u32> = Vec::new();
    let mut group_index: HashMap<
        ReadGroup,
        GroupSlot,
        BuildHasherDefault<crate::graph::BlockHasher>,
    > = HashMap::default();
    let mut groups: Vec<(u32, u32)> = Vec::new();
    let mut group_keys: Vec<ReadGroup> = Vec::new();
    let mut group_edges: Vec<NodeId> = Vec::new();
    let mut expanded_groups: Vec<Vec<NodeId>> = Vec::new();
    let (mut found, mut keys, mut group_found) = (Vec::new(), Vec::new(), Vec::new());
    let mut blankless = Blankless::default();
    for &producer in previous {
        let footprint = published_areas(state, inputs, producer);
        grouped_readers_into(state, inputs, producer, &footprint, &mut found, &mut keys, &mut blankless);
        with_larger(state, &mut keys);
        let groups_start = member_groups.len();
        // A group every reader of which the filter keeps is kept (dc-4au75); any other is
        // expanded into the producer's readers, which the filter decides one by one.
        let mut expanded = false;
        for key in &keys {
            let slot = match group_index.get(key) {
                Some(slot) => *slot,
                None => {
                    group_readers_into(state, inputs, *key, &mut group_found);
                    group_found.retain(|reader| members.contains(reader));
                    let slot = if group_found.iter().all(|reader| {
                        range_reference_keeps_group(state, &provisional, *key, *reader)
                    }) {
                        let index = u32::try_from(groups.len()).expect("fewer than 2^32 groups");
                        let start = u32::try_from(group_edges.len()).expect("bounded edges");
                        let count = u32::try_from(group_found.len()).expect("bounded edges");
                        groups.push((start, count));
                        group_keys.push(*key);
                        group_edges.extend_from_slice(&group_found);
                        GroupSlot::Kept(index)
                    } else {
                        let index =
                            u32::try_from(expanded_groups.len()).expect("fewer than 2^32 groups");
                        expanded_groups.push(std::mem::take(&mut group_found));
                        GroupSlot::Expanded(index)
                    };
                    group_index.insert(*key, slot);
                    slot
                }
            };
            match slot {
                GroupSlot::Kept(index) => member_groups.push(index),
                GroupSlot::Expanded(index) => {
                    found.extend_from_slice(&expanded_groups[index as usize]);
                    expanded = true;
                }
            }
        }
        if expanded {
            found.sort_unstable();
            found.dedup();
        }
        found.retain(|reader| {
            members.contains(reader)
                && range_reference_keeps(state, &provisional, producer, &footprint, *reader)
        });
        let start = u32::try_from(edges.len()).expect("bounded edges");
        let count = u32::try_from(found.len()).expect("bounded edges");
        let groups_start = u32::try_from(groups_start).expect("bounded edges");
        let groups_count =
            u32::try_from(member_groups.len()).expect("bounded edges") - groups_start;
        readers.insert(
            producer.slot(),
            MemberEdges {
                start,
                count,
                groups_start,
                groups_count,
            },
        );
        edges.extend_from_slice(&found);
    }
    Closure {
        slots: state.nodes.len(),
        members: previous.to_vec(),
        readers,
        edges,
        member_groups,
        larger: vec![NO_GROUP; groups.len()],
        groups,
        group_keys,
        group_edges,
    }
}

/// The members of `closure` in the order of the ready queue (a node is ready once every member
/// it reads is ordered, and of the ready nodes the one whose anchor comes first is ordered next),
/// or the anchors of those a cycle leaves unordered, in cell order. The counts are kept by slot
/// and the ready queue is a heap (dc-10d9); the order is the one a map and an ordered set gave.
fn order<K: Ord + Copy>(
    closure: &Closure,
    key: impl Fn(NodeId) -> K,
    anchor: impl Fn(NodeId) -> CellKey,
) -> Result<Vec<NodeId>, Vec<CellKey>> {
    if closure.edges.is_empty() && closure.member_groups.is_empty() {
        let mut order = closure.members.clone();
        order.sort_unstable_by_key(|&node| (key(node), node));
        return Ok(order);
    }
    // A reader waits once for each path to it: each direct producer, and each group it reads
    // through. A group is done the moment its last producer is ordered (it is never queued), so
    // a reader becomes ready exactly when its last producer is ordered, as with every member's
    // readers expanded (dc-1nbp.10).
    let mut waiting = crate::slots::Slots::new(closure.slots, closure.members().len());
    for node in closure.members() {
        waiting.insert(node.slot(), 0u32);
    }
    let mut group_waiting = vec![0u32; closure.groups.len()];
    for node in closure.members() {
        for reader in closure.readers(*node) {
            *waiting.get_mut(reader.slot()).expect("a closure reader") += 1;
        }
        for group in closure.groups_of(*node) {
            group_waiting[*group as usize] += 1;
        }
    }
    for reader in &closure.group_edges {
        *waiting.get_mut(reader.slot()).expect("a closure reader") += 1;
    }
    // A group that follows others waits for them as for its own producers: theirs are among its.
    for next in closure.larger.iter().filter(|next| **next != NO_GROUP) {
        group_waiting[*next as usize] += 1;
    }
    let mut ready: BinaryHeap<Reverse<(K, NodeId)>> = closure
        .members()
        .iter()
        .filter(|node| waiting.get(node.slot()) == Some(&0))
        .map(|node| Reverse((key(*node), *node)))
        .collect();
    let mut order = Vec::with_capacity(closure.members().len());
    let mut release = |reader: NodeId, ready: &mut BinaryHeap<Reverse<(K, NodeId)>>| {
        let count = waiting.get_mut(reader.slot()).expect("a closure reader");
        *count -= 1;
        if *count == 0 {
            ready.push(Reverse((key(reader), reader)));
        }
    };
    while let Some(Reverse((_, node))) = ready.pop() {
        order.push(node);
        for &reader in closure.readers(node) {
            release(reader, &mut ready);
        }
        for &group in closure.groups_of(node) {
            let mut done = group;
            while done != NO_GROUP {
                let count = &mut group_waiting[done as usize];
                *count -= 1;
                if *count > 0 {
                    break;
                }
                for &reader in closure.group_readers(done) {
                    release(reader, &mut ready);
                }
                done = closure.larger[done as usize];
            }
        }
    }
    if order.len() < closure.members().len() {
        let mut cells: Vec<CellKey> = closure
            .members()
            .iter()
            .filter(|node| waiting.get(node.slot()).is_some_and(|count| *count > 0))
            .map(|node| anchor(*node))
            .collect();
        cells.sort();
        return Err(cells);
    }
    Ok(order)
}

/// The next node to evaluate: a node whose awaited cell is now evaluated, else the order's next.
/// When the order is done and nodes still wait, each waits on a node that waits too, which a
/// circular reference makes, and each is staged as not modelled. When everything is done and
/// formulas must be calculated again because a spill's area changed, the next wave begins.
fn next_node(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork) -> Option<NodeId> {
    loop {
        if !work.async_waits.is_empty() && !(work.overlapping && work.can_overlap_async()) {
            return None;
        }
        if let Some(node) = interested_node(state, work) {
            return Some(node);
        }
        // What is left reads a waiting call, or waits behind a fence or an array that one holds.
        if !work.async_waits.is_empty() {
            return None;
        }
        if work.segment_scheduling
            && (work.has_fences || !work.preferred.is_empty())
            && work.waves == 0
            && work.cyclic.is_empty()
            && let Some(segment) = active_segment(work)
        {
            let blocked: Vec<_> = work
                .waits_on
                .iter()
                .filter_map(|(&node, &Wait { on, .. })| {
                    (work.segment(node) == Some(segment)
                        && work.segment(on).is_some_and(|later| later > segment))
                    .then_some(node)
                })
                .collect();
            if !blocked.is_empty() {
                for node in blocked {
                    if let Some(Wait { on, .. }) = work.waits_on.remove(&node)
                        && let Some(waiters) = work.waiting.get_mut(&on)
                    {
                        waiters.retain(|n| *n != node);
                    }
                    let done = refused(
                        work,
                        NotModeled::Evaluation(EvalFault::NotModelled {
                            construct: "a dynamic prerequisite across an observation fence",
                            owner: "dc-hsa5.4",
                        }),
                    );
                    stage(state, inputs, work, node, done);
                }
                continue;
            }
            let mut stuck: Vec<_> = work
                .waits_on
                .keys()
                .copied()
                .filter(|node| work.segment(*node) == Some(segment))
                .collect();
            if !stuck.is_empty() {
                sort_members(state, inputs, &mut stuck);
                for node in stuck {
                    if let Some(Wait { on, .. }) = work.waits_on.remove(&node)
                        && let Some(waiters) = work.waiting.get_mut(&on)
                    {
                        waiters.retain(|n| *n != node);
                    }
                    keep(state, inputs, work, node);
                }
                continue;
            }
        }
        if let Some(node) = work.ready.pop_front() {
            if work.range_refused.contains(&node) && !work.range_trials.contains(&node) {
                continue;
            }
            return Some(node);
        }
        if work.next < work.order.len() {
            let node = work.order[work.next];
            work.next += 1;
            // A debug build evaluates the formulas sure to wait as well, to see that they do.
            let waits = !cfg!(debug_assertions)
                && work.sought.as_ref().is_some_and(|sought| sought.sure.binary_search(&node).is_ok());
            if waits
                || work.range_refused.contains(&node) && !work.range_trials.contains(&node)
                || work.progress.is_evaluated(node)
                || work.waits_on.contains_key(&node)
            {
                continue;
            }
            return Some(node);
        }
        if let Some(sought) = work.sought.take()
            && !(work.waits_on.is_empty() && sought.sure.is_empty())
        {
            work.sweep_what_waits(state, sought);
            continue;
        }
        if !work.waits_on.is_empty() {
            // Each waits on a formula that waits too: a cycle only the evaluations found.
            let stuck: Vec<NodeId> = work.waits_on.keys().copied().collect();
            work.waits_on.clear();
            work.waiting.clear();
            #[cfg(feature = "schedule-trace")]
            schedule_trace::record(work, || ScheduleStep::Stuck(schedule_trace::slots(&stuck)));
            if work.iterative_range() {
                // Preserve the historical values needed by a later ordinary
                // calculation; a refusal result would overwrite those seeds.
                work.failure = Some(dynamic_range_failure());
                return None;
            } else if work.iteration.enabled() {
                let mut stuck = stuck;
                sort_members(state, inputs, &mut stuck);
                work.add_cyclic(state, stuck.iter().copied());
                work.ready.extend(stuck);
            } else {
                for node in stuck {
                    keep(state, inputs, work, node);
                }
            }
            continue;
        }
        if work.iterating() && next_pass(state, work) {
            continue;
        }
        if !work.rewave.is_empty() {
            next_wave(state, inputs, work);
            continue;
        }
        return None;
    }
}

/// The static prerequisites of an order's nodes, shared by viewport priority and scalar pool
/// admission: for each reader of the order, the producers of the order it reads directly, and the
/// shared reads ([`ReadGroup`]) it reads, each group with its producers of the order held once
/// (dc-4au75: a range that N formulas read gave each of them its M cells, N x M entries).
#[derive(Debug, Default)]
pub(crate) struct Precedents {
    direct: BTreeMap<NodeId, Vec<NodeId>>,
    reads: BTreeMap<NodeId, Vec<u32>>,
    groups: Vec<Vec<NodeId>>,
}

impl Precedents {
    fn is_empty(&self) -> bool {
        self.direct.is_empty() && self.reads.is_empty()
    }

    /// Calls `visit` with each producer `reader` reads: its direct ones, and those of each group
    /// it reads that `seen` does not hold yet, which it then holds.
    fn each_producer(&self, reader: NodeId, seen: &mut [bool], mut visit: impl FnMut(NodeId)) {
        for &producer in self.direct.get(&reader).into_iter().flatten() {
            visit(producer);
        }
        for &group in self.reads.get(&reader).into_iter().flatten() {
            if !std::mem::replace(&mut seen[group as usize], true) {
                for &producer in &self.groups[group as usize] {
                    visit(producer);
                }
            }
        }
    }

    /// Whether `done` holds for every producer `reader` reads. `groups_done` keeps the answer for
    /// each group asked about, `None` at first.
    fn all_done(
        &self,
        reader: NodeId,
        groups_done: &mut [Option<bool>],
        done: impl Fn(NodeId) -> bool,
    ) -> bool {
        self.direct
            .get(&reader)
            .into_iter()
            .flatten()
            .all(|producer| done(*producer))
            && self.reads.get(&reader).into_iter().flatten().all(|&group| {
                *groups_done[group as usize].get_or_insert_with(|| {
                    self.groups[group as usize]
                        .iter()
                        .all(|producer| done(*producer))
                })
            })
    }

    /// The entries held: direct producers, groups read, and group producers.
    #[cfg(test)]
    fn entry_count(&self) -> usize {
        self.direct.values().map(Vec::len).sum::<usize>()
            + self.reads.values().map(Vec::len).sum::<usize>()
            + self.groups.iter().map(Vec::len).sum::<usize>()
    }
}

/// The [`Precedents`] of `order`: a producer's readers are those [`grouped_readers_into`] finds
/// with its published areas, the readers [`readers_into`] finds.
fn scheduling_precedents(state: &EngineState, inputs: &ModelRoot, order: &[NodeId]) -> Precedents {
    let members: BTreeSet<_> = order.iter().copied().collect();
    let mut precedents = Precedents::default();
    let mut index: HashMap<ReadGroup, u32, BuildHasherDefault<crate::graph::BlockHasher>> =
        HashMap::default();
    let (mut direct, mut keys, mut readers) = (Vec::new(), Vec::new(), Vec::new());
    let mut blankless = Blankless::default();
    for &node in order {
        let footprint = published_areas(state, inputs, node);
        grouped_readers_into(state, inputs, node, &footprint, &mut direct, &mut keys, &mut blankless);
        with_larger(state, &mut keys);
        for &reader in &direct {
            if members.contains(&reader) {
                precedents.direct.entry(reader).or_default().push(node);
            }
        }
        for key in &keys {
            let group = match index.get(key) {
                Some(group) => *group,
                None => {
                    let group =
                        u32::try_from(precedents.groups.len()).expect("fewer than 2^32 groups");
                    precedents.groups.push(Vec::new());
                    index.insert(*key, group);
                    group_readers_into(state, inputs, *key, &mut readers);
                    for &reader in &readers {
                        if members.contains(&reader) {
                            precedents.reads.entry(reader).or_default().push(group);
                        }
                    }
                    group
                }
            };
            precedents.groups[group as usize].push(node);
        }
    }
    precedents
}

fn parallel_limit(state: &EngineState, node: NodeId) -> Option<usize> {
    match state.bindings.get(&node)? {
        Binding::Placed(instance, ArrayRole::Cell | ArrayRole::Spill) => {
            instance.plan().parallel_call_limit(&state.callables)
        }
        _ => None,
    }
}

/// Reserve a place from the cell's first suspended instruction through its
/// completion, including pure prefixes before a native call. Resuming a prefix
/// cannot start an additional call outside the admitted capacity.
fn parallel_reservations(
    state: &EngineState,
    work: &RecalcWork,
) -> Option<(usize, BTreeSet<NodeId>)> {
    if !work.parallel_scheduling {
        return None;
    }
    let mut held = BTreeMap::new();
    for (node, local) in work
        .suspended
        .iter()
        .filter(|(node, _)| !work.async_waits.contains_key(node))
        .map(|(node, local)| (Some(*node), local))
        .chain(std::iter::once((
            work.local.current_node.get(),
            &work.local,
        )))
    {
        if local.activation.is_some()
            && let Some(node) = node
            && !work.progress.is_evaluated(node)
            && let Some(limit) = parallel_limit(state, node)
        {
            held.insert(node, limit);
        }
    }
    Some((*held.values().min()?, held.into_keys().collect()))
}

/// The node [`interested_node`] takes next, the quanta the preferred nodes have had, and where it is
/// queued: in `ready`, or after `next` in `order`.
type Choice = (NodeId, usize, Result<usize, usize>);

/// Choose one quantum without moving admitted reference ranks. Off-interest
/// work gets the eighth contested quantum; pool cells share by service age.
fn choose_node(state: &EngineState, work: &RecalcWork) -> Option<Choice> {
    let parallel = parallel_reservations(state, work);
    let completed_placement = work.parallel_scheduling
        && (work.local.placement.is_some()
            || work
                .suspended
                .values()
                .any(|local| local.placement.is_some()));
    if !work.overlapping
        && (!work.segment_scheduling
            || (!work.has_fences
                && work.preferred.is_empty()
                && parallel.is_none()
                && !completed_placement))
        || work.waves != 0
        || !work.cyclic.is_empty()
    {
        return None;
    }
    let segment = active_segment(work)?;
    // Pure native computation may overlap. Placement still waits for earlier
    // array reservations in place_value, without repeating the completed call.
    let is_array = |node: NodeId| {
        matches!(
            state.bindings.get(&node),
            Some(Binding::Placed(
                _,
                ArrayRole::LegacyFill(_) | ArrayRole::Spill
            ))
        )
    };
    let first_array = std::cell::OnceCell::new();
    let first_array = || {
        *first_array.get_or_init(|| {
            work.order
                .iter()
                .copied()
                .filter(|node| is_array(*node) && !work.progress.is_evaluated(*node))
                .filter(|node| !work.waits_on.contains_key(node))
                .min_by_key(|node| work.rank(*node))
        })
    };
    let mut groups_done = vec![None; work.precedents.groups.len()];
    // Without priorities the choice is by rank alone, the order the index holds a segment in.
    let by_rank = work.preferred.is_empty() && parallel.is_none() && !completed_placement;
    let mut index = segment_index(work);
    let len = index.nodes[segment].len();
    index.passed.enter(segment, len);
    // With every place for a call taken, a cell with a call cannot be chosen unless it has begun.
    // Those cells are left out here, for each quantum chooses and a sheet can hold many thousands.
    let full = work.preferred.is_empty()
        && !work.overlapping
        && parallel.as_ref().is_some_and(|(limit, held)| held.len() >= *limit);
    if full && !index.without_calls.contains_key(&segment) {
        let without = index.nodes[segment]
            .iter()
            .copied()
            .filter(|node| {
                !matches!(state.bindings.get(node), Some(Binding::Placed(instance, _)) if instance.plan().has_user_calls())
            })
            .collect();
        index.without_calls.insert(segment, without);
    }
    let index = index;
    let begun: Vec<_> = if full {
        let begun = work.suspended.keys().copied().chain(work.local.current_node.get());
        begun.filter(|node| work.segment(*node) == Some(segment)).collect()
    } else {
        Vec::new()
    };
    let from = if segment == index.open {
        index.open_at
    } else {
        0
    };
    let mut unqueued = BTreeSet::new();
    // An array whose result fills more than its own cell, held until the earlier arrays are placed.
    let holds_placement = |node: NodeId| {
        work.overlapping
            && (work.local.current_node.get() == Some(node) && work.local.placement.is_some()
                || work.suspended.get(&node).is_some_and(|local| local.placement.is_some()))
    };
    // With a call waiting, the evaluated prefix of the index stops at it, so the queue is scanned instead.
    let queue = || work.ready.iter().chain(&work.order[work.next..]).copied();
    let queued = work.overlapping && by_rank;
    let preferred_left = std::cell::OnceCell::new();
    let any_preferred = || work.preferred.iter().any(|node| !work.progress.is_evaluated(*node));
    let mut release_arrays = false;
    loop {
        let nodes = &index.nodes[segment][..];
        let from = if queued || full { nodes.len() } else { from };
        let without_calls = index.without_calls.get(&segment).filter(|_| full);
        let candidates = begun
            .iter()
            .chain(without_calls.into_iter().flatten())
            .copied()
            .chain(index.passed.open_nodes(nodes, from, |node| work.progress.is_evaluated(node)))
            .chain(queue().take(if queued { usize::MAX } else { 0 }))
            .filter(|node| !queued || work.segment(*node) == Some(segment))
            .filter(|node| !work.progress.is_evaluated(*node) && !work.waits_on.contains_key(node))
            .filter(|node| !work.async_waits.contains_key(node))
            .filter(|node| {
                release_arrays || !holds_placement(*node) || first_array() == Some(*node)
            })
            .filter(|node| !unqueued.contains(node))
            .filter(|node| {
                work.precedents
                    .all_done(*node, &mut groups_done, |producer| {
                        work.progress.is_evaluated(producer)
                    })
            })
            .filter(|node| {
                let Some((limit, held)) = &parallel else {
                    return true;
                };
                if held.contains(node)
                    || work
                        .suspended
                        .get(node)
                        .is_some_and(|local| local.placement.is_some())
                    || work.local.current_node.get() == Some(*node)
                        && work.local.placement.is_some()
                {
                    return true;
                }
                match state.bindings.get(node) {
                    Some(Binding::Placed(instance, _)) if instance.plan().has_user_calls() => {
                        parallel_limit(state, *node)
                            .is_some_and(|own| held.len() < (*limit).min(own))
                    }
                    _ => true,
                }
            })
            .filter(|node| {
                work.overlapping
                    || !is_array(*node)
                    || first_array() == Some(*node)
                    || work.parallel_scheduling && parallel_limit(state, *node).is_some()
            });
        let mut preferred = None;
        let mut other = None;
        for node in candidates {
            let rank = work.rank(node);
            if work.preferred.contains(&node) {
                let age = if parallel.is_some() || completed_placement {
                    work.last_service.get(&node).copied().unwrap_or(0)
                } else {
                    0
                };
                if preferred.is_none_or(|held: (u64, usize, NodeId)| (age, rank, node) < held) {
                    preferred = Some((age, rank, node));
                }
            } else {
                let age = if work.preferred.is_empty() && parallel.is_none() && !completed_placement
                {
                    0
                } else {
                    work.last_service.get(&node).copied().unwrap_or(0)
                };
                if other.is_none_or(|held: (u64, usize, NodeId)| (age, rank, node) < held) {
                    other = Some((age, rank, node));
                }
                if by_rank {
                    break;
                }
            }
            // The cells come by rank, after those already begun, which have had a quantum. So
            // after one that has had none, none is chosen before it. A sheet can hold many thousands, and each quantum chooses.
            if other.is_some_and(|(age, ..)| age == 0)
                && (preferred.is_some_and(|(age, ..)| age == 0) || !*preferred_left.get_or_init(any_preferred))
            {
                break;
            }
        }
        let (node, quanta) = match (preferred, other) {
            (Some(_), Some((_, _, node))) if work.preferred_quanta >= 7 => (node, 0),
            (Some((_, _, node)), Some(_)) => (node, work.preferred_quanta + 1),
            (Some((_, _, node)), None) | (None, Some((_, _, node))) => (node, 0),
            (None, None) if work.overlapping && !release_arrays && work.async_waits.is_empty() => {
                release_arrays = true;
                continue;
            }
            (None, None) => return None,
        };
        // Only a queued node can be chosen. The one chosen is near the front of its queue.
        if let Some(position) = work.ready.iter().position(|held| *held == node) {
            return Some((node, quanta, Ok(position)));
        }
        if let Some(position) = work.order[work.next..]
            .iter()
            .position(|held| *held == node)
        {
            return Some((node, quanta, Err(position)));
        }
        unqueued.insert(node);
    }
}

/// Takes the node [`choose_node`] chooses from its queue.
fn interested_node(state: &EngineState, work: &mut RecalcWork) -> Option<NodeId> {
    let (node, quanta, position) = choose_node(state, work)?;
    work.preferred_quanta = quanta;
    let holds = if work.local.current_node.get() == Some(node) {
        work.local.placement.is_some()
    } else {
        work.suspended.get(&node).is_some_and(|local| local.placement.is_some())
    };
    work.place_now = (work.overlapping && holds).then_some(node);
    match position {
        Ok(position) => {
            work.ready.remove(position);
        }
        Err(position) => {
            // The others keep their order, in which a producer comes before its readers.
            work.order[work.next..=work.next + position].rotate_right(1);
            work.next += 1;
        }
    }
    Some(node)
}

/// The nodes of a recalculation by segment, and how far its segments are done, so that finding
/// the active segment, its next node and the results to publish before a fence does not scan every
/// node: with a segment for each add-in call that made a recalculation quadratic.
/// [`segment_index`] brings it up to date from the journal of [`Progress`].
#[derive(Debug, Default)]
struct SegmentIndex {
    /// Whether `nodes` holds the present segments; changing a segment clears it.
    built: bool,
    /// Each segment's nodes, by reference rank.
    nodes: Vec<Vec<NodeId>>,
    /// Every node of the segments before `open`, and the first `open_at` of `open`, is evaluated.
    open: usize,
    open_at: usize,
    /// A segment's nodes that make no add-in call, by reference rank, once they are asked for.
    without_calls: BTreeMap<usize, Vec<NodeId>>,
    /// The evaluated nodes to step over in the segment being worked on.
    passed: Passed,
    /// Every staged result of the segments before this one is published.
    unpublished: usize,
    /// How much of the journal is taken in.
    taken: usize,
}

/// Steps over the evaluated nodes of a segment. While a call is out, the nodes after it are
/// evaluated and [`SegmentIndex::open_at`] stays at the call, so without this each choice walked
/// every node evaluated since. For each place of the segment, the next place that may hold a node
/// to evaluate, itself at first. A node opened again starts it anew.
#[derive(Debug, Default)]
struct Passed {
    segment: usize,
    next: Vec<Cell<usize>>,
}

impl Passed {
    fn enter(&mut self, segment: usize, len: usize) {
        if self.segment != segment || self.next.len() != len {
            *self = Passed { segment, next: (0..len).map(Cell::new).collect() };
        }
    }

    /// The nodes from `from` on that are not evaluated, in their order.
    fn open_nodes<'a>(
        &'a self,
        nodes: &'a [NodeId],
        from: usize,
        evaluated: impl Fn(NodeId) -> bool + 'a,
    ) -> impl Iterator<Item = NodeId> + 'a {
        let mut at = from;
        std::iter::from_fn(move || {
            loop {
                let mut open = at;
                while let Some(next) = self.next.get(open).map(Cell::get).filter(|next| *next != open) {
                    open = next;
                }
                // Shorten the way for the next walk.
                while at < open {
                    at = self.next[at].replace(open);
                }
                let node = *nodes.get(open)?;
                at = open + 1;
                if !evaluated(node) {
                    return Some(node);
                }
                self.next[open].set(at);
                at = open;
            }
        })
    }
}

fn segment_index(work: &RecalcWork) -> std::cell::RefMut<'_, SegmentIndex> {
    use crate::read::Standing;
    let mut held = work.segment_index.borrow_mut();
    let index = &mut *held;
    let kept = work.progress.journal();
    let journal = kept.unwrap_or_default();
    if !index.built || kept.is_none() {
        let mut nodes: Vec<_> = work.places.iter().map(|(node, place)| (place.segment, *node, place.rank)).collect();
        nodes.sort_by_key(|(.., rank)| *rank);
        *index = SegmentIndex {
            built: true,
            taken: journal.len(),
            ..SegmentIndex::default()
        };
        for (own, node, _) in nodes {
            if index.nodes.len() <= own {
                index.nodes.resize_with(own + 1, Vec::new);
            }
            index.nodes[own].push(node);
        }
    }
    for (node, standing) in &journal[index.taken..] {
        let Some(own) = work.segment(*node) else {
            continue;
        };
        match standing {
            Standing::Staged => index.unpublished = index.unpublished.min(own),
            Standing::Open => {
                index.passed = Passed::default();
                if own <= index.open {
                    (index.open, index.open_at) = (own, 0);
                }
            }
        }
    }
    index.taken = journal.len();
    while let Some(nodes) = index.nodes.get(index.open) {
        match nodes.get(index.open_at) {
            Some(node) if work.progress.is_evaluated(*node) => index.open_at += 1,
            Some(_) => break,
            None => (index.open, index.open_at) = (index.open + 1, 0),
        }
    }
    held
}

/// The first segment with a node to evaluate that does not await a semantic reevaluation.
fn active_segment(work: &RecalcWork) -> Option<usize> {
    let index = segment_index(work);
    let mut from = index.open_at;
    (index.open..index.nodes.len()).find(|&segment| {
        index.nodes[segment][std::mem::take(&mut from)..]
            .iter()
            .any(|node| {
                !work.progress.is_evaluated(*node)
                    && !(work.semantic_waits.contains(node) && work.waits_on.contains_key(node))
            })
    })
}

/// Whether a segment before `segment` holds a staged result that is not published.
fn unpublished_before(work: &RecalcWork, segment: usize) -> bool {
    let mut index = segment_index(work);
    let end = segment.min(index.nodes.len());
    while index.unpublished < end {
        if index.nodes[index.unpublished].iter().any(|&node| {
            work.progress
                .staged(node)
                .is_some_and(|result| !work.already_published(node, result))
        }) {
            return true;
        }
        index.unpublished += 1;
    }
    false
}

/// Ends a pass of an iterating recalculation: when it changed an evaluated formula's value
/// by the maximum change or more and fewer passes than the maximum have run, begins the next
/// pass, every node of the order no longer evaluated (its staged result stands until it is
/// evaluated again), and returns true.
fn next_pass(state: &EngineState, work: &mut RecalcWork) -> bool {
    if work.iteration_complete {
        return false;
    }
    work.passes += 1;
    let change = work
        .order
        .iter()
        .filter_map(|node| {
            let start = work.pass_start.get(node);
            let before = start.and_then(|start| start.value.as_ref());
            let after = work
                .progress
                .staged(*node)
                .and_then(FormulaResult::calculated)
                .map(|(value, _)| value);
            // P14 measures scalar downstream changes. Array/spill repair keeps
            // its separate wave boundary rather than extending the scalar sweep.
            if !work.cyclic.contains(node)
                && (work.filled.get(*node).is_some_and(Option::is_some)
                    || after.is_none_or(|value| {
                        value.as_array().is_some() || value.as_reference().is_some()
                    }))
            {
                // Preserve the existing non-scalar boundary at MaxChange zero.
                Some(0.0)
            } else if let Some(fill) = work.spills.get(live_anchor(state, *node)) {
                change_of_fill(start, fill)
            } else {
                change_between(before, after)
            }
        })
        .reduce(calc_value::SameBits::larger);
    if work.passes >= work.iteration.max_iterations()
        || change.is_none_or(|change| change < work.iteration.max_change())
    {
        use crate::contract::{IterationObservation, IterationStop};

        let members: Vec<_> = work
            .order
            .iter()
            .filter(|node| work.cyclic.contains(*node))
            .take(200)
            .map(|&node| live_anchor(state, node))
            .collect();
        let omitted_members = work.cyclic.len().saturating_sub(members.len());
        let stop = if work.passes >= work.iteration.max_iterations() {
            IterationStop::MaximumIterations
        } else if change.is_none() {
            IterationStop::NoNumericSample
        } else {
            IterationStop::Converged
        };
        let reads = std::mem::take(&mut work.iteration_reads);
        work.last_iteration = Some(IterationObservation {
            members,
            omitted_members,
            passes: work.passes,
            residual_bits: change.map(f64::to_bits),
            max_change_bits: work.iteration.max_change().to_bits(),
            stop,
            reads: reads.entries.into_iter().collect(),
            reads_limited: reads.limited,
        });
        work.iteration_complete = true;
        return false;
    }
    work.open_pass(PassReason::IterationSweep(work.passes));
    work.iterates.begin();
    work.iteration_reads = IterativeReads::default();
    work.pass_start = work
        .progress
        .staged_results()
        .map(|(node, result)| {
            let value = result.calculated().map(|(value, _)| value.clone());
            (node, PassStart { value, fill: work.spills.get(live_anchor(state, node)).cloned() })
        })
        .collect();
    for node in &work.order {
        work.progress.schedule(*node);
    }
    work.next = 0;
    true
}

/// P14's text, error and logical outputs supply no numeric stopping sample.
/// A numeric output uses its prior number, or zero for a prior text/error/logical.
/// Eng17's positive/negative eighth controls distinguish this from TRUE-to-one coercion.
/// No samples stops even at MaxChange zero; a numeric zero change still uses the
/// strict threshold comparison. Array and missing outcomes retain their prior rule.
/// Other result shapes retain the conservative unequal-value rule.
fn change_between(before: Option<&CalcValue>, after: Option<&CalcValue>) -> Option<f64> {
    Some(match (before, after) {
        (_, Some(b))
            if b.as_text().is_some() || b.as_error().is_some() || b.as_logical().is_some() =>
        {
            return None;
        }
        // Excel's number past the largest double, whose difference is no number: it has changed or not.
        (Some(a), Some(b)) if a.is_excel_overflow() || b.is_excel_overflow() => {
            if a == b { 0.0 } else { f64::INFINITY }
        }
        (Some(a), Some(b)) => match (a.as_number(), b.as_number()) {
            (Some(x), Some(y)) => (x - y).abs(),
            (None, Some(y))
                if a.as_text().is_some() || a.as_error().is_some() || a.as_logical().is_some() =>
            {
                y.abs()
            }
            _ if a == b => 0.0,
            _ => f64::INFINITY,
        },
        (None, None) => 0.0,
        _ => f64::INFINITY,
    })
}

/// What a formula held when a pass began: its value, and the cells it filled.
#[derive(Debug)]
struct PassStart {
    value: Option<CalcValue>,
    fill: Option<Spill>,
}

/// The largest change of a cell of `fill` since `start`. Excel counts every cell of an array and not only the
/// first (Excel 16.0.20729, engine cases ms-dotorder-c*, -err, -word and
/// -echoarray); a cell not filled before had 0.
fn change_of_fill(start: Option<&PassStart>, fill: &Spill) -> Option<f64> {
    let before = start.and_then(|start| start.fill.as_ref());
    let zero = CalcValue::number(0.0);
    let first = fill.area().first();
    let shape = fill.values().shape();
    (0..shape.rows)
        .flat_map(|row| (0..shape.cols).map(move |column| (row, column)))
        .filter_map(|(row, column)| {
            let at = CellKey::new(first.sheet(), first.row() + row as u32, first.column() + column as u32).ok()?;
            let held = match before {
                Some(before) if before.area().contains(at) => before.value_at(at),
                _ if at == first => start.and_then(|start| start.value.as_ref()).unwrap_or(&zero),
                _ => &zero,
            };
            change_between(Some(held), Some(fill.value_at(at)))
        })
        .reduce(calc_value::SameBits::larger)
}

/// How a wave began, as far as the formulas calculated since have changed it.
#[derive(Debug)]
struct WaveStart {
    wave: u32,
    roots: BTreeSet<NodeId>,
    repairing: bool,
    /// The formulas on a cycle and those left uncalculated, of which there are only ever more.
    circular: (usize, usize),
    /// What each formula staged since held when the wave began.
    before: BTreeMap<NodeId, Held>,
    /// Whether one of them gives a result that does not follow from what it reads.
    unsteady: bool,
}

/// What a recalculation holds of one formula, for [`skip_repeats`] to compare.
#[derive(Debug, PartialEq)]
struct Held {
    result: Option<Result<CalcValue, NotModeled>>,
    filled: Option<Option<GridArea>>,
    blocked: Option<GridArea>,
    dynamic: Option<Vec<Prerequisite>>,
}

impl Held {
    fn of(state: &EngineState, work: &RecalcWork, node: NodeId) -> Self {
        Self {
            result: work.progress.staged(node).and_then(|result| match result {
                FormulaResult::Calculated { value, .. } => Some(Ok(value.clone())),
                FormulaResult::NotModeled { refusal, .. } => Some(Err(refusal.clone())),
                FormulaResult::FileCached(_) => None,
            }),
            filled: work.filled.get(node).copied(),
            blocked: work.blocked_spills.get(&live_anchor(state, node)).copied(),
            dynamic: work.dynamic.get(node).cloned(),
        }
    }
}

/// Keeps what `node` holds, before its new result replaces it, for [`skip_repeats`].
fn keep_before_stage(state: &EngineState, work: &mut RecalcWork, node: NodeId) {
    let Some(mut start) = work.wave_start.take() else {
        return;
    };
    start.unsteady |= state.volatile.contains(&node)
        || !matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if !instance.plan().has_user_calls());
    start.before.entry(node).or_insert_with(|| Held::of(state, work, node));
    work.wave_start = Some(start);
}

/// Counts waves that would only repeat as run. A wave that begins as an earlier one did, with the same
/// formulas to calculate again, results and spills, is followed by the same waves as that one, round after
/// round, until the limit refuses the formulas: whole rounds are left out, so that the last waves and the
/// refusal are those of the full count (dc-v3ikr.34: `=C2:C$5>1` and a MAP over its cells, whose sizes
/// change each other, had every formula beside them calculated 33 times).
///
/// Every later wave is compared with the second, and then with the third, fifth, ninth and seventeenth. Only
/// a repair of certificates is compared with the first: most recalculations with a further wave have one alone.
fn skip_repeats(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork) {
    if work.iteration.enabled() || work.waves >= wave_limit(state) {
        return;
    }
    let circular = (work.cyclic.len(), work.kept.len());
    if let Some(start) = work.wave_start.take() {
        let repeats = !start.unsteady
            && start.repairing == work.repairing_certificates
            && start.circular == circular
            && start.roots == work.rewave
            && start.before.iter().all(|(node, held)| *held == Held::of(state, work, *node));
        if repeats {
            let round = work.waves - start.wave;
            let skipped = (wave_limit(state) - work.waves) / round * round;
            #[cfg(feature = "schedule-trace")]
            schedule_trace::record(work, || ScheduleStep::Skip(skipped));
            work.waves += skipped;
            // [`queue_certificate_repairs`] begins no repair after the last wave.
            if work.waves == wave_limit(state) && std::mem::take(&mut work.repairing_certificates) {
                let unsettled = std::mem::take(&mut work.rewave).into_iter().collect();
                refuse_unsettled(state, inputs, work, unsettled);
            }
            return;
        }
        if !work.waves.is_power_of_two() {
            work.wave_start = Some(start);
            return;
        }
    }
    if work.waves.is_power_of_two() || work.waves == 0 && work.repairing_certificates {
        work.wave_start = Some(WaveStart {
            wave: work.waves,
            roots: work.rewave.clone(),
            repairing: work.repairing_certificates,
            circular,
            before: BTreeMap::new(),
            unsteady: false,
        });
    }
}

/// Begins the next wave: the formulas to calculate again and their dirty closure, ordered, each
/// no longer evaluated (its staged result and spill stand until it is evaluated again).
fn next_wave(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork) {
    // A repaired footprint/topology can change a previously converged value. Keep the
    // existing repair-wave policy, including another stopping decision, across owner yields.
    work.iteration_complete = false;
    skip_repeats(state, inputs, work);
    if work.rewave.is_empty() {
        return;
    }
    let roots = std::mem::take(&mut work.rewave);
    work.waves += 1;
    work.settled.clear();
    let reason = if std::mem::take(&mut work.repairing_certificates) {
        PassReason::DependencyRepair
    } else {
        PassReason::SpillShape
    };
    work.open_pass(reason);
    let areas = |node: NodeId| -> Vec<GridArea> {
        match work.filled.get(node) {
            Some(filled) => filled.iter().copied().collect(),
            None => published_areas(state, inputs, node),
        }
    };
    let ordered = if work.waves > wave_limit(state) {
        Err(())
    } else {
        let sweeps = work.iteration.enabled() && !work.iterative_range();
        schedule(state, inputs, roots.clone(), None, &areas, None, None, sweeps).map_err(|_| ())
    };
    match ordered {
        Ok(Scheduled {
            mut order,
            mut cyclic,
            mut swept,
        }) => {
            work.invalidated_outside.extend(
                order
                    .iter()
                    .copied()
                    .filter(|node| !work.admission.scope.contains(live_anchor(state, *node))),
            );
            order.retain(|node| {
                work.admission.scope.contains(live_anchor(state, *node))
                    && !work.range_refused.contains(node)
                    && !work.held_through.contains(node)
            });
            cyclic.retain(|node| work.admission.scope.contains(live_anchor(state, *node)));
            if work.iterative_range()
                && cyclic.iter().any(|node| !work.range_refused.contains(node))
            {
                work.failure = Some(dynamic_range_failure());
                return;
            }
            swept.retain(|node| work.admission.scope.contains(live_anchor(state, *node)));
            work.seek(state, cyclic, swept);
            work.iterates.begin();
            for node in &order {
                let evaluated = work.progress.is_evaluated(*node);
                work.progress.schedule(*node);
                if evaluated {
                    let at = live_anchor(state, *node);
                    if work.spills.remove(at).is_some() {
                        work.progress.observation_changes([*node]);
                    }
                }
            }
            work.order = order;
            work.next = 0;
            #[cfg(feature = "schedule-trace")]
            schedule_trace::record(work, || ScheduleStep::Wave);
        }
        Err(()) => {
            #[cfg(feature = "schedule-trace")]
            schedule_trace::record(work, || ScheduleStep::Refuse(schedule_trace::slots(&roots)));
            let refusal = NotModeled::Evaluation(EvalFault::NotModelled {
                construct: "spill ranges that kept changing size within one recalculation",
                owner: "dc-b1l",
            });
            let refusing: Vec<_> =
                (roots.into_iter()).filter(|node| !work.range_refused.contains(node)).collect();
            // All are open before the first is refused: one that reads another's cells is refused in its turn.
            for &node in &refusing {
                work.progress.schedule(node);
            }
            for node in refusing {
                let done = refused(work, refusal.clone());
                stage(state, inputs, work, node, done);
            }
            work.rewave.clear();
        }
    }
}

/// Leaves `node` uncalculated, as Excel leaves a formula on a circular reference, or one that reads
/// such a formula, while iterative calculation is off (dc-10y, dc-y2o.1; see the module
/// documentation): it joins the formulas every recalculation calculates again, and its cell keeps
/// what it holds, published as the circular-reference rule's value
/// ([`Calculation::held_by_circular_rule`]) by this recalculation. A formula entered since its last
/// result shows 0; one this engine calculated before keeps that value; one it never calculated
/// keeps the value the file stored for it, and an empty text when the file stored none (Excel
/// 16.0.20527, 2026-10-30, tests/fixtures/dc_y2o: stored 77 and 55, 999 in a reader, "abc", #N/A
/// stay after a full rebuild, and a formula stored without a value holds an empty text, which
/// Excel saves as `t="str"`). A previously calculated dynamic spill keeps its displayed cells
/// under the same circular rule as its anchor while its old area is still available.
fn keep(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork, node: NodeId) {
    work.kept.insert(node);
    work.add_cyclic(state, [node]);
    let at = live_anchor(state, node);
    let rule = work.calculation.clone().with_circular_rule();
    let entered = state.entered.contains(&node);
    // What a file stores for a spill stays as well, with all its cells (Excel 20729, spill-own-source-stored).
    let stored = matches!(state.result(at), Some(FormulaResult::FileCached(_)))
        .then(|| state.cached_arrays.get(at).filter(|stored| !stored.is_fixed()))
        .flatten();
    let spill = state.spills.get(at).or(stored).filter(|_| !entered);
    // Excel 20625 (dc-mlhgn). Even if the new reference has different dimensions, the cycle leaves the old image in
    // place. Do not reinstall it over an edit or a competing spill.
    let place = spill.filter(|previous| !previous.is_fixed()).map(|previous| {
        let shared = shared_of!(work);
        collision(shared.view(state, inputs, &work.local), shared.placing(), node, at, previous.area())
    });
    let mut blocked = None;
    let held = if entered {
        Some((CalcValue::number(0.0), rule))
    } else if let Some(previous) = spill
        && matches!(place, Some(Collision::Blocked))
    {
        // An entry over a cell of the spill (Excel 20729, engine case fuzz-67415b0695f10d3e).
        blocked = Some(previous.area());
        Some((CalcValue::error(calc_value::WorksheetErrorCode::Spill), rule))
    } else if spill.is_some_and(Spill::is_fixed) || !matches!(place, None | Some(Collision::Free)) {
        None
    } else {
        match state.result(at) {
            Some(FormulaResult::Calculated { value, calculation }) => {
                let rule = if calculation.holds_an_evaluation()
                    || !calculation.held_by_circular_rule()
                {
                    rule.with_evaluated_hold()
                } else {
                    rule
                };
                let rule = if calculation.reads_external_links() {
                    rule.with_external_links()
                } else {
                    rule
                };
                Some((value.clone(), rule))
            }
            Some(FormulaResult::NotModeled { .. }) => None,
            _ if spill.is_none() && inputs
                .definitions()
                .array(at)
                .is_some_and(|array| array.area().cell_count() > 1) =>
            {
                None
            }
            Some(FormulaResult::FileCached(cache)) => Some((cache.value().to_value(), rule)),
            None => Some((
                CalcValue::text(calc_value::ExcelText::from_utf16_code_units(Vec::new())),
                rule,
            )),
        }
    };
    let done = match held {
        Some((value, calculation)) => Done {
            result: FormulaResult::Calculated { value, calculation },
            spill: spill.filter(|_| blocked.is_none()).cloned(),
            blocked,
            dynamic: spill
                .into_iter()
                .flat_map(|previous| spill::beside_anchor(previous.area()))
                .map(Prerequisite::Area)
                .collect(),
        },
        None => refused(work, circular()),
    };
    stage(state, inputs, work, node, done);
}

/// The refusal of a formula on a circular reference while iterative calculation is off whose held
/// value this engine does not model, including an unavailable spill area or a legacy array.
fn circular() -> NotModeled {
    NotModeled::Evaluation(EvalFault::NotModelled {
        construct: "a spilled or multi-cell array formula on a circular reference with iterative calculation off",
        owner: "dc-y2o",
    })
}

/// A staged refusal, with no spill and no dynamic prerequisite.
fn refused(work: &RecalcWork, refusal: NotModeled) -> Done {
    refused_by(&work.calculation, refusal)
}

/// A staged refusal by `calculation`, with no spill and no dynamic prerequisite.
fn refused_by(calculation: &Calculation, refusal: NotModeled) -> Done {
    Done {
        result: FormulaResult::NotModeled {
            refusal,
            calculation: calculation.clone(),
        },
        spill: None,
        blocked: None,
        dynamic: Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ReferenceWait {
    #[default]
    None,
    /// A final reference is waiting to find out whether its destination is free.
    Placement,
    /// An existing spill has confirmed its new extent and needs only source values.
    Source(GridArea),
}

#[derive(Clone, Copy, Debug)]
struct Wait {
    on: NodeId,
    reference: ReferenceWait,
    /// What the formula gives is known, and only the room for it waits.
    placement: bool,
}

/// What decides whether a result waits for the cells another result fills.
#[derive(Clone, Copy)]
struct Placing<'a> {
    waits_on: &'a BTreeMap<NodeId, Wait>,
    settled: &'a BTreeSet<NodeId>,
}

/// Wait for a producer or resolve the cycle if this edge closes a chain of waits.
fn defer(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork, node: NodeId, on: NodeId) {
    let reference = work.local.reference_wait.get();
    let placement = work.local.placement.is_some() || reference == ReferenceWait::Placement;
    // Excel 20625 (dc-mlhgn). Once an existing spill has established
    // its extent, its source values cannot change that shape.
    // Retry competing placements before checking for a circular read:
    // a source formula can itself need the competing anchor's result.
    if matches!(reference, ReferenceWait::Source(_))
        && let Some(waiters) = work.waiting.get_mut(&node)
    {
        waiters.retain(|waiter| {
            if work.waits_on.get(waiter).is_some_and(|w| w.reference == ReferenceWait::Placement) {
                work.waits_on.remove(waiter);
                work.ready.push_back(*waiter);
                false
            } else {
                true
            }
        });
    }
    // A wait for a formula of the sweep is for one before `node`, and closes no cycle.
    if work.iteration.enabled() && work.cyclic.contains(&node) && !work.iterates.contains(on) {
        // An existing cyclic seed can let a static reader finish before the
        // reverse dynamic edge exposes their larger SCC (P14 B7). Find that SCC
        // using the same graph and Tarjan as ordinary ordering, with this pending
        // edge included. Do not admit participants outside the current scope.
        let areas = |member| published_areas(state, inputs, member);
        let closure = closure_with(state, inputs, &BTreeSet::from([node]), None, &areas, None);
        if closure.members().binary_search(&on).is_ok() {
            let nodes = closure.members();
            let components = tarjan(&Vertices::of(&closure, Some((on, node))));
            let group = components[nodes.binary_search(&node).expect("the closure root")];
            let chain: Vec<_> = nodes
                .iter()
                .enumerate()
                .filter_map(|(i, node)| (components[i] == group).then_some(*node))
                .collect();
            if chain.iter().all(|node| work.progress.is_scheduled(*node)) {
                resume_cycle(state, inputs, work, chain);
                return;
            }
        }
    }
    let mut cursor = on;
    // While circles are sought, each is left waiting until nothing else can go on.
    while work.sought.is_none() {
        if cursor == node {
            let mut chain = vec![node];
            let mut link = on;
            while link != node {
                chain.push(link);
                link = match work.waits_on.get(&link) {
                    Some(next) => next.on,
                    None => break,
                };
            }
            if refuse_closed_range_chain(state, inputs, work, &chain) {
                return;
            }
            match settle_placement(state, inputs, work, &chain, placement) {
                Some(settled) if settled == node => return,
                Some(_) => break,
                None => {}
            }
            resume_cycle(state, inputs, work, chain);
            return;
        }
        match work.waits_on.get(&cursor) {
            Some(next) => cursor = next.on,
            None => break,
        }
    }
    if work.local.activation.is_some() || work.local.placement.is_some() {
        work.admit_waiting_prerequisites(state, inputs, node, on);
    }
    if work.preferred.contains(&node) && work.progress.is_scheduled(on) {
        work.preferred.insert(on);
    }
    work.waits_on.insert(node, Wait { on, reference, placement });
    work.waiting.entry(on).or_default().push(node);
    #[cfg(feature = "schedule-trace")]
    schedule_trace::record(work, || ScheduleStep::Wait {
        node: node.slot(),
        on: on.slot(),
    });
}

/// Opens a closed chain of waits, whose first member's own wait is for room where `first_places`, at a formula
/// that waits only for room, and gives that formula. Room is nothing a formula reads, so such a chain is no
/// circular reference (Excel 20729, engine cases ms-rankties-*: a list blocked by one that reads it shows
/// #SPILL! to it, and fills its cells once they are given up). The formula takes the cells other results fill as
/// they stand; the next wave calculates it again when one of them changes.
fn settle_placement(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    chain: &[NodeId],
    first_places: bool,
) -> Option<NodeId> {
    if work.iteration.enabled() {
        return None;
    }
    let mut placing: Vec<_> = chain
        .iter()
        .enumerate()
        .filter(|(i, member)| match i {
            0 => first_places,
            _ => work.waits_on.get(member).is_some_and(|wait| wait.placement),
        })
        .map(|(_, member)| *member)
        .collect();
    sort_members(state, inputs, &mut placing);
    let settled = *placing.first()?;
    if let Some(wait) = work.waits_on.remove(&settled)
        && let Some(waiters) = work.waiting.get_mut(&wait.on)
    {
        waiters.retain(|waiter| *waiter != settled);
    }
    work.settled.insert(settled);
    work.ready.push_back(settled);
    #[cfg(feature = "schedule-trace")]
    schedule_trace::record(work, || ScheduleStep::Settle {
        node: chain[0].slot(),
        on: chain.get(1).unwrap_or(&chain[0]).slot(),
        settled: settled.slot(),
    });
    Some(settled)
}

/// Existing scalar Range admission, shared by static and closed-wait discovery.
fn pure_range_scalar(state: &EngineState, inputs: &ModelRoot, node: NodeId) -> bool {
    measured_range_scalar(state, inputs, node)
        && !matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if instance.plan().has_user_calls())
}

/// Whether `scope` meets circles and holds none of them whole. `cyclic` are the formulas on circles. Beside a whole
/// circle Excel leaves the formula of a divided one too (engine case row-major-circle-fresh, state 11).
fn divides_cycles(state: &EngineState, inputs: &ModelRoot, scope: &CalcScope, cyclic: &BTreeSet<NodeId>) -> bool {
    let inside = |node: &NodeId| scope.contains(live_anchor(state, *node));
    if cyclic.iter().all(inside) || !cyclic.iter().any(inside) {
        return false;
    }
    let (mut readers, mut read) = (BTreeMap::<NodeId, Vec<NodeId>>::new(), BTreeMap::<NodeId, Vec<NodeId>>::new());
    for &node in cyclic {
        let mut found = Vec::new();
        readers_into(state, inputs, node, &published_areas(state, inputs, node), &mut found);
        for reader in found.into_iter().filter(|reader| cyclic.contains(reader)) {
            readers.entry(node).or_default().push(reader);
            read.entry(reader).or_default().push(node);
        }
    }
    let reached = |from: NodeId, edges: &BTreeMap<NodeId, Vec<NodeId>>| {
        let (mut seen, mut next) = (BTreeSet::from([from]), vec![from]);
        while let Some(node) = next.pop() {
            next.extend(edges.get(&node).into_iter().flatten().copied().filter(|node| seen.insert(*node)));
        }
        seen
    };
    let mut done = BTreeSet::new();
    cyclic.iter().filter(|node| inside(node)).all(|&node| {
        if done.contains(&node) {
            return true;
        }
        let circle: BTreeSet<_> = reached(node, &readers).intersection(&reached(node, &read)).copied().collect();
        let divided = !circle.iter().all(inside);
        done.extend(circle);
        divided
    })
}

fn measured_range_scalar(state: &EngineState, inputs: &ModelRoot, node: NodeId) -> bool {
    let at = live_anchor(state, node);
    !matches!(state.bindings.get(&node), Some(Binding::DataTable(_)))
        && !matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _))
            if instance.plan().has_user_calls() && !instance.plan().only_cached_user_calls(&state.callables))
        && !inputs
            .definitions()
            .array(at)
            .is_some_and(|array| array.area().cell_count() > 1)
        && !state
            .spills
            .get(at)
            .is_some_and(|spill| spill.area().cell_count() > 1)
        && !state
            .cached_arrays
            .get(at)
            .is_some_and(|spill| spill.area().cell_count() > 1)
}

/// An actual closed wait chain proves these producers cyclic. For the measured
/// pure first-wave Manual Range profile, retain them and let independent work
/// continue. Graph-based guesses and later repair waves keep their typed refusal.
fn refuse_closed_range_chain(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    chain: &[NodeId],
) -> bool {
    if !work.iterative_range()
        || work.admission.range_post_state != RangePostState::StillRequired
        || work.waves != 0
        || work.passes != 0
        || work.has_fences
        || !work.early_published.is_empty()
        || !work.async_waits.is_empty()
        || !work.semantic_waits.is_empty()
        || chain.is_empty()
        || chain.iter().copied().collect::<BTreeSet<_>>().len() != chain.len()
        || chain.iter().any(|node| {
            state.node(*node).is_none()
                || !work.admission.scope.contains(live_anchor(state, *node))
                || !work.progress.is_scheduled(*node)
                || work.progress.is_evaluated(*node)
                || work.range_refused.contains(node)
        })
    {
        return false;
    }
    let safe_local = |local: &EvalLocal| {
        !local.external_cache
            && !local.effects.has_observable_effects()
            && local.placement.is_none()
            && local.invocation.is_none()
            && local.observation.is_none()
            && local.observation_reads.is_empty()
            && local.semantic_prerequisite.is_none()
    };
    if !safe_local(&work.local) || work.suspended.values().any(|local| !safe_local(local)) {
        return false;
    }
    let participants = work
        .order
        .iter()
        .chain(work.range_refused.iter())
        .chain(work.suspended.keys())
        .copied()
        .chain(work.progress.staged_results().map(|(node, _)| node));
    if participants.into_iter().any(|node| !pure_range_scalar(state, inputs, node)
        || !matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if instance.plan().external_references().is_empty())) {
        return false;
    }
    if work.progress.staged_results().any(|(node, result)| {
        let at = live_anchor(state, node);
        work.spills.get(at).is_some_and(|spill| spill.area().cell_count() > 1)
            || work.blocked_spills.get(&at).is_some_and(|area| area.cell_count() > 1)
            || !matches!(result, FormulaResult::Calculated { value, calculation }
                if value.as_array().is_none() && !calculation.held_by_circular_rule() && !calculation.reads_external_links()
                    && calculation.stamp().is_some_and(|stamp|
                        matches!(stamp.origin, StampOrigin::Evaluated { .. })
                        && !stamp.reads.uses_imported_cache && !stamp.reads.uses_boundary_cache
                        && !stamp.reads.external_cache && !stamp.reads.legacy_boundary))
    }) {
        return false;
    }
    work.add_cyclic(state, chain.iter().copied());
    for node in chain {
        exclude_range_target(
            state,
            work,
            *node,
            "a dynamically proven cyclic value in a Manual range calculation",
        );
    }
    true
}

/// Resume a discovered component in the same cell order as a statically found
/// component. Keep that order on subsequent sweeps, without evaluating a member
/// twice in the discovery sweep if its existing seed already let it finish.
fn resume_cycle(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    mut chain: Vec<NodeId>,
) {
    if work.iterative_range() {
        work.failure = Some(dynamic_range_failure());
        return;
    }
    for member in &chain {
        if let Some(Wait { on: awaited, .. }) = work.waits_on.remove(member)
            && let Some(waiters) = work.waiting.get_mut(&awaited)
        {
            waiters.retain(|waiter| waiter != member);
        }
    }
    sort_members(state, inputs, &mut chain);
    if work.iteration.enabled() {
        work.add_cyclic(state, chain.iter().copied());
        let members: BTreeSet<_> = chain.iter().copied().collect();
        let placed: BTreeSet<_> = work
            .order
            .iter()
            .copied()
            .filter(|node| members.contains(node))
            .collect();
        let mut ordered = chain.iter().filter(|node| placed.contains(node));
        for node in &mut work.order {
            if members.contains(node) {
                *node = *ordered.next().expect("one place for each component member");
            }
        }
        let progress = &work.progress;
        let queued: BTreeSet<_> = work.ready.iter().copied().collect();
        work.ready.extend(
            chain
                .into_iter()
                .filter(|node| !progress.is_evaluated(*node) && !queued.contains(node)),
        );
    } else {
        #[cfg(feature = "schedule-trace")]
        schedule_trace::record(work, || ScheduleStep::Cycle(schedule_trace::slots(&chain)));
        // With iteration off no formula of the cycle is calculated (dc-10y).
        for member in chain {
            keep(state, inputs, work, member);
        }
    }
}

/// Stages an evaluated node's result, spill and dynamic prerequisites, releases the nodes that
/// waited for it, and, when its filled area changed, marks for the next wave the readers of the
/// cells it gained or lost that are already evaluated or not calculated by this recalculation.
fn stage(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    node: NodeId,
    mut done: Done,
) {
    if work.range_refused.contains(&node) {
        work.failure = Some(RecalcFailure::ScopeViolation {
            at: live_anchor(state, node),
        });
        return;
    }
    if !work.range_refused.is_empty() && matches!(&done.result, FormulaResult::NotModeled { .. }) {
        // A refusal can stop a reader before it reveals its own cycle. Installing
        // that refusal would discard the warm seed needed by a later command.
        work.failure = Some(RecalcFailure::NotModeledScope {
            construct: "a typed refusal before dependency discovery completes in an iterative mixed range",
            owner: "dc-y2o",
        });
        return;
    }
    if !work.range_refused.is_empty()
        && (done
            .spill
            .as_ref()
            .is_some_and(|spill| spill.area().cell_count() > 1)
            || done.blocked.is_some_and(|area| area.cell_count() > 1))
    {
        work.failure = Some(mixed_range_spill_failure());
        return;
    }
    keep_before_stage(state, work, node);
    work.same_values |= done.result.stamp().is_some_and(|stamp| stamp.value_since != work.pass);
    let at = live_anchor(state, node);
    let before = match work.filled.get(node) {
        Some(filled) => *filled,
        None => match state.spills.get(at) {
            Some(spill) => Some(spill.area()),
            // The file's area of an array formula whose result is not calculated (the array is
            // looked up first: most formulas are not array formulas, and need no result read).
            None => inputs
                .definitions()
                .array(at)
                .map(|array| array.area())
                .filter(|area| area.cell_count() > 1)
                .filter(|_| {
                    !matches!(
                        state.result(at),
                        Some(FormulaResult::Calculated { .. } | FormulaResult::NotModeled { .. })
                    )
                }),
        },
    };
    let user_volatile = done
        .result
        .stamp()
        .and_then(|stamp| stamp.reads.udf_volatility)
        .map(|request| formula_volatile(state, node, request));
    let volatile = user_volatile.unwrap_or_else(|| state.volatile.contains(&node));
    if volatile
        && matches!(
            state.bindings.get(&node),
            Some(Binding::Placed(_, ArrayRole::Spill))
        )
        && matches!(done.result, FormulaResult::Calculated { .. })
        && done.blocked.is_none()
    {
        let sizing = work.sizing.entry(node).or_insert_with(|| Sizing {
            previous: before.or_else(|| {
                let error = state
                    .permitted_cache(at)
                    .and_then(FormulaResult::calculated)
                    .is_some_and(|(value, _)| value.as_error().is_some());
                (!error).then_some(GridArea::cell(at))
            }),
            ..Sizing::default()
        });
        sizing.evaluations += 1;
        let after = done.spill.as_ref().map(Spill::area).or_else(|| {
            done.result
                .calculated()
                .filter(|(value, _)| value.as_error().is_none())
                .map(|_| GridArea::cell(at))
        });
        // A held footprint or two consecutive equal sizes ends sizing. A transient
        // error after resizing began does not establish a size (P04's third-call error).
        let changed =
            after.is_some() && sizing.previous != after || sizing.changing && after.is_none();
        sizing.changing |= after.is_some() && sizing.previous != after;
        sizing.previous = after;
        if sizing.exhausted || changed {
            if !sizing.exhausted && sizing.evaluations < MAX_SIZING_EVALUATIONS {
                work.rewave.insert(node);
            } else {
                sizing.exhausted = true;
                if let FormulaResult::Calculated { value, .. } = &mut done.result {
                    *value = CalcValue::error(calc_value::WorksheetErrorCode::Spill);
                }
                done.spill = None;
                if let Some(mut stamp) = done.result.stamp().cloned() {
                    stamp.completion = TargetCompletion::WorksheetError;
                    stamp.value_since = work.pass;
                    stamp
                        .reads
                        .absences
                        .retain(|proof| proof.kind != AbsenceKind::SpillReservation);
                    done.result.set_stamp(stamp);
                }
            }
        }
    }
    let after = done.spill.as_ref().map(Spill::area);
    // Its cells change what an area holds, and a refused spill makes the blanks it may reach unknown.
    if before != after
        || matches!(done.result, FormulaResult::NotModeled { .. })
            && matches!(state.bindings.get(&node), Some(Binding::Placed(_, ArrayRole::Spill)))
    {
        work.progress.forget_lines();
    }
    work.blocked_spills.remove(&at);
    if let Some(extent) = done.blocked {
        work.blocked_spills.insert(at, extent);
    }
    work.spills.remove(at);
    if let Some(spill) = done.spill {
        work.kept_spread |= work.kept.contains(&node) && state.spills.get(at).map(Spill::area) != Some(spill.area());
        work.spills.insert(spill);
    }
    // Nearly every formula fills no other cell and reads what its text names, now as before: nothing to keep.
    if before.is_some() || after.is_some() || work.filled.get(node).is_some() {
        work.filled.insert(node, after);
    }
    work.progress.set_footprint(node, after);
    if work.iteration.enabled() {
        work.pass_start
            .entry(node)
            .or_insert_with(|| PassStart { value: Some(starting_value(state, node)), fill: starting_fill(state, node) });
        if let Some(held) = work.iterates.held.get_mut(&node) {
            held.now = done.result.calculated().map(|(value, _)| value.clone());
        }
    }
    work.progress.stage(node, done.result);
    #[cfg(test)]
    work.progress
        .spans
        .check(state, &work.progress, Some(&work.requirements));
    if !inputs.definitions().data_tables().is_empty() {
        work.table_sets.read(node, &done.dynamic);
    }
    if !done.dynamic.is_empty()
        || state.node(node).is_none_or(|record| !record.dynamic_prerequisites().is_empty())
        || work.dynamic.get(node).is_some()
    {
        work.dynamic.insert(node, done.dynamic);
    }
    if before != after {
        let mut readers = BTreeSet::new();
        for area in before.iter().chain(after.iter()) {
            state.index.dependents_of_area(inputs, *area, &mut readers);
        }
        // A formula blocked by this anchor's footprint (its extent is not filed in the index
        // until it publishes) is evaluated again when the footprint changes: dc-wlu0u.
        for (blocked_at, extent) in &work.blocked_spills {
            if before
                .iter()
                .chain(after.iter())
                .any(|area| area.intersection(*extent).is_some())
                && let Some(blocked) = state.node_at(*blocked_at)
            {
                readers.insert(blocked);
            }
        }
        readers.remove(&node);
        let outside: BTreeSet<_> = readers
            .iter()
            .copied()
            .filter(|reader| !work.admission.scope.contains(live_anchor(state, *reader)))
            .collect();
        if !outside.is_empty() {
            let affected = dirty_closure(state, inputs, outside, &|node| {
                published_areas(state, inputs, node)
            });
            work.invalidated_outside.extend(
                affected
                    .members()
                    .iter()
                    .copied()
                    .filter(|reader| !work.admission.scope.contains(live_anchor(state, *reader))),
            );
        }
        for reader in readers {
            if !work.admission.scope.contains(live_anchor(state, reader)) {
                continue;
            }
            if work.progress.is_evaluated(reader) && came_before_spill(state, inputs, work, reader) {
                // It claims nothing about what it read.
                if let Some(FormulaResult::Calculated { value, calculation }) = work.progress.staged(reader)
                    && calculation.stamp().is_some()
                {
                    let result = FormulaResult::Calculated { value: value.clone(), calculation: work.calculation.clone() };
                    let dynamic = state.node(reader).map(|node| node.dynamic_prerequisites().to_vec()).unwrap_or_default();
                    stage(state, inputs, work, reader, Done { result, spill: None, blocked: None, dynamic });
                }
                continue;
            }
            if work.progress.is_evaluated(reader) || !work.progress.is_scheduled(reader) {
                work.rewave.insert(reader);
            }
        }
    }
    if let Some(waiters) = work.waiting.remove(&node) {
        for waiter in waiters {
            work.waits_on.remove(&waiter);
            work.ready.push_back(waiter);
        }
    }
    #[cfg(feature = "schedule-trace")]
    schedule_trace::record(work, || ScheduleStep::Stage(node.slot()));
}

/// The caller's observer during one formula's evaluation, shared by the engine's reader, which
/// shows it each run, and the instrument CalcFml's evaluator reports to. Neither borrows it across
/// the other: a read borrows it while the read runs, and the evaluator reports a call only after
/// the call returns and its outcome only after the evaluation ends, never inside a read.
pub(crate) type SharedObserver<'l, 'o> = &'l RefCell<&'o mut dyn ReadObserver>;

/// The engine's reader, with the caller's observer shown each run before the evaluation receives
/// it, for one formula's evaluation. It keeps every area the evaluation read.
pub(crate) struct Observed<'l, 'o> {
    pub(crate) observer: SharedObserver<'l, 'o>,
    /// Whether the observer observes nothing ([`ReadObserver::is_silent`]): each run then goes
    /// to the evaluation as the engine's reader gives it, without the observer being shown it
    /// (dc-dxm), which is what showing it would come to.
    pub(crate) silent: bool,
    pub(crate) formula: CellKey,
    pub(crate) cells: &'l mut dyn ReferenceReader,
    pub(crate) footprint: &'l RefCell<Footprint>,
    pub(crate) facts: &'l RefCell<Vec<calc_fml::FactRead>>,
    pub(crate) value_reads: &'l RefCell<Vec<(calc_fml::ReadRequest, GridArea)>>,
    pub(crate) blanks: &'l RefCell<Vec<(GridArea, BlankRun)>>,
    /// Set when a cell is read past the end of a reference.
    pub(crate) read_past: &'l Cell<bool>,
    /// The area of the read the observer stopped.
    pub(crate) stopped: Option<GridArea>,
}

impl Observed<'_, '_> {
    /// Records the first `count` cells of `area`, row by row, as read. A function that stops at the
    /// first error of a range has read nothing after it: of two formulas in one row that each
    /// sum the row, behind an error, neither depends on the other (Excel calculates both,
    /// dc-xmf4d), and a dependency on the whole row would put each out of date by the other.
    fn read_values(&self, request: calc_fml::ReadRequest, area: GridArea, count: u64) {
        let mut reads = self.value_reads.borrow_mut();
        if count >= area.cell_count() {
            reads.push((request, area));
            return;
        }
        let width = u64::from(area.column_count());
        let (rows, rest) = (count / width, count % width);
        let mut push = |top: u64, bottom: u64, right: u64| {
            let first = area.first();
            let cell = |row: u64, column: u64| {
                CellKey::new(
                    first.sheet(),
                    first.row() + u32::try_from(row).expect("a row of the area"),
                    first.column() + u32::try_from(column).expect("a column of the area"),
                )
                .expect("a cell of the area")
            };
            let part = GridArea::new(cell(top, 0), cell(bottom, right))
                .expect("a part of the area");
            reads.push((request, part));
        };
        if rows > 0 {
            push(0, rows - 1, width - 1);
        }
        if rest > 0 {
            push(rows, rows, rest - 1);
        }
    }

    /// Records the cells of `area` from `from` to before `to`, row by row, as read.
    fn read_span(&self, request: calc_fml::ReadRequest, area: GridArea, from: u64, to: u64) {
        if from >= to {
            return;
        }
        let width = u64::from(area.column_count());
        let first = area.first();
        let cell = |at: u64| {
            CellKey::new(
                first.sheet(),
                first.row() + u32::try_from(at / width).expect("a row of the area"),
                first.column() + u32::try_from(at % width).expect("a column of the area"),
            )
            .expect("a cell of the area")
        };
        let mut reads = self.value_reads.borrow_mut();
        let mut part = |from: u64, to: u64| {
            let part = GridArea::new(cell(from), cell(to - 1)).expect("a part of the area");
            reads.push((request, part));
        };
        // A part is a rectangle: one row, or whole rows.
        let (top, bottom) = (from / width, (to - 1) / width);
        if top == bottom {
            part(from, to);
            return;
        }
        let mut start = from;
        if from % width != 0 {
            start = (top + 1) * width;
            part(from, start);
        }
        let whole = if to % width == 0 { to } else { bottom * width };
        if whole > start {
            part(start, whole);
        }
        if to % width != 0 {
            part((bottom * width).max(start), to);
        }
    }
}

impl Observed<'_, '_> {
    /// Whether what one formula read of `area` may stand for another's read. An observer that observes is
    /// shown the runs of an ordinary read. A formula in the area reads it itself: it waits for its own value
    /// there.
    fn shares(&self, area: GridArea) -> bool {
        self.silent && self.stopped.is_none() && !area.contains(self.formula)
    }

    /// Records the read of the whole of `area` that a kept one, which met `blanks`, stands for.
    fn read_shared(&self, request: calc_fml::ReadRequest, area: GridArea, blanks: &[(u64, u64)]) {
        self.footprint.borrow_mut().push(area);
        self.blanks.borrow_mut().extend(blanks.iter().map(|&(offset, len)| (area, BlankRun { offset, len })));
        self.read_values(request, area, area.cell_count());
    }

    /// The blank runs of `area` that the read just made put last, in order.
    fn blanks_just_read(&self, area: GridArea) -> Vec<(u64, u64)> {
        let mut blanks: Vec<(u64, u64)> = Vec::new();
        for (of, run) in self.blanks.borrow().iter().rev() {
            if *of != area || blanks.last().is_some_and(|later| run.offset >= later.0) {
                break;
            }
            blanks.push((run.offset, run.len));
        }
        blanks.reverse();
        blanks
    }

    /// [`ReferenceReader::read_area`], or with `lazily` [`ReferenceReader::read_area_lazily`].
    fn read_area_by(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        lazily: bool,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        let total = area.cell_count();
        if self.stopped.is_some() {
            let _ = sink(CellRun::Missing(total));
            return;
        }
        self.footprint.borrow_mut().push(area);
        let before_blanks = self.blanks.borrow().len();
        let mut missing = false;
        if self.silent {
            let blanks = &self.blanks;
            let mut offset = 0;
            let mut spans = Vec::new();
            self.cells.read_area_by(request, area, lazily, &mut |run| {
                missing |= matches!(run, CellRun::Missing(_));
                if !matches!(run, CellRun::Missing(_)) {
                    spans.push((offset, offset + run.len()));
                }
                if matches!(run, CellRun::Blank(_)) {
                    blanks.borrow_mut().push((
                        area,
                        BlankRun {
                            offset,
                            len: run.len(),
                        },
                    ));
                }
                offset += run.len();
                sink(run)
            });
            if missing {
                // An evaluation that goes on without the cells the reader cannot supply has read
                // the others (dc-n15y2); one that needs them fails and runs again.
                for (from, to) in spans {
                    self.read_span(request, area, from, to);
                }
            } else {
                self.read_values(request, area, offset);
            }
            return;
        }
        let mut observer = self.observer.borrow_mut();
        let formula = self.formula;
        let mut offset = 0u64;
        let mut stopped = false;
        let mut spans = Vec::new();
        self.cells.read_area_by(request, area, lazily, &mut |run| {
            missing |= matches!(run, CellRun::Missing(_));
            if matches!(run, CellRun::Blank(_)) {
                self.blanks.borrow_mut().push((
                    area,
                    BlankRun {
                        offset,
                        len: run.len(),
                    },
                ));
            }
            let len = run.len();
            let read = !matches!(run, CellRun::Missing(_));
            if observer.observe(formula, area, offset, run).is_break() {
                stopped = true;
                return ControlFlow::Break(());
            }
            if read {
                spans.push((offset, offset + len));
            }
            offset += len;
            sink(run)
        });
        drop(observer);
        if stopped {
            self.blanks.borrow_mut().truncate(before_blanks);
        } else if missing {
            for (from, to) in spans {
                self.read_span(request, area, from, to);
            }
        } else {
            self.read_values(request, area, offset);
        }
        if stopped {
            // The withheld run and the rest of the area reach the evaluation as cells the reader
            // cannot supply, so it reads no value the engine's reader did not report; the
            // recalculation fails whatever the evaluation returns.
            self.stopped = Some(area);
            let _ = sink(CellRun::Missing(total - offset));
        }
    }
}

trait AreaBy {
    fn read_area_by(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        lazily: bool,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    );
}

impl<T: ReferenceReader + ?Sized> AreaBy for T {
    fn read_area_by(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        lazily: bool,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        if lazily {
            self.read_area_lazily(request, area, sink);
        } else {
            self.read_area(request, area, sink);
        }
    }
}

impl ReferenceReader for Observed<'_, '_> {
    /// An observer that observes is shown the runs of an ordinary search.
    fn search_line(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        key: &calc_fml::ExactKey<'_>,
    ) -> Option<calc_fml::reference::LineSearch> {
        if !self.silent || self.stopped.is_some() {
            return None;
        }
        let found = self.cells.search_line(request, area, key)?;
        self.footprint.borrow_mut().push(area);
        let blanks = found.blanks.iter().map(|&(offset, len)| (area, BlankRun { offset, len }));
        self.blanks.borrow_mut().extend(blanks);
        self.read_values(request, area, found.read);
        Some(found)
    }

    fn shared_sum(&mut self, request: calc_fml::ReadRequest, area: GridArea) -> Option<calc_fml::reference::AreaSum> {
        if !self.shares(area) {
            return None;
        }
        let kept = self.cells.shared_sum(request, area)?;
        self.read_shared(request, area, &kept.blanks);
        Some(kept)
    }

    fn keep_sum(&mut self, area: GridArea, sum: calc_fml::reference::AreaSum) {
        if self.shares(area) {
            let blanks = self.blanks_just_read(area);
            self.cells.keep_sum(area, calc_fml::reference::AreaSum { blanks, ..sum });
        }
    }

    fn shared_cells(&mut self, request: calc_fml::ReadRequest, area: GridArea, stops_at_error: bool) -> Option<calc_fml::reference::AreaCells> {
        if !self.shares(area) {
            return None;
        }
        let kept = self.cells.shared_cells(request, area, stops_at_error)?;
        self.read_shared(request, area, &kept.blanks);
        Some(kept)
    }

    fn wants_cells(&mut self, area: GridArea) -> bool {
        self.shares(area) && self.cells.wants_cells(area)
    }

    fn keep_cells(&mut self, area: GridArea, cells: calc_fml::reference::AreaCells) {
        if self.shares(area) {
            let blanks = self.blanks_just_read(area);
            self.cells.keep_cells(area, calc_fml::reference::AreaCells { blanks, ..cells });
        }
    }

    fn can_reuse_reads(&self) -> bool {
        self.cells.can_reuse_reads() && (self.silent || self.observer.borrow().can_reuse_reads())
    }

    fn pending_producer(&self, at: CellKey) -> bool {
        self.cells.pending_producer(at)
    }

    fn provisional_argument_pending(&self, reference: &calc_fml::value::ReferenceLike) -> bool {
        self.cells.provisional_argument_pending(reference)
    }

    fn provisional_observation_pending(&self, reference: &calc_fml::value::ReferenceLike) -> bool {
        self.cells.provisional_observation_pending(reference)
    }

    fn read_denial(&self) -> Option<calc_fml::ReadDenial> {
        self.cells.read_denial()
    }

    fn holds_a_cell(&mut self, area: GridArea) -> Option<bool> {
        self.cells.holds_a_cell(area)
    }

    fn read_fact(&mut self, fact: calc_fml::FactRead) {
        match fact.subject {
            calc_fml::FactSubject::Cell(at) => self.footprint.borrow_mut().push(GridArea::cell(at)),
            calc_fml::FactSubject::Area(area) => self.footprint.borrow_mut().push(area),
            _ => {}
        }
        // A fact is read once as evidence: an instruction that runs again after a wait asks the
        // same fact again, and the certificate holds one stamp for it (dc-hsa5.19).
        {
            let mut facts = self.facts.borrow_mut();
            if !facts.contains(&fact) {
                facts.push(fact);
            }
        }
        self.cells.read_fact(fact);
    }

    fn read_cell(
        &mut self,
        request: calc_fml::ReadRequest,
        at: CellKey,
    ) -> Result<calc_fml::reference::CellRead, calc_fml::reference::ReadContractError> {
        if self.silent && self.stopped.is_none() {
            self.footprint.borrow_mut().push(GridArea::cell(at));
            let read = self.cells.read_cell(request, at);
            if !matches!(read, Ok(calc_fml::reference::CellRead::Missing)) {
                self.value_reads
                    .borrow_mut()
                    .push((request, GridArea::cell(at)));
            }
            if matches!(read, Ok(calc_fml::reference::CellRead::Blank)) {
                self.blanks
                    .borrow_mut()
                    .push((GridArea::cell(at), BlankRun { offset: 0, len: 1 }));
            }
            return read;
        }
        calc_fml::reference::read_cell_by_area(self, request, at)
    }

    /// Kept among no reads: the formula is not calculated again because this cell changed.
    fn read_unfiled(
        &mut self,
        request: calc_fml::ReadRequest,
        at: CellKey,
    ) -> Result<calc_fml::reference::CellRead, calc_fml::reference::ReadContractError> {
        self.read_past.set(true);
        self.cells.read_unfiled(request, at)
    }

    fn read_area(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        self.read_area_by(request, area, false, sink);
    }

    fn read_area_lazily(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        self.read_area_by(request, area, true, sink);
    }

    fn is_dynamic_array(&self, anchor: CellKey) -> Option<bool> {
        self.cells.is_dynamic_array(anchor)
    }

    fn spill_extent(&mut self, anchor: CellKey) -> calc_fml::reference::SpillExtent {
        let region = GridArea::cell(anchor);
        self.footprint.borrow_mut().push(region);
        let extent = self.cells.spill_extent(anchor);
        if !matches!(extent, calc_fml::reference::SpillExtent::NotModelled) {
            self.value_reads.borrow_mut().push((
                calc_fml::ReadRequest {
                    purpose: calc_fml::ReadPurpose::ReferenceShape,
                    facets: calc_fml::ObservableFacets::Shape,
                    ..calc_fml::ReadRequest::DEPENDENCY
                },
                region,
            ));
        }
        extent
    }

    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<calc_fml::SubtotalExclusions> {
        self.cells.subtotal_exclusions(area)
    }
}

/// The instrument on the evaluation route: CalcFml's evaluator reports each call it runs, each
/// reference it resolves from text and the outcome it returns to this, and it passes them on to
/// the caller's observer, each call and resolution with the formula and each outcome's report,
/// which only the evaluator makes, unchanged with the recalculation's calculation. The outcome
/// of an evaluation the engine discards, because it read a cell this recalculation has yet to
/// calculate, is not passed on. It holds nothing the engine stages or publishes.
struct Instrument<'l, 'o> {
    observer: SharedObserver<'l, 'o>,
    /// Whether the observer observes nothing: it is then not shown calls or outcomes.
    silent: bool,
    formula: CellKey,
    calculation: &'l Calculation,
    footprint: &'l RefCell<Footprint>,
    uncomputed: &'l Cell<Option<(CellKey, NodeId)>>,
    kept_read: &'l Cell<bool>,
}

impl EvaluationObserver for Instrument<'_, '_> {
    fn called(&mut self, call: ExecutedCall) {
        if !self.silent {
            self.observer.borrow_mut().called(self.formula, call);
        }
    }

    fn evaluated(&mut self, node: calc_fml::EvaluatedNode<'_>) {
        if !self.silent {
            self.observer.borrow_mut().node(self.formula, node);
        }
    }

    fn wants_nodes(&self) -> bool {
        !self.silent && self.observer.borrow().wants_nodes()
    }

    fn resolved(&mut self, reference: ResolvedReference) {
        self.footprint.borrow_mut().push(reference.area());
        if !self.silent {
            self.observer.borrow_mut().resolved(self.formula, reference);
        }
    }

    fn returned(&mut self, report: EvaluationReport<'_>) {
        if self.silent || self.uncomputed.get().is_some() || self.kept_read.get() {
            return;
        }
        self.observer
            .borrow_mut()
            .evaluated(ObservedEvaluation::new(self.calculation, report));
    }
}

/// What one evaluation of a node gives.
enum Attempt {
    /// An executed pure reader requested a refused selected cyclic value.
    /// Retain its historical result without promoting it to a cyclic producer.
    RangeRefused,
    /// The same semantic activation retains its stack, instruction pointer and kernel buffer.
    Suspended,
    /// A level worker did not evaluate the node: its formula calls user code, whose callable
    /// table only the owner holds. `evaluate_levels` evaluates it again on the owner, in order.
    NeedsOwner,
    AwaitExternal,
    Reevaluate {
        on: NodeId,
        cell: CellKey,
        reason: ReevaluationReason,
    },
    /// The result to stage.
    Done(Done),
    /// A circular read yielded a provisional display. Retain it without certifying it.
    EvaluatedHold(Done),
    /// The evaluation read `cell`, which `on` calculates and this recalculation has yet to
    /// evaluate: it is discarded, and the node waits for `on`.
    Waits {
        on: NodeId,
        cell: CellKey,
    },
    /// With iteration off, the evaluation read a formula a circular reference left uncalculated:
    /// it is discarded, and the node is left uncalculated too (dc-10y).
    Kept,
}

/// A node's staged result, with its spill when its result fills cells beside its anchor and the
/// dynamic prerequisites its evaluation found.
struct Done {
    result: FormulaResult,
    spill: Option<Spill>,
    blocked: Option<GridArea>,
    dynamic: Vec<Prerequisite>,
}

impl Done {
    /// Whether the evaluation stopped at its thread's call depth.
    fn is_too_deep(&self) -> bool {
        matches!(&self.result, FormulaResult::NotModeled { refusal: NotModeled::Evaluation(fault), .. } if fault.is_call_depth())
    }
}

/// Whether what the staged result of `node` read is no longer what stands. A result without a
/// stamp (a refusal, or a value held by the circular rule) claims nothing.
fn certificate_broken(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &RecalcWork,
    node: NodeId,
) -> bool {
    work.progress
        .staged(node)
        .and_then(FormulaResult::stamp)
        .is_some_and(|stamp| {
            !certificate_valid_at(
                state,
                inputs,
                &work.progress,
                stamp,
                work.facts_version,
                Some(&work.requirements),
                work.volatile_input_version,
                &|read| {
                    work.rtd_connector.as_deref().is_some_and(|connector| {
                        connector.provisional_pending(&read.topic, read.lease, read.sequence)
                    })
                },
                &|_| false,
            )
        })
}

/// The staged results whose proofs have to be looked at again: those of the others stand.
fn results_to_prove(state: &EngineState, inputs: &ModelRoot, work: &RecalcWork) -> Vec<NodeId> {
    if inputs.revision() != state.revision() {
        return work.progress.staged_results().map(|(node, _)| node).collect();
    }
    let nodes = work
        .progress
        .unproved(crate::span_memo::SpanView::of(state, Some(&work.requirements)));
    #[cfg(debug_assertions)]
    {
        let again: HashSet<NodeId> = nodes.iter().copied().collect();
        for (node, _) in work.progress.staged_results().filter(|(node, _)| !again.contains(node)) {
            debug_assert!(
                !certificate_broken(state, inputs, work, node),
                "the proof of {:?}, held to stand, does not",
                live_anchor(state, node)
            );
        }
    }
    nodes
}

/// Whether `node` keeps what it gave before a spill grew over cells that it reads, all in one Range.Calculate. Excel
/// calculates the cells of a range by rows. A formula above the spill that reads a range of its new cells finds them
/// blank, and is not calculated again when they are filled, unless it or a formula before it reads the spill as it
/// was. One that names a single new cell, or reads cells outside the range calculated, is (Excel 16.0.20729, engine
/// cases ms-spillturn-readers, -roworder, -neighbour, -point, -scope and -frozen).
fn came_before_spill(state: &EngineState, inputs: &ModelRoot, work: &RecalcWork, node: NodeId) -> bool {
    /// More formulas than this before it are not looked through.
    const FEW: usize = 256;
    let CalcScope::Range(areas) = &work.admission.scope else { return false };
    if work.filled.get(node).is_some() {
        return false;
    }
    let [scope] = areas.as_slice() else { return false };
    let Some(record) = state.node(node) else { return false };
    let place = |at: CellKey| (at.row(), at.column());
    let at = record.anchor();
    let meets = |node: NodeId, area: GridArea| {
        state.node(node).is_some_and(|node| {
            node.prerequisites().into_iter().flatten().chain(node.dynamic_prerequisites()).any(|read| read.meets_area(area))
        })
    };
    let mut grown = work.spills.iter().filter(|spill| {
        let (anchor, area) = (spill.anchor(), spill.area());
        place(anchor) > place(at)
            && state.spills.get(anchor).is_none_or(|before| before.area() != area)
            && record.prerequisites().into_iter().flatten().any(|read| {
                matches!(read, Prerequisite::Area(read) if read.intersection(area).and_then(|new| new.intersection(*scope)).is_some())
            })
    });
    grown.next().is_some_and(|spill| {
        let stood = state.spills.get(spill.anchor()).map_or(GridArea::cell(spill.anchor()), |before| before.area());
        let mut before = state.nodes_anchored_in(*scope);
        before.retain(|other| place(live_anchor(state, *other)) <= place(at));
        before.len() <= FEW && !before.iter().any(|other| meets(*other, stood))
    })
}

/// Only pure candidates, and calls that allow it
/// ([`calc_fml::UserFunction::allows_concurrent_async`]), may be semantically evaluated again after a
/// producer/footprint changes. An effectful cone needs a continuation; it never re-enters through this path.
fn queue_certificate_repairs(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
) -> bool {
    if work.failure.is_some() {
        return false;
    }
    let invalid: Vec<_> = results_to_prove(state, inputs, work)
        .into_iter()
        .filter(|node| certificate_broken(state, inputs, work, *node))
        .collect();
    if invalid.is_empty() {
        return false;
    }
    let pure = invalid.iter().all(|node| {
        matches!(state.bindings.get(node),
        Some(Binding::Placed(instance, _)) if !instance.plan().has_user_calls()
            || instance.plan().allows_concurrent_async(&state.callables))
    });
    if !pure || work.waves >= wave_limit(state) {
        refuse_unsettled(state, inputs, work, invalid);
        return !work.rewave.is_empty();
    }
    work.repairing_certificates = true;
    work.rewave.extend(invalid);
    true
}

/// Refuses the formulas whose certificates did not settle, and with them every formula that read
/// one, however far (dc-v3ikr.2): a refusal takes away the value its readers were certified with.
/// A bounded unsupported topology is local to its targets. It cannot publish a provisional value,
/// and cannot erase independently certified results in the command.
///
/// It stops when a refusal gives up a spill: the readers of its cells are then calculated again
/// first. The formulas are met in the order they were calculated, a reader after what it reads, so
/// that one pass takes a chain of any length; another pass follows only for what the order missed.
fn refuse_unsettled(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    unsettled: Vec<NodeId>,
) {
    let refusal = NotModeled::Evaluation(EvalFault::NotModelled {
        construct: "dependency or occupancy certificates that did not stabilize within the bounded recalculation",
        owner: "dc-hsa5",
    });
    #[cfg(feature = "schedule-trace")]
    schedule_trace::record(work, || ScheduleStep::Reject(schedule_trace::slots(&unsettled)));
    for node in unsettled {
        let done = refused(work, refusal.clone());
        stage(state, inputs, work, node, done);
    }
    let mut readers = work.order.clone();
    let ordered: BTreeSet<_> = readers.iter().copied().collect();
    readers.extend(
        work.progress
            .staged_results()
            .map(|(node, _)| node)
            .filter(|node| !ordered.contains(node)),
    );
    let mut settled = false;
    while !settled && work.rewave.is_empty() {
        settled = true;
        for &node in &readers {
            if certificate_broken(state, inputs, work, node) {
                #[cfg(feature = "schedule-trace")]
                schedule_trace::record(work, || ScheduleStep::Reject(vec![node.slot()]));
                let done = refused(work, refusal.clone());
                stage(state, inputs, work, node, done);
                settled = false;
            }
        }
    }
}

/// Whether the formula at `node` is volatile after an evaluation that ended with `request`:
/// the last request when one ran, else the formula's own token (VOLATILITY.md F2).
fn formula_volatile(state: &EngineState, node: NodeId, request: calc_fml::UdfVolatility) -> bool {
    let token = matches!(
        state.bindings.get(&node),
        Some(Binding::Placed(instance, _)) if instance.plan().volatile()
    );
    request.decide(token)
}

fn root_invocation(state: &EngineState, shared: &EvalShared<'_>, node: NodeId) -> InvocationId {
    let (evaluation, reason) = root_evaluation(shared, node);
    InvocationId {
        pass: shared.pass,
        workbook: state.contract.workbook,
        locus: live_anchor(state, node),
        evaluation,
        call_site: 0,
        occurrence: Vec::new(),
        reason,
    }
}

/// Which evaluation of `node` in this recalculation runs, and what it is for.
fn root_evaluation(shared: &EvalShared<'_>, node: NodeId) -> (u64, ReevaluationReason) {
    shared.evaluations.get(&node).map_or_else(
        || {
            let reason = match shared.pass.reason {
                PassReason::SpillShape => ReevaluationReason::SpillShapePass,
                PassReason::IterationSweep(_) => ReevaluationReason::IterationSweep,
                PassReason::Scenario(_) => ReevaluationReason::TableScenario,
                PassReason::DependencyRepair => ReevaluationReason::DependencyRepair,
                _ => shared.root_reason,
            };
            (0, reason)
        },
        |entry| (entry.0, entry.1),
    )
}

/// What the results of the running pass have in common, as this worker last stored it: each worker has
/// its own, so that they don't count references to one together.
#[derive(Debug, Default)]
struct SharedFacts(Option<Arc<PassFacts>>);

impl SharedFacts {
    fn of(&mut self, state: &EngineState, shared: &EvalShared<'_>) -> Arc<PassFacts> {
        let now = PassFacts {
            destination: shared.destination,
            workbook: state.contract.workbook,
            observed: ObservationFrontier {
                model: shared.calculation.revision(),
                results: ReadViewId(state.generation),
                inputs: shared.volatile_inputs,
            },
            pass: shared.pass,
        };
        match &self.0 {
            Some(held) if **held == now => held.clone(),
            _ => self.0.insert(Arc::new(now)).clone(),
        }
    }
}

/// Evaluates one scheduled node and gives what to stage, or the failure that stops the
/// recalculation.
fn evaluate_node(
    state: &EngineState,
    inputs: &ModelRoot,
    work: &mut RecalcWork,
    node: NodeId,
    observer: &mut dyn ReadObserver,
) -> Result<Attempt, RecalcFailure> {
    let shared = shared_of!(work);
    evaluate_with(
        state,
        inputs,
        &shared,
        &mut work.local,
        node,
        work.functions.as_ref(),
        work.references.as_ref(),
        work.rtd_connector.as_ref(),
        observer,
    )
}

/// Whether an evaluation of `plan` may call the callables registered with the engine: a D function's criterion is a
/// formula of its own, compiled as the function runs.
fn needs_functions(state: &EngineState, plan: &CompiledPlan) -> bool {
    plan.has_user_calls() || !state.callables.is_empty() && plan.runs_criteria()
}

/// How many single cells of a formula share one set of versions: each is looked for among those before it.
const SHARED_CELLS: usize = 32;

/// Evaluates `node` against what `shared` holds of the recalculation, in `local`'s storage: the one
/// evaluation route, whether one thread runs the recalculation or several (dc-2m0). It writes
/// nothing but `local`; staging what it gives is the caller's, in order.
fn evaluate_with(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    local: &mut EvalLocal,
    node: NodeId,
    functions: Option<&calc_fml::CallableTable>,
    references: Option<&ReferenceSource>,
    rtd_connector: Option<&std::rc::Rc<dyn calc_fml::RtdConnector>>,
    observer: &mut dyn ReadObserver,
) -> Result<Attempt, RecalcFailure> {
    local.entered_evaluator = false;
    if !shared.scope.contains(live_anchor(state, node)) {
        return Err(RecalcFailure::ScopeViolation {
            at: live_anchor(state, node),
        });
    }
    if local.activation.is_none() && local.placement.is_none() {
        local.external_cache = false;
        local.forget_reads();
        local.references = if matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if needs_functions(state, instance.plan()))
        {
            references.map(|references| references.pin())
        } else {
            None
        };
        local.rtd_connector = if matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if needs_functions(state, instance.plan()))
        {
            rtd_connector.cloned()
        } else {
            None
        };
        local.current_node.set(Some(node));
    } else {
        debug_assert_eq!(local.current_node.get(), Some(node));
    }
    local.reference_wait.set(ReferenceWait::None);
    let mut direct = None;
    if local.activation.is_none() && local.placement.is_none() && observer.is_silent() {
        if let Some(attempt) = unchanged(state, inputs, shared, &mut local.facts, node) {
            return Ok(attempt);
        }
        // Most formulas calculate with single cells that hold plain values, which needs none of what follows.
        direct = over_single_cells(state, inputs, shared, local, node);
        #[cfg(not(debug_assertions))]
        if direct.is_some() && let Some(cells) = local.cell_reads.take_if(|_| certifies_cells(shared)) {
            crate::work_count::add(|work| {
                work.evaluations += 1;
                work.stamp_lookups += cells.cells.len() as u64;
            });
            #[cfg(feature = "growth-counts")]
            crate::work_count::visit(1);
            local.entered_evaluator = true;
            let result = one_value(shared, live_anchor(state, node), direct.take().expect("just seen"), shared.calculation.clone());
            let mut done = Done { result, spill: None, blocked: None, dynamic: Vec::new() };
            certify(state, shared, local, node, &mut done, plain_certificate(state, cells));
            return Ok(Attempt::Done(done));
        }
    }
    let old_array = match state.bindings.get(&node) {
        Some(Binding::Placed(instance, ArrayRole::LegacyFill(area))) if !instance.plan().has_user_calls() => Some(*area),
        _ => None,
    };
    let iterated = old_array.filter(|_| shared.iterates.is_some_and(|sweep| sweep.contains(node)));
    if let Some(area) = iterated {
        // Each pass reads the array as the last one left it (Excel 20729, array-own-cells-iterated).
        local.own_cells = Some(last_cells(state, shared, node, area));
    }
    let attempt = evaluate_unstamped(state, inputs, shared, local, node, direct, functions, observer);
    local.own_cells = None;
    let mut attempt = attempt?;
    if let Some(area) = old_array
        && match &attempt {
            Attempt::Waits { on, .. } => *on == node,
            Attempt::Done(_) => {
                iterated.is_some() && local.value_reads.iter().any(|(_, read)| crate::read::areas_meet(*read, area))
            }
            _ => false,
        }
    {
        // Its evaluations begin anew each time, so none may stop halfway for the budget (endless-array-lambda).
        let quantum = std::mem::take(&mut local.quantum);
        let result = cell_by_cell(state, inputs, shared, local, node, area, functions, observer);
        local.quantum = quantum;
        local.own_cells = None;
        attempt = result?;
    }
    // Stamp at the slice that actually performed the read. A later slice must never certify
    // an old operand against a newer staged value after the activation resumes.
    // Each distinct read is stamped once. A spill over its own anchor reads its area cell by cell,
    // so the reads already stamped are looked up in a set, not walked for each read (dc-mlhgn).
    let cell_reads = local.cell_reads.take();
    if let Some(cells) = &cell_reads {
        crate::work_count::add(|work| work.stamp_lookups += cells.cells.len() as u64);
        #[cfg(debug_assertions)]
        assert!(cells.as_spans(state, shared.progress, Some(shared.requirements), node), "what {node:?} read");
        local.value_reads.clear();
    }
    join_reads(&mut local.value_reads, local.stamped_reads);
    let new_reads = std::mem::replace(&mut local.stamped_reads, local.value_reads.len());
    // Whether a formula read may hold an observation, which is this one's too. What an earlier slice or
    // an earlier evaluation of this formula read, and what is not calculated yet, is looked at again.
    let mut observed = new_reads > 0 || shared.progress.staged(node).is_some();
    // Single cells share one set of versions where nothing is left of an earlier slice.
    let mut single = crate::contract::CellReads::default();
    let joins = matches!(attempt, Attempt::Done(_)) && !observed && local.read_stamps.is_empty() && !local.boundary_used.get();
    let own = live_anchor(state, node);
    for &(request, region) in &local.value_reads[new_reads..] {
        crate::work_count::add(|work| work.stamp_lookups += 1);
        let at = region.first();
        if joins
            && request == calc_fml::ReadRequest::DEPENDENCY
            && at == region.last()
            && at != own
            && single.cells.len() < SHARED_CELLS
            && single.look(state, shared.progress, Some(shared.requirements), at)
        {
            continue;
        }
        if local.stamped.push((request, region)) {
            let found = crate::contract::shared_span_at(
                state,
                shared.progress,
                region,
                Some(shared.requirements),
                node,
            );
            let versions = found.versions;
            observed |= found.observed || versions.pending > 0;
            let mut boundary_caches = if versions.boundary_cache > 0 || versions.imported_cache > 0
            {
                crate::contract::boundary_ancestry_at(state, shared.progress, region)
            } else {
                Vec::new()
            };
            if local.boundary_used.get()
                && let Some(span) = shared.boundary_caches.span(state, inputs, region)
            {
                if !boundary_caches.contains(&span) {
                    boundary_caches.push(span);
                }
            }
            local.read_stamps.push(ReadSpan {
                boundary_caches,
                region,
                request,
                versions,
            });
        }
    }
    #[cfg(debug_assertions)]
    assert!(single.as_spans(state, shared.progress, Some(shared.requirements), node), "single cells {node:?} read");
    let Attempt::Done(mut done) = attempt else {
        return Ok(attempt);
    };
    // Existing iteration and data-table execution keeps its own bounded legacy boundary.
    // P14/P15 decide the remaining session certificates; no FreshFor claim is attached here.
    if shared.iterates.is_some() || matches!(state.bindings.get(&node), Some(Binding::DataTable(_)))
    {
        done.result
            .retain_uncertified_rtd_reads(local.effects.external_inputs());
        return Ok(Attempt::Done(done));
    }
    let reads = match cell_reads {
        // Nothing but plain values went into it: no other evidence can be there.
        Some(cells) if certifies_cells(shared) => {
            let reads = plain_certificate(state, cells);
            #[cfg(debug_assertions)]
            assert_eq!(
                reads,
                read_certificate(state, inputs, shared, local, node, observed, reads.cells.clone(), &mut done),
                "what {own:?} read"
            );
            reads
        }
        cells => read_certificate(state, inputs, shared, local, node, observed, cells.unwrap_or(single), &mut done),
    };
    certify(state, shared, local, node, &mut done, reads);
    Ok(Attempt::Done(done))
}

/// Whether [`plain_certificate`] says all that a formula over plain cells needs.
fn certifies_cells(shared: &EvalShared<'_>) -> bool {
    shared.linked_workbooks.is_empty()
}

/// What a formula read that nothing but the plain values of `cells` went into.
fn plain_certificate(state: &EngineState, cells: crate::contract::CellReads) -> ReadCertificate {
    ReadCertificate {
        semantic_environment: state.contract.environment,
        bindings: state.contract.bindings,
        cells,
        ..ReadCertificate::default()
    }
}

/// Stamps `done`, the result of the evaluation of `node` that read `reads`.
fn certify(state: &EngineState, shared: &EvalShared<'_>, local: &mut EvalLocal, node: NodeId, done: &mut Done, reads: ReadCertificate) {
    let binding = state.bindings.get(&node);
    let origin = if matches!(binding, Some(Binding::Refused(_))) {
        StampOrigin::EngineRefusal
    } else {
        let (evaluation, reason) = root_evaluation(shared, node);
        StampOrigin::Evaluated { evaluation, reason }
    };
    let completion = match &done.result {
        FormulaResult::Calculated { value, .. } if value.as_error().is_some() => {
            TargetCompletion::WorksheetError
        }
        FormulaResult::Calculated { .. } => TargetCompletion::Value,
        _ => TargetCompletion::EngineRefusal,
    };
    let value_since = match origin {
        StampOrigin::Evaluated { .. } => same_value_since(state, shared, node, done),
        StampOrigin::EngineRefusal => None,
    };
    done.result.set_stamp(ResultStamp {
        made: local.facts.of(state, shared),
        certified: None,
        origin,
        formula_generation: state.contract.generation(node),
        node,
        locus: live_anchor(state, node),
        required: shared.requirements.get(&node).map_or(1, |r| r.required),
        value_since: value_since.unwrap_or(shared.pass),
        reads,
        completion,
    });
}

/// All that the evaluation of `node` read, from what it left in `local`: `observed` where a formula it read may hold
/// an observation, `cells` those it read as plain numbers.
fn read_certificate(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    local: &mut EvalLocal,
    node: NodeId,
    observed: bool,
    cells: crate::contract::CellReads,
    done: &mut Done,
) -> ReadCertificate {
    let at = live_anchor(state, node);
    let mut reads = ReadCertificate {
        external_cache: match &done.result {
            FormulaResult::Calculated { calculation, .. }
            | FormulaResult::NotModeled { calculation, .. } => calculation.reads_external_links(),
            FormulaResult::FileCached(_) => false,
        },
        semantic_environment: state.contract.environment,
        bindings: state.contract.bindings,
        ..ReadCertificate::default()
    };
    if !shared.linked_workbooks.is_empty() {
        reads.linked_inputs = Some(crate::LinkedInputStamp {
            version: shared.linked_input_version,
            sources: shared.linked_workbooks.values().cloned().collect(),
        });
    }
    if !local.effects.external_inputs().is_empty() {
        reads.external_inputs = local.effects.external_inputs().to_vec();
    }
    let callables = match state.bindings.get(&node) {
        Some(Binding::Placed(instance, _)) => instance.plan().callable_bindings().to_vec(),
        _ => Vec::new(),
    };
    if !callables.is_empty() {
        reads.callables = callables;
    }
    for proof in local.effects.callable_reads() {
        if !reads.callables.contains(proof) {
            reads.callables.push(proof.clone());
        }
    }
    if let Some(pin) = &local.observation {
        for (request, region) in &local.observation_reads {
            let read = pin.observation(*request, *region);
            if !reads.observations.contains(&read) {
                reads.observations.push(read);
            }
        }
    }
    let invocations: Vec<_> = local
        .effects
        .invocations()
        .iter()
        .map(|record| {
            let mut identity = root_invocation(state, shared, node);
            identity.call_site = record.call_site;
            identity.occurrence = record.occurrence.clone();
            crate::contract::CallInvocation {
                identity,
                runtime: record.id,
                parent: record.parent,
                callable: record.callable,
                completed: record.completed,
                non_preemptible: record.non_preemptible,
            }
        })
        .collect();
    if !invocations.is_empty() {
        reads.invocations = invocations;
    }
    if !local.effects.name_invocations().is_empty() {
        reads.name_invocations = local.effects.name_invocations().to_vec();
    }
    if local.effects.omitted_name_invocations() != 0 {
        reads.omitted_name_invocations = local.effects.omitted_name_invocations();
    }
    if matches!(state.bindings.get(&node),Some(Binding::Placed(instance,_)) if instance.plan().has_user_calls() || instance.plan().has_names())
        // SUMIF with a sum range smaller than its range asks for it too, until an evaluation finds another shape.
        || local.effects.volatile()
        || state.volatile.contains(&node)
            && !matches!(state.bindings.get(&node),Some(Binding::Placed(instance,_)) if instance.plan().volatile())
    {
        reads.udf_volatility = Some(local.effects.volatility());
    }
    if let Some((function, what)) = local.effects.beyond_arguments() {
        reads.beyond_arguments = Some((function.into(), what));
    }
    if local.read_past.get() {
        reads.read_past = true;
    }
    let names = match state.bindings.get(&node) {
        Some(Binding::Placed(instance, _)) => instance.plan().name_bindings().to_vec(),
        _ => state.index.name_bindings(node).to_vec(),
    };
    if !names.is_empty() {
        reads.names = names;
    }
    for proof in &local.name_reads {
        if !reads.names.contains(proof) {
            reads.names.push(proof.clone());
        }
        if let Some(bound) = proof.resolved {
            let edge = Prerequisite::Name(bound.id);
            if !done.dynamic.contains(&edge)
                && !state
                    .node(node)
                    .is_some_and(|n| n.prerequisites().is_some_and(|p| p.contains(&edge)))
            {
                done.dynamic.push(edge);
            }
        }
    }
    // Moved, not copied, into a list of just their number, as the result keeps them.
    let dependencies: Vec<ReadSpan> = local.read_stamps.drain(..).collect();
    // Walk the same retained spans while filling the certificate's optional details.
    for read in &dependencies {
        for span in &read.boundary_caches {
            if !reads.boundary_caches.contains(span) {
                reads.boundary_caches.push(span.clone());
            }
        }
    }
    let ancestry = dependencies.iter().flat_map(|read| {
        crate::contract::observation_ancestry_at(state, shared.progress, read.region)
    });
    if observed {
        for observation in ancestry {
            if !reads.observations.contains(&observation) {
                reads.observations.push(observation);
            }
        }
    } else {
        debug_assert_eq!(ancestry.count(), 0, "no formula read by {at:?} holds an observation");
    }
    reads.dependencies = dependencies;
    reads.cells = cells;
    if reads.observations.iter().any(|read| read.external_cache) {
        reads.external_cache = true;
        match &mut done.result {
            FormulaResult::Calculated { calculation, .. }
            | FormulaResult::NotModeled { calculation, .. } => {
                *calculation = calculation.clone().with_external_links()
            }
            _ => {}
        }
    }
    reads.uses_boundary_cache = !reads.observations.is_empty()
        || !reads.boundary_caches.is_empty()
        || reads
            .dependencies
            .iter()
            .any(|read| read.versions.boundary_cache > 0);
    reads.uses_imported_cache = reads
        .observations
        .iter()
        .any(|read| read.lineage.as_ref().is_some_and(|span| span.imported > 0))
        || reads.boundary_caches.iter().any(|span| span.imported > 0)
        || reads
            .dependencies
            .iter()
            .any(|read| read.versions.imported_cache > 0);
    reads.legacy_boundary = reads
        .dependencies
        .iter()
        .any(|read| read.versions.uncertified > 0);
    for &read in &local.fact_reads {
        reads.facts.push(FactStamp {
            read,
            version: fact_version(state, read, shared.facts_version),
        });
    }
    let blank_reads = match done.result {
        FormulaResult::Calculated { .. } => join_blanks(&local.blank_reads),
        _ => Vec::new(),
    };
    // Each blank once, found by its region: a formula can read very many (dc-v3ikr.58).
    let mut proofs: HashMap<GridArea, (usize, HashSet<BlankRun>)> = HashMap::new();
    for (region, blank) in blank_reads {
        if let Some((proof, held)) = proofs.get_mut(&region) {
            if held.insert(blank) {
                reads.absences[*proof].blanks.push(blank);
            }
            continue;
        }
        proofs.insert(region, (reads.absences.len(), HashSet::from([blank])));
        reads.absences.push(AbsenceProof {
            region,
            kind: AbsenceKind::ReadBlank,
            authored: state.contract.authored(region),
            occupancy: state.contract.occupancy(region),
            // Set below, once every blank of the region is known.
            corridor: 0,
            producers: 0,
            pending_producers: 0,
            cached: None,
            blanks: vec![blank],
        });
    }
    if !reads.absences.is_empty() {
        let mut uses_cached_absence = false;
        for proof in &mut reads.absences {
            proof.producers = blank_producer_version_at(
                state,
                inputs,
                proof.region,
                &proof.blanks,
                node,
                Some(shared.requirements),
            );
            if proof.producers != 0 {
                proof.corridor = state.contract.authored(absence_corridor(proof.region));
            }
            // Only the producers outside the scope stay unfinished: their absence is the one the
            // command was admitted with. Those inside finish first, and until then the proof
            // does not hold, whatever stands outside (dc-v3ikr.21).
            proof.pending_producers = crate::contract::producer_pending_in(
                state,
                inputs,
                shared.progress,
                proof.region,
                &proof.blanks,
                node,
                Some(shared.requirements),
                &|at| !shared.scope.contains(at),
            );
            if proof.pending_producers != 0 {
                proof.cached = Some(shared.boundary_caches.view());
                uses_cached_absence = true;
            }
        }
        reads.uses_boundary_cache |= uses_cached_absence;
    }
    if let Some(region) = done.spill.as_ref().map(Spill::area).or(done.blocked) {
        reads.absences.push(AbsenceProof {
            region,
            kind: AbsenceKind::SpillReservation,
            authored: state.contract.authored(region),
            occupancy: state.contract.occupancy(region),
            corridor: state.contract.authored(region),
            producers: reservation_producer_version_at(
                state,
                inputs,
                region,
                node,
                Some(shared.requirements),
            ),
            pending_producers: 0,
            cached: None,
            blanks: Vec::new(),
        });
    }
    if reads
        .udf_volatility
        .is_some_and(calc_fml::UdfVolatility::requests_volatile)
        || matches!(state.bindings.get(&node),Some(Binding::Placed(instance,_)) if instance.plan().reads_volatile_inputs())
    {
        reads.volatile_inputs = Some(shared.volatile_inputs);
    }
    reads
}

/// Whether results may be kept in this recalculation at all: one of the whole workbook that
/// calculates what is due, without iteration, displayed precision or anything provisional.
fn keeps_results(state: &EngineState, shared: &EvalShared<'_>) -> bool {
    matches!(shared.scope, CalcScope::Workbook)
        && !shared.selection.forces_all()
        && shared.selection != EvalSelection::FormulaEntry
        && shared.iterates.is_none()
        && shared.below.is_empty()
        && shared.preliminary.is_empty()
        && shared.range_refused.is_empty()
        && !shared.uses_displayed_precision()
        && !state.displayed_precision
        && state.published_mode.as_ref() == Some(shared.calculation.mode())
}

/// The certified result `node` has from an earlier recalculation, of the formula it still holds: one
/// value in its own cell that no other workbook's saved values went into.
fn earlier_result<'a>(
    state: &'a EngineState,
    shared: &EvalShared<'_>,
    node: NodeId,
) -> Option<(&'a CalcValue, &'a Calculation, &'a ResultStamp)> {
    // A second evaluation in one recalculation compares with the first, which readers may have read.
    if shared.progress.staged(node).is_some() || shared.evaluations.contains_key(&node) {
        return None;
    }
    let at = live_anchor(state, node);
    let FormulaResult::Calculated { value, calculation } = state.results.of(node)? else {
        return None;
    };
    let stamp = calculation.stamp()?;
    (matches!(stamp.origin, StampOrigin::Evaluated { .. })
        && stamp.locus == at
        && stamp.formula_generation == state.contract.generation(node)
        && !calculation.held_by_circular_rule()
        && !calculation.reads_external_links()
        && state.spills.get(at).is_none()
        && !state.blocked_spills.contains_key(&at))
    .then_some((value, calculation, stamp))
}

/// The pass since which `node` has had the value `done` gives it, when its last recalculation left the same.
fn same_value_since(
    state: &EngineState,
    shared: &EvalShared<'_>,
    node: NodeId,
    done: &Done,
) -> Option<CalcPassId> {
    let FormulaResult::Calculated { value, calculation } = &done.result else {
        return None;
    };
    // A calculation of everything evaluates every reader too, so none can keep a result by it.
    if shared.selection.forces_all() && matches!(shared.scope, CalcScope::Workbook)
        || done.spill.is_some()
        || done.blocked.is_some()
        || calculation.held_by_circular_rule()
        || calculation.reads_external_links()
        || shared.uses_displayed_precision()
        || state.displayed_precision
    {
        return None;
    }
    // The value first: it is what usually differs.
    let FormulaResult::Calculated { value: before, .. } = state.results.of(node)? else {
        return None;
    };
    let same = match (before.core_ref(), value.core_ref()) {
        (CoreRef::Number(before), CoreRef::Number(now)) => before.to_bits() == now.to_bits(),
        (CoreRef::Text(_), CoreRef::Text(_))
        | (CoreRef::Logical(_), CoreRef::Logical(_))
        | (CoreRef::Error(_), CoreRef::Error(_)) => true,
        _ => false,
    };
    if !same || before != value || before.is_written() != value.is_written()
        || before.is_error_with_reason() != value.is_error_with_reason()
    {
        return None;
    }
    let (_, _, stamp) = earlier_result(state, shared, node)?;
    Some(stamp.value_since)
}

/// The formula not calculated yet that an evaluation of `node` would come to first, when all that `stamp` read
/// before it is as it was. Apart from the code that every formula runs, which it made slower.
#[cold]
#[inline(never)]
fn pending_read(
    state: &EngineState,
    shared: &EvalShared<'_>,
    node: NodeId,
    stamp: &ResultStamp,
) -> Option<NodeId> {
    let reads = &stamp.reads.dependencies;
    // To begin again costs a formula that reads single cells less than to look at its reads once more.
    if !stamp.reads.absences.is_empty() || !reads.iter().any(|read| read.region.first() != read.region.last()) {
        return None;
    }
    // Which cells were read before a range is not kept, so all of them have to be as they were.
    let cells = &stamp.reads.cells;
    if !cells.again(state, shared.progress, Some(shared.requirements)).is_some_and(|now| now.same_values(cells)) {
        return None;
    }
    // The reads are in the order they were made.
    for read in reads {
        let now = shared_span_versions_at(state, shared.progress, read.region, Some(shared.requirements), node);
        if now.pending != 0 {
            return crate::contract::pending_in(state, shared.progress, read.region, node);
        }
        if !now.same_values(&read.versions) {
            return None;
        }
    }
    None
}

/// The result `node` keeps without an evaluation (dc-h25d7.9): it is required only because formulas it
/// reads were, everything it read is as it was, and its value follows from what it reads. The
/// result stays the one its evaluation gave, certified for this recalculation. Where a formula it read
/// is not calculated yet and all it read before is as it was, it waits for that one.
#[inline(never)]
fn unchanged(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    facts: &mut SharedFacts,
    node: NodeId,
) -> Option<Attempt> {
    #[cfg(test)]
    if !KEEPING.get() {
        return None;
    }
    if !shared.same_values {
        return None;
    }
    let requirement = *shared.requirements.get(&node)?;
    if requirement.required == requirement.satisfied
        || requirement.forced > requirement.satisfied
        || requirement.satisfied <= state.contract.day
        || state.volatile.contains(&node)
        || state.entered.contains(&node)
        || shared.cyclic.contains(&node)
        || shared.kept.is_some_and(|kept| kept.contains(&node))
        || !keeps_results(state, shared)
    {
        return None;
    }
    // Of an array formula too, when its last result was one value ([`earlier_result`]).
    let Some(Binding::Placed(instance, ArrayRole::Cell | ArrayRole::LegacyCell | ArrayRole::Spill)) =
        state.bindings.get(&node)
    else {
        return None;
    };
    let (_, _, stamp) = earlier_result(state, shared, node)?;
    // Most often a formula read has another value: seen without a look at anything else.
    let newer = |read: &CellKey| {
        let result = state.node_at(*read).and_then(|read| shared.progress.staged(read));
        result.and_then(FormulaResult::stamp).is_some_and(|now| Some(now.value_since) > stamp.reads.cells.value)
    };
    if stamp.reads.cells.cells.iter().any(newer) {
        return None;
    }
    if let Some(read) = stamp.reads.dependencies.first()
        && read.region.first() == read.region.last()
        && let Some(result) = state.node_at(read.region.first()).and_then(|read| shared.progress.staged(read))
        && result.stamp().is_some_and(|now| Some(now.value_since) != read.versions.value)
    {
        return None;
    }
    if stamp.required != requirement.satisfied
        || stamp.reads.legacy_boundary
        || stamp.reads.uses_boundary_cache
        || stamp.reads.uses_imported_cache
        || stamp.reads.external_cache
        || !stamp.reads.observations.is_empty()
        || !stamp.reads.external_inputs.is_empty()
        || !stamp.reads.invocations.is_empty()
        || !instance.plan().follows_from_reads()
    {
        return None;
    }
    if !crate::contract::reads_unchanged_at(
        state,
        inputs,
        shared.progress,
        stamp,
        shared.facts_version,
        shared.requirements,
        shared.volatile_inputs,
    ) {
        return pending_read(state, shared, node, stamp).map(|on| Attempt::Waits { on, cell: live_anchor(state, on) });
    }
    let unproven = stamp.reads.read_past || state.subtotal_cells.contains(&live_anchor(state, node));
    let read_before = unproven.then_some(&stamp.reads);
    let mut stamp = stamp.clone();
    stamp.reads.cells = stamp.reads.cells.again(state, shared.progress, Some(shared.requirements))?;
    for read in &mut stamp.reads.dependencies {
        read.versions = shared_span_versions_at(
            state,
            shared.progress,
            read.region,
            Some(shared.requirements),
            node,
        );
    }
    // SUBTOTAL also follows from the filter of the moment, which no proof holds: where a formula it read is
    // calculated, it is too, though that gave the same (Excel 16.0.20729, engine cases cw-filterband-chain and
    // cw-filtervolatile-selected). LOOKUP follows in the same way from the cell it read past its result
    // (lookuppast-same-*).
    if read_before.is_some_and(|before| before.cells != stamp.reads.cells || before.dependencies != stamp.reads.dependencies) {
        return None;
    }
    stamp.certified = Some(facts.of(state, shared));
    stamp.required = requirement.required;
    let mut result = state.results.of(node)?.clone();
    result.set_stamp(stamp);
    #[cfg(test)]
    KEPT.set(KEPT.get() + 1);
    Some(Attempt::Done(Done {
        result,
        spill: None,
        blocked: None,
        dynamic: state.node(node)?.dynamic_prerequisites().to_vec(),
    }))
}

#[cfg(test)]
thread_local! {
    /// Whether this thread's recalculations keep results at all.
    pub(crate) static KEEPING: Cell<bool> = const { Cell::new(true) };
    /// How many results they kept.
    pub(crate) static KEPT: Cell<usize> = const { Cell::new(0) };
}

/// The cells of the old array formula `node` over `area` before this evaluation: zeros for one just entered.
fn last_cells(state: &EngineState, shared: &EvalShared<'_>, node: NodeId, area: GridArea) -> Spill {
    let at = area.first();
    let before = || {
        let spill = match state.result(at)? {
            FormulaResult::Calculated { .. } => state.spills.get(at),
            FormulaResult::FileCached(_) => state.cached_arrays.get(at),
            FormulaResult::NotModeled { .. } => None,
        };
        spill.filter(|_| !state.entered.contains(&node))
    };
    shared.spills.get(at).or_else(before).filter(|spill| spill.area() == area).cloned()
        .unwrap_or_else(|| spill::cells_of(area, |_| CalcValue::number(0.0)))
}

/// An old array formula over `area` that reads its own cells. Excel works such an array out cell
/// by cell, each cell after those it reads, and only a cell that needs itself is on a circle: `{=B1:B4+A2:A5}` in
/// B2:B5 adds up (Excel 20729, array-own-cells and creator-cse-*).
///
/// The array is evaluated with something else in the cells not known yet, several times: a cell that comes out the
/// same every time does not depend on them, and is known. This goes on until all cells are known or no cell is
/// added. When what came out then differs with all cells in place, a cell did not show that it reads another: the
/// quotient `ROUND(A3/B2,0)` is 0 for every large divisor. Then all begins again with small numbers and with those
/// cells too. On a circle the cells keep what they show; a formula just entered shows what one pass over zeros gives.
/// With iteration on, a circle takes one more pass.
fn cell_by_cell(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    local: &mut EvalLocal,
    node: NodeId,
    area: GridArea,
    functions: Option<&calc_fml::CallableTable>,
    observer: &mut dyn ReadObserver,
) -> Result<Attempt, RecalcFailure> {
    /// The most cells evaluated to find out which need which.
    const WORK_LIMIT: u64 = 1 << 24;
    let refused = |local: &mut EvalLocal| {
        local.activation = None;
        Ok(Attempt::Done(refused_by(&shared.calculation, circular())))
    };
    let count = area.cell_count();
    if count > WORK_LIMIT / 8 {
        return refused(local);
    }
    let at = area.first();
    let mut evaluate = |local: &mut EvalLocal, own: Spill, observer: &mut dyn ReadObserver| {
        local.activation = None;
        local.placement = None;
        local.forget_reads();
        local.own_cells = Some(own);
        evaluate_unstamped(state, inputs, shared, local, node, None, functions, observer)
    };
    let always = |value: CalcValue| -> Box<dyn Fn(usize) -> CalcValue> { Box::new(move |_| value.clone()) };
    let mut tried = vec![
        always(CalcValue::error(calc_value::WorksheetErrorCode::GettingData)),
        always(CalcValue::number(1_073_741_827.625)),
        always(CalcValue::number(-1_073_741_831.375)),
    ];
    let mut work = 0;
    loop {
        let mut known: Vec<Option<CalcValue>> = vec![None; usize::try_from(count).expect("a count under the limit")];
        loop {
            let mut found: Option<Vec<Option<CalcValue>>> = None;
            for other in &tried {
                let own = spill::cells_of(area, |index| known[index].clone().unwrap_or_else(|| other(index)));
                let done = match evaluate(local, own, &mut crate::read::Unobserved)? {
                    Attempt::Done(done) => done,
                    Attempt::Waits { on, .. } if on == node => return refused(local),
                    // A function that answers later would be asked anew each time.
                    Attempt::AwaitExternal => return refused(local),
                    attempt => {
                        // Another formula comes first; then this starts again.
                        local.activation = None;
                        return Ok(attempt);
                    }
                };
                let Some(filled) = &done.spill else { return Ok(Attempt::Done(done)) };
                let cells = filled.values().iter_row_major();
                found = Some(match found {
                    None => cells.map(|value| Some(value.clone())).collect(),
                    Some(found) => found.into_iter().zip(cells).map(|(one, value)| one.filter(|one| one == value)).collect(),
                });
            }
            let found = found.expect("at least three evaluations");
            let more = known.iter().zip(&found).any(|(known, found)| known.is_none() && found.is_some());
            for (known, found) in known.iter_mut().zip(found) {
                if known.is_none() {
                    *known = found;
                }
            }
            work += count * tried.len() as u64 / 3;
            if !more || known.iter().all(Option::is_some) {
                break;
            }
            if work > WORK_LIMIT / 8 {
                return refused(local);
            }
        }
        let circle = known.iter().any(Option::is_none);
        if circle && shared.kept.is_none() {
            if shared.iterates.is_some_and(|sweep| sweep.contains(node)) {
                return evaluate(local, last_cells(state, shared, node, area), observer);
            }
            local.activation = None;
            return Ok(Attempt::Waits { on: node, cell: at });
        }
        if circle && !state.entered.contains(&node) {
            let held = match state.result(at) {
                Some(FormulaResult::Calculated { value, .. }) => state.spills.get(at).map(|spill| (value.clone(), spill)),
                Some(FormulaResult::FileCached(cache)) => {
                    state.cached_arrays.get(at).map(|spill| (cache.value().to_value(), spill))
                }
                _ => None,
            };
            if let Some((value, spill)) = held.filter(|(_, spill)| spill.area() == area) {
                local.activation = None;
                return Ok(Attempt::EvaluatedHold(Done {
                    result: FormulaResult::Calculated {
                        value,
                        calculation: shared.calculation.clone().with_evaluated_hold(),
                    },
                    spill: Some(spill.clone()),
                    blocked: None,
                    dynamic: spill::beside_anchor(area).map(Prerequisite::Area).collect(),
                }));
            }
        }
        let own = spill::cells_of(area, |index| known[index].clone().unwrap_or_else(|| CalcValue::number(0.0)));
        let attempt = evaluate(local, own, observer)?;
        let Attempt::Done(mut done) = attempt else {
            local.activation = None;
            return Ok(attempt);
        };
        if circle {
            if let FormulaResult::Calculated { calculation, .. } = &mut done.result {
                *calculation = calculation.clone().with_evaluated_hold();
            }
            return Ok(Attempt::EvaluatedHold(done));
        }
        // What came out the same whatever the other cells held must still come out with all of them in place.
        if done.spill.as_ref().is_some_and(|spill| spill.values().iter_row_major().ne(known.iter().flatten())) {
            const MOST_TRIED: usize = 64;
            if tried.len() > MOST_TRIED || work > WORK_LIMIT / 8 {
                return refused(local);
            }
            if tried.len() == 3 {
                tried.extend([always(CalcValue::number(1.0)), always(CalcValue::number(-0.375))]);
            }
            tried.push(Box::new(move |index| known[index].clone().expect("every cell was known")));
            continue;
        }
        return Ok(Attempt::Done(done));
    }
}

fn evaluate_unstamped(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    local: &mut EvalLocal,
    node: NodeId,
    direct: Option<CalcValue>,
    functions: Option<&calc_fml::CallableTable>,
    observer: &mut dyn ReadObserver,
) -> Result<Attempt, RecalcFailure> {
    crate::work_count::add(|work| work.evaluations += 1);
    #[cfg(feature = "growth-counts")]
    crate::work_count::visit(1);
    let formula = live_anchor(state, node);
    let calculation = shared.calculation.clone();
    let (instance, role) = match state
        .bindings
        .get(&node)
        .expect("begin_recalc bound every node it scheduled")
    {
        Binding::Placed(instance, role) => (instance, *role),
        Binding::Refused(refusal) => {
            return Ok(Attempt::Done(refused_by(&calculation, refusal.clone())));
        }
        Binding::DataTable(table) => {
            // A table cell whose substitution reads a formula a circular reference left
            // uncalculated is not calculated either (dc-10y; Excel 16.0.20430, 2026-10-25,
            // iteration off: a table over `=A1+C1`, A1 on a cycle, shows 0 in each cell, as
            // a formula that reads the cycle does).
            local.entered_evaluator = true;
            local.kept_read.set(false);
            let view = shared.view(state, inputs, local);
            let outcome = crate::data_table::evaluate_cell(
                state,
                inputs,
                view,
                calculation.mode(),
                shared.environment,
                table,
                formula,
                shared.table_sets,
                &|at, value| shared.round_cell_result(at, value),
                functions,
                (shared.random_seed, calculation.tick().get()),
                Some((&calculation, &mut *observer)),
            );
            if local.kept_read.get() {
                return Ok(Attempt::Kept);
            }
            return Ok(match outcome {
                crate::data_table::TableOutcome::Value { value, external, earlier } => {
                    let calculation =
                        if external { calculation.with_external_links() } else { calculation };
                    match NotModeled::publishable(value)
                        .and_then(|value| shared.round_cell_result(formula, value))
                    {
                        Ok(value) => Attempt::Done(Done {
                            result: FormulaResult::Calculated { value, calculation },
                            spill: None,
                            blocked: None,
                            dynamic: earlier,
                        }),
                        Err(refusal) => Attempt::Done(refused_by(&calculation, refusal)),
                    }
                }
                crate::data_table::TableOutcome::Refused(refusal) => {
                    Attempt::Done(refused_by(&calculation, refusal))
                }
                crate::data_table::TableOutcome::Waits { on, cell } => Attempt::Waits { on, cell },
            });
        }
    };
    if let Some((value, dynamic, calculation)) = local.placement.take() {
        return place_value(
            state,
            inputs,
            shared,
            local,
            node,
            formula,
            role,
            value,
            dynamic,
            calculation,
        );
    }
    if instance.plan().has_user_calls() && functions.is_none() {
        return Ok(Attempt::Done(refused_by(
            &calculation,
            NotModeled::Evaluation(EvalFault::NotModelled {
                construct: "a callable provider missing from its admitted command",
                owner: "dc-hsa5.4",
            }),
        )));
    }
    if instance.plan().has_user_calls() && local.observation.is_none() {
        let excluded = if shared.preliminary.contains(&node) {
            shared.cyclic
        } else {
            shared.range_refused
        };
        let pin = crate::CachedReadLease::capture(
            state,
            inputs,
            shared.linked_workbooks.clone(),
            shared.progress,
            shared.spills,
            shared.volatile_inputs,
            (matches!(shared.scope, CalcScope::Range(_))
                && shared.selection.forces_all()
                && functions
                    .is_some_and(|functions| instance.plan().has_provisional_calls(functions)))
            .then_some(node),
            shared.iterates.map(|sweep| (sweep, node)),
            excluded,
        );
        local.invocation = Some(
            calc_fml::UserInvocationFrame::new(
                None,
                std::rc::Rc::new(crate::contract::InvocationReadView {
                    root: root_invocation(state, shared, node),
                    view: pin.clone(),
                }),
            )
            .with_formula_entry(shared.selection == EvalSelection::FormulaEntry)
            // Range.Calculate runs on one thread in Excel (x17: every `$` entry on main).
            .with_single_threaded(matches!(shared.scope, CalcScope::Range(_)))
            .with_full_calculation(
                (*shared.scope == CalcScope::Workbook && shared.selection.forces_all())
                    .then_some(shared.pass.command.sequence),
            ),
        );
        local.observation = Some(pin);
    }
    local.entered_evaluator = true;
    #[cfg(not(debug_assertions))]
    if let Some(value) = direct {
        return place_value(state, inputs, shared, local, node, formula, role, value, Vec::new(), calculation);
    }
    // A build with checks evaluates it as any other formula too, and compares.
    #[cfg(debug_assertions)]
    let direct = direct.map(|value| {
        let cells = local.cell_reads.iter().flat_map(|cells| cells.cells.iter());
        let mut reads: Vec<_> = cells.map(|at| (calc_fml::ReadRequest::DEPENDENCY, GridArea::cell(*at))).collect();
        reads.append(&mut local.value_reads);
        (value, reads)
    });
    let reference_view = local.references.clone();
    let rtd_connector = local.rtd_connector.clone();
    let observation_pin = local.observation.clone();
    let invocation = local.invocation.clone();
    let mut user_effects = std::mem::take(&mut local.effects);
    let observation_reads = RefCell::new(std::mem::take(&mut local.observation_reads));
    let observation_footprint = RefCell::new(Footprint::default());
    let observation_facts = RefCell::new(Vec::new());
    let observation_blanks = RefCell::new(Vec::new());
    let observation_uncomputed = Cell::new(None);
    let uncomputed = Cell::new(None);
    let footprint = RefCell::new(std::mem::take(&mut local.footprint));
    let facts = RefCell::new(std::mem::take(&mut local.fact_reads));
    let value_reads = RefCell::new(std::mem::take(&mut local.value_reads));
    let blanks = RefCell::new(std::mem::take(&mut local.blank_reads));
    let batch = std::mem::take(&mut local.read_batch);
    let resumed = local.activation.is_some();
    let mut activation = local.activation.take().unwrap_or_else(|| {
        calc_fml::EvalContinuation::new(instance, std::mem::take(&mut local.scratch))
    });
    // A new activation starts with no WEEKNUM run before it in the pass when the formula is the
    // only one that may call WEEKNUM or ISOWEEKNUM; otherwise the state is not known.
    let mut week = if resumed {
        local.week.take()
    } else {
        state
            .bindings
            .alone_with_week(&node)
            .then(PassWeek::default)
    };
    let mut random = local.random.take().unwrap_or_else(|| {
        RandomStream::new(
            crate::random::evaluation_seed(
                shared.random_seed,
                shared.pass.ordinal,
                shared.evaluations.get(&node).map_or(0, |entry| entry.0),
            ),
            calculation.tick().get(),
            formula,
        )
    });
    let name_reads = RefCell::new(std::mem::take(&mut local.name_reads));
    let iteration_reads = RefCell::new(IterativeReads::default());
    let iteration_watch = shared.iterates.is_some().then_some(&iteration_reads);
    let view = shared.view(state, inputs, &*local);
    let mut cells = WorkbookReader::new(view, &uncomputed)
        .with_batch(batch)
        .with_iterative_reads(iteration_watch);
    let manual_entry = shared.manual_entry(state, node);
    if shared.kept.is_some()
        && shared.kept_spread
        && !instance.plan().has_user_calls()
        && matches!(role, ArrayRole::Cell | ArrayRole::Spill)
    {
        cells.prior_blank_read = Some(&local.prior_blank_read);
    }
    if (role == ArrayRole::Spill || (role == ArrayRole::Cell && manual_entry))
        && shared.kept.is_some()
        && !instance.plan().has_user_calls()
    {
        cells.spill_anchor_read = Some(&local.spill_anchor_read);
        cells.manual_entry = manual_entry;
        // The placement check below waits on itself once this formula reads its own anchor.
        cells.lazy_anchor = role == ArrayRole::Spill
            && !manual_entry
            && !state.entered.contains(&node)
            && state.spills.get(formula).is_some();
    }
    let own = role != ArrayRole::Cell
        || cells.spill_anchor_read.is_some()
        || cells.prior_blank_read.is_some();
    cells.lines = Some((&shared.progress.lines, own));
    let catalog = SnapshotCatalog::traced(inputs, &name_reads);
    let silent = observer.is_silent();
    let observer = RefCell::new(observer);
    let (outcome, stopped) = {
        let mut observed = Observed {
            observer: &observer,
            silent,
            formula,
            cells: &mut cells,
            footprint: &footprint,
            facts: &facts,
            value_reads: &value_reads,
            blanks: &blanks,
            read_past: &local.read_past,
            stopped: None,
        };
        let instrument: &mut dyn EvaluationObserver = &mut Instrument {
            observer: &observer,
            silent,
            formula,
            calculation: &calculation,
            footprint: &footprint,
            uncomputed: &uncomputed,
            kept_read: &local.kept_read,
        };
        let (outcome, cached_stopped) = {
            let mut observation_cells = observation_pin.as_ref().map(|pin| {
                let mut view = pin.view(state, shared.workbook_facts);
                view.caller = (!shared.iterates.is_some_and(|sweep| sweep.contains(node)))
                    .then_some(node);
                WorkbookReader::new(view, &observation_uncomputed)
            });
            let mut cached_observed = observation_cells.as_mut().map(|cells| Observed {
                observer: &observer,
                silent,
                formula,
                cells,
                footprint: &observation_footprint,
                facts: &observation_facts,
                value_reads: &observation_reads,
                blanks: &observation_blanks,
                read_past: &local.read_past,
                stopped: None,
            });
            let mut host =
                WorkbookReader::new(view, &uncomputed).with_iterative_reads(iteration_watch);
            // Excel 20625 (dc-mlhgn). A grid edge, an authored cell or
            // another spill can block a reference independently of its
            // source. Reading that source first can make a circular wait.
            // Only a definite blockage settles placement at this point.
            let blocked = |source: GridArea| {
                let shape = calc_value::ArrayShape {
                    rows: source.row_count() as usize,
                    cols: source.column_count() as usize,
                };
                let (extent, placement) = spill_placement(view, shared.placing(), node, formula, shape);
                match placement {
                    Collision::Free => {
                        // The owner can confirm all or part of its existing
                        // spill before reading the values. A pending input
                        // to the range expression itself prevents this.
                        if uncomputed.get().is_none()
                            && state.spills.get(formula).is_some_and(|spill| spill.area().contains(extent.last()))
                        {
                            local.reference_wait.set(ReferenceWait::Source(extent));
                        }
                        false
                    }
                    Collision::Blocked => {
                        local.blocked_reference.set(Some((extent, source)));
                        true
                    }
                    Collision::Waits { on, cell } if local.boundary_read.get().is_none() => {
                        if uncomputed.get().is_none() {
                            local.reference_wait.set(ReferenceWait::Placement);
                            uncomputed.set(Some((cell, on)));
                        }
                        true
                    }
                    _ => false,
                }
            };
            let mut services = FormulaEvaluationContext::new(
                calculation.mode(),
                &mut observed,
                shared.environment,
                Some(&mut host),
                calc_fml::ReadRequest::DEPENDENCY,
            )
            .with_catalog(&catalog)
            .with_random(&mut random)
            .with_user_function_effects(&mut user_effects)
            .observed_by(instrument)
            .placed_in_cell();
            if role == ArrayRole::Spill && shared.kept.is_some() && shared.range_refused.is_empty()
                && !instance.plan().has_user_calls()
            {
                services = services.with_reference_spill_check(&blocked);
            }
            // The formula's sheet has the Lotus evaluation option (sheetPr transitionEvaluation).
            if inputs
                .sheets()
                .iter()
                .any(|entry| entry.id() == instance.anchor().cell().sheet() && entry.lotus_evaluation())
            {
                services = services.with_lotus_evaluation();
            }
            match role {
                ArrayRole::LegacyCell => services = services.filling(1, 1),
                ArrayRole::LegacyFill(area) => {
                    services = services.filling(area.row_count(), area.column_count());
                }
                ArrayRole::Cell | ArrayRole::Spill => {}
            }
            if let Some(week) = week.as_mut() {
                services = services.with_week_state(week);
            }
            if let Some(inputs) = shared.external_inputs {
                services = services.with_external_inputs(inputs);
            }
            if let Some(functions) = functions {
                services = services.with_functions(functions);
            }
            if let Some(references) = reference_view.as_deref() {
                services = services.with_reference_handles(references);
            }
            if let Some(connector) = rtd_connector.as_deref() {
                services = services.with_rtd_connector(connector);
            }
            if let Some(view) = shared.user_view {
                services = services.with_user_view(view);
            }
            if let Some(invocation) = invocation {
                services = services.with_invocation(invocation);
            }
            if let Some(cached) = cached_observed.as_mut() {
                services = services.with_observation_reader(cached);
            }
            let step = activation.advance(
                &mut services,
                if local.quantum == 0 {
                    usize::MAX
                } else {
                    local.quantum
                },
            );
            drop(services);
            (
                step,
                cached_observed.as_ref().and_then(|reader| reader.stopped),
            )
        };
        (outcome, observed.stopped.or(cached_stopped))
    };
    let unresolved_links = instance.plan().external_references().iter().any(|operand| {
        let number = match &operand.book {
            calc_fml::reference::ExternalBookRef::Number(number) => Some(*number),
            calc_fml::reference::ExternalBookRef::File(name) => {
                inputs.definitions().external_book_named(name)
            }
        };
        number.is_none_or(|number| !shared.linked_workbooks.contains_key(&number))
    });
    let external_cache = unresolved_links || cells.read_external_links();
    local.read_batch = cells.into_batch();
    local.iteration_reads = iteration_reads.into_inner();
    local.external_cache |= external_cache;
    let calculation = if local.external_cache {
        calculation.with_external_links()
    } else {
        calculation
    };
    local.effects = user_effects;
    local.observation_reads = observation_reads.into_inner();
    local.name_reads = name_reads.into_inner();
    local.fact_reads = facts.into_inner();
    local.value_reads = value_reads.into_inner();
    local.blank_reads = blanks.into_inner();
    let kept_read = local.kept_read.get();
    if let Some(area) = stopped {
        return Err(RecalcFailure::ReadFailed { formula, area });
    }
    if local.boundary_read.get() == Some(crate::read::iterative_range_denial()) {
        return Ok(Attempt::RangeRefused);
    }
    // With iteration off, a formula that read one a circular reference left uncalculated is not
    // calculated either (dc-10y).
    if kept_read {
        return Ok(Attempt::Kept);
    }
    if local.boundary_read.get().is_none()
        && let Some((cell, on)) = uncomputed.get().or(local.semantic_prerequisite)
    {
        if let Some(reason) = local.effects.reevaluation() {
            if matches!(outcome, calc_fml::EvalStep::Suspended(_)) {
                if activation.pending_external().is_some() {
                    return Ok(Attempt::Done(refused_by(
                        &calculation,
                        NotModeled::Evaluation(EvalFault::NotModelled {
                            construct: "an async wait inside a provisional semantic evaluation",
                            owner: "dc-hsa5.4",
                        }),
                    )));
                }
                local.semantic_prerequisite = Some((cell, on));
                local.footprint = footprint.into_inner();
                local.activation = Some(activation);
                local.random = Some(random);
                local.week = week;
                return Ok(Attempt::Suspended);
            }
            let reason = match reason {
                calc_fml::UserReevaluationReason::XllUncalcedUnwind => {
                    ReevaluationReason::XllUncalcedUnwind
                }
                calc_fml::UserReevaluationReason::ProvisionalArguments => {
                    ReevaluationReason::ProvisionalArguments
                }
            };
            return Ok(Attempt::Reevaluate { on, cell, reason });
        }
        let named = instance
            .areas()
            .iter()
            .any(|area| area.is_ok_and(|area| area.contains(cell)))
            && state
                .node(node)
                .and_then(|record| record.prerequisites())
                .is_some_and(|placed| placed_holds(instance, placed, GridArea::cell(cell)));
        let formula_cell = matches!(inputs.cell(cell), Some(CellInput::Formula(_)));
        if named
            && formula_cell
            && !shared.overlapping
            && !shared.waits_on.contains_key(&on)
            && !shared.ready.contains(&on)
            && !shared.cyclic.contains(&on)
            && !shared.below.contains(&on)
            && shared.sought.is_none()
        {
            return Err(RecalcFailure::UnscheduledRead { formula, cell });
        }
        if matches!(outcome, calc_fml::EvalStep::Suspended(_)) {
            local.footprint = footprint.into_inner();
            local.activation = Some(activation);
            local.random = Some(random);
            local.week = week;
            return Ok(Attempt::Waits { on, cell });
        }
        if local.effects.calls() > 0 {
            return Ok(Attempt::Done(refused_by(
                &calculation,
                NotModeled::Evaluation(EvalFault::NotModelled {
                    construct: "an effectful callable requiring a dependency continuation",
                    owner: "dc-hsa5.4",
                }),
            )));
        }
        return Ok(Attempt::Waits { on, cell });
    }
    if local.effects.reevaluation().is_some() {
        return Ok(Attempt::Done(refused_by(
            &calculation,
            NotModeled::Evaluation(EvalFault::NotModelled {
                construct: "semantic reevaluation without an unresolved prerequisite",
                owner: "dc-hsa5.4",
            }),
        )));
    }
    let outcome = if matches!(outcome, calc_fml::EvalStep::Suspended(_))
        && let Some(cell) = activation.waiting_input()
    {
        // No admitted unresolved producer reached the wait branch above. A permanently
        // unavailable input cannot become runnable merely by scheduling another quantum.
        calc_fml::EvalStep::Complete(Err(EvalFault::MissingInput { cell }))
    } else {
        outcome
    };
    let outcome = match outcome {
        calc_fml::EvalStep::Suspended(_) => {
            local.footprint = footprint.into_inner();
            local.activation = Some(activation);
            local.random = Some(random);
            local.week = week;
            return Ok(
                if local
                    .activation
                    .as_ref()
                    .is_some_and(|a| a.pending_external().is_some())
                {
                    Attempt::AwaitExternal
                } else {
                    Attempt::Suspended
                },
            );
        }
        calc_fml::EvalStep::Complete(outcome) => {
            local.scratch = activation.into_scratch();
            // A WEEKNUM that read the fresh state before the same evaluation left a week start
            // depends on what earlier evaluations left (Excel keeps the state past a pass:
            // cell-context weeknum-pass, `=WEEKNUM(45000,30)&"|"&WEEKNUM(45000,2)` is #NUM! asked
            // alone and 12|12 after another case): not modelled.
            if week.as_ref().is_some_and(PassWeek::history_dependent) {
                Err(EvalFault::NotModelled {
                    construct: "a WEEKNUM that read the pass state before its own formula set one",
                    owner: "dc-b1l",
                })
            } else {
                outcome
            }
        }
    };
    let mut areas = footprint.into_inner();
    let dynamic = dynamic_prerequisites(state, node, instance, areas.areas());
    areas.clear();
    local.footprint = areas;
    #[cfg(debug_assertions)]
    if let Some((value, reads)) = direct {
        assert_eq!(outcome.as_ref(), Ok(&value), "the formula at {formula:?} over single cells");
        assert_eq!(outcome.as_ref().ok().and_then(CalcValue::as_number).map(f64::to_bits), value.as_number().map(f64::to_bits));
        assert!(outcome.as_ref().is_ok_and(CalcValue::is_plain) && dynamic.is_empty());
        let mut distinct = Vec::new();
        for read in &local.value_reads {
            if !distinct.contains(read) || local.cell_reads.is_none() {
                distinct.push(*read);
            }
        }
        assert_eq!(distinct, reads);
        assert!(local.fact_reads.is_empty() && local.blank_reads.is_empty() && local.name_reads.is_empty());
    }
    let value = match outcome {
        Ok(value) => value,
        Err(EvalFault::ReadContract(error)) => {
            return Err(RecalcFailure::ReadFailed {
                formula,
                area: error.area,
            });
        }
        Err(fault) => {
            return Ok(Attempt::Done(Done {
                result: FormulaResult::NotModeled {
                    refusal: NotModeled::Evaluation(fault),
                    calculation,
                },
                spill: None,
                blocked: None,
                dynamic,
            }));
        }
    };
    place_value(
        state,
        inputs,
        shared,
        local,
        node,
        formula,
        role,
        value,
        dynamic,
        calculation,
    )
}

/// The formulas that `node` follows from and that read a cell of its spill `extent`, its first one aside, with those
/// between them and `node`; none when `node` filled all of `extent` before.
fn read_back_through(state: &EngineState, node: NodeId, extent: GridArea) -> Vec<NodeId> {
    /// More formulas than this on the way are not looked through.
    const FEW: usize = 64;
    let Some(anchor) = state.node(node).map(|node| node.anchor()) else { return Vec::new() };
    if state.spills.get(anchor).is_some_and(|before| before.area().contains(extent.last())) {
        return Vec::new();
    }
    // Each formula with the place of the one that reads it.
    let mut seen = vec![(node, 0)];
    let mut through = Vec::new();
    let mut at = 0;
    while let Some(&(reader, _)) = seen.get(at) {
        let Some(record) = state.node(reader) else { return Vec::new() };
        // A spill also watches the cells beside its formula, without reading them.
        let own = state.spills.get(record.anchor()).map(|spill| spill.area());
        let watched = |read: &&Prerequisite| {
            matches!(read, Prerequisite::Area(area)
                if own.is_some_and(|own| spill::beside_anchor(own).any(|beside| beside == *area)))
        };
        let dynamic = record.dynamic_prerequisites().iter().filter(|read| !watched(read));
        for read in record.prerequisites().into_iter().flatten().chain(dynamic) {
            let area = match *read {
                Prerequisite::Cell(cell) => GridArea::cell(cell),
                Prerequisite::Area(area) => area,
                _ => continue,
            };
            if spill::beside_anchor(extent).any(|beside| beside.intersection(area).is_some()) {
                let mut on = at;
                while on != 0 && !through.contains(&seen[on].0) {
                    through.push(seen[on].0);
                    on = seen[on].1;
                }
            }
            for producer in crate::table_waits::formulas_in(state, area).take(FEW) {
                if !seen.iter().any(|(node, _)| *node == producer) {
                    seen.push((producer, at));
                }
            }
            if seen.len() > FEW {
                return Vec::new();
            }
        }
        at += 1;
    }
    through
}

/// The spill of `node` has grown over cells that it reads through other formulas. Excel gives it its new cells, and
/// these formulas keep what they gave before it. None of them is calculated again in this recalculation.
fn hold_way_back(state: &EngineState, inputs: &ModelRoot, work: &mut RecalcWork, node: NodeId, extent: GridArea) {
    let through = read_back_through(state, node, extent);
    if through.is_empty() {
        return;
    }
    work.held_through.insert(node);
    for node in through {
        if work.kept.contains(&node) || work.filled.get(node).is_some() || !work.held_through.insert(node) {
            continue;
        }
        let Some(FormulaResult::Calculated { value, .. }) = work.progress.staged(node) else {
            keep(state, inputs, work, node);
            continue;
        };
        let result = FormulaResult::Calculated {
            value: value.clone(),
            calculation: work.calculation.clone().with_circular_rule().with_evaluated_hold(),
        };
        let dynamic = state.node(node).map(|node| node.dynamic_prerequisites().to_vec()).unwrap_or_default();
        work.kept.insert(node);
        work.add_cyclic(state, [node]);
        stage(state, inputs, work, node, Done { result, spill: None, blocked: None, dynamic });
    }
}

/// Whether what keeps the formula at `anchor` from filling `extent` are formulas that do not read `anchor`.
fn only_other_formulas_block(state: &EngineState, inputs: &ModelRoot, anchor: CellKey, extent: GridArea) -> bool {
    let mut blocks = false;
    for (at, input) in inputs.cells(extent).into_iter().flatten().filter(|(at, _)| *at != anchor) {
        let reads = |node: &crate::state::FormulaNode| {
            node.prerequisites().into_iter().flatten().chain(node.dynamic_prerequisites()).any(|read| match read {
                Prerequisite::Cell(read) => *read == anchor,
                Prerequisite::Area(area) => area.contains(anchor),
                _ => false,
            })
        };
        if !matches!(input, CellInput::Formula(_)) || state.node_at(at).and_then(|node| state.node(node)).is_none_or(reads) {
            return false;
        }
        blocks = true;
    }
    blocks
}

/// The value of a formula that calculates only with single cells, each holding a plain value that is
/// there to be read, with its reads in `local`; `None`, and nothing left there, for any other formula.
/// First as one over ordinary numbers ([`calc_fml::FormulaInstance::over_ordinary_numbers`]), then
/// over any plain values ([`calc_fml::FormulaInstance::over_plain_values`]).
fn over_single_cells(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    local: &mut EvalLocal,
    node: NodeId,
) -> Option<CalcValue> {
    let Some(Binding::Placed(instance, ArrayRole::Cell)) = state.bindings.get(&node) else {
        return None;
    };
    let (numbers, plain) = (instance.plan().over_numbers(), instance.plan().over_plain());
    if !(numbers || plain)
        || shared.iterates.is_some()
        || !shared.range_refused.is_empty()
        || !state.pivot_results.cells.is_empty()
        || !state.pivot_results.issues.is_empty()
    {
        return None;
    }
    // What an earlier slice read has its spans already.
    let fresh = local.value_reads.is_empty();
    let mut scratch = std::mem::take(&mut local.scratch);
    let mut reads = SingleReads { state, shared, spans: std::mem::take(&mut local.value_reads), cells: fresh.then(Default::default) };
    let view = shared.view(state, inputs, local);
    let mode = shared.calculation.mode();
    let mut value = None;
    if numbers {
        value = instance.over_ordinary_numbers(mode, |at| {
            let (number, found) = view.plain_number(at)?;
            reads.add(at, found);
            Some(number)
        });
        if value.is_none() {
            reads.forget(fresh);
        }
    }
    if value.is_none() && plain && !inputs.sheet_by_id(instance.anchor().cell().sheet()).is_some_and(|sheet| sheet.lotus_evaluation()) {
        value = instance.over_plain_values(mode, shared.environment.as_ref(), &mut scratch, |at| {
            let (value, found) = view.plain_value(at)?;
            reads.add(at, found);
            Some(value)
        });
        if value.is_none() {
            reads.forget(fresh);
        }
    }
    let SingleReads { spans, cells, .. } = reads;
    local.scratch = scratch;
    local.value_reads = spans;
    local.cell_reads = cells.filter(|_| value.is_some());
    value
}

/// The cells [`over_single_cells`] reads: with one set of versions for all, or, once one of them needs
/// its own, a span for each.
struct SingleReads<'a> {
    state: &'a EngineState,
    shared: &'a EvalShared<'a>,
    spans: Vec<(calc_fml::ReadRequest, GridArea)>,
    cells: Option<crate::contract::CellReads>,
}

impl SingleReads<'_> {
    fn add(&mut self, at: CellKey, found: Option<(NodeId, &FormulaResult)>) {
        // Where the evaluation that is compared with this one counts its reads, they count once.
        #[cfg(not(debug_assertions))]
        crate::work_count::add(|work| work.cell_reads += 1);
        #[cfg(all(feature = "growth-counts", not(debug_assertions)))]
        crate::work_count::visit(1);
        if let Some(cells) = &mut self.cells
            && cells.add(self.state, self.shared.progress, Some(self.shared.requirements), at, found)
        {
            return;
        }
        // One needs a span, so all get one.
        let earlier = self.cells.take().map(|cells| cells.cells).unwrap_or_default();
        let all = earlier.iter().copied().filter(|earlier| *earlier != at).chain([at]);
        self.spans.extend(all.map(|at| (calc_fml::ReadRequest::DEPENDENCY, GridArea::cell(at))));
    }

    /// Forgets the reads of a formula that has to be evaluated in another way.
    fn forget(&mut self, fresh: bool) {
        self.spans.clear();
        self.cells = fresh.then(Default::default);
    }
}

fn precision_refusal(construct: &'static str) -> NotModeled {
    NotModeled::Evaluation(EvalFault::NotModelled {
        construct,
        owner: "dc-oxh8w.64",
    })
}

/// The result of a formula at `formula` that gave one value for its own cell.
fn one_value(shared: &EvalShared<'_>, formula: CellKey, value: CalcValue, calculation: Calculation) -> FormulaResult {
    match NotModeled::publishable(value).and_then(|value| shared.round_cell_result(formula, value)) {
        Ok(value) => FormulaResult::Calculated { value, calculation },
        Err(refusal) => FormulaResult::NotModeled { refusal, calculation },
    }
}

fn place_value(
    state: &EngineState,
    inputs: &ModelRoot,
    shared: &EvalShared<'_>,
    local: &mut EvalLocal,
    node: NodeId,
    formula: CellKey,
    role: ArrayRole,
    value: CalcValue,
    mut dynamic: Vec<Prerequisite>,
    calculation: Calculation,
) -> Result<Attempt, RecalcFailure> {
    // One value in one cell, as most formulas give: it fills nothing and nothing can be in its way.
    if role == ArrayRole::Cell
        && !local.prior_blank_read.get()
        && !local.spill_anchor_read.get()
        && local.blocked_reference.get().is_none()
        && value.as_array().is_none()
        && value.callable_value().is_none()
    {
        let result = one_value(shared, formula, value, calculation);
        return Ok(Attempt::Done(Done { result, spill: None, blocked: None, dynamic }));
    }
    if !shared.range_refused.is_empty()
        && role == ArrayRole::Spill
        && value.callable_value().is_none()
        && value
            .as_array()
            .is_some_and(|array| !array.is_boxed() && array.cell_count() > 1)
    {
        // Refuse the attempted extent before collision handling, including an
        // unknown outside array whose children overlap this new spill.
        return Err(mixed_range_spill_failure());
    }
    let holds = if shared.overlapping {
        // Which of two arrays gets a cell both would fill must not depend on which call returns first.
        shared.place_now != Some(node)
            && value
                .as_array()
                .is_some_and(|array| !array.is_boxed() && array.cell_count() > 1)
    } else {
        shared.parallel_scheduling && parallel_limit(state, node).is_some()
    };
    if holds && matches!(role, ArrayRole::Spill) {
        let rank = shared
            .places
            .get(&node)
            .map_or(usize::MAX, |place| place.rank);
        let earlier = shared
            .places
            .iter()
            .filter(|(other, place)| {
                place.rank < rank
                    && shared.progress.is_scheduled(**other)
                    && !shared.progress.is_evaluated(**other)
                    && !shared.waits_on.contains_key(other)
                    && matches!(
                        state.bindings.get(other),
                        Some(Binding::Placed(
                            _,
                            ArrayRole::Spill | ArrayRole::LegacyFill(_)
                        ))
                    )
            })
            .min_by_key(|(_, place)| place.rank)
            .map(|(other, _)| *other);
        if earlier.is_some() {
            // This is an output reservation, not a formula read dependency.
            // It consumes no native pool slot and must not create a wait edge.
            local.placement = Some((value, dynamic, calculation));
            return Ok(Attempt::Suspended);
        }
    }
    // Excel 20625 (dc-mlhgn), and under Automatic calculation too (20729, engine cases ms-spillturn-break, -persist
    // and -address). On a workbook calculation a value
    // read of the previous spill closes a cycle before the new result can
    // replace it, even if the new result is scalar or would be blocked.
    // A final reference can reach the placement check without reading
    // its source. Its selected area still identifies this dependency.
    let reads_values = |extent| {
        local.value_reads.iter().any(|(request, area)| {
            request.facets == calc_fml::ObservableFacets::Value
                && crate::read::areas_meet(*area, extent)
        })
    };
    let blocked_reference = local.blocked_reference.take();
    if role == ArrayRole::Spill
        && shared.kept.is_some()
        && !state.entered.contains(&node)
        && let Some(previous) = state.spills.get(formula)
        && shared.whole_workbook()
        && matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _))
            if !instance.plan().has_user_calls())
        && (local.spill_anchor_read.get()
            || reads_values(previous.area())
            || blocked_reference
                .is_some_and(|(_, source)| crate::read::areas_meet(source, previous.area())))
        // An entry into one of its cells ended the spill (ms-spillturn-break, -persist).
        && !(shared.automatic_workbook()
            && spill::stands_in(state, inputs, formula, previous.area(), |_| false))
    {
        return Ok(Attempt::Waits {
            on: node,
            cell: formula,
        });
    }
    // Without Manual calculation a reference that holds its own cell is on a circle before anything looks at
    // the formulas in its way (Excel 20729, spill-own-source sheet Row), unless one of them reads this formula
    // (Excel 20625, dc-mlhgn).
    if role == ArrayRole::Spill
        && shared.kept.is_some()
        && shared.automatic_workbook()
        && blocked_reference.is_some_and(|(extent, source)| {
            source.contains(formula) && only_other_formulas_block(state, inputs, formula, extent)
        })
    {
        return Ok(Attempt::Waits {
            on: node,
            cell: formula,
        });
    }
    let placement = match blocked_reference {
        Some((extent, _)) => Ok(SpillOutcome::Blocked { extent }),
        None => array_outcome(
            shared.view(state, inputs, local),
            shared.placing(),
            node,
            formula,
            role,
            value.clone(),
        ),
    };
    let outcome = match placement {
        Ok(outcome) => outcome,
        Err(Placed::Waits { on, cell }) => {
            local.placement = Some((value, dynamic, calculation));
            return Ok(Attempt::Waits { on, cell });
        }
        Err(Placed::Refused(refusal)) => {
            return Ok(Attempt::Done(Done {
                result: FormulaResult::NotModeled {
                    refusal,
                    calculation,
                },
                spill: None,
                blocked: None,
                dynamic,
            }));
        }
    };
    // Excel 20625 (dc-mlhgn). Manual entry uses the provisional zero even
    // for a scalar. Later commands that meet the cycle keep the entry
    // result. On initial placement a definite obstruction takes precedence.
    let mut evaluated_hold = local.prior_blank_read.get();
    if shared.kept.is_some()
        && !matches!(outcome, SpillOutcome::Blocked { .. })
        && (local.spill_anchor_read.get() || matches!(outcome, SpillOutcome::Fills(_)))
    {
        let entered = state.entered.contains(&node);
        let manual_entry = shared.manual_entry(state, node);
        let was_held = !entered
            && matches!(state.result_of(node, formula), Some(FormulaResult::Calculated { calculation, .. })
                if calculation.held_by_circular_rule());
        // Future children were blank at entry. Placement tells us which
        // value reads overlap the result. Shape and formula facts do not
        // read those values.
        let reads_child = || {
            let SpillOutcome::Fills(spill) = &outcome else {
                return false;
            };
            matches!(state.bindings.get(&node), Some(Binding::Placed(instance, ArrayRole::Spill))
                if !instance.plan().has_user_calls())
                && reads_values(spill.area())
        };
        // A nonvolatile formula can finish once against the blanks it
        // covers for the first time. A volatile spill goes through sizing
        // again before its readers use the new values.
        // The same goes for a spill whose way was just cleared (Excel 20729, spill-own-source-readers): its
        // readers keep the #SPILL! they had.
        let freed = !entered && !was_held && state.blocked_spills.contains_key(&formula);
        let expanding = !entered
            && !local.spill_anchor_read.get()
            && !was_held
            && shared.workbook_facts.and_then(|facts| facts.calculation_mode()).is_some()
            && !state.volatile.contains(&node)
            && matches!(state.result_of(node, formula), Some(FormulaResult::Calculated { .. }));
        let anchor_read = local.spill_anchor_read.get();
        // The same when it is another formula on its way that reads the cells it now fills (ms-spillturn-via,
        // -helper).
        let reads_through = || {
            expanding && matches!(&outcome, SpillOutcome::Fills(spill)
                if !read_back_through(state, node, spill.area()).is_empty())
        };
        if anchor_read || (entered || was_held || expanding || freed) && reads_child() || reads_through() {
            // Under Automatic calculation too, a formula entered beside a source that its result then covers
            // finishes once and holds from there on. One entered within its source is on a circle at once (Excel
            // 16.0.20729, engine cases gc-fringe-* and gc-footprint-*).
            if manual_entry || expanding || (entered || freed) && !anchor_read {
                evaluated_hold = true;
            } else {
                return Ok(Attempt::Waits {
                    on: node,
                    cell: formula,
                });
            }
        }
    }
    if let Some(extent) = outcome.extent() {
        for beside in spill::beside_anchor(extent) {
            let prerequisite = Prerequisite::Area(beside);
            if !dynamic.contains(&prerequisite) {
                dynamic.push(prerequisite);
            }
        }
    }
    let blocked = match &outcome {
        SpillOutcome::Blocked { extent } => Some(*extent),
        _ => None,
    };
    // Under precision as displayed each cell of a spill holds what its own format shows (dc-v3ikr.45).
    let outcome = match outcome {
        SpillOutcome::Fills(spill) if shared.uses_displayed_precision() => spill
            .rounded(|at, value| shared.round_cell_result(at, value))
            .map(SpillOutcome::Fills),
        outcome => Ok(outcome),
    };
    let (published, spill) = match outcome {
        Ok(outcome) => (
            outcome
                .publishable_value()
                .and_then(|value| shared.round_cell_result(formula, value)),
            match outcome {
                SpillOutcome::Fills(spill) => Some(spill),
                SpillOutcome::Scalar(_) | SpillOutcome::Blocked { .. } => None,
            },
        ),
        Err(refusal) => (Err(refusal), None),
    };
    let result = match published {
        Ok(value) => FormulaResult::Calculated {
            value,
            calculation: if evaluated_hold {
                calculation.with_evaluated_hold()
            } else {
                calculation
            },
        },
        Err(refusal) => {
            return Ok(Attempt::Done(Done {
                result: FormulaResult::NotModeled {
                    refusal,
                    calculation,
                },
                spill: None,
                blocked: None,
                dynamic,
            }));
        }
    };
    let done = Done {
        result,
        spill,
        blocked,
        dynamic,
    };
    Ok(if evaluated_hold {
        Attempt::EvaluatedHold(done)
    } else {
        Attempt::Done(done)
    })
}

/// The areas an evaluation read, each once, in the order they were first read (dc-hsa5.19, D6).
///
/// A user function that reads cell by cell, a loop that reads one cell again and again, and an
/// evaluation that waits and runs a kernel again all read the same areas many times over. The
/// footprint keeps one entry per distinct area, so its size is bounded by the areas read rather
/// than the number of reads, and turning it into prerequisites takes time linear in that size.
///
/// A part of the range asked for just before is no area of its own: a conditional function that meets a
/// cell not worked out yet goes on with parts of the range, and what a formula depends on must not tell in
/// which order its cells were worked out.
#[derive(Debug, Default)]
pub(crate) struct Footprint {
    areas: Distinct<GridArea>,
    /// The last range of several cells that was asked for.
    range: Option<GridArea>,
}

impl Footprint {
    pub(crate) fn push(&mut self, area: GridArea) {
        if self.range.is_some_and(|range| range.contains(area.first()) && range.contains(area.last())) {
            return;
        }
        if area.cell_count() > 1 {
            self.range = Some(area);
        }
        self.areas.push(area);
    }

    pub(crate) fn areas(&self) -> &[GridArea] {
        &self.areas.items
    }

    pub(crate) fn clear(&mut self) {
        self.areas.clear();
        self.range = None;
    }
}

/// Distinct items in the order they came. Most formulas read a few areas, which are compared one by
/// one; only a longer list is also kept in a set.
#[derive(Debug)]
struct Distinct<T> {
    items: Vec<T>,
    /// The items, once there are more than [`Self::FEW`]; empty until then.
    seen: HashSet<T>,
}

impl<T> Default for Distinct<T> {
    fn default() -> Self {
        Self { items: Vec::new(), seen: HashSet::new() }
    }
}

impl<T: Copy + Eq + std::hash::Hash> Distinct<T> {
    const FEW: usize = 8;

    /// Adds `item` unless it is there already; whether it was added.
    fn push(&mut self, item: T) -> bool {
        let new = if self.items.len() <= Self::FEW {
            !self.items.contains(&item)
        } else {
            if self.seen.is_empty() {
                self.seen.extend(self.items.iter().copied());
            }
            self.seen.insert(item)
        };
        if new {
            self.items.push(item);
        }
        new
    }

    /// Empties it. The room a formula with very many reads took is given back, as each formula
    /// after it would clear it again.
    fn clear(&mut self) {
        self.items.clear();
        if !self.seen.is_empty() {
            self.seen = HashSet::new();
        }
    }
}

/// Whether the graph's edges from the placed references of a formula, its prerequisites `placed`, bring it every
/// change in `area`.
///
/// A reference the formula takes only its own row of (`Sales[@Qty]`) has that row alone as its edge
/// ([`prerequisites`]), so its whole column says nothing: `SUM(B2:Sales[@Qty])` reads the cells in between too.
fn placed_holds(instance: &FormulaInstance, placed: &[Prerequisite], area: GridArea) -> bool {
    if placed.iter().any(|prerequisite| prerequisite.contains_area(area)) {
        return true;
    }
    let mut held = instance.areas().iter().enumerate().filter(|(_, placed)| {
        placed.is_ok_and(|placed| placed.contains(area.first()) && placed.contains(area.last()))
    });
    let Some((first, _)) = held.next() else { return false };
    let own_row = instance.plan().own_row_references();
    !own_row.contains(&first) || held.any(|(index, _)| !own_row.contains(&index))
}

/// The areas an evaluation read that none of the formula's placed references holds, each once,
/// as prerequisites.
fn dynamic_prerequisites(
    state: &EngineState,
    node: NodeId,
    instance: &FormulaInstance,
    footprint: &[GridArea],
) -> Vec<Prerequisite> {
    let placed = state
        .node(node)
        .and_then(|record| record.prerequisites())
        .unwrap_or(&[]);
    let mut out: Vec<Prerequisite> = Vec::new();
    let mut found: HashSet<Prerequisite> = HashSet::new();
    for &area in footprint {
        let prerequisite = area_prerequisite(area);
        if !placed_holds(instance, placed, area) && found.insert(prerequisite) {
            out.push(prerequisite);
        }
    }
    out
}

/// Why an array result could not be placed.
enum Placed {
    /// A cell of the area it would fill may be filled by `on`'s spill, which this recalculation
    /// has yet to evaluate.
    Waits { on: NodeId, cell: CellKey },
    /// The result is refused.
    Refused(NotModeled),
}

/// What the result `value` of the formula at `anchor` shows and fills, by its role.
fn array_outcome(
    view: RecalcView<'_>,
    placing: Placing<'_>,
    node: NodeId,
    anchor: CellKey,
    role: ArrayRole,
    value: CalcValue,
) -> Result<SpillOutcome, Placed> {
    let array = value
        .as_array()
        .filter(|_| value.callable_value().is_none())
        .cloned();
    // A boxed array (dc-h9u: INDEX of a GROUPBY result's cell) shows its first element and spills
    // nothing (Excel 16.0.20527: `=INDEX(GROUPBY(k,v,LAMBDA(x,x)),1,2)` shows the group's first
    // value).
    if let Some(boxed) = array.as_ref().filter(|array| array.is_boxed()) {
        return Ok(SpillOutcome::Scalar(shown(
            boxed.get(0, 0).expect("a non-empty array"),
        )));
    }
    match role {
        ArrayRole::Cell => Ok(SpillOutcome::Scalar(value)),
        ArrayRole::LegacyCell => Ok(SpillOutcome::Scalar(match &array {
            Some(array) => shown(array.get(0, 0).expect("a non-empty array")),
            None => value,
        })),
        ArrayRole::LegacyFill(area) => spill::fill_of(area, &value).map(SpillOutcome::Fills).map_err(Placed::Refused),
        ArrayRole::Spill => {
            let Some(array) = array else {
                return Ok(SpillOutcome::Scalar(value));
            };
            if array.cell_count() == 1 {
                return Ok(SpillOutcome::Scalar(shown(
                    array.get(0, 0).expect("a non-empty array"),
                )));
            }
            let (extent, placement) = spill_placement(view, placing, node, anchor, array.shape());
            match placement {
                Collision::Free => Ok(SpillOutcome::Fills(spill::spill_of(extent, &array))),
                Collision::Blocked => Ok(SpillOutcome::Blocked { extent }),
                Collision::Waits { on, cell } => Err(Placed::Waits { on, cell }),
                Collision::Unknown => Err(Placed::Refused(NotModeled::Evaluation(
                    EvalFault::NotModelled {
                        construct: "a spill over the file's area of another array formula whose result is not calculated",
                        owner: "dc-b1l",
                    },
                ))),
            }
        }
    }
}

/// A value as a cell shows it ([`spill::shown`]).
fn shown(value: &CalcValue) -> CalcValue {
    spill::shown(value)
}

/// Whether a spill over `extent` from `anchor` collides.
enum Collision {
    Free,
    Blocked,
    Waits { on: NodeId, cell: CellKey },
    Unknown,
}

/// The attempted extent is clipped to the grid even for a blocked spill.
fn spill_placement(
    view: RecalcView<'_>,
    placing: Placing<'_>,
    node: NodeId,
    anchor: CellKey,
    shape: calc_value::ArrayShape,
) -> (GridArea, Collision) {
    crate::work_count::add(|work| work.placement_checks += 1);
    let (extent, fits) = spill::extent_of(anchor, shape);
    let placement = if fits {
        collision(view, placing, node, anchor, extent)
    } else {
        Collision::Blocked
    };
    (extent, placement)
}

/// Whether the spill of `node`, anchored at `anchor`, may fill `extent`: a merged cell of it, or a
/// cell other than the anchor that holds an input or is unloaded, blocks it, and so does another anchor's
/// spill or legacy array area in place (staged, or published for an anchor this recalculation does not
/// calculate). A pending spill owner makes placement wait until its current extent is
/// known. The file area of a dynamic array formula whose result is unavailable leaves
/// placement unknown.
fn collision(
    view: RecalcView<'_>,
    placing: Placing<'_>,
    node: NodeId,
    anchor: CellKey,
    extent: GridArea,
) -> Collision {
    let inputs = view.inputs;
    if spill::stands_in(view.state, inputs, anchor, extent, |_| false) {
        return Collision::Blocked;
    }
    // Whether the cells `owner` fills now, `published` unless this recalculation already gave it others, are
    // among those wanted: what a formula that no longer waits for `owner` goes by.
    let in_place = |owner: NodeId, published: GridArea| {
        let fills = match view.progress.staged(owner) {
            Some(_) => view.progress.footprints().get(owner),
            None => Some(published),
        };
        fills.is_some_and(|fills| fills.intersection(extent).is_some())
    };
    let settled = placing.settled.contains(&node);
    let definitions = inputs.definitions();
    if view
        .spills
        .meeting(extent)
        .iter()
        .any(|spill| spill.anchor() != anchor)
    {
        return Collision::Blocked;
    }
    for spill in view.state.spills.meeting(extent) {
        let other = spill.anchor();
        let Some(owner) = view.state.node_at(other).filter(|owner| *owner != node) else {
            continue;
        };
        match view.shape_standing(owner, other) {
            // An old array formula blocks below, by its definition; without one the cells it filled are free.
            NodeStanding::Pending if spill.is_fixed() => {}
            NodeStanding::Pending if settled => {
                if in_place(owner, spill.area()) {
                    return Collision::Blocked;
                }
            }
            NodeStanding::Pending => {
                // A reference waiting only for its source values may
                // already have released part of its former spill.
                if let Some(Wait { reference: ReferenceWait::Source(current), .. }) = placing.waits_on.get(&owner)
                {
                    if current.intersection(extent).is_some() {
                        return Collision::Blocked;
                    }
                    continue;
                }
                return Collision::Waits {
                    on: owner,
                    cell: other,
                };
            }
            NodeStanding::Staged(_) => {}
            NodeStanding::Published(_) => return Collision::Blocked,
        }
    }
    for array in definitions.arrays_meeting(extent) {
        let other = array.anchor();
        if other == anchor {
            continue;
        }
        let Some(owner) = view.state.node_at(other) else {
            continue;
        };
        // An old array formula has its cells for good, calculated or not. Its first cell can still hold the
        // result of the formula that stood there before.
        if array.kind() == ArrayKind::Legacy {
            return Collision::Blocked;
        }
        // The area a file gives a dynamic array counts until the array is first calculated. After that
        // the engine's own spills say where it is: waiting for it here made two spills that each want a
        // cell of the other wait for each other, as if circular (engine case gc-unblock-shrink).
        if view.state.result(other).is_some_and(|result| result.calculated().is_some()) {
            continue;
        }
        match view.shape_standing(owner, other) {
            NodeStanding::Pending if settled => {
                if in_place(owner, array.area()) {
                    return Collision::Blocked;
                }
            }
            NodeStanding::Pending => {
                return Collision::Waits {
                    on: owner,
                    cell: other,
                };
            }
            NodeStanding::Staged(result) | NodeStanding::Published(Some(result))
                if result.calculated().is_some() => {}
            // It is not calculated now, so it stands where the file has it.
            NodeStanding::Published(Some(FormulaResult::FileCached(_))) => return Collision::Blocked,
            _ => return Collision::Unknown,
        }
    }
    Collision::Free
}

impl RecalcWork {
    /// Iterate over the tokens that can receive asynchronous completions.
    pub fn pending_async(&self) -> impl Iterator<Item = &AsyncToken> {
        self.async_waits.values()
    }
    /// Whether work is waiting for an external completion, with nothing to calculate before it.
    pub fn is_waiting_external(&self) -> bool {
        !self.async_waits.is_empty() && self.external_idle
    }
    /// Whether other cells may calculate while a call waits. A later wave and a standing cycle
    /// calculate in sequence, which a waiting call stops.
    fn can_overlap_async(&self) -> bool {
        self.overlap_scheduling && self.waves == 0 && self.cyclic.is_empty()
    }
    /// Validate the admitted target and every argument read before delivering to its existing
    /// activation. This executes no provider code and never starts a replacement evaluation.
    pub fn accept_async(
        &mut self,
        state: &EngineState,
        inputs: &ModelRoot,
        token: &AsyncToken,
        value: CalcValue,
    ) -> Result<(), AsyncRejection> {
        let node = token.target.node;
        let held = self
            .async_waits
            .get(&node)
            .ok_or(AsyncRejection::UnknownToken)?;
        if held != token {
            return Err(AsyncRejection::IdentityMismatch);
        }
        if self.failure.is_some()
            || !self.live_inputs_current(state)
            || self.generation != state.generation
            || self.revision != inputs.revision()
            || self.revision != state.revision()
            || token.invocation.pass.command != self.admission.command
        {
            return Err(AsyncRejection::Revoked);
        }
        if token.target.workbook != state.contract.workbook
            || token.target.formula_generation != state.contract.generation(node)
            || state
                .node(node)
                .is_none_or(|n| n.anchor() != token.target.locus)
        {
            return Err(AsyncRejection::TargetChanged);
        }
        if !self.callables_current(state)
            || self
                .functions
                .as_ref()
                .and_then(|f| f.resolve(token.provider))
                .is_none()
        {
            return Err(AsyncRejection::ProviderChanged);
        }
        if state.contract.requirement(node).required != token.required
            || self
                .requirements
                .get(&node)
                .map_or(1, |r| r.required)
                != token.required
        {
            return Err(AsyncRejection::RequirementsChanged);
        }
        let local = self
            .suspended
            .get_mut(&node)
            .ok_or(AsyncRejection::ContinuationUnavailable)?;
        if state.environment != self.environment.map(Into::into)
            || !reads_stand(state, inputs, &self.progress, &self.requirements, self.facts_version, node, local)
        {
            if self.overlapping {
                // Another cell changed what this call read while it waited (an array that grew over a
                // blank argument): the call is made again with the arguments as they are now.
                self.async_waits.remove(&node);
                self.external_idle = false;
                let own = self.suspended.remove(&node).expect("the waiting activation");
                let other = std::mem::replace(&mut self.local, own);
                record_reevaluation(state, self, node, ReevaluationReason::DependencyRepair);
                self.local = other;
                self.ready.push_front(node);
            }
            return Err(AsyncRejection::ArgumentsChanged);
        }
        // An asynchronous XLL answer of xltypeMissing is an empty value: Excel 16.0.20625.20142
        // (2026-12-01, calc-xll-fixture MyAsync with async-missing.enable) shows 0 in the cell, a
        // number, with the control run answering 2; it neither parks nor shows #VALUE! (dc-rs6q5).
        let value = if value.is_missing() {
            CalcValue::empty()
        } else {
            value
        };
        if !local
            .activation
            .as_mut()
            .is_some_and(|a| a.accept_external(token.runtime, token.request, value))
        {
            return Err(AsyncRejection::ContinuationUnavailable);
        }
        self.async_waits.remove(&node);
        self.external_idle = false;
        self.async_resumed.insert(node);
        self.ready.push_front(node);
        Ok(())
    }
}

#[cfg(test)]
mod footprint_tests {
    use super::*;
    use calc_value::IdAllocator;

    /// dc-hsa5.19 (Fable D6): reading cells one by one, again and again, files each distinct area
    /// once and in the order it was first read, so the footprint is bounded by the areas read and
    /// not by the number of reads.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_footprint_keeps_each_distinct_area_once_in_first_read_order() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        let cell = |row| GridArea::cell(CellKey::new(sheet, row, 1).unwrap());
        let column = GridArea::new(
            CellKey::new(sheet, 1, 1).unwrap(),
            CellKey::new(sheet, 3, 1).unwrap(),
        )
        .unwrap();
        let mut footprint = Footprint::default();
        for round in 0..100_000u32 {
            for row in [3, 1, 2] {
                footprint.push(cell(row));
            }
            if round % 1000 == 0 {
                footprint.push(column);
            }
        }
        assert_eq!(footprint.areas(), [cell(3), cell(1), cell(2), column]);
        footprint.clear();
        assert!(footprint.areas().is_empty());
        footprint.push(cell(2));
        assert_eq!(
            footprint.areas(),
            [cell(2)],
            "a cleared footprint files an area again"
        );
        // Parts of the range asked for just before, also when it was asked for earlier too.
        footprint.push(column);
        footprint.push(GridArea::new(cell(5).first(), cell(9).first()).unwrap());
        for area in [column, cell(1), cell(3), cell(6)] {
            footprint.push(area);
        }
        assert_eq!(footprint.areas(), [cell(2), column, GridArea::new(cell(5).first(), cell(9).first()).unwrap(), cell(6)]);
    }
}

/// The ordering of a graph with a cycle as it was before dc-h25d7.1: every shared read expanded
/// into an edge from each cell it covers to each of its readers, and each edge tested against all
/// the placed references of its reader. The grouped ordering is compared with it.
#[cfg(test)]
mod expanded_order {
    use super::*;

    pub(super) fn schedule(
        state: &EngineState,
        inputs: &ModelRoot,
        closure: &Closure,
        areas: &dyn Fn(NodeId) -> Vec<GridArea>,
    ) -> Scheduled {
        let acyclic = |order| Scheduled {
            order,
            cyclic: BTreeSet::new(),
            swept: BTreeSet::new(),
        };
        if let Ok(order) = order_map(state, &closure.to_map()) {
            return acyclic(order);
        }
        let readers_of = closure.to_map();
        // Keep only the edges a placed reference makes: a dynamic prerequisite may be stale
        // (it is what the last evaluation read), and a formula that reads a cell evaluated
        // later waits for it at evaluation.
        let placed: BTreeMap<NodeId, Vec<NodeId>> = readers_of
            .iter()
            .map(|(node, readers)| {
                let anchor = live_anchor(state, *node);
                let node_areas = areas(*node);
                let kept = readers
                    .iter()
                    .copied()
                    .filter(|reader| {
                        state
                            .node(*reader)
                            .and_then(|record| record.prerequisites())
                            .is_some_and(|placed| {
                                read_prerequisites(state, *reader, placed).iter().any(|prerequisite| {
                                    prerequisite.covers(anchor)
                                        || node_areas
                                            .iter()
                                            .any(|area| prerequisite.meets_area(*area))
                                })
                            })
                    })
                    .collect();
                (*node, kept)
            })
            .collect();
        match order_map(state, &placed) {
            Ok(order) => acyclic(order),
            Err(_) => expanded_order_with_cycles(
                state,
                inputs,
                &placed,
                inputs.definitions().iteration().enabled(),
            ),
        }
    }

    /// The same graph's temporary integer indices for Tarjan, used by initial
    /// ordering and by a dynamic edge that joins an existing cyclic component.
    fn indexed_readers(readers_of: &BTreeMap<NodeId, Vec<NodeId>>) -> (Vec<NodeId>, Vec<Vec<usize>>) {
        let nodes: Vec<NodeId> = readers_of.keys().copied().collect();
        let index_of: BTreeMap<NodeId, usize> =
            nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let edges: Vec<Vec<usize>> = nodes
            .iter()
            .map(|node| readers_of[node].iter().map(|r| index_of[r]).collect())
            .collect();
        (nodes, edges)
    }

    /// The nodes of `readers_of` with its cycles: each strongly connected component (found by an
    /// iterative Tarjan, ported from OxCalc's `cycle_groups`) in the order of the ready queue over
    /// the components, a component ready once every component it reads is ordered and the one whose
    /// first anchor comes first ordered next, its members in cell order; and the members of the
    /// components that are cycles (more than one node, or a node that reads itself).
    fn expanded_order_with_cycles(
        state: &EngineState,
        inputs: &ModelRoot,
        readers_of: &BTreeMap<NodeId, Vec<NodeId>>,
        iterating: bool,
    ) -> Scheduled {
        let (nodes, edges) = indexed_readers(readers_of);
        let component = expanded_tarjan(&edges);
        let count = component.iter().copied().max().map_or(0, |max| max + 1);
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (index, comp) in component.iter().enumerate() {
            members[*comp].push(index);
        }
        let mut cyclic = BTreeSet::new();
        for held in &members {
            let self_loop = held.len() == 1 && edges[held[0]].contains(&held[0]);
            if held.len() > 1 || self_loop {
                cyclic.extend(held.iter().map(|index| nodes[*index]));
            }
        }
        let mut readers: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
        let mut waiting = vec![0usize; count];
        for (from, targets) in edges.iter().enumerate() {
            for to in targets {
                let (a, b) = (component[from], component[*to]);
                if a != b && readers[a].insert(b) {
                    waiting[b] += 1;
                }
            }
        }
        let first_anchor = |comp: usize| {
            members[comp]
                .iter()
                .map(|index| live_anchor(state, nodes[*index]))
                .min()
                .expect("a component has a member")
        };
        let mut ready: BTreeSet<(CellKey, usize)> = (0..count)
            .filter(|comp| waiting[*comp] == 0)
            .map(|comp| (first_anchor(comp), comp))
            .collect();
        let mut order = Vec::with_capacity(nodes.len());
        while let Some((_, comp)) = ready.pop_first() {
            let mut held: Vec<NodeId> = members[comp].iter().map(|index| nodes[*index]).collect();
            if held.len() > 1 {
                sort_members(state, inputs, &mut held);
            }
            order.extend(held);
            for reader in &readers[comp] {
                waiting[*reader] -= 1;
                if waiting[*reader] == 0 {
                    ready.insert((first_anchor(*reader), *reader));
                }
            }
        }
        debug_assert_eq!(order.len(), nodes.len(), "the components form no cycle");
        if iterating {
            let (order, swept) = expanded_sweep(state, inputs, readers_of, &cyclic);
            return Scheduled { order, cyclic, swept };
        }
        Scheduled { order, cyclic, swept: BTreeSet::new() }
    }

    /// [`super::sweep_in_cell_order`], one formula at a time: the first cell whose precedents outside
    /// the sweep are done, those of the sweep only in their turn.
    fn expanded_sweep(
        state: &EngineState,
        inputs: &ModelRoot,
        readers_of: &BTreeMap<NodeId, Vec<NodeId>>,
        cyclic: &BTreeSet<NodeId>,
    ) -> (Vec<NodeId>, BTreeSet<NodeId>) {
        let mut below = cyclic.clone();
        loop {
            let more: Vec<NodeId> = readers_of
                .iter()
                .filter(|(node, _)| below.contains(node))
                .flat_map(|(_, readers)| readers.iter().copied())
                .filter(|reader| !below.contains(reader))
                .collect();
            if more.is_empty() {
                break;
            }
            below.extend(more);
        }
        let mut waits: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
        for (node, readers) in readers_of.iter().filter(|(node, _)| !below.contains(node)) {
            for reader in readers {
                waits.entry(*reader).or_default().insert(*node);
            }
        }
        let mut cells: Vec<NodeId> = readers_of.keys().copied().collect();
        sort_members(state, inputs, &mut cells);
        let mut order: Vec<NodeId> = Vec::new();
        let mut done = BTreeSet::new();
        while !cells.is_empty() {
            let turn = cells.iter().position(|node| below.contains(node));
            let next = (0..cells.len())
                .find(|at| {
                    (!below.contains(&cells[*at]) || Some(*at) == turn)
                        && waits.get(&cells[*at]).is_none_or(|waits| waits.is_subset(&done))
                })
                .expect("the formulas above the cycles form none");
            let node = cells.remove(next);
            done.insert(node);
            order.push(node);
        }
        (order, below.difference(cyclic).copied().collect())
    }

    /// The strongly connected component of each vertex of `edges` (vertex `i` reaches each of
    /// `edges[i]`), numbered from 0, by Tarjan's algorithm on an explicit stack.
    fn expanded_tarjan(edges: &[Vec<usize>]) -> Vec<usize> {
        const UNSEEN: usize = usize::MAX;
        let n = edges.len();
        let mut index = vec![UNSEEN; n];
        let mut low = vec![0usize; n];
        let mut on_stack = vec![false; n];
        let mut stack = Vec::new();
        let mut component = vec![UNSEEN; n];
        let mut next_index = 0;
        let mut next_component = 0;
        for root in 0..n {
            if index[root] != UNSEEN {
                continue;
            }
            // Each frame: a vertex and the position of its next edge.
            let mut frames: Vec<(usize, usize)> = vec![(root, 0)];
            index[root] = next_index;
            low[root] = next_index;
            next_index += 1;
            stack.push(root);
            on_stack[root] = true;
            while let Some(&mut (vertex, ref mut edge)) = frames.last_mut() {
                if let Some(&to) = edges[vertex].get(*edge) {
                    *edge += 1;
                    if index[to] == UNSEEN {
                        index[to] = next_index;
                        low[to] = next_index;
                        next_index += 1;
                        stack.push(to);
                        on_stack[to] = true;
                        frames.push((to, 0));
                    } else if on_stack[to] {
                        low[vertex] = low[vertex].min(index[to]);
                    }
                    continue;
                }
                frames.pop();
                if let Some(&(parent, _)) = frames.last() {
                    low[parent] = low[parent].min(low[vertex]);
                }
                if low[vertex] == index[vertex] {
                    loop {
                        let member = stack.pop().expect("the component's vertices are stacked");
                        on_stack[member] = false;
                        component[member] = next_component;
                        if member == vertex {
                            break;
                        }
                    }
                    next_component += 1;
                }
            }
        }
        component
    }

    /// The nodes of `readers_of` in the order of the ready queue, or the anchors of those a cycle
    /// leaves unordered: [`order`] over a closure given as a map, as the placed references alone give
    /// it when the dynamic prerequisites close a cycle.
    pub(super) fn order_map(
        state: &EngineState,
        readers_of: &BTreeMap<NodeId, Vec<NodeId>>,
    ) -> Result<Vec<NodeId>, Vec<CellKey>> {
        let mut waiting: BTreeMap<NodeId, usize> = readers_of.keys().map(|node| (*node, 0)).collect();
        for readers in readers_of.values() {
            for reader in readers {
                *waiting
                    .get_mut(reader)
                    .expect("a reader joined the closure") += 1;
            }
        }
        let mut ready: BTreeSet<(CellKey, NodeId)> = waiting
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(node, _)| (live_anchor(state, *node), *node))
            .collect();
        let mut order = Vec::with_capacity(readers_of.len());
        while let Some((_, node)) = ready.pop_first() {
            order.push(node);
            for &reader in &readers_of[&node] {
                let count = waiting
                    .get_mut(&reader)
                    .expect("a reader joined the closure");
                *count -= 1;
                if *count == 0 {
                    ready.insert((live_anchor(state, reader), reader));
                }
            }
        }
        if order.len() < readers_of.len() {
            let mut cells: Vec<CellKey> = waiting
                .iter()
                .filter(|(_, count)| **count > 0)
                .map(|(node, _)| live_anchor(state, *node))
                .collect();
            cells.sort();
            return Err(cells);
        }
        Ok(order)
    }
}

#[cfg(test)]
mod closure_tests {
    use super::expanded_order::order_map;
    use super::*;
    use calc_doc_model::{
        AuthoredRevision, CellInput, FiniteNumber, FormulaText, OpBatch, SheetEntry, SheetKey,
        SheetName, SheetVisibility, WorkbookOp,
    };
    use calc_value::IdAllocator;

    /// Choosing the next cell steps over the evaluated ones behind a cell whose call is out,
    /// without walking them again each time.
    #[test]
    fn evaluated_nodes_are_stepped_over_once() {
        let nodes: Vec<_> = (0..1000).map(|slot| NodeId::from_parts(slot, 0)).collect();
        let asked = Cell::new(0);
        let done = RefCell::new(BTreeSet::new());
        let mut passed = Passed::default();
        passed.enter(3, nodes.len());
        let open = |passed: &Passed, take: usize| -> Vec<NodeId> {
            passed
                .open_nodes(&nodes, 0, |node| {
                    asked.set(asked.get() + 1);
                    done.borrow().contains(&node)
                })
                .take(take)
                .collect()
        };
        // Node 0 waits for its call while the others are evaluated one by one.
        for turn in 1..1000 {
            assert_eq!(open(&passed, 2), [nodes[0], nodes[turn]]);
            done.borrow_mut().insert(nodes[turn]);
        }
        assert_eq!(open(&passed, 2), [nodes[0]]);
        assert!(asked.get() < 4000, "{} nodes asked about", asked.get());
        done.borrow_mut().insert(nodes[0]);
        assert!(open(&passed, 1).is_empty());
        // Another segment, or the same one with nodes opened again, starts anew.
        done.borrow_mut().remove(&nodes[500]);
        passed = Passed::default();
        passed.enter(3, nodes.len());
        assert_eq!(open(&passed, 2), [nodes[500]]);
    }

    fn sheet_entry(id: SheetId, key: u32, name: &str) -> SheetEntry {
        SheetEntry::new(
            id,
            SheetKey::new(key),
            SheetName::new(ExcelText::from_interop_assignment(name)).unwrap(),
            SheetVisibility::Visible,
        )
    }

    fn set(sheet: SheetId, row: u32, column: u32, input: CellInput) -> WorkbookOp {
        WorkbookOp::SetCell {
            at: CellKey::new(sheet, row, column).unwrap(),
            input,
        }
    }

    fn formula(text: &str) -> CellInput {
        CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap())
    }

    fn number(value: f64) -> CellInput {
        CellInput::Number(FiniteNumber::new(value).unwrap())
    }

    /// An installed scalar and the scheduler's publication record share one certificate.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn early_publication_shares_the_installed_certificate() {
        let sheet = SheetId::from_parts(0, 0);
        let at = CellKey::new(sheet, 1, 1).unwrap();
        let root = ModelRoot::with_cells(
            AuthoredRevision::new(0),
            vec![sheet_entry(sheet, 1, "Sheet1")],
            [(at, formula("1+2"))],
        )
        .unwrap();
        let mut state = EngineState::new(&root);
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        work.set_interest(&state, &root, &[GridArea::cell(at)]);
        step(
            &state,
            &root,
            &mut work,
            WorkBudget::evaluations(1),
            &mut crate::Unobserved,
        );
        assert!(publish_ready(&mut state, &root, &mut work).is_some());
        let node = state.node_at(at).unwrap();
        let published: &crate::contract::ResultStamp =
            work.early_published[&node].as_ref().unwrap();
        let installed = state.result(at).unwrap().stamp().unwrap();
        assert!(std::ptr::eq(published, installed), "publication copied the certificate");
        finish(&mut state, &root, work).unwrap();
        assert_eq!(
            state.result(at).unwrap().calculated().unwrap().0,
            &CalcValue::number(3.0),
        );
    }

    /// The closure as it was built before groups: every member's readers expanded
    /// ([`readers_into`]), the filter asked for each reader not yet a member, and the edges kept
    /// to members only. Its members, and each member's readers.
    fn expanded(
        state: &EngineState,
        inputs: &ModelRoot,
        roots: &BTreeSet<NodeId>,
        areas: &dyn Fn(NodeId) -> Vec<GridArea>,
        reach: Option<&dyn Fn(NodeId, NodeId) -> bool>,
    ) -> (BTreeSet<NodeId>, BTreeMap<NodeId, Vec<NodeId>>) {
        let mut members = roots.clone();
        let mut stack: Vec<NodeId> = roots.iter().copied().collect();
        let mut readers_of: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        while let Some(node) = stack.pop() {
            let mut found = Vec::new();
            readers_into(state, inputs, node, &areas(node), &mut found);
            for reader in &found {
                if !members.contains(reader) {
                    if reach.is_some_and(|reach| !reach(node, *reader)) {
                        continue;
                    }
                    members.insert(*reader);
                    stack.push(*reader);
                }
            }
            readers_of.insert(node, found);
        }
        for readers in readers_of.values_mut() {
            readers.retain(|reader| members.contains(reader));
        }
        (members, readers_of)
    }

    /// A workbook of shared reads of every kind: one rectangle read by every row, running totals
    /// (a rectangle each), whole columns and rows, a 3-D span, another sheet's reads, and, with
    /// `cyclic`, a cycle through a rectangle and a formula that reads a range holding itself.
    fn workbook(cyclic: bool) -> Arc<ModelRoot> {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let (one, two) = (ids.issue().unwrap(), ids.issue().unwrap());
        let mut operations = Vec::new();
        for row in 1..=30 {
            operations.push(set(one, row, 1, number(f64::from(row % 7))));
            operations.push(set(one, row, 2, formula(&format!("A{row}*2"))));
            operations.push(set(one, row, 3, formula(&format!("B{row}/SUM(B$1:B$30)"))));
            operations.push(set(one, row, 4, formula(&format!("SUMIF(A:A,A{row},B:B)"))));
            operations.push(set(one, row, 5, formula(&format!("SUM($C$1:C{row})"))));
            // Running totals of running totals, from further down, of two columns, and read twice.
            if row > 4 {
                operations.push(set(one, row, 11, formula(&format!("SUM(E$4:E{row})"))));
                operations.push(set(one, row, 12, formula(&format!("MAX(B$1:C{row})+SUM(B$1:B{row})"))));
                // Running totals whose second cell waits for more than the ones after it.
                let waits = if row == 5 { "M30+1".into() } else { format!("A{row}*2") };
                operations.push(set(one, row, 20, formula(&waits)));
                operations.push(set(one, row, 21, formula(&format!("SUM(T$4:T{row})"))));
                // Ranges that grow to the right, within a row and over several.
                for column in 14..=19u32 {
                    let end = char::from(b'A' + column as u8 - 2);
                    let text = format!("SUM($A{row}:{end}{row})+SUM($A{}:{end}{row})", row - 3);
                    operations.push(set(one, row, column, formula(&text)));
                }
                operations.push(set(one, row, 13, formula(&format!("SUM(K$4:L{})-SUM(E$4:E{row})", row - 1))));
            }
        }
        operations.push(set(one, 1, 6, formula("SUM(2:3)")));
        operations.push(set(one, 5, 7, formula("SUM(Sheet1:Sheet2!A1:B3)+F1")));
        operations.push(set(two, 1, 1, number(3.0)));
        operations.push(set(two, 1, 2, formula("Sheet1!C5*2")));
        operations.push(set(two, 1, 3, formula("SUM(Sheet1!B:B)+B1")));
        operations.push(set(two, 2, 3, formula("SUM(Sheet1!E1:E30)+Sheet1!G5")));
        if cyclic {
            operations.push(set(one, 1, 8, formula("H2+1")));
            operations.push(set(one, 2, 8, formula("H1+SUM(B1:B3)")));
            operations.push(set(one, 5, 9, formula("SUM(I1:I10)")));
            operations.push(set(one, 6, 9, formula("I5+1")));
        }
        ModelRoot::new(
            AuthoredRevision::new(0),
            vec![sheet_entry(one, 1, "Sheet1"), sheet_entry(two, 2, "Sheet2")],
        )
        .unwrap()
        .apply(&OpBatch {
            base: AuthoredRevision::new(0),
            operations,
        })
        .unwrap()
    }

    /// dc-1nbp.10: a closure that keeps shared reads as groups has the members, the readers
    /// (groups expanded) and the order of one that expands every member's readers, cycles
    /// included, and fewer entries.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_grouped_closure_keeps_the_members_readers_and_order_of_the_expanded_one() {
        for cyclic in [false, true] {
            let root = workbook(cyclic);
            let mut state = EngineState::new(&root);
            for calculated in [false, true] {
                if calculated {
                    let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
                    let mut observer = crate::read::Unobserved;
                    assert_eq!(
                        step(
                            &mut state,
                            &root,
                            &mut work,
                            WorkBudget::UNLIMITED,
                            &mut observer
                        ),
                        RecalcProgress::Complete
                    );
                    finish(&mut state, &root, work).unwrap();
                }
                let every: BTreeSet<NodeId> = state.by_anchor.values().copied().collect();
                let mut roots = vec![every.clone()];
                // One root per shared input, as an edit makes.
                roots.extend(every.iter().take(5).map(|node| BTreeSet::from([*node])));
                for roots in roots {
                    for published in [false, true] {
                        let areas = |node| {
                            if published {
                                published_areas(&state, &root, node)
                            } else {
                                invalidation_areas(&state, &root, node)
                            }
                        };
                        let grouped =
                            bounded_closure(&state, &root, &roots, None, &areas, None, None)
                                .unwrap();
                        let (members, readers_of) = expanded(&state, &root, &roots, &areas, None);
                        assert_eq!(grouped.members(), Vec::from_iter(members));
                        assert_eq!(grouped.to_map(), readers_of);
                        let anchor = |node| live_anchor(&state, node);
                        let ordered = order(&grouped, anchor, anchor);
                        assert_eq!(ordered, order_map(&state, &readers_of));
                        // Nodes are bound, and their edges filed, by the first recalculation.
                        if calculated {
                            assert!(cyclic || ordered.is_ok());
                            if roots == every {
                                assert_eq!(ordered.is_err(), cyclic);
                            }
                        }
                        if calculated && roots == every {
                            let edges: usize = readers_of.values().map(Vec::len).sum();
                            assert!(
                                grouped.entry_count() < edges,
                                "{} entries grouped, {edges} expanded",
                                grouped.entry_count(),
                            );
                        }
                    }
                }
            }
        }
    }

    /// dc-h25d7.6: n running totals, down a column or along a row, hold some entries for each, not one
    /// for every cell of every total, which is n * n / 2; an edit in the middle reaches those after it.
    /// dc-f4ueu.6: and so do the totals of what is left, `A5:A$400`, where it reaches those before it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_closure_of_running_totals_grows_with_their_number() {
        const ROWS: u32 = 400;
        for (down, left_over) in [(true, false), (false, false), (true, true), (false, true)] {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let sheet = ids.issue().unwrap();
            let mut operations = Vec::new();
            for row in 1..=ROWS {
                let letters = |column: u32| {
                    let letter = |at: u32| char::from(b'A' + at as u8);
                    let last = letter((column - 1) % 26);
                    if column > 26 { format!("{}{last}", letter((column - 27) / 26)) } else { last.to_string() }
                };
                let total = match (down, left_over) {
                    (true, false) => format!("SUM(A$1:A{row})"),
                    (false, false) => format!("SUM($A1:{}1)", letters(row)),
                    (true, true) => format!("SUM(A{row}:A${ROWS})"),
                    (false, true) => format!("SUM({}1:${}1)", letters(row), letters(ROWS)),
                };
                for (line, text) in [(1, format!("{row}*2")), (2, total)] {
                    let (row, column) = if down { (row, line) } else { (line, row) };
                    operations.push(set(sheet, row, column, formula(&text)));
                }
            }
            let base = AuthoredRevision::new(0);
            let root = ModelRoot::new(base, vec![sheet_entry(sheet, 1, "Sheet1")])
                .unwrap()
                .apply(&OpBatch { base, operations })
                .unwrap();
            let mut state = EngineState::new(&root);
            let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
            let done = step(&mut state, &root, &mut work, WorkBudget::UNLIMITED, &mut crate::read::Unobserved);
            assert_eq!(done, RecalcProgress::Complete);
            finish(&mut state, &root, work).unwrap();
            let at = |row, column| if down { CellKey::new(sheet, row, column) } else { CellKey::new(sheet, column, row) }.unwrap();
            assert_eq!(state.result(at(if left_over { 1 } else { ROWS }, 2)).unwrap().calculated().unwrap().0.as_number(), Some(f64::from(ROWS * (ROWS + 1))));
            let areas = |node| published_areas(&state, &root, node);
            let closure = |roots: &BTreeSet<NodeId>| bounded_closure(&state, &root, roots, None, &areas, None, None).unwrap();
            let every = closure(&state.by_anchor.values().copied().collect());
            // A cell is in at most one group of each height of block, of which these rows take at most five.
            assert!(every.entry_count() < 7 * ROWS as usize, "{} entries", every.entry_count());
            let middle = closure(&BTreeSet::from([state.by_anchor[&at(240, 1)]]));
            assert_eq!(middle.members().len(), 1 + if left_over { 240 } else { ROWS - 240 + 1 } as usize);
        }
    }

    /// dc-h25d7.1: with a cycle, stale dynamic references or both, the ordering that keeps shared
    /// reads as groups gives the order and the cycles of the one that expands every read and
    /// tests every edge: over random workbooks, edits and roots, iteration on and off, spills
    /// beside anchors and 3-D spans over a middle sheet among them.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_grouped_ordering_with_cycles_is_the_expanded_one() {
        let (mut placed_only, mut circular, mut interleaved, mut acyclic) = (0, 0, 0, 0);
        for seed in 0..16 {
            let iterating = seed % 2 == 0;
            let mut book = crate::random_workbook::RandomWorkbook::new(seed, seed % 5 != 0, iterating);
            for round in 0..4 {
                if round > 0 {
                    book.edit();
                }
                book.calculate(WorkBudget::UNLIMITED, &mut |_, _, _| {});
                // The engine files a 3-D reference as an area for each sheet: a span edge is
                // filed by hand, and dynamic ones that no evaluation left there.
                let nodes: Vec<NodeId> = book.state.by_anchor.values().copied().collect();
                let sheets = book.sheets.clone();
                let mut filed = Vec::new();
                for _ in 0..3 {
                    let node = nodes[book.draw.below(nodes.len() as u32) as usize];
                    let before = book.state.node(node).unwrap().dynamic_prerequisites().to_vec();
                    let mut dynamic = before.clone();
                    let sheet = book.draw.below(3) as usize;
                    let area = book.draw.area(sheets[sheet]);
                    dynamic.push(Prerequisite::Area(area));
                    book.state.set_dynamic(node, dynamic);
                    filed.push((node, before));
                }
                let spanning = nodes[book.draw.below(nodes.len() as u32) as usize];
                let placed = book.state.node(spanning).unwrap().prerequisites().unwrap().to_vec();
                let mut spanned = placed.clone();
                let area = book.draw.area(sheets[0]);
                spanned.push(Prerequisite::SheetSpan(crate::graph::SheetSpan::new(area, sheets[2])));
                book.state.set_prerequisites(&book.root, spanning, spanned).unwrap();
                // In every other round, a formula with a dynamic read of its own cell and a placed
                // one of a cell beside it that its result fills: the index leaves out the second,
                // which makes it a circle.
                let circle = round % 2 == 1;
                let own = nodes[book.draw.below(nodes.len() as u32) as usize];
                let at = live_anchor(&book.state, own);
                let below = |from: u32, to: u32| {
                    let row = |down| CellKey::new(at.sheet(), at.row() + down, at.column()).unwrap();
                    GridArea::new(row(from), row(to)).unwrap()
                };
                let own_dynamic = book.state.node(own).unwrap().dynamic_prerequisites().to_vec();
                let own_placed = book.state.node(own).unwrap().prerequisites().unwrap().to_vec();
                if circle {
                    book.state.set_dynamic(own, vec![Prerequisite::Area(below(0, 1))]);
                    let beside = vec![Prerequisite::Area(below(1, 2))];
                    book.state.set_prerequisites(&book.root, own, beside).unwrap();
                }
                let (state, root) = (&book.state, &book.root);
                // What each formula fills, as the next wave of a recalculation asks: its spill,
                // or for some an area it does not fill now, its own cell among them.
                let filled: BTreeMap<NodeId, Vec<GridArea>> = nodes
                    .iter()
                    .map(|node| {
                        let at = live_anchor(state, *node);
                        let mut areas = published_areas(state, root, *node);
                        if book.draw.chance(10) {
                            let (down, across) = (book.draw.below(3), book.draw.below(3));
                            let end = CellKey::new(at.sheet(), at.row() + down, at.column() + across);
                            areas = vec![GridArea::new(at, end.unwrap()).unwrap()];
                        }
                        if circle && *node == own {
                            areas = vec![below(0, 2)];
                        }
                        (*node, areas)
                    })
                    .collect();
                let mut roots = vec![nodes.iter().copied().collect::<BTreeSet<_>>()];
                roots.extend((0..3).map(|_| {
                    let one = |draw: &mut crate::random_workbook::Draw| {
                        nodes[draw.below(nodes.len() as u32) as usize]
                    };
                    BTreeSet::from([one(&mut book.draw), one(&mut book.draw)])
                }));
                for roots in roots {
                    let areas = |node: NodeId| filled[&node].clone();
                    let closure =
                        bounded_closure(state, root, &roots, None, &areas, None, None).unwrap();
                    let expected = expanded_order::schedule(state, root, &closure, &areas);
                    let found = schedule(state, root, roots, None, &areas, None, None, iterating).unwrap();
                    assert_eq!(found.order, expected.order, "seed {seed} round {round}");
                    assert_eq!(found.cyclic, expected.cyclic, "seed {seed} round {round}");
                    assert_eq!(found.swept, expected.swept, "seed {seed} round {round}");
                    let key = |node| live_anchor(state, node);
                    if order(&closure, key, key).is_ok() {
                        acyclic += 1;
                    } else if found.cyclic.is_empty() {
                        placed_only += 1;
                    } else {
                        circular += 1;
                        // A reader of a cycle among its members.
                        let place = |node: &NodeId| found.cyclic.contains(node);
                        let first = found.order.iter().position(place).unwrap();
                        let last = found.order.iter().rposition(place).unwrap();
                        interleaved += usize::from(
                            iterating && !found.order[first..=last].iter().all(place),
                        );
                    }
                }
                book.state.set_prerequisites(&book.root, own, own_placed).unwrap();
                book.state.set_dynamic(own, own_dynamic);
                book.state.set_prerequisites(&book.root, spanning, placed).unwrap();
                for (node, before) in filed.into_iter().rev() {
                    book.state.set_dynamic(node, before);
                }
            }
        }
        // Every way the ordering can end was met.
        println!("acyclic {acyclic}, placed alone {placed_only}, circular {circular}, interleaved {interleaved}");
        assert!(acyclic > 1 && placed_only > 5 && circular > 150 && interleaved > 40);
    }

    /// dc-1nbp.10: the parallel levels read from the grouped readers cache are the levels of the
    /// expanded edges: a node's level is one more than the highest level of the nodes ordered
    /// before it that it reads.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn parallel_levels_from_groups_are_the_expanded_levels() {
        let root = workbook(false);
        let mut state = EngineState::new(&root);
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        let mut observer = crate::read::Unobserved;
        assert_eq!(
            step(
                &mut state,
                &root,
                &mut work,
                WorkBudget::UNLIMITED,
                &mut observer
            ),
            RecalcProgress::Complete
        );
        finish(&mut state, &root, work).unwrap();
        // A second full recalculation orders every formula through the filled readers cache.
        let every: BTreeSet<NodeId> = state.by_anchor.values().copied().collect();
        let mut cache = std::mem::take(&mut state.readers_cache);
        cache.validate(&state, &root, every.len());
        let areas = |node| published_areas(&state, &root, node);
        let scheduled = schedule(
            &state,
            &root,
            every.clone(),
            Some(&mut cache),
            &areas,
            None,
            None,
            false,
        )
        .unwrap();
        state.readers_cache = cache;
        let order = scheduled.order;
        assert_eq!(order.len(), every.len());
        let levels = parallel::levels(&state, &order).expect("every reader is cached");
        let areas = |node| published_areas(&state, &root, node);
        let (_, readers_of) = expanded(&state, &root, &every, &areas, None);
        let position: BTreeMap<NodeId, usize> = order
            .iter()
            .enumerate()
            .map(|(at, node)| (*node, at))
            .collect();
        let mut level = vec![0u32; order.len()];
        for (at, node) in order.iter().enumerate() {
            for reader in &readers_of[node] {
                if let Some(&to) = position.get(reader)
                    && to > at
                {
                    level[to] = level[to].max(level[at] + 1);
                }
            }
        }
        assert_eq!(levels.level, level);
        assert!(
            level.iter().any(|held| *held > 1),
            "the workbook has chains"
        );
    }

    /// dc-4au75: under a reach filter (a user call that receives a reference unread), the closure
    /// keeps a group whose readers the filter never holds back and expands the others, and has the
    /// members, readers and order of the closure that expands every member's readers and asks the
    /// filter for each.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_filtered_closure_keeps_the_groups_the_filter_never_holds_back() {
        #[derive(Debug)]
        struct Unread;
        impl calc_fml::UserFunction for Unread {
            fn unread_reference_parameters(&self) -> &[bool] {
                &[true]
            }
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                Ok(CalcValue::number(1.0))
            }
        }
        let base = workbook(false);
        let one = base.sheets()[0].id();
        let at = |row, column| CellKey::new(one, row, column).unwrap();
        let mut operations = Vec::new();
        for (row, text) in [
            (1, "Cnt(C1)"),
            (2, "RAND()"),
            (3, "Cnt(C2)+SUM(B1:B30)"),
            (4, "Cnt(C3)+SUM(Sheet1:Sheet2!A1:B3)"),
            (5, "Cnt(B1:B30)"),
            (6, "Cnt(J2)"),
            (7, "Cnt(B4)+SUM(B:B)"),
        ] {
            operations.push(WorkbookOp::SetCell {
                at: at(row, 10),
                input: formula(text),
            });
        }
        let root = base
            .apply(&OpBatch {
                base: base.revision(),
                operations,
            })
            .unwrap();
        let mut state = EngineState::new(&root);
        let mut functions = calc_fml::CallableTable::new();
        functions.register("Cnt", std::rc::Rc::new(Unread)).unwrap();
        state.set_callable_bindings(&root, functions.bindings());
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        let mut observer = crate::read::Unobserved;
        assert_eq!(
            step(
                &mut state,
                &root,
                &mut work,
                WorkBudget::UNLIMITED,
                &mut observer
            ),
            RecalcProgress::Complete
        );
        finish(&mut state, &root, work).unwrap();
        assert!(state.callables.any_unread_references());
        // The engine files a 3-D reference as one area per sheet; a span edge, whose reader the
        // filter may hold back, is filed here so that a group is expanded under the filter.
        let two = root.sheets()[1].id();
        let first_rows = GridArea::new(at(1, 1), at(3, 2)).unwrap();
        let span = crate::graph::SheetSpan::new(first_rows, two);
        let j4 = state.by_anchor[&at(4, 10)];
        state.index.insert(j4, &[Prerequisite::SheetSpan(span)]);

        let unread = |node: NodeId, reader: NodeId| !reads_unread_only(&state, &root, node, reader);
        let every: BTreeSet<NodeId> = state.by_anchor.values().copied().collect();
        let mut held_back_somewhere = false;
        let mut roots = vec![every.clone()];
        roots.extend(every.iter().map(|node| BTreeSet::from([*node])));
        for roots in roots {
            let areas = |node| invalidation_areas(&state, &root, node);
            let grouped =
                bounded_closure(&state, &root, &roots, None, &areas, Some(&unread), None).unwrap();
            let (members, readers_of) = expanded(&state, &root, &roots, &areas, Some(&unread));
            let held: usize = readers_of.values().map(Vec::len).sum();
            let found: usize = members
                .iter()
                .map(|node| {
                    let mut found = Vec::new();
                    readers_into(&state, &root, *node, &areas(*node), &mut found);
                    found.len()
                })
                .sum();
            held_back_somewhere |= held < found;
            assert_eq!(grouped.members(), Vec::from_iter(members));
            assert_eq!(grouped.to_map(), readers_of);
            let anchor = |node| live_anchor(&state, node);
            assert_eq!(
                order(&grouped, anchor, anchor),
                order_map(&state, &readers_of)
            );
        }
        assert!(held_back_somewhere, "the filter holds a reader back");
        // B1 lies in B1:B30, which J3 reads whole (kept), in A1:B3, which J4 reads whole through
        // its 3-D reference (kept), and in the span filed above (expanded: not decided).
        let node_at = |row, column| state.by_anchor[&at(row, column)];
        let mut groups = Vec::new();
        state.index.groups_of_cell(&root, at(1, 2), &mut groups);
        // The filtered closure asks about each range that grows from the same cells.
        with_larger(&state, &mut groups);
        let rect = |bottom| {
            ReadGroup::Rect(
                one,
                crate::graph::Rect::of(GridArea::new(at(1, 2), at(bottom, 2)).unwrap()),
            )
        };
        assert!(groups.contains(&rect(30)), "{groups:?}");
        assert!(always_reached_through(&state, rect(30), node_at(3, 10)));
        let corner = ReadGroup::Rect(one, crate::graph::Rect::of(first_rows));
        assert!(groups.contains(&corner), "{groups:?}");
        assert!(always_reached_through(&state, corner, node_at(4, 10)));
        let spanned = ReadGroup::Span(one, two, crate::graph::Rect::of(first_rows));
        assert!(groups.contains(&spanned), "{groups:?}");
        assert!(!always_reached_through(&state, spanned, node_at(4, 10)));
        let areas = |node| invalidation_areas(&state, &root, node);
        let grouped =
            bounded_closure(&state, &root, &every, None, &areas, Some(&unread), None).unwrap();
        assert!(
            !grouped.groups.is_empty(),
            "groups are kept under the filter"
        );
    }

    /// dc-4au75: a viewport interest during a recalculation builds the order's static precedents
    /// with each shared range's producers held once: px1's share-of-total shape at 300 rows gave
    /// each C cell all 300 B cells as producers (some 90,000 entries).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn interest_precedents_hold_a_shared_range_once() {
        const ROWS: u32 = 300;
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let mut operations = Vec::new();
        for row in 1..=ROWS {
            operations.push(set(sheet, row, 1, number(f64::from(row % 10))));
            operations.push(set(sheet, row, 2, formula(&format!("A{row}*2"))));
            operations.push(set(
                sheet,
                row,
                3,
                formula(&format!("B{row}/SUM(B$1:B${ROWS})")),
            ));
        }
        let root = ModelRoot::new(
            AuthoredRevision::new(0),
            vec![sheet_entry(sheet, 1, "Sheet1")],
        )
        .unwrap()
        .apply(&OpBatch {
            base: AuthoredRevision::new(0),
            operations,
        })
        .unwrap();
        let mut state = EngineState::new(&root);
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        let last = CellKey::new(sheet, ROWS, 3).unwrap();
        work.set_interest(&state, &root, &[GridArea::cell(last)]);
        assert!(
            work.precedent_entries() <= 12 * ROWS as usize,
            "{} precedent entries",
            work.precedent_entries()
        );
        // The interest's cone: the last C cell and every B cell it reads, first.
        assert_eq!(work.preferred.len(), ROWS as usize + 1);
        let mut observer = crate::read::Unobserved;
        assert_eq!(
            step(
                &mut state,
                &root,
                &mut work,
                WorkBudget::UNLIMITED,
                &mut observer
            ),
            RecalcProgress::Complete
        );
        finish(&mut state, &root, work).unwrap();
        assert!(matches!(
            state.result(last),
            Some(FormulaResult::Calculated { value, .. }) if *value == CalcValue::number(0.0)
        ));
    }

    /// dc-4au75: the grouped precedents give each reader of an order the producers the expanded
    /// readers give, and say a reader's producers are all done exactly when they are.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn grouped_precedents_are_the_expanded_precedents() {
        let root = workbook(false);
        let mut state = EngineState::new(&root);
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        let mut observer = crate::read::Unobserved;
        assert_eq!(
            step(
                &mut state,
                &root,
                &mut work,
                WorkBudget::UNLIMITED,
                &mut observer
            ),
            RecalcProgress::Complete
        );
        finish(&mut state, &root, work).unwrap();
        let order: Vec<NodeId> = state.by_anchor.values().copied().collect();
        let members: BTreeSet<NodeId> = order.iter().copied().collect();
        let mut expected: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
        let mut readers = Vec::new();
        for &node in &order {
            readers_into(
                &state,
                &root,
                node,
                &published_areas(&state, &root, node),
                &mut readers,
            );
            for reader in readers.iter().filter(|reader| members.contains(reader)) {
                expected.entry(*reader).or_default().insert(node);
            }
        }
        let precedents = scheduling_precedents(&state, &root, &order);
        assert!(!precedents.groups.is_empty());
        for &reader in &order {
            let mut seen = vec![false; precedents.groups.len()];
            let mut found = BTreeSet::new();
            precedents.each_producer(reader, &mut seen, |producer| {
                found.insert(producer);
            });
            assert_eq!(found, expected.get(&reader).cloned().unwrap_or_default());
        }
        // Done: the first half of the order.
        let done: BTreeSet<NodeId> = order[..order.len() / 2].iter().copied().collect();
        let mut groups_done = vec![None; precedents.groups.len()];
        for &reader in &order {
            let all = expected
                .get(&reader)
                .is_none_or(|producers| producers.iter().all(|p| done.contains(p)));
            assert_eq!(
                precedents.all_done(reader, &mut groups_done, |producer| done
                    .contains(&producer)),
                all
            );
        }
    }

    /// dc-4au75: the closure a forced range calculation orders (`range_reference_order`) keeps a
    /// shared range's readers once, and has the members, readers and order of the closure that
    /// expands every producer's readers and filters each pair by provisional references, also
    /// with cached-read calls that receive the range (that group is expanded) or read it beside a
    /// plain reference (kept).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_range_calculation_closure_keeps_shared_ranges_grouped() {
        #[derive(Debug)]
        struct Cached;
        impl calc_fml::UserFunction for Cached {
            fn cached_reads(&self) -> bool {
                true
            }
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                Ok(CalcValue::number(1.0))
            }
        }
        const ROWS: u32 = 300;
        for cached in [false, true] {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let sheet = ids.issue().unwrap();
            let mut operations = Vec::new();
            for row in 1..=ROWS {
                operations.push(set(sheet, row, 1, number(f64::from(row % 10))));
                operations.push(set(sheet, row, 2, formula(&format!("A{row}*2"))));
                operations.push(set(
                    sheet,
                    row,
                    3,
                    formula(&format!("B{row}/SUM(B$1:B${ROWS})")),
                ));
            }
            if cached {
                operations.push(set(sheet, 1, 5, formula(&format!("Cached(B$1:B${ROWS})"))));
                operations.push(set(
                    sheet,
                    2,
                    5,
                    formula(&format!("Cached(C1)+SUM(B$1:B${})", ROWS - 1)),
                ));
            }
            let root = ModelRoot::new(
                AuthoredRevision::new(0),
                vec![sheet_entry(sheet, 1, "Sheet1")],
            )
            .unwrap()
            .apply(&OpBatch {
                base: AuthoredRevision::new(0),
                operations,
            })
            .unwrap();
            let mut state = EngineState::new(&root);
            let mut functions = calc_fml::CallableTable::new();
            functions
                .register("Cached", std::rc::Rc::new(Cached))
                .unwrap();
            state.set_callable_bindings(&root, functions.bindings());
            let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
            let mut observer = crate::read::Unobserved;
            assert_eq!(
                step(
                    &mut state,
                    &root,
                    &mut work,
                    WorkBudget::UNLIMITED,
                    &mut observer
                ),
                RecalcProgress::Complete
            );
            finish(&mut state, &root, work).unwrap();
            let previous: Vec<NodeId> = state.by_anchor.values().copied().collect();
            let grouped = range_reference_closure(&state, &root, &previous);
            if !cached {
                // Each B cell: its C cell directly, and B$1:B$300 once; the group its 300 readers.
                assert_eq!(grouped.entry_count(), 3 * ROWS as usize);
            }
            // Before groups: each producer's expanded readers among the members, less the pairs
            // the provisional filter drops.
            let members: BTreeSet<NodeId> = previous.iter().copied().collect();
            let provisional = provisional_of(&state, &previous);
            let mut readers_of: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
            let mut dropped = 0;
            for &producer in &previous {
                let footprint = published_areas(&state, &root, producer);
                let mut found = Vec::new();
                readers_into(&state, &root, producer, &footprint, &mut found);
                found.retain(|reader| members.contains(reader));
                let before = found.len();
                found.retain(|reader| {
                    range_reference_keeps(&state, &provisional, producer, &footprint, *reader)
                });
                dropped += before - found.len();
                readers_of.insert(producer, found);
            }
            assert_eq!(dropped > 0, cached, "cached reads drop pairs");
            // B$1:B$299, read by E2's SUM beside its cached call, stays a group; B$1:B$300, which
            // E1's cached call receives, is expanded once E1 is among its readers.
            assert_eq!(grouped.groups.len(), 1);
            assert_eq!(
                grouped.groups.iter().map(|(_, count)| *count).max(),
                Some(if cached { 1 } else { ROWS })
            );
            assert_eq!(grouped.to_map(), readers_of);
            let key = |node| live_anchor(&state, node);
            assert_eq!(order(&grouped, key, key), order_map(&state, &readers_of));
        }
    }
}

#[cfg(test)]
mod joined_read_tests {
    use super::*;
    use calc_value::IdAllocator;

    /// Reads of one cell after another, down a column or along rows, are one read; others stay apart.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cells_read_one_by_one_are_one_read() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let s = sheets.issue().unwrap();
        let area = |top, left, bottom, right| {
            GridArea::new(CellKey::new(s, top, left).unwrap(), CellKey::new(s, bottom, right).unwrap()).unwrap()
        };
        let cell = |row, column| area(row, column, row, column);
        let blank = |area: GridArea| (area, BlankRun { offset: 0, len: area.cell_count() });
        let down: Vec<_> = (1..=100_000).map(|row| blank(cell(row, 1))).collect();
        assert_eq!(join_blanks(&down), [blank(area(1, 1, 100_000, 1))]);
        let rows: Vec<_> = (1..=50).flat_map(|row| [blank(cell(row, 3)), blank(cell(row, 4))]).collect();
        assert_eq!(join_blanks(&rows), [blank(area(1, 3, 50, 4))]);
        let half = (area(1, 1, 2, 1), BlankRun { offset: 1, len: 1 });
        let apart = [blank(cell(1, 1)), blank(cell(3, 1)), half, blank(cell(3, 1)), blank(cell(4, 2))];
        assert_eq!(join_blanks(&apart), apart);

        let value = calc_fml::ReadRequest::DEPENDENCY;
        let mut reads: Vec<_> = (1..=9).map(|row| (value, cell(row, 1))).collect();
        join_reads(&mut reads, 4);
        assert_eq!(reads.len(), 5, "the reads before keep their stamps");
        assert_eq!(reads[4], (value, area(5, 1, 9, 1)));
    }
}

#[cfg(test)]
mod kept_result_tests {
    use super::*;
    use crate::random_workbook::RandomWorkbook;

    /// The number `formula` in C1 gives, and how many results the calculation kept, after A1 goes from
    /// `before` to `after` where B1 holds `between`.
    fn after_edit(before: &str, after: &str, between: &str, formula: &str) -> (u64, usize) {
        let mut book = RandomWorkbook::new(0, false, false);
        for row in 1..=crate::random_workbook::ROWS {
            for column in 1..=crate::random_workbook::COLUMNS {
                book.enter(row, column, "0");
            }
        }
        for sheet in 1..3 {
            book.clear(sheet);
        }
        book.enter(1, 1, before);
        book.enter(1, 2, between);
        book.enter(1, 3, formula);
        book.calculate(WorkBudget::UNLIMITED, &mut |_, _, _| {});
        book.enter(1, 1, after);
        KEPT.set(0);
        book.calculate(WorkBudget::UNLIMITED, &mut |_, _, _| {});
        let at = crate::random_workbook::cell(book.sheets[0], 1, 3);
        let Some(FormulaResult::Calculated { value, .. }) = book.state.result(at) else {
            panic!("{formula} was not calculated");
        };
        (value.as_number().unwrap().to_bits(), KEPT.get())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_a_result_whose_reads_stand_is_kept() {
        let bits = f64::to_bits;
        for (formula, value) in [
            ("=B1+1", 2.0),
            ("=SUM(B1:B2)", 1.0),
            ("=COUNTIF(B1:B3,1)", 1.0),
            ("=MATCH(1,B1:B3,0)", 1.0),
            ("=SUMIF(B1:B3,1,B1:B3)", 1.0),
            ("=IF(B1>0,ROW(),5)", 1.0),
            ("{=SUM(COUNTIF(B1:B3,B1:B2))}", 3.0),
        ] {
            assert_eq!(after_edit("5", "7", "=SIGN(A1)", formula), (bits(value), 1), "{formula}");
        }
        // With another value it is calculated.
        assert_eq!(after_edit("5", "-7", "=SIGN(A1)", "=B1+1"), (bits(0.0), 0));
        // So is a formula that reads the edited cell itself, and a volatile one.
        assert_eq!(after_edit("5", "7", "=SIGN(A1)", "=B1+0*A1").1, 0);
        assert_eq!(after_edit("5", "7", "=SIGN(A1)", "=B1+0*RAND()").1, 0);
        // And a D function, whose criteria are formulas.
        assert_eq!(after_edit("5", "7", "=SIGN(A1)", "=DCOUNT(B1:B3,1,B1:B2)").1, 0);
    }

    /// After the workbook's date system changes, a formula that is due again gives the new system's date.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn no_result_from_before_another_date_system_is_kept() {
        use calc_fml::{CalcEnvironment, DateSystem};
        let mut book = RandomWorkbook::new(0, false, false);
        for sheet in 0..3 {
            book.clear(sheet);
        }
        book.state.set_environment(Some(CalcEnvironment::dates(DateSystem::System1900)));
        book.enter(1, 1, "5");
        book.enter(1, 2, "=SIGN(A1)");
        book.enter(1, 3, "=DATE(2024,B1,1)");
        let at = crate::random_workbook::cell(book.sheets[0], 1, 3);
        for (entry, serial) in [("5", 45292.0), ("7", 43830.0)] {
            book.enter(1, 1, entry);
            book.calculate(WorkBudget::UNLIMITED, &mut |_, _, _| {});
            let Some(FormulaResult::Calculated { value, .. }) = book.state.result(at) else {
                panic!("the date was not calculated");
            };
            assert_eq!(value.as_number(), Some(serial));
            book.state.set_environment_from_now_on(CalcEnvironment::dates(DateSystem::System1904));
        }
    }

    /// dc-h25d7.9: over random workbooks and edits, with circles, spills, small steps, several threads
    /// and a clock that goes to another day, a recalculation that keeps results of formulas nothing
    /// reached shows what one that evaluates them all shows, and leaves the same cells out of date.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn kept_results_are_what_an_evaluation_gives() {
        let shown = |book: &RandomWorkbook| -> Vec<String> {
            (book.state.nodes())
                .map(|node| {
                    let at = node.anchor();
                    let result = book.state.result(at).map(|result| match result {
                        FormulaResult::Calculated { value, .. } => format!("{value:?}"),
                        FormulaResult::NotModeled { refusal, .. } => format!("{refusal:?}"),
                        FormulaResult::FileCached(_) => "file".to_owned(),
                    });
                    let spill = book.state.spill(at).map(|spill| format!("{spill:?}"));
                    format!("{at:?} {result:?} {spill:?}")
                })
                .collect()
        };
        KEPT.set(0);
        for seed in 0..16 {
            let (circles, iterating) = (seed % 5 == 1, seed % 10 == 1);
            let mut book = RandomWorkbook::new(seed, circles, iterating);
            let mut plain = RandomWorkbook::new(seed, circles, iterating);
            if !cfg!(target_arch = "wasm32") && seed % 4 == 0 {
                for state in [&mut book.state, &mut plain.state] {
                    state.set_threads(4);
                    state.set_parallel_minimum(2, 2);
                }
            }
            for round in 0..8 {
                if round % 3 != 0 {
                    book.edit();
                    plain.edit();
                }
                for state in [&mut book.state, &mut plain.state] {
                    state.set_clock(Some(46_000.25 + f64::from(round / 4) + f64::from(round) / 100.0));
                }
                let budget = if seed % 4 == 0 {
                    WorkBudget::UNLIMITED
                } else {
                    WorkBudget::evaluations(1 + seed as usize % 3)
                };
                book.calculate(budget, &mut |_, _, _| {});
                KEEPING.set(false);
                plain.calculate(budget, &mut |_, _, _| {});
                KEEPING.set(true);
                assert_eq!(shown(&book), shown(&plain), "seed {seed} round {round}");
                assert_eq!(
                    book.state.stale(&book.root),
                    plain.state.stale(&plain.root),
                    "seed {seed} round {round}"
                );
            }
        }
        println!("kept {}", KEPT.get());
        assert!(KEPT.get() > 500);
    }
}
