//! Driving the engine's recalculation of the current revision. A recalculation is not part of an
//! edit's transaction (plan 3.3): a committed edit stays whatever the recalculation does.

use crate::state::HostState;
use calc_doc::CalcMode;
use calc_engine::{
    ReadObserver, RecalcFailure, RecalcProgress, StartError, ValueDelta, WorkBudget,
};
use std::fmt;

/// Why a recalculation stopped before completion. Committed edits and previously installed
/// publication units stay, and [`crate::project`] labels every calculated result or refusal the recalculation
/// would have replaced as stale ([`crate::StaleCause::RecalcFailed`] until an edit commits, then
/// [`crate::StaleCause::AwaitingRecalc`]) until one publishes. A failure does not make a file
/// cache stale: one stays a file cache while no edit since the workbook was opened has changed
/// an input or a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecalcFailed {
    /// The engine refused to begin it ([`calc_engine::begin_recalc`]), such as for a circular
    /// reference among the formulas it would calculate.
    Refused(StartError),
    /// It began and failed before completing ([`calc_engine::step`] and
    /// [`calc_engine::finish`]), such as when the caller's read observer stopped it.
    Failed(RecalcFailure),
}

impl fmt::Display for RecalcFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecalcFailed::Refused(error) => write!(f, "the recalculation was refused: {error}"),
            RecalcFailed::Failed(failure) => write!(f, "the recalculation failed: {failure}"),
        }
    }
}

impl std::error::Error for RecalcFailed {}

/// Where the workbook's calculation stands after a [`step`].
#[derive(Clone, Debug, PartialEq)]
pub enum HostProgress {
    /// The authorized calculation was cancelled; automatic demand waits for a new edit or request.
    Cancelled,
    /// The published generation calculated the current revision and no formula is pending:
    /// nothing was done.
    Current,
    /// The workbook calculates manually ([`crate::CalcMode::Manual`]) and no recalculation was
    /// asked for ([`calculate`]): nothing was done, and the formulas an edit reached project as
    /// stale.
    Manual,
    /// A recalculation of the current revision is in progress with `remaining` formulas to
    /// evaluate; the next step continues it.
    Calculating {
        /// Number of formulas still to evaluate.
        remaining: usize,
    },
    /// Provider input is required; schedule no continuation task until a return or edit.
    Waiting {
        /// Number of formulas remaining when the calculation paused.
        remaining: usize,
    },
    /// A recalculation installed a publication unit: what changed. More work may remain.
    Published(ValueDelta),
    /// A recalculation failed. Another request or authored change permits a new attempt.
    Failed(RecalcFailed),
}

/// Recalculates the current revision, evaluating at most `budget` formulas in this call, under
/// the host's numeric mode, with `observer` shown every run each evaluation reads.
///
/// A step with no recalculation in progress begins one ([`calc_engine::begin_recalc`]) unless the
/// published generation is of the current revision and no formula is pending. It then evaluates
/// ([`calc_engine::step`]) and, once nothing remains or the recalculation failed, publishes or
/// collects the failure ([`calc_engine::finish`]). A product caller that observes nothing passes
/// [`calc_engine::Unobserved`]; an observer can only watch reads or stop the recalculation, which
/// then fails ([`calc_engine::RecalcFailure::ReadFailed`]).
pub fn step(
    host: &mut HostState,
    budget: WorkBudget,
    observer: &mut dyn ReadObserver,
) -> HostProgress {
    step_inner(
        host,
        budget,
        observer,
        #[cfg(feature = "growth-counts")]
        &mut |_| {},
    )
}

/// Boundaries inside the ordinary host recalculation step.
#[cfg(feature = "growth-counts")]
pub enum RecalcBoundary {
    /// Start finished and the engine is about to evaluate.
    Evaluate,
    /// Evaluation finished and the host can publish.
    Publish,
}

/// Drive the ordinary host step and mark entry to evaluation and publication.
#[cfg(feature = "growth-counts")]
pub fn step_measured(
    host: &mut HostState,
    boundary: &mut dyn FnMut(RecalcBoundary),
) -> HostProgress {
    step_inner(
        host,
        WorkBudget::UNLIMITED,
        &mut calc_engine::Unobserved,
        boundary,
    )
}

