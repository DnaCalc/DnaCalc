//! The application's open workbooks (dc-oxh8w.42): `Workbooks` Count/Item/Add/Open, `ActiveWorkbook`,
//! `Workbook.Activate`, and the route a call takes into another open workbook. One registry per
//! application thread; each open workbook is one [`WorkbookAutomation`] (its identity is the
//! `ObjectKey::Workbook` id it issues). A workbook the application owns also has a [`BookRunner`]:
//! the loan of its own session, so a macro in another workbook can run it.
use super::*;
use super::registered_macros::{NO_WORKBOOK, Pressed};
use super::shortcut::{F12, canonical_key};

/// The application's way into one workbook that owns its session.
/// Which `Application.Calculate*` call a workbook answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppCalculate {
    /// `Application.Calculate`: the dirty cells.
    Dirty,
    /// `Application.CalculateFull`.
    Full,
    /// `Application.CalculateFullRebuild`.
    Rebuild,
}

pub trait BookRunner {
    /// `Application.Run` of `request` (an unqualified `Module.Name` or `Name`) in this workbook.
    fn run(&self, name: &str, request: &str, arguments: &[AutoValue]) -> Reply;
    /// [`run`](Self::run) for a caller that holds this workbook's session: an add-in's command.
    fn run_on(&self, _: &mut crate::HostSession, _name: &str, _request: &str, _arguments: &[AutoValue]) -> Reply {
        Err(super::busy())
    }
    /// Whether the workbook's macros run at the level Guarded.
    fn runs_guarded(&self) -> bool {
        false
    }
    /// Invoke an application command in the workbook that registered its macro.
    fn run_registered_macro(&self, procedure: &str) -> Reply {
        self.run(procedure, procedure, &[])
    }
    /// What the workbook's macros run in, for the program that shows the workbook: its VBA host knows the type.
    fn project(&self) -> Option<Rc<dyn std::any::Any>> {
        None
    }
    /// [`Self::project`], also of a workbook that lends its session only while its macro runs.
    fn running_project(&self) -> Option<Rc<dyn std::any::Any>> {
        self.project()
    }
    /// Whether `request` names a public procedure of this workbook (`Application.Run` of a bare name).
    fn knows(&self, request: &str) -> bool;
    /// Save the public function's argument descriptions in this workbook.
    fn set_vba_argument_help(&self, _request: &str, _arguments: Vec<calc_value::ExcelText>) -> Reply {
        Err(AutoError::not_modelled("Application.MacroOptions argument help", "dc-oxh8w.41"))
    }
    /// One call on an object of this workbook (a sheet, a range, a name), made from another
    /// workbook's macro: run against this workbook's own session.
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Reply;
    /// `Workbook.Close` of this workbook: raises `BeforeClose`; `Ok(false)` when a handler
    /// cancelled it. `Err` when the workbook cannot be closed now (its macro is running).
    fn close(&self) -> Result<bool, AutoError>;
    /// `Workbook.Close(SaveChanges:=True, Filename)`. An unchanged file-backed workbook can close
    /// without saving, even when a new destination would require an interactive Save As.
    fn close_saving(
        &self,
        _destination: Result<&str, AutoError>,
        _file_backed: bool,
    ) -> Result<bool, AutoError> {
        Err(AutoError::not_modelled(
            "Workbook.Close with SaveChanges True (saving the closed workbook)",
            "dc-oxh8w.75",
        ))
    }
    /// `Worksheet.Copy` into a new workbook: this workbook, made from a copy of another, keeps only
    /// the named sheets.
    fn keep_sheets(&self, names: Vec<String>, full_name: String) -> Result<(), AutoError>;
    /// This workbook's share of an `Application.Calculate*` call made from another workbook.
    fn calculate(&self, kind: AppCalculate) -> Result<(), AutoError>;
}

/// Reads a file with the rights of the macro that names it. `None` where that caller has no files of its own.
pub type ReadFile<'a> = &'a dyn Fn(&str) -> Option<Result<Vec<u8>, AutoError>>;

/// The session of a workbook whose macros start anew.
pub enum Renewed<'a> {
    Free(Rc<RefCell<crate::HostSession>>),
    /// The workbook's own macro is running.
    Lent(&'a mut crate::HostSession),
}

/// What macros changed in the macros of one open workbook.
#[derive(Clone, Default)]
pub struct ChangedCode {
    /// Every change counts it up.
    pub revision: u64,
    /// The names of the changed modules, in lower case.
    pub modules: std::collections::BTreeSet<String>,
    /// A module that hears events is among them.
    pub events: bool,
    /// The workbook had no macros before: all it has were written by a macro.
    pub written: bool,
    /// Changed since the macros were last made to run.
    pub waits: bool,
    /// What runs the changed modules while the project before them is running.
    pub beside: Option<Rc<dyn std::any::Any>>,
    /// What ran them before they changed again: the running macro may hold objects of it.
    pub before: Vec<Rc<dyn std::any::Any>>,
    /// Why the changed macros don't run.
    pub failed: Option<String>,
}

impl HostRuntime {
    /// Whether the code that uses the object model now runs at Guarded.
    pub fn guarded_code_runs(&self) -> bool {
        self.guarded_code.runs()
    }
    pub(super) fn guarded_code(&self) -> &super::guarded_code::GuardedCode {
        &self.guarded_code
    }
    /// How often macros have changed the macros of open workbook `id`.
    pub fn code_revision(&self, id: u64) -> u64 {
        self.app.changed_code.borrow().get(&id).map_or(0, |changed| changed.revision)
    }
    /// Whether macros wrote all the code that open workbook `id` has.
    pub fn code_is_written(&self, id: u64) -> bool {
        self.app.changed_code.borrow().get(&id).is_some_and(|changed| changed.written)
    }
    /// A macro put a control on a sheet of open workbook `id`. The sheet's code gets a variable and events for it when its
    /// macros start anew, which waits until the running ones have ended.
    pub(super) fn note_new_control(&self, id: u64) {
        self.app.changed_code.borrow_mut().entry(id).or_default().revision += 1;
    }
    /// The macros of open workbook `id` have started anew as they are now.
    pub fn code_renewed(&self, id: u64) {
        if let Some(changed) = self.app.changed_code.borrow_mut().get_mut(&id) {
            *changed = ChangedCode { revision: changed.revision, written: changed.written, ..Default::default() };
        }
    }
    /// Whether two projects of open workbook `id` run, one of them with code that a macro changed since.
    pub(super) fn runs_beside(&self, id: u64) -> bool {
        self.app.changed_code.borrow().get(&id).is_some_and(|changed| changed.beside.is_some())
    }
    /// What runs a procedure of `module` of open workbook `id` in place of the running project, whose code is older. An error says why
    /// the changed code doesn't run.
    pub fn renewed_code(&self, id: u64, module: Option<&str>) -> Result<Option<Rc<dyn std::any::Any>>, String> {
        let changed = self.app.changed_code.borrow();
        let Some(changed) = changed.get(&id) else { return Ok(None) };
        // The running project keeps the modules that are as it knows them.
        if module.is_some_and(|module| !changed.modules.contains(&module.to_ascii_lowercase())) {
            return Ok(None);
        }
        match &changed.failed {
            Some(why) => Err(why.clone()),
            None => Ok(changed.beside.clone()),
        }
    }
}

impl WorkbookAutomation {
    /// Makes the macros that a macro has changed run, as VBA compiles changed code when something asks for it.
    pub fn run_changed_code(&self) {
        let runtime = self.runtime();
        if !runtime.app.code_waits.replace(false) {
            return;
        }
        let Ok(factory) = self.factory() else { return };
        let waiting: Vec<(u64, ChangedCode)> = runtime.app.changed_code.borrow_mut().iter_mut()
            .filter_map(|(id, changed)| std::mem::take(&mut changed.waits).then(|| (*id, changed.clone())))
            .collect();
        for (id, changed) in waiting {
            let free = runtime.session_of(id).filter(|session| session.try_borrow_mut().is_ok());
            let renewed = match free {
                Some(session) => factory.renew(id, Renewed::Free(session), &changed),
                None => {
                    let renew = |session: &mut crate::HostSession| factory.renew(id, Renewed::Lent(session), &changed);
                    if self.workbook_identity().is_ok_and(|own| own == id) {
                        self.with_lent_session(renew)
                    } else {
                        runtime.automation_of(id).and_then(|model| model.with_lent_session(renew))
                    }
                    .unwrap_or_else(|| Err("The workbook is busy.".into()))
                }
            };
            if let Some(now) = runtime.app.changed_code.borrow_mut().get_mut(&id) {
                now.before.extend(now.beside.take());
                (now.beside, now.failed) = match renewed {
                    Ok(beside) => (beside, None),
                    Err(why) => (None, Some(why)),
                };
            }
        }
    }
}

/// Makes new workbooks for `Workbooks.Add` and `Workbooks.Open`; the host installs one.
pub trait BookFactory {
    /// Makes the macros of open workbook `id` run as they are now, after a macro changed them. A workbook that is lent to
    /// its own running macro keeps that project; what runs beside it is the answer.
    fn renew(&self, _id: u64, _session: Renewed<'_>, _changed: &ChangedCode) -> Result<Option<Rc<dyn std::any::Any>>, String> {
        Ok(None)
    }
    /// Whether the macros of open workbook `id` run with every right.
    fn runs_unguarded(&self, _id: u64) -> bool {
        false
    }
    /// A new blank workbook, registered and active. Returns its workbook identity.
    fn add(&self) -> Result<u64, AutoError>;
    /// A workbook of one worksheet, as `Workbooks.Add xlWBATWorksheet` makes it: Excel names those `Sheet1`, `Sheet2`.
    fn add_worksheet(&self) -> Result<u64, AutoError> {
        self.add()
    }
    /// The workbook at `path`, registered and active, applying `read_only` before `Workbook_Open` fires and with an
    /// optional open password (ww21: ignored for unencrypted files). Returns its workbook identity.
    ///
    /// Here and below `read` reads a file as the caller may, or says that the caller has no files of its own.
    /// `place` is where the program finds the file, by which it knows the workbook's macro security.
    ///
    /// The workbook hears that it is open from [`Self::tell_opened`], once it has its name and place.
    fn open(
        &self, path: &str, place: Option<&str>, read: ReadFile<'_>, read_only: bool, password: Option<&str>,
    ) -> Result<u64, AutoError>;
    /// Tell workbook `id`, which [`Self::open`] or [`Self::open_text`] made, that it is open. Its own macros run now.
    fn tell_opened(&self, id: u64) -> Told;
    /// The workbook that the call being made opened, when it waited for that workbook's macros and goes on now.
    fn goes_on_with(&self) -> Option<u64>;
    /// The text file at `path` as a workbook (`Workbooks.OpenText`).
    fn open_text(&self, _path: &str, _read: ReadFile<'_>, _layout: &crate::text_file::TextLayout) -> Result<u64, AutoError> {
        Err(AutoError::not_modelled("Workbooks.OpenText in this host", "dc-oxh8w.75"))
    }
    /// A new workbook from the template file at `path` (`Workbooks.Add Template:=path`).
    fn add_from(&self, path: &str, read: ReadFile<'_>) -> Result<u64, AutoError>;
    /// A new workbook (named `BookN`, no macros) from package bytes: `Worksheet.Copy` to a new workbook.
    fn add_package(&self, bytes: Vec<u8>) -> Result<u64, AutoError>;
}

/// Who opened a workbook or made it new.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MadeBy {
    Person,
    /// A macro, an add-in or an outside program.
    Code,
}

/// How far a workbook got that heard that it is open.
pub enum Told {
    Ended,
    /// Its macros run before `Workbooks.Open` returns: the call fails with this for now, and is made again when they
    /// have ended.
    Later(AutoError),
}

/// See [`WorkbookAutomation::locate_book`].
pub enum BookTarget {
    /// The workbook the call comes from.
    This,
    /// Another open workbook; the runner is `None` while that workbook's session is lent out
    /// (it is the one running).
    Other(Option<Rc<dyn BookRunner>>),
    /// No open workbook has that name.
    Closed,
}

struct Entry {
    id: u64,
    automation: std::rc::Weak<dyn crate::runtime::BookHandle>,
    runner: Option<Rc<dyn BookRunner>>,
    /// The application owns this workbook's session (`Workbooks.Add`/`Open`, or adopted), so it can close it.
    owned: bool,
}

struct ScopeSet {
    session: std::rc::Weak<()>,
    id: u64,
    count: usize,
}

struct Books {
    entries: Vec<Entry>,
    next: u64,
    active: u64,
    /// Activation history, most recent first: the workbook that becomes active when the active one closes.
    history: Vec<u64>,
    /// Workbooks opened with `Workbooks.Open ReadOnly:=True`.
    read_only: Vec<u64>,
    /// Workbooks whose file is a text file, and its format.
    text_files: Vec<(u64, crate::text_file::TextFormat)>,
    /// Workbooks that have closed. An object model of one can still answer for the application.
    closed: std::collections::BTreeSet<u64>,
    factory: Option<Rc<dyn BookFactory>>,
}

