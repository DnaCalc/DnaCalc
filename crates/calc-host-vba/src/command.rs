//! Running a workbook project's Subs and Functions through the command route
//! (dc-vba-command-es70w). One call is one isolated invocation with one outcome: a success, a
//! run-time error that reached the caller, or a typed refusal naming the first member or command
//! the run needed that is not modelled. The execution policy's denials of the call are recorded
//! whether or not VBA caught the error. A procedure call is not an automatic event: events have
//! their own delivery records (`HostSession::workbook_event_failures`).
use super::{DialogAnswers, DialogCall, DialogQuestion, DialogReply, SheetId, WorkbookEvents, calcforms};
use calc_vba::events::{FinishedRun, PausedRun, RunProgress};
use calc_vba::run_values::Handover;
use calc_host::automation::{BookTarget, WorkbookAutomation, macro_and_book};
use calc_host::HostSession;
use calc_host::portability::Need;
pub use calc_vba::events::{
    ProcedureArg, ProcedureEntry, ProcedureError, ProcedureKind, ProcedureResult,
};
use std::rc::Rc;

/// How the procedure was reached; events are not in this log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvocationKind {
    /// The command route (`dnacalc run`, a host command): a caller named the procedure.
    Command,
    /// The user chose a worksheet drawing with an assigned macro.
    ShapeClick,
}

/// One request the execution policy denied during an invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    /// The shared dotted capability key.
    pub capability: String,
    /// The detail the request named (a path, a ProgID) or the descriptor member (`_Application.Run`).
    pub subject: String,
    /// Where the policy sits: `vba-host` (CalcVBA's host services) or `object-model`.
    pub layer: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The procedure returned; a Sub returns `Empty`.
    Success(ProcedureResult),
    /// A VBA run-time error reached the caller.
    RuntimeError { number: i32, description: String, source: String },
    /// No such public Sub or Function, or the argument count did not fit it.
    NotCallable(String),
    /// A host member the run needed is not modelled. `member` is the descriptor member as the
    /// refusal names it; `owner` is the work package that owns it.
    Refused { member: String, owner: String, reason: String },
    /// A call needed a facility this invocation could not use.
    NotAvailableHere { member: String, capability: Need, route: Option<&'static str> },
    /// The run exceeded its step budget or the backend failed.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InvocationRecord {
    /// `Module.Name` as the catalogue spells it, or the request when none matched.
    pub entry: String,
    pub kind: InvocationKind,
    pub outcome: Outcome,
    /// Requests the policy denied during the call, even when VBA caught the error.
    pub denials: Vec<Denial>,
    /// Every Excel member the call asked for that is not modelled, as a refusal names it, each once and in the
    /// order asked, even when VBA caught the error. `outcome` holds the first.
    pub missing: Vec<String>,
    /// Requests the policy allowed (the audit total less the denials), for the Guarded/Full record.
    pub allowed: u64,
    /// Dialog calls made by this invocation when the caller supplied a headless answer source.
    pub dialogs: Vec<DialogCall>,
    /// The last request about an outside object that failed during the call, even when VBA caught
    /// its error: what was asked, the route, who decided and what the COM server answered.
    pub outside_failure: Option<Box<calc_vba::policy::OutsideCall>>,
    /// The last failed call of one of DNA Calc's own objects, also when VBA caught its error.
    pub own_failure: Option<String>,
}

fn shape_refusal(member: String, owner: &str) -> Outcome {
    Outcome::Refused {
        reason: format!("DNA Calc does not model {member} yet ({owner})"),
        member,
        owner: owner.to_owned(),
    }
}

/// `DNA Calc does not model {what} yet ({owner})` back into its parts.
fn split_refusal(reason: &str) -> (String, String) {
    let body = reason.strip_prefix("DNA Calc does not model ").unwrap_or(reason);
    if let Some(inner) = body.strip_suffix(')')
        && let Some((what, owner)) = inner.rsplit_once(" yet (")
    {
        return (what.to_owned(), owner.to_owned());
    }
    (body.to_owned(), String::new())
}

/// How far a macro got ([`WorkbookEvents::run_procedure_waiting`]).
pub enum MacroProgress {
    Finished(InvocationRecord, Vec<calc_skin::ViewRequest>),
    /// It waits at this prompt.
    Waiting(DialogQuestion, PausedMacro),
}

/// A macro paused at a prompt. Dropping it gives the run up: none of its code runs any more.
pub struct PausedMacro {
    events: Rc<WorkbookEvents>,
    entry: ProcedureEntry,
    run: PausedRun,
    /// The object on the sheet whose click started it, for `Application.Caller`.
    caller: Option<String>,
    /// It opened a workbook, whose own macro is what waits.
    within: Option<Box<Opening>>,
}

/// A macro of a workbook that `Workbooks.Open` opened, which waits while the call does.
struct Opening {
    runtime: Rc<calc_host::automation::HostRuntime>,
    workbook: u64,
    prompt: Option<PausedPrompt>,
}

/// Given up with the macro that opened the workbook, unless it was answered.
impl Drop for Opening {
    fn drop(&mut self) {
        if self.prompt.take().is_some()
            && let Some(session) = self.runtime.session_of(self.workbook)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            session.abandon_events();
        }
    }
}

/// What a workbook's code asked, and that code.
type Asked = (DialogQuestion, PausedPrompt);

/// Run `call` on the session of `workbook`, which another workbook's macro opened. That macro's own `session` is lent, so
/// that the code in the opened workbook reaches it.
fn in_opened<T>(
    events: &WorkbookEvents, session: &mut HostSession, workbook: u64, call: impl FnOnce(&mut HostSession) -> Option<T>,
) -> Option<T> {
    let runtime = events.automation.runtime();
    let asked = events.automation.with_event_session(session, events.file_project, || {
        // It may have closed itself.
        let opened = runtime.session_of(workbook)?;
        let mut opened = opened.try_borrow_mut().ok()?;
        call(&mut opened)
    });
    // Its handler may have held the application, and the macro that opened the workbook goes on now.
    runtime.go_on_with_macro();
    asked
}

/// The workbook opened: its own macros run, up to their first question.
fn start_opened(events: &WorkbookEvents, session: &mut HostSession, workbook: u64) -> Option<Asked> {
    let runtime = events.automation.runtime();
    in_opened(events, session, workbook, |opened| {
        opened.notify_workbook_open();
        let project = runtime.project_of(workbook)?.downcast::<WorkbookEvents>().ok()?;
        project.take_prompt(opened)
    })
}

fn answer_opened(events: &WorkbookEvents, session: &mut HostSession, mut opening: Box<Opening>, reply: DialogReply) -> Option<Asked> {
    in_opened(events, session, opening.workbook, |opened| {
        let (asked, failed) = opening.prompt.take()?.answer(opened, reply);
        if let Some(reason) = failed {
            opened.record_scheduled_macro_failure(reason);
        }
        asked
    })
}

fn called_by<T>(caller: Option<&str>, call: impl FnOnce() -> T) -> T {
    match caller {
        Some(name) => WorkbookAutomation::with_shape_caller(name, call),
        None => call(),
    }
}

impl PausedMacro {
    /// Answer the prompt on the session the macro began on, and go on to the next one or to the end.
    pub fn answer(mut self, session: &mut HostSession, reply: DialogReply) -> MacroProgress {
        if let Some(opening) = self.within.take() {
            let workbook = opening.workbook;
            let asked = answer_opened(&self.events, session, opening, reply);
            return self.after_opened(session, workbook, asked);
        }
        let Self { events, entry, run, caller, .. } = self;
        let progress = events.automation.with_event_session(session, events.file_project, || {
            called_by(caller.as_deref(), || run.answer(reply))
        });
        events.macro_progress(session, entry, caller, progress)
    }

    /// The macros of `workbook`, which this one opened, `asked` something, or have ended: then this one goes on.
    fn after_opened(mut self, session: &mut HostSession, workbook: u64, asked: Option<Asked>) -> MacroProgress {
        match asked {
            Some((question, prompt)) => {
                let runtime = self.events.automation.runtime();
                self.within = Some(Box::new(Opening { runtime, workbook, prompt: Some(prompt) }));
                MacroProgress::Waiting(question, self)
            }
            None => self.answer(session, DialogReply::Opened { workbook }),
        }
    }

    /// `Module.Name` as the catalogue spells it.
    pub fn procedure(&self) -> String {
        format!("{}.{}", self.entry.module, self.entry.name)
    }
}

/// What waits in a project outside a macro the page asked for ([`WorkbookEvents::take_prompt`]): the handler of an
/// event, or a macro the application started. Dropping it gives the code up.
pub enum PausedPrompt {
    Event(PausedHandler),
    Macro(PausedMacro),
}

/// The handler of an event that waits.
pub struct PausedHandler {
    events: Rc<WorkbookEvents>,
    waiting: calc_vba::events::PausedEvent,
    /// It opened a workbook, whose own macro is what waits.
    within: Option<Box<Opening>>,
}

impl PausedHandler {
    /// Answer its question and go on, to the next question of the project or to the end.
    fn answer(self, session: &mut HostSession, reply: DialogReply) -> Option<Asked> {
        let Self { events, mut waiting, within } = self;
        if let Some(opening) = within {
            let workbook = opening.workbook;
            let asked = answer_opened(&events, session, opening, reply);
            return Self { events, waiting, within: None }.after_opened(session, workbook, asked);
        }
        waiting.answer(reply);
        events.page.waiting.replace(Some(waiting));
        session.resume_events();
        events.take_prompt(session)
    }

    /// As [`PausedMacro::after_opened`].
    fn after_opened(mut self, session: &mut HostSession, workbook: u64, asked: Option<Asked>) -> Option<Asked> {
        match asked {
            Some((question, prompt)) => {
                let runtime = self.events.automation.runtime();
                self.within = Some(Box::new(Opening { runtime, workbook, prompt: Some(prompt) }));
                Some((question, PausedPrompt::Event(self)))
            }
            None => self.answer(session, DialogReply::Opened { workbook }),
        }
    }
}

impl PausedPrompt {
    /// Answer the prompt on the workbook's session: the next prompt, if there is one, and the reason the macro
    /// failed, if it did. A failed event handler joins the workbook's event failures.
    pub fn answer(
        self,
        session: &mut HostSession,
        reply: DialogReply,
    ) -> (Option<(DialogQuestion, PausedPrompt)>, Option<String>) {
        match self {
            Self::Event(waiting) => (waiting.answer(session, reply), None),
            Self::Macro(paused) => {
                let events = paused.events.clone();
                let failed = events.started(paused.answer(session, reply)).err();
                (events.take_prompt(session), failed.map(|error| error.description()))
            }
        }
    }

    /// The macro, or the event whose handler waits.
    pub fn procedure(&self) -> String {
        match self {
            Self::Event(handler) => handler.waiting.event(),
            Self::Macro(paused) => paused.procedure(),
        }
    }
}