#[cfg(feature = "growth-counts")]
impl HostState {
    /// How many of the results at `cells` hold the engine's freshness certificate, using the anchor for
    /// spill members.
    pub fn certified_results(&self, cells: &[calc_value::CellKey]) -> usize {
        let validation = self.engine.validation(&self.model);
        let anchor = |at| self.engine.spill_covering(at).map_or(at, |spill| spill.anchor());
        cells.iter().filter(|&&at| validation.result(anchor(at)).is_some()).count()
    }
}

fn step_inner(
    host: &mut HostState,
    budget: WorkBudget,
    observer: &mut dyn ReadObserver,
    #[cfg(feature = "growth-counts")] boundary: &mut dyn FnMut(RecalcBoundary),
) -> HostProgress {
    if host.pinned_calculations.get() != 0 {
        return HostProgress::Waiting {
            remaining: host.engine.pending().count(),
        };
    }
    if host.calculation_cancelled && !host.calculate_requested && host.work.is_none() {
        return HostProgress::Cancelled;
    }
    // A workbook that opened or closed beside this one since its last calculation changes
    // only the calls that name it (dc-snz.9); a recalculation in progress is superseded.
    host.refresh_open_books();
    host.refresh_macro_functions();
    let mode = host.calc_mode();
    if host.mode_followed.replace(mode) == Some(CalcMode::Manual) && mode != CalcMode::Manual {
        host.resume_requested = true;
    }
    let force = std::mem::take(&mut host.full_calculate_requested);
    let mut work = match host.work.take() {
        Some(work)
            if work.revision() != host.model.revision()
                || force
                || !work.live_inputs_current(&host.engine)
                || !work.callables_current(&host.engine) =>
        {
            let reloaded = !work.callables_current(&host.engine);
            let observe = !force && work.observes_execution();
            host.calculation_demanded = true;
            host.renew_workbook_facts();
            let transformed = host.transformed_calculation_scope.take();
            let selection = work.admission().selection;
            let started = if force {
                host.calculate_requested = false;
                calc_engine::supersede_recalc_scoped(
                    &mut host.engine,
                    &host.model,
                    work,
                    host.options.numeric.clone(),
                    calc_engine::CalcScope::Workbook,
                    calc_engine::EvalSelection::ForceAll,
                )
            } else if let Some(scope) = transformed {
                calc_engine::supersede_recalc_scoped(
                    &mut host.engine,
                    &host.model,
                    work,
                    host.options.numeric.clone(),
                    scope,
                    selection,
                )
            } else {
                calc_engine::supersede_recalc(
                    &mut host.engine,
                    &host.model,
                    work,
                    host.options.numeric.clone(),
                )
            };
            match started {
                Ok(work) => {
                    let work = if observe {
                        work.with_execution_observation()
                    } else {
                        work
                    };
                    let work = host.attach_rtd_connector(
                        work.with_external_inputs(host.rtd_inputs.clone())
                            .with_functions(&host.functions)
                            .with_reference_tracker(host.references.clone()),
                    );
                    if reloaded {
                        work.with_reevaluation_reason(
                            calc_engine::contract::ReevaluationReason::CallableReload,
                        )
                    } else {
                        work.with_reevaluation_reason(if force {
                            calc_engine::contract::ReevaluationReason::NewCommandDemand
                        } else {
                            calc_engine::contract::ReevaluationReason::AuthoredOrInputChange
                        })
                    }
                }
                Err(error) => return failed(host, RecalcFailed::Refused(error)),
            }
        }
        Some(work) => work,
        None => {
            let current = host.model.revision();
            let requested = std::mem::take(&mut host.calculate_requested);
            // Tables that wait for an explicit calculation go on waiting.
            let resumes = host.resumes();
            if mode != CalcMode::Manual {
                host.resume_requested = false;
            }
            // Excel raises its calculation events after a write once the workbook has a formula: the
            // Excel-DNA trace's value write on an empty sheet (A1 = 7) raises none, and each later
            // value write raises AfterCalculate (before its SheetChange), as the xlOil run's reads
            // count (5, 8, 11, 12, 13, 16). A workbook with no formula has no calculation to run.
            let current_demanded = requested
                || resumes
                || (host.published != Some(current) && host.engine.node_count() > 0);
            // L3 (dc-m3u): automatic except tables leaves data tables until a recalculation is
            // asked for.
            let deferred = host.calc_mode() == CalcMode::AutomaticExceptTables && !requested;
            host.engine.set_tables_deferred(deferred);
            if !requested {
                if host.calc_mode() == CalcMode::Manual {
                    return HostProgress::Manual;
                }
                if host.published == Some(current) && !resumes && !host.formulas_need_calculation() {
                    return HostProgress::Current;
                }
            }
            if requested || host.requested_calculation.is_some() {
                host.last_rows_before = None;
                host.rows_before = None;
            }
            // dc-uar: the facts CELL and INFO read, as of this revision.
            host.renew_workbook_facts();
            host.calculation_demanded = current_demanded || host.requested_calculation.is_some();
            let observe = std::mem::take(&mut host.observe_requested_calculation);
            let started = if let Some((scope, selection)) = host.requested_calculation.take() {
                host.calculate_requested = std::mem::take(&mut host.workbook_calculation_waits);
                let scope = host.transformed_calculation_scope.take().unwrap_or(scope);
                let poststate = if host.calc_mode() == CalcMode::Manual
                    && matches!(scope, calc_engine::CalcScope::Range(_))
                    && matches!(
                        selection,
                        calc_engine::EvalSelection::ForceAll | calc_engine::EvalSelection::SinglePass
                    )
                {
                    calc_engine::contract::RangePostState::StillRequired
                } else {
                    calc_engine::contract::RangePostState::Satisfied
                };
                calc_engine::begin_recalc_scoped_with_poststate(
                    &mut host.engine,
                    &host.model,
                    host.options.numeric.clone(),
                    scope,
                    selection,
                    poststate,
                )
            } else {
                calc_engine::begin_recalc(
                    &mut host.engine,
                    &host.model,
                    host.options.numeric.clone(),
                )
            };
            match started {
                Ok(work) => {
                    let work = if observe {
                        work.with_execution_observation()
                    } else {
                        work
                    };
                    host.attach_rtd_connector(
                        work.with_external_inputs(host.rtd_inputs.clone())
                            .with_functions(&host.functions)
                            .with_reference_tracker(host.references.clone()),
                    )
                }
                Err(error) => return failed(host, RecalcFailed::Refused(error)),
            }
        }
    };
    if work.admission_pending()
        && work.admission().predecessor.is_none()
        && host.calc_mode() == CalcMode::Manual
        && matches!(work.admission().scope, calc_engine::CalcScope::Range(_))
        && work.admission().selection.forces_all()
    {
        work = work.with_manual_range_poststate();
    }
    if work.admission_pending()
        && let Some(source) = host.calculation_source.take()
    {
        work = work.with_source(source);
    }
    work.enable_publication_fences();
    work.set_interest(&host.engine, &host.model, &host.calculation_interest);
    host.record_calc_events(work.take_events());
    // Interest can promote candidates already computed by age escapes. Publish those before
    // spending another quantum on an unrelated suspended activation.
    if let Some(delta) = calc_engine::publish_ready(&mut host.engine, &host.model, &mut work) {
        host.record_calc_events(delta.events().to_vec());
        host.work = Some(work);
        return HostProgress::Published(delta);
    }
    #[cfg(feature = "growth-counts")]
    boundary(RecalcBoundary::Evaluate);
    let progress = calc_engine::step(&host.engine, &host.model, &mut work, budget, observer);
    #[cfg(feature = "growth-counts")]
    boundary(RecalcBoundary::Publish);
    // An RTD connection made during this step returned a value ConnectData supplied. Admit it
    // as its sequence before anything is published, so the result that showed it is certified.
    let was_current = work.live_inputs_current(&host.engine);
    let admitted = host.admit_connected_rtd(&work);
    // The work saw exactly what was admitted (the value ConnectData returned to the read), so
    // it continues under the new cut and publishes in this step when it is complete.
    let adopted = admitted && was_current;
    if adopted {
        work.adopt_connected_inputs(&host.engine, host.rtd_inputs.clone());
    }
    match progress {
        RecalcProgress::Complete if admitted && !adopted => {
            // The admission moved the inputs under this work: the next step supersedes it,
            // keeping every staged result whose certificate still holds.
            host.work = Some(work);
            HostProgress::Calculating {
                remaining: host.engine.pending().count().max(1),
            }
        }
        RecalcProgress::Pending { remaining } | RecalcProgress::Waiting { remaining } => {
            let waiting = work.is_waiting_external();
            host.record_calc_events(work.take_events());
            let published = calc_engine::publish_ready(&mut host.engine, &host.model, &mut work);
            host.work = Some(work);
            if let Some(delta) = published {
                host.record_calc_events(delta.events().to_vec());
                HostProgress::Published(delta)
            } else if waiting {
                HostProgress::Waiting { remaining }
            } else {
                HostProgress::Calculating { remaining }
            }
        }
        RecalcProgress::Complete | RecalcProgress::Failed => {
            let view = host.engine.result_view();
            match calc_engine::finish_or_keep(&mut host.engine, &host.model, work) {
                Ok(delta) => {
                    host.record_calc_events(delta.events().to_vec());
                    host.published = Some(delta.revision());
                    host.last_failure = None;
                    HostProgress::Published(delta)
                }
                Err(kept) => {
                    let (failure, work) = *kept;
                    let receipt = work.completion(calc_engine::contract::CompletionOutcome::Failed, view, None);
                    host.record_calc_events(vec![calc_engine::CalcEvent::Completed(receipt)]);
                    failed(host, RecalcFailed::Failed(failure))
                }
            }
        }
    }
}

