//! Host surfaces (UI_PLAN U0.02, dc-yxxe8): what the host opens on a view, queued by the connection that owns
//! it, and the admission of what comes back.
//!
//! A caller opens a surface with [`SkinHost::open_surface`] and a continuation. The continuation runs once:
//! with the view's answer, or with the reason the surface ended without one. It runs with no borrow of the host
//! held, so it may open the next surface. An answer that is stale, a second one, of the wrong kind, from another
//! connection or below the top modal surface is refused and resumes nothing.

use crate::file_grants::Grant;
use crate::{Connection, SkinHost, State, issue_incarnation};
use calc_skin::{
    Capability, Contribution, FileKind, GrantedFile, Prompt, PromptValue, Refusal, SURFACES, Service, SurfaceAnswer, SurfaceBody, SurfaceEnd, SurfaceFault, SurfaceId,
    SurfaceInput, SurfaceMessage, SurfaceOwner, SurfacePatch, SurfaceRequest,
};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

/// How a surface was settled, told to its opener once.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceOutcome {
    Answered(SurfaceAnswer),
    Ended(SurfaceEnd),
}

/// What a caller asks the host to open.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSpec {
    /// The connection whose command needs it ([`Connection::id`]). `None` is the first page connection of the
    /// person that speaks surfaces.
    pub connection: Option<u64>,
    pub parent: Option<SurfaceId>,
    pub owner: SurfaceOwner,
    pub modal: bool,
    pub body: SurfaceBody,
}

type Resume = Box<dyn FnOnce(SurfaceOutcome)>;
type Input = Rc<dyn Fn(SurfaceInput)>;

struct Open {
    request: SurfaceRequest,
    connection: u64,
    resume: Option<Resume>,
    input: Option<Input>,
    /// The files chosen for a file prompt so far.
    granted: Vec<Grant>,
}

#[derive(Default)]
pub(crate) struct Surfaces {
    next: u64,
    next_grant: u64,
    /// The files the last answered file prompt was answered with.
    pub(crate) chosen: Vec<Grant>,
    open: BTreeMap<SurfaceId, Open>,
    /// What each connection that speaks surfaces has yet to be sent, in order; the flag is whether it is a
    /// person's page.
    listeners: BTreeMap<u64, (bool, VecDeque<SurfaceMessage>)>,
}

/// A continuation to run once the host's state is released.
pub(crate) type Settled = Vec<(Resume, SurfaceOutcome)>;

pub(crate) fn run(settled: Settled) {
    for (resume, outcome) in settled {
        resume(outcome);
    }
}

fn refused(id: SurfaceId, why: SurfaceFault) -> Refusal {
    Refusal::SurfaceRefused { id, why }
}

impl Surfaces {
    pub(crate) fn listens(&self, connection: u64) -> bool {
        self.listeners.contains_key(&connection)
    }
    fn send(&mut self, connection: u64, message: SurfaceMessage) {
        if let Some((_, queue)) = self.listeners.get_mut(&connection) {
            queue.push_back(message);
        }
    }

    /// Post to the page that the pane `id` shows.
    pub(crate) fn post(&mut self, id: SurfaceId, text: String) {
        let Some(open) = self.open.get(&id) else { return };
        let (connection, incarnation) = (open.connection, open.request.incarnation);
        self.send(connection, SurfaceMessage::Posted { id, incarnation, text });
    }

    pub(crate) fn is_open(&self, id: SurfaceId) -> bool {
        self.open.contains_key(&id)
    }

    /// What the contribution `id` holds now.
    pub(crate) fn contribution(&self, id: SurfaceId) -> Option<&Contribution> {
        match &self.open.get(&id)?.request.body {
            SurfaceBody::Contribution(contribution) => Some(contribution),
            _ => None,
        }
    }

    pub(crate) fn on_input(&mut self, id: SurfaceId, handle: Input) -> bool {
        let Some(open) = self.open.get_mut(&id) else { return false };
        open.input = Some(handle);
        true
    }