/// One application's runtime (HOSTING_API 3, seam 2): the open workbooks, their identities and
/// activation order, the workbook factory and the opener's `EnableEvents` switch. Workbooks that
/// share a runtime see each other (`Workbooks`, `Application.Run`); two runtimes never do. A
/// runtime made with [`HostRuntime::new`] drops its workbooks and runners with it. The thread's
/// default runtime ([`HostRuntime::thread_default`], what [`WorkbookAutomation::new`] joins) is never
/// dropped: it is left to the process at thread exit, because dropping its sessions while the thread
/// tears down its other thread-locals touches destroyed ones (dc-edqo0).
pub struct HostRuntime {
    guarded_code: super::guarded_code::GuardedCode,
    pub(crate) command_bars: Rc<calc_object_model::command_bars::CommandBars>,
    books: RefCell<Books>,
    pub(super) scheduled_macros: super::scheduled::ScheduledMacros,
    pub(super) registered_macros: super::registered_macros::RegisteredMacros,
    /// Application-scoped state (HOST_LAYERS 5.4): shared by every caller of this runtime.
    pub(crate) app: crate::runtime::app_state::AppState,
    /// The sessions lent to the running events and macros (HOST_LAYERS 5.8).
    pub(crate) call_stack: crate::runtime::call_stack::CallStack,
    /// The window table (HOST_LAYERS 5.3).
    pub(crate) windows: crate::runtime::window_table::WindowTable,
    /// Shared handles to the workbooks' sessions the runtime commands reach (HOST_LAYERS 5.8).
    /// The one registry of open workbooks' sessions: the runtime's linked-calculation domain.
    pub(crate) domain: RefCell<crate::CalculationDomain>,
    /// What the open workbooks publish to each other: each one's own VBA project, under its full name (dc-snz.9).
    pub(crate) open_providers: Rc<crate::open_books::OpenProviders>,
    workbook_made: RefCell<Option<Rc<dyn Fn(u64, MadeBy)>>>,
    /// Reads a workbook that a person's formula names and that isn't open.
    pub(crate) linked_files: RefCell<Option<Rc<dyn Fn(&str) -> Option<Vec<u8>>>>>,
    /// The workbooks whose `Workbooks.Open` waits for their macros, each with the workbook that was active before.
    opening: RefCell<Vec<(u64, Option<u64>)>>,
    /// The controls that add-ins put on sheets ([`calc_object_model::sheet_controls`]).
    pub(super) controls: super::sheet_controls::SheetControls,
    /// The one table of tracked `Range` leases, keyed by the workbook that holds them (HOST_LAYERS 5.4).
    pub(crate) leases: RefCell<std::collections::HashMap<(u64, StoredReference), super::RangeLeases>>,
    /// What each open workbook keeps for the callers of it (HOST_LAYERS 5.4): one record per workbook, however many
    /// object-model scopes (COM client, VBA project) hold it.
    pub(crate) book_state: RefCell<std::collections::HashMap<u64, super::BookState>>,
    /// Which workbook identity each session's scopes share, and how many scopes hold it.
    scopes: RefCell<Vec<ScopeSet>>,
    /// The workbooks whose adopted session counts as one scope, until the session is released.
    pub(crate) adopted: RefCell<std::collections::BTreeSet<u64>>,
    /// The change feed's subscribers (HOST_LAYERS 5.6).
    pub(crate) feed: RefCell<Vec<std::rc::Weak<crate::runtime::feed::Subscription>>>,
    pub(super) application_event_observers:
        RefCell<std::collections::BTreeMap<u64, super::ApplicationObserverRegistration>>,
    /// What names this runtime to its connections (HOST_LAYERS 5.7), set once by the first to ask.
    incarnation: std::cell::OnceCell<u64>,
}

/// One macro run that may be paused ([`HostRuntime::begin_pausable_macro`]). The application is itself again when
/// it is dropped.
pub struct PausableMacro {
    runtime: Rc<HostRuntime>,
    owns_cancel_key: bool,
}

impl PausableMacro {
    /// Whether the macro is at a prompt now.
    pub fn set_waiting(&self, waiting: bool) {
        self.runtime.app.macro_waits.set(waiting);
    }
}

impl Drop for PausableMacro {
    fn drop(&mut self) {
        self.runtime.app.macro_waits.set(false);
        self.runtime.app.invoking_undo.set(false);
        if self.owns_cancel_key {
            self.runtime.app.cancel_key.set(None);
        }
    }
}

impl HostRuntime {
    /// Read or update workbook `workbook`'s state record, made on first use.
    pub(crate) fn with_book<T>(&self, workbook: u64, use_state: impl FnOnce(&mut super::BookState) -> T) -> T {
        use_state(self.book_state.borrow_mut().entry(workbook).or_default())
    }
    fn build() -> Self {
        Self {
            guarded_code: Default::default(),
            books: RefCell::new(Books {
                entries: Vec::new(),
                next: 1,
                active: 0,
                history: Vec::new(),
                read_only: Vec::new(),
                text_files: Vec::new(),
                closed: Default::default(),
                factory: None,
            }),
            app: Default::default(),
            scheduled_macros: Default::default(),
            command_bars: Default::default(),
            call_stack: Default::default(),
            windows: Default::default(),
            domain: Default::default(),
            open_providers: Default::default(),
            workbook_made: RefCell::default(),
            linked_files: RefCell::new(None),
            opening: RefCell::default(),
            controls: Default::default(),
            leases: Default::default(),
            book_state: Default::default(),
            scopes: Default::default(),
            adopted: Default::default(),
            feed: Default::default(),
            registered_macros: Default::default(),
            application_event_observers: Default::default(),
            incarnation: Default::default(),
        }
    }
    /// This runtime's incarnation (HOST_LAYERS 5.7): one number for its whole life, which every connection
    /// carries, so a client that reconnects can tell a restarted runtime from the one it knew. The first caller
    /// supplies it through `issue`, because a portable runtime has no clock of its own to tell two runs apart.
    pub fn incarnation(&self, issue: impl FnOnce() -> u64) -> u64 {
        *self.incarnation.get_or_init(issue)
    }
    /// A new, empty runtime. Join it with [`WorkbookAutomation::with_runtime`].
    pub fn new() -> Rc<Self> {
        let runtime = Rc::new(Self::build());
        runtime.known_to_its_books()
    }
    fn known_to_its_books(self: Rc<Self>) -> Rc<Self> {
        let _ = self.open_providers.runtime.set(Rc::downgrade(&self));
        self
    }
    /// The runtime the calling thread's workbooks join when none is named.
    pub fn thread_default() -> Rc<Self> {
        DEFAULT_RUNTIME.with(|runtime| Rc::clone(runtime))
    }
    /// Install the factory `Workbooks.Add` and `Workbooks.Open` use in this runtime.
    pub fn set_book_factory(&self, factory: Option<Rc<dyn BookFactory>>) {
        self.books.borrow_mut().factory = factory;
    }
    /// `read` gives a file of the person's computer for a formula that they enter and that names a workbook which isn't open.
    /// Macros and agents don't read through it. Without it such a formula shows #REF! until the workbook is opened.
    pub fn set_linked_files(&self, read: Rc<dyn Fn(&str) -> Option<Vec<u8>>>) {
        self.linked_files.replace(Some(read));
    }
    /// Formulas of `session` link to the workbooks of this runtime and to the files it reads, before the workbook is adopted.
    pub fn serve_links(&self, session: &crate::HostSession) {
        session.share_open_books(&self.open_providers, session.host().skin_stamp().workbook.0);
    }
    /// Record whether open workbook `id` was opened read-only (`Workbooks.Open ReadOnly:=True`).
    pub fn set_book_read_only(&self, id: u64, read_only: bool) {
        let mut books = self.books.borrow_mut();
        books.read_only.retain(|r| *r != id);
        if read_only {
            books.read_only.push(id);
        }
    }
    /// Record that the file of open workbook `id` is a text file, or no longer one.
    pub fn set_text_file(&self, id: u64, format: Option<crate::text_file::TextFormat>) {
        let mut books = self.books.borrow_mut();
        books.text_files.retain(|(other, _)| *other != id);
        books.text_files.extend(format.map(|format| (id, format)));
    }
    pub(crate) fn text_file(&self, id: u64) -> Option<crate::text_file::TextFormat> {
        self.books.borrow().text_files.iter().find(|(other, _)| *other == id).map(|(_, format)| *format)
    }
    /// `hear` runs for each workbook that a person, `Workbooks.Add` or `Open` opens or makes, before any event of it, so
    /// that add-ins hear all of them. One of a person it announces itself.
    pub fn on_workbook_made(&self, hear: Rc<dyn Fn(u64, MadeBy)>) {
        self.workbook_made.replace(Some(hear));
    }
    /// `Workbooks.Add` or `Open` made workbook `id`.
    pub fn tell_workbook_made(&self, id: u64) {
        self.tell_made(id, MadeBy::Code);
    }
    fn tell_made(&self, id: u64, by: MadeBy) {
        let hear = self.workbook_made.borrow().clone();
        if let Some(hear) = hear {
            hear(id, by);
        }
    }
    /// Whether the call that is opening a workbook in this runtime runs with `Application.EnableEvents` on.
    pub fn opener_events_enabled(&self) -> bool {
        self.app.enable_events.get()
    }

    /// Whether what a macro opens now runs no macros of its own (`Application.AutomationSecurity`).
    pub fn opens_without_macros(&self) -> bool {
        self.app.automation_security.get() == 3
    }
    /// Keep in mind that the macros of workbook `id` do not start by themselves.
    pub fn set_opened_without_macros(&self, id: u64) {
        self.app.opened_without_macros.borrow_mut().insert(id);
    }
    /// Whether a macro opened workbook `id` with its macros off.
    pub fn was_opened_without_macros(&self, id: u64) -> bool {
        self.app.opened_without_macros.borrow().contains(&id)
    }

    /// Whether a workbook is currently presented as a hidden add-in.
    pub fn is_addin(&self, workbook: u64) -> bool {
        self.book_state.borrow().get(&workbook)
            .is_some_and(|book| book.is_addin_override.unwrap_or(book.is_addin_package))
    }

    /// Whether a workbook's file is an add-in. `Workbook.IsAddin` alone doesn't make one.
    pub(super) fn is_addin_file(&self, workbook: u64) -> bool {
        self.book_state.borrow().get(&workbook).is_some_and(|book| book.is_addin_package)
    }

    fn set_is_addin(&self, workbook: u64, hidden: bool) {
        if self.is_addin(workbook) == hidden {
            return;
        }
        self.with_book(workbook, |book| book.is_addin_override = Some(hidden));
        if hidden {
            let mut books = self.books.borrow_mut();
            books.history.retain(|id| *id != workbook);
            if books.active == workbook {
                books.active = books.history.first().copied().unwrap_or(0);
            }
        } else {
            self.activate_workbook(workbook);
        }
    }

    pub(crate) fn reset_addin_presentation(&self, workbook: u64, format: crate::SpreadsheetFormat) {
        let is_addin_package = format == crate::SpreadsheetFormat::Xlam;
        self.set_is_addin(workbook, is_addin_package);
        self.with_book(workbook, |book| {
            book.is_addin_package = is_addin_package;
            book.is_addin_override = None;
        });
    }

    /// The current visible workbook in this application, if one is active.
    pub fn active_workbook(&self) -> Option<u64> {
        let id = self.books.borrow().active;
        (id != 0).then_some(id)
    }

