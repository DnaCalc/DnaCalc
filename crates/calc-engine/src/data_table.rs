//! What-if data tables (`TABLE()`, L3 dc-m3u): each cell of a table is a node of the graph whose
//! result is its formula cell's value with the table's input cells set to the values its row and
//! column give ([`calc_doc_model::DataTable::what_if`]).
//!
//! The cell is calculated by evaluating the formula cell again under those values: every formula
//! that reads an input cell, directly or through other formulas, is evaluated again too, each
//! once per table cell, through a reader that gives the input cells their substituted values and
//! those formulas their values under them; every other cell reads as the recalculation stands.
//! Nothing of it is staged or published but the table cell's own result. A row or column value that
//! itself reads an input cell is worked out while the values of the table cell before stand.
//!
//! Which formulas those are depends on the input cells and not on their values, so the table
//! cells that substitute the same input cells share one [`Affected`] within a recalculation
//! ([`AffectedSets`], dc-o2rgq). They share no value.
//!
//! A workbook that calculates automatically except tables (`calcMode="autoNoTable"`, Excel's
//! "Automatic except for data tables") leaves the table cells, and the formulas that read only
//! through them, uncalculated until a recalculation is asked for: Excel 16.0 (2026-10-23,
//! `Application.Calculation = xlCalculationSemiautomatic`) left `TABLE(,B1)` at 15 and
//! `=SUM(B4:B6)` at 75 after an input changed, and gave 16 and 78 after `Calculate`.

use crate::graph::Prerequisite;
use crate::read::{ObservedEvaluation, ReadObserver, RecalcView, SnapshotCatalog, WorkbookReader};
use crate::random::RandomStream;
use crate::recalc::{ReadersKey, dirty_closure, live_anchor};
use crate::result::{Calculation, NotModeled};
use crate::spill::SpillOutcome;
use crate::state::{ArrayRole, Binding, EngineState};
use calc_doc_model::{CellInput, DataTable, DataTableInputs, ModelRoot};
use calc_fml::reference::{CellRun, ReferenceReader, SpillExtent};
use calc_fml::{
    EvalFault, EvalFrame, EvalScratch, EvaluationObserver, EvaluationReport,
    FormulaEvaluationContext, FormulaInstance, RandomSource, evaluate,
};
use calc_value::{CalcValue, CellKey, GridArea, NodeId, NumericMode};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A refusal of a data table cell, owned by L3.
pub(crate) fn refusal(construct: &'static str) -> NotModeled {
    NotModeled::Evaluation(EvalFault::NotModelled {
        construct,
        owner: "dc-b1l",
    })
}

/// What evaluating one data table cell gives.
pub(crate) enum TableOutcome {
    Value {
        value: CalcValue,
        /// Whether the substitution read a value of another workbook that the file holds.
        external: bool,
        /// The row and column values of the cells before it that its own follow from.
        earlier: Vec<Prerequisite>,
    },
    Refused(NotModeled),
    /// A cell the substitution reads has yet to be calculated by this recalculation.
    Waits {
        on: NodeId,
        cell: CellKey,
    },
}

/// The formulas that read one of a set of input cells or a random number, directly or through others, by their
/// cells in row-major order within each sheet.
#[derive(Debug, Default)]
struct Affected {
    cells: Vec<(CellKey, NodeId)>,
    /// Those that are array formulas, each with the cells its result may fill.
    arrays: Vec<(NodeId, GridArea)>,
    /// Data table cells that read an input cell, by their cells: they keep their values, so no substitution tells
    /// what they, and the formulas after them, would show ([`Trials`]).
    tables: Vec<(CellKey, NodeId)>,
    /// The place of each formula in the order of an ordinary calculation, worked out for the first two arrays that
    /// may meet.
    order: std::sync::OnceLock<BTreeMap<NodeId, usize>>,
}

impl Affected {
    fn of<'a>(
        state: &EngineState,
        inputs: &ModelRoot,
        overridden: impl Iterator<Item = &'a CellKey> + Clone,
        found: &BTreeMap<NodeId, Vec<Prerequisite>>,
        draws: &BTreeSet<NodeId>,
    ) -> Affected {
        let mut roots = draws.clone();
        for input in overridden.clone() {
            state.index.dependents_of_cell(inputs, *input, &mut roots);
            // The array that fills the cell may lose it.
            roots.extend(state.spills.covering(*input).and_then(|spill| state.node_at(spill.anchor())));
            // An array whose formula makes way for a value leaves the cells it fills.
            roots.extend(state.node_at(*input).filter(|node| {
                matches!(state.bindings.get(node), Some(Binding::Placed(_, ArrayRole::Spill | ArrayRole::LegacyFill(_))))
            }));
        }
        loop {
            let areas = |node| crate::recalc::invalidation_areas(state, inputs, node);
            // The cells of a table keep their values while another table sets its input cells (Excel
            // 16.0.20729, engine case creator-trial-linked).
            let (mut tables, mut cells): (Vec<_>, Vec<_>) = dirty_closure(state, inputs, roots.clone(), &areas)
                .members()
                .iter()
                .map(|node| (live_anchor(state, *node), *node))
                .partition(|(at, _)| is_table_cell(inputs, *at));
            tables.sort_unstable();
            cells.sort_unstable();
            let arrays = cells.iter().filter_map(|(at, node)| match state.bindings.get(node) {
                Some(Binding::Placed(_, ArrayRole::Spill)) => Some((*node, crate::recalc::unknown_shape_reach(*at))),
                Some(Binding::Placed(_, ArrayRole::LegacyFill(area))) => Some((*node, *area)),
                _ => None,
            });
            let arrays = arrays.collect();
            let affected = Affected { cells, arrays, tables, order: std::sync::OnceLock::new() };
            let known = roots.len();
            roots.extend(
                found
                    .iter()
                    .filter(|(node, reads)| affected.gains(state, inputs, **node, reads, overridden.clone()))
                    .map(|(node, _)| *node),
            );
            if roots.len() == known {
                return affected;
            }
        }
    }

    /// Whether `node`, which reads `reads`, belongs to the affected formulas and is not among them.
    fn gains<'a>(
        &self,
        state: &EngineState,
        inputs: &ModelRoot,
        node: NodeId,
        reads: &[Prerequisite],
        overridden: impl Iterator<Item = &'a CellKey> + Clone,
    ) -> bool {
        self.at(live_anchor(state, node)).is_none()
            && reads.iter().any(|read| {
                overridden.clone().any(|input| read.covers(*input))
                    || match *read {
                        Prerequisite::Cell(at) => {
                            self.at(at).is_some() || self.may_fill(inputs, GridArea::cell(at)).next().is_some()
                        }
                        Prerequisite::Area(area) => {
                            self.within(area).next().is_some() || self.may_fill(inputs, area).next().is_some()
                        }
                        _ => self.cells.iter().any(|(at, _)| read.covers(*at)),
                    }
            })
    }

    /// Whether an ordinary calculation comes to the formula `one` before `other`.
    fn before(&self, state: &EngineState, inputs: &ModelRoot, one: NodeId, other: NodeId) -> bool {
        let order = self.order.get_or_init(|| {
            let areas = |node| crate::recalc::invalidation_areas(state, inputs, node);
            let nodes = self.cells.iter().map(|(_, node)| *node).collect();
            crate::recalc::calculation_order(state, inputs, nodes, &areas).into_iter().zip(0..).collect()
        });
        order.get(&one) < order.get(&other)
    }

    /// The affected array formulas whose result may fill a cell of `area`, with that part of it.
    fn reach(&self, area: GridArea) -> impl Iterator<Item = (NodeId, GridArea)> + '_ {
        self.arrays.iter().filter_map(move |(node, reach)| Some((*node, reach.intersection(area)?)))
    }

    /// The affected array formulas whose result may fill a blank cell of `area`, with that part of it.
    fn may_fill(&self, inputs: &ModelRoot, area: GridArea) -> impl Iterator<Item = (NodeId, GridArea)> + '_ {
        let parts = self.reach(area);
        let blank = (!self.arrays.is_empty()).then(|| crate::recalc::may_hold_blank(inputs, area));
        parts.filter(move |_| blank == Some(true))
    }

    /// The affected formula at the cell `at`.
    fn at(&self, at: CellKey) -> Option<NodeId> {
        self.cells
            .binary_search_by_key(&at, |(cell, _)| *cell)
            .ok()
            .map(|index| self.cells[index].1)
    }

    /// The affected formulas in `area`, in row-major order.
    fn within(&self, area: GridArea) -> impl Iterator<Item = (CellKey, NodeId)> + '_ {
        let from = self.cells.partition_point(|(cell, _)| *cell < area.first());
        self.cells[from..]
            .iter()
            .take_while(move |(cell, _)| *cell <= area.last())
            .filter(move |(cell, _)| area.contains(*cell))
            .copied()
    }
}

