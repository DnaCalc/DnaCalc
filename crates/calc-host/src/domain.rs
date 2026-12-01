//! Owner coordination of connected workbook engines. Files and provider lifetimes belong
//! to the caller; this portable owner admits calculation and exchanges immutable input cuts.
use crate::{
    HostProgress, HostSession, HostState, ReadObserver, RecalcFailed, Unobserved, WorkBudget,
};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// A session the domain shares with whoever lends it to running code (HOST_LAYERS 5.8): the runtime's
/// registry holds the one handle that outlives every call.
pub(crate) type SharedSession = Rc<RefCell<HostSession>>;

/// Identity assigned to a workbook when it joins a calculation domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DomainWorkbookId(u64);
impl DomainWorkbookId {
    /// The domain identity of the runtime's workbook `id` (one registry: the identities are the same).
    pub(crate) fn of_book(id: u64) -> Self {
        Self(id)
    }
    /// The number this identity carries.
    pub fn get(self) -> u64 {
        self.0
    }
}
/// Identity of a domain save request. Use it to collect or cancel that request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomainSaveId(u64);

/// Why the domain could not admit an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainError {
    /// The domain already has calculation work in progress.
    Busy,
    /// The requested workbook or save identity is unavailable.
    UnknownWorkbook,
    /// The destination workbook has no external link at the specified index.
    UnknownLink,
    /// Cross-workbook circular/iterative sessions are not implemented by this owner.
    LinkedCycle {
        /// Tracker ID for cross-workbook cycle handling.
        owner: &'static str,
    },
}
impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DomainError {}

/// Outcome of one bounded step through a domain calculation.
#[derive(Debug)]
pub enum DomainProgress {
    /// A workbook's calculation advanced.
    Advanced {
        /// Identity of the workbook reporting this outcome.
        workbook: DomainWorkbookId,
        /// Progress reported by the workbook session.
        progress: HostProgress,
    },
    /// There is no calculation work left to advance.
    Complete,
    /// A workbook is waiting for an asynchronous result.
    Waiting {
        /// Identity of the workbook reporting this outcome.
        workbook: DomainWorkbookId,
    },
    /// A workbook's calculation failed and the domain calculation stopped.
    Failed {
        /// Identity of the workbook reporting this outcome.
        workbook: DomainWorkbookId,
        /// Failure reported by the workbook session.
        error: RecalcFailed,
    },
}

struct DomainWork {
    order: Vec<DomainWorkbookId>,
    cursor: usize,
    started: bool,
    full: bool,
    scopes: BTreeMap<DomainWorkbookId, crate::CalcScope>,
    remainder: Option<crate::CalcScope>,
    pins: BTreeMap<DomainWorkbookId, std::sync::Arc<crate::LinkedWorkbookSnapshot>>,
}

struct DomainSave {
    id: DomainSaveId,
    workbook: DomainWorkbookId,
    demand: crate::save::SaveDemand,
    policy: crate::SavePolicy,
    terminal: Option<Result<crate::PreparedSave, crate::SaveFailed>>,
}