    /// Register `handle` as an open workbook of this runtime (once). Drops workbooks whose handle is gone.
    /// A handle that cannot name its identity (never connected) is not registered.
    pub fn attach_book(
        &self,
        handle: &Rc<dyn crate::runtime::BookHandle>,
        runner: Option<Rc<dyn BookRunner>>,
        activate: bool,
        owned: bool,
    ) {
        let Ok(workbook) = handle.book_identity() else { return };
        let gone: Vec<u64> = self.with_books(|books| {
            let mut books = books.borrow_mut();
            let mut gone = Vec::new();
            books.entries.retain(|e| {
                let alive = e.automation.strong_count() > 0;
                if !alive {
                    gone.push(e.id);
                }
                alive
            });
            gone
        });
        // A workbook whose object model is gone leaves the one registry with it, unless it is still open: a page holds its
        // session, or this object model takes the place of the one before.
        for id in gone {
            let open = self.session_of(id).is_some_and(|session| Rc::strong_count(&session) > 2);
            if id != workbook && !open {
                self.release_session(id);
            }
        }
        // The runner this one replaces may hold the last project of its workbook, whose end reads this registry.
        let replaced = self.with_books(|books| {
            let mut books = books.borrow_mut();
            let existing = books
                .entries
                .iter_mut()
                .find(|e| e.id == workbook);
            let mut replaced = None;
            match existing {
                Some(entry) => {
                    if runner.is_some() {
                        // A lent runner never replaces the runner of a session the application owns.
                        if owned || !entry.owned {
                            entry.automation = Rc::downgrade(handle);
                            replaced = std::mem::replace(&mut entry.runner, runner);
                            entry.owned |= owned;
                        }
                    }
                }
                None => books.entries.push(Entry { id: workbook, automation: Rc::downgrade(handle), runner, owned }),
            }
            if self.is_addin(workbook) {
                return replaced;
            }
            if activate || books.active == 0 {
                books.active = workbook;
                books.history.retain(|id| *id != workbook);
                books.history.insert(0, workbook);
            } else if !books.history.contains(&workbook) {
                books.history.push(workbook);
            }
            replaced
        });
        drop(replaced);
    }
    /// Whether another object model than `model` answers for the open workbook `id`: add-ins have one of their own.
    pub(super) fn another_answers(&self, id: u64, model: &WorkbookAutomation) -> bool {
        let books = self.books.borrow();
        let entry = books.entries.iter().find(|entry| entry.id == id);
        entry.is_some_and(|entry| !std::ptr::addr_eq(entry.automation.as_ptr(), model))
    }
    /// Run `call` while `handle` answers for the open workbook `id`, whose session it holds.
    pub(super) fn standing_in<T>(&self, id: u64, handle: &Rc<dyn crate::runtime::BookHandle>, call: impl FnOnce() -> T) -> T {
        /// Gives the workbook its own object model back, also when the call panics.
        struct Back<'a>(&'a HostRuntime, u64, Option<std::rc::Weak<dyn crate::runtime::BookHandle>>);
        impl Drop for Back<'_> {
            fn drop(&mut self) {
                let mut books = self.0.books.borrow_mut();
                match self.2.take() {
                    Some(before) => {
                        if let Some(entry) = books.entries.iter_mut().find(|entry| entry.id == self.1) {
                            entry.automation = before;
                        }
                    }
                    None => books.entries.retain(|entry| entry.id != self.1),
                }
            }
        }
        let mut books = self.books.borrow_mut();
        let before = match books.entries.iter_mut().find(|entry| entry.id == id) {
            Some(entry) => Some(std::mem::replace(&mut entry.automation, Rc::downgrade(handle))),
            None => {
                books.entries.push(Entry { id, automation: Rc::downgrade(handle), runner: None, owned: false });
                None
            }
        };
        if books.active == 0 {
            books.active = id;
        }
        drop(books);
        let _back = Back(self, id, before);
        call()
    }
    /// The identities of the open workbooks, in opening order.
    pub fn open_workbook_ids(&self) -> Vec<u64> {
        let books = self.books.borrow();
        books.entries.iter().filter(|e| e.automation.strong_count() > 0).map(|e| e.id).collect()
    }
    /// Whether workbook `id` was opened read-only.
    pub(super) fn is_read_only(&self, id: u64) -> bool {
        self.books.borrow().read_only.contains(&id)
    }
    /// How many registered workbooks are still alive.
    pub fn open_workbook_count(&self) -> usize {
        self.books
            .borrow()
            .entries
            .iter()
            .filter(|e| e.automation.strong_count() > 0)
            .count()
    }

    /// Tell workbook `id` that it became the active one or was left. A workbook that is not open is not told.
    pub(crate) fn tell_workbook_switch(&self, id: u64, active: bool, told: bool) {
        let window = self.windows.active(id);
        let handle = self.with_books_handle(id);
        let mut tell = |session: &mut crate::HostSession| {
            session.notify_workbook_switch(window, active, told);
            Ok(())
        };
        let lent = handle.and_then(|handle| handle.with_loaned_session(&mut tell));
        if lent.is_none()
            && let Some(session) = self.session_of(id)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            let _ = tell(&mut session);
        }
    }

    fn with_books_handle(&self, id: u64) -> Option<Rc<dyn crate::runtime::BookHandle>> {
        self.books.borrow().entries.iter().find(|entry| entry.id == id)?.automation.upgrade()
    }

    /// Make a visible workbook current for the application's Automation callers.
    pub fn activate_workbook(&self, id: u64) {
        if self.is_addin(id) {
            return;
        }
        let mut books = self.books.borrow_mut();
        books.active = id;
        books.history.retain(|other| *other != id);
        books.history.insert(0, id);
    }

    /// The workbook that was active last before `id`, of those that `open` admits.
    pub fn workbook_before(&self, id: u64, open: impl Fn(u64) -> bool) -> Option<u64> {
        self.books.borrow().history.iter().copied().find(|other| *other != id && open(*other))
    }

    /// The person goes to workbook `id`: it becomes the active one, and it and the one left hear of it as when a macro
    /// activates it.
    pub fn switch_workbook(&self, id: u64) {
        let before = self.active_workbook();
        self.activate_workbook(id);
        self.tell_switched(before, false);
    }

    /// A person opened workbook `id` or made it new: as in Excel it is the active one when the add-ins hear of it, and
    /// then come the events of the switch. `tell`: nothing else will tell the other workbooks' macros that it is open,
    /// as it has none of its own that start later.
    pub fn person_opened(&self, id: u64, tell: bool) {
        let before = self.active_workbook();
        self.activate_workbook(id);
        self.tell_made(id, MadeBy::Person);
        if tell
            && let Some(session) = self.session_of(id)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            if session.file_location().is_some() || has_file_extension(session.file_full_name()) {
                session.notify_workbook_open();
            } else {
                session.notify_new_workbook();
            }
        }
        self.tell_switched(before, false);
    }

    /// Tells the workbook left and the one entered, when the active one is no longer `before`.
    fn tell_switched(&self, before: Option<u64>, told: bool) {
        let after = self.active_workbook();
        if before != after {
            for (id, active) in [(before, false), (after, true)] {
                if let Some(id) = id {
                    self.tell_workbook_switch(id, active, told && active);
                }
            }
        }
    }

    /// What workbook `id`'s macros run in ([`BookRunner::project`]), when the application holds the workbook.
    pub fn project_of(&self, id: u64) -> Option<Rc<dyn std::any::Any>> {
        let runner = self.books.borrow().entries.iter().find(|entry| entry.id == id)?.runner.clone()?;
        runner.project()
    }

    /// [`Self::project_of`], also of a workbook that lends its session only while its macro runs.
    pub fn running_project_of(&self, id: u64) -> Option<Rc<dyn std::any::Any>> {
        self.macro_runner(id)?.running_project()
    }

    /// Whether an open workbook has the file name `name`.
    pub fn has_workbook_named(&self, name: &str) -> bool {
        let named = |full: &str| book_name(full).eq_ignore_ascii_case(name);
        let handles: Vec<_> = self.books.borrow().entries.iter().filter_map(|entry| entry.automation.upgrade()).collect();
        handles.iter().any(|handle| handle.book_full_name().is_ok_and(|full| named(&full)))
            || self.sessions().iter().any(|session| session.try_borrow().is_ok_and(|session| named(session.file_full_name())))
    }

    pub(crate) fn workbook_is_active(&self, id: u64) -> bool {
        self.books.borrow().active == id
    }

    /// Remove a workbook from the application and release its session after the owner closes it.
    pub fn detach_workbook(&self, id: u64) {
        self.application_event_observers.borrow_mut().remove(&id);
        if self.book_state.borrow().get(&id).is_some_and(|book| book.is_addin_package)
            || self.is_addin(id)
        {
            let mut bindings = self.app.shortcut_bindings.borrow_mut();
            let before = bindings.len();
            bindings.retain(|_, (workbook, _)| *workbook != id);
            if before != bindings.len() {
                self.note_shortcuts_changed();
            }
        }

        self.withdraw_callbacks(id);
        self.release_session(id);
        let mut books = self.books.borrow_mut();
        let (kept, closed): (Vec<_>, Vec<_>) = std::mem::take(&mut books.entries)
            .into_iter()
            .partition(|entry| entry.id != id && entry.automation.strong_count() > 0);
        books.entries = kept;
        books.history.retain(|other| *other != id);
        books.read_only.retain(|other| *other != id);
        books.text_files.retain(|(other, _)| *other != id);
        books.closed.insert(id);
        if books.active == id {
            books.active = books.history.first().copied().unwrap_or(0);
        }
        // Closed entries are dropped after the borrow: the end of a project reads this registry.
        drop(books);
        drop(closed);
    }

    /// Take back everything workbook `id`'s VBA project registered with the application, while the workbook stays
    /// open: its keys, timers, Undo command, menus and application events. For a host that stops the project
    /// (macro security goes to Off) or puts another file in the workbook's place.
    pub fn retire_project(&self, id: u64) {
        self.application_event_observers.borrow_mut().remove(&id);
        let mut bindings = self.app.shortcut_bindings.borrow_mut();
        let before = bindings.len();
        bindings.retain(|_, (workbook, _)| *workbook != id);
        let changed = before != bindings.len();
        drop(bindings);
        if changed {
            self.note_shortcuts_changed();
        }
        self.withdraw_callbacks(id);
    }

    fn withdraw_callbacks(&self, id: u64) {
        self.command_bars.detach(id);
        self.scheduled_macros.detach(id);
        self.registered_macros.detach(id);
        let mut undo = self.app.custom_undo.borrow_mut();
        if undo.as_ref().is_some_and(|job| job.owner == id) {
            undo.take();
        }
    }

    /// The revision of the key list a UI uses to recognise application shortcuts.
    pub fn shortcut_generation(&self) -> u64 {
        self.app.shortcut_generation.get()
    }

    /// The currently registered keys, including keys suppressed by OnKey.
    pub fn shortcuts(&self) -> Vec<String> {
        self.app.shortcut_bindings.borrow().keys().cloned().collect()
    }

    pub(crate) fn note_shortcuts_changed(&self) {
        self.app.shortcut_generation.set(self.shortcut_generation().wrapping_add(1));
    }

    /// Deliver an Excel key to its registered macro. False leaves the original action in place.
    pub fn press_shortcut(&self, key: &str) -> Result<bool, AutoError> {
        let key = canonical_key(key).ok_or_else(|| AutoError::excel(1004, "Invalid Application.OnKey key"))?;
        let binding = self.app.shortcut_bindings.borrow().get(&key).cloned();
        let Some((workbook, procedure)) = binding else {
            return Ok(false);
        };
        if procedure.is_empty() {
            return Ok(true);
        }
        if self.key_is_orphaned(workbook, &procedure) {
            self.bind_key(workbook, key, None);
            return Ok(false);
        }
        self.run_registered(workbook, &procedure).map_err(|why| match why {
            AutoError::Disconnected => AutoError::not_modelled("Application.OnKey reopening a closed workbook", "dc-bqg56"),
            why => why,
        })?;
        Ok(true)
    }

    /// Give a key, in its one spelling, to a macro of `workbook`, or take it back.
    pub(super) fn bind_key(&self, workbook: u64, key: String, procedure: Option<String>) {
        let mut bindings = self.app.shortcut_bindings.borrow_mut();
        let changed = match procedure {
            Some(procedure) => bindings.insert(key, (workbook, procedure)).is_none(),
            None => bindings.remove(&key).is_some(),
        };
        if changed {
            self.note_shortcuts_changed();
        }
    }

    /// The application's custom Undo command caption, if a macro registered one.
    pub fn custom_undo_label(&self) -> Option<String> {
        self.app.custom_undo.borrow().as_ref().map(|job| job.label.clone())
    }

    /// Run the application's current VBA Undo command, consuming its registration before dispatch.
    pub fn run_custom_undo(&self) -> Result<bool, AutoError> {
        let Some(job) = self.app.custom_undo.borrow_mut().take() else {
            return Ok(false);
        };
        let runner = self.registered_macro_runner(job.owner).ok_or(AutoError::Disconnected)?;
        let outcome = {
            let _scope = self.app.begin_undo_callback();
            runner.run_registered_macro(&job.procedure)
        };
        if self.macro_waits() {
            self.app.invoking_undo.set(true);
            return outcome.map(|_| true);
        }
        // Excel turns ScreenUpdating back on when the Undo macro ends (evidence ww27, 16.0.20625).
        self.app.screen_updating.set(true);
        outcome.map(|_| true)
    }

    /// The visible legacy menus in the current application.
    pub fn command_bar_menus(&self) -> Vec<calc_object_model::command_bars::Menu> {
        self.command_bars.menus()
    }

    /// What macros changed in Excel's right-click menus.
    pub fn command_bar_shortcut_menus(&self) -> Vec<calc_object_model::command_bars::ShortcutMenu> {
        self.command_bars.shortcut_menus()
    }

    /// Grows when what the command bars show may have changed.
    pub fn command_bars_revision(&self) -> u64 {
        self.command_bars.revision()
    }

    /// The shortcut menu opened by an application command bar.
    pub fn command_bar_popup(&self) -> Option<calc_object_model::command_bars::PopupMenu> {
        self.command_bars.popup()
    }

    /// The item at `place` of the box `token` of a command bar.
    pub fn command_bar_choice(&self, token: u64, place: usize) -> Option<String> {
        self.command_bars.choice(token, place)
    }

    /// A person chose or typed `text` in the box `token` of a command bar.
    pub fn enter_in_command_bar(&self, token: u64, text: &str) {
        self.command_bars.enter(token, text);
    }

    /// Dismiss the shortcut menu displayed by the carrier.
    pub fn dismiss_command_bar_popup(&self, token: u64) {
        self.command_bars.dismiss_popup(token);
    }

    /// Dispatch an announced command bar button through its owning workbook's macro project.
    pub fn press_command_bar_button(&self, token: u64, opening: Option<u64>) -> Result<(), AutoError> {
        let action = self.command_bars.action(token, opening)?;
        self.command_bars.set_action_control(Some(token));
        let kept = self.tell_bar_press(token, action.is_some());
        let outcome = match action {
            Some((workbook, procedure)) if !kept => self.run_registered(workbook, &procedure),
            _ => Ok(()),
        };
        // A macro that waits at a prompt goes on with the same control.
        if !self.macro_waits() {
            self.command_bars.set_action_control(None);
        }
        outcome
    }

    /// Tell who listens to the control `token` that it was pressed. Answers whether one of them cancelled what it does,
    /// which only counts when it has a macro (`decides`).
    pub(super) fn tell_bar_press(&self, token: u64, decides: bool) -> bool {
        let owner = self.command_bars.listeners(token).and_then(|(_, owner, _)| owner);
        let book = owner.filter(|owner| *owner != NO_WORKBOOK).or_else(|| self.active_workbook());
        book.is_some_and(|book| self.tell_of(book, crate::DocumentEvent::BarPressed { control: token, decides }))
    }

    /// Tell the listeners of the workbook `workbook`, and the application's, of `event`, while a macro runs or not.
    pub(super) fn tell_of(&self, workbook: u64, event: crate::DocumentEvent) -> bool {
        let Some(own) = self.automation_of(workbook) else { return false };
        if own.is_lent() {
            return own.with_lent_session(|session| session.notify_document_event(event)).unwrap_or(false);
        }
        let Some(session) = self.session_of(workbook) else { return false };
        let Ok(mut session) = session.try_borrow_mut() else { return false };
        session.notify_document_event(event)
    }

    /// Begin a macro that may be paused at a prompt. Its application settings last from slice to slice.
    pub fn begin_pausable_macro(self: &Rc<Self>) -> PausableMacro {
        let owns_cancel_key = self.app.cancel_key.get().is_none();
        if owns_cancel_key {
            self.app.cancel_key.set(Some(crate::runtime::app_state::CancelKey::Interrupt));
        }
        PausableMacro { runtime: self.clone(), owns_cancel_key }
    }

    /// A macro the application started waits at a prompt, until a [`PausableMacro`] takes it over.
    pub fn hold_for_macro(&self) {
        self.app.macro_waits.set(true);
    }

    /// The code that waited has ended, and the macro that it held up goes on.
    pub fn go_on_with_macro(&self) {
        self.app.macro_waits.set(false);
    }

    /// Whether a macro of this application is paused at a prompt. Until it goes on, the application is modal, as
    /// Excel is: no workbook of it takes an edit, a command or another macro.
    pub fn macro_waits(&self) -> bool {
        self.app.macro_waits.get()
    }

    /// What Esc does to the running macro, as its `Application.EnableCancelKey` says: raise error 18 (`true`) or
    /// stop it. `None` when it does nothing.
    pub fn stop_raises_error(&self) -> Option<bool> {
        use crate::runtime::app_state::CancelKey;
        match self.app.cancel_key() {
            CancelKey::Disabled => None,
            CancelKey::Interrupt => Some(false),
            CancelKey::ErrorHandler => Some(true),
        }
    }

    /// Run one macro whose key or command bar button was pressed, whose time has come (`OnTime`) or whose sheet calculated (`OnCalculate`), when the
    /// application's owner is idle.
    pub fn run_due_scheduled_macro(self: &Rc<Self>, ready: bool) -> Option<Result<(), AutoError>> {
        if self.macro_waits() {
            return None;
        }
        self.watch_calculations();
        if ready && let Some(pressed) = self.registered_macros.take_pressed() {
            return Some(match pressed {
                Pressed::Key(key) => self.press_shortcut(&key).map(drop),
                Pressed::Button { token, opening } => self.press_command_bar_button(token, opening),
                Pressed::Object(command) => self.run_registered(NO_WORKBOOK, &command),
            });
        }
        let calculated = if ready { self.registered_macros.take_due() } else { None };
        let (workbook, procedure) = match calculated {
            Some(due) => due,
            None => self.scheduled_macros.take_due(ready)?,
        };
        let outcome = self.run_registered(workbook, &procedure);
        // Excel turns ScreenUpdating back on when an OnTime macro ends (16.0.20625, dc-x13zl).
        if !self.macro_waits() {
            self.app.screen_updating.set(true);
        }
        Some(outcome)
    }

    pub(super) fn registered_macro_runner(&self, workbook: u64) -> Option<Rc<dyn BookRunner>> {
        self.macro_runner(workbook).filter(|_| self.session_of(workbook).is_some())
    }

    /// What runs the macros of `workbook`, whether or not one is running.
    pub(super) fn macro_runner(&self, workbook: u64) -> Option<Rc<dyn BookRunner>> {
        self.books.borrow().entries.iter().rev()
            .filter(|entry| entry.id == workbook && entry.automation.strong_count() > 0)
            .find_map(|entry| entry.runner.clone())
    }

    /// Deliver F12 to its registered macro. False lets the application open Save As.
    pub fn press_f12(&self) -> Result<bool, AutoError> {
        self.press_shortcut(F12)
    }
    /// The object model of the open workbook `workbook`.
    pub fn automation_of(&self, workbook: u64) -> Option<Rc<WorkbookAutomation>> {
        let books = self.books.borrow();
        let handle = books.entries.iter().rev().find(|entry| entry.id == workbook).and_then(|entry| entry.automation.upgrade());
        drop(books);
        handle?.into_automation()
    }
    /// The object model of the workbook whose macro, function or event runs, with the active workbook's before another's.
    pub fn lent_automation(&self) -> Option<Rc<WorkbookAutomation>> {
        let active = self.active_workbook().and_then(|active| self.automation_of(active));
        active.into_iter().chain(self.live_automations().into_iter().filter_map(|own| own.into_automation())).find(|own| own.is_lent())
    }
    /// The object models of the workbooks still alive in this runtime.
    pub(crate) fn live_automations(&self) -> Vec<Rc<dyn crate::runtime::BookHandle>> {
        self.books.borrow().entries.iter().filter_map(|e| e.automation.upgrade()).collect()
    }
    pub(crate) fn with_books<T>(&self, f: impl FnOnce(&RefCell<Books>) -> T) -> T {
        f(&self.books)
    }
    /// The calculation domain of this runtime: the same sessions `Workbooks` lists, so linked
    /// calculation and `Application.Run` see one set. Borrow it for one call, never across a macro.
    pub fn calculation_domain(&self) -> std::cell::RefMut<'_, crate::CalculationDomain> {
        self.domain.borrow_mut()
    }
    /// How many tracked `Range` leases the workbooks of this runtime hold, counting each acquisition.
    pub fn range_lease_count(&self) -> usize {
        self.leases.borrow().values().map(|lease| lease.count).sum()
    }
    /// The selection window `window` of workbook `workbook` holds: the window table's own, which the workbook's
    /// session reads and writes (dc-gfac4).
    pub fn window_selection(&self, workbook: u64, window: u32) -> crate::Selection {
        self.windows
            .selection_cell(crate::runtime::window_table::WindowId { workbook, number: window })
            .borrow()
            .current
            .clone()
    }
    /// Window `window`'s selection state, to show in a session while a connection on that window acts.
    pub fn window_selection_view(&self, workbook: u64, window: u32) -> crate::runtime::window_table::WindowView {
        crate::runtime::window_table::WindowView(
            self.windows.selection_cell(crate::runtime::window_table::WindowId { workbook, number: window }),
        )
    }
    /// How many windows hold a record (a window nothing was set on holds none).
    pub fn window_record_count(&self) -> usize {
        self.windows.record_count()
    }
    /// The identity of the workbook whose session has events switch `session`: the one its other scopes hold, else a
    /// new one. Every call that returns an identity counts one scope on it; give it back with [`Self::leave_scope`].
    pub(crate) fn join_scope(&self, session: &Rc<()>) -> u64 {
        let mut scopes = self.scopes.borrow_mut();
        scopes.retain(|set| set.session.strong_count() > 0 && set.count > 0);
        if let Some(set) = scopes.iter_mut().find(|set| std::ptr::eq(set.session.as_ptr(), Rc::as_ptr(session))) {
            set.count += 1;
            return set.id;
        }
        let id = self.next_identity();
        scopes.push(ScopeSet { session: Rc::downgrade(session), id, count: 1 });
        id
    }
    /// Take one more scope on workbook `id` when a session already holds that identity (an adopted one): false when
    /// no scope set has it.
    pub(crate) fn join_existing_scope(&self, id: u64) -> bool {
        let mut scopes = self.scopes.borrow_mut();
        scopes.retain(|set| set.session.strong_count() > 0 && set.count > 0);
        match scopes.iter_mut().find(|set| set.id == id) {
            Some(set) => {
                set.count += 1;
                true
            }
            None => false,
        }
    }
    /// The scopes of workbook `id` go by the events switch `session` from now on, when what they went by is gone.
    pub(super) fn name_scope(&self, id: u64, session: &Rc<()>) {
        let mut scopes = self.scopes.borrow_mut();
        if let Some(set) = scopes.iter_mut().find(|set| set.id == id && set.session.strong_count() <= 1) {
            set.session = Rc::downgrade(session);
        }
    }
    /// A scope of workbook `id` is gone; the last one takes the workbook's leases and record with it.
    pub(crate) fn leave_scope(&self, id: u64) {
        let last = {
            let mut scopes = self.scopes.borrow_mut();
            match scopes.iter_mut().find(|set| set.id == id) {
                Some(set) => {
                    set.count = set.count.saturating_sub(1);
                    set.count == 0
                }
                None => true,
            }
        };
        if last {
            // Dropping the entries gives the leases this workbook still holds back (`RangeLeases::drop`).
            let held: Vec<_> = {
                let mut leases = self.leases.borrow_mut();
                let keys: Vec<_> = leases.keys().filter(|(book, _)| *book == id).cloned().collect();
                keys.iter().filter_map(|k| leases.remove(k)).collect()
            };
            drop(held);
            let record = self.book_state.borrow_mut().remove(&id);
            drop(record);
        }
    }
    /// How many workbooks hold a state record (HOST_LAYERS 5.4): a workbook nothing was set on holds none.
    pub fn book_record_count(&self) -> usize {
        self.book_state.borrow().len()
    }
    pub(super) fn next_identity(&self) -> u64 {
        let mut books = self.books.borrow_mut();
        let id = books.next;
        books.next = id.checked_add(1).expect("workbook identity exhausted");
        id
    }
}