/// Asks for a recalculation, as Excel's Calculate Now (F9) does: the next [`step`] begins one
/// whatever the calculation mode, and even when nothing is pending, so that it calculates the
/// pending formulas, the formulas that call a volatile function and every formula that reads
/// them. A recalculation already in progress continues; the one asked for begins after it.
pub fn calculate(host: &mut HostState) {
    host.calculation_cancelled = false;
    host.calculate_requested = true;
    host.workbook_calculation_waits |= host.requested_calculation.is_some();
}

/// Asks for a recalculation of `scope` alone. One of the workbook that waits already begins after it.
pub(crate) fn calculate_scope(host: &mut HostState, scope: calc_engine::CalcScope, selection: calc_engine::EvalSelection) {
    host.workbook_calculation_waits |= host.calculate_requested && host.requested_calculation.is_none();
    host.requested_calculation = Some((scope, selection));
    host.calculation_cancelled = false;
    host.calculate_requested = true;
}

/// Asks for a full recalculation, as Excel's `CalculateFull` (Ctrl+Alt+F9) does: every formula
/// is made pending and the next [`step`] begins a recalculation that calculates every formula,
/// whatever the calculation mode. The compiled plans and the dependency graph are kept, so
/// nothing is compiled again. The next owner step supersedes active work with a workbook-wide
/// `ForceAll` calculation.
pub fn calculate_full(host: &mut HostState) {
    host.calculation_cancelled = false;
    host.full_calculate_requested = true;
    host.engine.mark_all_pending();
    host.calculate_requested = true;
}

