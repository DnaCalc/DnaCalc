//! Budgeted callers may calculate the ordinary graph of a retained model without live providers.
use crate::{HostProgress, HostState, ReadObserver, WorkBudget};
use calc_doc_model::{CellInput, FormulaForm, ModelRoot};
use calc_engine::{CalcScope, EvalSelection, Prerequisite};
use calc_value::{CellKey, GridArea};
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

/// A preview the host cannot authorize, with the work package that owns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrialUnavailable {
    /// The work package that owns the missing behaviour.
    pub owner: String,
    /// What is not available.
    pub what: String,
}

/// Why [`TrialGraph::restrict`] stopped: the preview is unavailable, or the caller's `visit` refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrialError<E> {
    /// The host cannot authorize this preview.
    Unavailable(TrialUnavailable),
    /// The caller's visit callback refused.
    Visit(E),
}

/// Formula bindings for a retained model. No formula can advance before the requested scope is checked.
pub struct TrialGraph {
    host: HostState,
}

impl TrialGraph {
    /// Bind the graph of the retained model before evaluating any formula.
    pub fn bind(source: &HostState, model: Arc<ModelRoot>) -> Result<Self, TrialUnavailable> {
        if source.loaded.has_vba_project()
            || source
                .loaded
                .sheets()
                .iter()
                .any(|sheet| sheet.is_macro_sheet())
        {
            return Err(unavailable(
                "workbooks containing executable macro projects or sheets",
            ));
        }
        let mut host = source.isolated_at(model);
        // Known here so that `excluded` keeps every formula that calls one out. Without them it would show #NAME?,
        // before and after alike, and a change would seem to have no results.
        host.set_user_functions(source.base_functions.clone());
        crate::calculate_full(&mut host);
        match crate::step(
            &mut host,
            WorkBudget::evaluations(0),
            &mut crate::Unobserved,
        ) {
            HostProgress::Calculating { .. }
            | HostProgress::Published(_)
            | HostProgress::Current => {}
            _ => return Err(unavailable("a workbook whose calculation cannot start")),
        }
        Ok(Self { host })
    }

    fn excluded(&self) -> impl Iterator<Item = (CellKey, &'static str)> + '_ {
        self.host.engine.nodes().filter_map(|node| {
            let reason = match self.host.engine.instance(node.id()) {
                None => "unbound formulas and what-if data tables",
                Some(instance) => {
                    let plan = instance.plan();
                    if plan.reads_volatile_inputs() {
                        "volatile formulas"
                    } else if plan.may_call(self.host.user_functions())
                        || plan.reads_external_links()
                        || plan
                            .calls()
                            .any(|call| call.spelling().eq_ignore_ascii_case("RTD"))
                    {
                        "user functions, RTD and external workbook links"
                    } else {
                        return None;
                    }
                }
            };
            Some((node.anchor(), reason))
        })
    }

    /// The reason a full calculation of this snapshot would be refused.
    pub fn whole_refusal(&self) -> Option<&'static str> {
        self.excluded().next().map(|(_, reason)| reason)
    }

    /// True when a partial calculation can use scalar graph edges to delimit the effects.
    pub fn scalar_graph(&self) -> bool {
        self.host.model.definitions().arrays().next().is_none()
            && self.host.model.definitions().data_tables().is_empty()
            && self.host.engine.nodes().all(|node| {
                !matches!(self.host.model.cell(node.anchor()),
                    Some(CellInput::Formula(formula)) if formula.form() == FormulaForm::Dynamic)
            })
    }

    /// Follow direct and transitive placed readers of scalar writes.
    pub fn readers_of<E>(
        &self,
        writes: &[CellKey],
        visit: &mut dyn FnMut() -> Result<(), E>,
    ) -> Result<BTreeSet<CellKey>, E> {
        let mut affected = BTreeSet::new();
        let mut pending: VecDeque<_> = writes.iter().copied().collect();
        while let Some(at) = pending.pop_front() {
            if !affected.insert(at) {
                continue;
            }
            visit()?;
            pending.extend(
                self.host
                    .engine
                    .readers_of_area(&self.host.model, GridArea::cell(at)),
            );
        }
        Ok(affected)
    }

    /// Authorize a whole snapshot calculation when its plans are safe in isolation.
    pub fn whole(self) -> Result<CalculationTrial, TrialUnavailable> {
        if let Some(reason) = self.whole_refusal() {
            return Err(unavailable(reason));
        }
        Ok(CalculationTrial {
            host: self.host,
            empty: false,
        })
    }