thread_local! {
    /// Never dropped (dc-edqo0): at thread exit its sessions would drop while the thread's other thread-locals are
    /// being destroyed, and a session's drop reaches them (on Windows the main thread's too, as the process ends).
    static DEFAULT_RUNTIME: std::mem::ManuallyDrop<Rc<HostRuntime>> =
        std::mem::ManuallyDrop::new(HostRuntime::new());
    /// The runtime whose `Workbooks.Add` / `Workbooks.Open` is calling the factory right now.
    static OPENING: RefCell<Option<std::rc::Weak<HostRuntime>>> = const { RefCell::new(None) };
}

/// The runtime a factory call belongs to: the one opening a workbook, else the thread's default.
fn opening_runtime() -> Rc<HostRuntime> {
    OPENING
        .with(|opening| opening.borrow().as_ref().and_then(std::rc::Weak::upgrade))
        .unwrap_or_else(HostRuntime::thread_default)
}

/// Whether `name` ends in a workbook file extension: a saved book does, while an unsaved one from a template
/// (`my.report1`) may carry a dot without one.
pub(crate) fn has_file_extension(name: &str) -> bool {
    const EXTENSIONS: [&str; 10] = [
        "xlsx", "xlsm", "xlsb", "xls", "xltx", "xltm", "xlt", "xlam", "xla", "csv",
    ];
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

/// Whether the call that is opening a workbook runs with `Application.EnableEvents` on.
pub fn opener_events_enabled() -> bool {
    opening_runtime().opener_events_enabled()
}

/// Run `open` for `runtime` with the opener's `EnableEvents` visible to the factory, restoring the previous value after.
fn with_opener_events<T>(runtime: &Rc<HostRuntime>, open: impl FnOnce() -> T) -> T {
    struct Restore(Option<std::rc::Weak<HostRuntime>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OPENING.with(|o| *o.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(OPENING.with(|o| o.borrow_mut().replace(Rc::downgrade(runtime))));
    open()
}

/// Install the factory `Workbooks.Add` and `Workbooks.Open` use in this thread's default runtime.
pub fn set_book_factory(factory: Option<Rc<dyn BookFactory>>) {
    HostRuntime::thread_default().set_book_factory(factory);
}

/// Record whether open workbook `id` was opened read-only (`Workbooks.Open ReadOnly:=True`), in the
/// runtime that is opening it.
pub fn set_book_read_only(id: u64, read_only: bool) {
    opening_runtime().set_book_read_only(id, read_only);
}

/// One open workbook as the collection lists it.
pub(super) struct Listed {
    pub id: u64,
    pub automation: Option<Rc<dyn crate::runtime::BookHandle>>,
    pub owned: bool,
    is_addin: bool,
    pub full_name: String,
    pub runner: Option<Rc<dyn BookRunner>>,
}

/// `Application.Run` for a caller that is no workbook: a client of the program or an add-in without VBA. The active workbook's
/// macro comes first.
pub(super) fn run_macro(books: Vec<Listed>, active: Option<u64>, name: &str, given: &[AutoValue]) -> Reply {
    let (_, runner, request) = macro_owner(books, active, name).ok_or_else(|| cannot_run(name))?;
    runner.run(name, &request, given_arguments(given))
}

/// The arguments up to the last one that was given.
fn given_arguments(given: &[AutoValue]) -> &[AutoValue] {
    &given[..given.iter().rposition(|value| !value.is_missing()).map_or(0, |last| last + 1)]
}

/// The workbook in front of a macro's name, and the rest. In `'Takes 1, "a!b"'` and `Book!'Takes 1, 2'` the arguments
/// stand within the quotes.
pub fn macro_and_book(name: &str) -> (Option<&str>, &str) {
    let name = name.trim();
    if name.ends_with('\'') {
        if let Some(at) = name.find("!'") {
            return (Some(&name[..at]), &name[at + 1..]);
        }
        if name.starts_with('\'') {
            return (None, name);
        }
    }
    name.rsplit_once('!').map_or((None, name), |(book, request)| (Some(book), request))
}

/// Excel's answer to `Application.Run` of a name that nobody has.
fn cannot_run(name: &str) -> AutoError {
    AutoError::excel(
        1004,
        format!(
            "Cannot run the macro '{name}'. The macro may not be available in this workbook or all macros \
             may be disabled."
        ),
    )
}

/// The open workbook that has the macro `name`, its runner and the name without the workbook. A name without one is looked
/// for in the active workbook and in VBA add-ins (Excel 16.0.20729: 1004 for a macro of a workbook that is open behind).
fn macro_owner(mut books: Vec<Listed>, active: Option<u64>, name: &str) -> Option<(u64, Rc<dyn BookRunner>, String)> {
    let (qualifier, request) = macro_and_book(name);
    let qualifier = qualifier.map(|book| book.trim().trim_matches('\'').replace("''", "'"));
    books.sort_by_key(|book| Some(book.id) != active);
    books
        .into_iter()
        .filter(|book| {
            qualifier.as_ref().map_or(Some(book.id) == active || book.is_addin, |wanted| {
                calc_value::workbook_names_equal(&book.full_name, wanted)
                    || calc_value::workbook_names_equal(book_name(&book.full_name), wanted)
            })
        })
        .filter_map(|book| Some((book.id, book.runner?)))
        .find(|(_, runner)| runner.knows(request.trim()))
        .map(|(id, runner)| (id, runner, request.to_owned()))
}

impl WorkbookAutomation {
    /// `Application.Run` for an add-in without VBA: the macro of an open workbook or a VBA add-in.
    /// An add-in's command that is running holds the session of its workbook: a macro of that workbook gets the session, and
    /// a macro of another one reaches the workbook through this model. For a program nothing is held.
    pub fn run_macro(self: &Rc<Self>, name: &str, arguments: &[AutoValue]) -> Reply {
        match self.run_workbook_macro(name, arguments)? {
            Some(answer) => Ok(answer),
            None => self.run_of_addin(name, given_arguments(arguments))?.ok_or_else(|| cannot_run(name)),
        }
    }
    /// [`Self::run_macro`] of the open workbooks' macros alone. `None` when none of them has `name`.
    pub fn run_workbook_macro(self: &Rc<Self>, name: &str, arguments: &[AutoValue]) -> Result<Option<AutoValue>, AutoError> {
        let runtime = self.runtime();
        let Some((id, runner, request)) = macro_owner(self.open_books()?, runtime.active_workbook(), name) else { return Ok(None) };
        let (own, given) = (self.workbook_identity()?, given_arguments(arguments));
        if id != own {
            let handle: Rc<dyn crate::runtime::BookHandle> = self.clone();
            return runtime.standing_in(own, &handle, || runner.run(name, &request, given)).map(Some);
        }
        let mut reply = None;
        let lent = crate::runtime::BookHandle::with_loaned_session(&**self, &mut |session| {
            reply = Some(runner.run_on(session, name, &request, given));
            Ok(())
        });
        match (reply, lent) {
            (Some(reply), _) => reply.map(Some),
            (None, Some(Err(why))) => Err(why),
            (None, _) => runner.run(name, &request, given).map(Some),
        }
    }
    /// `Application.Run` from this workbook's VBA of what an add-in registered, a function or a macro. `None` when no add-in
    /// has `name`, and in a Guarded macro, which runs no native code.
    pub fn run_registered_by_addin(&self, name: &str, given: &[AutoValue]) -> Result<Option<AutoValue>, AutoError> {
        if self.host.runs_guarded() { Ok(None) } else { self.run_of_addin(name, given_arguments(given)) }
    }
    /// `Application.Run` of what an add-in registered. `None` when no add-in has `name`.
    fn run_of_addin(&self, name: &str, given: &[AutoValue]) -> Result<Option<AutoValue>, AutoError> {
        let arguments = given.iter().map(|value| self.addin_argument(value)).collect::<Result<Vec<_>, _>>()?;
        let Some(answer) = self.runtime().call_addin(name, &arguments) else { return Ok(None) };
        let answer = answer.map_err(|why| AutoError::excel(1004, why))?;
        if answer.is_missing() {
            return Ok(Some(AutoValue::Null));
        }
        match answer.as_reference() {
            Some(cells) => self.with_access(|mut access| self.acquire(&mut access, cells, super::RangeAxis::Cells)),
            None => calc_object_model::profile::worksheet_function::from_calc(&answer),
        }
        .map(Some)
    }
    fn addin_argument(&self, value: &AutoValue) -> Result<CalcValue, AutoError> {
        match value {
            AutoValue::Object(ObjectRef { key: ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. }, .. }) => {
                self.with_access(|mut access| self.resolve(&mut access, held)).map(CalcValue::reference)
            }
            _ => calc_object_model::profile::worksheet_function::to_calc(value),
        }
    }
    /// Add this workbook to the application's open workbooks (once). The first one open is active.
    pub fn register(self: &Rc<Self>) {
        self.register_with(None, false, false);
    }
    /// Give this registered workbook a runner that does not own its session: it answers while the
    /// session is lent to the workbook's own macro (`Application.Run` back into the running workbook).
    pub fn set_lent_runner(self: &Rc<Self>, runner: Rc<dyn BookRunner>) {
        self.register_with(Some(runner), false, false);
    }
    /// Register with the loan of its own session, so other workbooks can run it. `activate` makes
    /// it the active workbook, as opening or adding one does.
    pub fn register_owned(self: &Rc<Self>, runner: Rc<dyn BookRunner>, activate: bool) {
        self.register_with(Some(runner), activate, true);
    }
    fn register_with(
        self: &Rc<Self>,
        runner: Option<Rc<dyn BookRunner>>,
        activate: bool,
        owned: bool,
    ) {
        let runtime = self.runtime();
        let handle: Rc<dyn crate::runtime::BookHandle> = self.clone();
        runtime.attach_book(&handle, runner, activate, owned);
    }
    /// The open workbooks in opening order, with this one when it was never registered.
    pub(super) fn open_books(&self) -> Result<Vec<Listed>, AutoError> {
        let meta = self.metadata().ok();
        let mut listed: Vec<Listed> = self.runtime().with_books(|books| {
            books
                .borrow()
                .entries
                .iter()
                .filter_map(|e| {
                    let automation = e.automation.upgrade()?;
                    let id = automation.book_identity().ok()?;
                    let full_name = automation.book_full_name().ok()?;
                    Some(Listed {
                        id,
                        automation: Some(automation),
                        owned: e.owned,
                        is_addin: self.runtime().is_addin(id),
                        full_name,
                        runner: e.runner.clone(),
                    })
                })
                .collect()
        });
        let closed = |id: &u64| self.runtime().with_books(|books| books.borrow().closed.contains(id));
        if let Some(meta) = meta.filter(|meta| !listed.iter().any(|b| b.id == meta.workbook) && !closed(&meta.workbook)) {
            listed.push(Listed {
                id: meta.workbook,
                automation: None,
                owned: false,
                is_addin: self.runtime().is_addin(meta.workbook),
                full_name: self.book_full_name(&meta),
                runner: None,
            });
        }
        Ok(listed)
    }
    /// This workbook's identity in the application.
    pub fn workbook_identity(&self) -> Result<u64, AutoError> {
        Ok(self.metadata()?.workbook)
    }
    /// Where `Application.Run "Book!Name"` goes: this workbook, another open one, or none.
    pub fn locate_book(&self, name: &str) -> Result<BookTarget, AutoError> {
        if self.matches_workbook_name(name)? {
            return Ok(BookTarget::This);
        }
        Ok(self
            .open_books()?
            .into_iter()
            .find(|book| {
                calc_value::workbook_names_equal(&book.full_name, name)
                    || calc_value::workbook_names_equal(book_name(&book.full_name), name)
            })
            .map_or(BookTarget::Closed, |book| BookTarget::Other(book.runner)))
    }
    /// The runners of the other open workbooks, in `Workbooks` order.
    pub fn other_runners(&self) -> Result<Vec<Rc<dyn BookRunner>>, AutoError> {
        let own = self.metadata()?.workbook;
        Ok(self
            .open_books()?
            .into_iter()
            .filter(|b| b.id != own)
            .filter_map(|b| b.runner)
            .collect())
    }
    pub(super) fn register_books(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "OnKey", InvokeKind::Method, Self::on_key);
        for (owner, members) in [
            ("Application", &["OnCalculate", "OnSheetActivate", "OnSheetDeactivate", "OnEntry", "OnDoubleClick"][..]),
            ("Workbook", &["OnSheetActivate", "OnSheetDeactivate"]),
            ("Worksheet", &["OnCalculate", "OnSheetActivate", "OnSheetDeactivate", "OnEntry", "OnDoubleClick"]),
        ] {
            for member in members {
                handlers.on(owner, member, InvokeKind::Get, Self::on_moment);
                handlers.on(owner, member, InvokeKind::Put, Self::on_moment);
            }
        }
        handlers.on("Application", "OnTime", InvokeKind::Method, Self::schedule_macro);
        handlers.on("Application", "Wait", InvokeKind::Method, Self::wait);
        handlers.on("Application", "OnUndo", InvokeKind::Method, Self::on_undo);
        handlers.on(
            "Application",
            "ActiveWorkbook",
            InvokeKind::Get,
            Self::active_workbook,
        );
        handlers.on("Workbooks", "Count", InvokeKind::Get, Self::books_count);
        handlers.on("Workbooks", "Item", InvokeKind::Get, Self::books_item);
        handlers.on("Workbooks", "_Default", InvokeKind::Get, Self::books_item);
        handlers.on("Workbooks", "Add", InvokeKind::Method, |m, t, c| m.switching(true, || m.books_add(t, c)));
        handlers.on("Workbooks", "Open", InvokeKind::Method, |m, t, c| m.switching(true, || m.books_open(t, c)));
        handlers.on("Workbooks", "OpenText", InvokeKind::Method, |m, t, c| m.switching(true, || m.books_open_text(t, c)));
        handlers.on(
            "Workbook",
            "Activate",
            InvokeKind::Method,
            Self::workbook_activate,
        );
        handlers.on(
            "Workbook",
            "ReadOnly",
            InvokeKind::Get,
            Self::workbook_read_only,
        );
        handlers.on("Workbooks", "Close", InvokeKind::Method, Self::books_close);
        handlers.on("Workbook", "IsAddin", InvokeKind::Get, Self::workbook_is_addin);
        handlers.on("Workbook", "IsAddin", InvokeKind::Put, Self::workbook_set_is_addin);
        handlers.on("Workbook", "IsInplace", InvokeKind::Get, Self::workbook_is_inplace);
        handlers.on("Application", "MacroOptions", InvokeKind::Method, Self::macro_options);
        handlers.on("Application", "_MacroOptions", InvokeKind::Method, Self::macro_options);
        handlers.on(
            "Workbook",
            "Close",
            InvokeKind::Method,
            Self::workbook_close_own,
        );
    }
    fn book_object(id: u64) -> AutoValue {
        AutoValue::Object(object("Workbook", ObjectKey::Workbook(id)))
    }
    fn macro_options(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        const OWNER: &str = "dc-oxh8w.41";
        let invalid = || {
            AutoError::excel(
                1004,
                "Unable to get the MacroOptions property of the Application class",
            )
        };
        let (runner, request) = self.with_app_target(target, |meta| {
            if call.args.len() > call.member.params.len() {
                return Err(geometry::bad_count());
            }
            let Some(name) = call.arg(0).as_text() else {
                return Err(AutoError::not_modelled("Application.MacroOptions Macro argument", OWNER));
            };
            if matches!(call.arg(1), AutoValue::Text(text) if text.utf16_code_units().len() > 255) {
                return Err(invalid());
            }
            let category = match call.arg(6) {
                AutoValue::I2(value) => Some(i32::from(*value)),
                AutoValue::I4(value) => Some(*value),
                _ => None,
            };
            if category.is_some_and(|value| value > 32) {
                return Err(invalid());
            }
            let books = self.open_books()?;
            let (book, request) = match name.rsplit_once('!') {
                Some((qualifier, request)) => {
                    let qualifier = qualifier.trim();
                    let qualifier = qualifier
                        .strip_prefix('\'')
                        .and_then(|quoted| quoted.strip_suffix('\''))
                        .unwrap_or(qualifier)
                        .replace("''", "'");
                    let book = books.iter().find(|b| {
                        calc_value::workbook_names_equal(&b.full_name, &qualifier)
                            || calc_value::workbook_names_equal(book_name(&b.full_name), &qualifier)
                    });
                    (book, request)
                }
                None => {
                    let active = self.active_book_id(meta.ok_or_else(invalid)?.workbook)?;
                    (books.iter().find(|book| book.id == active), name.as_str())
                }
            };
            let book = book.ok_or_else(invalid)?;
            let request = request.trim().trim_matches('\'');
            let runner = book.runner.as_ref().filter(|runner| runner.knows(request)).ok_or_else(invalid)?;
            Ok((runner.clone(), request.to_owned()))
        })?;
        let AutoValue::Array(array) = call.arg(10) else {
            return Err(AutoError::not_modelled("Application.MacroOptions metadata update", OWNER));
        };
        if (1..10).any(|i| !matches!(i, 2 | 3) && !call.arg(i).is_missing()) {
            return Err(AutoError::not_modelled("Application.MacroOptions metadata update", OWNER));
        }
        let invalid_help = || AutoError::not_modelled("Application.MacroOptions ArgumentDescriptions", OWNER);
        if !matches!(array.shape, calc_object_model::AutoArrayShape::Vector { .. })
            || array.values.is_empty() || array.values.len() > 60
        {
            return Err(invalid_help());
        }
        let arguments = array.values.iter().map(|value| match value {
            AutoValue::Text(text) if text.utf16_code_units().len() <= 255 => Ok(text.clone()),
            _ => Err(invalid_help()),
        }).collect::<Result<Vec<_>, _>>()?;
        runner.set_vba_argument_help(&request, arguments)
    }

    /// Commit the help through this workbook's loan and authored revision.
    pub fn set_vba_argument_help(&self, procedure: String, arguments: Vec<calc_value::ExcelText>) -> Reply {
        self.with_write(|session| {
            let receipt = session.dispatch_from(crate::CommandIngress::Automation, crate::SkinIntent::Edit {
                edits: vec![crate::CellEdit::VbaArgumentHelp {
                    procedure: procedure.clone(),
                    arguments: arguments.clone(),
                }],
            });
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(format!("Application.MacroOptions: {error:?}"), "dc-oxh8w.41"));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn active_visible_book(&self, fallback: u64) -> Result<Option<u64>, AutoError> {
        let books = self.open_books()?;
        let runtime = self.runtime();
        let active = runtime.with_books(|books| books.borrow().active);
        Ok(books
            .iter()
            .find(|b| {
                b.id == active
                    && !b.is_addin
                    && (b.id == fallback
                        || b.owned
                        || b.automation.as_ref().is_some_and(|a| a.is_lent()))
            })
            .map(|b| b.id)
            .or_else(|| (!runtime.is_addin(fallback)).then_some(fallback)))
    }
    pub(super) fn active_book_id(&self, fallback: u64) -> Result<u64, AutoError> {
        self.active_visible_book(fallback)?
            .ok_or_else(|| AutoError::excel(91, "There is no active workbook"))
    }
    fn active_workbook(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(self.active_visible_book(meta.workbook)?.map_or(AutoValue::Empty, Self::book_object))
        })
    }
    fn books_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| {
            no_args(call)?;
            Ok(AutoValue::I4(self.open_books()?.iter().filter(|book| !book.is_addin).count() as i32))
        })
    }
    fn books_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            let books = self.open_books()?;
            let found = match call.arg(0) {
                AutoValue::Text(text) => {
                    let wanted = text.to_string_lossy();
                    let named: Vec<_> = books.iter().filter(|b| wanted.eq_ignore_ascii_case(book_name(&b.full_name))).collect();
                    let whole = books.iter().find(|b| wanted.eq_ignore_ascii_case(&b.full_name));
                    // Excel never has two of one name open. A program that opens files of several folders can.
                    if whole.is_none() && named.len() > 1 {
                        return Err(AutoError::excel(
                            1004,
                            format!("{} open workbooks have the name {wanted}. Give the whole path of the one you mean", named.len()),
                        ));
                    }
                    whole.or(named.first().copied())
                }
                AutoValue::I2(n) => index_book(&books, f64::from(*n)),
                AutoValue::I4(n) => index_book(&books, f64::from(*n)),
                AutoValue::R4(n) => index_book(&books, f64::from(*n)),
                AutoValue::R8(n) => index_book(&books, *n),
                _ => None,
            };
            found
                .map(|b| Self::book_object(b.id))
                .ok_or(AutoError::Status(0x8002_000Bu32 as i32))
        })
    }
    pub(super) fn factory(&self) -> Result<Rc<dyn BookFactory>, AutoError> {
        self.runtime()
            .with_books(|books| books.borrow().factory.clone())
            .ok_or_else(|| {
                AutoError::not_modelled(
                    "Workbooks.Add and Workbooks.Open without a workbook factory",
                    "dc-oxh8w.75",
                )
            })
    }
    /// `path` in full, as the calling macro's own files name it.
    pub(super) fn full_path(&self, path: &str) -> String {
        self.host.workbook_files().map_or_else(|| path.to_owned(), |files| files.full_path(path))
    }
    pub(super) fn read_file(&self, path: &str) -> Option<Result<Vec<u8>, AutoError>> {
        self.host.workbook_files()?.read(path)
    }
    /// `Workbooks.Add`. Without a template the workbook has as many sheets as `Application.SheetsInNewWorkbook` says.
    fn books_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let made = self.new_book(target, call)?;
        let wanted = self.invoke_named(&self.application(), "SheetsInNewWorkbook", InvokeKind::Get, &[])?;
        let (AutoValue::Object(book), AutoValue::Missing, AutoValue::I4(count @ 2..)) = (&made, call.arg(0), wanted) else {
            return Ok(made);
        };
        // They are part of the new workbook, so no event tells of them.
        let events = self.runtime().app.enable_events.replace(false);
        let object = |target: &ObjectRef, member: &str, args: &[AutoValue]| match self.invoke_named(target, member, InvokeKind::Get, args)? {
            AutoValue::Object(object) => Ok(object),
            _ => Err(geometry::type_mismatch()),
        };
        let filled = object(book, "Worksheets", &[]).and_then(|sheets| {
            let first = object(&sheets, "Item", &[AutoValue::I4(1)])?;
            let after = AutoValue::Object(first.clone());
            self.invoke_named(&sheets, "Add", InvokeKind::Method, &[AutoValue::Missing, after, AutoValue::I4(count - 1)])?;
            self.invoke_named(&first, "Activate", InvokeKind::Method, &[])
        });
        self.runtime().app.enable_events.set(events);
        filled.map(|_| made)
    }

    fn new_book(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| {
            if call.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            // Template: the default worksheet workbook (xlWBATWorksheet = -4167), or a template file.
            let factory = self.factory()?;
            let id = match call.arg(0) {
                AutoValue::Missing => self.make_workbook(|| factory.add())?,
                AutoValue::Text(path) => {
                    let path = self.full_path(&path.to_string_lossy());
                    let id = self.make_workbook(|| factory.add_from(&path, &|path| self.read_file(path)))?;
                    self.made_from(id, path);
                    id
                }
                other => match template_kind(other) {
                    // 1 is the number of a worksheet from before these names; the usual macro for a range in a mail has it.
                    Some(-4167 | 1) => self.make_workbook(|| factory.add_worksheet())?,
                    Some(-4109 | 3 | 4) => {
                        return Err(AutoError::not_modelled(
                            "Workbooks.Add of a chart or macro-sheet workbook",
                            "dc-oxh8w.75",
                        ));
                    }
                    _ => {
                        return Err(AutoError::excel(
                            1004,
                            "Workbooks.Add: Template must be a file name or an XlWBATemplate",
                        ));
                    }
                },
            };
            Ok(Self::book_object(id))
        })
    }
    fn books_open(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| {
            if call.args.is_empty() || call.args.len() > 15 {
                return Err(geometry::bad_count());
            }
            let AutoValue::Text(path) = call.arg(0) else {
                return Err(AutoError::excel(
                    1004,
                    "Workbooks.Open: the file name must be text",
                ));
            };
            let (read_only, password) = open_options(call)?;
            let factory = self.factory()?;
            if let Some(id) = factory.goes_on_with() {
                return Ok(Self::book_object(id));
            }
            let before = self.runtime().active_workbook();
            let path = self.full_path(&path.to_string_lossy());
            let place = self.host.workbook_files().map(|files| files.program_path(path.clone()));
            let id = self.make_workbook(|| {
                factory.open(&path, place.as_deref(), &|path| self.read_file(path), read_only, password.as_deref())
            })?;
            if matches!(call.arg(12), AutoValue::Bool(true)) {
                self.runtime().app.recent_files.borrow_mut().add(&path);
            }
            self.opened_from(id, path);
            set_book_read_only(id, read_only);
            if factory.runs_unguarded(id) {
                self.open_referred(id);
            }
            if let Told::Later(error) = factory.tell_opened(id) {
                self.runtime().opening.borrow_mut().push((id, before));
                return Err(error);
            }
            Ok(Self::book_object(id))
        })
    }
    /// `Workbooks.OpenText` of a delimited file.
    fn books_open_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| {
            let AutoValue::Text(path) = call.arg(0) else { return Err(geometry::type_mismatch()) };
            let layout = text_layout(call)?;
            let factory = self.factory()?;
            let path = self.full_path(&path.to_string_lossy());
            let id = self.make_workbook(|| {
                factory.open_text(&path, &|path| self.read_file(path), &layout)
            })?;
            self.opened_from(id, path);
            set_book_read_only(id, false);
            factory.tell_opened(id);
            Ok(AutoValue::Empty)
        })
    }
    /// Makes a workbook. Its formulas reach no further than those of the workbook this macro works in, until the program
    /// gives it a level of its own.
    fn make_workbook(&self, make: impl FnOnce() -> Result<u64, AutoError>) -> Result<u64, AutoError> {
        let reach = self.with_access(|access| match access {
            Access::Session(session, _) => Ok(session.formula_policy()),
            Access::Invocation(_) => Err(busy()),
        });
        let reach = reach.unwrap_or_else(|_| crate::FormulaPolicy::guarded());
        let id = with_opener_events(&self.runtime(), make)?;
        if let Some(session) = self.runtime().session_of(id)
            && let Ok(mut session) = session.try_borrow_mut()
            && reach.level() < session.formula_policy().level()
        {
            // The level alone: what was allowed to the other workbook was not allowed to this one.
            session.set_formula_policy(crate::FormulaPolicy::from_level(reach.level()));
        }
        Ok(id)
    }
    /// Workbook `id` is the file that this macro names `path`: it is saved there, and has the file's own macro security.
    fn opened_from(&self, id: u64, path: String) {
        if let Some(files) = self.host.workbook_files()
            && let Some(session) = self.runtime().session_of(id)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            let macro_enabled = session.host().model().definitions().macro_enabled();
            session.set_file_identity(path.rsplit(['/', '\\']).next().unwrap_or(&path), macro_enabled);
            session.set_file_location(files.program_path(path));
        }
    }
    /// The new workbook `id` was made from the file that this macro names `path`, and may do what that file may.
    fn made_from(&self, id: u64, path: String) {
        if let Some(files) = self.host.workbook_files()
            && let Some(session) = self.runtime().session_of(id)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            session.set_template_location(files.program_path(path));
        }
    }
    pub(super) fn make_active(&self, id: u64) {
        self.runtime().activate_workbook(id);
    }

    /// Runs `change`, which may make another workbook the active one, and then tells the one left and the one
    /// entered. `told`: the workbook it opened has raised its own events already.
    pub(super) fn switching(&self, told: bool, change: impl FnOnce() -> Reply) -> Reply {
        let runtime = self.runtime();
        let mut before = runtime.active_workbook();
        let reply = change()?;
        // `Workbooks.Open` that waited for the workbook's macros: the switch began before them.
        if let AutoValue::Object(book) = &reply
            && let ObjectKey::Workbook(id) = &book.key
        {
            let mut opening = runtime.opening.borrow_mut();
            if let Some(at) = opening.iter().rposition(|(opened, _)| opened == id) {
                before = opening.remove(at).1;
            }
        }
        runtime.tell_switched(before, told);
        Ok(reply)
    }
    /// `Workbook.Close` of the workbook the call comes from. For an add-in or an outside program it closes at once, or after
    /// the event that it is being told of ([`Self::close_when_free`]). For a
    /// macro it is the one running: Excel stops the macro there. Here the macro goes on, and the
    /// workbook closes after it, with its `Workbook_BeforeClose`.
    fn workbook_close_own(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if self.program_files().is_some() {
            let own = self.metadata()?.workbook;
            if let Some(book) = self.open_books()?.into_iter().find(|book| book.id == own) {
                return self.close_book(&book, call);
            }
        }
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        let id = self.metadata()?.workbook;
        let (save, filename) = close_arguments(call)?;
        let runtime = self.runtime();
        let mut ask = save.is_none() && runtime.display_alerts();
        if save == Some(true) {
            let (saved, own) = self.with_access(|access| {
                let super::Access::Session(session, _) = access else { return Err(busy()) };
                Ok((session.is_saved(), session.file_full_name().to_owned()))
            })?;
            match filename.filter(|name| !name.is_empty()) {
                Some(name) if !name.eq_ignore_ascii_case(&own) => {
                    self.invoke_named(target, "SaveAs", InvokeKind::Method, &[AutoValue::text(&name)])?;
                }
                _ if saved => {}
                // Excel shows its Save As window. The program asks the same after the macro.
                _ if book_path(&own).is_empty() || runtime.is_read_only(id) => ask = true,
                _ => {
                    self.invoke_named(target, "Save", InvokeKind::Method, &[])?;
                }
            }
        }
        self.close_this_after_macro(ask)
    }
    /// Asks the program to close the workbook of the running macro when the macro has ended.
    fn close_this_after_macro(&self, ask: bool) -> Reply {
        // The program knows its open files by this number.
        let shown = self.with_access(|access| match access {
            super::Access::Session(session, _) => Ok(session.host().skin_stamp().workbook.0),
            _ => Err(busy()),
        })?;
        self.host.close_after_macro(shown, ask)?;
        Ok(AutoValue::Empty)
    }
    /// `Workbook.ReadOnly`: whether the workbook was opened read-only.
    fn workbook_read_only(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Bool(self.runtime().with_books(|books| {
                books.borrow().read_only.contains(&meta.workbook)
            })))
        })
    }
    fn workbook_is_addin(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Bool(self.runtime().is_addin(meta.workbook)))
        })
    }
    fn workbook_set_is_addin(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| self.put_is_addin(meta.workbook, call))
    }
    fn put_is_addin(&self, workbook: u64, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let AutoValue::Bool(hidden) = call.arg(0) else {
            return Err(geometry::type_mismatch());
        };
        self.runtime().set_is_addin(workbook, *hidden);
        Ok(AutoValue::Empty)
    }
    fn workbook_is_inplace(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, _| {
            no_args(call)?;
            // CalcHost opens its workbooks in their own sessions. It does not host in-place OLE editing.
            Ok(AutoValue::Bool(false))
        })
    }
    pub(super) fn workbook_activate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.switching(false, || {
            self.with_target(target, |_, meta| {
                no_args(call)?;
                self.make_active(meta.workbook);
                Ok(AutoValue::Empty)
            })
        })
    }
    /// Whether this workbook owns the tracked range `reference`.
    pub(super) fn owns_range(&self, reference: &StoredReference) -> bool {
        self.lease_owner
            .get()
            .is_some_and(|owner| self.runtime().leases.borrow().contains_key(&(owner, reference.clone())))
    }
    /// Route a call to another open workbook `id`.
    fn call_book(
        &self,
        books: &[Listed],
        id: u64,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Option<Reply> {
        let book = books.iter().find(|b| b.id == id)?;
        if let Some(automation) = book.automation.as_ref().filter(|a| a.is_lent()) {
            return Some(automation.invoke_in(target, call));
        }
        if let Some(runner) = &book.runner {
            return Some(self.runtime().guarded_code().hand_on(|| runner.invoke(target, call)));
        }
        Some(Err(AutoError::not_modelled(
            format!(
                "{} of another open workbook without a session",
                call.label()
            ),
            "dc-oxh8w.75",
        )))
    }
    /// If another open workbook is currently active, forward an `Application.*` call to it.
    pub(super) fn active_book_call(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let books = self.open_books().ok()?;
        let own = self.metadata().ok()?.workbook;
        let active = self.active_book_id(own).ok()?;
        if active == own {
            return None;
        }
        self.call_book(&books, active, target, call)
    }
    /// `CommandBarControl.Execute`: run its macro now, on or hidden. A control without a macro does nothing.
    pub(super) fn execute_command_bar_control(&self, control: &ObjectRef) -> Reply {
        let runtime = self.runtime();
        let action = runtime.command_bars.macro_of(control)?;
        let ObjectKey::Host(token) = control.key else { return Err(AutoError::Disconnected) };
        // A box tells only of what a person chooses in it.
        let button = Descriptor::get().ty(control.interface).name == "_CommandBarButton";
        if button && runtime.tell_bar_press(token, action.is_some()) {
            return Ok(AutoValue::Empty);
        }
        let Some((token, owner, procedure)) = action else { return Ok(AutoValue::Empty) };
        let before = runtime.command_bars.action_control();
        runtime.command_bars.set_action_control(Some(token));
        let ran = if owner == NO_WORKBOOK || owner == self.workbook_identity()? {
            let application = self.application();
            self.invoke_named(&application, "Run", InvokeKind::Method, &[AutoValue::text(&procedure)])
        } else {
            let runner = runtime.macro_runner(owner).ok_or(AutoError::Disconnected)?;
            runner.run(&procedure, &procedure, &[])
        };
        runtime.command_bars.set_action_control(before);
        ran.map(|_| AutoValue::Empty)
    }

    /// The open workbook that the address `text` names.
    pub(super) fn book_named_in(&self, text: &str) -> Option<u64> {
        let (name, _) = super::book_in_address(text)?;
        let books = self.open_books().ok()?;
        books.iter().find(|book| calc_value::workbook_names_equal(super::book_name(&book.full_name), &name)).map(|book| book.id)
    }
    /// Forward `call` to the open workbook `book`. `None` when that is this one.
    pub(super) fn call_other_book(&self, book: u64, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let own = self.metadata().ok()?.workbook;
        if book == own {
            return None;
        }
        self.call_book(&self.open_books().ok()?, book, target, call)
    }
    /// If `reference` is held by another open workbook, forward `call` to that workbook.
    pub(super) fn range_book_call(
        &self,
        reference: &StoredReference,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Option<Reply> {
        let books = self.open_books().ok()?;
        let id = self.range_holder(reference, &books)?;
        self.call_book(&books, id, target, call)
    }
    /// The workbook other than this one that holds the tracked range `reference`.
    fn range_holder(&self, reference: &StoredReference, books: &[Listed]) -> Option<u64> {
        if self.owns_range(reference) {
            return None;
        }
        let runtime = self.runtime();
        let leases = runtime.leases.borrow();
        let own = self.metadata().ok()?.workbook;
        books
            .iter()
            .filter(|b| b.id != own)
            .find(|b| {
                leases.contains_key(&(b.id, reference.clone()))
            })
            .map(|b| b.id)
    }
    /// The other open workbook that owns `target`'s object, if it is not this one's.
    fn foreign_owner(&self, target: &ObjectRef, books: &[Listed]) -> Option<u64> {
        match book_of(target) {
            // A scope that has no workbook owns none.
            BookOf::Id(id) => (Some(id) != self.metadata().ok().map(|meta| meta.workbook)).then_some(id),
            BookOf::Range(reference) => self.range_holder(reference, books),
            BookOf::Application => None,
        }
    }
    /// `released` of an object another open workbook holds goes to that workbook.
    pub(super) fn foreign_release(&self, target: &ObjectRef) -> bool {
        let Ok(books) = self.open_books() else {
            return false;
        };
        let Some(id) = self.foreign_owner(target, &books) else {
            return false;
        };
        match books
            .iter()
            .find(|b| b.id == id)
            .and_then(|b| b.automation.as_ref())
        {
            Some(holder) => {
                holder.release_held(target);
                true
            }
            None => false,
        }
    }
    /// A call whose target belongs to another open workbook goes to that workbook's own session:
    /// the loan it already holds while its macro runs, or the runner its application-owned session answers.
    /// `None` when the target is this workbook's.
    pub(super) fn foreign_call(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let books = self.open_books().ok()?;
        let id = self.foreign_owner(target, &books)?;
        let book = books.into_iter().find(|b| b.id == id)?;
        if matches!(target.key, ObjectKey::Workbook(_)) {
            // These properties belong to the workbook registry. In a UDF, the
            // consumer workbook can already be borrowed by its calculation.
            let identity = match call.member.name.as_str() {
                "Name" => Some(AutoValue::text(book_name(&book.full_name))),
                "FullName" => Some(AutoValue::text(&book.full_name)),
                "Path" => Some(AutoValue::text(book_path(&book.full_name))),
                "IsAddin" if call.member.invoke == InvokeKind::Put => return Some(self.put_is_addin(id, call)),
                "IsAddin" => Some(AutoValue::Bool(book.is_addin)),
                "Close" => return Some(self.close_book(&book, call)),
                "Save" | "SaveAs" | "SaveCopyAs" => {
                    if let Some(files) = self.program_files() {
                        return Some(self.foreign_file(files, &book, call));
                    }
                    None
                }
                _ => None,
            };
            if let Some(value) = identity {
                return Some(no_args(call).map(|()| value));
            }
        }
        // The last window takes its workbook along, which closes from outside its own session.
        if let ObjectKey::BookWindow { workbook, number } = target.key
            && call.member.name == "Close"
            && self.runtime().windows.is_last(crate::runtime::window_table::WindowId { workbook, number })
        {
            return Some(self.close_book(&book, call).map(|_| AutoValue::Bool(true)));
        }
        if let Some(automation) = book.automation.as_ref().filter(|a| a.is_lent()) {
            return Some(automation.invoke_in(target, call));
        }
        if let Some(runner) = &book.runner {
            return Some(self.runtime().guarded_code().hand_on(|| runner.invoke(target, call)));
        }
        if matches!(target.key, ObjectKey::Workbook(_)) && call.member.name == "Activate" {
            Some(self.switching(false, || {
                no_args(call)?;
                self.make_active(id);
                Ok(AutoValue::Empty)
            }))
        } else {
            Some(Err(AutoError::not_modelled(
                format!(
                    "{} of another open workbook without a session",
                    call.label()
                ),
                "dc-oxh8w.75",
            )))
        }
    }
    /// `Workbook.Close(SaveChanges, Filename, RouteWorkbook)` of another open workbook.
    fn close_book(&self, book: &Listed, call: &Call<'_>) -> Reply {
        let (save, filename) = close_arguments(call)?;
        let runner = book.runner.as_ref().filter(|_| book.owned).ok_or_else(|| {
            AutoError::not_modelled(
                "Workbook.Close of a workbook the host opened",
                "dc-oxh8w.75",
            )
        })?;
        let runtime = self.runtime();
        let in_use = || runtime.session_of(book.id).is_some_and(|session| session.try_borrow_mut().is_err());
        if self.program_files().is_some() && in_use() {
            return self.close_when_free(book, save, filename);
        }
        if self.code_is_referred_to(book.id, super::book_name(&book.full_name)) {
            return Err(AutoError::excel(1004, "This workbook is currently referenced by another workbook and cannot be closed."));
        }
        let prior_f12 = runtime.app.shortcut_bindings.borrow().get(F12).cloned()
            .filter(|(workbook, procedure)| *workbook == book.id && !procedure.is_empty());
        // A new workbook that counts as saved has nothing to ask about (Excel 16.0.20729).
        let named = !book_path(&book.full_name).is_empty() || has_file_extension(&book.full_name);
        let settled = save == Some(true) && filename.is_none() && !named
            && matches!(self.invoke_named(&object("Workbook", ObjectKey::Workbook(book.id)), "Saved", InvokeKind::Get, &[]), Ok(AutoValue::Bool(true)));
        let closed = if save == Some(true) && !settled {
            let read_only = self.runtime().with_books(|books| books.borrow().read_only.contains(&book.id));
            let file_backed = !book_path(&book.full_name).is_empty() || has_file_extension(&book.full_name);
            let filename = filename.as_deref().filter(|f| !f.is_empty());
            let destination = if read_only && filename.is_none_or(|dest| dest.eq_ignore_ascii_case(&book.full_name)) {
                Err(AutoError::not_modelled(
                    "Workbook.Close SaveChanges True on a read-only workbook (Save As dialog)",
                    "dc-oxh8w.75",
                ))
            } else if filename.is_none() && !file_backed {
                Err(AutoError::not_modelled(
                    "Workbook.Close SaveChanges True on an unsaved workbook (Save As dialog)",
                    "dc-oxh8w.75",
                ))
            } else {
                Ok(filename.unwrap_or(&book.full_name))
            };
            match self.program_files() {
                Some(files) => {
                    let destination = destination?;
                    let closed = runner.close()?;
                    if closed {
                        self.save_closing(files, book, destination, file_backed, call)?;
                    }
                    closed
                }
                None => runner.close_saving(destination, file_backed)?,
            }
        } else {
            // Without SaveChanges Excel asks about unsaved changes; DNA Calc's macro host never asks, so the
            // changes are dropped (as with DisplayAlerts off).
            runner.close()?
        };
        if !closed {
            return Ok(AutoValue::Empty);
        }
        // Excel retains this callback after a macro closes its workbook, even when
        // BeforeClose tried to restore F12. The next press requires reopening the file.
        if let Some(binding) = prior_f12
            && let std::collections::btree_map::Entry::Vacant(entry) =
                runtime.app.shortcut_bindings.borrow_mut().entry(F12.into())
        {
            entry.insert(binding);
            runtime.note_shortcuts_changed();
        }
        if runtime.workbook_is_active(book.id) {
            runtime.tell_workbook_switch(book.id, false, false);
            self.unregister(book.id);
            if let Some(next) = runtime.active_workbook() {
                runtime.tell_workbook_switch(next, true, false);
            }
        } else {
            self.unregister(book.id);
        }
        Ok(AutoValue::Empty)
    }
    /// An add-in or another program closes a workbook that is in use: DNA Calc is telling it of an event of that workbook,
    /// and the call came meanwhile, from the handler or from another thread. It is saved now, so that the caller finds
    /// the file or hears why not, and it closes when the event has ended.
    fn close_when_free(&self, book: &Listed, save: Option<bool>, filename: Option<String>) -> Reply {
        if !self.runtime().closes_for_programs_later() {
            return Err(AutoError::not_modelled("Workbook.Close of a workbook that is in use", "dc-oxh8w.75"));
        }
        let target = object("Workbook", ObjectKey::Workbook(book.id));
        if save == Some(true) {
            let other = filename.filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(&book.full_name));
            match other {
                Some(name) => {
                    self.invoke_named(&target, "SaveAs", InvokeKind::Method, &[AutoValue::text(&name)])?;
                }
                None if matches!(self.invoke_named(&target, "Saved", InvokeKind::Get, &[])?, AutoValue::Bool(true)) => {}
                None => {
                    self.invoke_named(&target, "Save", InvokeKind::Method, &[])?;
                }
            }
        }
        self.runtime().close_when_free(book.id);
        Ok(AutoValue::Empty)
    }
    /// Closes the workbooks that add-ins and other programs closed while they were in use, where that has ended: with
    /// their `Workbook_BeforeClose`, as at once. What could not be closed stays open, and why.
    pub fn close_for_programs(&self) -> Vec<AutoError> {
        let free = self.runtime().take_free_closes().into_iter();
        let open = free.filter(|id| self.runtime().session_of(*id).is_some());
        open.filter_map(|id| {
            let target = object("Workbook", ObjectKey::Workbook(id));
            self.invoke_named(&target, "Close", InvokeKind::Method, &[AutoValue::Bool(false)]).err()
        }).collect()
    }
    /// Writes a workbook that closes to `destination`, unless that is its own file and nothing changed.
    fn save_closing(
        &self, files: &dyn super::WorkbookFiles, book: &Listed, destination: &str, file_backed: bool, call: &Call<'_>,
    ) -> Result<(), AutoError> {
        let own = file_backed && destination.eq_ignore_ascii_case(&book.full_name);
        let session = self.runtime().session_of(book.id).ok_or(AutoError::Disconnected)?;
        if own && session.try_borrow().map_err(|_| busy())?.is_saved() {
            return Ok(());
        }
        let (name, args) = if own { ("Save", vec![]) } else { ("SaveAs", vec![AutoValue::text(destination)]) };
        let member = Descriptor::get().member(call.interface, name, InvokeKind::Method)
            .ok_or_else(|| AutoError::excel(438, "Object doesn't support this property or method"))?;
        self.foreign_file(files, book, &Call { interface: call.interface, member, args, lcid: call.lcid }).map(drop)
    }
    fn on_undo(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 2 {
            return Err(geometry::bad_count());
        }
        let label = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        let procedure = call.arg(1).as_text().ok_or_else(geometry::type_mismatch)?;
        let runtime = self.runtime();
        if runtime.app.invoking_undo.get() {
            return Ok(AutoValue::Empty);
        }
        self.with_write(|session| {
            let metadata = self.metadata()?;
            self.validate(target, &metadata)?;
            let other_books: Vec<_> = {
                let domain = runtime.calculation_domain();
                domain.workbook_ids()
                    .filter(|id| id.get() != metadata.workbook && !runtime.is_addin(id.get()))
                    .filter_map(|id| domain.shared(id))
                    .collect()
            };
            let mut other_sessions = other_books.iter()
                .map(|book| book.try_borrow_mut().map_err(|_| busy()))
                .collect::<Result<Vec<_>, _>>()?;
            session.discard_undo_history();
            for book in &mut other_sessions {
                book.discard_undo_history();
            }
            let undo = (!procedure.is_empty()).then(|| {
                let id = runtime.app.next_custom_undo.get();
                runtime.app.next_custom_undo.set(id.checked_add(1).expect("undo identity exhausted"));
                crate::runtime::app_state::UndoMacro {
                    id, owner: metadata.workbook, label: label.clone(), procedure: procedure.clone(),
                }
            });
            runtime.app.custom_undo.replace(undo);
            Ok(AutoValue::Empty)
        })
    }

    pub(super) fn unregister(&self, id: u64) {
        self.runtime().detach_workbook(id);
    }
    /// `Workbooks.Close`: closes every open workbook.
    fn books_close(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if self.program_files().is_some() {
            no_args(call)?;
            return self.books_close_by_program();
        }
        self.with_target(target, |_, _| {
            no_args(call)?;
            let books: Vec<_> = self.open_books()?.into_iter().filter(|book| !book.is_addin).collect();
            let own = self.metadata()?.workbook;
            if books.iter().any(|b| {
                b.id != own && (!b.owned || b.automation.as_ref().is_some_and(|a| a.is_lent()))
            }) {
                return Err(AutoError::not_modelled(
                    "Workbooks.Close including another workbook whose macro is running",
                    "dc-oxh8w.75",
                ));
            }
            for book in books.iter().filter(|book| book.id != own) {
                if book.runner.as_ref().ok_or_else(busy)?.close()? {
                    self.unregister(book.id);
                }
            }
            if books.iter().any(|book| book.id == own) {
                self.close_this_after_macro(self.runtime().display_alerts())?;
            }
            Ok(AutoValue::Empty)
        })
    }
}

