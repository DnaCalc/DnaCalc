//! The application's open workbooks (dc-oxh8w.42): a workbook that owns its session can be run by
//! another workbook's macro (`Application.Run "Book.xlsm!Name"`), and `Workbooks.Add` and
//! `Workbooks.Open` make such workbooks. The registry is `calc_host::automation`'s.
use super::{ModuleSource, ProjectGrant, WorkbookEvents};
use calc_host::{
    HostSession, MemorySource, OpenPolicy,
    automation::{AppCalculate, BookFactory, BookRunner, ChangedCode, Renewed, Told},
};
use calc_host::automation::ReadFile;
use calc_host::text_file::{TextFormat, TextLayout};
use calc_object_model::{AutoError, AutoValue, Call, ObjectModel, ObjectRef};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
};

type Reply = Result<AutoValue, AutoError>;
type FileSaver = Rc<dyn Fn(&str, &[u8]) -> Result<(), String>>;

/// A workbook whose session the application holds.
struct OwnedBook {
    events: Rc<WorkbookEvents>,
    /// The loan of the session: the runtime's registry holds the same handle (HOST_LAYERS 5.8).
    session: Rc<RefCell<HostSession>>,
    saver: Option<FileSaver>,
}

impl OwnedBook {
    /// Run `call` with this workbook's session lent; when it is already lent (its own macro is
    /// running further up), the loan it holds serves.
    fn lent<T>(&self, busy: impl FnOnce() -> T, call: impl FnOnce() -> T) -> T {
        match self.session.try_borrow_mut() {
            Ok(mut session) => self.events.automation.with_event_session(&mut session, self.events.file_project, call),
            Err(_) if self.events.automation.is_lent() => call(),
            Err(_) => busy(),
        }
    }
}

impl BookRunner for OwnedBook {
    fn run(&self, name: &str, request: &str, arguments: &[AutoValue]) -> Reply {
        self.lent(|| Err(calc_host::automation::busy()), || self.events.run_here(name, request, arguments))
    }
    fn run_on(&self, session: &mut HostSession, name: &str, request: &str, arguments: &[AutoValue]) -> Reply {
        let events = &self.events;
        events.automation.with_event_session(session, events.file_project, || events.run_here(name, request, arguments))
    }
    fn runs_guarded(&self) -> bool {
        self.events.application.guarded
    }
    fn run_registered_macro(&self, procedure: &str) -> Reply {
        if let Ok(mut session) = self.session.try_borrow_mut()
            && let Some(started) = self.events.start_registered(&mut session, procedure)
        {
            return started;
        }
        self.lent(|| Err(calc_host::automation::busy()), || self.events.run_registered(procedure))
    }
    fn project(&self) -> Option<Rc<dyn std::any::Any>> {
        Some(self.events.clone())
    }
    fn knows(&self, request: &str) -> bool {
        self.events.has_procedure(request)
    }
    fn set_vba_argument_help(&self, request: &str, arguments: Vec<calc_value::ExcelText>) -> Reply {
        self.lent(|| Err(calc_host::automation::busy()), || self.events.set_vba_argument_help(request, arguments))
    }
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.lent(|| Err(calc_host::automation::busy()), || self.events.automation.invoke(target, call))
    }
    fn close(&self) -> Result<bool, AutoError> {
        // A session borrowed or lent now belongs to a macro that is running in this workbook.
        let mut session = self.session.try_borrow_mut().map_err(|_| {
            AutoError::not_modelled("Workbook.Close of a workbook whose macro is running", "dc-oxh8w.75")
        })?;
        if self.events.automation.is_lent() {
            return Err(AutoError::not_modelled("Workbook.Close of a workbook whose macro is running", "dc-oxh8w.75"));
        }
        Ok(!session.notify_before_close())
    }
    fn close_saving(
        &self,
        destination: Result<&str, AutoError>,
        file_backed: bool,
    ) -> Result<bool, AutoError> {
        let mut session = self.session.try_borrow_mut().map_err(|_| {
            AutoError::not_modelled("Workbook.Close of a workbook whose macro is running", "dc-oxh8w.75")
        })?;
        if self.events.automation.is_lent() {
            return Err(AutoError::not_modelled("Workbook.Close of a workbook whose macro is running", "dc-oxh8w.75"));
        }
        if session.notify_before_close() {
            return Ok(false);
        }
        let format = destination.as_ref().map_or(Ok(calc_host::SaveFormat::Xml), |path| calc_host::automation::closing_format(&session, path));
        let host = session.host();
        if file_backed && host.revision() == host.loaded().model().revision() {
            return Ok(true);
        }
        let destination = destination?;
        if self.saver.is_none() && !self.events.project.has_mounted_files() {
            return Err(AutoError::not_modelled(
                "Workbook.Close with SaveChanges True without a file saver",
                "dc-oxh8w.75",
            ));
        }
        let policy = calc_host::SavePolicy { format: format?, ..Default::default() };
        let mut bytes = Vec::new();
        match session.save_without_after_event(&policy, &mut bytes) {
            Ok(_) => {}
            Err(calc_host::SaveFailed::Cancelled) => return Err(AutoError::excel(1004, "Close: the save was cancelled")),
            Err(why) => {
                session.notify_after_save(false);
                return Err(AutoError::excel(1004, why.to_string()));
            }
        }
        // AfterSave follows the write: it reports whether the file reached its destination.
        let written = match &self.saver {
            Some(saver) => calc_vba::files::running_macros_may(true, destination).and_then(|()| saver(destination, &bytes)),
            None => self.events.project.write_file(destination, &bytes).unwrap_or_else(|| Err("the workbook has no files".into())),
        };
        session.notify_after_save(written.is_ok());
        written.map_err(|why| AutoError::excel(1004, why))?;
        Ok(true)
    }
    fn keep_sheets(&self, names: Vec<String>, full_name: String) -> Result<(), AutoError> {
        self.lent(|| Err(calc_host::automation::busy()), || self.events.automation.keep_sheets(&names, &full_name))
    }
    fn calculate(&self, kind: AppCalculate) -> Result<(), AutoError> {
        self.lent(|| Err(calc_host::automation::busy()), || self.events.automation.calculate_here(kind))
    }
}