/// The [`Affected`] of each set of input cells a recalculation's table cells substitute, found
/// for the first and shared by the others while nothing the readers of a cell depend on has
/// changed ([`ReadersKey`]). A workbook with tables is calculated on one thread; the lock is
/// there because the parallel route's shared view, which holds the sets, is seen by its threads.
#[derive(Debug, Default)]
pub(crate) struct AffectedSets {
    held: Mutex<HeldSets>,
    /// What the formulas this recalculation has evaluated read beyond their written references,
    /// as through `INDIRECT`: the graph gets those edges only at the end (dc-2p221). A table cell
    /// waits for each formula it reads, so those it needs are here before it has its value.
    found: BTreeMap<NodeId, Vec<Prerequisite>>,
    /// The formulas put in `found`, in that order, a formula again when its reads changed.
    order: Vec<NodeId>,
    /// The formulas that draw random numbers: each cell of a table has them drawn anew, also those that read no input
    /// cell (Excel 16.0.20729, engine questions trialstale-draws, sheet Through).
    draws: OnceLock<BTreeSet<NodeId>>,
}

#[derive(Debug, Default)]
struct HeldSets {
    key: Option<ReadersKey>,
    sets: Vec<(Vec<CellKey>, Arc<Affected>)>,
    /// How many entries of [`AffectedSets::order`] the held sets take into account.
    seen: usize,
    /// How many sets were worked out.
    #[cfg(test)]
    built: usize,
}

impl HeldSets {
    /// Drops the oldest sets until those left have at most `members` formulas or one is left.
    fn trim(&mut self, members: usize) {
        let mut total: usize = self.sets.iter().map(|(_, set)| set.cells.len()).sum();
        let mut dropped = 0;
        while total > members && dropped + 1 < self.sets.len() {
            total -= self.sets[dropped].1.cells.len();
            dropped += 1;
        }
        self.sets.drain(..dropped);
    }
}

impl AffectedSets {
    /// The most formulas the held sets may have between them (some 50 MB), the oldest set dropped
    /// first: a set may hold every formula of the workbook, and each table may have its own. The
    /// newest is held whatever its size.
    const MEMBERS: usize = 1 << 21;

    /// The formula `node` was evaluated and read `reads` beyond its written references.
    pub(crate) fn read(&mut self, node: NodeId, reads: &[Prerequisite]) {
        if reads.is_empty() {
            self.found.remove(&node);
        } else if self.found.get(&node).is_none_or(|known| known != reads) {
            self.found.insert(node, reads.to_vec());
            self.order.push(node);
        }
    }

    fn get(
        &self,
        state: &EngineState,
        inputs: &ModelRoot,
        overrides: &BTreeMap<CellKey, CalcValue>,
        anew: bool,
    ) -> Arc<Affected> {
        let key = ReadersKey::of(state, inputs);
        // The same sets are not asked for both ways.
        let draws = self.draws.get_or_init(|| {
            if !anew {
                // A trial works out what waits for a calculation, as after an entry under manual calculation.
                let waits = !state.pending.is_empty();
                let stale = waits.then(|| state.stale(inputs)).flatten().unwrap_or_default();
                return stale.into_iter().filter_map(|at| state.node_at(at)).collect();
            }
            let draws = |node: &NodeId| match state.bindings.get(node) {
                Some(Binding::Placed(instance, _)) => instance.plan().draws(),
                _ => false,
            };
            state.volatile.iter().copied().filter(draws).collect()
        });
        // A panic while a set is worked out leaves the sets held before it, which stand.
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held.key.as_ref() != Some(&key) {
            held.sets.clear();
            held.key = Some(key);
        }
        let seen = std::mem::replace(&mut held.seen, self.order.len());
        if seen < self.order.len() {
            held.sets.retain(|(cells, set)| {
                !self.order[seen..].iter().any(|node| {
                    let reads = self.found.get(node).map_or(&[][..], Vec::as_slice);
                    set.gains(state, inputs, *node, reads, cells.iter())
                })
            });
        }
        if let Some((_, set)) = held
            .sets
            .iter()
            .find(|(cells, _)| cells.iter().eq(overrides.keys()))
        {
            return Arc::clone(set);
        }
        let set = Arc::new(Affected::of(state, inputs, overrides.keys(), &self.found, draws));
        held.sets
            .push((overrides.keys().copied().collect(), Arc::clone(&set)));
        held.trim(Self::MEMBERS);
        #[cfg(test)]
        {
            held.built += 1;
        }
        set
    }
}

/// The value of the table cell `at` of `table` as the recalculation stands (`view`).
pub(crate) fn evaluate_cell(
    state: &EngineState,
    inputs: &ModelRoot,
    view: RecalcView<'_>,
    mode: &NumericMode,
    environment: Option<calc_fml::CalcEnvironment>,
    table: &DataTable,
    at: CellKey,
    sets: &AffectedSets,
    round: &dyn Fn(CellKey, CalcValue) -> Result<CalcValue, NotModeled>,
    functions: Option<&calc_fml::CallableTable>,
    (seed, tick): (u64, u64),
    observe: Option<(&Calculation, &mut dyn ReadObserver)>,
) -> TableOutcome {
    let Some((formula, pairs)) = table.what_if(at) else {
        return TableOutcome::Refused(refusal("a data table cell outside its table"));
    };
    if table.deleted().contains(&true) {
        return TableOutcome::Value { value: CalcValue::error(calc_value::WorksheetErrorCode::Ref), external: false, earlier: Vec::new() };
    }
    // Excel puts no value in a cell of an array: the table's cells are #REF! while an input cell holds an array
    // formula, dynamic or legacy, also of one cell as `=SEQUENCE(1)` or blocked, or lies in what one fills,
    // whatever the table's formula reads (Excel 16.0.20729, engine cases gc-trialspill-* and trialarray-*).
    for (input, _) in &pairs {
        let formula = state.node_at(*input).and_then(|node| state.bindings.get(&node));
        let in_array = matches!(formula, Some(Binding::Placed(_, role)) if *role != ArrayRole::Cell)
            || match view.spill_at(*input) {
                Ok(spill) => spill.is_some(),
                Err((on, _)) => return TableOutcome::Waits { on, cell: *input },
            };
        if in_array {
            let value = CalcValue::error(calc_value::WorksheetErrorCode::Ref);
            return TableOutcome::Value { value, external: false, earlier: Vec::new() };
        }
    }
    let uncomputed = Cell::new(None);
    let external = Cell::new(false);
    // Each cell of the table draws numbers of its own, and each formula in it once (Excel 16.0.20729, engine questions
    // trialstale-draws: `=B1+RAND()` differs from the table's cells below it, which differ at every calculation).
    let seed = RandomStream::new(seed, tick, at).next_unit().to_bits();
    let under = |overrides: BTreeMap<CellKey, CalcValue>, observe| WhatIf {
        state,
        inputs,
        view,
        mode,
        environment,
        // The formulas that read an input cell, directly or through others.
        affected: if overrides.is_empty() { Arc::default() } else { sets.get(state, inputs, &overrides, true) },
        overrides,
        round,
        draws: Draws::Anew { seed, tick },
        kept: None,
        placing: RefCell::default(),
        undecided: RefCell::default(),
        memo: RefCell::new(BTreeMap::new()),
        depth: Cell::new(0),
        deeper: Cell::new(None),
        refused: RefCell::new(None),
        uncomputed: &uncomputed,
        external: &external,
        observe: RefCell::new(observe),
        functions,
    };
    // Excel sets the input cells for one table cell after the other, and works the next row or column value
    // out while those of the cell before still stand: with 10 in A1 and `=A1+1` beside each of three rows,
    // the table sets A1 to 11, 12 and 13 (Excel 16.0.20729, engine cases creator-substitute-*). Only a value
    // that reads an input cell can tell, so the cells before it matter back to one where none does.
    let start = {
        let probe = under(pairs.iter().map(|(input, _)| (*input, CalcValue::empty())).collect(), None);
        let follows = |cell: &CellKey| {
            let (_, pairs) = table.what_if(*cell).expect("a cell of the table");
            pairs.iter().any(|(_, from)| probe.changes(*from))
        };
        before(table, at).find(|cell| !follows(cell))
    };
    let mut path: Vec<CellKey> = before(table, at).take_while(|cell| Some(*cell) != start).collect();
    path.extend(start);
    path.reverse();
    let mut earlier = Vec::new();
    let mut overrides = BTreeMap::new();
    let mut held: Vec<(CellKey, CellKey)> = Vec::new();
    for cell in &path {
        let (_, pairs) = table.what_if(*cell).expect("a cell of the table");
        let last = under(overrides.clone(), None);
        // Along a row of a table with two input cells the value of the row stays.
        for (input, from) in pairs.iter().filter(|pair| !held.contains(pair)) {
            let value = match last.cell(*from) {
                Err(refused) if uncomputed.get().is_none() => return TableOutcome::Refused(refused),
                value => value,
            };
            if let Some((cell, on)) = uncomputed.get() {
                return TableOutcome::Waits { on, cell };
            }
            let Ok(Some(value)) = value else {
                return TableOutcome::Refused(refusal("a data table whose row or column value is not available"));
            };
            overrides.insert(*input, value);
            let read = Prerequisite::Cell(*from);
            if *cell != at && !earlier.contains(&read) {
                earlier.push(read);
            }
        }
        held = pairs;
    }
    let what_if = under(
        overrides,
        observe.map(|(calculation, observer)| TableObserver {
            calculation,
            observer,
            formula: state.node_at(formula),
            cell: at,
        }),
    );
    let outcome = match what_if.affected.at(formula).filter(|_| !what_if.overrides.contains_key(&formula)) {
        Some(node) => what_if.outcome(node).and_then(|outcome| match outcome {
            SpillOutcome::Scalar(value) => Ok(value),
            SpillOutcome::Blocked { .. } => Ok(CalcValue::error(calc_value::WorksheetErrorCode::Spill)),
            SpillOutcome::Fills(_) => {
                Err(refusal("a data table whose formula's value is an array or a LAMBDA value"))
            }
        }),
        None => what_if
            .cell(formula)
            .and_then(|value| value.ok_or_else(|| refusal("a data table whose formula cell holds no value"))),
    };
    if let Some((cell, on)) = uncomputed.get() {
        return TableOutcome::Waits { on, cell };
    }
    match outcome {
        Ok(value) if value.is_empty() => {
            TableOutcome::Value { value: CalcValue::number(0.0), external: external.get(), earlier }
        }
        Ok(value) => TableOutcome::Value { value, external: external.get(), earlier },
        Err(refused) => TableOutcome::Refused(refused),
    }
}

