//! The published generation: each formula cell's result with its provenance, and the value delta
//! a finished recalculation publishes.

use calc_doc_model::{AuthoredRevision, FileCached};
use calc_fml::{CompileError, EvalFault};
use calc_value::{CalcValue, CellKey, CoreRef, GridArea, NodeId, NumericMode, NumericTargetId};
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

/// The identity of one recalculation: the engine state issues the next tick each time a
/// recalculation begins, counting up from 1, so every result a recalculation publishes names the
/// one recalculation that produced it. A recalculation that fails or is refused after it began
/// still used its tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalcTick(u64);

impl CalcTick {
    pub(crate) const fn new(value: u64) -> Self {
        CalcTick(value)
    }

    /// Return the underlying calculation sequence number.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// How a result was calculated: from the authored inputs of `revision`, by the recalculation
/// `tick`, under the numeric `mode`, whose Exact form carries the Excel target it reproduces.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Calculation {
    revision: AuthoredRevision,
    tick: CalcTick,
    /// Shared by every result of the recalculation (dc-dxm): an Exact mode names its Excel target
    /// in four strings, and each formula's result carries its calculation.
    mode: Arc<NumericMode>,
    /// The result read values another workbook's link caches, directly or through the formulas
    /// it read (dc-ylr): it is calculated, from inputs that are the file's cache of the other
    /// book rather than live ones.
    external_links: bool,
    /// The result is the value the circular-reference rule holds (dc-y2o.1): with iteration off,
    /// a formula on a circular reference, or one that reads such a formula, is not evaluated and
    /// keeps what its cell held, as Excel keeps it. The value is the rule's, not an evaluation's.
    circular_rule: bool,
    /// An evaluation by this engine gave the value the rule holds: an earlier calculation, or the
    /// one of the formula's entry, its own cell read as 0.
    evaluated_hold: bool,
    stamp: Option<Arc<crate::contract::ResultStamp>>,
    // Iteration can read an RTD topic without producing a reusable certificate.
    uncertified_rtd_reads: Option<Arc<[calc_fml::RtdRead]>>,
}

impl Calculation {
    pub(crate) fn new(revision: AuthoredRevision, tick: CalcTick, mode: NumericMode) -> Self {
        Calculation {
            revision,
            tick,
            mode: Arc::new(mode),
            external_links: false,
            circular_rule: false,
            evaluated_hold: false,
            stamp: None,
            uncertified_rtd_reads: None,
        }
    }

    /// Borrow the result's certificate and provenance stamp, when present.
    pub fn stamp(&self) -> Option<&crate::contract::ResultStamp> {
        self.stamp.as_deref()
    }
    pub(crate) fn set_stamp(&mut self, stamp: crate::contract::ResultStamp) {
        self.stamp = Some(Arc::new(stamp));
    }

    /// This calculation, marked as the circular-reference rule's (dc-y2o.1).
    pub(crate) fn with_circular_rule(mut self) -> Self {
        self.circular_rule = true;
        self
    }

    /// This calculation, marked as the rule's hold of a value an evaluation gave.
    pub(crate) fn with_evaluated_hold(mut self) -> Self {
        self.circular_rule = true;
        self.evaluated_hold = true;
        self
    }

    /// Whether an evaluation by this engine gave the value the circular-reference rule holds, and
    /// not the 0 of a formula entered since its last result or a value stored in the file. Excel
    /// holds it too: `=SUM(1:1)` entered into an empty cell of row 1 under manual calculation
    /// shows the sum of the others, its own cell read as 0, and still does after a full
    /// calculation.
    pub fn holds_an_evaluation(&self) -> bool {
        self.evaluated_hold
    }

    /// Whether the value is the one the circular-reference rule holds with iteration off
    /// (dc-y2o.1): the formula is on a circular reference, or reads one, and was not evaluated; it
    /// shows what its cell held (the value this engine last calculated for it, else the value
    /// the file stored, else an empty text), or 0 when it was entered since its last result.
    pub fn held_by_circular_rule(&self) -> bool {
        self.circular_rule
    }

    /// This calculation, marked as reading values another workbook's link caches.
    pub(crate) fn with_external_links(mut self) -> Self {
        self.external_links = true;
        self
    }

    /// Whether the result read values another workbook's link caches, directly or through the
    /// formulas it read, rather than only live inputs (dc-ylr).
    pub fn reads_external_links(&self) -> bool {
        self.external_links
    }