/// The running workbook has no session of its own to lend: it answers while its macro is running.
pub(crate) struct LentBook(pub std::rc::Weak<WorkbookEvents>);

impl LentBook {
    fn events(&self) -> Result<Rc<WorkbookEvents>, AutoError> {
        let events = self.0.upgrade().ok_or(AutoError::Disconnected)?;
        if events.automation.is_lent() { Ok(events) } else { Err(calc_host::automation::busy()) }
    }
    /// Run `call` with the session that the runtime knows the workbook by.
    fn with_session(&self, call: impl FnOnce(&Rc<WorkbookEvents>, &mut HostSession) -> Reply) -> Reply {
        let events = self.0.upgrade().ok_or(AutoError::Disconnected)?;
        let session = events.automation.runtime().session_of(events.automation.workbook_identity()?).ok_or(AutoError::Disconnected)?;
        let mut session = session.try_borrow_mut().map_err(|_| calc_host::automation::busy())?;
        call(&events, &mut session)
    }
}

impl BookRunner for LentBook {
    fn run(&self, name: &str, request: &str, arguments: &[AutoValue]) -> Reply {
        // None of its macros is running when a program or an add-in asks.
        match self.events() {
            Ok(events) => events.run_here(name, request, arguments),
            Err(AutoError::Disconnected) => Err(AutoError::Disconnected),
            Err(_) => self.with_session(|_, session| self.run_on(session, name, request, arguments)),
        }
    }
    fn run_on(&self, session: &mut HostSession, name: &str, request: &str, arguments: &[AutoValue]) -> Reply {
        let events = self.0.upgrade().ok_or(AutoError::Disconnected)?;
        events.automation.with_event_session(session, events.file_project, || events.run_here(name, request, arguments))
    }
    fn runs_guarded(&self) -> bool {
        self.0.upgrade().is_some_and(|events| events.application.guarded)
    }
    fn run_registered_macro(&self, procedure: &str) -> Reply {
        self.with_session(|events, session| match events.start_registered(session, procedure) {
            Some(started) => started,
            None => events.automation.with_event_session(session, events.file_project, || events.run_registered(procedure)),
        })
    }
    fn running_project(&self) -> Option<Rc<dyn std::any::Any>> {
        Some(self.0.upgrade()?)
    }
    fn knows(&self, request: &str) -> bool {
        self.0.upgrade().is_some_and(|events| events.has_procedure(request))
    }
    fn set_vba_argument_help(&self, request: &str, arguments: Vec<calc_value::ExcelText>) -> Reply {
        self.events()?.set_vba_argument_help(request, arguments)
    }
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.events()?.automation.invoke(target, call)
    }
    fn close(&self) -> Result<bool, AutoError> {
        Err(AutoError::not_modelled("Workbook.Close of the workbook whose macro is running", "dc-oxh8w.75"))
    }
    fn keep_sheets(&self, names: Vec<String>, full_name: String) -> Result<(), AutoError> {
        self.events()?.automation.keep_sheets(&names, &full_name)
    }
    fn calculate(&self, kind: AppCalculate) -> Result<(), AutoError> {
        self.events()?.automation.calculate_here(kind)
    }
}