    /// See [`SkinHost::update_surface`].
    pub(crate) fn update(&mut self, id: SurfaceId, patch: SurfacePatch) -> Result<u64, Refusal> {
        let open = self.open.get_mut(&id).ok_or(refused(id, SurfaceFault::Unknown))?;
        let fits = matches!(
            (&open.request.body, &patch),
            (SurfaceBody::Form(_), SurfacePatch::Form { .. })
                | (SurfaceBody::Pane(_), SurfacePatch::Pane { .. })
                | (SurfaceBody::Contribution(_), SurfacePatch::Contribution(_) | SurfacePatch::Invalidate { .. })
        );
        if !fits {
            return Err(refused(id, SurfaceFault::WrongType));
        }
        open.request.revision += 1;
        open.request.body.apply(&patch);
        let (connection, incarnation, revision) = (open.connection, open.request.incarnation, open.request.revision);
        self.send(connection, SurfaceMessage::Update { id, incarnation, revision, patch });
        Ok(revision)
    }

    /// Whether `connection` shows the surface `id`.
    pub(crate) fn shows(&self, connection: u64, id: SurfaceId, incarnation: u64) -> Result<(), Refusal> {
        let open = self.open.get(&id).ok_or(refused(id, SurfaceFault::Unknown))?;
        match () {
            () if open.connection != connection => Err(refused(id, SurfaceFault::Foreign)),
            () if open.request.incarnation != incarnation => Err(refused(id, SurfaceFault::Stale)),
            () => Ok(()),
        }
    }

    /// End surface `id`: tell its view when `notify`, and hand back its continuation with the reason.
    fn end(&mut self, id: SurfaceId, reason: SurfaceEnd, notify: bool, settled: &mut Settled) {
        let Some(mut open) = self.open.remove(&id) else { return };
        if notify {
            let SurfaceRequest { incarnation, revision, .. } = open.request;
            self.send(open.connection, SurfaceMessage::Cancel { id, incarnation, revision, reason });
        }
        if let Some(resume) = open.resume.take() {
            settled.push((resume, SurfaceOutcome::Ended(reason)));
        }
    }

    /// Take surface `id` from its view, when what it told of is over. Its continuation is not wanted any more.
    pub(crate) fn withdraw(&mut self, id: SurfaceId) {
        self.end(id, SurfaceEnd::Closed, true, &mut Vec::new());
    }

    fn end_where(&mut self, reason: SurfaceEnd, notify: bool, which: impl Fn(&Open) -> bool) -> Settled {
        let ids: Vec<SurfaceId> = self.open.iter().filter(|(_, open)| which(open)).map(|(id, _)| *id).collect();
        let mut settled = Vec::new();
        for id in ids {
            self.end(id, reason, notify, &mut settled);
        }
        settled
    }

    /// A client said Hello on `connection`. The client before it is gone: what waited for its answer ends, and
    /// what persists is sent to the new one as it stands. Without the feature the connection has no surfaces.
    pub(crate) fn attach(&mut self, connection: u64, speaks: bool, person: bool) -> Settled {
        self.listeners.remove(&connection);
        if !speaks {
            return self.end_where(SurfaceEnd::Disconnected, false, |open| open.connection == connection);
        }
        let settled = self.end_where(SurfaceEnd::Disconnected, false, |open| {
            open.connection == connection && !open.request.body.persists(open.request.modal)
        });
        let standing = self
            .open
            .values()
            .filter(|open| open.connection == connection)
            .map(|open| SurfaceMessage::Open(open.request.clone()))
            .collect();
        self.listeners.insert(connection, (person, standing));
        settled
    }

    /// `connection` is gone.
    pub(crate) fn detach(&mut self, connection: u64) -> Settled {
        self.listeners.remove(&connection);
        self.end_where(SurfaceEnd::Disconnected, false, |open| open.connection == connection)
    }

    /// The host's workbook was replaced: nothing opened for the old one stands.
    pub(crate) fn replace_workbook(&mut self) -> Settled {
        self.end_where(SurfaceEnd::WorkbookReplaced, true, |_| true)
    }

    pub(crate) fn take(&mut self, connection: u64) -> Vec<SurfaceMessage> {
        self.listeners.get_mut(&connection).map(|(_, queue)| queue.drain(..).collect()).unwrap_or_default()
    }

