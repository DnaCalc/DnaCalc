//! Calculated saves wait for an existing invocation or calculate one isolated model pin.
use crate::{HostState, PreparedSave, SaveFailed, SavePin};
use calc_doc::{LoadedWorkbook, SavePolicy};
use calc_doc_model::{AuthoredRevision, AxisEdit, ModelRoot};
use calc_engine::{
    PinnedCalculation, RecalcFailure, RecalcProgress, StartError, WorkBudget, contract::*,
};
use calc_value::CalcValue;
use std::{cell::Cell, fmt, rc::Rc, sync::Arc};

/// Observable state of a save that may require calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculatedSaveProgress {
    /// The caller can advance calculation work.
    Calculating,
    /// Calculation is waiting for an external result.
    Waiting,
    /// The save is waiting for a calculation owned by the live workbook.
    WaitingForLive,
    /// The package plan is ready to write.
    Ready,
    /// The save ended with a refusal, cancellation, or failure.
    Failed,
}

/// Why the host could not complete a pinned calculated save.
#[derive(Debug)]
pub enum CalculatedSaveError {
    /// Another pinned save owns the calculation slot.
    Busy,
    /// The caller attempted to finish before calculation completed.
    Pending,
    /// The workbook or required live calculation was replaced.
    Superseded,
    /// The callable bindings changed after the save was pinned.
    ProviderChanged,
    /// The caller cancelled the save calculation.
    Cancelled,
    /// Calculation completed with insufficient result coverage for saving.
    Incomplete(CompletionReceipt),
    /// The required live result view is no longer available.
    MissingCompletion,
    /// An asynchronous return conflicts with the recorded invocation identity.
    ReturnIdentityConflict(AsyncRejection),
    /// The engine declined to start the calculation.
    Start(StartError),
    /// The engine failed while advancing the calculation.
    Calculation(RecalcFailure),
    /// Preparation of the package from the calculation result failed.
    Save(SaveFailed),
}
impl fmt::Display for CalculatedSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("another pinned save owns this calculation lane (dc-hsa5.4)"),
            Self::Pending => f.write_str("the save calculation has not completed"),
            Self::Superseded => {
                f.write_str("the save's workbook or required live calculation was replaced")
            }
            Self::ProviderChanged => f.write_str("the save's callable provider was replaced"),
            Self::Cancelled => f.write_str("the save calculation was cancelled"),
            Self::Incomplete(receipt) => write!(
                f,
                "the save calculation is incomplete: {:?}",
                receipt.outcome
            ),
            Self::MissingCompletion => {
                f.write_str("the required live result view is no longer available")
            }
            Self::ReturnIdentityConflict(reason) => write!(
                f,
                "the save return history conflicts with its owner: {reason:?}"
            ),
            Self::Start(error) => write!(f, "the save calculation could not start: {error}"),
            Self::Calculation(error) => write!(f, "the save calculation failed: {error}"),
            Self::Save(error) => write!(f, "{error}"),
        }
    }
}
impl std::error::Error for CalculatedSaveError {}

struct SaveLane(Rc<Cell<usize>>);
impl Drop for SaveLane {
    fn drop(&mut self) {
        self.0.set(0);
    }
}

/// Owns an immutable model, callable/input leases and a separate result destination.
/// A live invocation is waited for instead of being copied or invoked a second time.
pub struct CalculatingSave {
    id: CommandId,
    pin: SavePin,
    loaded: LoadedWorkbook,
    model: Arc<ModelRoot>,
    axis_edits: Vec<AxisEdit>,
    mode: calc_doc::CalcMode,
    calc_settings: (bool, bool),
    /// The VBA project and the ActiveX controls as they changed since the load, as pinned with the model.
    changed_parts: crate::save::ChangedParts,
    policy: SavePolicy,
    functions: calc_fml::CallableBindings,
    waiting_live: Option<CalcCommandId>,
    calculation: Option<Box<PinnedCalculation>>,
    lane: Option<SaveLane>,
    terminal: Option<Result<PreparedSave, CalculatedSaveError>>,
    events: Vec<calc_engine::CalcEvent>,
}

