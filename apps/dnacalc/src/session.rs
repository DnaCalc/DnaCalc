//! Opening a workbook into the one session, the macro level, addresses and the JSON of values.

use crate::{Cli, Failure, fail, application_addins::{ApplicationAddins, load_vba, vba_path}};
use calc_host_vba::VbaAddins;
use calc_host::automation::HostRuntime;
use calc_host::value::{CalcValue, CellKey, CoreValue};
use calc_host::{
    CalcMode, CalcScope, CallableTable, EvalSelection, HostOptions, HostProgress, HostSession, MemorySource,
    OpenPolicy, PreparedWorkbook, ProjectedCell, ProjectedValue, ProjectionRequest, SaveFormat, SavePolicy,
    Selection, SheetVisibility, SkinIntent,
};
use calc_macro_security::{MacroSecurity, VbaPolicy};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::Write;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most steps one VBA call may take.
pub(crate) const MAX_VBA_STEPS: u64 = 50_000_000;

/// An opened workbook, and what the macro level did with its VBA project.
pub(crate) struct Book {
    pub(crate) session: Rc<RefCell<HostSession>>,
    pub(crate) macros: Value,
    /// The project that the file brought, see [`Book::project`].
    file_project: Option<Rc<calc_host_vba::WorkbookEvents>>,
    /// The workbook's number in `macro_runtime`.
    workbook: u64,
    pub(crate) vba_addins: VbaAddins,
    /// Application state shared by Workbook_Open and later calls on this book.
    pub(crate) macro_runtime: Rc<HostRuntime>,
    pub(crate) addins: Rc<ApplicationAddins>,
    /// How long a calculation waits for what an add-in answers later.
    wait: Option<Duration>,
    /// The cells whose add-in had not answered by then.
    pub(crate) waiting: Cell<usize>,
    addin_macros: calc_skin_host::AddinMacros,
    /// The add-ins' commands that a key, a time or a calculation is to run.
    asked: Rc<AskedCommands>,
    level: MacroSecurity,
}

/// The commands of the loaded add-ins. One that is to run waits until [`Book::run_asked_commands`].
struct AskedCommands {
    addins: Weak<ApplicationAddins>,
    names: RefCell<VecDeque<String>>,
}

impl calc_host::automation::AddinCommands for AskedCommands {
    fn knows(&self, name: &str) -> bool {
        self.addins.upgrade().is_some_and(|addins| addins.command(name).is_some())
    }

    fn run(&self, name: &str) -> Result<(), String> {
        let command = self.addins.upgrade().and_then(|addins| addins.command(name)).ok_or("the add-ins are closed")?;
        self.names.borrow_mut().push_back(command);
        Ok(())
    }
}

/// What an add-in's function shows until its value comes, in Excel too.
fn unanswered(session: &HostSession, cells: Vec<CellKey>) -> usize {
    let shown = project(session, cells);
    let waits = |cell: &&ProjectedCell| {
        use calc_host::value::WorksheetErrorCode as Code;
        matches!(cell.value(), ProjectedValue::Calculated { value, .. }
            if matches!(value.core_ref(), calc_host::value::CoreRef::Error(Code::NA | Code::GettingData)))
    };
    shown.iter().filter(waits).count()
}

/// Runs the calculation of the whole workbook to its end (`ForceAll`: every formula, as Excel's
/// full calculation does), and what the add-ins answer later: asynchronous functions, and live data until no cell that
/// reads it shows #N/A or #GETTING_DATA any more, so a clock that never ends has its first value. The number of
/// cells that got no answer in the time there is.
pub(crate) fn recalculate_with(
    addins: &ApplicationAddins, wait: Option<Duration>, session: &mut HostSession,
) -> Result<usize, Failure> {
    settle(addins, wait, session)?;
    calculate_all(session)?;
    settle(addins, wait, session)
}