impl WorkbookEvents {
    /// Hand this project's session to the application: the workbook is open for the other
    /// workbooks' `Workbooks(...)` and `Application.Run`. Install the project in the session
    /// first. `activate` makes it the active workbook.
    pub fn adopt(self: &Rc<Self>, session: HostSession, activate: bool) {
        self.adopt_with_saver(session, activate, None);
    }
    fn adopt_with_saver(self: &Rc<Self>, session: HostSession, activate: bool, saver: Option<FileSaver>) {
        self.adopt_shared_with_saver(Rc::new(RefCell::new(session)), activate, saver);
    }

    /// Register the session the application already shares with its workbook face.
    pub fn adopt_shared(self: &Rc<Self>, session: Rc<RefCell<HostSession>>, activate: bool) {
        self.adopt_shared_with_saver(session, activate, None);
    }

    fn adopt_shared_with_saver(
        self: &Rc<Self>,
        session: Rc<RefCell<HostSession>>,
        activate: bool,
        saver: Option<FileSaver>,
    ) {
        let runner = Rc::new(OwnedBook { events: self.clone(), session: session.clone(), saver });
        self.automation.register_owned(runner, activate);
        session.borrow_mut().set_vba_application_event_observer(self.automation.application_event_source());
        if let Ok(id) = self.automation.workbook_identity() {
            self.automation.runtime().bind_session(id, session);
        }
    }
}

/// Prepare the object model of a workbook with no running VBA project so other
/// workbooks' macros can still reach it.
pub fn prepare_plain_workbook(
    placement: &crate::Placement,
    host: &calc_host::HostState,
    name: &str,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<Rc<WorkbookEvents>, String> {
    crate::prepare(
        placement,
        host,
        name,
        &[ModuleSource {
            name: "Module1".into(),
            source: "Option Explicit\n".into(),
            target: crate::ModuleTarget::Standard,
        }],
        max_steps,
        backend,
    )
}

/// Reads the object model and the types that every project asks for, on a thread of its own. The first workbook then
/// opens as fast as later ones: a program that will open one calls this as it starts. If the workbook comes first, it
/// waits for what is under way or does it itself.
pub fn read_object_model_ahead() {
    let read = || {
        let source = std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package()));
        let Ok(session) = HostSession::open(source, &calc_host::OpenPolicy::default(), calc_host::HostOptions::default()) else {
            return;
        };
        let runtime = calc_host::automation::HostRuntime::new();
        let session = Rc::new(RefCell::new(session));
        let placement = crate::Placement::in_runtime(&runtime, runtime.adopt(session.clone()));
        // Only what it leaves in the program's memory counts: whoever needs a project hears what is wrong with it.
        drop(prepare_plain_workbook(&placement, session.borrow().host(), "Book1", 1, None));
    };
    // With no thread to spare, the first workbook does it.
    drop(std::thread::Builder::new().name("object-model".into()).stack_size(8 << 20).spawn(read));
}