/// Pin the workbook and start a save calculation or wait for its active live calculation.
pub fn begin_calculated_save(
    host: &mut HostState,
    policy: &SavePolicy,
) -> Result<CalculatingSave, CalculatedSaveError> {
    if host.pinned_calculations.get() != 0 {
        return Err(CalculatedSaveError::Busy);
    }
    // An internal save owns a namespace from the same allocator as host sessions;
    // it cannot alias an earlier UI command's sequence in the live session.
    let id = CommandId {
        client_session: crate::state::next_command_scope(),
        sequence: 1,
    };
    let waiting_live = host.work.as_ref().map(|work| work.admission().command);
    let mut save = CalculatingSave {
        id,
        pin: SavePin {
            workbook: host.engine.workbook_instance(),
            model: host.revision(),
            results: host.engine.result_view(),
            active_calculation: waiting_live,
            cache_policy: crate::SaveCachePolicy::CurrentCalculatedOnly,
            destination: ResultDestination::PinnedSave { save: id },
        },
        loaded: host.loaded.clone(),
        model: crate::linked_books::to_save(host),
        axis_edits: host.axis_edits.clone(),
        mode: host.own_calc_mode(),
        calc_settings: (host.calculate_before_save(), host.precision_as_displayed()),
        changed_parts: (host.vba_project.clone(), host.active_x_to_save()),
        policy: crate::save::effective_save_policy(host, policy),
        functions: host.functions.bindings(),
        waiting_live,
        calculation: None,
        lane: None,
        terminal: None,
        events: Vec::new(),
    };
    if waiting_live.is_none() {
        let mut calculation = PinnedCalculation::begin(
            &host.engine,
            host.model.clone(),
            host.options.numeric.clone(),
            id,
            &host.functions,
            host.rtd_inputs.clone(),
            host.references.pin(),
            host.workbook_facts(),
            host.user_view(),
        )
        .map_err(CalculatedSaveError::Start)?;
        save.events.extend(calculation.take_events());
        save.calculation = Some(Box::new(calculation));
        host.pinned_calculations.set(1);
        save.lane = Some(SaveLane(host.pinned_calculations.clone()));
    }
    Ok(save)
}