fn failed(host: &mut HostState, failure: RecalcFailed) -> HostProgress {
    // A failed command keeps its terminal receipt. New work requires an edit or a request.
    host.last_failure = Some((host.model.revision(), failure.clone()));
    HostProgress::Failed(failure)
}

impl HostState {
    pub(crate) fn record_calc_events(&mut self, events: Vec<calc_engine::CalcEvent>) {
        self.async_records.observe(&events);
        for event in &events {
            if matches!(event, calc_engine::CalcEvent::Published(_)) {
                self.skin_calc += 1;
            }
            if let calc_engine::CalcEvent::Completed(receipt) = event {
                self.last_calculation_completion = Some(receipt.clone());
            }
            if let calc_engine::CalcEvent::Admitted(receipt) = event {
                self.last_calculation_admission = Some(receipt.clone());
            }
        }
        self.keep_calc_events(events);
    }
    /// Keeps them for [`HostState::take_calculation_events`]. DNA Calc never asks, so the oldest go.
    pub(crate) fn keep_calc_events(&mut self, events: impl IntoIterator<Item = calc_engine::CalcEvent>) {
        self.calc_events.extend(events);
        if self.calc_events.len() >= 2 * MOST_CALC_EVENTS {
            self.calc_events.drain(..self.calc_events.len() - MOST_CALC_EVENTS);
        }
    }
    /// Whether a calculation waits for a JavaScript function's Promise.
    pub(crate) fn awaits_promise(&self) -> bool {
        self.work.as_ref().is_some_and(|work| {
            work.pending_async()
                .any(|token| self.functions.provider_kind(token.provider) == Some(calc_fml::CallableProvider::JavaScript))
        })
    }