    pub(crate) fn pending(&self, connection: u64) -> bool {
        self.listeners.get(&connection).is_some_and(|(_, queue)| !queue.is_empty())
    }

    /// The modal surface that must be answered first, when one is open.
    fn top_modal(&self) -> Option<SurfaceId> {
        self.open.iter().rev().find(|(_, open)| open.request.modal).map(|(id, _)| *id)
    }

    /// Whether `id` is `ancestor` or was opened from it.
    fn within(&self, id: SurfaceId, ancestor: SurfaceId) -> bool {
        let mut at = Some(id);
        while let Some(current) = at {
            if current == ancestor {
                return true;
            }
            at = self.open.get(&current).and_then(|open| open.request.parent);
        }
        false
    }

    fn admit(&self, connection: u64, id: SurfaceId, incarnation: u64, revision: u64) -> Result<&Open, Refusal> {
        let open = self.known(connection, id, incarnation, revision)?;
        if self.top_modal().is_some_and(|top| !self.within(id, top)) {
            return Err(refused(id, SurfaceFault::NotTop));
        }
        Ok(open)
    }

    fn known(&self, connection: u64, id: SurfaceId, incarnation: u64, revision: u64) -> Result<&Open, Refusal> {
        let open = self.open.get(&id).ok_or(refused(id, SurfaceFault::Unknown))?;
        if open.connection != connection {
            return Err(refused(id, SurfaceFault::Foreign));
        }
        if open.request.incarnation != incarnation || open.request.revision != revision {
            return Err(refused(id, SurfaceFault::Stale));
        }
        Ok(open)
    }

    /// Take the one answer of surface `id` from `connection`.
    pub(crate) fn answer(
        &mut self,
        connection: u64,
        (id, incarnation, revision): (SurfaceId, u64, u64),
        answer: SurfaceAnswer,
    ) -> Result<Settled, Refusal> {
        let open = self.admit(connection, id, incarnation, revision)?;
        if open.request.body.persists(open.request.modal) || !answer.fits(&open.request.body) {
            return Err(refused(id, SurfaceFault::WrongType));
        }
        let named = |file: &GrantedFile| open.granted.iter().any(|grant| grant.file == *file);
        if let SurfaceAnswer::Files(files) = &answer && !files.iter().all(named) {
            return Err(refused(id, SurfaceFault::WrongType));
        }
        // Whatever was opened from it goes with it.
        let mut settled = self.end_where(SurfaceEnd::Cancelled, true, |other| other.request.parent == Some(id));
        let open = self.open.remove(&id);
        if let Some(mut open) = open {
            if let SurfaceAnswer::Files(files) = &answer {
                open.granted.retain(|grant| files.contains(&grant.file));
                self.chosen = open.granted;
            }
            settled.extend(open.resume.take().map(|resume| (resume, SurfaceOutcome::Answered(answer))));
        }
        Ok(settled)
    }

    /// Take a file the person chose for the file prompt `key`: its content to read, or a name to save under.
    pub(crate) fn grant(
        &mut self,
        connection: u64,
        (id, incarnation, revision): (SurfaceId, u64, u64),
        name: String,
        content: Option<Vec<u8>>,
    ) -> Result<GrantedFile, Refusal> {
        let SurfaceBody::FilePrompt(prompt) = &self.admit(connection, id, incarnation, revision)?.request.body else {
            return Err(refused(id, SurfaceFault::WrongType));
        };
        if content.is_some() != (prompt.kind != FileKind::SaveAs) {
            return Err(crate::invalid("A file to open has content, and a name to save under has none"));
        }
        let fits = |name: &str| {
            !name.trim().is_empty() && !name.ends_with(['.', ' ']) && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
                && !name.chars().any(char::is_control)
        };
        // A file of a chosen folder comes with its path in the folder, which has the folder's name in front.
        let named = match prompt.kind {
            FileKind::Folder => name.contains('/') && name.split('/').all(fits),
            FileKind::Open | FileKind::SaveAs => fits(&name),
        };
        if !named {
            return Err(crate::invalid("That is not a file name"));
        }
        self.next_grant += 1;
        let file = GrantedFile { handle: format!("file-{}", self.next_grant), name };
        self.open.get_mut(&id).expect("admitted").granted.push(Grant { connection, file: file.clone(), content });
        Ok(file)
    }