impl CalculatingSave {
    /// Inspect the current state without advancing work.
    pub fn progress(&self) -> CalculatedSaveProgress {
        if let Some(result) = &self.terminal {
            if result.is_ok() {
                CalculatedSaveProgress::Ready
            } else {
                CalculatedSaveProgress::Failed
            }
        } else if self.waiting_live.is_some() {
            CalculatedSaveProgress::WaitingForLive
        } else if self
            .calculation
            .as_ref()
            .is_some_and(|calculation| calculation.is_waiting())
        {
            CalculatedSaveProgress::Waiting
        } else {
            CalculatedSaveProgress::Calculating
        }
    }
    /// Return the pending work count for the isolated calculation, or zero when it has not started.
    pub fn remaining(&self) -> usize {
        self.calculation
            .as_ref()
            .map_or(0, |calculation| calculation.remaining())
    }
    /// Report whether a scheduling step can advance work or observe a change in its authority.
    pub fn needs_advance(&self, live: &HostState) -> bool {
        self.terminal.is_none()
            && (self.authority(live).is_err()
                || self.waiting_live.is_some_and(|command| {
                    live.revision() != self.pin.model
                        || live
                            .work
                            .as_ref()
                            .is_none_or(|work| work.admission().command != command)
                })
                || self.has_pending_calculation())
    }
    /// Return the command identity allocated to this save.
    pub fn id(&self) -> CommandId {
        self.id
    }
    /// Return the authored revision selected for the save.
    pub fn model_revision(&self) -> AuthoredRevision {
        self.pin.model
    }
    /// Drain the calculation events collected for this save.
    pub fn take_events(&mut self) -> Vec<calc_engine::CalcEvent> {
        std::mem::take(&mut self.events)
    }
    /// Return pending async tokens from the isolated calculation.
    pub fn pending_async(&self) -> Vec<AsyncToken> {
        self.calculation
            .as_ref()
            .map(|calculation| calculation.pending_async())
            .unwrap_or_default()
    }
    /// Report whether the isolated calculation has runnable work.
    pub fn has_pending_calculation(&self) -> bool {
        self.terminal.is_none()
            && self.calculation.as_ref().is_some_and(|calculation| {
                calculation.completion().is_none() && !calculation.is_waiting()
            })
    }
    /// Borrow the terminal error, if the save failed.
    pub fn error(&self) -> Option<&CalculatedSaveError> {
        self.terminal
            .as_ref()
            .and_then(|result| result.as_ref().err())
    }
    fn authority(&self, live: &HostState) -> Result<(), CalculatedSaveError> {
        if live.engine.workbook_instance() != self.pin.workbook {
            Err(CalculatedSaveError::Superseded)
        } else if live.functions.bindings() != self.functions {
            Err(CalculatedSaveError::ProviderChanged)
        } else {
            Ok(())
        }
    }
    fn fail(&mut self, error: CalculatedSaveError) -> CalculatedSaveProgress {
        if let Some(calculation) = &mut self.calculation {
            calculation.cancel();
            self.events.extend(calculation.take_events());
        }
        self.lane = None;
        self.terminal = Some(Err(error));
        CalculatedSaveProgress::Failed
    }
    /// Offer an asynchronous result to the calculation owned by this save.
    pub fn complete_async(
        &mut self,
        live: &HostState,
        token: &AsyncToken,
        value: CalcValue,
    ) -> AsyncDisposition {
        if self.terminal.is_none()
            && let Err(error) = self.authority(live)
        {
            let reason = if matches!(error, CalculatedSaveError::ProviderChanged) {
                AsyncRejection::ProviderChanged
            } else {
                AsyncRejection::TargetChanged
            };
            self.fail(error);
            let disposition = AsyncDisposition::Rejected(reason);
            self.events.push(calc_engine::CalcEvent::AsyncReturned {
                token: token.id,
                disposition,
            });
            return disposition;
        }
        let Some(calculation) = &mut self.calculation else {
            return AsyncDisposition::Rejected(AsyncRejection::UnknownToken);
        };
        let disposition = calculation.complete_async(token, value);
        self.events.extend(calculation.take_events());
        disposition
    }
    /// Advance the save within the supplied calculation budget and report its new state.
    pub fn advance(&mut self, live: &HostState, budget: WorkBudget) -> CalculatedSaveProgress {
        if let Some(result) = &self.terminal {
            return if result.is_ok() {
                CalculatedSaveProgress::Ready
            } else {
                CalculatedSaveProgress::Failed
            };
        }
        if let Err(error) = self.authority(live) {
            return self.fail(error);
        }
        if let Some(command) = self.waiting_live {
            if live.revision() != self.pin.model {
                return self.fail(CalculatedSaveError::Superseded);
            }
            if live
                .work
                .as_ref()
                .is_some_and(|work| work.admission().command == command)
            {
                return CalculatedSaveProgress::WaitingForLive;
            }
            let Some(receipt) = live.last_calculation_completion.as_ref().filter(|receipt| {
                receipt.command == command && receipt.results == live.engine.result_view()
            }) else {
                return self.fail(CalculatedSaveError::MissingCompletion);
            };
            let result = self.prepare(&live.engine, receipt);
            self.terminal = Some(result);
        } else {
            let calculation = self.calculation.as_mut().expect("pinned calculation");
            let progress = calculation.advance(budget, &mut calc_engine::Unobserved);
            self.events.extend(calculation.take_events());
            match progress {
                RecalcProgress::Pending { .. } => return CalculatedSaveProgress::Calculating,
                RecalcProgress::Waiting { .. } => return CalculatedSaveProgress::Waiting,
                RecalcProgress::Failed => {
                    let error = calculation
                        .failure()
                        .cloned()
                        .map(CalculatedSaveError::Calculation)
                        .unwrap_or(CalculatedSaveError::Cancelled);
                    return self.fail(error);
                }
                RecalcProgress::Complete => {}
            }
            let calculation = self.calculation.as_ref().expect("pinned calculation");
            let receipt = calculation
                .completion()
                .expect("terminal calculation receipt");
            let result = self.prepare(calculation.results(), receipt);
            self.terminal = Some(result);
        }
        self.lane = None;
        if self.terminal.as_ref().expect("prepared outcome").is_ok() {
            CalculatedSaveProgress::Ready
        } else {
            CalculatedSaveProgress::Failed
        }
    }
    fn prepare(
        &self,
        engine: &calc_engine::EngineState,
        receipt: &CompletionReceipt,
    ) -> Result<PreparedSave, CalculatedSaveError> {
        if receipt.outcome != CompletionOutcome::Complete
            || receipt.coverage.calculated != receipt.coverage.required
            || !engine
                .stale(&self.model)
                .expect("pinned input revision")
                .is_empty()
        {
            return Err(CalculatedSaveError::Incomplete(receipt.clone()));
        }
        let mut pin = self.pin.clone();
        pin.results = engine.result_view();
        pin.active_calculation = None;
        pin.destination = receipt.destination;
        crate::save::prepare_image(
            &self.loaded,
            &self.model,
            engine,
            &self.axis_edits,
            self.mode,
            pin,
            &self.policy,
            Some(receipt.clone()),
            self.calc_settings,
            self.changed_parts.clone(),
            // What the cells show after this calculation is not known here: such names stay as the file has them.
            Default::default(),
        )
        .map_err(CalculatedSaveError::Save)
    }
    /// Cancel this pinned save and release its calculation slot.
    pub fn cancel(&mut self) {
        if self.terminal.is_none() {
            self.fail(CalculatedSaveError::Cancelled);
        }
    }
    pub(crate) fn finish(
        mut self,
        live: &mut HostState,
    ) -> Result<PreparedSave, CalculatedSaveError> {
        if let Some(calculation) = &mut self.calculation {
            let returns = calculation.retire_returns();
            if live.engine.workbook_instance() == self.pin.workbook {
                live.async_records
                    .absorb(returns)
                    .map_err(CalculatedSaveError::ReturnIdentityConflict)?;
            }
        }
        self.terminal
            .take()
            .unwrap_or(Err(CalculatedSaveError::Pending))
    }
}
impl Drop for CalculatingSave {
    fn drop(&mut self) {
        if let Some(calculation) = &mut self.calculation {
            calculation.cancel();
        }
    }
}