    /// Whether the calculation in progress calculates every formula again. New external inputs would start it
    /// from the beginning, with every call that waits, so their owner holds them until it ends.
    pub fn calculates_everything(&self) -> bool {
        self.work.as_ref().is_some_and(|work| {
            let admission = work.admission();
            admission.scope == calc_engine::CalcScope::Workbook && admission.selection.forces_all()
        })
    }

    /// List the asynchronous return tokens owned by the current calculation.
    pub fn pending_async(&self) -> Vec<calc_engine::contract::AsyncToken> {
        self.work
            .as_ref()
            .map(|work| work.pending_async().cloned().collect())
            .unwrap_or_default()
    }
    /// The provider's adapter resolves its opaque handle to the complete stored token.
    /// A rejected return changes no model, cache or activation, and admits no calculation.
    pub fn complete_async(
        &mut self,
        token: &calc_engine::contract::AsyncToken,
        value: calc_doc_model::value::CalcValue,
    ) -> calc_engine::contract::AsyncDisposition {
        let disposition =
            self.async_records
                .deliver(&self.engine, &self.model, self.work.as_mut(), token, value);
        self.keep_calc_events([calc_engine::CalcEvent::AsyncReturned { token: token.id, disposition }]);
        disposition
    }
}

/// Provisional RTD values the connector returned during evaluation, awaiting admission.
pub(crate) type ConnectedQueue = std::rc::Rc<
    std::cell::RefCell<
        Vec<(
            calc_fml::TopicKey,
            calc_fml::RtdLease,
            u64,
            calc_doc_model::value::CalcValue,
        )>,
    >,