    /// Take live input for surface `id` from `connection`: the handler to call, or the continuations of a
    /// surface the person closed.
    pub(crate) fn input(
        &mut self,
        connection: u64,
        (id, incarnation, revision): (SurfaceId, u64, u64),
        input: &SurfaceInput,
    ) -> Result<(Option<Input>, Settled), Refusal> {
        // What a pane's page posts does not depend on how the pane is shown, nor on a question in front of it: a
        // pane that opens behind one says that it is ready.
        let open = match (input, self.open.get(&id)) {
            (SurfaceInput::Posted(_), Some(open)) => self.known(connection, id, incarnation, open.request.revision)?,
            _ => self.admit(connection, id, incarnation, revision)?,
        };
        if !input.fits(&open.request.body) {
            return Err(refused(id, SurfaceFault::WrongType));
        }
        let closed = matches!(input, SurfaceInput::Closed | SurfaceInput::Pane(calc_skin::PaneOutcome::Closed));
        if !closed {
            return Ok((open.input.clone(), Vec::new()));
        }
        let handler = open.input.clone();
        let mut settled = self.end_where(SurfaceEnd::Cancelled, true, |other| other.request.parent == Some(id));
        let resume = self.open.remove(&id).and_then(|mut open| open.resume.take());
        settled.extend(resume.map(|resume| (resume, SurfaceOutcome::Answered(SurfaceAnswer::Closed))));
        Ok((handler, settled))
    }
}

impl State {
    pub(crate) fn open_surface(&mut self, spec: SurfaceSpec, resume: Resume) -> Result<SurfaceId, Refusal> {
        let SurfaceSpec { connection, parent, owner, modal, body } = spec;
        let unspoken = || Refusal::NotNegotiated { what: "Message::Surface".into(), minor: 1, feature: Some(SURFACES.into()) };
        let connection = match connection {
            Some(connection) => self.surfaces.listeners.contains_key(&connection).then_some(connection),
            None => self.surfaces.listeners.iter().find(|(_, (person, _))| *person).map(|(id, _)| *id),
        }
        .ok_or_else(unspoken)?;
        if let SurfaceBody::Service(service) = &body {
            if service.inputs() > Service::MAX_INPUTS {
                return Err(crate::invalid("The service job has too many inputs"));
            }
            let printing = matches!(service, Service::Print { .. } | Service::Preview { .. } | Service::PrintSheet { .. } | Service::PrintSheets { .. });
            if printing && !crate::query::capabilities(self).supported.contains(&Capability::Printing) {
                return Err(Refusal::NotAvailableHere { capability: Capability::Printing, route: None });
            }
        }
        if parent.is_some_and(|parent| !self.surfaces.open.contains_key(&parent)) {
            return Err(crate::invalid("The surface's parent is not open"));
        }
        self.surfaces.next += 1;
        let id = SurfaceId(self.surfaces.next);
        let request = SurfaceRequest {
            id,
            parent,
            incarnation: self.runtime.incarnation(issue_incarnation),
            window: self.window_number(),
            workbook: self.stamp().workbook,
            owner,
            revision: 1,
            modal,
            body,
        };
        // A provider's next generation at the same placement takes the place of the one shown.
        let mut replaced = Vec::new();
        if let SurfaceBody::Contribution(next) = &request.body {
            replaced = self.surfaces.end_where(SurfaceEnd::Closed, true, |open| {
                open.connection == connection
                    && matches!(&open.request.body, SurfaceBody::Contribution(shown)
                        if shown.provider == next.provider && shown.placement == next.placement)
            });
        }
        self.surfaces.send(connection, SurfaceMessage::Open(request.clone()));
        self.surfaces.open.insert(id, Open { request, connection, resume: Some(resume), input: None, granted: Vec::new() });
        self.surface_settled.extend(replaced);
        Ok(id)
    }
}