thread_local! {
    /// The projects of this thread whose objects another one may call.
    static PROJECTS: std::cell::RefCell<Vec<std::rc::Weak<WorkbookEvents>>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn may_be_called(project: &Rc<WorkbookEvents>) {
    PROJECTS.with_borrow_mut(|projects| {
        projects.retain(|project| project.strong_count() > 0);
        projects.push(Rc::downgrade(project));
    });
}

impl WorkbookEvents {
    /// Let the prompts of event handlers, and of the macros the application starts, wait for a page that takes
    /// them with [`Self::take_prompt`] after everything that can run them.
    pub fn wait_for_page(&self) {
        self.page.answers.set(true);
    }

    pub(crate) fn waits_for_page(&self) -> bool {
        self.page.answers.get()
    }

    /// Whether [`Self::take_prompt`] has something to take. The name of the macro or event.
    pub fn waits_at_prompt(&self) -> Option<String> {
        if let Some((_, paused)) = &*self.waiting_macro.borrow() {
            return Some(paused.procedure());
        }
        self.page.waiting.borrow().as_ref().map(|waiting| waiting.event())
    }

    /// The prompt that waits outside a macro the page asked for, once. `None` also when what waited has ended: it waited
    /// for the macros of a workbook it opened, which run here on `session` lent to them.
    pub fn take_prompt(self: &Rc<Self>, session: &mut HostSession) -> Option<(DialogQuestion, PausedPrompt)> {
        if let Some((question, paused)) = self.waiting_macro.take() {
            return Some((question, PausedPrompt::Macro(paused)));
        }
        let mut waiting = self.page.waiting.take()?;
        let question = waiting.question()?;
        let handler = PausedHandler { events: self.clone(), waiting, within: None };
        if let DialogQuestion::Opening { workbook } = question {
            let asked = start_opened(self, session, workbook);
            return handler.after_opened(session, workbook, asked);
        }
        Some((question, PausedPrompt::Event(handler)))
    }

    /// Run the macro an application command registered (`OnTime`, `OnKey`, `OnUndo`), which may wait for the page.
    /// `None` when it cannot: the caller runs it to its end.
    pub(crate) fn start_registered(
        self: &Rc<Self>,
        session: &mut HostSession,
        name: &str,
    ) -> Option<Result<calc_object_model::AutoValue, calc_object_model::AutoError>> {
        if !self.page.answers.get() || self.automation.is_lent() {
            return None;
        }
        let (book, request) = macro_and_book(name);
        if let Some(book) = book {
            self.automation.locate_book(&unquote_book(book)).ok().filter(|target| matches!(target, BookTarget::This))?;
        }
        let (request, written) = split_arguments(request);
        let arguments = written.map_or(Some(Vec::new()), written_arguments)?;
        let entry = self.resolve(&request).ok()?;
        let progress = self.begin(session, entry, &arguments, None);
        Some(self.started(progress))
    }

    /// Let the project's modeless forms take the input their windows have. A form whose code waits for the page is
    /// kept for [`Self::take_prompt`]. The reason, when that code failed.
    pub fn serve_forms(self: &Rc<Self>, session: &mut HostSession) -> Result<(), String> {
        self.take_input(session, "UserForm", || self.project.serve_forms(self.max_steps))
    }

    /// The sheets whose controls are live: they run on CalcForms.
    pub fn control_sheets(&self) -> impl Iterator<Item = SheetId> + '_ {
        self.sheet_controls.iter().map(|(sheet, ..)| *sheet)
    }

    /// The controls on `sheet` as they are now, after `known`, their last drawing, and the text that a Ctrl+C in one
    /// of them took. `None` while a macro runs.
    pub fn draw_sheet_controls(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        known: Option<&calcforms::SheetDrawing>,
    ) -> Option<(calcforms::SheetDrawing, Option<String>)> {
        let (_, module, places) = self.sheet_controls.iter().find(|(own, ..)| *own == sheet)?;
        if self.automation.is_lent() {
            return None;
        }
        let moved = self.see_moved_cells(session.host());
        let (mut drawing, copied) = self.automation.with_event_session(session, self.file_project, || {
            if moved {
                self.build_controls();
            }
            self.project.draw_sheet_controls(module, known)
        })?;
        for control in &mut drawing.controls {
            control.moved = !crate::stands_in_file(places, &control.name, control.place);
        }
        Some((drawing, copied))
    }

    /// Give the controls on `sheet` one input of the person ([`calc_vba::events::EventProject::sheet_controls_input`]). Code
    /// that waits for the page is kept for [`Self::take_prompt`]. The reason, when code failed.
    pub fn sheet_controls_input(self: &Rc<Self>, session: &mut HostSession, sheet: SheetId, input: &str) -> Result<(), String> {
        let Some((_, module, _)) = self.sheet_controls.iter().find(|(own, ..)| *own == sheet) else { return Ok(()) };
        self.take_input(session, module, || Some(self.project.sheet_controls_input(module, input, self.max_steps)))
    }

    fn take_input(
        self: &Rc<Self>,
        session: &mut HostSession,
        module: &str,
        serve: impl FnOnce() -> Option<RunProgress>,
    ) -> Result<(), String> {
        if self.automation.is_lent() {
            return Ok(());
        }
        let progress = self.automation.with_event_session(session, self.file_project, serve);
        let entry = ProcedureEntry {
            module: module.into(),
            name: "Events".into(),
            kind: ProcedureKind::Sub,
            public: false,
            parameters: Vec::new(),
        };
        let progress = match progress {
            // Input comes often and is no macro of its own in the record of what ran.
            None => return Ok(()),
            Some(RunProgress::Finished(FinishedRun { result: Ok(_), .. })) => return Ok(()),
            Some(progress) => self.macro_progress(session, entry, None, progress),
        };
        self.started(progress).map(|_| ()).map_err(|error| error.description())
    }

    /// The outcome of a macro the application started. One that waits is kept for [`Self::take_prompt`].
    fn started(&self, progress: MacroProgress) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        use calc_object_model::{AutoError, AutoValue};
        match progress {
            MacroProgress::Waiting(question, paused) => {
                self.waiting_macro.replace(Some((question, paused)));
                self.automation.runtime().hold_for_macro();
                Ok(AutoValue::Empty)
            }
            MacroProgress::Finished(record, _) => match record.outcome {
                Outcome::Success(_) => Ok(AutoValue::Empty),
                Outcome::RuntimeError { number, description, .. } => Err(AutoError::excel(number, description)),
                Outcome::Refused { member, owner, .. } => Err(AutoError::excel(1004, format!("DNA Calc does not model {member} yet ({owner})"))),
                other => Err(AutoError::excel(1004, format!("{}: {other:?}", record.entry))),
            },
        }
    }

    /// Run the project's `Auto_Open`, a Sub without arguments in a standard module, as Excel does after `Workbook_Open`
    /// when a person opens the workbook (Microsoft, Workbook.RunAutoMacros; mvr1 finding 6). Nothing to run is Ok.
    pub(crate) fn run_auto_open(&self, session: &mut HostSession) -> Result<(), String> {
        let Some(entry) = self.procedures().into_iter().find(|entry| {
            entry.name.eq_ignore_ascii_case("Auto_Open")
                && entry.kind == ProcedureKind::Sub
                && entry.parameters.is_empty()
                && self.module_kinds.get(&entry.module.to_ascii_lowercase())
                    == Some(&calc_vba::events::ModuleKind::Standard)
        }) else {
            return Ok(());
        };
        let owner = self.application.owner.borrow().upgrade();
        if let Some(owner) = owner.filter(|_| self.page.answers.get() && !self.automation.is_lent()) {
            let name = format!("{}.Auto_Open", entry.module);
            let progress = owner.begin(session, entry, &[], None);
            return owner.started(progress).map(|_| ()).map_err(|error| format!("{name}: {}", error.description()));
        }
        let (result, _) = self.lend(session, || {
            self.project.run_procedure_recorded(&entry.module, &entry.name, &[], self.max_steps)
        });
        result.map(|_| ()).map_err(|error| format!("{}.Auto_Open: {error:?}", entry.module))
    }

    /// Subs and Functions in the project's procedural modules, without those that the program itself adds to a project.
    pub fn procedures(&self) -> Vec<ProcedureEntry> {
        self.project.procedures().into_iter().filter(|entry| !calc_vba::is_added(&entry.module, &entry.name)).collect()
    }

    /// Qualified names of public, parameterless Subs in the project's standard modules.
    pub fn public_macro_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.procedures().into_iter()
            .filter(|entry| {
                entry.public && entry.kind == ProcedureKind::Sub && entry.parameters.is_empty()
                    && self.module_kinds.get(&entry.module.to_ascii_lowercase())
                        == Some(&calc_vba::events::ModuleKind::Standard)
            })
            .map(|entry| format!("{}.{}", entry.module, entry.name))
            .collect();
        names.sort_by_cached_key(|name| name.to_ascii_lowercase());
        names
    }

    /// The files macro members wrote since the last call (Chart.Export), oldest first, as the
    /// path the macro named and the bytes. The shell stores them; this crate has no file system.
    pub fn take_output_files(&self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut *self.application.files.borrow_mut())
    }

    /// The invocation log of this project, oldest first.
    pub fn invocations(&self) -> Vec<InvocationRecord> {
        self.invocations.borrow().clone()
    }

    /// A qualified name can also name a public procedure on an attached document. A private Sub or Function of a module
    /// is found where no public one has the name: Excel runs it from Application.Run, OnTime and a button. One of a sheet
    /// needs the sheet's name before it (Excel 16.0.20729).
    fn resolve(&self, request: &str) -> Result<ProcedureEntry, String> {
        let (module, name) = request.split_once('.')
            .map_or((None, request), |(module, name)| (Some(module), name));
        let documents = module.into_iter().flat_map(|_| self.project.document_procedures());
        let named: Vec<_> = self.project.procedures().into_iter().chain(documents).filter(|procedure| {
            procedure.name.eq_ignore_ascii_case(name)
                && module.map_or_else(
                    // What the program itself adds to a project never stands in the way of a macro's bare name.
                    || !calc_vba::is_added(&procedure.module, &procedure.name),
                    |module| procedure.module.eq_ignore_ascii_case(module),
                )
        }).collect();
        let public = named.iter().any(|procedure| procedure.public);
        let mut matches = named.into_iter().filter(|procedure| {
            procedure.public == public
                && (public || module.is_some() || self.module_kinds.get(&procedure.module.to_ascii_lowercase()) == Some(&calc_vba::events::ModuleKind::Standard))
        });
        match (matches.next(), matches.next()) {
            (Some(one), None) => Ok(one),
            (None, _) => Err(format!("no Sub or Function {request:?} in the project")),
            _ => Err(format!("{request:?} names more than one procedure; qualify it with its module")),
        }
    }

    pub(crate) fn run_ribbon_callback(
        &self,
        session: &mut HostSession,
        callback: &str,
        model: &Rc<dyn calc_object_model::ObjectModel>,
        target: calc_object_model::ObjectRef,
        arguments: &[ProcedureArg],
        saved_toolbar: bool,
    ) -> Result<(), String> {
        let entry = self.resolve(callback)?;
        self.lend(session, || {
            // Excel can assign an ordinary workbook macro to a saved toolbar button.
            if saved_toolbar && entry.takes(0) {
                return self.project.run_procedure(&entry.module, &entry.name, &[], self.max_steps);
            }
            self.project.run_object_callback(
                &entry.module, &entry.name, model, target, arguments, self.max_steps,
            )
        }).map(|_| ()).map_err(|why| format!("{why:?}"))
    }

    pub(crate) fn run_ribbon_getter(
        &self,
        session: &mut HostSession,
        callback: &str,
        model: &Rc<dyn calc_object_model::ObjectModel>,
        target: calc_object_model::ObjectRef,
        arguments: &[ProcedureArg],
    ) -> Result<ProcedureResult, String> {
        let entry = self.resolve(callback)?;
        self.lend(session, || {
            self.project.run_object_getter(
                &entry.module, &entry.name, model, target, arguments, self.max_steps,
            )
        }).map_err(|why| format!("{why:?}"))
    }

    /// Run one procedure in a command context against `session`: its workbook is live, the
    /// project's policy applies and the outcome is recorded. Isolated per invocation: the audit
    /// log is drained before and after, so the record holds this call's requests only.
    pub fn run_procedure(
        self: &Rc<Self>,
        session: &mut HostSession,
        request: &str,
        arguments: &[ProcedureArg],
    ) -> InvocationRecord {
        self.run_procedure_inner(session, request, arguments, None, None)
    }

    /// Let an interactive carrier receive any presentation requests emitted by the procedure.
    pub fn run_procedure_with_views(
        self: &Rc<Self>,
        session: &mut HostSession,
        request: &str,
    ) -> (InvocationRecord, Vec<calc_skin::ViewRequest>) {
        self.application.view_requests.replace(Some(Vec::new()));
        let result = self.run_procedure(session, request, &[]);
        (result, self.application.view_requests.take().unwrap_or_default())
    }

    /// [`Self::run_procedure_with_views`] for a carrier that answers the procedure's prompts later.
    pub fn run_procedure_waiting(self: &Rc<Self>, session: &mut HostSession, request: &str) -> MacroProgress {
        let entry = match self.resolve(request) {
            Ok(entry) => entry,
            Err(_) => {
                let (record, views) = self.run_procedure_with_views(session, request);
                return MacroProgress::Finished(record, views);
            }
        };
        self.application.view_requests.replace(Some(Vec::new()));
        self.begin(session, entry, &[], None)
    }

    fn begin(
        self: &Rc<Self>, session: &mut HostSession, entry: ProcedureEntry, arguments: &[ProcedureArg], caller: Option<String>,
    ) -> MacroProgress {
        if let Some(audit) = &self.audit {
            let _ = audit.drain();
        }
        let _ = session.drain_formula_audit();
        self.application.alerts_were_on.set(self.automation.runtime().display_alerts());
        let progress = self.lend(session, || {
            called_by(caller.as_deref(), || self.project.run_procedure_waiting(&entry.module, &entry.name, arguments, self.max_steps))
        });
        self.macro_progress(session, entry, caller, progress)
    }

    fn macro_progress(
        self: &Rc<Self>,
        session: &mut HostSession,
        entry: ProcedureEntry,
        caller: Option<String>,
        progress: RunProgress,
    ) -> MacroProgress {
        match progress {
            RunProgress::Waiting(question, run) => {
                let paused = PausedMacro { events: self.clone(), entry, run, caller, within: None };
                if let DialogQuestion::Opening { workbook } = question {
                    let asked = start_opened(self, session, workbook);
                    return paused.after_opened(session, workbook, asked);
                }
                MacroProgress::Waiting(question, paused)
            }
            RunProgress::Finished(run) => {
                let kind = if caller.is_some() { InvocationKind::ShapeClick } else { InvocationKind::Command };
                let record = self.finish_invocation(session, &entry, kind, 0, false, run);
                self.invocations.borrow_mut().push(record.clone());
                MacroProgress::Finished(record, self.application.view_requests.take().unwrap_or_default())
            }
        }
    }

    /// Run a command with explicit answers, recording even unanswered dialogs caught in VBA.
    pub fn run_procedure_with_dialog_answers(
        self: &Rc<Self>,
        session: &mut HostSession,
        request: &str,
        arguments: &[ProcedureArg],
        answers: &DialogAnswers,
    ) -> InvocationRecord {
        self.run_procedure_inner(session, request, arguments, Some(answers), None)
    }

    /// Show the form `name` of the project, as a macro does, and take `steps` in it. Then it closes.
    pub fn show_form(
        self: &Rc<Self>, session: &mut HostSession, name: &str, steps: Vec<calc_vba::calcforms::FormStep>, answers: &DialogAnswers,
    ) -> InvocationRecord {
        use calc_vba::calcforms;
        let name = ProcedureArg::Text(name.to_owned());
        let ProcedureArg::Text(form) = &name else { unreachable!() };
        calcforms::play(form, steps, || {
            self.run_procedure_inner(session, calcforms::SHOW_FORM, std::slice::from_ref(&name), Some(answers), None)
        })
    }

    /// Deliver the drawing click from its saved assignment in a workbook with an enabled project.
    pub fn click_shape(
        self: &Rc<Self>,
        session: &mut HostSession,
        sheet: calc_value::SheetId,
        id: u32,
        answers: Option<&DialogAnswers>,
    ) -> Result<InvocationRecord, String> {
        let host = session.host();
        if let Some(control) = host.active_x_controls(sheet).into_iter().find(|control| control.id == id) {
            if let Some((_, module, _)) = self.sheet_controls.iter().find(|(own, ..)| *own == sheet) {
                return self.press_control(session, sheet, module, &control.name, answers);
            }
            // Without a running control its code in the sheet's module runs.
            let names = host.vba_document_names().map_err(|error| format!("{error:?}"))?;
            let module = names.into_iter().find(|(_, own)| *own == Some(sheet)).map(|(name, _)| name)
                .ok_or("The sheet has no module.")?;
            let request = format!("{module}.{}_Click", control.name);
            return Ok(self.run_procedure_inner(session, &request, &[], answers, None));
        }
        let control = host.model().definitions().controls(sheet).iter().find(|control| control.id == id && !control.hidden);
        let (caller, assignment) = match control {
            Some(control) => (control.name.clone(), control.macro_name.clone()),
            None => shown_shape(host.shapes(sheet), &|shape| shape.id == id)
                .map(|shape| (shape.name.clone(), shape.macro_name.clone()))
                .ok_or("The drawing is unavailable.")?,
        };
        let assignment = assignment.ok_or("The drawing has no assigned macro.")?;
        Ok(self.run_procedure_inner(session, &assignment, &[], answers, Some(&caller)))
    }

    /// Press the left button in the middle of a running control, and let go. Its events run as at a person's click.
    fn press_control(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        module: &str,
        name: &str,
        answers: Option<&DialogAnswers>,
    ) -> Result<InvocationRecord, String> {
        let (drawing, _) = self.draw_sheet_controls(session, sheet, None).ok_or("The controls of the sheet don't draw.")?;
        let [x, y, width, height] = drawing.controls.iter()
            .find(|own| own.visible && own.name.eq_ignore_ascii_case(name))
            .ok_or("The control is hidden.")?
            .place;
        let entry = ProcedureEntry {
            module: module.into(),
            name: format!("{name}_Click"),
            kind: ProcedureKind::Sub,
            public: false,
            parameters: Vec::new(),
        };
        if let Some(audit) = &self.audit {
            let _ = audit.drain();
        }
        let _ = session.drain_formula_audit();
        self.application.alerts_were_on.set(self.automation.runtime().display_alerts());
        let mut press = || {
            self.lend(session, || {
                let place = format!("{}\t{}\t1\t0", (x + width / 2.0).floor(), (y + height / 2.0).floor());
                let input = |action: &str| self.project.sheet_controls_input_recorded(module, &format!("mouse\t{action}\t{place}"), self.max_steps);
                let (down, mut denials) = input("mousedown");
                if down.is_err() {
                    return (down, denials);
                }
                let (up, more) = input("mouseup");
                denials.extend(more);
                (up.map(|_| ProcedureResult::Empty), denials)
            })
        };
        let ((result, denials), dialogs) = match answers {
            Some(answers) => answers.capture(press),
            None => (press(), vec![]),
        };
        let run = FinishedRun { result, denials, missing: calc_vba::events::take_missing(), dialogs };
        let interactive = answers.is_some_and(|answers| answers.msgbox_handler.is_some() || answers.inputbox_handler.is_some());
        let record = self.finish_invocation(session, &entry, InvocationKind::ShapeClick, 0, interactive, run);
        self.invocations.borrow_mut().push(record.clone());
        Ok(record)
    }

    /// The macro of a drawing's or control's assignment and the arguments written after its name.
    fn resolve_shape_action(&self, assignment: &str) -> Result<(ProcedureEntry, Vec<ProcedureArg>), Outcome> {
        let missing = || Outcome::RuntimeError {
            number: 1004,
            description: cannot_run(&self.automation.shown_assignment(assignment)).description(),
            source: "Microsoft Excel".into(),
        };
        let (assignment, written) = split_arguments(assignment);
        let request = match assignment.rsplit_once('!') {
            Some((book, request)) => {
                let book = unquote_book(book);
                if book != "[0]" && !self.automation.matches_workbook_name(&book).unwrap_or(false) {
                    let member = format!("Shape.OnAction in workbook {book}");
                    return Err(Outcome::Refused {
                        reason: format!("DNA Calc does not model {member} yet (dc-s5kcf)"),
                        member,
                        owner: "dc-s5kcf".into(),
                    });
                }
                request
            }
            None => &assignment,
        };
        // Excel saves a macro whose name it takes for a later function's, such as Zoom, with this prefix.
        let request = request.trim();
        let request = request.strip_prefix("_xludf.").unwrap_or(request);
        let entry = self.resolve(request).map_err(|_| missing())?;
        let arguments = match written {
            Some(written) => written_arguments(written).ok_or_else(|| {
                shape_refusal(format!("Shape.OnAction with the arguments {written}"), "dc-jiaqa")
            })?,
            None => Vec::new(),
        };
        if entry.kind != ProcedureKind::Sub || !entry.takes(arguments.len()) {
            return Err(missing());
        }
        Ok((entry, arguments))
    }

    /// Run the macro assigned to the Forms control or drawing `id`, if it has one, for a person's click on it. A run that
    /// waits for the page is kept for [`Self::take_prompt`]. The presentation the macro asked for, or why it failed.
    pub fn press_object(self: &Rc<Self>, session: &mut HostSession, sheet: SheetId, id: u32) -> Result<Vec<calc_skin::ViewRequest>, String> {
        if self.automation.is_lent() {
            return Ok(Vec::new());
        }
        let host = session.host();
        let control = host.model().definitions().controls(sheet).iter().find(|control| control.id == id && !control.hidden);
        let (caller, entry) = if let Some(control) = control {
            let Some(assignment) = &control.macro_name else { return Ok(Vec::new()) };
            (control.name.clone(), self.resolve_shape_action(assignment))
        } else {
            let shape = shown_shape(host.shapes(sheet), &|shape| shape.id == id);
            let Some((shape, assignment)) = shape.and_then(|shape| Some((shape, shape.macro_name.as_ref()?))) else {
                return Ok(Vec::new());
            };
            (shape.name.clone(), self.resolve_shape_action(assignment))
        };
        let (entry, arguments) = entry.map_err(|outcome| match outcome {
            Outcome::RuntimeError { description, .. } => description,
            Outcome::Refused { reason, .. } => reason,
            other => format!("{caller}: {other:?}"),
        })?;
        self.application.view_requests.replace(Some(Vec::new()));
        let progress = self.begin(session, entry, &arguments, Some(caller));
        let views = match &progress {
            MacroProgress::Finished(_, views) => views.clone(),
            MacroProgress::Waiting(..) => Vec::new(),
        };
        self.started(progress).map(|_| views).map_err(|error| error.description())
    }

    /// The record of a run that ended: what it made of the workbook, what the policy denied and how it ended.
    fn finish_invocation(
        &self,
        session: &mut HostSession,
        entry: &ProcedureEntry,
        kind: InvocationKind,
        arguments: usize,
        interactive: bool,
        run: FinishedRun,
    ) -> InvocationRecord {
        // "If you set this property to False, Excel sets this property to True when the code is finished"
        // (Application.DisplayAlerts). One that a program turned off before the macro stays off.
        if self.application.alerts_were_on.get() {
            let _ = self.automation.runtime()
                .execute_app(calc_host::automation::Actor::Macro, calc_host::automation::AppCommand::SetDisplayAlerts(true));
        }
        self.sync_current_directory(session);
        let formula_audit = session.drain_formula_audit();
        let audit = self.audit.as_ref().map(|a| a.drain()).unwrap_or_default();
        let mut denials: Vec<Denial> = audit
            .records
            .iter()
            .filter(|r| r.decision == calc_vba::policy::Decision::Denied)
            .map(|r| Denial {
                capability: r.capability.name().to_owned(),
                subject: r.detail.clone(),
                layer: "vba-host",
            })
            .collect();
        denials.extend(run.denials.into_iter().map(|(capability, subject)| Denial {
            capability,
            subject,
            layer: "object-model",
        }));
        let mut formula_allowed = 0u64;
        for record in formula_audit {
            if record.allowed {
                formula_allowed += 1;
            } else {
                denials.push(Denial {
                    capability: record.capability.to_owned(),
                    subject: record.subject,
                    layer: "formula",
                });
            }
        }
        let outcome = match run.result {
            Ok(value) => Outcome::Success(value),
            // `End` is an ordinary way to stop a macro.
            Err(ProcedureError::Ended) => Outcome::Success(ProcedureResult::Empty),
            Err(ProcedureError::Runtime { number, description, source }) => {
                Outcome::RuntimeError { number, description, source }
            }
            Err(ProcedureError::Unknown(name)) => Outcome::NotCallable(name),
            Err(ProcedureError::Arguments) => Outcome::NotCallable(format!(
                "{}.{} does not take {} argument(s)",
                entry.module,
                entry.name,
                arguments
            )),
            Err(ProcedureError::Refused(reason)) => {
                let (member, owner) = split_refusal(&reason);
                Outcome::Refused { member, owner, reason }
            }
            Err(ProcedureError::NotAvailableHere { facility, member }) => {
                Outcome::NotAvailableHere {
                    member,
                    capability: facility.capability,
                    route: facility.route,
                }
            }
            Err(ProcedureError::Waiting) => unreachable!("only a nested procedure waits for its caller"),
            Err(ProcedureError::Budget) => {
                Outcome::Failed("the macro ran too long and was stopped (its step budget was exhausted)".into())
            }
            Err(ProcedureError::Backend(why)) => Outcome::Failed(why),
        };
        let keep_refusal = interactive && matches!(outcome, Outcome::Refused { .. });
        let dialogs = run.dialogs;
        let outcome = match dialogs.iter().find(|dialog| dialog.answer.is_none()) {
            Some(dialog) if !keep_refusal => {
                let (capability, route) = match dialog.member {
                    "GetOpenFilename" | "GetSaveAsFilename" => {
                        (Need::FileDialog, Some("DNA Calc desktop"))
                    }
                    _ => (Need::Dialog, None),
                };
                Outcome::NotAvailableHere {
                    member: dialog.member.to_owned(),
                    capability,
                    route,
                }
            }
            _ => outcome,
        };
        InvocationRecord {
            entry: format!("{}.{}", entry.module, entry.name),
            kind,
            outcome,
            allowed: audit.total.saturating_sub(audit.denied) + formula_allowed,
            denials,
            missing: run.missing.iter().map(|reason| split_refusal(reason).0).collect(),
            dialogs,
            // The pinned CalcVBA also keeps the errors of DNA Calc's own objects there; those
            // are not outside objects (OBJECT_MODEL.md 8a) and say themselves what is wrong.
            outside_failure: audit.last_failure
                .filter(|call| call.decided_by != calc_vba::policy::Decider::Host)
                .map(|mut call| {
                    if let Some(at) = &mut call.location {
                        at.line = self.project.editor_line(&at.module, at.line);
                    }
                    Box::new(call)
                }),
            own_failure: calc_vba::events::take_last_failure(),
        }
    }

    fn run_procedure_inner(
        self: &Rc<Self>,
        session: &mut HostSession,
        request: &str,
        arguments: &[ProcedureArg],
        answers: Option<&DialogAnswers>,
        clicked: Option<&str>,
    ) -> InvocationRecord {
        let (kind, entry) = match clicked {
            Some(_) => (InvocationKind::ShapeClick, self.resolve_shape_action(request)),
            None => (
                InvocationKind::Command,
                self.resolve(request).map(|entry| (entry, arguments.to_vec())).map_err(Outcome::NotCallable),
            ),
        };
        let record = match entry {
            Err(outcome) => InvocationRecord {
                entry: request.to_owned(),
                kind,
                outcome,
                denials: vec![],
                missing: vec![],
                allowed: 0,
                dialogs: vec![],
                outside_failure: None,
                own_failure: None,
            },
            Ok((entry, arguments)) => {
                if let Some(audit) = &self.audit {
                    let _ = audit.drain();
                }
                let _ = session.drain_formula_audit();
                self.application.alerts_were_on.set(self.automation.runtime().display_alerts());
                let mut execute = || {
                    self.lend(session, || {
                        let call = || self.project.run_procedure_recorded(
                            &entry.module, &entry.name, &arguments, self.max_steps,
                        );
                        called_by(clicked, call)
                    })
                };
                let ((result, object_denials), dialogs) = match answers {
                    Some(answers) => answers.capture(execute),
                    None => (execute(), vec![]),
                };
                let interactive = answers.is_some_and(|answers| {
                    answers.msgbox_handler.is_some() || answers.inputbox_handler.is_some()
                });
                self.finish_invocation(session, &entry, kind, arguments.len(), interactive, FinishedRun {
                    result, denials: object_denials, missing: calc_vba::events::take_missing(), dialogs,
                })
            }
        };
        self.invocations.borrow_mut().push(record.clone());
        record
    }
}