/// The value of the formula in the cell `at` if the cells of `overrides` held these values, and every other cell what
/// it holds: no other formula is evaluated again, also none that reads those cells. `None` when it reads a formula
/// cell without a value.
pub(crate) fn value_with(
    state: &EngineState,
    inputs: &ModelRoot,
    view: RecalcView<'_>,
    mode: &NumericMode,
    at: CellKey,
    overrides: BTreeMap<CellKey, CalcValue>,
) -> Result<Option<CalcValue>, NotModeled> {
    let node = state.node_at(at).ok_or_else(|| refusal("a changed input of a cell without a formula"))?;
    if let Some(Binding::Placed(instance, _)) = state.bindings.get(&node)
        && instance.plan().has_user_calls()
    {
        // The functions are not at hand here, and IFERROR would hide that one is missing.
        return Err(refusal("a changed input of a formula that calls a macro or an add-in"));
    }
    let (uncomputed, external) = (Cell::new(None), Cell::new(false));
    let what_if = WhatIf {
        state,
        inputs,
        view,
        mode,
        environment: state.environment(),
        affected: Arc::default(),
        overrides,
        round: &|_, value| Ok(value),
        memo: RefCell::default(),
        depth: Cell::new(0),
        deeper: Cell::new(None),
        refused: RefCell::default(),
        uncomputed: &uncomputed,
        external: &external,
        observe: RefCell::default(),
        functions: None,
        draws: Draws::None,
        kept: None,
        placing: RefCell::default(),
        undecided: RefCell::default(),
    };
    let value = what_if.value(node);
    if uncomputed.get().is_some() { Ok(None) } else { value.map(Some) }
}

/// Why a trial has no value for a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum TrialRefusal {
    /// A cell it reads has no value: it was not calculated yet.
    Uncalculated(CellKey),
    /// It is a cell of a data table that the changed cells reach, or reads one. Tables keep their values in a trial.
    DataTable,
    /// The formulas it goes through can't all be calculated once more: they reach a circular reference, call a macro
    /// or an add-in, or use what the engine has no value for.
    NotModeled(NotModeled),
}

/// What a trial read that keeps its value, though a calculation may give it another.
#[derive(Clone, Copy)]
enum KeptRead {
    Table,
    Circle,
}

/// The formulas after what a substitution does not calculate as a calculation does.
#[derive(Debug, Default)]
struct Behind {
    /// Data tables that the changed cells reach.
    tables: BTreeSet<NodeId>,
    /// Circular references that the changed cells reach: their values depend on the ones before and on the order.
    cycles: BTreeSet<NodeId>,
}

/// What cells would show if others held other values. Nothing is written, calculated or published.
///
/// Each state is worked out as a data table works out one of its cells: the formulas that read a changed cell,
/// directly or through others, are evaluated again, and every other cell reads as the sheet shows it. A state that
/// changes nothing gives what the cells show, and any other the bits an ordinary calculation gives after these values
/// are entered, where every formula is calculated.
pub struct Trials<'a> {
    state: &'a EngineState,
    inputs: &'a ModelRoot,
    view: RecalcView<'a>,
    mode: &'a NumericMode,
    precision_as_displayed: bool,
    functions: Option<calc_fml::CallableTable>,
    circular: BTreeSet<CellKey>,
    sets: AffectedSets,
    /// For the changed cells of a state, the formulas a substitution can't tell the value of.
    behind: RefCell<Vec<(Vec<CellKey>, Arc<Behind>)>>,
}

impl<'a> Trials<'a> {
    pub(crate) fn new(
        state: &'a EngineState,
        inputs: &'a ModelRoot,
        view: RecalcView<'a>,
        mode: &'a NumericMode,
        precision_as_displayed: bool,
    ) -> Self {
        Self {
            state,
            inputs,
            view,
            mode,
            precision_as_displayed,
            functions: None,
            circular: state.circular_cells().into_iter().collect(),
            sets: AffectedSets::default(),
            behind: RefCell::default(),
        }
    }

    /// With the workbook's user functions, so that those which allow trials are called.
    pub fn with_functions(mut self, functions: &calc_fml::CallableTable) -> Self {
        self.functions = Some(functions.clone());
        self
    }

    /// The values of `results` with the cells of `changed` set to these values. An input that stays as it is is left
    /// out, so only what the others reach is evaluated.
    pub fn values(&self, changed: BTreeMap<CellKey, CalcValue>, results: &[CellKey]) -> Vec<Result<CalcValue, TrialRefusal>> {
        // A cell keeps of a number what it shows, also of one that is entered.
        let changed: Result<BTreeMap<_, _>, _> =
            changed.into_iter().map(|(at, value)| self.rounded(at, value).map(|value| (at, value))).collect();
        let changed = match changed {
            Ok(changed) => changed,
            Err(refused) => return vec![Err(TrialRefusal::NotModeled(refused)); results.len()],
        };
        let affected = if changed.is_empty() { Arc::default() } else { self.sets.get(self.state, self.inputs, &changed, false) };
        let behind = self.behind(&changed, &affected);
        let round = |at: CellKey, value: CalcValue| self.rounded(at, value);
        let (uncomputed, external) = (Cell::new(None), Cell::new(false));
        let kept = Cell::new(None);
        let what_if = WhatIf {
            kept: Some((&self.circular, &kept)),
            placing: RefCell::default(),
        undecided: RefCell::default(),
            state: self.state,
            inputs: self.inputs,
            view: self.view,
            mode: self.mode,
            environment: self.state.environment(),
            affected,
            overrides: changed,
            round: &round,
            memo: RefCell::default(),
            depth: Cell::new(0),
            deeper: Cell::new(None),
            refused: RefCell::default(),
            uncomputed: &uncomputed,
            external: &external,
            observe: RefCell::default(),
            functions: self.functions.as_ref(),
            draws: Draws::Kept,
        };
        results.iter().map(|&at| {
            if let Some(node) = self.state.node_at(at).filter(|_| !what_if.overrides.contains_key(&at)) {
                if behind.cycles.contains(&node) || what_if.affected.at(at).is_some() && self.circular.contains(&at) {
                    return Err(TrialRefusal::NotModeled(circular()));
                }
                if behind.tables.contains(&node) {
                    return Err(TrialRefusal::DataTable);
                }
            }
            // One result without a value is no reason for the next to have none.
            uncomputed.set(None);
            what_if.refused.borrow_mut().take();
            let value = what_if.cell(at);
            if let Some(kept) = kept.take() {
                what_if.memo.borrow_mut().clear();
                return Err(match kept {
                    // An address that is computed under these values leads to a table.
                    KeptRead::Table => TrialRefusal::DataTable,
                    KeptRead::Circle => TrialRefusal::NotModeled(circular()),
                });
            }
            match (uncomputed.get(), value) {
                (Some((cell, _)), _) => {
                    // What was read without its value is not kept for the others.
                    what_if.memo.borrow_mut().clear();
                    Err(TrialRefusal::Uncalculated(cell))
                }
                (None, Ok(Some(value))) => Ok(value),
                (None, Ok(None)) => Err(TrialRefusal::Uncalculated(at)),
                (None, Err(refused)) => Err(TrialRefusal::NotModeled(refused)),
            }
        }).collect()
    }