impl WorkbookAutomation {
    /// `Workbooks.Close` of an add-in or another program: each workbook closes as with its own `Close`, this one last. One
    /// whose `Workbook_BeforeClose` cancels ends it, as in Excel.
    fn books_close_by_program(&self) -> Reply {
        let own = self.metadata().ok().map(|meta| meta.workbook);
        let mut books: Vec<_> = self.open_books()?.into_iter().filter(|book| !book.is_addin).collect();
        if books.iter().any(|book| !book.owned) {
            return Err(AutoError::not_modelled("Workbooks.Close with a workbook the host opened", "dc-oxh8w.75"));
        }
        books.sort_by_key(|book| Some(book.id) == own);
        let runtime = self.runtime();
        for book in books {
            self.invoke_named(&object("Workbook", ObjectKey::Workbook(book.id)), "Close", InvokeKind::Method, &[])?;
            if runtime.open_workbook_ids().contains(&book.id) && !runtime.closes_when_free(book.id) {
                break;
            }
        }
        Ok(AutoValue::Empty)
    }
}

/// SaveChanges and Filename of `Workbook.Close(SaveChanges, Filename, RouteWorkbook)`.
pub(super) fn close_arguments(call: &Call<'_>) -> Result<(Option<bool>, Option<String>), AutoError> {
    if call.args.len() > 3 {
        return Err(geometry::bad_count());
    }
    let flag = |index: usize| match call.arg(index) {
        AutoValue::Missing => Ok(None),
        value => geometry::boolean(value).map(Some).map_err(|_| AutoError::excel(
            1004,
            "Workbook.Close: SaveChanges and RouteWorkbook must be Boolean",
        )),
    };
    let save = flag(0)?;
    let filename = match call.arg(1) {
        AutoValue::Missing | AutoValue::Empty => None,
        AutoValue::Text(t) => Some(t.to_string_lossy()),
        _ => {
            return Err(AutoError::excel(
                1004,
                "Workbook.Close: Filename must be text",
            ));
        }
    };
    flag(2)?;
    Ok((save, filename))
}