/// Owns workbook sessions and calculates linked sources before their consumers.
///
/// A domain supplies each consumer with a snapshot of each linked source's
/// results from the current calculation request.
///
/// ```
/// use std::sync::Arc;
/// use calc_host::{
///     CalculationDomain, HostOptions, HostSession, MemorySource, OpenPolicy, blank_package,
/// };
///
/// let session = HostSession::open(
///     Arc::new(MemorySource::new(blank_package())),
///     &OpenPolicy::default(),
///     HostOptions::default(),
/// ).unwrap();
/// let mut domain = CalculationDomain::new();
/// let id = domain.insert_session(session).unwrap();
/// assert_eq!(domain.workbook_ids().collect::<Vec<_>>(), vec![id]);
/// assert!(domain.session(id).is_some());
/// ```
#[derive(Default)]
pub struct CalculationDomain {
    workbooks: BTreeMap<DomainWorkbookId, SharedSession>,
    links: BTreeMap<(DomainWorkbookId, u32), DomainWorkbookId>,
    work: Option<DomainWork>,
    save: Option<DomainSave>,
}
impl CalculationDomain {
    /// Create an empty calculation domain.
    pub fn new() -> Self {
        Self::default()
    }
    /// Wrap the host in a session and register it, returning its domain identity.
    pub fn insert(&mut self, host: HostState) -> Result<DomainWorkbookId, DomainError> {
        self.insert_session(HostSession::new(host))
    }
    /// Register a workbook session when the domain has no calculation in progress.
    pub fn insert_session(
        &mut self,
        session: HostSession,
    ) -> Result<DomainWorkbookId, DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        let id = DomainWorkbookId(crate::state::next_command_scope());
        self.workbooks.insert(id, Rc::new(RefCell::new(session)));
        Ok(id)
    }
    /// Register a shared session under the identity `id` (the runtime's workbook identity), so the
    /// runtime and the domain are one registry. A session already registered under `id` is replaced.
    pub(crate) fn insert_shared(
        &mut self,
        id: DomainWorkbookId,
        session: SharedSession,
    ) -> Result<(), DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        self.workbooks.insert(id, session);
        Ok(())
    }
    /// Drop a workbook from the domain: its links, both as destination and as source, go with it.
    pub(crate) fn remove(&mut self, id: DomainWorkbookId) -> Result<(), DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        if self.workbooks.remove(&id).is_none() {
            return Err(DomainError::UnknownWorkbook);
        }
        let consumers: Vec<_> =
            self.links.iter().filter(|(_, source)| **source == id).map(|(k, _)| *k).collect();
        self.links.retain(|(destination, _), source| *destination != id && *source != id);
        for (destination, number) in consumers {
            if let Some(book) = self.workbooks.get(&destination) {
                let _ = book.borrow_mut().host.set_linked_workbook(number, None);
            }
        }
        Ok(())
    }
    /// The shared handle of a registered workbook's session.
    pub(crate) fn shared(&self, id: DomainWorkbookId) -> Option<SharedSession> {
        self.workbooks.get(&id).cloned()
    }
    /// Get the authored and calculated state of a registered workbook.
    pub fn host(&self, id: DomainWorkbookId) -> Option<Ref<'_, HostState>> {
        self.session(id).map(|s| Ref::map(s, HostSession::host))
    }
    /// Get a registered workbook's session by domain identity.
    pub fn session(&self, id: DomainWorkbookId) -> Option<Ref<'_, HostSession>> {
        self.workbooks.get(&id).map(|s| s.borrow())
    }
    /// Before allowing an edit, invalidate destination contexts. No result from the old
    /// cut can remain current merely because a source later calculates an equal value.
    pub fn host_mut(&mut self, id: DomainWorkbookId) -> Result<RefMut<'_, HostState>, DomainError> {
        Ok(RefMut::map(self.session_mut(id)?, |s| &mut s.host))
    }
    /// Get mutable session access between calculations and invalidate dependent link snapshots.
    pub fn session_mut(&mut self, id: DomainWorkbookId) -> Result<RefMut<'_, HostSession>, DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        if !self.workbooks.contains_key(&id) {
            return Err(DomainError::UnknownWorkbook);
        }
        self.invalidate_consumers(id);
        self.workbooks[&id].try_borrow_mut().map_err(|_| DomainError::Busy)
    }
    fn invalidate_consumers(&mut self, id: DomainWorkbookId) {
        let mut changed = BTreeSet::from([id]);
        loop {
            let before = changed.len();
            for (&(destination, number), source) in &self.links {
                if changed.contains(source) {
                    let _ = self.workbooks[&destination]
                        .borrow_mut()
                        .host
                        .set_linked_workbook(number, None);
                    changed.insert(destination);
                }
            }
            if changed.len() == before {
                break;
            }
        }
    }
    /// Route the destination workbook's external link number to a registered source workbook.
    pub fn connect(
        &mut self,
        destination: DomainWorkbookId,
        number: u32,
        source: DomainWorkbookId,
    ) -> Result<(), DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        if !self.workbooks.contains_key(&source) {
            return Err(DomainError::UnknownWorkbook);
        }
        let host = self.workbooks.get(&destination).ok_or(DomainError::UnknownWorkbook)?;
        host.borrow_mut()
            .host
            .set_linked_workbook(number, None)
            .map_err(|_| DomainError::UnknownLink)?;
        self.links.insert((destination, number), source);
        self.invalidate_consumers(destination);
        Ok(())
    }
    /// Remove routing and the held snapshot for the destination's external link number.
    pub fn disconnect(
        &mut self,
        destination: DomainWorkbookId,
        number: u32,
    ) -> Result<(), DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        let host = self.workbooks.get(&destination).ok_or(DomainError::UnknownWorkbook)?;
        host.borrow_mut()
            .host
            .set_linked_workbook(number, None)
            .map_err(|_| DomainError::UnknownLink)?;
        self.links.remove(&(destination, number));
        self.invalidate_consumers(destination);
        Ok(())
    }
    /// Iterate over registered workbook identities in identity order.
    pub fn workbook_ids(&self) -> impl Iterator<Item = DomainWorkbookId> + '_ {
        self.workbooks.keys().copied()
    }
    /// Schedule the targets and their linked sources in dependency order.
    ///
    /// Use `full` to recalculate all formulas. Otherwise calculate dirty and volatile formulas.
    pub fn request_calculation(
        &mut self,
        targets: &[DomainWorkbookId],
        full: bool,
    ) -> Result<(), DomainError> {
        if self.work.is_some() {
            return Err(DomainError::Busy);
        }
        fn visit(
            domain: &CalculationDomain,
            id: DomainWorkbookId,
            visiting: &mut BTreeSet<DomainWorkbookId>,
            done: &mut BTreeSet<DomainWorkbookId>,
            order: &mut Vec<DomainWorkbookId>,
        ) -> Result<(), DomainError> {
            if !domain.workbooks.contains_key(&id) {
                return Err(DomainError::UnknownWorkbook);
            }
            if done.contains(&id) {
                return Ok(());
            }
            if !visiting.insert(id) {
                return Err(DomainError::LinkedCycle { owner: "dc-ylr" });
            }
            for (&(destination, _), &source) in &domain.links {
                if destination == id {
                    visit(domain, source, visiting, done, order)?;
                }
            }
            visiting.remove(&id);
            done.insert(id);
            order.push(id);
            Ok(())
        }
        let mut order = Vec::new();
        let (mut visiting, mut done) = (BTreeSet::new(), BTreeSet::new());
        for &id in targets {
            visit(self, id, &mut visiting, &mut done, &mut order)?;
        }
        self.work = Some(DomainWork {
            order,
            cursor: 0,
            started: false,
            full,
            scopes: BTreeMap::new(),
            remainder: None,
            pins: BTreeMap::new(),
        });
        Ok(())
    }
    /// Rebuild the selected domain workbooks and their linked sources, then Full.
    /// Validate the whole request before discarding any derived bindings.
    pub fn request_rebuild(&mut self, targets: &[DomainWorkbookId]) -> Result<(), DomainError> {
        if self.work.is_some()
            || self
                .workbooks
                .values()
                .any(|session| session.borrow().host.work.is_some())
        {
            return Err(DomainError::Busy);
        }
        self.request_calculation(targets, true)?;
        for id in &self.work.as_ref().expect("admitted rebuild").order {
            self.workbooks[id].borrow_mut().host.engine.rebuild_bindings();
        }
        Ok(())
    }
    /// Drive the current workbook's calculation with the supplied work budget.
    pub fn advance(&mut self, budget: WorkBudget) -> DomainProgress {
        self.advance_observed(budget, None, &mut Unobserved)
    }
    /// Drive one bounded step and report reads only for the selected workbook.
    pub fn advance_observed(
        &mut self,
        budget: WorkBudget,
        observed: Option<DomainWorkbookId>,
        observer: &mut dyn ReadObserver,
    ) -> DomainProgress {
        let Some(work) = self.work.as_mut() else {
            return DomainProgress::Complete;
        };
        let Some(&id) = work.order.get(work.cursor) else {
            self.work = None;
            self.prepare_domain_image();
            return DomainProgress::Complete;
        };
        if !work.started {
            let pins: Vec<_> = self
                .links
                .iter()
                .filter(|((destination, _), _)| *destination == id)
                .map(|((_, number), source)| (*number, work.pins[source].clone()))
                .collect();
            let shared = self.workbooks[&id].clone();
            let mut held = shared.borrow_mut();
            let host = &mut held.host;
            for (number, pin) in pins {
                host.set_linked_workbook(number, Some(pin))
                    .expect("connected link");
            }
            // A save may wait for an existing invocation, but cannot discharge
            // it by driving a successor after refreshing one of its source cuts.
            if let Some(save) = &mut self.save {
                if host.work.as_ref().is_some_and(|active| {
                    !active.live_inputs_current(&host.engine)
                        || !active.callables_current(&host.engine)
                }) {
                    save.terminal = Some(Err(crate::save::operation_failed(
                        "The source cut of an existing domain invocation changed",
                    )));
                    self.work = None;
                    return DomainProgress::Failed {
                        workbook: id,
                        error: RecalcFailed::Failed(crate::RecalcFailure::ExternalInputMismatch),
                    };
                }
            }
            if work.full {
                crate::calculate_full(host);
            } else {
                let scope = work
                    .scopes
                    .get(&id)
                    .cloned()
                    .unwrap_or(crate::CalcScope::Workbook);
                if let Some(active) = &host.work {
                    if host.engine.nodes().any(|n| {
                        scope.contains(n.anchor()) && !active.admission().scope.contains(n.anchor())
                    }) || active.admission().range_post_state
                        == crate::RangePostState::StillRequired
                    {
                        work.remainder = Some(scope);
                    }
                } else {
                    host.requested_calculation =
                        Some((scope, crate::EvalSelection::DirtyAndVolatile));
                    crate::calculate(host);
                }
            }
            work.started = true;
        }
        let shared = self.workbooks[&id].clone();
        let mut session = shared.borrow_mut();
        let progress = if observed == Some(id) {
            session.advance_observed(budget, observer).0
        } else {
            session.advance_observed(budget, &mut Unobserved).0
        };
        let host = &session.host;
        match progress {
            HostProgress::Waiting { .. } => DomainProgress::Waiting { workbook: id },
            HostProgress::Failed(error) => {
                if let Some(save) = &mut self.save {
                    save.terminal = Some(Err(crate::save::operation_failed(error.to_string())));
                }
                self.work = None;
                DomainProgress::Failed {
                    workbook: id,
                    error,
                }
            }
            HostProgress::Cancelled => {
                if let Some(save) = &mut self.save {
                    save.terminal = Some(Err(crate::SaveFailed::Cancelled));
                }
                self.work = None;
                DomainProgress::Advanced {
                    workbook: id,
                    progress,
                }
            }
            _ => {
                if host.work.is_none() {
                    if let Some(save) = &mut self.save {
                        if host
                            .last_calculation_completion
                            .as_ref()
                            .is_none_or(|receipt| {
                                receipt.admitted.model != host.revision()
                                    || receipt.results != host.engine.result_view()
                                    || !crate::save::save_completion_valid(receipt)
                            })
                        {
                            save.terminal = Some(Err(crate::save::operation_failed(
                                "A domain peer did not complete the save calculation",
                            )));
                            self.work = None;
                            return DomainProgress::Advanced {
                                workbook: id,
                                progress,
                            };
                        }
                    }
                    if let Some(scope) = work.remainder.take() {
                        let host = &mut session.host;
                        host.requested_calculation =
                            Some((scope, crate::EvalSelection::DirtyAndVolatile));
                        crate::calculate(host);
                        return DomainProgress::Advanced {
                            workbook: id,
                            progress,
                        };
                    }
                    if self.links.values().any(|source| *source == id) {
                        work.pins.insert(id, host.linked_snapshot());
                    }
                    work.cursor += 1;
                    work.started = false;
                }
                DomainProgress::Advanced {
                    workbook: id,
                    progress,
                }
            }
        }
    }

    /// P06: Save(true) admits dirty/volatile demand in every domain workbook,
    /// including unrelated peers. BeforeSave edits commit through the saved session.
    pub fn begin_save(
        &mut self,
        workbook: DomainWorkbookId,
        policy: &crate::SavePolicy,
        context: crate::ExcelSaveContext<'_>,
    ) -> Result<DomainSaveId, crate::SaveFailed> {
        if self.work.is_some() || self.save.is_some() {
            return Err(crate::save::operation_failed(
                "The domain already has pending work or a save image",
            ));
        }
        if !self.workbooks.contains_key(&workbook) {
            return Err(crate::save::operation_failed(
                "The saved workbook is unavailable",
            ));
        }
        let before = self.host(workbook).expect("checked workbook").revision();
        let normalized = self.workbooks[&workbook].borrow_mut().normalize_save_context(context);
        if self.host(workbook).expect("checked workbook").revision() != before {
            self.invalidate_consumers(workbook);
        }
        let demand = normalized?;
        if let Some(scope) = &demand.scope {
            let targets: Vec<_> = if demand.calculate_before_save {
                self.workbook_ids().collect()
            } else {
                vec![workbook]
            };
            for &id in &targets {
                let required = if id == workbook {
                    scope
                } else {
                    &crate::CalcScope::Workbook
                };
                if !crate::save::save_can_wait_for(
                    &self.host(id).expect("domain workbook"),
                    required,
                ) {
                    return Err(crate::save::operation_failed(
                        "An active domain calculation does not cover this save's requirements",
                    ));
                }
            }
            self.request_calculation(&targets, false)
                .map_err(|e| crate::save::operation_failed(e.to_string()))?;
            self.work
                .as_mut()
                .expect("admitted domain calculation")
                .scopes
                .insert(workbook, scope.clone());
        }
        let id = DomainSaveId(crate::state::next_command_scope());
        self.save = Some(DomainSave {
            id,
            workbook,
            demand,
            policy: policy.clone(),
            terminal: None,
        });
        if self.work.is_none() {
            self.prepare_domain_image();
        }
        Ok(id)
    }
    fn prepare_domain_image(&mut self) {
        let Some(save) = &mut self.save else {
            return;
        };
        if save.terminal.is_some() {
            return;
        }
        let saved = self.workbooks[&save.workbook].borrow();
        let host = &saved.host;
        if let Some(workbook_scope) = &save.demand.scope {
            let valid = self.workbooks.iter().all(|(id, session)| {
                if *id != save.workbook && !save.demand.calculate_before_save {
                    return true;
                }
                let scope = if *id == save.workbook {
                    workbook_scope
                } else {
                    &crate::CalcScope::Workbook
                };
                crate::save::save_scope_satisfied(&session.borrow().host, scope)
            });
            if !valid {
                save.terminal = Some(Err(crate::save::operation_failed(
                    "The domain save still has unmet calculation requirements",
                )));
                return;
            }
        }
        let completion = save
            .demand
            .scope
            .as_ref()
            .and(host.last_calculation_completion.clone());
        save.terminal = Some(crate::save::prepare_save_operation(
            host,
            &save.policy,
            save.demand.caches,
            completion,
        ));
    }
    /// Consume the completed save result. A pending save remains available for a later call.
    pub fn take_save(
        &mut self,
        id: DomainSaveId,
    ) -> Result<crate::PreparedSave, crate::SaveFailed> {
        let Some(save) = self.save.as_ref().filter(|save| save.id == id) else {
            return Err(crate::save::operation_failed(
                "The save identity is unavailable",
            ));
        };
        if save.terminal.is_none() {
            return Err(crate::save::operation_failed(
                "The domain save is still pending",
            ));
        }
        self.save
            .take()
            .expect("checked save")
            .terminal
            .expect("checked terminal image")
    }
    /// Cancel a pending save and its calculation. A completed result remains available to collect.
    pub fn cancel_save(&mut self, id: DomainSaveId) -> Result<(), DomainError> {
        let Some(save) = &mut self.save else {
            return Err(DomainError::UnknownWorkbook);
        };
        if save.id != id {
            return Err(DomainError::UnknownWorkbook);
        }
        if save.terminal.is_none() {
            if let Some(work) = self.work.take() {
                for id in work.order {
                    self.workbooks[&id].borrow_mut().cancel_calculation();
                }
            }
            save.terminal = Some(Err(crate::SaveFailed::Cancelled));
        }
        Ok(())
    }
    /// Deliver an asynchronous formula result to the identified workbook session.
    pub fn complete_async(
        &mut self,
        id: DomainWorkbookId,
        token: &crate::AsyncToken,
        value: crate::value::CalcValue,
    ) -> Result<crate::AsyncDisposition, DomainError> {
        Ok(self
            .workbooks
            .get(&id)
            .ok_or(DomainError::UnknownWorkbook)?
            .borrow_mut()
            .complete_async(token, value))
    }
}