fn interned(text: String) -> &'static str {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    thread_local! {
        static OWNERS: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
    }
    OWNERS.with(|owners| {
        let mut owners = owners.borrow_mut();
        if let Some(found) = owners.get(text.as_str()) {
            return *found;
        }
        // They are the names of our own open work, so there are few.
        if owners.len() >= 1024 {
            return "another part of DNA Calc";
        }
        let leaked: &'static str = Box::leak(text.into_boxed_str());
        owners.insert(leaked);
        leaked
    })
}

/// How deep `Application.Run` and events that macros raise may nest before VBA's "Out of stack space" (error 28).
/// Excel's own limit is not measured here (dc-oxh8w.34, RUN-ON-WINDOWS); this keeps the native stack safe.
const RUN_NESTING_LIMIT: usize = 48;

thread_local! {
    static RUN_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) struct RunDepth;
impl RunDepth {
    pub(crate) fn enter() -> Option<Self> {
        RUN_DEPTH.with(|depth| {
            if depth.get() >= RUN_NESTING_LIMIT {
                None
            } else {
                depth.set(depth.get() + 1);
                Some(RunDepth)
            }
        })
    }
}
impl Drop for RunDepth {
    fn drop(&mut self) {
        RUN_DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}

fn cannot_run(name: &str) -> calc_object_model::AutoError {
    calc_object_model::AutoError::excel(
        1004,
        format!(
            "Cannot run the macro '{name}'. The macro may not be available in this workbook or all macros may be disabled."
        ),
    )
}

/// The shape on show that `wanted` names, also one inside a group.
pub fn shown_shape<'a>(
    shapes: &'a [calc_host::Shape],
    wanted: &dyn Fn(&calc_host::Shape) -> bool,
) -> Option<&'a calc_host::Shape> {
    shapes.iter().filter(|shape| !shape.hidden).find_map(|shape| {
        if wanted(shape) { Some(shape) } else { shown_shape(&shape.children, wanted) }
    })
}

/// `Book!'Macro 1, "two"'` as `Book!Macro` and its arguments: a macro's name holds no space.
fn split_arguments(assignment: &str) -> (std::borrow::Cow<'_, str>, Option<&str>) {
    let assignment = assignment.trim();
    let whole = || (assignment.into(), None);
    let Some(inner) = assignment.strip_suffix('\'') else { return whole() };
    let (book, called) = if let Some(called) = inner.strip_prefix('\'').filter(|called| !called.contains("'!")) {
        ("", called)
    } else if let Some(at) = inner.find("!'") {
        inner.split_at(at + 2)
    } else {
        return whole();
    };
    let book = book.strip_suffix('\'').unwrap_or(book);
    match called.trim().split_once(' ') {
        Some((name, written)) if !name.contains(['"', '!']) => (format!("{book}{name}").into(), Some(written.trim())),
        None if !called.contains('!') => (format!("{book}{called}").into(), None),
        _ => whole(),
    }
}