/// Whose an object is.
pub(super) enum BookOf<'a> {
    Id(u64),
    /// Of the workbook that holds this tracked range.
    Range(&'a StoredReference),
    Application,
}

pub(super) fn book_of(target: &ObjectRef) -> BookOf<'_> {
    match &target.key {
        ObjectKey::Windows(0) => BookOf::Application,
        ObjectKey::Workbook(id)
        | ObjectKey::Sheets(id)
        | ObjectKey::Worksheets(id)
        | ObjectKey::Charts(id)
        | ObjectKey::DialogSheets(id)
        | ObjectKey::MacroSheets(id)
        | ObjectKey::Names(id)
        | ObjectKey::Styles(id)
        | ObjectKey::BookWindow { workbook: id, .. }
        | ObjectKey::Windows(id)
        | ObjectKey::SheetGroup { workbook: id, .. }
        | ObjectKey::PivotCache { workbook: id, .. }
        | ObjectKey::SheetNames { workbook: id, .. }
        | ObjectKey::BookPart { workbook: id, .. }
        | ObjectKey::Style { workbook: id, .. }
        | ObjectKey::StyleEdge { workbook: id, .. }
        | ObjectKey::Name { workbook: id, .. }
        | ObjectKey::Worksheet { workbook: id, .. }
        | ObjectKey::Report { workbook: id, .. } => BookOf::Id(*id),
        ObjectKey::Range(reference)
        | ObjectKey::RangeFormat(reference)
        | ObjectKey::ShownFormat(reference)
        | ObjectKey::RangeEdge { reference, .. }
        | ObjectKey::RangeView { reference, .. }
        | ObjectKey::Characters { reference, .. }
        | ObjectKey::Note { reference, .. }
        | ObjectKey::Areas(reference) => BookOf::Range(reference),
        _ => BookOf::Application,
    }
}