    fn behind(&self, changed: &BTreeMap<CellKey, CalcValue>, affected: &Affected) -> Arc<Behind> {
        if affected.cells.is_empty() {
            return Arc::default();
        }
        if let Some((_, behind)) = self.behind.borrow().iter().find(|(cells, _)| cells.iter().eq(changed.keys())) {
            return Arc::clone(behind);
        }
        let areas = |node| crate::recalc::invalidation_areas(self.state, self.inputs, node);
        let after = |nodes: BTreeSet<NodeId>| {
            if nodes.is_empty() {
                return nodes;
            }
            dirty_closure(self.state, self.inputs, nodes, &areas).members().iter().copied().collect()
        };
        let cells = affected.cells.iter().map(|(_, node)| *node).collect();
        let behind = Arc::new(Behind {
            tables: after(affected.tables.iter().map(|(_, node)| *node).collect()),
            cycles: after(crate::recalc::cyclic(self.state, self.inputs, cells, &areas)),
        });
        self.behind.borrow_mut().push((changed.keys().copied().collect(), Arc::clone(&behind)));
        behind
    }

    /// What a cell holds of a value under precision as displayed, as a calculation publishes it.
    fn rounded(&self, at: CellKey, value: CalcValue) -> Result<CalcValue, NotModeled> {
        if self.precision_as_displayed
            && let calc_value::CoreRef::Number(number) = value.core_ref()
            && number.is_finite()
        {
            return self.state.workbook_facts.as_ref()
                .and_then(|facts| facts.displayed_precision_number(at, number))
                .map(|rounded| if rounded.to_bits() == number.to_bits() { value } else { CalcValue::number(rounded) })
                .ok_or_else(|| refusal("precision as displayed for this cell's number format"));
        }
        Ok(value)
    }
}

/// The cell `at` of `table` and those that Excel works out before it with the same input cells, the last first: down
/// the column for a column input, along the row for a row input, and row by row for both.
fn before(table: &DataTable, at: CellKey) -> impl Iterator<Item = CellKey> + use<> {
    let (area, inputs) = (table.area(), table.inputs());
    let (rows, columns) = match inputs {
        DataTableInputs::Row(_) => (at.row()..=at.row(), area.first().column()..=area.last().column()),
        DataTableInputs::Column(_) => (area.first().row()..=at.row(), at.column()..=at.column()),
        DataTableInputs::Both { .. } => (area.first().row()..=at.row(), area.first().column()..=area.last().column()),
    };
    rows.rev().flat_map(move |row| {
        columns.clone().rev().filter(move |column| row < at.row() || *column <= at.column()).map(move |column| {
            CellKey::new(at.sheet(), row, column).expect("a cell of the table")
        })
    })
}

/// One table cell's substitution.
struct WhatIf<'a> {
    state: &'a EngineState,
    inputs: &'a ModelRoot,
    view: RecalcView<'a>,
    mode: &'a NumericMode,
    environment: Option<calc_fml::CalcEnvironment>,
    overrides: BTreeMap<CellKey, CalcValue>,
    affected: Arc<Affected>,
    /// What a cell holds of a value it is given: under precision as displayed, the number it shows.
    round: &'a dyn Fn(CellKey, CalcValue) -> Result<CalcValue, NotModeled>,
    /// What each affected formula gives under the substitution: `None` while it is being evaluated.
    memo: RefCell<BTreeMap<NodeId, Option<Result<SpillOutcome, NotModeled>>>>,
    /// The affected formulas being evaluated, each read by the one before it.
    depth: Cell<usize>,
    /// The formula at which an evaluation went past [`DEPTH`]: it is evaluated first, and the evaluations that
    /// stopped there are run again.
    deeper: Cell<Option<NodeId>>,
    /// The first refusal an affected formula gave, which the table cell is refused with.
    refused: RefCell<Option<NotModeled>>,
    uncomputed: &'a Cell<Option<(CellKey, NodeId)>>,
    /// Set when a read gave a value of another workbook that the file holds.
    external: &'a Cell<bool>,
    /// The observer shown the evaluation of the table's formula, as the table cell's.
    observe: RefCell<Option<TableObserver<'a>>>,
    /// The user functions of the workbook. Those that allow trials are called.
    functions: Option<&'a calc_fml::CallableTable>,
    draws: Draws,
    /// The arrays whose place is being looked for, each with the cells it wants and whether another gave way to it.
    placing: RefCell<BTreeMap<CellKey, (GridArea, bool)>>,
    /// The arrays that are refused because their place follows from others that follow from them, with the cells they
    /// want: what these hold is not known.
    undecided: RefCell<BTreeMap<CellKey, GridArea>>,
    /// For a trial: the cells on a circular reference and those after one, and where a read of one of them is noted, or
    /// of a cell of a data table that the changed cells reach.
    kept: Option<(&'a BTreeSet<CellKey>, &'a Cell<Option<KeptRead>>)>,
}

/// The numbers that random functions draw in a substitution.
#[derive(Clone, Copy)]
enum Draws {
    /// None: they are refused.
    None,
    /// Those their cell's calculation drew.
    Kept,
    /// New ones, as in each cell of a data table.
    Anew { seed: u64, tick: u64 },
}

/// The caller's observer, shown the evaluation of the data table's formula node `formula` under
/// the substitution of `cell` as that cell's evaluation (dc-10y), unless the evaluation read a
/// cell the recalculation has yet to calculate and is discarded.
struct TableObserver<'a> {
    calculation: &'a Calculation,
    observer: &'a mut dyn ReadObserver,
    formula: Option<NodeId>,
    cell: CellKey,
}

/// The instrument of one evaluation of a data table's formula.
struct TableInstrument<'o, 'a> {
    observe: &'o mut TableObserver<'a>,
    uncomputed: &'o Cell<Option<(CellKey, NodeId)>>,
    /// Set when the evaluation read a formula a circular reference left uncalculated.
    kept_read: Option<&'o Cell<bool>>,
    /// Set when the evaluation went too deep and is run again.
    deeper: &'o Cell<Option<NodeId>>,
}

impl EvaluationObserver for TableInstrument<'_, '_> {
    /// The calls of the table's formula under a substitution are not shown: the observer knows
    /// them as the formula's own when the formula is calculated.
    fn called(&mut self, _call: calc_fml::ExecutedCall) {}

    fn returned(&mut self, report: EvaluationReport<'_>) {
        if self.uncomputed.get().is_some() || self.deeper.get().is_some() || self.kept_read.is_some_and(Cell::get) {
            return;
        }
        let evaluation =
            ObservedEvaluation::for_table_cell(self.observe.calculation, report, self.observe.cell);
        self.observe.observer.evaluated(evaluation);
    }
}

/// How many affected formulas are evaluated inside each other before the deepest is evaluated on its own.
const DEPTH: usize = 16;

fn circular() -> NotModeled {
    refusal("a data table whose substitution reaches a circular reference")
}