/// The numbers, texts and logical values after a macro's name; `None` for anything that would have to be calculated.
fn written_arguments(written: &str) -> Option<Vec<ProcedureArg>> {
    let mut arguments = Vec::new();
    let mut rest = written.trim();
    loop {
        if let Some(text) = rest.strip_prefix('"') {
            let mut value = String::new();
            let mut left = text;
            loop {
                let (part, after) = left.split_once('"')?;
                value.push_str(part);
                match after.strip_prefix('"') {
                    Some(more) => {
                        value.push('"');
                        left = more;
                    }
                    None => {
                        left = after;
                        break;
                    }
                }
            }
            arguments.push(ProcedureArg::Text(value));
            rest = left.trim_start();
        } else {
            let end = rest.find(',').unwrap_or(rest.len());
            let word = rest[..end].trim();
            arguments.push(if word.eq_ignore_ascii_case("true") {
                ProcedureArg::Bool(true)
            } else if word.eq_ignore_ascii_case("false") {
                ProcedureArg::Bool(false)
            } else if word.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.')) {
                // Excel hands `1` on as an Integer (ExcelQuestions4).
                match word.parse::<i16>() {
                    Ok(whole) => ProcedureArg::Integer(whole),
                    Err(_) => ProcedureArg::Number(word.parse().ok()?),
                }
            } else {
                return None;
            });
            rest = &rest[end..];
        }
        if rest.is_empty() {
            return Some(arguments);
        }
        rest = rest.strip_prefix(',')?.trim_start();
    }
}

#[cfg(test)]
mod assignment_tests {
    use super::{ProcedureArg, split_arguments, written_arguments};

    #[test]
    fn a_macro_name_and_its_arguments_are_read_apart() {
        for (assignment, name, written) in [
            ("[0]!'Del_Form 1'", "[0]!Del_Form", Some("1")),
            ("'Show \"a, b\", 2'", "Show", Some("\"a, b\", 2")),
            ("'My Book.xlsm'!'Module1.Go TRUE'", "'My Book.xlsm'!Module1.Go", Some("TRUE")),
            ("'My Book.xlsm'!Go", "'My Book.xlsm'!Go", None),
            ("[0]!Go", "[0]!Go", None),
            ("'Go'", "Go", None),
        ] {
            assert_eq!(split_arguments(assignment), (name.into(), written), "{assignment}");
        }
        assert_eq!(written_arguments("-1.5, \"a \"\"b\"\", c\" , true"), Some(vec![
            ProcedureArg::Number(-1.5), ProcedureArg::Text("a \"b\", c".into()), ProcedureArg::Bool(true),
        ]));
        for calculated in ["A1", "1+1", "", "1,", "\"open", "nan"] {
            assert_eq!(written_arguments(calculated), None, "{calculated}");
        }
    }
}

fn unquote_book(book: &str) -> String {
    let book = book.trim();
    book.strip_prefix('\'')
        .and_then(|quoted| quoted.strip_suffix('\''))
        .unwrap_or(book)
        .replace("''", "'")
}

impl WorkbookEvents {
    /// Run the macro an application command registered, to its end. It runs without the code that registered it, so
    /// that code's level has to hold here: Guarded macros start none of a workbook with more rights by this way.
    pub(crate) fn run_registered(&self, name: &str) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        if self.application.guarded
            && let Some(book) = macro_and_book(name).0
            && let BookTarget::Other(Some(runner)) = self.automation.locate_book(&unquote_book(book))?
            && !runner.runs_guarded()
        {
            return Err(calc_object_model::AutoError::excel(1004, format!("A Guarded macro cannot start '{name}' later, because that macro is not Guarded.")));
        }
        self.application_run(name, &[])
    }

    /// `Application.Run "Name", args...` from a running procedure: the same invocation, nested.
    /// Excel's own errors: an unknown macro raises 1004 with its message; the macro's run-time
    /// error reaches the caller as that error.
    pub(crate) fn application_run(
        &self,
        name: &str,
        arguments: &[calc_object_model::AutoValue],
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        use calc_skin::{ViewId, ViewRequest};
        use calc_object_model::{AutoError, AutoValue};

        // The procedure this call started waited for the page. The names below may mean something else by now.
        let resume = |_depth| Handover::resume(|| self.project.resume_procedure(self.max_steps));
        if let Some(result) = RunDepth::enter().and_then(resume) {
            return run_result(name, result);
        }
        let verb = name.trim();
        if verb.eq_ignore_ascii_case("DnaCalc.View.Select") || verb.eq_ignore_ascii_case("DnaCalc.Select") {
            let [address] = arguments else {
                return Err(AutoError::excel(450, "Wrong number of arguments"));
            };
            let address = address.as_text().ok_or_else(|| AutoError::excel(13, "Type mismatch"))?;
            return self.automation.select_view_range(&address);
        }
        let view = verb.eq_ignore_ascii_case("DnaCalc.View.Switch") || verb.eq_ignore_ascii_case("DnaCalc.View");
        let panel = verb.eq_ignore_ascii_case("DnaCalc.View.ShowPanel") || verb.eq_ignore_ascii_case("DnaCalc.Panel");
        if view || panel {
            let mut requests = self.application.view_requests.borrow_mut();
            let requests = requests.as_mut().ok_or_else(|| cannot_run(name))?;
            let text = |value: &AutoValue| value.as_text().ok_or_else(|| AutoError::excel(13, "Type mismatch"));
            let request = if view {
                let (view, sheet) = match arguments {
                    [view] => (text(view)?, None),
                    [view, sheet] => (text(view)?, Some(text(sheet)?)),
                    _ => return Err(AutoError::excel(450, "Wrong number of arguments")),
                };
                ViewRequest::Switch { view: ViewId(view.trim().to_ascii_lowercase()), sheet }
            } else {
                let [panel, shown] = arguments else {
                    return Err(AutoError::excel(450, "Wrong number of arguments"));
                };
                let AutoValue::Bool(shown) = shown else {
                    return Err(AutoError::excel(13, "Type mismatch"));
                };
                ViewRequest::ShowPanel { panel: text(panel)?.trim().to_ascii_lowercase(), shown: *shown }
            };
            requests.push(request);
            return Ok(AutoValue::Bool(true));
        }
        if let Some((owner, request)) = calc_vba::stand_in::called_project(name) {
            return self.run_in(owner, name, request, arguments);
        }
        let bare = macro_and_book(name).0.is_none();
        let request = match macro_and_book(name) {
            (Some(book), request) => {
                let book = unquote_book(book);
                match self.automation.locate_book(&book)? {
                    BookTarget::This => request,
                    BookTarget::Other(Some(runner)) => return runner.run(name, request, arguments),
                    BookTarget::Other(None) => return Err(calc_host::automation::busy()),
                    BookTarget::Closed => return Err(cannot_run(name)),
                }
            }
            (None, name) => {
                // ww21 Application.Run.bare.*: a bare procedure name from VBA resolves only in this
                // workbook's project regardless of which workbook is active; otherwise Excel raises 1004.
                name
            }
        };
        // A module that a macro has changed since this project began runs as it is now.
        let module = self.resolve(&split_arguments(request).0).ok().map(|entry| entry.module);
        let workbook = self.automation.workbook_identity()?;
        let renewed = self.automation.runtime().renewed_code(workbook, module.as_deref())
            .map_err(|why| AutoError::excel(1004, format!("Cannot run the macro '{name}'. {why}")))?;
        let renewed = renewed.and_then(|project| project.downcast::<Self>().ok()).filter(|project| !std::ptr::eq(&**project, self));
        // What the project itself does not have may be an add-in's (Excel 16.0.20729: the workbook's own comes first).
        if bare
            && !renewed.as_deref().unwrap_or(self).has_procedure(request)
            && let Some(answer) = Handover::outside_vba(|| self.automation.run_registered_by_addin(name, arguments))?
        {
            return Ok(answer);
        }
        if let Some(renewed) = renewed {
            return self.run_beside(&renewed, name, request, arguments);
        }
        self.run_here(name, request, arguments)
    }

    /// Run `request` in `other`, another project of this workbook.
    fn run_beside(
        &self,
        other: &Self,
        name: &str,
        request: &str,
        arguments: &[calc_object_model::AutoValue],
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        self.automation
            .with_lent_session(|session| other.automation.with_event_session(session, other.file_project, || other.run_here(name, request, arguments)))
            .unwrap_or_else(|| Err(calc_host::automation::busy()))
    }

    /// Run `request` in the project that made the object of a call, `owner` ([`calc_vba::stand_in`]).
    fn run_in(
        &self,
        owner: u64,
        name: &str,
        request: &str,
        arguments: &[calc_object_model::AutoValue],
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        let made = PROJECTS.with_borrow(|projects| {
            projects.iter().filter_map(std::rc::Weak::upgrade).find(|project| project.project.object_owner() == owner)
        });
        // Its workbook is closed, or `End` cleared its variables.
        let Some(made) = made else { return Err(calc_object_model::AutoError::Disconnected) };
        if std::ptr::eq(&*made, self) {
            return self.run_here(name, request, arguments);
        }
        for runner in self.automation.other_runners()? {
            let project = runner.project().or_else(|| runner.running_project()).and_then(|project| project.downcast::<Self>().ok());
            if project.is_some_and(|project| Rc::ptr_eq(&project, &made)) {
                return runner.run(name, request, arguments);
            }
        }
        self.run_beside(&made, name, request, arguments)
    }

    /// Whether this project holds a procedure `request` resolves to.
    pub(crate) fn has_procedure(&self, request: &str) -> bool {
        self.resolve(&split_arguments(request).0).is_ok()
    }

    pub(crate) fn set_vba_argument_help(
        &self,
        request: &str,
        arguments: Vec<calc_value::ExcelText>,
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        use calc_object_model::AutoError;
        let refusal = || AutoError::not_modelled("Application.MacroOptions ArgumentDescriptions", "dc-oxh8w.41");
        let procedure = self.resolve(request).map_err(|_| refusal())?;
        if procedure.kind != ProcedureKind::Function
            || !procedure.public
            || procedure.parameters.len() != arguments.len()
            || procedure.parameters.iter().any(|parameter| parameter.param_array)
            || self.resolve(&procedure.name).as_ref() != Ok(&procedure)
        {
            return Err(refusal());
        }
        self.automation.set_vba_argument_help(procedure.name, arguments)
    }

    /// Run `request` (no workbook qualifier) in this project; `name` is the caller's text for messages.
    pub(crate) fn run_here(
        &self,
        name: &str,
        request: &str,
        arguments: &[calc_object_model::AutoValue],
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        use calc_object_model::{AutoError, AutoValue, ObjectKey};
        // `'Takes 1, 2'`: the arguments may stand in the name.
        let (request, written) = split_arguments(request);
        let entry = self.resolve(&request).map_err(|_| cannot_run(name))?;
        // An add-in hands the control of its ribbon callback on to a macro.
        let (control, arguments) = match arguments.split_first() {
            Some((AutoValue::Object(object), rest)) if matches!(object.key, ObjectKey::RibbonControl { .. }) => (Some(object), rest),
            _ => (None, arguments),
        };
        let model: Rc<dyn calc_object_model::ObjectModel> = self.automation.clone();
        let (handover, mut args) = Handover::take(arguments, &model)?;
        if let Some(written) = written {
            if !arguments.is_empty() {
                return Err(cannot_run(name));
            }
            args = written_arguments(written).ok_or_else(|| {
                AutoError::not_modelled(format!("_Application.Run with the arguments {written}"), "dc-jiaqa")
            })?;
        }
        let Some(_depth) = RunDepth::enter() else {
            return Err(AutoError::excel(28, "Out of stack space"));
        };
        let result = handover.run(|| match control {
            Some(control) => {
                self.project.run_object_callback(&entry.module, &entry.name, &model, control.clone(), &args, self.max_steps)
            }
            None => self.project.run_procedure_recorded(&entry.module, &entry.name, &args, self.max_steps).0,
        });
        run_result(name, result)
    }
}

/// The first line of what the compiler says, with the module and line it says it of.
fn compile_error(why: &str) -> String {
    let mut lines = why.lines();
    let first = lines.next().unwrap_or_default();
    let what = first.split_once("]: ").map_or(first, |(_, what)| what);
    match lines.next().and_then(|line| line.trim().strip_prefix("--> ")) {
        Some(place) => format!("Compile error: {what} ({place})"),
        None => format!("Compile error: {what}"),
    }
}