fn index_book(books: &[Listed], index: f64) -> Option<&Listed> {
    if index.fract() != 0. || index < 1. {
        return None;
    }
    books.iter().filter(|book| !book.is_addin).nth(index as usize - 1)
}

/// An `XlWBATemplate` argument of `Workbooks.Add` as its number.
fn template_kind(value: &AutoValue) -> Option<i32> {
    match value {
        AutoValue::I2(n) => Some(i32::from(*n)),
        AutoValue::I4(n) => Some(*n),
        AutoValue::R8(n) if n.fract() == 0. && n.abs() < 1e9 => Some(*n as i32),
        _ => None,
    }
}

/// The options of `Workbooks.Open` after FileName: UpdateLinks, ReadOnly, Format, Password,
/// WriteResPassword, IgnoreReadOnlyRecommended, Origin, Delimiter, Editable, Notify, Converter,
/// AddToMru, Local, CorruptLoad. A wrong type is run-time error 1004. The options that only matter
/// to a text file, a link prompt, a read-only recommendation or the recent-file list change nothing
/// for a workbook opened here; ReadOnly is kept (`Workbook.ReadOnly`); the others are refused (dc-oxh8w.75).
/// The arguments of `Workbooks.OpenText` after the file name.
fn text_layout(call: &Call<'_>) -> Result<crate::text_file::TextLayout, AutoError> {
    let unmodelled = |what: &str| AutoError::not_modelled(format!("Workbooks.OpenText {what}"), "dc-oxh8w.75");
    let given = |at: usize| Some(call.arg(at)).filter(|value| !matches!(value, AutoValue::Missing | AutoValue::Empty));
    let number = |at: usize| given(at).map(geometry::integer).transpose();
    let flag = |at: usize| given(at).map_or(Ok(false), geometry::boolean);
    if number(3)?.is_some_and(|kind| kind != 1) {
        return Err(unmodelled("DataType:=xlFixedWidth"));
    }
    // A layout, a decimal or a thousands separator of its own, and the user's regional settings.
    if (13..=15).any(|at| given(at).is_some()) || flag(17)? {
        return Err(unmodelled("with its own separators or Local:=True"));
    }
    let mut delimiters: Vec<char> = Vec::new();
    for (at, delimiter) in [(6, '\t'), (7, ';'), (8, ','), (9, ' ')] {
        if flag(at)? {
            delimiters.push(delimiter);
        }
    }
    if flag(10)? {
        // Only the first character of OtherChar counts.
        let Some(AutoValue::Text(other)) = given(11) else { return Err(geometry::type_mismatch()) };
        delimiters.extend(other.to_string_lossy().chars().next());
    }
    let qualifier = match number(4)? {
        None | Some(1) => Some('"'),
        Some(2) => Some('\''),
        Some(-4142) => None,
        Some(_) => return Err(geometry::type_mismatch()),
    };
    let page = match number(1)? {
        None | Some(2) => None,
        Some(1 | 3) => return Err(unmodelled("Origin:=xlMacintosh or xlMSDOS")),
        page => page,
    };
    let start_row = number(2)?.unwrap_or(1);
    let (mut text_columns, mut date_columns, mut skipped_columns) = (Vec::new(), Vec::new(), Vec::new());
    for (column, kind) in given(12).map(field_info).transpose()?.unwrap_or_default() {
        match kind {
            1 => {}
            2 => text_columns.push(column),
            // xlMDYFormat, xlDMYFormat, xlYMDFormat, xlMYDFormat, xlDYMFormat, xlYDMFormat.
            3 => date_columns.push((column, ['M', 'D', 'Y'])),
            4 => date_columns.push((column, ['D', 'M', 'Y'])),
            5 => date_columns.push((column, ['Y', 'M', 'D'])),
            6 => date_columns.push((column, ['M', 'Y', 'D'])),
            7 => date_columns.push((column, ['D', 'Y', 'M'])),
            8 => date_columns.push((column, ['Y', 'D', 'M'])),
            9 => skipped_columns.push(column),
            _ => return Err(unmodelled("FieldInfo with a Taiwanese date")),
        }
    }
    Ok(crate::text_file::TextLayout {
        fields: calc_func::TextFields { delimiters, consecutive: flag(5)?, qualifier },
        page,
        start_row: usize::try_from(start_row).ok().filter(|row| *row > 0)
            .ok_or_else(|| AutoError::excel(1004, "Method 'OpenText' of object 'Workbooks' failed"))?,
        text_columns,
        date_columns,
        skipped_columns,
        starts: Vec::new(),
        trailing_minus: false,
        separators: None,
    })
}