fn settle(addins: &ApplicationAddins, wait: Option<Duration>, session: &mut HostSession) -> Result<usize, Failure> {
    if !addins.native_loaded() {
        return drain(session).map(|()| 0);
    }
    addins.hurry();
    let end = Instant::now() + wait.unwrap_or(Duration::from_secs(30));
    loop {
        while session.has_pending_calculation() {
            match session.advance_calculation() {
                HostProgress::Failed(failure) => return Err(fail(format!("the recalculation failed: {failure}"))),
                HostProgress::Waiting { .. } => break,
                _ => {}
            }
        }
        // First: an add-in's edit starts the calculation again, with other calls.
        addins.take_messages_on(session);
        let calls = session.host().pending_async();
        let came = addins.poll(!calls.is_empty());
        // Thousands of clocks always have news, and their cells may never all be answered at once.
        let late = Instant::now() >= end && calls.is_empty() && !session.has_pending_calculation();
        if (late || came.is_empty()) && (!calls.is_empty() || !session.has_pending_calculation()) {
            let waiting = calls.len() + unanswered(session, addins.live_cells());
            addins.tell_calculations(|| session.take_calculation_endings());
            if waiting == 0 || Instant::now() >= end {
                return Ok(waiting);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        for returned in came.returns {
            if let Some(token) = calls.iter().find(|token| token.request == returned.request) {
                let failed = CalcValue::error(calc_host::value::WorksheetErrorCode::Value);
                session.complete_async(token, returned.value.unwrap_or(failed));
            }
        }
        let mut news = false;
        for input in came.rtd {
            news |= session.update_rtd(input.topic, input.lease, input.sequence, input.value)
                == calc_host::RtdDisposition::Accepted;
        }
        if news {
            session.dispatch(SkinIntent::Recalculate);
        }
    }
}

impl Book {
    /// [`recalculate_with`] this workbook's add-ins.
    pub(crate) fn recalculate(&self, session: &mut HostSession) -> Result<(), Failure> {
        self.waiting.set(recalculate_with(&self.addins, self.wait, session)?);
        // What a function asked to have done after the calculation, as xlOil does to register the functions of a file that
        // a cell loads. A cell that calls one is calculated now.
        for _ in 0..8 {
            // Or by a message to a window of its own, as PyXLL does to format the cells of a function.
            self.addins.take_messages_on(session);
            if !self.addins.has_queued_macros() {
                if session.has_unfinished_calculation() {
                    self.waiting.set(settle(&self.addins, self.wait, session)?);
                    continue;
                }
                break;
            }
            let run = |workbook| self.addins.run_queued_macros(workbook);
            self.run_lent(session, self.level, "an add-in's macro", run).map_err(fail)?;
            if self.addins.registered_again().map_err(fail)? {
                session.set_user_functions(self.all_functions()?);
            }
            self.waiting.set(settle(&self.addins, self.wait, session)?);
        }
        Ok(())
    }

    /// The workbook's VBA project as it is now: an add-in may have written code into it, also where the file has none.
    pub(crate) fn project(&self) -> Option<Rc<calc_host_vba::WorkbookEvents>> {
        let running = self.macro_runtime.running_project_of(self.workbook);
        running.and_then(|project| project.downcast().ok()).or_else(|| self.file_project.clone())
    }

    /// The functions of the project and of every add-in, as they are now.
    fn all_functions(&self) -> Result<CallableTable, Failure> {
        let functions = beside_the_project(self.project().as_ref(), &self.addins)?;
        self.vba_addins.functions(&functions).map_err(fail)
    }

    /// Run a native add-in's command on the workbook in front, and the macros that it queued.
    pub(crate) fn run_addin_command(&self, level: MacroSecurity, name: &str) -> Result<(), Failure> {
        self.run_on_front(level, name, false).map_err(|why| fail(format!("{name}: {why}")))?;
        let end = Instant::now() + self.wait.unwrap_or_default();
        loop {
            self.addins.take_messages_on(&mut self.session.borrow_mut());
            while self.addins.has_queued_macros() {
                self.run_on_front(level, "an add-in's macro", true).map_err(fail)?;
                self.addins.take_messages_on(&mut self.session.borrow_mut());
            }
            if Instant::now() >= end {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Run what the native add-ins queued while they opened: only now is there a workbook to look at, and xlOil then
    /// loads the Python file that belongs to it.
    fn start_addins(&self, level: MacroSecurity) -> Result<(), Failure> {
        #[cfg(windows)]
        if self.addins.native_loaded() {
            let own = self.session.borrow().host().skin_stamp().workbook.0;
            if self.macro_runtime.session_of(own).is_none() {
                self.macro_runtime.adopt(self.session.clone());
            }
            self.addins.bind_workbook(&self.macro_runtime, &self.session, own).map_err(fail)?;
        }
        self.addins.take_messages_on(&mut self.session.borrow_mut());
        if !self.addins.has_queued_macros() {
            return Ok(());
        }
        while self.addins.has_queued_macros() {
            self.run_on_front(level, "an add-in's macro", true).map_err(fail)?;
            self.addins.take_messages_on(&mut self.session.borrow_mut());
        }
        if self.addins.registered_again().map_err(fail)? {
            let functions = self.all_functions()?;
            self.session.borrow_mut().set_user_functions(functions);
        }
        Ok(())
    }

    /// Run an add-in's code with `session` lent to it. On Windows its calls over COM go to the same objects as those of
    /// the C API, so these get the session.
    fn run_lent(
        &self,
        session: &mut HostSession,
        level: MacroSecurity,
        name: &str,
        run: impl FnOnce(Rc<dyn calc_host::c_api_macros::MacroWorkbook>) -> Result<(), String>,
    ) -> Result<(), String> {
        #[cfg(windows)]
        if let Some(bound) = self.addins.objects_of(session.host().skin_stamp().workbook.0) {
            return session.with_addin_history(name, |session| {
                bound.model.with_event_session(session, false, || run(bound.for_a_command()))
            });
        }
        self.addin_macros.run_unseen(&self.macro_runtime, session, level, name, run)
    }

    /// Run a command of an add-in, or what add-ins queued, on the workbook in front.
    fn run_on_front(&self, level: MacroSecurity, name: &str, queued: bool) -> Result<(), String> {
        let own = self.session.borrow().host().skin_stamp().workbook.0;
        if self.macro_runtime.active_workbook().is_none() || self.macro_runtime.session_of(own).is_none() {
            self.macro_runtime.adopt(self.session.clone());
        }
        // An earlier command may have brought another workbook to the front.
        let front = self.macro_runtime.active_workbook().and_then(|front| self.macro_runtime.session_of(front));
        let front = front.unwrap_or_else(|| self.session.clone());
        let mut session = front.borrow_mut();
        self.run_lent(&mut session, level, name, |workbook| {
            if queued {
                self.addins.run_queued_macros(workbook)
            } else {
                self.addins.run_command_on(name, workbook)
            }
        })
    }

    /// Name in `report` the commands of Excel that an add-in called and DNA Calc does not have yet.
    pub(crate) fn name_missing_commands(&self, report: &mut Value) {
        let missing = self.macro_runtime.take_missing_commands();
        if !missing.is_empty() {
            report["excel_commands_missing"] = json!(missing);
        }
    }

    /// Run the add-ins' commands that a key, a time or a calculation asked for.
    pub(crate) fn run_asked_commands(&self, level: MacroSecurity) -> Result<(), Failure> {
        loop {
            let Some(name) = self.asked.names.borrow_mut().pop_front() else { return Ok(()) };
            self.run_addin_command(level, &name)?;
            drain(&mut self.session.borrow_mut())?;
        }
    }

    /// Run one due VBA callback at an idle boundary in the finite run --open command.
    pub(crate) fn run_due_vba_macro(&self) -> Result<(), Failure> {
        let Some(result) = self.macro_runtime.run_due_scheduled_macro(true) else {
            return Ok(());
        };
        let mut session = self.session.borrow_mut();
        if let Err(error) = result {
            session.record_scheduled_macro_failure(error.description());
        }
        drain(&mut session)
    }
}

pub(crate) fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

/// Open the workbook package without preparing or executing its VBA project.
pub(crate) fn open_session(cli: &Cli) -> Result<HostSession, Failure> {
    let source = read_workbook(cli)?;
    let session = HostSession::open(source, &OpenPolicy::default(), host_options(cli)?)
        .map_err(|e| open_failure(cli, e))?;
    Ok(initialize_session(cli, session))
}

fn read_workbook(cli: &Cli) -> Result<Arc<MemorySource>, Failure> {
    let bytes =
        std::fs::read(&cli.book).map_err(|e| fail(format!("cannot read {}: {e}", cli.book)))?;
    let name = file_name(&cli.book);
    Ok(Arc::new(MemorySource::new(bytes).named(name.as_str())))
}

fn host_options(cli: &Cli) -> Result<HostOptions, Failure> {
    Ok(HostOptions {
        // Opening and editing use the saved mode. The calculation commands use automatic
        // mode as the corpus oracle does.
        calc_mode: (!cli.run_open).then_some(CalcMode::Automatic),
        // A stated policy of the runner, as the corpus oracle's DNA-only runs state it: not
        // Excel's own regional settings, which a file does not record.
        locale: Some(calc_host::FormatProfile::for_culture(&cli.locale).ok_or_else(|| {
            fail(format!("--locale {:?} is not a culture this build knows", cli.locale))
        })?),
        ..HostOptions::default()
    })
}

fn open_failure(cli: &Cli, reason: calc_host::OpenFailure) -> Failure {
    fail(format!("{}: the package was refused: {reason}", cli.book))
}

fn initialize_session(cli: &Cli, mut session: HostSession) -> HostSession {
    session.set_clock(Some(clock_now()));
    session.set_formula_policy(calc_host::FormulaPolicy::from_level(cli.level));
    if !cli.run_actions.is_empty() {
        // Establish the saved selection before VBA is enabled, as when a person opens the grid.
        // The first user action can then switch away from that sheet or select a different cell.
        let host = session.host();
        let active = host.loaded().active_sheet().filter(|id| {
            host.sheets()
                .iter()
                .any(|sheet| sheet.id() == *id && sheet.visibility() == SheetVisibility::Visible)
        });
        let at = active.and_then(|sheet| {
            let view = host.sheet_view(sheet)?;
            let (row, column) = view.active_cell.unwrap_or((1, 1));
            CellKey::new(sheet, row, column).ok()
        });
        if let Some(at) = at {
            session.dispatch(SkinIntent::Select(Selection::cell(at)));
        } else {
            session.select_default();
        }
    }
    session
}

/// Open the session and admit the workbook's VBA under the selected macro level.
pub(crate) fn open(cli: &Cli) -> Result<Book, Failure> {
    open_with_answers(cli, None)
}

/// Open the session with any headless dialog answers so picked files outside configured mounts
/// receive a session mount (dc-0uw7j).
pub(crate) fn open_with_answers(
    cli: &Cli,
    answers: Option<&calc_host_vba::DialogAnswers>,
) -> Result<Book, Failure> {
    ApplicationAddins::admit(&cli.addins, cli.level).map_err(fail)?;
    let session = open_session(cli)?;
    let addins = load_addins(cli, &session)?;
    finish_open(cli, answers, session, addins, cli.jit_report)
}

/// The workbook and its native add-ins, without its macros.
pub(crate) fn open_with_native(cli: &Cli) -> Result<(HostSession, Rc<ApplicationAddins>), Failure> {
    if let Some(vba) = cli.addins.iter().find(|path| vba_path(path)) {
        return Err(fail(format!("{} runs no VBA, so it does not load {vba}", cli.command)));
    }
    ApplicationAddins::admit(&cli.addins, cli.level).map_err(fail)?;
    let mut session = open_session(cli)?;
    let addins = load_addins(cli, &session)?;
    connect(&addins, &mut session);
    if addins.native_loaded() {
        session.set_user_functions(addins.functions());
    }
    Ok((session, addins))
}

fn connect(addins: &ApplicationAddins, session: &mut HostSession) {
    if let Some(rtd) = addins.rtd_connector() {
        session.set_rtd_connector(rtd);
    }
}

/// Read the input package once and discover its entries in an independent session.
pub(crate) fn open_for_entries(cli: &Cli) -> Result<(PreparedWorkbook, Book), Failure> {
    ApplicationAddins::admit(&cli.addins, cli.level).map_err(fail)?;
    let source = read_workbook(cli)?;
    let options = host_options(cli)?;
    let prepared =
        PreparedWorkbook::read(source, &OpenPolicy::default()).map_err(|e| open_failure(cli, e))?;
    let host = prepared
        .fresh_host(options)
        .map_err(|e| open_failure(cli, e))?;
    let session = initialize_session(cli, HostSession::new(host));
    let addins = load_addins(cli, &session)?;
    let first = finish_open(cli, None, session, addins, cli.jit_report)?;
    Ok((prepared, first))
}

fn load_addins(cli: &Cli, session: &HostSession) -> Result<Rc<ApplicationAddins>, Failure> {
    let names: Vec<_> = session.host().sheets().iter()
        .map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy()))
        .collect();
    let sheets: Vec<_> = names.iter().map(|(id, name)| (*id, name.as_str())).collect();
    let document = calc_addin_host::Document {
        workbook: &file_name(&cli.book),
        active_sheet: sheets.first().map(|(_, name)| *name),
        sheets: &sheets,
    };
    let addins = ApplicationAddins::load_with(&cli.addins, cli.level, cli.windows_compatibility, &document).map_err(fail)?;
    for (file, note) in addins.notes() {
        let _ = writeln!(calc_platform_desktop::own_stderr(), "dnacalc: {file}: {note}");
    }
    Ok(Rc::new(addins))
}

/// Reopen the workbook with fresh VBA state and the application's existing add-ins.
pub(crate) fn reopen_with_addins(
    cli: &Cli,
    prepared: &PreparedWorkbook,
    answers: &calc_host_vba::DialogAnswers,
    addins: Rc<ApplicationAddins>,
) -> Result<Book, Failure> {
    let host = prepared
        .fresh_host(host_options(cli)?)
        .map_err(|e| open_failure(cli, e))?;
    let session = initialize_session(cli, HostSession::new(host));
    finish_open(cli, Some(answers), session, addins, false)
}

fn finish_open(
    cli: &Cli,
    answers: Option<&calc_host_vba::DialogAnswers>,
    mut session: HostSession,
    addins: Rc<ApplicationAddins>,
    jit_report: bool,
) -> Result<Book, Failure> {
    let (files, name) = crate::mounts::configure(cli, answers)?;
    session.set_file_location(name.clone());
    session.set_default_file_path(files.default_directory());
    session.set_current_directory(files.current_directory());
    let has_project = session
        .host()
        .loaded()
        .vba_project(&Default::default())
        .map(|p| p.is_some())
        .unwrap_or(false);
    let runtime = HostRuntime::new();
    // The run ends after the macro anyway.
    runtime.set_macro_code_access(cli.macro_code_access);
    runtime.let_macros_quit();
    if cli.run_open || addins.native_loaded() {
        runtime.set_scheduled_macro_clock(calc_host_vba::files::native_vba_clock());
    }
    // Workbooks that macros make and open read entries in the same region.
    runtime.set_regional_options(session.host().options());
    connect(&addins, &mut session);
    addins.serve_opening(&runtime);
    let asked = Rc::new(AskedCommands { addins: Rc::downgrade(&addins), names: RefCell::default() });
    runtime.set_addin_commands(asked.clone());
    let session = Rc::new(RefCell::new(session));
    let (macros, project, vba_addins) = {
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let disk = files.clone();
        let placement = placement.with_files(files);
        // Macros make, open and save further workbooks in the same files.
        let (load, store) = (disk.clone(), disk);
        let refused = load.needs_unguarded() && cli.level != calc_macro_security::MacroSecurity::Unguarded;
        let allowed = move || match refused {
            true => Err(calc_host_vba::files::FILES_AT_GUARDED.to_owned()),
            false => Ok(()),
        };
        crate::print::install();
        calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
            max_steps: cli.steps,
            backend: cli.vba_backend,
            loader: Some(Rc::new(move |path: &str| allowed().and_then(|()| load.read(path)))),
            saver: Some(Rc::new(move |path: &str, bytes: &[u8]| allowed().and_then(|()| store.write(path, bytes)))),
            grant: cli.level.vba_policy()
                .map(|policy| calc_host_vba::ProjectGrant::trust_all(&format!("dnacalc --macro-level {}", cli.level.key()), policy)),
            context: placement.context().clone(),
        });
        let mut macros = json!({"level": cli.level.key(), "project": has_project});
        let mut project = None;
        if has_project {
            if let Some(policy) = cli.level.vba_policy() {
                let by = format!("dnacalc --macro-level {}", cli.level.key());
                let grant = calc_host_vba::ProjectGrant::trust_all(&by, policy);
                let held = session.borrow();
                let report = calc_host_vba::JitReport::default();
                let placement = if jit_report {
                    let context = placement.context().clone().with_jit_report(report.clone());
                    placement.clone().with_context(context)
                } else {
                    placement.clone()
                };
                match calc_host_vba::prepare_file_project_with_events(
                    &placement, &grant, held.host(), &name, cli.steps, cli.vba_backend,
                    held.workbook_events_enabled(),
                ) {
                    Ok(prepared) => {
                        project = prepared;
                        if let Some(project) = &project {
                            macros["engine"] = json!(match project.backend() {
                                calc_host_vba::Backend::Interpreter => "vm3",
                                calc_host_vba::Backend::Jit => "jit",
                            });
                        }
                        macros["ran"] = json!(true);
                        macros["policy"] = json!(match policy {
                            VbaPolicy::Guarded => "guarded",
                            VbaPolicy::Full => "full",
                        });
                    }
                    Err(error) => {
                        macros["ran"] = json!(false);
                        macros["reason"] = json!(error.to_string());
                    }
                }
                if let Some(declines) = report.declines() {
                    macros["jit_declines"] = jit_json(&declines);
                }
            } else {
                macros["ran"] = json!(false);
                macros["reason"] = json!("macro security is Off: the file's VBA project does not run");
            }
        }
        let mut functions = beside_the_project(project.as_ref(), &addins)?;
        let mut vba_addins = VbaAddins::default();
        let has_vba_addins = cli.addins.iter().any(|path| vba_path(path));
        if has_vba_addins || (cli.run_open && project.is_some()) {
            let active = match &project {
                Some(project) => project.clone(),
                None => calc_host_vba::prepare_plain_workbook(
                    &placement, session.borrow().host(), &name, cli.steps, None,
                ).map_err(fail)?,
            };
            active.adopt_shared(session.clone(), true);
        }
        if has_vba_addins {
            for path in cli.addins.iter().filter(|path| vba_path(path)) {
                load_vba(&mut vba_addins, path, &placement, cli.level, &functions, cli.steps).map_err(fail)?;
            }
            functions = vba_addins.functions(&functions).map_err(fail)?;
        }
        let mut held = session.borrow_mut();
        if let Some(project) = &project {
            project.clone().install_with_registry(&mut held, functions);
        } else if functions.names().next().is_some() {
            held.set_user_functions(functions);
        }
        if project.is_some() || has_vba_addins {
            held.notify_workbook_open();
        }
        drop(held);
        (macros, project, vba_addins)
    };
    let workbook = session.borrow().host().skin_stamp().workbook.0;
    let book = Book {
        session,
        macros,
        file_project: project,
        workbook,
        vba_addins,
        macro_runtime: runtime,
        addins,
        wait: cli.wait.map(Duration::from_secs_f64),
        waiting: Cell::new(0),
        addin_macros: Default::default(),
        asked,
        level: cli.level,
    };
    book.addins.serve_macros(&book.addin_macros, &book.macro_runtime);
    book.start_addins(cli.level)?;
    Ok(book)
}

/// The functions of the workbook's own project and of the add-ins that are no VBA.
fn beside_the_project(project: Option<&Rc<calc_host_vba::WorkbookEvents>>, addins: &ApplicationAddins) -> Result<CallableTable, Failure> {
    let Some(project) = project else { return Ok(addins.functions()) };
    let mut functions = addins.functions();
    functions.put_over(&project.functions()).map_err(fail)?;
    Ok(functions)
}

/// What the JIT does not compile, one entry for each refused procedure.
pub(crate) fn jit_json(declines: &[calc_host_vba::JitDecline]) -> Value {
    declines
        .iter()
        .map(|decline| {
            json!({
                "construct": decline.construct,
                "module": decline.module,
                "procedure": decline.procedure,
                "line": decline.line,
                "reason": decline.reason,
            })
        })
        .collect()
}

/// Runs the calculation of the whole workbook to its end (`ForceAll`: every formula, as Excel's
/// full calculation does), without waiting for add-ins.
#[cfg(test)]
pub(crate) fn recalculate(session: &mut HostSession) -> Result<(), Failure> {
    // An edit leaves its own calculation to finish first.
    drain(session)?;
    calculate_all(session)?;
    drain(session)
}

fn calculate_all(session: &mut HostSession) -> Result<(), Failure> {
    let receipt = session.dispatch(SkinIntent::Calculate {
        scope: CalcScope::Workbook,
        selection: EvalSelection::ForceAll,
    });
    if !receipt.accepted() {
        return Err(fail(format!("the recalculation was refused: {receipt:?}")));
    }
    Ok(())
}

pub(crate) fn drain(session: &mut HostSession) -> Result<(), Failure> {
    while session.has_pending_calculation() {
        match session.advance_calculation() {
            HostProgress::Failed(failure) => {
                return Err(fail(format!("the recalculation failed: {failure}")));
            }
            HostProgress::Waiting { .. } => {
                return Err(fail(
                    "the recalculation waits for an external provider this runner does not have",
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// The workbook saved as `.xlsx`/`.xlsm` bytes.
pub(crate) fn save(session: &mut HostSession, source: &str, path: &str) -> Result<usize, Failure> {
    // Through every link in the path, as the session has its workbook's folder: a Mac's /tmp is /private/tmp. On Windows
    // the session keeps the folder as it was given, and the resolved path (`\\?\C:\`) would seem to be on another drive.
    let whole = |path: &str| {
        let resolved = if cfg!(windows) { None } else { calc_host_vba::macro_files::canonical_host_path(path) };
        resolved.map_or_else(|| std::path::absolute(path), Ok).map_err(|e| fail(format!("cannot resolve {path}: {e}")))
    };
    let (source, destination) = (whole(source)?, whole(path)?);
    let relocation = session.relocation_to(&destination.to_string_lossy()).or_else(|| source.parent().zip(destination.parent()).and_then(|(from, to)| {
        calc_host::SaveRelocation::between(from, to)
    }));
    // The name says which kind of file is written: Excel opens no other kind under it. An .xlsx or .xltx holds no
    // macros, as in Excel, and `saved` tells the person so.
    let format = SaveFormat::of_file(path).unwrap_or_default();
    let policy = SavePolicy { relocation, format, drop_macros: true, ..Default::default() };
    let mut bytes: Vec<u8> = Vec::new();
    session
        .save(&policy, &mut bytes)
        .map_err(|e| fail(format!("the save was refused: {e}")))?;
    std::fs::write(path, &bytes).map_err(|e| fail(format!("cannot write {path}: {e}")))?;
    Ok(bytes.len())
}

/// [`save`] for a command's report. Macros that the new file cannot hold are named there and on the error stream.
pub(crate) fn saved(session: &mut HostSession, source: &str, path: &str) -> Result<Value, Failure> {
    let macros_left_out = session.host().has_vba_project()
        && matches!(SaveFormat::of_file(path), Some(SaveFormat::Spreadsheet(format)) if !format.macro_enabled());
    let bytes = save(session, source, path)?;
    let mut report = json!({"path": path, "bytes": bytes});
    if macros_left_out {
        report["macros_left_out"] = json!(true);
        let _ = writeln!(calc_platform_desktop::own_stderr(), "dnacalc: {path} was saved without the workbook's macros, which this kind of file cannot hold. Save to a name ending in .xlsm to keep them.");
    }
    Ok(report)
}

fn sheet_name(session: &HostSession, cell: CellKey) -> String {
    session
        .host()
        .sheets()
        .iter()
        .find(|s| s.id() == cell.sheet())
        .map(|s| s.name().text().to_string_lossy())
        .unwrap_or_default()
}

pub(crate) fn a1(session: &HostSession, cell: CellKey) -> String {
    let mut column = cell.column();
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.push(b'A' + (column % 26) as u8);
        column /= 26;
    }
    letters.reverse();
    format!(
        "{}!{}{}",
        quote_sheet(&sheet_name(session, cell)),
        String::from_utf8_lossy(&letters),
        cell.row()
    )
}

pub(crate) fn quote_sheet(name: &str) -> String {
    if name
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_')
        && !name.is_empty()
    {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// `A1`, `Sheet1!A1` or `'My Sheet'!A1` (the first sheet when unqualified).
pub(crate) fn parse_cell(session: &HostSession, text: &str) -> Result<CellKey, Failure> {
    let (sheet_text, cell_text) = match text.rsplit_once('!') {
        Some((sheet, cell)) => (Some(sheet), cell),
        None => (None, text),
    };
    let sheets = session.host().sheets();
    let sheet = match sheet_text {
        None => sheets.first().ok_or_else(|| fail("the workbook has no sheet"))?,
        Some(raw) => {
            let name = match raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
                Some(inner) => inner.replace("''", "'"),
                None => raw.to_owned(),
            };
            sheets
                .iter()
                .find(|s| {
                    s.name()
                        .text()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&name)
                })
                .ok_or_else(|| fail(format!("no sheet {name:?} in the workbook")))?
        }
    };
    let bad = || fail(format!("{text:?} is not a cell address"));
    let cell_text = cell_text.replace('$', "");
    let split = cell_text
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(bad)?;
    let (letters, digits) = cell_text.split_at(split);
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(bad());
    }
    let column = letters
        .to_ascii_uppercase()
        .bytes()
        .try_fold(0u32, |acc, b| {
            acc.checked_mul(26)?.checked_add(u32::from(b - b'A') + 1)
        })
        .ok_or_else(bad)?;
    let row: u32 = digits.parse().map_err(|_| bad())?;
    CellKey::new(sheet.id(), row, column).map_err(|_| bad())
}

pub(crate) fn project(session: &HostSession, cells: Vec<CellKey>) -> Vec<ProjectedCell> {
    calc_host::project(session.host(), &ProjectionRequest { cells })
        .map(|page| page.cells().to_vec())
        .unwrap_or_default()
}

pub(crate) fn value_json(value: &CalcValue) -> Value {
    match value.core() {
        CoreValue::Number(n) if n.is_finite() => json!({"type": "number", "value": n}),
        CoreValue::Number(n) => json!({"type": "number", "value": format!("{n:?}")}),
        CoreValue::Text(t) => json!({"type": "text", "value": t.to_string_lossy()}),
        CoreValue::Logical(b) => json!({"type": "logical", "value": b}),
        CoreValue::Error(code) => json!({"type": "error", "value": format!("{code:?}")}),
        CoreValue::Empty | CoreValue::Missing => json!({"type": "empty"}),
        CoreValue::Array(array) => {
            json!({"type": "array", "rows": array.shape().rows, "columns": array.shape().cols})
        }
        CoreValue::Reference(_) => json!({"type": "reference"}),
    }
}

/// How a projected cell's value came to be, and the value if it has one.
pub(crate) fn provenance(value: &ProjectedValue) -> (&'static str, Option<CalcValue>, Option<String>) {
    match value {
        ProjectedValue::Empty => ("empty", None, None),
        ProjectedValue::Literal(v) => ("literal", Some(v.clone()), None),
        ProjectedValue::FileCached(cached) => {
            ("file-cached", Some(cached.value().to_value()), None)
        }
        ProjectedValue::Calculated { value, .. } => ("calculated", Some(value.clone()), None),
        ProjectedValue::NotModeled { refusal, .. } => {
            ("not-modelled", None, Some(refusal.to_string()))
        }
        ProjectedValue::Stale(stale) => ("stale", None, Some(format!("{stale:?}"))),
    }
}

pub(crate) fn cell_json(session: &HostSession, cell: &ProjectedCell) -> Value {
    let (kind, value, note) = provenance(cell.value());
    let formula = match cell.input() {
        Some(calc_host::CellInput::Formula(f)) => Some(f.text().to_string_lossy()),
        _ => None,
    };
    let mut out = json!({"cell": a1(session, cell.at()), "provenance": kind});
    if let Some(formula) = formula {
        out["formula"] = json!(formula);
    }
    if let Some(value) = value {
        out["value"] = value_json(&value);
    }
    if let Some(note) = note {
        out["note"] = json!(note);
    }
    out
}

/// This machine's clock (UTC) as a 1900-system serial date and time: what NOW and TODAY read.
pub(crate) fn clock_now() -> f64 {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    seconds / 86_400.0 + 25_569.0
}