/// How `Workbooks.Add` and `Workbooks.Open` build workbooks.
pub struct ApplicationOptions {
    pub max_steps: u64,
    pub backend: Option<calc_vba::Backend>,
    /// The file bytes of a path that `Workbooks.Open` names and that the calling macro's own files, read at its macro
    /// level, don't hold: a page has its file store here. It is not asked for a macro whose level bars files.
    pub loader: Option<Rc<dyn Fn(&str) -> Result<Vec<u8>, String>>>,
    /// Writes saved bytes when `Workbook.Close(SaveChanges:=True)` saves a workbook; `None` refuses.
    pub saver: Option<FileSaver>,
    /// Lets an opened file's own VBA project run; without it a file opens with no macros.
    pub grant: Option<ProjectGrant>,
    /// The files and policy the workbooks load with, as the application's own.
    pub context: calc_vba::LoadContext,
}

struct Factory {
    /// Weak, because the runtime holds its factory.
    runtime: std::rc::Weak<calc_host::automation::HostRuntime>,
    options: ApplicationOptions,
    blank: Cell<u32>,
    /// Workbooks of one worksheet made so far.
    sheets: Cell<u32>,
    stems: RefCell<HashMap<String, u32>>,
    /// Asked for each file that a macro opens.
    opened_macros: Option<Rc<OpenedMacros>>,
}

/// What the VBA project of the file at a place may do when a macro opens it: `None` when it does not run, or not yet.
pub type OpenedMacros = dyn Fn(&str) -> Option<(ProjectGrant, calc_vba::LoadContext)>;

impl Factory {
    fn create(
        &self,
        name: &str,
        bytes: Vec<u8>,
        grant: Option<&ProjectGrant>,
        read_only: bool,
        place: Option<&str>,
        opening_file: bool,
    ) -> Result<u64, AutoError> {
        self.create_with_password(name, bytes, None, grant, read_only, place, opening_file)
    }

    /// [`Self::create`] of a file that may be encrypted with `password`.
    fn create_with_password(
        &self,
        name: &str,
        bytes: Vec<u8>,
        password: Option<&str>,
        grant: Option<&ProjectGrant>,
        read_only: bool,
        place: Option<&str>,
        opening_file: bool,
    ) -> Result<u64, AutoError> {
        let fail = |what: String| AutoError::excel(1004, what);
        let runtime = self.runtime.upgrade().ok_or(AutoError::Disconnected)?;
        let source = MemorySource::new(bytes).named(name);
        let source = match password {
            Some(password) => source.with_password(password),
            None => source,
        };
        let session = HostSession::open(
            Arc::new(source),
            &OpenPolicy::default(),
            runtime.regional_options(),
        )
        .map_err(|why| fail(format!("'{name}' could not be opened: {why:?}")))?;
        // A page that shows the workbook brings its own clock later; a macro's TODAY and date filters read this one.
        let mut session = session;
        #[cfg(target_arch = "wasm32")]
        let now = runtime.local_time();
        #[cfg(not(target_arch = "wasm32"))]
        let now = calc_vba::files::native_vba_clock()();
        if let Some(now) = now {
            session.set_clock(Some(now));
        }
        // What a Guarded macro makes may hold its formulas from the start, as a copied sheet does.
        if !opening_file && runtime.guarded_code_runs() {
            session.limit_formulas();
        }
        let session = Rc::new(RefCell::new(session));
        let id = runtime.adopt(session.clone());
        let placement = crate::Placement::in_runtime(&runtime, id).with_context(self.options.context.clone());
        let without = opening_file && runtime.opens_without_macros();
        if without {
            runtime.set_opened_without_macros(id);
        }
        let grant = grant.filter(|_| !without);
        // The opened workbook's macros may ask the person something, so they run here only where the call can wait. The
        // program starts them later otherwise, and also where the project does not load, which its page then says.
        let own = self.opened_macros.as_ref().zip(place)
            .filter(|_| !without && calc_vba::dialog::call_can_wait() && session.borrow().host().loaded().has_vba_project())
            .and_then(|(ask, place)| ask(place))
            .and_then(|(grant, context)| {
                let session = session.borrow();
                let placement = crate::Placement::in_runtime(&runtime, id).with_context(context);
                crate::prepare_file_project_with_events(
                    &placement, &grant, session.host(), name, self.options.max_steps, self.options.backend,
                    session.workbook_events_enabled(),
                ).ok().flatten()
            });
        if let Some(project) = &own {
            project.wait_for_page();
        }
        let made = (|| {
            let project = match grant {
                _ if own.is_some() => own,
                Some(grant) => crate::prepare_file_project_with_events(
                    &placement,
                    grant,
                    session.borrow().host(),
                    name,
                    self.options.max_steps,
                    self.options.backend,
                    session.borrow().workbook_events_enabled(),
                )
                .map_err(|why| fail(why.to_string()))?,
                None => None,
            };
            Ok(match project {
                Some(project) => {
                    project.clone().install(&mut session.borrow_mut());
                    project
                }
                None => prepare_plain_workbook(
                    &placement,
                    session.borrow().host(),
                    name,
                    self.options.max_steps,
                    self.options.backend,
                )
                .map_err(fail)?,
            })
        })();
        // A workbook whose macros can't be prepared is not one of the open ones.
        let events = made.inspect_err(|_: &AutoError| runtime.detach_workbook(id))?;
        debug_assert_eq!(events.automation.workbook_identity()?, id);
        calc_host::automation::set_book_read_only(id, read_only);
        events.adopt_shared_with_saver(session.clone(), true, self.options.saver.clone());
        // VBA opened this book: Excel runs no Auto_Open (Workbook.RunAutoMacros).
        events.opened_by_program.set(true);
        runtime.tell_workbook_made(id);
        // The application announces the workbook even when it has no VBA project; a file once it has its place.
        if !opening_file && runtime.opener_events_enabled() {
            session.borrow_mut().notify_new_workbook();
        }
        Ok(id)
    }
}