>;
/// The owner's connector with a record of every provisional value it returned. CalcHost admits
/// those values (as their sequence) before it publishes the results that showed them.
struct RecordingConnector {
    inner: std::rc::Rc<dyn calc_fml::RtdConnector>,
    queue: ConnectedQueue,
    policy: std::rc::Rc<std::cell::RefCell<crate::formula_policy::FormulaPolicyState>>,
}
impl std::fmt::Debug for RecordingConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecordingConnector").finish_non_exhaustive()
    }
}
impl calc_fml::RtdConnector for RecordingConnector {
    fn connect(
        &self,
        topic: &calc_fml::TopicKey,
        caller: calc_doc_model::value::CellKey,
        declared: bool,
    ) -> Result<calc_fml::RtdConnection, String> {
        let subject = if topic.server.is_empty() {
            topic.progid.clone()
        } else {
            format!("{}@{}", topic.progid, topic.server)
        };
        // The built-in RTD declares its topic, also when VBA calls it, and the workbook's level decides about it. An
        // add-in's own xlfRtd does not, and what an add-in does the person decided when they loaded it (dc-15dk).
        let mut policy = self.policy.borrow_mut();
        // An add-in's streaming function reads its own values: loading the add-in allowed that, and no
        // server is started.
        if !declared && topic.progid == calc_func::ADDIN_STREAM_PROVIDER {
            drop(policy);
            return self.connect_allowed(topic, caller, declared);
        }
        // The model clock is the host's own, in process: no reach outside the workbook.
        let in_process = topic.server.is_empty()
            && topic.progid.eq_ignore_ascii_case(calc_clock::PROG_ID);
        let allowed = if declared && !in_process {
            policy.decide_about(
                calc_object_model::descriptor::Capability::ComActivate,
                "RTD",
                subject.clone(),
                &topic.strings.join("\0"),
            )
        } else {
            policy.decide_and_audit_addin(
                calc_object_model::descriptor::Capability::ComActivate,
                "RTD",
                subject.clone(),
            )
        };
        drop(policy);
        if !allowed {
            return Err(format!("policy denied com.activate for RTD ({subject})"));
        }
        self.connect_allowed(topic, caller, declared)
    }
    fn provisional_pending(
        &self,
        topic: &calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
    ) -> bool {
        self.queue
            .borrow()
            .iter()
            .any(|(t, l, s, _)| t == topic && *l == lease && *s == sequence)
    }
}
impl RecordingConnector {
    fn connect_allowed(
        &self,
        topic: &calc_fml::TopicKey,
        caller: calc_doc_model::value::CellKey,
        declared: bool,
    ) -> Result<calc_fml::RtdConnection, String> {
        let connection = self.inner.connect(topic, caller, declared)?;
        if let Some((sequence, value)) = &connection.provisional {
            self.queue.borrow_mut().push((
                topic.clone(),
                connection.lease,
                *sequence,
                value.clone(),
            ));
        }
        Ok(connection)
    }
}
impl HostState {
    /// The RTD values admitted since the last call, in admission order: those the owner
    /// delivered and those the host admitted for a connection made during evaluation. An owner
    /// that never asks finds the latest [`MOST_ADMISSIONS`].
    pub fn take_rtd_admissions(&mut self) -> Vec<RtdAdmission> {
        std::mem::take(&mut self.rtd_admissions).into()
    }
    /// The owner's capability to join or start RTD topics while this host evaluates.
    /// It also registers the built-in `RTD`, which reads through the same connector.
    /// The sheet and cell the person has active: the session's selection, else the workbook's
    /// active sheet (its first sheet) at A1, as Excel always has an active sheet.
    pub fn user_view(&self) -> Option<calc_func::UserView> {
        let view = self.user_view.clone().or_else(|| {
            let sheet = self
                .loaded()
                .active_sheet()
                .filter(|sheet| self.model().sheet_by_id(*sheet).is_some())
                .or_else(|| self.sheets().first().map(|sheet| sheet.id()))?;
            Some(calc_func::UserView {
                active_sheet: sheet,
                selection: calc_value::CellKey::new(sheet, 1, 1).ok()?,
                areas: std::sync::Arc::from(Vec::new()),
                settings: None,
            })
        })?;
        Some(calc_func::UserView {
            settings: Some(self.app_settings()),
            ..view
        })
    }
    /// The application and workbook settings a worksheet function reads through the object model
    /// (dc-oxh8w.52): the same values the session's own reads answer.
    pub fn app_settings(&self) -> calc_func::AppSettings {
        let iteration = self.model().definitions().iteration();
        calc_func::AppSettings {
            calculation: match self.calc_mode() {
                calc_doc::CalcMode::Manual => -4135,
                calc_doc::CalcMode::AutomaticExceptTables => 2,
                calc_doc::CalcMode::Automatic => -4105,
            },
            calculate_before_save: self.calculate_before_save(),
            iteration: iteration.enabled(),
            max_iterations: iteration.max_iterations(),
            max_change_bits: iteration.max_change().to_bits(),
            date1904: self.declared_date1904(),
            precision_as_displayed: self.precision_as_displayed(),
        }
    }
    /// Install a connector for RTD subscriptions and refresh the function bindings.
    pub fn set_rtd_connector(&mut self, connector: std::rc::Rc<dyn calc_fml::RtdConnector>) {
        self.rtd_connector = Some(connector);
        self.rtd_moves.replace(self.moves.clone());
        let functions = self.base_functions.clone();
        self.set_user_functions(functions);
    }
    pub(crate) fn attach_rtd_connector(
        &self,
        work: calc_engine::RecalcWork,
    ) -> calc_engine::RecalcWork {
        let work = work.with_user_view(self.user_view());
        if let Some(connector) = &self.rtd_connector
            && *self.rtd_moves.borrow() != self.moves
        {
            let known = self.rtd_moves.replace(self.moves.clone());
            let moves = crate::command::moves_between(&known, &self.moves);
            connector.cells_moved(&|at| moves.iter().try_fold(at, |at, change| change.cell(at)));
        }
        match &self.rtd_connector {
            Some(inner) => work.with_rtd_connector(std::rc::Rc::new(RecordingConnector {
                inner: inner.clone(),
                queue: self.rtd_connected.clone(),
                policy: self.formula_policy.clone(),
            })),
            None => work,
        }
    }
    /// Admit each provisional value the connector returned since the last call, as its
    /// sequence. Returns whether any admission changed the input cut.
    pub(crate) fn admit_connected_rtd(&mut self, work: &calc_engine::RecalcWork) -> bool {
        let connected = std::mem::take(&mut *self.rtd_connected.borrow_mut());
        let mut changed = false;
        for (topic, lease, sequence, value) in connected {
            changed |=
                self.admit_rtd(topic, lease, sequence, value, Some(work)) == RtdDisposition::Accepted;
        }
        changed
    }
}
pub use calc_fml::rtd::RtdDisposition;
/// One RTD value the host admitted: its topic, lease and sequence, and the value.
#[derive(Clone, Debug, PartialEq)]
pub struct RtdAdmission {
    /// Topic whose input advanced.
    pub topic: calc_fml::TopicKey,
    /// Subscription lease under which the input was accepted.
    pub lease: calc_fml::RtdLease,
    /// Sequence of this update within its lease.
    pub sequence: u64,
    /// Accepted worksheet value.
    pub value: calc_doc_model::value::CalcValue,
}