    /// The authored revision whose inputs the calculation read.
    pub fn revision(&self) -> AuthoredRevision {
        self.revision
    }

    /// Return the tick of the calculation that produced this evidence.
    pub fn tick(&self) -> CalcTick {
        self.tick
    }

    /// Return the arithmetic policy used by that calculation.
    pub fn mode(&self) -> &NumericMode {
        &self.mode
    }

    /// The Excel target of an Exact calculation; `None` under Fast.
    pub fn target(&self) -> Option<&NumericTargetId> {
        self.mode.target()
    }
}

/// Why a formula's result is not modelled. Each is a typed refusal: the formula is reported as
/// not calculated and has no value.
#[derive(Clone, Debug, PartialEq)]
pub enum NotModeled {
    /// The formula's text is not valid UTF-16 (it holds an unpaired surrogate), so it was not
    /// parsed.
    FormulaText,
    /// CalcFml refused to compile the formula.
    Compile(CompileError),
    /// CalcFml's evaluation returned a typed refusal. A formula that reads a cell whose result is
    /// not calculated (a file cache, or a result not modelled) is refused here as
    /// [`EvalFault::MissingInput`].
    Evaluation(EvalFault),
    /// The evaluation returned a value a cell cannot hold as calculated here: a reference,
    /// an empty or omitted value, or an unqualified nonfinite number (an array result is
    /// shown by its anchor and spills, `spill.rs`).
    Result(CalcValue),
}

impl NotModeled {
    /// The calculated value `value`, or the refusal of a value a cell cannot hold as calculated
    /// here.
    pub(crate) fn publishable(value: CalcValue) -> Result<CalcValue, NotModeled> {
        // Expression results retain callable identity. A cell publishes its worksheet face,
        // using the same projection as spill cells (retained fn2 q017–020).
        let value = if value.callable_value().is_some() {
            crate::spill::shown(&value)
        } else {
            value
        };
        let held = value.callable_value().is_none()
            && match value.core_ref() {
                CoreRef::Number(number) => number.is_finite() || value.is_excel_overflow(),
                CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Error(_) => true,
                CoreRef::Empty | CoreRef::Missing | CoreRef::Array(_) | CoreRef::Reference(_) => {
                    false
                }
            };
        if held {
            Ok(value)
        } else {
            Err(NotModeled::Result(value))
        }
    }
}

impl fmt::Display for NotModeled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotModeled::FormulaText => f.write_str("the formula text holds an unpaired surrogate"),
            NotModeled::Compile(error) => write!(f, "CalcFml refused to compile it: {error:?}"),
            NotModeled::Evaluation(fault) => write!(f, "CalcFml refused to evaluate it: {fault:?}"),
            NotModeled::Result(value) => {
                write!(f, "it evaluated to a value no cell holds here: {value:?}")
            }
        }
    }
}

/// A formula cell's published result.
#[derive(Clone, Debug, PartialEq)]
pub enum FormulaResult {
    /// The value this engine calculated through CalcFml.
    Calculated {
        /// Value produced by formula calculation.
        value: CalcValue,
        /// Evidence for the calculation that produced the value.
        calculation: Calculation,
    },
    /// The result a file stored for the formula. Nothing here calculated it: it never counts as
    /// calculated. Iteration starts and admitted scalar boundary reads retain its imported
    /// qualification rather than assigning it a producing invocation.
    FileCached(FileCached),
    /// The calculation refused the formula; it has no value.
    NotModeled {
        /// Typed refusal returned by the formula calculation.
        refusal: NotModeled,
        /// Evidence for the calculation attempt that returned the refusal.
        calculation: Calculation,
    },
}

impl FormulaResult {
    /// Whether the formula was refused only because a cell it reads has no value yet.
    pub fn awaits_another_cell(&self) -> bool {
        match self {
            Self::NotModeled {
                refusal: NotModeled::Evaluation(fault),
                ..
            } => {
                matches!(fault, EvalFault::MissingInput { .. })
                    || *fault == crate::read::not_calculated_yet()
            }
            _ => false,
        }
    }