impl SkinHost {
    fn settle(&self) {
        let settled = std::mem::take(&mut self.state.borrow_mut().surface_settled);
        run(settled);
    }

    /// Open a surface on a view. `resume` is called once: with the view's answer, or with why the surface ended
    /// without one. Refused when the view did not negotiate surfaces or lacks the capability the body needs.
    pub fn open_surface(
        &self,
        spec: SurfaceSpec,
        resume: impl FnOnce(SurfaceOutcome) + 'static,
    ) -> Result<SurfaceId, Refusal> {
        let id = self.state.borrow_mut().open_surface(spec, Box::new(resume))?;
        self.settle();
        Ok(id)
    }

    /// Have `handle` receive the live input of surface `id`.
    pub fn on_surface_input(&self, id: SurfaceId, handle: impl Fn(SurfaceInput) + 'static) -> bool {
        self.state.borrow_mut().surfaces.on_input(id, Rc::new(handle))
    }

    /// Change a surface that stays open. Its revision rises: input for the state before it is refused as stale.
    pub fn update_surface(&self, id: SurfaceId, patch: SurfacePatch) -> Result<u64, Refusal> {
        self.state.borrow_mut().surfaces.update(id, patch)
    }

    /// The owner ends a surface: closes what it showed, or withdraws a question. A caller still waiting is told
    /// once. `false` when the surface was already gone.
    pub fn end_surface(&self, id: SurfaceId, reason: SurfaceEnd) -> bool {
        let settled = {
            let mut state = self.state.borrow_mut();
            if !state.surfaces.open.contains_key(&id) {
                return false;
            }
            let mut settled = state.surfaces.end_where(SurfaceEnd::Cancelled, true, |other| other.request.parent == Some(id));
            state.surfaces.end(id, reason, true, &mut settled);
            settled
        };
        run(settled);
        true
    }

    /// A provider unloaded: everything it showed ends. Returns how many surfaces that was.
    pub fn unload_provider(&self, provider: &str) -> usize {
        let settled = self.state.borrow_mut().surfaces.end_where(SurfaceEnd::ProviderUnloaded, true, |open| {
            matches!(&open.request.owner, SurfaceOwner::Provider { provider: owner } if owner == provider)
        });
        let ended = settled.len();
        run(settled);
        ended
    }

    /// The surfaces open on this host's window, oldest first.
    pub fn open_surfaces(&self) -> Vec<SurfaceRequest> {
        self.state.borrow().surfaces.open.values().map(|open| open.request.clone()).collect()
    }
}

impl Connection {
    /// The number of this connection within its host, which a surface is opened on ([`SurfaceSpec`]).
    pub fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn answer_surface(&self, key: (SurfaceId, u64, u64), mut answer: SurfaceAnswer) -> Result<(), Refusal> {
        if let SurfaceAnswer::Value(value @ PromptValue::Entry(_)) = &mut answer {
            // Read before it is admitted, so that what the prompt does not take leaves it open.
            let read = {
                let state = self.host.borrow();
                state.surfaces.open.get(&key.0).and_then(|open| match &open.request.body {
                    SurfaceBody::Prompt(Prompt::ApplicationInput { type_mask, .. }) => {
                        Some(crate::application_input::read(&state.session(), value, *type_mask, state.runtime.display_alerts()))
                    }
                    _ => None,
                })
            };
            *value = read.unwrap_or(Err(SurfaceFault::WrongType)).map_err(|why| {
                let told = self.agreement.borrow().as_ref().is_none_or(|agreed| agreed.minor >= 10);
                refused(key.0, if told { why } else { SurfaceFault::WrongType })
            })?;
        }
        let settled = self.host.borrow_mut().surfaces.answer(self.id, key, answer)?;
        run(settled);
        Ok(())
    }

    pub(crate) fn surface_input(&self, key: (SurfaceId, u64, u64), input: SurfaceInput) -> Result<(), Refusal> {
        let (handler, settled) = self.host.borrow_mut().surfaces.input(self.id, key, &input)?;
        if let Some(handler) = handler {
            handler(input);
        }
        run(settled);
        Ok(())
    }
}