impl WhatIf<'_> {
    /// Whether the substitution may give the cell `at` another value.
    fn changes(&self, at: CellKey) -> bool {
        self.overrides.contains_key(&at)
            || self.affected.at(at).is_some()
            || self.affected.may_fill(self.inputs, GridArea::cell(at)).next().is_some()
    }

    /// Whether the substitution leaves nothing in the cell `at`, so that an array can fill it.
    fn cleared(&self, at: CellKey) -> bool {
        self.overrides.get(&at).is_some_and(CalcValue::is_empty)
    }

    /// Notes a read of `area` as the sheet shows it.
    fn note_kept(&self, area: GridArea) {
        let Some((circular, kept)) = self.kept else {
            return;
        };
        if self.affected.tables.iter().any(|(at, _)| area.contains(*at)) {
            kept.set(Some(KeptRead::Table));
        } else if !circular.is_empty()
            && circular.range(area.first()..=area.last()).any(|at| area.contains(*at) && !self.overrides.contains_key(at))
        {
            kept.set(Some(KeptRead::Circle));
        }
    }

    /// The value of the cell `at` under the substitution; `None` when it has none yet.
    fn cell(&self, at: CellKey) -> Result<Option<CalcValue>, NotModeled> {
        if let Some(value) = self.overrides.get(&at) {
            let filled = if value.is_empty() { self.filled_in(GridArea::cell(at)).remove(&at) } else { None };
            return match filled {
                Some(Changed::Value(filled, _)) => Ok(Some(filled)),
                Some(Changed::Unknown) => Err(self.unknown()),
                _ => Ok(Some(value.clone())),
            };
        }
        if let Some(node) = self.affected.at(at) {
            return self.value(node).map(Some);
        }
        Ok(match self.changed_in(GridArea::cell(at)).pop() {
            Some((_, Changed::Value(value, _))) => Some(value),
            Some((_, Changed::Blank)) => Some(CalcValue::empty()),
            Some((_, Changed::Unknown)) => return Err(self.unknown()),
            _ => self.base_value(at),
        })
    }

    /// Why a cell that an array may fill has no value.
    fn unknown(&self) -> NotModeled {
        self.refused.borrow().clone().unwrap_or_else(circular)
    }

    /// The value of the cell `at` as the recalculation stands, without the substitution.
    fn base_value(&self, at: CellKey) -> Option<CalcValue> {
        self.note_kept(GridArea::cell(at));
        let mut value = None;
        let mut reader = WorkbookReader::new(self.view, self.uncomputed);
        reader.read_area(
            calc_fml::ReadRequest::DEPENDENCY,
            GridArea::cell(at),
            &mut |run| {
                value = match run {
                    CellRun::Values(values) => Some(values[0].clone()),
                    CellRun::Blank(_) => Some(CalcValue::empty()),
                    CellRun::Missing(_) => None,
                };
                ControlFlow::Continue(())
            },
        );
        self.note_external(&reader);
        value
    }

    fn note_external(&self, reader: &WorkbookReader<'_>) {
        self.external.set(self.external.get() || reader.read_external_links());
    }

    /// The value the cell of the affected formula `node` shows under the substitution.
    fn value(&self, node: NodeId) -> Result<CalcValue, NotModeled> {
        self.outcome(node).map(|outcome| outcome.anchor_value())
    }

    /// What the affected formula `node` gives under the substitution, an array with the cells it fills.
    fn outcome(&self, node: NodeId) -> Result<SpillOutcome, NotModeled> {
        if let Some(held) = self.memo.borrow().get(&node) {
            return match held {
                Some(result) => result.clone(),
                None => Err(circular()),
            };
        }
        if self.depth.get() == 0 {
            // A chain of formulas may be thousands long, so it is not followed on the native stack alone.
            let mut waiting = vec![node];
            while let Some(&next) = waiting.last() {
                self.depth.set(1);
                let result = self.outcome(next);
                self.depth.set(0);
                match self.deeper.take() {
                    Some(deeper) if waiting.contains(&deeper) => return Err(circular()),
                    Some(deeper) => waiting.push(deeper),
                    None if waiting.len() == 1 => return result,
                    None => {
                        waiting.pop();
                    }
                }
            }
        }
        if self.deeper.get().is_some() {
            return Err(circular());
        }
        if self.depth.get() > DEPTH {
            self.deeper.set(Some(node));
            return Err(circular());
        }
        self.memo.borrow_mut().insert(node, None);
        self.depth.set(self.depth.get() + 1);
        let result = self.evaluate(node);
        self.depth.set(self.depth.get() - 1);
        if self.deeper.get().is_some() {
            self.memo.borrow_mut().remove(&node);
            return result;
        }
        if let Err(refused) = &result {
            self.refused
                .borrow_mut()
                .get_or_insert_with(|| refused.clone());
        }
        self.memo.borrow_mut().insert(node, Some(result.clone()));
        result
    }

    fn evaluate(&self, node: NodeId) -> Result<SpillOutcome, NotModeled> {
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        let (instance, role) = match self.state.bindings.get(&node) {
            Some(Binding::Placed(instance, role)) => (instance, *role),
            Some(Binding::Refused(refusal)) => return Err(refusal.clone()),
            Some(_) => {
                return Err(refusal(
                    "a data table whose substitution reaches another table",
                ));
            }
            None => return Err(refusal("a data table whose formula is not bound")),
        };
        let direct = self.over_ordinary_numbers(node, instance, role);
        #[cfg(not(debug_assertions))]
        if let Some(value) = direct {
            return self.placed(live_anchor(self.state, node), role, value);
        }
        let functions = self.functions.filter(|functions| instance.plan().calls_for_trials(functions));
        // Without its function a call gives #NAME?, which IFERROR and the like would turn into an ordinary value.
        // What a data table shows for one waits for Excel's answer.
        if self.kept.is_some() && functions.is_none() && instance.plan().has_user_calls() {
            return Err(NotModeled::Evaluation(EvalFault::NotModelled {
                construct: "a trial that calls a macro or an add-in",
                owner: "dc-hsa5.4",
            }));
        }
        let mut reader = WhatIfReader { what_if: self, denial: Cell::new(None) };
        let mut scratch = EvalScratch::new();
        let catalog = SnapshotCatalog::new(self.inputs);
        // The observer is taken out while the table's formula is evaluated, so the evaluations
        // of the formulas it reads under the substitution are not shown as the cell's.
        let top = self
            .observe
            .borrow()
            .as_ref()
            .and_then(|observe| observe.formula)
            == Some(node);
        let mut taken = if top {
            self.observe.borrow_mut().take()
        } else {
            None
        };
        let evaluated = {
            let mut instrument = taken.as_mut().map(|observe| TableInstrument {
                observe,
                uncomputed: self.uncomputed,
                kept_read: self.view.kept.map(|(_, read)| read),
                deeper: &self.deeper,
            });
            let mut host = WorkbookReader::new(self.view, self.uncomputed);
            host.tried = Some(&self.overrides);
            let mut services = FormulaEvaluationContext::new(
                self.mode,
                &mut reader,
                self.environment,
                Some(&mut host),
                calc_fml::ReadRequest::DEPENDENCY,
            )
            .with_catalog(&catalog);
            let sheet = instance.anchor().cell().sheet();
            if self.inputs.sheets().iter().any(|entry| entry.id() == sheet && entry.lotus_evaluation()) {
                services = services.with_lotus_evaluation();
            }
            match role {
                ArrayRole::LegacyCell => services = services.filling(1, 1),
                ArrayRole::LegacyFill(area) => services = services.filling(area.row_count(), area.column_count()),
                ArrayRole::Cell | ArrayRole::Spill => {}
            }
            if let Some(functions) = functions {
                services = services.with_functions(functions);
            }
            let at = live_anchor(self.state, node);
            let mut random = match self.draws {
                Draws::None => None,
                Draws::Kept => Some(crate::random::drawn_for(self.state, at)),
                Draws::Anew { seed, tick } => Some(RandomStream::new(seed, tick, at)),
            };
            if let Some(random) = &mut random {
                services = services.with_random(random);
            }
            if let Some(instrument) = instrument.as_mut() {
                services = services.observed_by(instrument);
            }
            let value = evaluate(EvalFrame::new(instance, &mut scratch), &mut services);
            drop(services);
            self.note_external(&host);
            value
        };
        if taken.is_some() {
            *self.observe.borrow_mut() = taken;
        }
        #[cfg(debug_assertions)]
        if let Some(direct) = direct {
            let bits = |value: &CalcValue| value.as_number().map(f64::to_bits);
            let value = evaluated.as_ref().ok();
            debug_assert_eq!(Some(&direct), value, "{:?} without the evaluator", live_anchor(self.state, node));
            debug_assert_eq!(Some(bits(&direct)), value.map(bits), "{:?}", live_anchor(self.state, node));
        }
        match evaluated {
            Ok(value) => self.placed(live_anchor(self.state, node), role, value),
            Err(fault) => Err(self
                .refused
                .borrow()
                .clone()
                .unwrap_or(NotModeled::Evaluation(fault))),
        }
    }

    /// The value of a formula over single cells that all hold numbers under the substitution
    /// ([`FormulaInstance::over_ordinary_numbers`]), as a recalculation takes it. The table's own formula
    /// has an observer, and the evaluator shows it what it does.
    fn over_ordinary_numbers(&self, node: NodeId, instance: &FormulaInstance, role: ArrayRole) -> Option<CalcValue> {
        let observed = |observe: &TableObserver<'_>| observe.formula == Some(node) && !observe.observer.is_silent();
        if !instance.plan().over_numbers()
            || role != ArrayRole::Cell
            || self.view.iterates.is_some()
            || self.view.range_refused.is_some_and(|nodes| !nodes.is_empty())
            || !self.affected.arrays.is_empty()
            || !self.state.pivot_results.cells.is_empty()
            || !self.state.pivot_results.issues.is_empty()
            || self.observe.borrow().as_ref().is_some_and(observed)
        {
            return None;
        }
        instance.over_ordinary_numbers(self.mode, |at| {
            let plain = |value: &CalcValue| value.as_number().filter(|_| value.is_plain());
            if let Some(value) = self.overrides.get(&at) {
                return plain(value);
            }
            match self.affected.at(at) {
                Some(node) => match self.outcome(node) {
                    Ok(SpillOutcome::Scalar(value)) => plain(&value),
                    _ => None,
                },
                None => {
                    self.note_kept(GridArea::cell(at));
                    self.view.plain_number(at).map(|(number, _)| number)
                }
            }
        })
    }

    /// What `value`, the result of the formula at `anchor`, puts in the cells.
    fn placed(&self, anchor: CellKey, role: ArrayRole, value: CalcValue) -> Result<SpillOutcome, NotModeled> {
        // The array of a cell of GROUPBY's result shows its first value and fills nothing, and a LAMBDA value shows
        // as an error, as in a calculation.
        let boxed = value.as_array().is_some_and(|array| array.is_boxed());
        if role == ArrayRole::Cell && value.callable_value().is_none() && value.as_array().is_some() && !boxed {
            return Err(refusal("a data table whose formula's value is an array"));
        }
        let first = |value: &CalcValue| match value.as_array() {
            Some(array) if value.callable_value().is_none() => {
                crate::spill::shown(array.get(0, 0).expect("an array has a first element"))
            }
            _ if value.callable_value().is_some() => crate::spill::shown(value),
            _ => value.clone(),
        };
        let array = value.as_array().filter(|_| !boxed && value.callable_value().is_none());
        let outcome = match (role, array) {
            _ if boxed && value.callable_value().is_none() => SpillOutcome::Scalar(first(&value)),
            (ArrayRole::LegacyFill(area), _) => SpillOutcome::Fills(crate::spill::fill_of(area, &value)?),
            (ArrayRole::Spill, Some(array)) if array.cell_count() > 1 => {
                let (extent, fits) = crate::spill::extent_of(anchor, array.shape());
                self.placing.borrow_mut().insert(anchor, (extent, false));
                let blocked = !fits || self.blocks(anchor, extent) || {
                    let array = self.array_in(anchor, extent);
                    let relied = self.placing.borrow().get(&anchor).is_some_and(|(_, relied)| *relied);
                    if array.is_none() || relied && array == Some(true) {
                        self.placing.borrow_mut().remove(&anchor);
                        self.undecided.borrow_mut().insert(anchor, extent);
                        return Err(refusal("arrays that want each other's cells under a substitution"));
                    }
                    array == Some(true)
                };
                self.placing.borrow_mut().remove(&anchor);
                let free = !blocked;
                if free {
                    SpillOutcome::Fills(crate::spill::spill_of(extent, array))
                } else {
                    SpillOutcome::Blocked { extent }
                }
            }
            _ => SpillOutcome::Scalar(first(&value)),
        };
        match outcome {
            SpillOutcome::Fills(spill) => spill.rounded(self.round).map(SpillOutcome::Fills),
            SpillOutcome::Scalar(value) => (self.round)(anchor, value).map(SpillOutcome::Scalar),
            blocked => Ok(blocked),
        }
    }

    /// Whether something other than a dynamic array stands in `extent`, which the array formula at `anchor` would fill.
    fn blocks(&self, anchor: CellKey, extent: GridArea) -> bool {
        let definitions = self.inputs.definitions();
        let tables = definitions.data_tables().iter();
        let given = |at: &CellKey| *at != anchor && extent.contains(*at) && !self.cleared(*at);
        crate::spill::stands_in(self.state, self.inputs, anchor, extent, |at| self.cleared(at))
            || self.overrides.keys().any(given)
            || definitions.arrays_meeting(extent).any(|array| {
                array.anchor() != anchor && array.kind() == calc_doc_model::ArrayKind::Legacy
            })
            || tables.filter(|table| table.area().first() != anchor).any(|table| table.area().intersection(extent).is_some())
    }

    /// Whether another array fills a cell of `extent`. The one that fills it already goes first, and of two others
    /// the one an ordinary calculation comes to first. `None` when that one's value follows from this one's place.
    fn array_in(&self, anchor: CellKey, extent: GridArea) -> Option<bool> {
        let own = self.affected.at(anchor);
        let mut held = BTreeSet::new();
        for spills in [self.view.spills, &self.state.spills] {
            for other in spills.meeting(extent).into_iter().map(|spill| spill.anchor()).filter(|other| *other != anchor) {
                if self.affected.at(other).is_none() {
                    return Some(true);
                }
                held.insert(other);
            }
        }
        for (node, _) in self.affected.reach(extent) {
            let other = live_anchor(self.state, node);
            if Some(node) == own || self.overrides.contains_key(&other) {
                continue;
            }
            let first = held.contains(&other);
            if let Some((wanted, relied)) = self.placing.borrow_mut().get_mut(&other) {
                // It is looking for its place itself. What fills these cells already has them before this one.
                if first && wanted.intersection(extent).is_some() {
                    *relied = true;
                    return Some(true);
                }
                continue;
            }
            if !first && !own.is_some_and(|own| self.affected.before(self.state, self.inputs, node, own)) {
                continue;
            }
            if matches!(self.memo.borrow().get(&node), Some(None)) {
                return None;
            }
            if matches!(self.outcome(node), Ok(SpillOutcome::Fills(spill)) if spill.area().intersection(extent).is_some()) {
                return Some(true);
            }
        }
        Some(false)
    }

    /// The blank cells of `area` that an affected array formula fills under the substitution, and those it fills
    /// only without it.
    fn filled_in(&self, area: GridArea) -> BTreeMap<CellKey, Changed> {
        let mut out = BTreeMap::new();
        if self.affected.arrays.is_empty() {
            return out;
        }
        let cleared = self.overrides.keys().any(|at| area.contains(*at) && self.cleared(*at));
        if !cleared && !crate::recalc::may_hold_blank(self.inputs, area) {
            return out;
        }
        for (node, part) in self.affected.reach(area) {
            let anchor = live_anchor(self.state, node);
            let free = |at: &CellKey| {
                *at != anchor
                    && if self.overrides.contains_key(at) { self.cleared(*at) } else { self.inputs.cell(*at).is_none() }
            };
            for spills in [self.view.spills, &self.state.spills] {
                let live = spills.get(anchor).and_then(|spill| spill.area().intersection(part));
                for at in live.into_iter().flat_map(cells_of).filter(free) {
                    out.entry(at).or_insert(Changed::Blank);
                }
            }
            // An array that is being evaluated and reads what it fills reads the blank cells it finds, and one whose
            // formula made way for a value fills nothing.
            if self.overrides.contains_key(&anchor) || matches!(self.memo.borrow().get(&node), Some(None)) {
                continue;
            }
            let outcome = self.outcome(node);
            if outcome.is_err() || self.kept.is_some_and(|(circular, _)| circular.contains(&anchor)) {
                let undecided = self.undecided.borrow().get(&anchor).and_then(|extent| extent.intersection(part));
                out.extend(undecided.into_iter().flat_map(cells_of).filter(free).map(|at| (at, Changed::Unknown)));
                for spills in [self.view.spills, &self.state.spills] {
                    let live = spills.get(anchor).and_then(|spill| spill.area().intersection(part));
                    out.extend(live.into_iter().flat_map(cells_of).filter(free).map(|at| (at, Changed::Unknown)));
                }
                continue;
            }
            if let Ok(SpillOutcome::Fills(spill)) = outcome {
                let filled = spill.area().intersection(part);
                for at in filled.into_iter().flat_map(cells_of).filter(free) {
                    out.insert(at, Changed::Value(spill.value_at(at).clone(), anchor));
                }
            }
        }
        out
    }

    /// The cells of `area` the substitution changes, with their index in row-major order, in that
    /// order: the input cells, the affected formulas' anchors in it and the cells their arrays fill.
    fn changed_in(&self, area: GridArea) -> Vec<(u64, Changed)> {
        let width = u64::from(area.column_count());
        let index = |at: CellKey| {
            u64::from(at.row() - area.first().row()) * width
                + u64::from(at.column() - area.first().column())
        };
        let mut out: Vec<_> = self
            .affected
            .within(area)
            .filter(|(at, _)| !self.overrides.contains_key(at))
            .map(|(at, node)| (index(at), Changed::Formula(node)))
            .collect();
        let formulas = out.len();
        let mut filled = self.filled_in(area);
        for at in self.overrides.keys().filter(|at| area.contains(**at)) {
            if !matches!(filled.get(at), Some(Changed::Value(..) | Changed::Unknown)) {
                filled.remove(at);
                out.push((index(*at), Changed::Input(*at)));
            }
        }
        out.extend(filled.into_iter().map(|(at, change)| (index(at), change)));
        if out.len() > formulas {
            out.sort_unstable_by_key(|(index, _)| *index);
        }
        out
    }
}