/// File stem for `Workbooks.Add(Template:=path)` naming (ww21: `Data.xlsx` -> `Data1`).
fn template_stem(path: &str) -> &str {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = match base.rfind('.') {
        Some(dot) if dot > 0 => &base[..dot],
        _ => base,
    };
    if stem.is_empty() { "Book" } else { stem }
}

impl Factory {
    fn grant_for(&self, path: &str) -> Option<&ProjectGrant> {
        self.options.grant.as_ref().filter(|grant| grant.covers(path))
    }

    fn read(&self, path: &str, read: ReadFile<'_>) -> Result<Vec<u8>, AutoError> {
        let own = read(path);
        if self.options.loader.is_some() && !matches!(own, Some(Ok(_))) {
            calc_vba::files::running_macros_may(false, path)
                .map_err(|why| AutoError::excel(1004, format!("'{path}' could not be opened: {why}")))?;
        }
        match (own, &self.options.loader) {
            (Some(Ok(bytes)), _) => Ok(bytes),
            (Some(Err(why)), Some(loader)) => loader(path).map_err(|_| why),
            (Some(Err(why)), None) => Err(why),
            (None, Some(loader)) => loader(path).map_err(|_| not_found(path)),
            (None, None) => Err(AutoError::not_modelled("Workbooks.Open without a file loader", "dc-oxh8w.75")),
        }
    }
}

/// `Workbooks.Open` of a file that is not there.
pub(crate) fn not_found(path: &str) -> AutoError {
    AutoError::excel(
        1004,
        format!("Sorry, we couldn't find {path}. Is it possible it was moved, renamed or deleted?"),
    )
}

impl Factory {
    /// The workbook of one sheet that a text file opens as.
    fn create_from_text(
        &self, path: &str, bytes: &[u8], format: TextFormat, layout: &TextLayout, read_only: bool,
    ) -> Result<u64, AutoError> {
        let now = self.runtime.upgrade().and_then(|runtime| runtime.local_time());
        #[cfg(not(target_arch = "wasm32"))]
        let now = now.or_else(|| calc_vba::files::native_vba_clock()());
        let package = calc_host::text_file::text_file_package(path, bytes, layout, now)
            .map_err(|why| AutoError::excel(1004, format!("'{path}' could not be opened: {why}")))?;
        let id = self.create(path, package, None, read_only, None, true)?;
        self.runtime.upgrade().ok_or(AutoError::Disconnected)?.set_text_file(id, Some(format));
        Ok(id)
    }
}

