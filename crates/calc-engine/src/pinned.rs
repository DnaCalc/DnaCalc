//! An isolated calculation of one immutable model for a save. It uses the ordinary
//! engine evaluator, graph and publication code, and exposes no authored mutation API.
use crate::{
    AsyncReturns, EngineState, ReadObserver, RecalcFailure, RecalcProgress, RecalcWork, StartError,
    WorkBudget, contract::*,
};
use calc_doc_model::ModelRoot;
use calc_fml::{CallableTable, RtdCut, reference::ReferenceView};
use calc_value::{CalcValue, NumericMode};
use std::{rc::Rc, sync::Arc};

/// Calculation against a retained workbook snapshot for save.
pub struct PinnedCalculation {
    state: EngineState,
    inputs: Arc<ModelRoot>,
    work: Option<RecalcWork>,
    returns: AsyncReturns,
    events: Vec<CalcEvent>,
    completion: Option<CompletionReceipt>,
    failure: Option<RecalcFailure>,
}

impl PinnedCalculation {
    /// Admit a calculation whose results belong to a pinned save.
    pub fn begin(
        source: &EngineState,
        inputs: Arc<ModelRoot>,
        numeric: NumericMode,
        save: CommandId,
        functions: &CallableTable,
        external_inputs: Rc<dyn RtdCut>,
        references: Rc<ReferenceView>,
        facts: Arc<dyn calc_fml::WorkbookFacts>,
        user_view: Option<calc_fml::UserView>,
    ) -> Result<Self, StartError> {
        let mut state = source.snapshot_for_save(save);
        state.set_workbook_facts(Some(facts));
        state.set_tables_deferred(false);
        let work = crate::begin_recalc_scoped(
            &mut state,
            &inputs,
            numeric,
            CalcScope::Workbook,
            EvalSelection::DirtyAndVolatile,
        )?
        .with_source(save)
        .with_functions(functions)
        .with_external_inputs(external_inputs)
        .with_reference_view(references)
        // The view carries the workbook's settings: without them the save would calculate at
        // full precision where the workbook calculates as displayed (dc-c9oeh).
        .with_user_view(user_view);
        let mut calculation = Self {
            state,
            inputs,
            work: Some(work),
            returns: AsyncReturns::default(),
            events: Vec::new(),
            completion: None,
            failure: None,
        };
        calculation.collect();
        Ok(calculation)
    }
    fn record(&mut self, events: Vec<CalcEvent>) {
        self.returns.observe(&events);
        for event in &events {
            if let CalcEvent::Completed(receipt) = event {
                self.completion = Some(receipt.clone());
            }
        }
        self.events.extend(events);
    }
    fn collect(&mut self) {
        let events = self
            .work
            .as_mut()
            .map(RecalcWork::take_events)
            .unwrap_or_default();
        self.record(events);
    }
    /// Borrow the engine state held for this save.
    pub fn results(&self) -> &EngineState {
        &self.state
    }
    /// Return the terminal receipt when available.
    pub fn completion(&self) -> Option<&CompletionReceipt> {
        self.completion.as_ref()
    }
    /// Return the calculation failure, when one was recorded.
    pub fn failure(&self) -> Option<&RecalcFailure> {
        self.failure.as_ref()
    }
    /// Drain the accumulated calculation events.
    pub fn take_events(&mut self) -> Vec<CalcEvent> {
        std::mem::take(&mut self.events)
    }
    /// Collect tokens for the outstanding asynchronous requests.
    pub fn pending_async(&self) -> Vec<AsyncToken> {
        self.work
            .as_ref()
            .map(|work| work.pending_async().cloned().collect())
            .unwrap_or_default()
    }
    /// Whether calculation is waiting on external work.
    pub fn is_waiting(&self) -> bool {
        self.work
            .as_ref()
            .is_some_and(RecalcWork::is_waiting_external)
    }
    /// Return the amount of work still reported by the calculation.
    pub fn remaining(&self) -> usize {
        self.work.as_ref().map_or(0, RecalcWork::remaining)
    }
    /// Take the ledger used to classify subsequent returns.
    pub fn retire_returns(&mut self) -> AsyncReturns {
        self.cancel();
        std::mem::take(&mut self.returns)
    }
    /// Advance the pinned calculation under the supplied budget.
    pub fn advance(
        &mut self,
        budget: WorkBudget,
        observer: &mut dyn ReadObserver,
    ) -> RecalcProgress {
        let Some(work) = self.work.as_mut() else {
            return if self.failure.is_some() {
                RecalcProgress::Failed
            } else {
                RecalcProgress::Complete
            };
        };
        let progress = crate::step(&self.state, &self.inputs, work, budget, observer);
        self.collect();
        if matches!(progress, RecalcProgress::Complete | RecalcProgress::Failed) {
            let work = self.work.take().expect("terminal work");
            let failed = work.completion(CompletionOutcome::Failed, self.state.result_view(), None);
            match crate::finish(&mut self.state, &self.inputs, work) {
                Ok(delta) => self.record(delta.events().to_vec()),
                Err(failure) => {
                    self.failure = Some(failure);
                    self.record(vec![CalcEvent::Completed(failed)]);
                    return RecalcProgress::Failed;
                }
            }
        }
        progress
    }
    /// Deliver a value to the pinned calculation using its owner-issued token.
    pub fn complete_async(&mut self, token: &AsyncToken, value: CalcValue) -> AsyncDisposition {
        let disposition =
            self.returns
                .deliver(&self.state, &self.inputs, self.work.as_mut(), token, value);
        self.events.push(CalcEvent::AsyncReturned {
            token: token.id,
            disposition,
        });
        disposition
    }
    /// Cancel outstanding work for the pinned calculation.
    pub fn cancel(&mut self) {
        if let Some(work) = self.work.take() {
            let receipt =
                work.completion(CompletionOutcome::Cancelled, self.state.result_view(), None);
            self.returns.revoke();
            self.record(vec![CalcEvent::Completed(receipt)]);
        }
    }
}