/// The formula that Excel shows in the cells a what-if table fills: `=TABLE(A2,A1)`, `=TABLE(,A1)`
/// (Excel 16.0.20625, engine case data-table), `=TABLE(,#REF!)` when the input cell was deleted.
pub fn shown_call(table: &DataTable) -> String {
    let name = |index: usize, cell: CellKey| match table.deleted()[index] {
        true => "#REF!".to_owned(),
        false => format!("{}{}", calc_fml::reference::column_letters(cell.column()), cell.row()),
    };
    match table.inputs() {
        DataTableInputs::Row(row) => format!("=TABLE({},)", name(0, row)),
        DataTableInputs::Column(column) => format!("=TABLE(,{})", name(0, column)),
        DataTableInputs::Both { row, column } => format!("=TABLE({},{})", name(0, row), name(1, column)),
    }
}

/// The cells of `area`, row by row.
pub(crate) fn cells_of(area: GridArea) -> impl Iterator<Item = CellKey> {
    let (first, last) = (area.first(), area.last());
    (first.row()..=last.row()).flat_map(move |row| {
        (first.column()..=last.column())
            .map(move |column| CellKey::new(first.sheet(), row, column).expect("a cell of the area"))
    })
}

#[derive(Clone)]
enum Changed {
    Input(CellKey),
    Formula(NodeId),
    /// A cell that the array formula of another fills under the substitution.
    Value(CalcValue, CellKey),
    /// A cell an array fills only without the substitution.
    Blank,
    /// A cell that an array fills without the substitution, and whose array has no value under it.
    Unknown,
}