/// `FieldInfo`: an array of pairs of a column, from 1, and its `XlColumnDataType`.
fn field_info(value: &AutoValue) -> Result<Vec<(usize, i64)>, AutoError> {
    fn numbers_of(value: &AutoValue, into: &mut Vec<i64>) -> Result<(), AutoError> {
        match value {
            AutoValue::Array(array) => array.values.iter().try_for_each(|value| numbers_of(value, into)),
            value => geometry::integer(value).map(|number| into.push(number)),
        }
    }
    let mut numbers = Vec::new();
    numbers_of(value, &mut numbers)?;
    numbers.chunks(2).map(|pair| match pair {
        [column, kind] => Ok((usize::try_from(*column).map_err(|_| geometry::type_mismatch())?, *kind)),
        _ => Err(geometry::type_mismatch()),
    }).collect()
}

fn open_options(call: &Call<'_>) -> Result<(bool, Option<String>), AutoError> {
    let wrong = |name: &str| {
        AutoError::excel(
            1004,
            format!("Workbooks.Open: the {name} argument has the wrong type"),
        )
    };
    let boolean = |index: usize, name: &str| match call.arg(index) {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        value => geometry::boolean(value).map(Some).map_err(|_| wrong(name)),
    };
    let number = |index: usize, name: &str| match call.arg(index) {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        other => template_kind(other).map(Some).ok_or_else(|| wrong(name)),
    };
    let text = |index: usize, name: &str| match call.arg(index) {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        AutoValue::Text(t) => Ok(Some(t.to_string_lossy())),
        _ => Err(wrong(name)),
    };
    if let Some(links) = number(1, "UpdateLinks")?
        && !(0..=3).contains(&links)
    {
        return Err(AutoError::excel(
            1004,
            "Workbooks.Open: UpdateLinks must be between 0 and 3",
        ));
    }
    let read_only = boolean(2, "ReadOnly")? == Some(true);
    number(3, "Format")?;
    let password = text(4, "Password")?.filter(|p| !p.is_empty());
    if text(5, "WriteResPassword")?.is_some_and(|p| !p.is_empty()) {
        return Err(AutoError::not_modelled(
            "Workbooks.Open WriteResPassword",
            "dc-oxh8w.75",
        ));
    }
    boolean(6, "IgnoreReadOnlyRecommended")?;
    number(7, "Origin")?;
    text(8, "Delimiter")?;
    boolean(9, "Editable")?;
    boolean(10, "Notify")?;
    number(11, "Converter")?;
    boolean(12, "AddToMru")?;
    boolean(13, "Local")?;
    if number(14, "CorruptLoad")?.is_some_and(|n| n != 0) {
        return Err(AutoError::not_modelled(
            "Workbooks.Open CorruptLoad other than xlNormalLoad",
            "dc-oxh8w.75",
        ));
    }
    Ok((read_only, password))
}

#[cfg(test)]
mod dc_edqo0_tests {
    use super::HostRuntime;
    use std::{cell::RefCell, rc::Rc, sync::Arc};

    thread_local! {
        /// A thread-local first used after the default runtime, so destroyed before it at thread exit.
        static LATER: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    /// What the desktop gives a session (its fetch route, RTD connector, add-in functions): something
    /// whose drop reaches a thread-local of its own.
    #[derive(Debug)]
    struct Route;
    impl calc_func::FetchRoute for Route {
        fn begin(&self, _request: calc_func::FetchRequest) -> u64 {
            0
        }
    }
    impl Drop for Route {
        fn drop(&mut self) {
            LATER.with(|later| later.borrow_mut().push(1));
        }
    }

    /// dc-edqo0: a thread whose default runtime holds a workbook ends without touching a destroyed thread-local, as
    /// DNA Calc's window thread does when the program closes (it panicked there, and the process aborted).
    /// Native-only: wasm32 has no threads to end.
    #[test]
    fn a_thread_holding_a_workbook_in_its_default_runtime_ends_cleanly() {
        let ended = std::thread::spawn(|| {
            let runtime = HostRuntime::thread_default();
            LATER.with(|later| later.borrow_mut().push(0));
            let mut session = crate::HostSession::open(
                Arc::new(crate::MemorySource::new(crate::blank_package())),
                &crate::OpenPolicy::default(),
                crate::HostOptions::default(),
            )
            .expect("a blank workbook opens");
            session.set_fetch_route(Rc::new(Route));
            let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
            assert!(runtime.session_of(workbook).is_some());
        })
        .join();
        assert!(ended.is_ok(), "the thread ended in a panic");
    }
}

#[cfg(test)]
mod dc_mkdhw_tests {
    use super::has_file_extension;

    /// dc-mkdhw (rw13 finding 11): an unsaved book named from a dotted template (`my.report1`) has no file extension.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dotted_unsaved_template_names_have_no_file_extension() {
        assert!(!has_file_extension("my.report1"));
        assert!(!has_file_extension("Book1"));
        assert!(has_file_extension("Target.xlsm"));
        assert!(has_file_extension("my.report.XLSX"));
    }
}

#[cfg(test)]
mod book_handle_tests {
    use super::*;
    use crate::runtime::BookHandle;

    struct Stub(u64);
    impl BookHandle for Stub {
        fn book_identity(&self) -> Result<u64, AutoError> {
            Ok(self.0)
        }
        fn book_full_name(&self) -> Result<String, AutoError> {
            Ok(format!("C:\\Stub{}.xlsx", self.0))
        }
        fn is_lent(&self) -> bool {
            false
        }
        fn invoke_in(&self, _: &ObjectRef, _: &Call<'_>) -> Result<AutoValue, AutoError> {
            Ok(AutoValue::Empty)
        }
        fn release_held(&self, _: &ObjectRef) {}
        fn session_changed(&self, _: &crate::HostSession) {}
        fn with_loaned_session(
            &self,
            _: &mut dyn FnMut(&mut crate::HostSession) -> Result<(), AutoError>,
        ) -> Option<Result<(), AutoError>> {
            None
        }
    }

    /// dc-qdgns: the runtime's registry holds any `BookHandle`, not only a `WorkbookAutomation`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn registry_holds_a_handle_that_is_not_an_object_model() {
        let runtime = HostRuntime::new();
        let one: Rc<dyn BookHandle> = Rc::new(Stub(7));
        runtime.attach_book(&one, None, true, false);
        runtime.attach_book(&one, None, false, false);
        assert_eq!(runtime.open_workbook_count(), 1);
        assert_eq!(runtime.live_automations()[0].book_identity().unwrap(), 7);
        drop(one);
        assert_eq!(runtime.open_workbook_count(), 0);
    }
}