/// The most admissions kept for an owner that has not asked for them.
pub(crate) const MOST_ADMISSIONS: usize = 1 << 12;
/// The latest calculation events that stay when nobody asks for them, at least.
pub(crate) const MOST_CALC_EVENTS: usize = 1 << 12;

/// Admissions observed by the workbook owner for one subscription lease.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RtdReceipt {
    /// Number of accepted values in this lease.
    pub received: u64,
    /// Number of accepted values for which the carrier supplied a timestamp.
    pub timed_received: u64,
    /// First observed receipt time, as Unix milliseconds.
    pub first_unix_ms: Option<u64>,
    /// Most recent observed receipt time, as Unix milliseconds.
    pub last_unix_ms: Option<u64>,
}

impl HostState {
    /// RTD advances a topic's input. Manual mode waits for explicit demand; a current command is
    /// superseded at its next owner step, never completed by this event. The admission rules are
    /// `calc_fml::rtd::admit`; this wrapper calls the engine's per-topic invalidation.
    pub fn update_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
        value: calc_doc_model::value::CalcValue,
    ) -> RtdDisposition {
        self.admit_rtd(topic, lease, sequence, value, None)
    }
    /// [`Self::update_rtd`]; `connected_by` is given for a connection's own provisional value (see
    /// `calc_engine::EngineState::invalidate_rtd_topic`).
    fn admit_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
        value: calc_doc_model::value::CalcValue,
        connected_by: Option<&calc_engine::RecalcWork>,
    ) -> RtdDisposition {
        let admitted_value = value.clone();
        let event = calc_fml::rtd::RtdEvent::Update { topic: topic.clone(), lease, sequence, value };
        let disposition = std::rc::Rc::make_mut(&mut self.rtd_inputs).admit(event);
        if disposition == RtdDisposition::Accepted {
            self.engine
                .invalidate_rtd_topic(&self.model, &topic, lease, sequence, connected_by);
            self.published = None;
            let (held, receipt) = self
                .rtd_receipts
                .entry(topic.clone())
                .or_insert((lease, RtdReceipt::default()));
            if *held != lease {
                *held = lease;
                *receipt = RtdReceipt::default();
            }
            receipt.received += 1;
            if let Some(now) = self.observation_clock.and_then(|clock| clock()) {
                receipt.timed_received += 1;
                receipt.first_unix_ms = receipt.first_unix_ms.or(Some(now));
                receipt.last_unix_ms = Some(now);
            }
            if self.rtd_admissions.len() == MOST_ADMISSIONS {
                self.rtd_admissions.pop_front();
            }
            self.rtd_admissions.push_back(RtdAdmission {
                topic,
                lease,
                sequence,
                value: admitted_value,
            });
        }
        disposition
    }

    /// Whether a formula's current value rests on this connection of `topic`. While nothing calculates, one
    /// that no formula reads can end.
    pub fn reads_rtd_topic(&self, topic: &calc_fml::TopicKey, lease: calc_fml::RtdLease) -> bool {
        self.engine.reads_rtd_topic(topic, lease)
    }

    /// Leases are never recycled. Disconnect removes the current input of that incarnation and
    /// keeps a tombstone; old snapshots stay leased to old work.
    pub fn retire_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
    ) -> RtdDisposition {
        let event = calc_fml::rtd::RtdEvent::Retire { topic: topic.clone(), lease };
        let disposition = std::rc::Rc::make_mut(&mut self.rtd_inputs).admit(event);
        if disposition == RtdDisposition::Accepted {
            if self
                .rtd_receipts
                .get(&topic)
                .is_some_and(|(held, _)| *held == lease)
            {
                self.rtd_receipts.remove(&topic);
            }
            self.engine
                .invalidate_rtd_topic(&self.model, &topic, lease, 0, None);
            self.published = None;
        }
        disposition
    }
}