/// The reader of one substituted evaluation: the input cells read as their substituted values,
/// the affected formulas as their values under the substitution, and every other cell as the
/// engine's reader gives it.
struct WhatIfReader<'w, 'a> {
    what_if: &'w WhatIf<'a>,
    /// Why the engine's reader refused a cell. Each read has a reader of its own.
    denial: Cell<Option<calc_fml::ReadDenial>>,
}

impl WhatIfReader<'_, '_> {
    fn note(&self, reader: &WorkbookReader<'_>) {
        self.what_if.note_external(reader);
        if let Some(denial) = reader.read_denial() {
            self.denial.set(Some(denial));
        }
    }
}

impl ReferenceReader for WhatIfReader<'_, '_> {
    fn read_denial(&self) -> Option<calc_fml::ReadDenial> {
        self.denial.get().or_else(|| WorkbookReader::new(self.what_if.view, self.what_if.uncomputed).read_denial())
    }

    fn read_fact(&mut self, fact: calc_fml::FactRead) {
        WorkbookReader::new(self.what_if.view, self.what_if.uncomputed).read_fact(fact);
    }

    fn read_area(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        let what_if = self.what_if;
        what_if.note_kept(area);
        let changed = what_if.changed_in(area);
        let mut base = WorkbookReader::new(what_if.view, what_if.uncomputed);
        if changed.is_empty() {
            base.read_area(request, area, sink);
            self.note(&base);
            return;
        }
        let width = u64::from(area.column_count());
        let first = area.first();
        // Reads the cells of indexes `from..to` (row-major) through the engine's reader, one row
        // segment at a time.
        let mut plain =
            |from: u64, to: u64, sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>| {
                let mut at = from;
                while at < to {
                    let row = at / width;
                    let row_end = ((row + 1) * width).min(to);
                    let segment = GridArea::new(
                        CellKey::new(
                            area.sheet(),
                            first.row() + row as u32,
                            first.column() + (at % width) as u32,
                        )
                        .expect("a cell of the area"),
                        CellKey::new(
                            area.sheet(),
                            first.row() + row as u32,
                            first.column() + ((row_end - 1) % width) as u32,
                        )
                        .expect("a cell of the area"),
                    )
                    .expect("one row of the area");
                    let mut stopped = false;
                    base.read_area(request, segment, &mut |run| {
                        let flow = sink(run);
                        stopped |= flow.is_break();
                        flow
                    });
                    if stopped {
                        return ControlFlow::Break(());
                    }
                    at = row_end;
                }
                ControlFlow::Continue(())
            };
        let mut next = 0u64;
        for (index, change) in changed {
            if plain(next, index, sink).is_break() {
                self.note(&base);
                return;
            }
            #[cfg(feature = "growth-counts")]
            crate::work_count::visit(1);
            let value = match change {
                Changed::Input(at) => Some(what_if.overrides[&at].clone()),
                Changed::Formula(node) => what_if.value(node).ok(),
                Changed::Value(value, _) => Some(value),
                Changed::Unknown => None,
                Changed::Blank => {
                    if sink(CellRun::Blank(1)).is_break() {
                        self.note(&base);
                        return;
                    }
                    next = index + 1;
                    continue;
                }
            };
            let flow = match value {
                Some(value) => sink(CellRun::Values(std::slice::from_ref(&value))),
                None => sink(CellRun::Missing(1)),
            };
            if flow.is_break() {
                self.note(&base);
                return;
            }
            next = index + 1;
        }
        let _ = plain(next, area.cell_count(), sink);
        self.note(&base);
    }

    fn is_dynamic_array(&self, anchor: CellKey) -> Option<bool> {
        WorkbookReader::new(self.what_if.view, self.what_if.uncomputed).is_dynamic_array(anchor)
    }

    fn spill_extent(&mut self, anchor: CellKey) -> SpillExtent {
        if self.what_if.overrides.contains_key(&anchor) {
            return SpillExtent::None;
        }
        if let Some(node) = self.what_if.affected.at(anchor) {
            return match self.what_if.outcome(node) {
                Ok(SpillOutcome::Fills(spill)) if !spill.is_fixed() => SpillExtent::Area(spill.area()),
                Ok(SpillOutcome::Scalar(_)) => SpillExtent::Area(GridArea::cell(anchor)),
                // Its cell shows #SPILL!, and that is what a formula finds there.
                Ok(SpillOutcome::Blocked { .. }) => SpillExtent::Area(GridArea::cell(anchor)),
                Ok(SpillOutcome::Fills(_)) | Err(_) => SpillExtent::NotModelled,
            };
        }
        let mut reader = WorkbookReader::new(self.what_if.view, self.what_if.uncomputed);
        let extent = reader.spill_extent(anchor);
        self.note(&reader);
        extent
    }

    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<calc_fml::SubtotalExclusions> {
        let mut reader = WorkbookReader::new(self.what_if.view, self.what_if.uncomputed);
        reader.tried = Some(&self.what_if.overrides);
        let mut exclusions = reader.subtotal_exclusions(area)?;
        // Of an array of subtotals the cells it fills under the substitution are left out.
        let subtotals = &self.what_if.state.subtotal_cells;
        for (at, change) in self.what_if.filled_in(area) {
            exclusions.nested_subtotals.retain(|cell| *cell != at);
            if matches!(change, Changed::Value(_, anchor) if subtotals.contains(&anchor)) {
                exclusions.nested_subtotals.push(at);
            }
        }
        Some(exclusions)
    }
}