impl Factory {
    /// The number of the next new workbook, past those of the workbooks that are open under such a name.
    fn next_number(&self, made: &Cell<u32>, stem: &str) -> u32 {
        let runtime = self.runtime.upgrade();
        let taken = |n: u32| runtime.as_ref().is_some_and(|runtime| runtime.has_workbook_named(&format!("{stem}{n}")));
        let mut n = made.get() + 1;
        while taken(n) {
            n += 1;
        }
        made.set(n);
        n
    }
}

impl Factory {
    /// The project of a workbook as a macro has changed it.
    fn changed_project(&self, id: u64, host: &calc_host::HostState, before: Option<&WorkbookEvents>, changed: &ChangedCode, events: bool) -> Result<Option<Rc<WorkbookEvents>>, String> {
        let runtime = self.runtime.upgrade().ok_or("the application is gone")?;
        // A file whose macros don't run gets none through a change. Only an Unguarded macro changes code, so what it
        // writes into a workbook without macros runs as it does itself.
        let grant = match before.and_then(WorkbookEvents::grant) {
            Some(grant) => grant.clone(),
            None if changed.written => ProjectGrant::trust_all("code that a macro wrote", calc_macro_security::VbaPolicy::Full),
            None => return Ok(None),
        };
        let placement = crate::Placement::in_runtime(&runtime, id).with_context(self.options.context.clone());
        let name = host.model().definitions().workbook_name().unwrap_or("Book1");
        crate::prepare_file_project_with_events(&placement, &grant, host, name, self.options.max_steps, self.options.backend, events)
            .map_err(|why| why.to_string())
    }
}