/// Ordinary Excel-profile save: calculation publishes to the live owner, while the
/// resulting image owns its final model/result pin. A provider wait retains this object.
pub struct OrdinarySave {
    workbook: WorkbookInstanceId,
    model: AuthoredRevision,
    inputs: calc_engine::CalculationInputVersion,
    functions: calc_fml::CallableBindings,
    mode: calc_doc::CalcMode,
    policy: SavePolicy,
    demand: crate::save::SaveDemand,
    command: Option<CalcCommandId>,
    source: Option<CommandId>,
    waiting: bool,
    terminal: Option<Result<PreparedSave, SaveFailed>>,
}

impl OrdinarySave {
    pub(crate) fn begin(
        session: &mut crate::HostSession,
        policy: &SavePolicy,
        demand: crate::save::SaveDemand,
    ) -> Result<Self, SaveFailed> {
        let host = &session.host;
        if host.pinned_calculations.get() != 0 {
            return Err(crate::save::operation_failed(
                "An isolated save owns the calculation lane",
            ));
        }
        let mut save = Self {
            workbook: host.engine.workbook_instance(),
            model: host.revision(),
            inputs: host.engine.input_version(),
            functions: host.functions.bindings(),
            mode: host.calc_mode(),
            policy: policy.clone(),
            demand,
            command: None,
            source: None,
            waiting: false,
            terminal: None,
        };
        if let Some(scope) = &save.demand.scope {
            if !crate::save::save_can_wait_for(host, scope) {
                return Err(crate::save::operation_failed(
                    "The active calculation does not cover this save's requirements; finish it before starting the save",
                ));
            }
            if let Some(work) = &host.work {
                save.command = Some(work.admission().command);
                save.waiting = work.is_waiting_external();
            } else {
                save.queue(session, scope.clone());
            }
        } else {
            save.prepare(&session.host, None);
        }
        Ok(save)
    }