/// What `Application.Run` of `name` returns.
fn run_result(
    name: &str,
    result: Result<Result<calc_object_model::AutoValue, calc_object_model::AutoError>, ProcedureError>,
) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
    use calc_object_model::AutoError;
    match result {
        Ok(returned) => returned,
        Err(ProcedureError::Runtime { number, description, .. }) => {
            Err(AutoError::excel(number, description))
        }
        Err(ProcedureError::Refused(reason)) => {
            let (member, owner) = split_refusal(&reason);
            Err(AutoError::not_modelled(member, interned(owner)))
        }
        Err(ProcedureError::NotAvailableHere { facility, member }) => {
            Err(AutoError::NotAvailableHere {
                subject: member,
                capability: facility.capability,
                route: facility.route,
            })
        }
        // No VBA code sees this one: the calling procedure waits at the call.
        Err(ProcedureError::Waiting) => Err(AutoError::excel(5, "The macro waits for an answer")),
        Err(ProcedureError::Arguments) => Err(AutoError::excel(
            1004,
            format!("Cannot run the macro '{name}' with these arguments."),
        )),
        // Excel's own number for it (CalcVBA's `Error::Ended`).
        // VBA code that asked for the macro ends with it, as after `End` in a procedure it called itself.
        Err(ProcedureError::Ended) => {
            calc_vba::events::end_running_code();
            Err(AutoError::excel(calc_vba::events::RUN_ENDED, "Application-defined or object-defined error"))
        }
        Err(ProcedureError::Backend(why)) if why.contains("reentry") => {
            // CalcVBA's dynamic call is not reentrant (dc-80m0f).
            Err(AutoError::not_modelled(
                "_Application.Run of a project procedure from a running procedure",
                "dc-oxh8w",
            ))
        }
        Err(ProcedureError::Backend(why)) if why.starts_with("compile:") => Err(AutoError::excel(1004, format!("Cannot run the macro '{name}'. {}", compile_error(&why)))),
        Err(other) => Err(AutoError::excel(1004, format!("Application.Run: {other:?}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_host::{HostOptions, MemorySource, OpenPolicy};
    use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel};
    use std::sync::Arc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn application_run_keeps_the_workbook_qualifier() {
        let (mut session, owner) = project();
        let other = run(&mut session, &owner, &[AutoValue::text("'other.xlsm'!Module1.Answer")]);
        assert!(matches!(other, Err(AutoError::Excel { number: 1004, .. })), "{other:?}");
        let same = run(&mut session, &owner, &[AutoValue::text("'TEST BOOK.xlsm'!Module1.Answer")]);
        assert!(matches!(same, Ok(AutoValue::R8(42.0))), "{same:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_s5kcf_application_run_requires_a_worksheet_module_qualifier() {
        let host = HostOptions::default();
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_doc::blank_package()).named("Click.xlsm")),
            &OpenPolicy::default(),
            host,
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let owner = crate::prepare(
            &crate::Placement::thread_default(),
            session.host(),
            "Click.xlsm",
            &[
                crate::ModuleSource {
                    name: "Sheet1".into(),
                    target: crate::ModuleTarget::Worksheet(sheet),
                    source: "Public Function SheetAction() As Long\n SheetAction = 1\nEnd Function".into(),
                },
                crate::ModuleSource {
                    name: "Module1".into(),
                    target: crate::ModuleTarget::Standard,
                    source: "Public Function StandardAction() As Long\n StandardAction = 2\nEnd Function".into(),
                },
                crate::ModuleSource {
                    name: "ThisWorkbook".into(),
                    target: crate::ModuleTarget::Workbook,
                    source: "Public Function BookAction() As Long\n BookAction = 3\nEnd Function".into(),
                },
            ],
            100_000,
            None,
        )
        .unwrap();
        owner.clone().install(&mut session);
        for name in ["SheetAction", "'Click.xlsm'!SheetAction"] {
            let result = run(&mut session, &owner, &[AutoValue::text(name)]);
            assert!(matches!(result, Err(AutoError::Excel { number: 1004, .. })), "{name}: {result:?}");
        }
        let standard = run(&mut session, &owner, &[AutoValue::text("StandardAction")]);
        assert!(matches!(standard, Ok(AutoValue::I4(2))), "{standard:?}");
        for (name, value) in [
            ("Sheet1.SheetAction", 1),
            ("ThisWorkbook.BookAction", 3),
            ("'Click.xlsm'!ThisWorkbook.BookAction", 3),
        ] {
            let qualified = run(&mut session, &owner, &[AutoValue::text(name)]);
            assert!(matches!(qualified, Ok(AutoValue::I4(actual)) if actual == value), "{name}: {qualified:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn macro_options_resolves_the_target_workbook_and_reports_excel_errors() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        let model = &owner.automation;
        model.with_event_session(&mut session, false, || {
            let app = model.application();
            let descriptor = Descriptor::get();
            let invoke = |target: &calc_object_model::ObjectRef, name, kind, args| {
                let member = descriptor.member(target.interface, name, kind).unwrap();
                model.invoke(target, &Call { interface: target.interface, member, args, lcid: 0 })
            };
            let Ok(AutoValue::Object(books)) = invoke(&app, "Workbooks", InvokeKind::Get, vec![]) else {
                panic!("Expected Workbooks");
            };
            let Ok(AutoValue::Object(other)) = invoke(&books, "Item", InvokeKind::Get, vec![AutoValue::I4(2)]) else {
                panic!("Expected second workbook");
            };
            invoke(&other, "Activate", InvokeKind::Method, vec![]).unwrap();

            for args in [
                vec![AutoValue::text("Answer"), AutoValue::text("bare uses the active book")],
                vec![AutoValue::text("'Closed.xlsm'!Answer"), AutoValue::text("missing book")],
                vec![AutoValue::text("'Test Book.xlsm'!Missing"), AutoValue::text("missing macro")],
                vec![AutoValue::text("'Test Book.xlsm'!Answer"), AutoValue::text(&"x".repeat(256))],
                vec![AutoValue::text("WhoAmI"), AutoValue::Missing, AutoValue::Missing,
                    AutoValue::Missing, AutoValue::Missing, AutoValue::Missing, AutoValue::I4(99)],
            ] {
                let result = invoke(&app, "MacroOptions", InvokeKind::Method, args);
                assert!(matches!(result, Err(AutoError::Excel { number: 1004, ref description })
                    if description == "Unable to get the MacroOptions property of the Application class"), "{result:?}");
            }
            for name in ["WhoAmI", "'Test Book.xlsm'!Module1.Answer"] {
                let result = invoke(&app, "MacroOptions", InvokeKind::Method,
                    vec![AutoValue::text(name), AutoValue::text("help")]);
                assert!(matches!(result, Err(AutoError::NotModelled { owner: "dc-oxh8w.41", .. })), "{result:?}");
            }
        });
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn macro_options_saves_argument_help_without_rewriting_the_project() {
        let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
            name: "Module1",
            kind: calc_doc::SourceModuleKind::Standard,
            source: r#"
Public Function SampleFn(ByVal inputValue As Double) As Double
    SampleFn = inputValue
End Function
Public Sub AddHelp()
    Application.MacroOptions Macro:="SampleFn", ArgumentDescriptions:=Array("old help")
    Application.MacroOptions Macro:="'Help Book.xlsm'!Module1.SampleFn", ArgumentDescriptions:=Array("input & units")
End Sub
"#,
        }]).unwrap();
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(bytes.clone()).named("Help Book.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        ).unwrap();
        let grant = crate::ProjectGrant::person_enabled(crate::FileOrigin::Local).unwrap();
        let owner = crate::prepare_file_project_with_events(
            &crate::Placement::thread_default(),
            &grant,
            session.host(),
            "Help Book.xlsm",
            100_000,
            Some(calc_vba::Backend::Interpreter),
            true,
        ).unwrap().unwrap();
        owner.clone().install(&mut session);
        let update = owner.run_procedure(&mut session, "AddHelp", &[]);
        assert_eq!(update.outcome, Outcome::Success(ProcedureResult::Empty));
        assert_eq!(
            session.host().model().definitions().vba_argument_help_edits()["SampleFn"][0].to_string_lossy(),
            "input & units",
        );

        let open = |bytes| {
            calc_doc::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default()).unwrap()
        };
        let original = open(bytes);
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        let saved = open(saved);
        assert_eq!(
            saved.package().read_part("xl/vbaProject.bin").unwrap(),
            original.package().read_part("xl/vbaProject.bin").unwrap(),
        );
        let workbook = String::from_utf8(saved.package().read_part("xl/workbook.xml").unwrap()).unwrap();
        assert!(workbook.contains("{8193D73E-4604-4355-AFF4-8A2333D13BE4}"));
        assert_eq!(workbook.matches("name=\"SampleFn\"").count(), 1, "{workbook}");
        assert!(workbook.contains("index=\"0\">input &amp; units</x14:argumentDescription>"), "{workbook}");
        assert!(!workbook.contains("old help"));
        let reopened = calc_doc::load(&saved, &mut Default::default()).unwrap();
        assert!(!reopened.model().definitions().names().iter().any(|name| name.name == "SampleFn"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn application_run_maps_arguments_defaults_and_procedure_results() {
        let (mut session, owner) = project();
        let args = [AutoValue::text("Answer"), AutoValue::Missing, AutoValue::I4(8)];
        let defaulted = run(&mut session, &owner, &args);
        assert!(matches!(defaulted, Ok(AutoValue::R8(45.0))), "{defaulted:?}");
        let missing_required = [AutoValue::text("EchoText"), AutoValue::Missing];
        assert!(matches!(
            run(&mut session, &owner, &missing_required),
            Err(AutoError::Excel { number: 1004, .. })
        ));
        let text = [AutoValue::text("EchoText"), AutoValue::text("hello")];
        let echoed = run(&mut session, &owner, &text).unwrap();
        assert_eq!(echoed.as_text().as_deref(), Some("hello"));
        let result = run(&mut session, &owner, &[AutoValue::text("PropertyAnswer")]);
        assert!(matches!(result, Err(AutoError::Excel { number: 1004, .. })), "{result:?}");
        // Excel's answers in ExcelQuestions4: a private one runs, and so do arguments within quotes.
        let private = run(&mut session, &owner, &[AutoValue::text("PrivateAnswer")]);
        assert!(matches!(private, Ok(AutoValue::R8(1.0))), "{private:?}");
        for name in ["'EchoText \"a!b\"'", "'TEST BOOK.xlsm'!'EchoText \"a!b\"'"] {
            let echoed = run(&mut session, &owner, &[AutoValue::text(name)]).unwrap();
            assert_eq!(echoed.as_text().as_deref(), Some("a!b"), "{name}");
        }
        let unquoted = run(&mut session, &owner, &[AutoValue::text("EchoText \"a\"")]);
        assert!(matches!(unquoted, Err(AutoError::Excel { number: 1004, .. })), "{unquoted:?}");
        let boom = run(&mut session, &owner, &[AutoValue::text("Boom")]);
        assert!(matches!(boom, Err(AutoError::Excel { number: 11, .. })), "{boom:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn application_run_reaches_what_an_add_in_registered() {
        use calc_value::CalcValue;
        let (mut session, owner) = project();
        let model = Rc::downgrade(&owner.automation);
        owner.automation.runtime().set_addin_calls(Rc::new(move |name: &str, arguments: &[CalcValue]| match name {
            "AddIn.Count" | "Answer" => Some(Ok(CalcValue::number(arguments.len() as f64))),
            "AddIn.Nothing" => Some(Ok(CalcValue::missing())),
            // It runs another macro of the workbook, with an argument of its own.
            "AddIn.Twice" => {
                let inner = model.upgrade().unwrap().run_workbook_macro("Inner", &[AutoValue::R8(5.0)]);
                assert!(matches!(inner, Ok(Some(AutoValue::R8(10.0)))), "{inner:?}");
                Some(Ok(CalcValue::text(calc_value::ExcelText::from_utf16_code_units("42.0".encode_utf16().collect::<Vec<u16>>()))))
            }
            _ => None,
        }));
        owner.automation.runtime().activate_workbook(owner.automation.workbook_identity().unwrap());
        let outer = run(&mut session, &owner, &[AutoValue::text("Outer")]).unwrap();
        assert_eq!(outer.as_text().as_deref(), Some("42.0"), "the add-in's answer, not the inner macro's");
        let counted = run(&mut session, &owner, &[AutoValue::text("AddIn.Count"), AutoValue::I4(1), AutoValue::text("b"), AutoValue::Missing]);
        assert!(matches!(counted, Ok(AutoValue::R8(2.0))), "{counted:?}");
        let nothing = run(&mut session, &owner, &[AutoValue::text("AddIn.Nothing")]);
        assert!(matches!(nothing, Ok(AutoValue::Null)), "{nothing:?}");
        // The workbook's own procedure comes first, and a name with a workbook is no add-in's.
        let own = run(&mut session, &owner, &[AutoValue::text("Answer"), AutoValue::Missing, AutoValue::I4(8)]);
        assert!(matches!(own, Ok(AutoValue::R8(45.0))), "{own:?}");
        for name in ["AddIn.Other", "'TEST BOOK.xlsm'!AddIn.Count"] {
            let missing = run(&mut session, &owner, &[AutoValue::text(name)]);
            assert!(matches!(missing, Err(AutoError::Excel { number: 1004, .. })), "{name}: {missing:?}");
        }
    }

    /// A second workbook the application owns: its own session, project and automation.
    fn second_book(name: &str, source: &str) {
        second_book_from(name, source, include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm"));
    }

    fn second_book_from(name: &str, source: &str, bytes: &[u8]) {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec()).named(name)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let book = crate::prepare(
            &crate::Placement::thread_default(),
            session.host(),
            name,
            &[crate::ModuleSource { name: "Module1".into(), target: crate::ModuleTarget::Standard, source: source.into() }],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        book.clone().install(&mut session);
        book.adopt(session, false);
    }

    const OTHER: &str = r#"
Public Function WhoAmI() As String
 WhoAmI = ThisWorkbook.Name
End Function
Public Function ActiveName() As String
 ActiveName = ActiveWorkbook.Name
End Function
Public Function BookCount() As Double
 BookCount = Workbooks.Count
End Function
Public Function SecondName() As String
 SecondName = Workbooks(2).Name
End Function
Public Function WriteMain(ByVal v As Double) As Double
 Workbooks(1).Worksheets(1).Range("B7").Value = v
 WriteMain = Workbooks(1).Worksheets(1).Range("B7").Value
End Function
Public Function ReadMine(ByVal address As String) As Double
 ReadMine = ThisWorkbook.Worksheets(1).Range(address).Value
End Function
Public Function SheetName() As String
 SheetName = Workbooks(1).Worksheets(1).Name & "|" & ThisWorkbook.Worksheets(1).Name
End Function
Public Function CallBack() As Double
 Dim n As String
 n = "Test Book.xlsm!Module1.Answer"
 CallBack = Application.Run(n, 40, 2)
End Function
Public Function OpenIt(ByVal path As String) As String
 Dim book As Workbook
 Set book = Workbooks.Open(path)
 OpenIt = book.Name & "/" & ActiveWorkbook.Name & "/" & Workbooks.Count
End Function
Public Function OpenWith(ByVal path As String) As String
 Dim book As Workbook
 Set book = Workbooks.Open(path, 0, False, , , , True, , , , False, , False)
 OpenWith = book.Name & "/" & Workbooks.Count
End Function
Public Function OpenReadOnly(ByVal path As String) As String
 Dim book As Workbook
 Set book = Workbooks.Open(path, 0, True)
 OpenReadOnly = book.Name & "/" & book.ReadOnly & "/" & Workbooks(1).ReadOnly
End Function
Public Function OpenBadType(ByVal path As String) As String
 OpenBadType = Workbooks.Open(path, "often").Name
End Function
Public Function OpenPassword(ByVal path As String) As String
 OpenPassword = Workbooks.Open(path, , , , "secret").Name
End Function
Public Function AddFrom(ByVal path As String) As String
 AddFrom = Workbooks.Add(path).Name & "/" & Workbooks.Count
End Function
Public Function AddChart() As String
 AddChart = Workbooks.Add(-4109).Name
End Function
Public Function CopyToNew() As String
 Dim here As String
 here = ThisWorkbook.Worksheets(1).Name
 ThisWorkbook.Worksheets(1).Range("A1").Value = 7
 ThisWorkbook.Worksheets(1).Copy
 CopyToNew = ActiveWorkbook.Name & "/" & Workbooks.Count & "/" & ActiveWorkbook.Worksheets.Count & "/" & (ActiveSheet.Name = here) & "/" & ActiveSheet.Range("A1").Value & "/" & ThisWorkbook.Worksheets(1).Range("A1").Value
End Function
Public Function CopyAllToNew() As String
 Dim n As Long
 n = ThisWorkbook.Worksheets.Count
 ThisWorkbook.Worksheets.Add
 ThisWorkbook.Worksheets.Copy
 CopyAllToNew = ActiveWorkbook.Name & "/" & ActiveWorkbook.Worksheets.Count & "/" & ThisWorkbook.Worksheets.Count & "/" & n
End Function
Public Function CopyOneOfTwo() As String
 ThisWorkbook.Worksheets.Add
 ThisWorkbook.Worksheets(1).Copy
 CopyOneOfTwo = ActiveWorkbook.Worksheets.Count & "/" & ThisWorkbook.Worksheets.Count & "/" & Workbooks.Count
End Function
Public Function CopyBeforeForeign() As String
 Dim other As Workbook
 Set other = Workbooks.Add
 ThisWorkbook.Worksheets(1).Copy Before:=other.Worksheets(1)
 CopyBeforeForeign = other.Worksheets.Count & "/" & (other.Worksheets(1).Name = ThisWorkbook.Worksheets(1).Name)
End Function
Public Function SheetsAddBeforeForeign() As String
 Dim other As Workbook
 Set other = Workbooks.Add
 ThisWorkbook.Sheets.Add Before:=other.Worksheets(1)
End Function
Public Function UnionThisThenForeign() As String
 Dim other As Workbook
 Set other = Workbooks.Add
 Dim r As Range
 Set r = Union(ThisWorkbook.Worksheets(1).Range("A1"), other.Worksheets(1).Range("A1"))
End Function
Public Function UnionForeignThenThis() As String
 Dim other As Workbook
 Set other = Workbooks.Add
 Dim r As Range
 Set r = Union(other.Worksheets(1).Range("A1"), ThisWorkbook.Worksheets(1).Range("A1"))
End Function
Public Function RangeForeignThenThis() As String
 Dim other As Workbook
 Set other = Workbooks.Add
 Dim r As Range
 Set r = Range(other.Worksheets(1).Range("A1"), ThisWorkbook.Worksheets(1).Range("B2"))
End Function
Public Function MoveBeforeInGroup() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Worksheets.Add
 src.Worksheets(Array(2, 3)).Move Before:=src.Worksheets(2)
End Function
Public Function MoveReadByTable() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Worksheets(1).Range("A1").Value = "Qty"
 src.Worksheets(1).Range("A2").Value = 5
 src.Worksheets(1).ListObjects.Add(1, src.Worksheets(1).Range("A1:A2"), , 1).Name = "Stock"
 src.Worksheets(2).Range("A1").Formula = "=SUM(Stock[Qty])"
 On Error Resume Next
 src.Worksheets(1).Move
 MoveReadByTable = Err.Number & "/" & Workbooks.Count & "/" & (ActiveWorkbook.Name = src.Name) & "/" & src.Worksheets.Count & "/" & src.Worksheets(1).Range("A1").Value
End Function
Public Function MoveReadByCell() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Worksheets(1).Range("A1").Value = 5
 src.Worksheets(2).Range("A1").Formula = "=" & src.Worksheets(1).Name & "!A1"
 On Error Resume Next
 src.Worksheets(1).Move
 MoveReadByCell = Err.Number & "/" & src.Worksheets.Count & "/" & src.Worksheets(1).Range("A1").Value
 src.Close False
End Function
Public Function MoveUnreadTable() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Worksheets(1).Range("A1:B2").Value = 1
 src.Worksheets(1).ListObjects.Add(1, src.Worksheets(1).Range("A1:B2"), , 1).Name = "Stock"
 src.Worksheets(1).Move
 MoveUnreadTable = src.Worksheets.Count & "/" & ActiveWorkbook.Worksheets.Count & "/" & ActiveWorkbook.Worksheets(1).ListObjects(1).Name
 ActiveWorkbook.Close False
 src.Close False
End Function
Public Function MoveFromProtected() As String
 Dim src As Workbook, books As Long
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Protect Structure:=True
 books = Workbooks.Count
 On Error Resume Next
 src.Worksheets(1).Move
 MoveFromProtected = Err.Number & "/" & (Workbooks.Count - books) & "/" & (ActiveWorkbook.Name = src.Name) & "/" & src.Worksheets.Count
 src.Close False
End Function
Public Function CountBooks() As String
 CountBooks = Workbooks.Count & "/" & ActiveWorkbook.Name & "/" & ThisWorkbook.Name
End Function
Public Function CopyHiddenToNew() As String
 ThisWorkbook.Worksheets(1).Visible = False
 ThisWorkbook.Worksheets(Array(1, 2)).Copy
 CopyHiddenToNew = ActiveWorkbook.Worksheets.Count & "/" & ActiveWorkbook.Worksheets(1).Visible & "/" & (ActiveSheet.Name = ActiveWorkbook.Worksheets(2).Name)
 ActiveWorkbook.Close False
 ThisWorkbook.Worksheets(1).Visible = True
End Function
Public Function CopyArrayToNew() As String
 ThisWorkbook.Worksheets(Array(1, 2)).Copy
 CopyArrayToNew = ActiveWorkbook.Name & "/" & ActiveWorkbook.Worksheets.Count & "/" & (ActiveWorkbook.Worksheets(1).Name = ThisWorkbook.Worksheets(1).Name) & "/" & ThisWorkbook.Worksheets.Count
End Function
Public Function MoveToNew() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Worksheets(2).Range("A1").Value = 9
 src.Worksheets(2).Move
 MoveToNew = ActiveWorkbook.Name & "/" & ActiveWorkbook.Worksheets.Count & "/" & ActiveWorkbook.Worksheets(1).Range("A1").Value & "/" & src.Worksheets.Count & "/" & src.Name
End Function
Public Function MoveGroup() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Add
 src.Worksheets.Add
 src.Worksheets(1).Range("A1").Value = 1
 src.Worksheets(2).Range("A1").Value = 2
 src.Worksheets(3).Range("A1").Value = 3
 src.Worksheets(Array(1, 2)).Move After:=src.Worksheets(3)
 MoveGroup = src.Worksheets.Count & "/" & src.Worksheets(1).Range("A1").Value & src.Worksheets(2).Range("A1").Value & src.Worksheets(3).Range("A1").Value
End Function
Public Function MoveFromMacroBook() As String
 ThisWorkbook.Worksheets.Add
 ThisWorkbook.Worksheets(2).Move
End Function
Public Function MoveAllToNew() As String
 Dim src As Workbook
 Set src = Workbooks.Add
 src.Worksheets.Move
End Function
Public Function GroupCount() As String
 GroupCount = ThisWorkbook.Worksheets(Array(2, 1)).Count & "/" & ThisWorkbook.Worksheets(Array(2, 1))(1).Name = ThisWorkbook.Worksheets(1).Name
End Function
Public Function AddOne() As String
 Workbooks.Add
 AddOne = ActiveWorkbook.Name & "/" & Workbooks.Count
End Function
Public Function AddFromWithPath(ByVal path As String) As String
 Dim wb As Workbook
 Set wb = Workbooks.Add(path)
 AddFromWithPath = wb.Name & "|" & wb.Path
End Function
Public Function OpenBadUpdateLinks(ByVal path As String) As String
 OpenBadUpdateLinks = Workbooks.Open(path, 99).Name
End Function
Public Function AfterCloseName() As String
 Dim wb As Workbook
 Set wb = Workbooks.Add
 wb.Close False
 AfterCloseName = wb.Name
End Function
Public Function CloseReadOnlySave(ByVal path As String) As String
 Dim wb As Workbook
 Set wb = Workbooks.Open(path, 0, True)
 wb.Worksheets(1).Range("A1").Value = 8
 wb.Close True
 CloseReadOnlySave = "closed"
End Function
Public Function CloseCleanSave(ByVal path As String, ByVal useReadOnly As Boolean) As String
 Dim oldCount As Long
 oldCount = Workbooks.Count
 Dim wb As Workbook
 Set wb = Workbooks.Open(path, 0, useReadOnly)
 wb.Close True
 CloseCleanSave = CStr(Workbooks.Count = oldCount)
End Function
Public Function CloseWritableSave(ByVal path As String) As String
 Dim wb As Workbook
 Set wb = Workbooks.Open(path)
 wb.Worksheets(1).Range("A1").Value = 123
 wb.Close True
 CloseWritableSave = "closed"
End Function
"#;

    fn text(result: Result<AutoValue, AutoError>) -> String {
        result.unwrap().as_text().unwrap().to_string()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn application_run_reaches_another_open_workbook() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        let who = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!Module1.WhoAmI")]);
        assert_eq!(text(who), "Other.xlsm", "ThisWorkbook is the workbook whose macro runs");
        let quoted = run(&mut session, &owner, &[AutoValue::text("'other.xlsm'!WhoAmI")]);
        assert_eq!(text(quoted), "Other.xlsm");
        // Running a workbook leaves the active workbook alone.
        let active = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!ActiveName")]);
        assert_eq!(text(active), "Test Book.xlsm");
        let count = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!BookCount")]);
        assert!(matches!(count, Ok(AutoValue::R8(2.0))), "{count:?}");
        let second = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!SecondName")]);
        assert_eq!(text(second), "Other.xlsm");
        let missing = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!Nope")]);
        assert!(matches!(missing, Err(AutoError::Excel { number: 1004, .. })), "{missing:?}");
        // Running back into the workbook whose macro is running runs it, nested.
        let q = run(&mut session, &owner, &[AutoValue::text("QualifiedSelf")]);
        assert!(matches!(q, Ok(AutoValue::R8(2.0))), "{q:?}");
        let back = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CallBack")]);
        assert!(matches!(back, Ok(AutoValue::R8(42.0))), "{back:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn workbooks_collection_lists_the_open_workbooks() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        let model = &owner.automation;
        let app = model.application();
        let get = |object: &calc_object_model::ObjectRef, interface_name: &str, member: &str, args: Vec<AutoValue>| {
            let descriptor = Descriptor::get();
            let interface = object.interface;
            let _ = interface_name;
            let member = descriptor.member(interface, member, InvokeKind::Get).unwrap_or_else(|| panic!("{member}"));
            model.invoke(object, &Call { interface, member, args, lcid: 0 })
        };
        model.with_event_session(&mut session, false, || {
            let books = match get(&app, "Application", "Workbooks", vec![]).unwrap() {
                AutoValue::Object(o) => o,
                other => panic!("{other:?}"),
            };
            assert!(matches!(get(&books, "Workbooks", "Count", vec![]), Ok(AutoValue::I4(2))));
            let by_name = match get(&books, "Workbooks", "Item", vec![AutoValue::text("other.XLSM")]).unwrap() {
                AutoValue::Object(o) => o,
                other => panic!("{other:?}"),
            };
            let by_index = match get(&books, "Workbooks", "Item", vec![AutoValue::I4(2)]).unwrap() {
                AutoValue::Object(o) => o,
                other => panic!("{other:?}"),
            };
            assert_eq!(by_name.key, by_index.key);
            assert_eq!(text(get(&by_name, "Workbook", "Name", vec![])), "Other.xlsm");
            assert_eq!(text(get(&by_name, "Workbook", "FullName", vec![])), "Other.xlsm");
            let first = match get(&books, "Workbooks", "Item", vec![AutoValue::I4(1)]).unwrap() {
                AutoValue::Object(o) => o,
                other => panic!("{other:?}"),
            };
            assert_eq!(text(get(&first, "Workbook", "Name", vec![])), "Test Book.xlsm");
            for bad in [AutoValue::I4(0), AutoValue::I4(3), AutoValue::text("none.xlsx")] {
                assert!(get(&books, "Workbooks", "Item", vec![bad]).is_err());
            }
            // Another workbook's sheets answer from that workbook.
            let sheets = get(&by_name, "Workbook", "Worksheets", vec![]).unwrap();
            let AutoValue::Object(sheets) = sheets else { panic!() };
            assert!(matches!(get(&sheets, "Sheets", "Count", vec![]), Ok(AutoValue::I4(n)) if n >= 1));
            let activate = Descriptor::get().member(by_name.interface, "Activate", InvokeKind::Method).unwrap();
            model.invoke(&by_name, &Call { interface: by_name.interface, member: activate, args: vec![], lcid: 0 }).unwrap();
            let active = get(&app, "Application", "ActiveWorkbook", vec![]).unwrap();
            assert!(matches!(active, AutoValue::Object(o) if o.key == by_name.key));
        });
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn macros_reach_the_ranges_and_sheets_of_other_open_workbooks() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        // Other's macro writes and reads a cell of the first workbook, whose session is lent out.
        let wrote = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!WriteMain"), AutoValue::R8(7.5)]);
        assert!(matches!(wrote, Ok(AutoValue::R8(7.5))), "{wrote:?}");
        let mine = run(&mut session, &owner, &[AutoValue::text("ReadMine"), AutoValue::text("B7")]);
        assert!(matches!(mine, Ok(AutoValue::R8(7.5))), "the write landed in the first workbook: {mine:?}");
        let theirs = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!ReadMine"), AutoValue::text("B7")]);
        assert!(matches!(theirs, Ok(AutoValue::R8(0.0)) | Err(_)), "the other workbook's own B7 is untouched: {theirs:?}");
        let names = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!SheetName")]);
        assert_eq!(text(names), "Cases|Cases");
        // The first workbook's macro writes and reads a cell of the other workbook: its own session answers.
        let seen = run(&mut session, &owner, &[AutoValue::text("SeeOther")]);
        assert!(matches!(seen, Ok(AutoValue::R8(42.0))), "{seen:?}");
        let there = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!ReadMine"), AutoValue::text("C3")]);
        assert!(matches!(there, Ok(AutoValue::R8(41.0))), "{there:?}");
        let here = run(&mut session, &owner, &[AutoValue::text("ReadMine"), AutoValue::text("C3")]);
        assert!(matches!(here, Ok(AutoValue::R8(0.0)) | Err(_)), "the first workbook's C3 is untouched: {here:?}");
        let count = run(&mut session, &owner, &[AutoValue::text("OtherSheets")]);
        assert!(matches!(count, Ok(AutoValue::R8(n)) if n >= 1.0), "{count:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn workbook_close_removes_an_owned_workbook() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        let closed = run(&mut session, &owner, &[AutoValue::text("CloseOther")]);
        assert!(matches!(closed, Ok(AutoValue::R8(n)) if n == 12.0), "one workbook left, then 1+1: {closed:?}");
        let gone = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!WhoAmI")]);
        assert!(matches!(gone, Err(AutoError::Excel { number: 1004, .. })), "{gone:?}");
        // Excel makes the previously active workbook active again.
        second_book("Third.xlsm", OTHER);
        let active = run(&mut session, &owner, &[AutoValue::text("ActiveAfterClose")]);
        assert_eq!(text(active), "Test Book.xlsm");
        // The workbook whose macro runs stays open: a refusal naming its owner.
        for name in ["CloseSelf", "CloseAll"] {
            let refused = run(&mut session, &owner, &[AutoValue::text(name)]);
            assert!(matches!(&refused, Err(AutoError::NotModelled { owner, .. }) if *owner == "dc-oxh8w.75"), "{name}: {refused:?}");
        }
        // Closing with SaveChanges True needs the save writer.
        second_book("Fourth.xlsm", OTHER);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn workbooks_add_and_open_make_open_workbooks() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        let without = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!AddOne")]);
        assert!(matches!(&without, Err(AutoError::NotModelled { owner, .. }) if *owner == "dc-oxh8w.75"), "{without:?}");
        crate::install_application(crate::ApplicationOptions {
            context: Default::default(),
            max_steps: 1_000_000,
            backend: Some(calc_vba::Backend::Interpreter),
            loader: Some(Rc::new(|path: &str| {
                if path == "fixture.xlsm" {
                    Ok(include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm").to_vec())
                } else {
                    Err("missing".into())
                }
            })),
            saver: None,
            grant: None,
        });
        let added = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!AddOne")]);
        assert_eq!(text(added), "Book1/3", "Add activates the new blank workbook");
        let count = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!BookCount")]);
        assert!(matches!(count, Ok(AutoValue::R8(3.0))), "{count:?}");
        let opened = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenIt"), AutoValue::text("fixture.xlsm")]);
        assert_eq!(text(opened), "fixture.xlsm/fixture.xlsm/4");
        let with = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenWith"), AutoValue::text("fixture.xlsm")]);
        assert_eq!(text(with), "fixture.xlsm/5", "options after FileName that change nothing here are accepted");
        for (name, wanted) in [("AddChart", Some("dc-oxh8w.75")), ("OpenBadType", None)] {
            let mut arguments = vec![AutoValue::text(&format!("Other.xlsm!{name}"))];
            if name != "AddChart" {
                arguments.push(AutoValue::text("fixture.xlsm"));
            }
            let result = run(&mut session, &owner, &arguments);
            match (wanted, &result) {
                (Some(bead), Err(AutoError::NotModelled { owner, .. })) => assert_eq!(*owner, bead, "{name}"),
                (None, Err(AutoError::Excel { number: 1004, .. })) => {}
                _ => panic!("{name}: {result:?}"),
            }
        }
        let copied = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyToNew")]);
        assert_eq!(text(copied), "Book2/6/1/True/7/7", "dc-oxh8w.43: Worksheet.Copy with no anchor makes a new active workbook holding the sheet");
        let copied = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyAllToNew")]);
        assert_eq!(text(copied), "Book3/2/2/1", "Worksheets.Copy with no anchor copies every sheet into a new workbook");
        let copied = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyArrayToNew")]);
        assert_eq!(text(copied), "Book4/2/True/2", "an Array of sheets copies just those sheets into a new workbook");
        // Move to a new workbook leaves the sheet there only; the last sheet cannot leave; a group moves in order.
        let moved = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!MoveToNew")]);
        assert_eq!(text(moved), "Book6/1/9/1/Book5", "Worksheet.Move with no anchor moves the sheet into a new active workbook");
        let group = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!MoveGroup")]);
        assert_eq!(text(group), "3/312", "a group moves after the anchor, keeping its order");
        let macro_book = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!MoveFromMacroBook")]);
        assert!(matches!(&macro_book, Err(AutoError::NotModelled { owner, .. }) if *owner == "dc-2g5fn"), "{macro_book:?}");
        let all = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!MoveAllToNew")]);
        assert!(matches!(all, Err(AutoError::Excel { number: 1004, .. })), "every sheet cannot leave: {all:?}");
        let copied = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyHiddenToNew")]);
        assert_eq!(text(copied), "2/0/True", "dc-99tlz: a hidden sheet beside a visible one is copied and stays hidden, and the visible one is active");
        let template = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!AddFrom"), AutoValue::text("fixture.xlsm")]);
        assert_eq!(text(template), "fixture1/13", "ww21: a workbook made from a template file is named <stem>N");
        let missing = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenIt"), AutoValue::text("gone.xlsm")]);
        assert!(matches!(&missing, Err(AutoError::Excel { number: 1004, description }) if description.contains("Sorry, we couldn't find")), "{missing:?}");
        let read_only = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenReadOnly"), AutoValue::text("fixture.xlsm")]);
        assert_eq!(text(read_only), "fixture.xlsm/True/False", "ReadOnly:=True opens a read-only workbook; the others stay writable");
        let plain = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenIt"), AutoValue::text("fixture.xlsm")]);
        assert!(plain.is_ok(), "{plain:?}");
        // ww21 Application.Run.bare.*: an unqualified name not in the running workbook raises 1004.
        let not_here = run(&mut session, &owner, &[AutoValue::text("RunBare"), AutoValue::text("WhoAmI")]);
        assert!(matches!(&not_here, Err(AutoError::Excel { number: 1004, description }) if description.contains("Cannot run the macro")), "{not_here:?}");
        let nowhere = run(&mut session, &owner, &[AutoValue::text("RunBare"), AutoValue::text("NoSuchProcedure")]);
        assert!(matches!(&nowhere, Err(AutoError::Excel { number: 1004, description }) if description.contains("Cannot run the macro")), "{nowhere:?}");
        // A copy that fails leaves no orphan workbook behind and the active workbook as it was.
        // A Move whose source keeps a formula that reads the sheet's table goes through: the formula reads the other workbook
        // from then on (Excel 16.0.20729, tests/fixtures/sheets-between-books, "move Other B3"). Only the source and the
        // new workbook are added, and the new one is active.
        let count = |s: String| s.split('/').next().unwrap().parse::<u32>().unwrap();
        let base = count(text(run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CountBooks")])));
        let moved = text(run(&mut session, &owner, &[AutoValue::text("Other.xlsm!MoveReadByTable")]));
        let parts: Vec<&str> = moved.split('/').collect();
        assert_eq!(parts[0], "0", "{moved}");
        assert_eq!(parts[1].parse::<u32>().unwrap(), base + 2, "one new workbook: {moved}");
        assert_eq!(&parts[2..], ["False", "1", "5"], "{moved}");
        // The same for a formula that reads a cell; a table that nothing else reads goes along.
        // A protected workbook refuses after the new workbook is made, and that one is gone again.
        for (name, wanted) in [("MoveReadByCell", "0/1/5"), ("MoveUnreadTable", "1/1/Stock"), ("MoveFromProtected", "1004/0/True/2")] {
            assert_eq!(text(run(&mut session, &owner, &[AutoValue::text(&format!("Other.xlsm!{name}"))])), wanted, "{name}");
        }
        let before = text(run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CountBooks")]));
        // local.xlsm holds defined names; a sheet rename or removal rewrites them with the cells' formulas (dc-wvm8d),
        // so copying one of its two sheets to a new workbook succeeds as it does in Excel: one more open workbook.
        let copied = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyOneOfTwo")]);
        assert!(copied.is_ok(), "{copied:?}");
        let after = text(run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CountBooks")]));
        let books = |s: &str| s.split('/').next().unwrap().parse::<u32>().unwrap();
        assert_eq!(books(&after), books(&before) + 1, "the copy is one new workbook: {before} -> {after}");
        // A sheet is copied to a place in another workbook, as in Excel.
        let r = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyBeforeForeign")]);
        assert_eq!(text(r), "2/True");
        // ww22 (Excel): a group moved Before one of its own sheets is accepted and changes nothing.
        let r = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!MoveBeforeInGroup")]);
        assert!(r.is_ok(), "MoveBeforeInGroup: {r:?}");
        // dc-mkdhw: a Sheets.Add anchored on another workbook's sheet is refused likewise, not aliased to a local SheetId.
        let r = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!SheetsAddBeforeForeign")]);
        assert!(matches!(&r, Err(AutoError::NotModelled { owner, .. }) if *owner == "dc-fa8cx"), "Sheets.Add: {r:?}");
        // dc-mkdhw: ranges of two workbooks never make one range, whichever comes first (Application.Range and Union).
        for name in ["UnionThisThenForeign", "UnionForeignThenThis", "RangeForeignThenThis"] {
            let r = run(&mut session, &owner, &[AutoValue::text(&format!("Other.xlsm!{name}"))]);
            assert!(matches!(&r, Err(AutoError::Excel { number: 1004, .. })), "{name}: {r:?}");
        }
        // The added workbook is open by name and can be run (it has no procedures).
        let none = run(&mut session, &owner, &[AutoValue::text("Book1!Anything")]);
        assert!(matches!(none, Err(AutoError::Excel { number: 1004, .. })), "{none:?}");
    }

    /// dc-9spk9 (rw13 finding 10): `Application.Goto` goes to the active workbook; `Application.Calculate*` with
    /// another workbook open is a typed refusal (Excel calculates every open workbook; its answer is unrecorded).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_9spk9_goto_and_calculate_follow_the_active_workbook() {
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec()).named("MainBook.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let owner = crate::prepare(
            &crate::Placement::thread_default(),
            session.host(),
            "MainBook.xlsm",
            &[crate::ModuleSource {
                name: "Module1".into(),
                target: crate::ModuleTarget::Standard,
                source: r#"
Public Function GotoActive() As String
 ThisWorkbook.Worksheets(1).Range("B2").Select
 Dim other As Workbook
 Set other = Workbooks("ActiveBook.xlsx")
 other.Activate
 Application.Goto "D6"
 GotoActive = ActiveWorkbook.Name & "|" & ActiveCell.Address & "|" & ThisWorkbook.Windows(1).ActiveCell.Address
End Function
Public Sub CalcActive()
 Workbooks("ActiveBook.xlsx").Activate
 Application.Calculate
End Sub
Public Sub CalcFullActive()
 Workbooks("ActiveBook.xlsx").Activate
 Application.CalculateFull
End Sub
Public Function CalcStale(kind As Long) As String
 Dim o As Workbook
 Set o = Workbooks("ActiveBook.xlsx")
 o.Worksheets(1).Range("A1").Value = 10 * kind + 2
 o.Worksheets(1).Range("B1").Formula = "=A1*2"
 o.Worksheets(1).Range("A1").Value = 10 * kind + 3
 CalcStale = o.Worksheets(1).Range("B1").Value
 If kind = 0 Then
  Application.Calculate
 ElseIf kind = 1 Then
  Application.CalculateFull
 Else
  Application.CalculateFullRebuild
 End If
 CalcStale = CalcStale & "|" & o.Worksheets(1).Range("B1").Value
End Function
"#.into(),
            }],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        let mut other_session = HostSession::open(
            Arc::new(MemorySource::new(calc_doc::blank_package()).named("ActiveBook.xlsx")),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(calc_host::CalcMode::Manual), ..Default::default() },
        )
        .unwrap();
        let other_book = crate::prepare(
            &crate::Placement::thread_default(),
            other_session.host(),
            "ActiveBook.xlsx",
            &[crate::ModuleSource { name: "Module1".into(), target: crate::ModuleTarget::Standard, source: "Option Explicit\n".into() }],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        other_book.clone().install(&mut other_session);
        other_book.adopt(other_session, false);
        let got = run(&mut session, &owner, &[AutoValue::text("GotoActive")]);
        assert_eq!(text(got), "ActiveBook.xlsx|$D$6|$B$2", "Goto selects in the active workbook, not the caller's");
        // dc-gw1be (ww22 Excel): the Calculate family reaches the other open workbook, whose stale cell is refreshed.
        for kind in ["0", "1", "2"] {
            let got = run(&mut session, &owner, &[AutoValue::text("CalcStale"), AutoValue::I4(kind.parse().unwrap())]);
            let got = text(got);
            // Manual mode: the dirty cell is not yet calculated before the call, and is after it.
            let (before, after) = got.split_once('|').unwrap();
            let want = (2 * (10 * kind.parse::<i32>().unwrap() + 3)).to_string();
            assert_ne!(before, want, "kind {kind}: {got}");
            assert_eq!(after, want, "kind {kind}: {got}");
        }
        for name in ["CalcActive", "CalcFullActive"] {
            let calc = run(&mut session, &owner, &[AutoValue::text(name)]);
            assert!(calc.is_ok(), "{name}: {calc:?}");
        }
    }

    /// dc-gw1be (ww24, Excel 16.0.20625): Application.Calculate, CalculateFull and CalculateFullRebuild recalculate every
    /// open workbook (a volatile RAND cell changes in the non-active one) and each workbook raises Worksheet_Calculate
    /// then Workbook_SheetCalculate once per call. Asserted here for the non-caller workbook.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_gw1be_calculate_raises_the_calculate_events_once_in_every_open_workbook() {
        const STATE: &str = "Public Log As String\nPublic Function GetLog() As String\n GetLog = Log\n Log = \"\"\nEnd Function\n";
        let handlers = |tag: &str| -> (String, String) {
            (
                format!("Private Sub Worksheet_Calculate()\n Module1.Log = Module1.Log & \"{tag}.WS;\"\nEnd Sub\n"),
                format!(
                    "Private Sub Workbook_SheetCalculate(ByVal Sh As Object)\n Module1.Log = Module1.Log & \"{tag}.WB;\"\nEnd Sub\n"
                ),
            )
        };
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let mut session =
            HostSession::open(Arc::new(MemorySource::new(bytes.to_vec()).named("MainBook.xlsm")), &OpenPolicy::default(), HostOptions::default())
                .unwrap();
        let sheet = session.host().sheets()[0].id();
        let (ws, wb) = handlers("M");
        let main_source = format!(
            "{STATE}Public Function Setup() As String\n With ThisWorkbook.Worksheets(1)\n .Range(\"H1\").Value = 1\n .Range(\"H2\").Formula = \"=RAND()\"\n End With\n \
             With Workbooks(\"ActiveBook.xlsx\").Worksheets(1)\n .Range(\"H1\").Value = 1\n .Range(\"H2\").Formula = \"=RAND()\"\n End With\n Setup = \"\"\nEnd Function\n\
             Public Function Go(kind As Long) As String\n Dim a As Variant, b As Variant\n a = Workbooks(\"ActiveBook.xlsx\").Worksheets(1).Range(\"H2\").Value\n \
             Application.Run \"ActiveBook.xlsx!GetLog\"\n GetLog\n \
             If kind = 0 Then\n Application.Calculate\n ElseIf kind = 1 Then\n Application.CalculateFull\n Else\n Application.CalculateFullRebuild\n End If\n \
             b = Workbooks(\"ActiveBook.xlsx\").Worksheets(1).Range(\"H2\").Value\n \
             Go = GetLog & \"|\" & Application.Run(\"ActiveBook.xlsx!GetLog\") & \"|\" & (a <> b)\nEnd Function\n"
        );
        let owner = crate::prepare(
            &crate::Placement::thread_default(),
            session.host(),
            "MainBook.xlsm",
            &[
                crate::ModuleSource { name: "Module1".into(), target: crate::ModuleTarget::Standard, source: main_source },
                crate::ModuleSource { name: "Sheet1".into(), target: crate::ModuleTarget::Worksheet(sheet), source: ws },
                crate::ModuleSource { name: "ThisWorkbook".into(), target: crate::ModuleTarget::Workbook, source: wb },
            ],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        owner.clone().install(&mut session);
        let mut other_session = HostSession::open(
            Arc::new(MemorySource::new(calc_doc::blank_package()).named("ActiveBook.xlsx")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let other_sheet = other_session.host().sheets()[0].id();
        let (ws, wb) = handlers("O");
        let other_book = crate::prepare(
            &crate::Placement::thread_default(),
            other_session.host(),
            "ActiveBook.xlsx",
            &[
                crate::ModuleSource { name: "Module1".into(), target: crate::ModuleTarget::Standard, source: STATE.into() },
                crate::ModuleSource { name: "Sheet1".into(), target: crate::ModuleTarget::Worksheet(other_sheet), source: ws },
                crate::ModuleSource { name: "ThisWorkbook".into(), target: crate::ModuleTarget::Workbook, source: wb },
            ],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        other_book.clone().install(&mut other_session);
        other_book.adopt(other_session, false);
        run(&mut session, &owner, &[AutoValue::text("Setup")]).unwrap();
        for kind in 0..3 {
            let got = text(run(&mut session, &owner, &[AutoValue::text("Go"), AutoValue::I4(kind)]));
            // The caller's own handlers fail while its macro runs (VBA error 5, dc-hsa5.12 re-entry): dc-5fkqv owns that half.
            let (_, rest) = got.split_once('|').unwrap();
            assert_eq!(rest, "O.WS;O.WB;|True", "kind {kind}: the other book raises Worksheet_Calculate then Workbook_SheetCalculate once; its RAND changed");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zd4cx_unqualified_application_members_target_active_workbook() {
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec()).named("MainBook.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let owner = crate::prepare(
            &crate::Placement::thread_default(),
            session.host(),
            "MainBook.xlsm",
            &[crate::ModuleSource {
                name: "Module1".into(),
                target: crate::ModuleTarget::Standard,
                source: r#"
Public Function ProbeActive() As String
 ThisWorkbook.Worksheets(1).Range("A1").Value = 10
 ThisWorkbook.Worksheets(1).Range("B2").Select
 ThisWorkbook.Names.Add Name:="MainOnly", RefersTo:="=Cases!$A$1"
 Dim other As Workbook
 Set other = Workbooks("ActiveBook.xlsx")
 other.Activate
 other.Worksheets(1).Range("A1").Value = 99
 other.Worksheets(1).Range("C4").Select
 other.Names.Add Name:="OtherOnly", RefersTo:="=Sheet1!$A$1"
 Range("D5").Value = 77
 Dim s As String
 s = ActiveWorkbook.Name
 s = s & "|" & ActiveSheet.Name
 s = s & "|" & ThisWorkbook.ActiveSheet.Name
 s = s & "|" & Sheets(1).Name
 s = s & "|" & Worksheets(1).Name
 s = s & "|" & Names("OtherOnly").Name
 s = s & "|" & Cells(1, 1).Value
 s = s & "|" & Range("A1").Value
 s = s & "|" & ActiveCell.Address & ":" & ActiveCell.Worksheet.Parent.Name
 s = s & "|" & Selection.Address & ":" & Selection.Worksheet.Parent.Name
 s = s & "|" & Rows(1).Worksheet.Parent.Name
 s = s & "|" & Columns(1).Worksheet.Parent.Name
 s = s & "|" & ActiveWindow.Caption & ":" & ActiveWindow.ActiveSheet.Name & ":" & ActiveWindow.ActiveCell.Address
 s = s & "|" & ThisWorkbook.Windows(1).ActiveSheet.Name & ":" & ThisWorkbook.Windows(1).ActiveCell.Address
 s = s & "|" & Range(ThisWorkbook.Worksheets(1).Range("A1"), ThisWorkbook.Worksheets(1).Range("A1")).Value
 s = s & "|" & other.Worksheets(1).Range("D5").Value & ":" & ThisWorkbook.Worksheets(1).Range("D5").Value
 other.Close False
 ProbeActive = s
End Function
"#.into(),
            }],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        let mut other_session = HostSession::open(
            Arc::new(MemorySource::new(calc_doc::blank_package()).named("ActiveBook.xlsx")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let other_book = crate::prepare(
            &crate::Placement::thread_default(),
            other_session.host(),
            "ActiveBook.xlsx",
            &[crate::ModuleSource { name: "Module1".into(), target: crate::ModuleTarget::Standard, source: "Option Explicit\n".into() }],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        other_book.clone().install(&mut other_session);
        other_book.adopt(other_session, false);
        let got = run(&mut session, &owner, &[AutoValue::text("ProbeActive")]);
        assert_eq!(
            text(got),
            "ActiveBook.xlsx|Sheet1|Cases|Sheet1|Sheet1|OtherOnly|99|99|$C$4:ActiveBook.xlsx|$C$4:ActiveBook.xlsx|ActiveBook.xlsx|ActiveBook.xlsx|ActiveBook.xlsx:Sheet1:$C$4|Cases:$B$2|10|77:"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_oxh8w_75__ww21_multi_workbook_rules() {
        let (mut session, owner) = project();
        second_book("Other.xlsm", OTHER);
        let saved: Rc<std::cell::RefCell<Vec<(String, Vec<u8>)>>> = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = saved.clone();
        crate::install_application(crate::ApplicationOptions {
            context: Default::default(),
            max_steps: 1_000_000,
            backend: Some(calc_vba::Backend::Interpreter),
            loader: Some(Rc::new(|path: &str| {
                if path == "fixture.xlsm" || path == "dir/Data.xlsm" {
                    Ok(include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm").to_vec())
                } else if path == "clean.xlsx" {
                    Ok(calc_doc::blank_package())
                } else if path == "encrypted.xlsx" {
                    let mut ole = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
                    ole.extend_from_slice(&[0u8; 64]);
                    Ok(ole)
                } else {
                    Err("missing".into())
                }
            })),
            saver: Some(Rc::new(move |path: &str, bytes: &[u8]| {
                sink.borrow_mut().push((path.to_owned(), bytes.to_vec()));
                Ok(())
            })),
            grant: None,
        });
        // ww21 Application.Run.bare.*: bare name never searches other open workbooks regardless of active book.
        let bare = run(&mut session, &owner, &[AutoValue::text("RunBare"), AutoValue::text("WhoAmI")]);
        assert!(
            matches!(&bare, Err(AutoError::Excel { number: 1004, description }) if description.contains("Cannot run the macro")),
            "bare Run must return 1004: {bare:?}"
        );
        // ww21 Workbooks.Add.Template: Data.xlsm -> Data1 with empty Path, second -> Data2.
        let t1 = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!AddFromWithPath"), AutoValue::text("dir/Data.xlsm")]);
        assert_eq!(text(t1), "Data1|");
        let t2 = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!AddFromWithPath"), AutoValue::text("dir/Data.xlsm")]);
        assert_eq!(text(t2), "Data2|");
        // ww21 Workbooks.Open.password.unencrypted: Password ignored for unencrypted workbook.
        let pw_plain = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenPassword"), AutoValue::text("fixture.xlsm")]);
        assert_eq!(text(pw_plain), "fixture.xlsm");
        // A file that is no real encrypted workbook gives Excel's own kind of error.
        let pw_enc = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenPassword"), AutoValue::text("encrypted.xlsx")]);
        assert!(matches!(&pw_enc, Err(AutoError::Excel { number: 1004, .. })), "{pw_enc:?}");
        // ww21 Workbooks.Open.badUpdateLinks: out-of-range UpdateLinks gives 1004.
        let bad_ul = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!OpenBadUpdateLinks"), AutoValue::text("fixture.xlsm")]);
        assert!(matches!(bad_ul, Err(AutoError::Excel { number: 1004, .. })), "{bad_ul:?}");
        // ww21 VBA.AfterClose: accessing held Workbook after Close fails disconnected.
        let after_close = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!AfterCloseName")]);
        assert!(after_close.is_err(), "held Workbook after Close must fail: {after_close:?}");
        // ww21 Workbook.Close(True) on read-only refuses citing dc-oxh8w.75 (Save As dialog) without writing.
        let ro_close = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CloseReadOnlySave"), AutoValue::text("fixture.xlsm")]);
        assert!(matches!(&ro_close, Err(AutoError::NotModelled { owner: "dc-oxh8w.75", .. })), "{ro_close:?}");
        assert!(saved.borrow().is_empty(), "read-only Close(True) must not write bytes");
        // Excel ignores SaveChanges when the workbook has no changes, even if the file is read-only.
        let clean = [false, true].map(|read_only| {
            run(&mut session, &owner, &[
                AutoValue::text("Other.xlsm!CloseCleanSave"),
                AutoValue::text("clean.xlsx"),
                AutoValue::Bool(read_only),
            ])
        });
        let writes = saved.borrow().len();
        assert!(
            clean.iter().all(|answer| matches!(answer, Ok(AutoValue::Text(value)) if value.to_string_lossy() == "True")) && writes == 0,
            "unchanged writable and read-only books close without a save: {clean:?}, writes={writes}",
        );
        // Workbook.Close(True) on a writable opened workbook writes saved bytes that reopen with the edit.
        let rw_close = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CloseWritableSave"), AutoValue::text("fixture.xlsm")]);
        assert_eq!(text(rw_close), "closed");
        let written = saved.borrow();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].0, "fixture.xlsm");
        let reopened = HostSession::open(
            Arc::new(MemorySource::new(written[0].1.clone()).named("fixture.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = reopened.host().model().sheets()[0].id();
        let a1 = reopened.host().model().cell(calc_value::CellKey::new(sheet, 1, 1).unwrap());
        assert!(matches!(a1, Some(calc_host::CellInput::Number(n)) if n.get() == 123.0), "{a1:?}");
    }

    /// dc-nxq05: one sheet of several copied out of a macro-enabled workbook makes a workbook of that sheet.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn copy_of_one_sheet_of_a_macro_workbook_makes_a_new_workbook() {
        let (mut session, owner) = project();
        second_book_from("Other.xlsm", OTHER, include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/provider.xlsm"));
        crate::install_application(crate::ApplicationOptions {
            context: Default::default(),
            max_steps: 1_000_000,
            backend: Some(calc_vba::Backend::Interpreter),
            loader: None,
            saver: None,
            grant: None,
        });
        let count = match run(&mut session, &owner, &[AutoValue::text("Other.xlsm!BookCount")]) {
            Ok(AutoValue::R8(n)) => n as i64,
            other => panic!("{other:?}"),
        };
        let one = run(&mut session, &owner, &[AutoValue::text("Other.xlsm!CopyOneOfTwo")]);
        assert_eq!(text(one), format!("1/{}/{}", 2, count + 1), "{count}");
    }

    fn project() -> (HostSession, Rc<WorkbookEvents>) {
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let session = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec()).named("Test Book.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let owner = crate::prepare(
            &crate::Placement::thread_default(),
            session.host(),
            "Test Book.xlsm",
            &[crate::ModuleSource {
                name: "Module1".into(),
                target: crate::ModuleTarget::Standard,
                source: r#"
Public Function Answer(Optional ByVal first As Double = 37, Optional ByVal second As Double = 5) As Double
 Answer = first + second
End Function
Public Function EchoText(ByVal value As String) As String
 EchoText = value
End Function
Private Function PrivateAnswer() As Double
 PrivateAnswer = 1
End Function
Public Function Inner(ByVal x)
 Inner = x * 2
End Function
Public Function Outer()
 Outer = Application.Run("AddIn.Twice", 21)
End Function
Public Property Get PropertyAnswer() As Double
 PropertyAnswer = 2
End Property
Public Function SeeOther() As Double
 Workbooks(2).Worksheets(1).Range("C3").Value = 41
 SeeOther = Workbooks(2).Worksheets(1).Range("C3").Value + 1
End Function
Public Function ReadMine(ByVal address As String) As Double
 ReadMine = ThisWorkbook.Worksheets(1).Range(address).Value
End Function
Public Function OtherSheets() As Double
 OtherSheets = Workbooks(2).Worksheets.Count
End Function
Public Function CloseOther() As Double
 Workbooks(2).Close False
 CloseOther = Workbooks.Count * 10 + Application.Run("Module1.Answer", 1, 1)
End Function
Public Function RunBare(ByVal n As String) As String
 RunBare = Application.Run(n)
End Function
Public Function QualifiedSelf() As Double
 Dim n As String
 n = "Test Book.xlsm!Module1.Answer"
 QualifiedSelf = Application.Run(n, 1, 1)
End Function
Public Function CloseSelf() As Double
 ThisWorkbook.Close False
End Function
Public Function CloseAll() As Double
 Workbooks.Close
End Function
Public Function ActiveAfterClose() As String
 Workbooks(2).Activate
 Workbooks(2).Close False
 ActiveAfterClose = ActiveWorkbook.Name
End Function
Public Sub Boom()
 Dim x As Long
 x = 0
 x = 1 \ x
End Sub
"#.into(),
            }],
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        (session, owner)
    }

    fn run(
        session: &mut HostSession,
        owner: &WorkbookEvents,
        args: &[AutoValue],
    ) -> Result<AutoValue, AutoError> {
        let model = &owner.automation;
        let app = model.application();
        let member = Descriptor::get().member(app.interface, "Run", InvokeKind::Method).unwrap();
        model.with_event_session(session, false, || {
            model.invoke(&app, &Call { interface: app.interface, member, args: args.to_vec(), lcid: 0 })
        })
    }
}