impl BookFactory for Factory {
    fn renew(&self, id: u64, session: Renewed<'_>, changed: &ChangedCode) -> Result<Option<Rc<dyn std::any::Any>>, String> {
        let runtime = self.runtime.upgrade().ok_or("the application is gone")?;
        let before = runtime.running_project_of(id).and_then(|project| project.downcast::<WorkbookEvents>().ok());
        let install = |session: &mut HostSession, events: bool| -> Result<Option<Rc<WorkbookEvents>>, String> {
            let Some(project) = self.changed_project(id, session.host(), before.as_deref(), changed, session.workbook_events_enabled())? else {
                return Ok(None);
            };
            if before.as_ref().is_some_and(|before| before.waits_for_page()) {
                project.wait_for_page();
            }
            let mut functions = session.host().user_functions().clone();
            functions.put_over(&project.functions())?;
            if events {
                project.clone().install_with_registry(session, functions);
            } else {
                session.set_project_functions(Some(project.functions()));
                session.set_user_functions(functions);
            }
            Ok(Some(project))
        };
        match session {
            Renewed::Free(session) => {
                let project = install(&mut session.borrow_mut(), true)?;
                if let Some(project) = project {
                    project.opened_by_program.set(true);
                    project.adopt_shared_with_saver(session, false, self.options.saver.clone());
                    runtime.code_renewed(id);
                }
                Ok(None)
            }
            // The running macro's variables are in its own project. The changed one hears the events only when a module
            // that hears them is another now.
            Renewed::Lent(session) => Ok(install(session, changed.events)?.map(|project| project as Rc<dyn std::any::Any>)),
        }
    }
    fn runs_unguarded(&self, id: u64) -> bool {
        let project = self.runtime.upgrade().and_then(|runtime| runtime.running_project_of(id));
        project.and_then(|project| project.downcast::<WorkbookEvents>().ok())
            .is_some_and(|project| project.grant().is_some_and(|grant| grant.policy() == calc_macro_security::VbaPolicy::Full))
    }
    fn add(&self) -> Result<u64, AutoError> {
        let n = self.next_number(&self.blank, "Book");
        self.create(&format!("Book{n}"), calc_doc::blank_package(), None, false, None, false)
    }
    fn add_worksheet(&self) -> Result<u64, AutoError> {
        let n = self.next_number(&self.sheets, "Sheet");
        self.create(&format!("Sheet{n}"), calc_doc::blank_package(), None, false, None, false)
    }
    fn add_from(&self, path: &str, read: ReadFile<'_>) -> Result<u64, AutoError> {
        let bytes = self.read(path, read)?;
        // A text file is no template: Excel opens the file itself.
        if let Some(format) = TextFormat::of_file(path, &bytes) {
            return self.create_from_text(path, &bytes, format, &format.into(), false);
        }
        let stem = template_stem(path);
        // The name is reserved before `create` runs the book's Workbook_Open, which may add another
        // template book itself: the borrow is released first, and a failed create gives the number back.
        let key = stem.to_ascii_lowercase();
        let count = {
            let mut stems = self.stems.borrow_mut();
            let count = stems.entry(key.clone()).or_insert(0);
            *count += 1;
            *count
        };
        let name = format!("{stem}{count}");
        // ww21 Workbooks.Add.Template: a workbook made from Data.xlsx is named Data1 (empty Path).
        let made = self.create(&name, bytes, self.grant_for(path), false, None, false);
        if made.is_err() {
            if let Some(now) = self.stems.borrow_mut().get_mut(&key) {
                if *now == count {
                    *now -= 1;
                }
            }
        }
        made
    }
    fn add_package(&self, bytes: Vec<u8>) -> Result<u64, AutoError> {
        let n = self.next_number(&self.blank, "Book");
        self.create(&format!("Book{n}"), bytes, None, false, None, false)
    }
    fn open(
        &self, path: &str, place: Option<&str>, read: ReadFile<'_>, read_only: bool, password: Option<&str>,
    ) -> Result<u64, AutoError> {
        let bytes = self.read(path, read)?;
        if let Some(format) = TextFormat::of_file(path, &bytes) {
            return self.create_from_text(path, &bytes, format, &format.into(), read_only);
        }
        // ww21 Workbooks.Open.password.unencrypted: Password is ignored for unencrypted files.
        let password = password.filter(|password| !password.is_empty());
        self.create_with_password(path, bytes, password, self.grant_for(path), read_only, place, true)
    }
    fn tell_opened(&self, id: u64) -> Told {
        use calc_vba::dialog::{Served, serve};
        let Some(runtime) = self.runtime.upgrade() else { return Told::Ended };
        if !runtime.opener_events_enabled() {
            return Told::Ended;
        }
        let project = runtime.project_of(id).and_then(|project| project.downcast::<WorkbookEvents>().ok());
        if project.is_some_and(|project| project.runs_file_project() && project.page.answers.get())
            && let Some(Served::Later) = serve(|| Some(calc_vba::dialog::DialogQuestion::Opening { workbook: id }))
        {
            return Told::Later(crate::later());
        }
        if let Some(session) = runtime.session_of(id) {
            session.borrow_mut().notify_workbook_open();
        }
        Told::Ended
    }
    fn goes_on_with(&self) -> Option<u64> {
        calc_vba::dialog::opened()
    }
    fn open_text(&self, path: &str, read: ReadFile<'_>, layout: &TextLayout) -> Result<u64, AutoError> {
        let bytes = self.read(path, read)?;
        let format = TextFormat::of_file(path, &bytes).unwrap_or(TextFormat::TEXT);
        self.create_from_text(path, &bytes, format, layout, false)
    }
}

/// Install the workbook factory of this application thread.
pub fn install_application(options: ApplicationOptions) {
    install_application_in(&calc_host::automation::HostRuntime::thread_default(), options);
}

/// [`install_application`] on `runtime`: the workbooks it creates are adopted by that runtime and their projects join it.
pub fn install_application_in(runtime: &Rc<calc_host::automation::HostRuntime>, options: ApplicationOptions) {
    install_application_with(runtime, options, None);
}

/// [`install_application_in`], where a file that a macro opens runs its own macros as `opened_macros` says, before
/// `Workbooks.Open` returns.
pub fn install_application_with(
    runtime: &Rc<calc_host::automation::HostRuntime>, options: ApplicationOptions, opened_macros: Option<Rc<OpenedMacros>>,
) {
    runtime.set_book_factory(Some(Rc::new(Factory {
        runtime: Rc::downgrade(runtime),
        options,
        blank: Cell::new(0),
        sheets: Cell::new(0),
        stems: RefCell::new(HashMap::new()),
        opened_macros,
    })));
}