/// Whether `at` holds no input and lies in one of the snapshot's data tables: a node of the
/// graph whose result the table gives.
pub(crate) fn is_table_cell(inputs: &ModelRoot, at: CellKey) -> bool {
    !matches!(inputs.cell(at), Some(CellInput::Formula(_)))
        && inputs.definitions().data_table_containing(at).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Prerequisite, RecalcProgress, Unobserved, WorkBudget, begin_recalc, finish, step};
    use calc_doc_model::{
        AuthoredRevision, DataTableInputs, Definitions, FiniteNumber, FormulaText, SheetEntry,
        SheetKey, SheetName, SheetVisibility, SkinLayout,
    };
    use calc_value::{ExcelText, SheetId};

    const ROWS: u32 = 40;

    /// Two tables over A1 (D and F), one over B1 (H) and one over both (J): three groups of
    /// overridden cells, and `ROWS` rows of each table.
    fn tables() -> Arc<ModelRoot> {
        let sheet = SheetId::from_parts(0, 0);
        let c = |row, column| CellKey::new(sheet, row, column).unwrap();
        let formula = |text: &str| {
            CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap())
        };
        let number = |value: u32| CellInput::Number(FiniteNumber::new(f64::from(value)).unwrap());
        let (x, y) = (c(1, 1), c(1, 2));
        let mut cells = vec![
            (x, number(5)),
            (y, number(7)),
            (c(1, 3), formula("A1*100+B1")),
        ];
        for column in [4, 6, 8] {
            cells.push((c(2, column), formula("C1+1")));
        }
        cells.push((c(2, 9), formula("SUM(A1:C1)")));
        cells.push((c(2, 10), number(3)));
        for row in 3..3 + ROWS {
            for column in [3, 5, 7, 9] {
                cells.push((c(row, column), number(row)));
            }
        }
        let table = |column, inputs| {
            let area = GridArea::new(c(3, column), c(2 + ROWS, column)).unwrap();
            DataTable::new(area, inputs).unwrap()
        };
        root_of(
            cells,
            vec![
                table(4, DataTableInputs::Column(x)),
                table(6, DataTableInputs::Column(x)),
                table(8, DataTableInputs::Column(y)),
                table(10, DataTableInputs::Both { row: x, column: y }),
            ],
        )
    }

    /// A one-sheet workbook of `cells` and `tables`.
    fn root_of(cells: Vec<(CellKey, CellInput)>, tables: Vec<DataTable>) -> Arc<ModelRoot> {
        ModelRoot::with_definitions(
            AuthoredRevision::new(0),
            vec![SheetEntry::new(
                SheetId::from_parts(0, 0),
                SheetKey::new(1),
                SheetName::new(ExcelText::from_interop_assignment("Sheet1")).unwrap(),
                SheetVisibility::Visible,
            )],
            cells,
            SkinLayout::default(),
            Definitions::new(vec![], vec![], vec![], []).with_data_tables(tables),
        )
        .unwrap()
    }

    fn table_value(state: &EngineState, row: u32, column: u32) -> f64 {
        let at = CellKey::new(SheetId::from_parts(0, 0), row, column).unwrap();
        let result = state.result(at).unwrap();
        result.calculated().unwrap().0.as_number().unwrap()
    }

    /// dc-o2rgq: the formulas an override reaches are worked out once for each group of
    /// overridden cells and not once for each table cell, and every table cell keeps its own
    /// value.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_group_of_overridden_cells_is_worked_out_once() {
        let root = tables();
        let mut state = EngineState::new(&root);
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        let progress = step(
            &state,
            &root,
            &mut work,
            WorkBudget::UNLIMITED,
            &mut Unobserved,
        );
        assert_eq!(progress, RecalcProgress::Complete);
        assert_eq!(work.table_sets.held.lock().unwrap().built, 3);
        finish(&mut state, &root, work).unwrap();
        for row in 3..3 + ROWS {
            let held = f64::from(row);
            for (column, value) in [
                (4, held * 100.0 + 8.0),
                (6, held * 100.0 + 8.0),
                (8, 501.0 + held),
                (10, 3.0 + held + 300.0 + held),
            ] {
                let found = table_value(&state, row, column);
                assert_eq!(found, value, "row {row}, column {column}");
            }
        }
    }

    /// The set held for a group is not used once an edge of the graph has changed, and the
    /// oldest sets go when those held have too many formulas, the newest never.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_held_set_ends_with_the_graph_it_was_found_in() {
        let root = tables();
        let mut state = EngineState::new(&root);
        let work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        let sheet = SheetId::from_parts(0, 0);
        let c = |row, column| CellKey::new(sheet, row, column).unwrap();
        let over = |at| BTreeMap::from([(at, CalcValue::number(1.0))]);
        let sets = &work.table_sets;
        let first = sets.get(&state, &root, &over(c(1, 1)), true);
        assert_eq!(first.at(c(1, 3)), state.node_at(c(1, 3)));
        assert!(first.at(c(1, 2)).is_none());
        assert!(Arc::ptr_eq(
            &first,
            &sets.get(&state, &root, &over(c(1, 1)), true)
        ));
        // C1 no longer reads anything: A1 reaches it no more.
        let node = state.node_at(c(1, 3)).unwrap();
        state.set_prerequisites(&root, node, Vec::new()).unwrap();
        let second = sets.get(&state, &root, &over(c(1, 1)), true);
        assert!(second.at(c(1, 3)).is_none());
        let third = sets.get(&state, &root, &over(c(1, 2)), true);
        let mut held = sets.held.lock().unwrap();
        held.trim(second.cells.len() + third.cells.len());
        assert_eq!(held.sets.len(), 2);
        held.trim(second.cells.len() + third.cells.len() - 1);
        assert_eq!(held.sets.len(), 1);
        held.trim(0);
        assert!(Arc::ptr_eq(&held.sets[0].1, &third));
    }

    /// An edge filed between two steps of one recalculation, as an early publication files a
    /// formula's dynamic reads: the table cells after it use a set that has it. B1 reaches A1
    /// only through INDIRECT, which a first calculation files at its end; the table cells know it
    /// before that (dc-2p221).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_edge_filed_between_table_cells_ends_the_held_set() {
        let sheet = SheetId::from_parts(0, 0);
        let c = |row, column| CellKey::new(sheet, row, column).unwrap();
        let formula = |text: &str| {
            CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap())
        };
        let number = |value: f64| CellInput::Number(FiniteNumber::new(value).unwrap());
        let area = GridArea::new(c(3, 4), c(5, 4)).unwrap();
        let root = root_of(
            vec![
                (c(1, 1), number(5.0)),
                (c(1, 2), formula("INDIRECT(\"A1\")*2")),
                (c(2, 4), formula("B1+1")),
                (c(3, 3), number(1.0)),
                (c(4, 3), number(2.0)),
                (c(5, 3), number(3.0)),
            ],
            vec![DataTable::new(area, DataTableInputs::Column(c(1, 1))).unwrap()],
        );
        let mut state = EngineState::new(&root);
        let mut work = begin_recalc(&mut state, &root, NumericMode::Fast).unwrap();
        // B1, D2 and D3.
        let budget = WorkBudget::evaluations(3);
        let progress = step(&state, &root, &mut work, budget, &mut Unobserved);
        assert_eq!(progress, RecalcProgress::Pending { remaining: 2 });
        assert_eq!(work.table_sets.held.lock().unwrap().built, 1);
        let reader = state.node_at(c(1, 2)).unwrap();
        state.set_dynamic(reader, vec![Prerequisite::Cell(c(1, 1))]);
        let budget = WorkBudget::UNLIMITED;
        let progress = step(&state, &root, &mut work, budget, &mut Unobserved);
        assert_eq!(progress, RecalcProgress::Complete);
        assert_eq!(work.table_sets.held.lock().unwrap().built, 2);
        finish(&mut state, &root, work).unwrap();
        assert_eq!(table_value(&state, 3, 4), 3.0);
        assert_eq!(table_value(&state, 4, 4), 5.0);
        assert_eq!(table_value(&state, 5, 4), 7.0);
    }

    /// The cells of an area are found in row-major order, and only those of the area.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_affected_cells_of_an_area_are_those_a_scan_finds() {
        let sheets = [SheetId::from_parts(0, 0), SheetId::from_parts(1, 0)];
        let mut cells = Vec::new();
        for sheet in sheets {
            for row in 1..=9u32 {
                for column in 1..=9u32 {
                    if (row * 7 + column * 5) % 4 == 0 {
                        let id = NodeId::from_parts(cells.len() as u32, 1);
                        cells.push((CellKey::new(sheet, row, column).unwrap(), id));
                    }
                }
            }
        }
        let set = Affected { cells, ..Affected::default() };
        for sheet in sheets {
            for (top, left) in (1..=9).flat_map(|top| (1..=9).map(move |left| (top, left))) {
                for (bottom, right) in [(top, left), (top, 9), (9, left), (9, 9)] {
                    let area = GridArea::new(
                        CellKey::new(sheet, top, left).unwrap(),
                        CellKey::new(sheet, bottom, right).unwrap(),
                    )
                    .unwrap();
                    let scan: Vec<_> = set
                        .cells
                        .iter()
                        .copied()
                        .filter(|(at, _)| area.contains(*at))
                        .collect();
                    assert_eq!(set.within(area).collect::<Vec<_>>(), scan);
                }
            }
        }
        for (at, node) in &set.cells {
            assert_eq!(set.at(*at), Some(*node));
        }
    }
}