    fn queue(&mut self, session: &mut crate::HostSession, scope: CalcScope) {
        let source = CommandId {
            client_session: crate::state::next_command_scope(),
            sequence: 1,
        };
        session.host.calculation_source = Some(source);
        session.host.requested_calculation =
            Some((scope, calc_engine::EvalSelection::DirtyAndVolatile));
        crate::calculate(&mut session.host);
        self.source = Some(source);
        self.command = None;
        self.waiting = false;
    }
    fn authority(&self, host: &HostState) -> bool {
        self.workbook == host.engine.workbook_instance()
            && self.model == host.revision()
            && self.inputs == host.engine.input_version()
            && self.functions == host.functions.bindings()
            && self.mode == host.calc_mode()
    }
    /// Return the authored revision selected for the save.
    pub fn model_revision(&self) -> AuthoredRevision {
        self.model
    }
    /// Inspect the current state without advancing work.
    pub fn progress(&self) -> CalculatedSaveProgress {
        match &self.terminal {
            Some(Ok(_)) => CalculatedSaveProgress::Ready,
            Some(Err(_)) => CalculatedSaveProgress::Failed,
            None if self.waiting => CalculatedSaveProgress::Waiting,
            None => CalculatedSaveProgress::Calculating,
        }
    }
    /// Report whether a scheduling step can advance work or observe a change in its authority.
    pub fn needs_advance(&self, host: &HostState) -> bool {
        self.terminal.is_none()
            && (!self.authority(host)
                || host.work.as_ref().is_none_or(|work| {
                    !work.is_waiting_external()
                        || self
                            .command
                            .is_some_and(|command| command != work.admission().command)
                }))
    }
    /// Advance the save within the supplied calculation budget and report its new state.
    pub fn advance(
        &mut self,
        session: &mut crate::HostSession,
        budget: WorkBudget,
    ) -> CalculatedSaveProgress {
        if self.terminal.is_some() {
            return self.progress();
        }
        if !self.authority(&session.host) {
            return self.fail("The save's model, inputs or callable owner changed");
        }
        if session.host.calculation_cancelled {
            return self.fail("The save calculation was cancelled");
        }
        if let Some(command) = self.command {
            if let Some(work) = &session.host.work {
                if work.admission().command != command {
                    return self.fail("The save calculation was replaced");
                }
                if work.is_waiting_external() {
                    self.waiting = true;
                    return CalculatedSaveProgress::Waiting;
                }
            } else {
                return self.completed(session, command);
            }
        }
        self.waiting = false;
        let progress = session
            .advance_observed(budget, &mut calc_engine::Unobserved)
            .0;
        let command = session
            .host
            .work
            .as_ref()
            .map(|w| w.admission().command)
            .or_else(|| {
                session
                    .host
                    .last_calculation_completion
                    .as_ref()
                    .map(|r| r.command)
            });
        let Some(command) = command else {
            return self.fail("The save calculation has no admission");
        };
        let source = session
            .host
            .calc_events
            .iter()
            .rev()
            .find_map(|event| match event {
                calc_engine::CalcEvent::Admitted(r) if r.command == command => Some(r.source),
                _ => None,
            });
        if self.command.is_some_and(|expected| expected != command)
            || self.source.is_some_and(|expected| Some(expected) != source)
        {
            return self.fail("The save calculation was replaced");
        }
        self.command = Some(command);
        // The admitted command now owns identity. Transport consumers may drain
        // admission events before the next physical continuation.
        self.source = None;
        match progress {
            crate::HostProgress::Waiting { .. } => {
                self.waiting = true;
                CalculatedSaveProgress::Waiting
            }
            crate::HostProgress::Failed(error) => self.fail(error.to_string()),
            crate::HostProgress::Cancelled => self.fail("The save calculation was cancelled"),
            _ if session.host.work.is_none() => self.completed(session, command),
            _ => CalculatedSaveProgress::Calculating,
        }
    }
    fn completed(
        &mut self,
        session: &mut crate::HostSession,
        command: CalcCommandId,
    ) -> CalculatedSaveProgress {
        let host = &session.host;
        let Some(receipt) = host.last_calculation_completion.as_ref().filter(|r| {
            r.command == command
                && r.admitted.model == self.model
                && r.results == host.engine.result_view()
        }) else {
            return self.fail("The save calculation has no matching completion");
        };
        if !crate::save::save_completion_valid(receipt) {
            return self.fail("The save calculation did not calculate all its required cells");
        }
        if self
            .demand
            .scope
            .as_ref()
            .is_some_and(|scope| !crate::save::save_scope_satisfied(host, scope))
        {
            return self.fail("The save scope still has unmet calculation requirements");
        }
        self.prepare(host, Some(receipt.clone()));
        self.progress()
    }
    fn prepare(&mut self, host: &HostState, completion: Option<CompletionReceipt>) {
        self.terminal = Some(crate::save::prepare_save_operation(
            host,
            &self.policy,
            self.demand.caches,
            completion,
        ));
    }
    fn fail(&mut self, reason: impl Into<String>) -> CalculatedSaveProgress {
        self.terminal = Some(Err(crate::save::operation_failed(reason)));
        CalculatedSaveProgress::Failed
    }
    /// Cancel the save, also cancelling live calculation when this save owns the request.
    pub fn cancel(&mut self, session: &mut crate::HostSession) {
        if self.terminal.is_none() {
            if session.host.engine.workbook_instance() == self.workbook
                && (session
                    .host
                    .work
                    .as_ref()
                    .is_some_and(|w| Some(w.admission().command) == self.command)
                    || self
                        .source
                        .is_some_and(|source| session.host.calculation_source == Some(source)))
            {
                session.cancel_calculation();
            }
            self.terminal = Some(Err(SaveFailed::Cancelled));
        }
    }
    /// Consume the save and return its prepared package, or report a pending or failed save.
    pub fn finish(mut self) -> Result<PreparedSave, SaveFailed> {
        self.terminal
            .take()
            .unwrap_or_else(|| Err(crate::save::operation_failed("The save is still pending")))
    }
}