    /// Keep a historical display value without carrying a reusable read certificate.
    pub(crate) fn without_stamp(mut self) -> Self {
        match &mut self {
            Self::Calculated { calculation, .. } | Self::NotModeled { calculation, .. } => {
                calculation.stamp = None;
                calculation.uncertified_rtd_reads = None;
            }
            Self::FileCached(_) => {}
        }
        self
    }
    /// Borrow the result's certificate and provenance stamp, when present.
    pub fn stamp(&self) -> Option<&crate::contract::ResultStamp> {
        self.shared_stamp().map(Arc::as_ref)
    }

    pub(crate) fn shared_stamp(&self) -> Option<&Arc<crate::contract::ResultStamp>> {
        match self {
            Self::Calculated { calculation, .. } | Self::NotModeled { calculation, .. } => {
                calculation.stamp.as_ref()
            }
            Self::FileCached(_) => None,
        }
    }
    /// RTD reads observed by the calculation, including iterative results without a certificate.
    pub fn rtd_reads(&self) -> &[calc_fml::RtdRead] {
        match self {
            Self::Calculated { calculation, .. } | Self::NotModeled { calculation, .. } => {
                match calculation.stamp() {
                    Some(stamp) => &stamp.reads.external_inputs,
                    None => calculation
                        .uncertified_rtd_reads
                        .as_deref()
                        .unwrap_or_default(),
                }
            }
            Self::FileCached(_) => &[],
        }
    }

    pub(crate) fn retain_uncertified_rtd_reads(&mut self, reads: &[calc_fml::RtdRead]) {
        if reads.is_empty() {
            return;
        }
        if let Self::Calculated { calculation, .. } | Self::NotModeled { calculation, .. } = self {
            calculation.uncertified_rtd_reads = Some(Arc::from(reads));
        }
    }
    pub(crate) fn rebase_occupancy(&mut self, occupancy: impl Fn(GridArea) -> u64) {
        match self {
            Self::Calculated { calculation, .. } | Self::NotModeled { calculation, .. } => {
                if let Some(stamp) = calculation
                    .stamp
                    .as_mut()
                    .filter(|stamp| !stamp.reads.absences.is_empty())
                {
                    for proof in &mut Arc::make_mut(stamp).reads.absences {
                        // Publication has validated every exact blank run against the final
                        // producer cut. Candidate-time uncertainty is now discharged.
                        proof.occupancy = occupancy(proof.region);
                        if proof.cached.is_none() {
                            proof.pending_producers = 0;
                        }
                    }
                }
            }
            Self::FileCached(_) => {}
        }
    }
    pub(crate) fn set_stamp(&mut self, stamp: crate::contract::ResultStamp) {
        match self {
            Self::Calculated { calculation, .. } | Self::NotModeled { calculation, .. } => {
                calculation.set_stamp(stamp)
            }
            Self::FileCached(_) => {}
        }
    }

    /// The value, when this engine calculated it.
    pub fn calculated(&self) -> Option<(&CalcValue, &Calculation)> {
        match self {
            FormulaResult::Calculated { value, calculation } => Some((value, calculation)),
            FormulaResult::FileCached(_) | FormulaResult::NotModeled { .. } => None,
        }
    }
}

/// One change a finished recalculation published, at a formula cell.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueChange {
    /// The node at `at` was evaluated, and [`crate::EngineState::result`] gives its result now
    /// published (dc-dxm: the delta names the cell, and no longer holds a copy of every result).
    Published {
        /// Cell where the result was published.
        at: CellKey,
        /// Node whose value was published.
        node: NodeId,
    },
    /// The formula at `at` was removed by an edit committed before the recalculation; its result
    /// is no longer published.
    Removed {
        /// Cell whose result was removed.
        at: CellKey,
        /// Node whose result was removed.
        node: NodeId,
    },
}

/// A change to the cells an array formula's result fills beside its anchor, which a finished
/// recalculation published: the area its published spill filled before and fills after (`None`
/// when it filled or fills only its anchor, was blocked, or was refused).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpillChange {
    /// Cell anchoring the spill.
    pub anchor: CellKey,
    /// Previous spill footprint, if any.
    pub before: Option<GridArea>,
    /// Published spill footprint, if any.
    pub after: Option<GridArea>,
}

/// Two consecutive published states of one formula result.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultDifference {
    pub at: CellKey,
    /// Producing anchor for a value installed in a spill follower.
    pub spill_anchor: Option<CellKey>,
    pub before: Option<FormulaResult>,
    pub after: Option<FormulaResult>,
}