    /// Authorize the selected formulas and the placed formula prerequisites they read.
    /// When other formulas may spill, verify actual reads and output footprints before
    /// reporting isolated effects.
    pub fn restrict<E>(
        mut self,
        outputs: &BTreeSet<CellKey>,
        visit: &mut dyn FnMut() -> Result<(), E>,
    ) -> Result<CalculationTrial, TrialError<E>> {
        let mut cells = BTreeSet::new();
        let mut pending: VecDeque<_> = outputs.iter().copied().collect();
        while let Some(at) = pending.pop_front() {
            let Some(node) = self
                .host
                .engine
                .node_at(at)
                .and_then(|id| self.host.engine.node(id))
            else {
                continue;
            };
            if !cells.insert(at) {
                continue;
            }
            if self
                .host
                .model
                .definitions()
                .array_containing(at)
                .is_some_and(|array| {
                    array.kind() == calc_doc_model::ArrayKind::Legacy
                        && array.area().cell_count() > 1
                })
            {
                return Err(TrialError::Unavailable(unavailable("a scoped formula in a multi-cell legacy array")));
            }
            visit().map_err(TrialError::Visit)?;
            for edge in node.prerequisites().unwrap_or_default() {
                let areas = match *edge {
                    Prerequisite::Name(_) => continue,
                    Prerequisite::Cell(cell) => vec![GridArea::cell(cell)],
                    Prerequisite::Area(area) => vec![area],
                    Prerequisite::AxisValue(interval) => vec![interval.area()],
                    Prerequisite::SheetSpan(span) => {
                        let area = span.target();
                        span.sheets(&self.host.model)
                            .into_iter()
                            .flatten()
                            .filter_map(|sheet| {
                                let cell = |at: CellKey| {
                                    CellKey::new(sheet.id(), at.row(), at.column()).ok()
                                };
                                GridArea::new(cell(area.first())?, cell(area.last())?).ok()
                            })
                            .collect()
                    }
                };
                for area in areas {
                    visit().map_err(TrialError::Visit)?;
                    pending.extend(self.host.engine.anchors_in(area));
                }
            }
        }
        if let Some((_, effect)) = self.excluded().find(|(at, _)| cells.contains(at)) {
            return Err(TrialError::Unavailable(unavailable(effect)));
        }
        self.host.work = None;
        if cells.is_empty() {
            return Ok(CalculationTrial {
                host: self.host,
                empty: true,
            });
        }
        let scope = CalcScope::Range(cells.into_iter().map(GridArea::cell).collect());
        self.host.requested_calculation = Some((scope, EvalSelection::DirtyAndVolatile));
        self.host.calculate_requested = true;
        Ok(CalculationTrial {
            host: self.host,
            empty: false,
        })
    }
}

/// A private result destination for consequence review with no workbook edit or provider API.
pub struct CalculationTrial {
    host: HostState,
    empty: bool,
}

impl CalculationTrial {
    /// Advance the ordinary host calculation under the caller's budget.
    pub fn advance(&mut self, budget: WorkBudget, observer: &mut dyn ReadObserver) -> HostProgress {
        if self.empty {
            return HostProgress::Current;
        }
        crate::step(&mut self.host, budget, observer)
    }

    /// Whether the requested scope published its completed generation.
    pub fn is_complete(&self) -> bool {
        self.empty || self.host.work.is_none() && self.host.published == Some(self.host.revision())
    }

    /// The disposable host, for projections against the retained model.
    pub fn host(&self) -> &HostState {
        &self.host
    }

    /// The formula anchors in the bound graph.
    pub fn anchors(&self) -> impl Iterator<Item = CellKey> + '_ {
        self.host.engine.nodes().map(|node| node.anchor())
    }

    /// The result spill areas of the trial's calculation.
    pub fn spills(&self) -> impl Iterator<Item = GridArea> + '_ {
        self.host.engine.standing_spills().map(|spill| spill.area())
    }

    /// Whether this trial installed or attempted a multi-cell output.
    pub fn has_spill_effect(&self) -> bool {
        self.spills().any(|area| area.cell_count() > 1)
            || self
                .anchors()
                .any(|at| self.host.engine.blocked_spill_area(at).is_some())
    }
}

fn unavailable(what: &str) -> TrialUnavailable {
    TrialUnavailable {
        owner: "dc-zh096".into(),
        what: format!("Value preview for {what}"),
    }
}