/// Optional, bounded evidence captured at publication, with the count before truncation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultDifferences {
    pub total: u64,
    pub changes: Vec<ResultDifference>,
    /// Some spill followers exceeded the inspection limit.
    pub followers_limited: bool,
}

impl ResultDifferences {
    pub(crate) fn record(
        &mut self,
        at: CellKey,
        before: Option<&FormulaResult>,
        after: Option<&FormulaResult>,
    ) {
        let old = displayed_value(before);
        let new = displayed_value(after);
        let same = match (old.as_deref(), new.as_deref()) {
            (Some(a), Some(b)) => match (a.core_ref(), b.core_ref()) {
                (CoreRef::Number(a), CoreRef::Number(b)) => a.to_bits() == b.to_bits(),
                _ => a == b,
            },
            (None, None) => before.is_none() == after.is_none(),
            _ => false,
        };
        if same {
            return;
        }
        self.total += 1;
        if self.changes.len() < 100 {
            self.changes.push(ResultDifference {
                at,
                spill_anchor: None,
                before: before.cloned().map(FormulaResult::without_stamp),
                after: after.cloned().map(FormulaResult::without_stamp),
            });
        }
    }
}

/// Previous spills and changed anchors in a single publication.
#[derive(Default)]
pub(crate) struct SpillDifferences {
    previous: crate::spill::SpillIndex,
    calculations: std::collections::BTreeMap<CellKey, Calculation>,
    installed: Vec<CellKey>,
}

impl SpillDifferences {
    pub(crate) fn stage(
        &mut self,
        previous: Option<crate::Spill>,
        result: Option<&FormulaResult>,
        installed: Option<GridArea>,
    ) {
        if let Some(previous) = previous
            && let Some((_, calculation)) = result.and_then(FormulaResult::calculated)
        {
            self.calculations
                .insert(previous.anchor(), calculation.clone());
            self.previous.insert(previous);
        }
        if let Some(area) = installed {
            self.installed.push(area.first());
        }
    }

    pub(crate) fn record(
        self,
        differences: &mut ResultDifferences,
        engine: &crate::EngineState,
        inputs: &calc_doc_model::ModelRoot,
    ) {
        const LIMIT: usize = 65_536;
        let mut seen = std::collections::BTreeSet::new();
        let after = self
            .installed
            .iter()
            .filter_map(|&at| engine.spills.get(at));
        for spill in self.previous.iter().chain(after) {
            let area = spill.area();
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    let at = CellKey::new(area.sheet(), row, column).expect("a cell in a spill");
                    if at == spill.anchor() || inputs.cell(at).is_some() {
                        continue;
                    }
                    if seen.contains(&at) {
                        continue;
                    }
                    if seen.len() == LIMIT {
                        differences.followers_limited = true;
                        return;
                    }
                    seen.insert(at);
                    let before = self.previous.covering(at);
                    let after = engine.spills.covering(at);
                    let make_result = |spill: &crate::Spill, calculation: &Calculation| {
                        FormulaResult::Calculated {
                            value: spill.value_at(at).clone(),
                            calculation: calculation.clone(),
                        }
                    };
                    let old = before.and_then(|spill| {
                        self.calculations
                            .get(&spill.anchor())
                            .map(|calc| make_result(spill, calc))
                    });
                    let new = after.and_then(|spill| {
                        engine
                            .result(spill.anchor())
                            .and_then(FormulaResult::calculated)
                            .map(|(_, calc)| make_result(spill, calc))
                    });
                    let retained = differences.changes.len();
                    differences.record(at, old.as_ref(), new.as_ref());
                    if let Some(change) = differences.changes.get_mut(retained) {
                        change.spill_anchor = after.or(before).map(crate::Spill::anchor);
                    }
                }
            }
        }
    }
}

fn displayed_value(result: Option<&FormulaResult>) -> Option<Cow<'_, CalcValue>> {
    match result? {
        FormulaResult::Calculated { value, .. } => Some(Cow::Borrowed(value)),
        FormulaResult::FileCached(cache) => Some(Cow::Owned(cache.value().to_value())),
        FormulaResult::NotModeled { .. } => None,
    }
}

/// What one finished recalculation published, in the order of the cells (sheet ID, then row,
/// then column).
#[derive(Clone, Debug, PartialEq)]
pub struct ValueDelta {
    revision: AuthoredRevision,
    tick: CalcTick,
    changes: Vec<ValueChange>,
    spill_changes: Vec<SpillChange>,
    completion: Option<crate::contract::CompletionReceipt>,
    events: Vec<crate::contract::CalcEvent>,
    differences: Option<ResultDifferences>,
}

impl ValueDelta {
    pub(crate) fn new(
        revision: AuthoredRevision,
        tick: CalcTick,
        changes: Vec<ValueChange>,
    ) -> Self {
        ValueDelta {
            revision,
            tick,
            changes,
            spill_changes: Vec::new(),
            completion: None,
            events: Vec::new(),
            differences: None,
        }
    }

    pub(crate) fn with_events(mut self, events: Vec<crate::contract::CalcEvent>) -> Self {
        self.events = events;
        self
    }
    /// Borrow the lifecycle events emitted during the calculation.
    pub fn events(&self) -> &[crate::contract::CalcEvent] {
        &self.events
    }

    pub(crate) fn with_completion(
        mut self,
        completion: crate::contract::CompletionReceipt,
    ) -> Self {
        self.completion = Some(completion);
        self
    }
    /// The unit installed by this delta, including a nonterminal scalar publication.
    pub fn publication(&self) -> Option<crate::contract::PublicationUnitId> {
        self.events.iter().find_map(|event| match event {
            crate::contract::CalcEvent::Published(unit) => Some(*unit),
            _ => None,
        })
    }
    /// Borrow the terminal receipt attached to this publication, if present.
    pub fn completion(&self) -> Option<&crate::contract::CompletionReceipt> {
        self.completion.as_ref()
    }

    pub(crate) fn with_spill_changes(self, spill_changes: Vec<SpillChange>) -> Self {
        ValueDelta {
            spill_changes,
            ..self
        }
    }

    /// The anchors whose published spill areas changed, in anchor order. A cell a spill gained or
    /// lost changed its value though it holds no formula.
    pub fn spill_changes(&self) -> &[SpillChange] {
        &self.spill_changes
    }

    /// The authored revision the recalculation calculated.
    pub fn revision(&self) -> AuthoredRevision {
        self.revision
    }

    /// Return the tick attached to this calculation.
    pub fn tick(&self) -> CalcTick {
        self.tick
    }

    /// Borrow the value changes recorded for this calculation.
    pub fn changes(&self) -> &[ValueChange] {
        &self.changes
    }

    pub(crate) fn with_differences(mut self, mut differences: Option<ResultDifferences>) -> Self {
        if let Some(evidence) = &mut differences {
            evidence.changes.sort_unstable_by_key(|change| change.at);
        }
        self.differences = differences;
        self
    }

    /// Value differences retained by an observing owner.
    pub fn differences(&self) -> Option<&ResultDifferences> {
        self.differences.as_ref()
    }
}

/// [`crate::EngineState::with_file_caches`] was given a cached result for a cell that holds no
/// formula in the snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CacheWithoutFormula {
    /// Cell holding the associated formula or result.
    pub at: CellKey,
}

impl fmt::Display for CacheWithoutFormula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a cached result was given for {:?}, which holds no formula",
            self.at
        )
    }
}

impl std::error::Error for CacheWithoutFormula {}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_value::{CalcArray, WorksheetErrorCode};

    /// Cells hold finite numbers, qualified Excel rounding encodings, texts, logicals and errors.
    /// An ordinary NaN with the same encoding as a qualified result is still refused.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_scalar_values_are_published() {
        for held in [
            CalcValue::number(2.5),
            CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap(),
            CalcValue::logical(true),
            CalcValue::error(WorksheetErrorCode::Div0),
            CalcValue::text(calc_value::ExcelText::from_interop_assignment("a")),
        ] {
            assert_eq!(NotModeled::publishable(held.clone()), Ok(held));
        }
        let array = CalcValue::array(
            CalcArray::from_rows(vec![vec![CalcValue::number(1.0), CalcValue::number(2.0)]])
                .expect("an array"),
        );
        for refused in [
            CalcValue::number(f64::INFINITY),
            CalcValue::number(f64::NAN),
            CalcValue::number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)),
            CalcValue::number(f64::from_bits(0xfff0_0000_0000_000a)),
            CalcValue::empty(),
            CalcValue::missing(),
            array,
        ] {
            assert!(matches!(
                NotModeled::publishable(refused),
                Err(NotModeled::Result(_))
            ));
        }
    }
}
