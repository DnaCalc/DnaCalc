//! DNA Calc as a C library, `include/dnacalc.h`. It translates only (HOSTING_API.md, rule 1): workbooks are
//! `HostSession`s of one `HostRuntime`, and object model calls are members of `WorkbookAutomation`.
#![allow(clippy::missing_safety_doc)]

#[cfg(windows)]
mod com;
mod value;

use calc_fml::{CallableTable, FormatProfile};
use calc_host::automation::{
    Actor, AutomationHost, CallerContext, FileOrigin, Grant, HostRuntime, WorkbookAutomation,
};
use calc_host::value::{ArrayShape, CalcArray, CalcValue, CellKey, GridArea, ReferenceLike};
use calc_host::{
    FormulaPolicy, HostOptions, HostProgress, HostSession, MemorySource, OpenPolicy,
    ProjectedValue, ProjectionRequest, ReferenceTarget, SavePolicy, SessionCommand, project_values,
};
use calc_host_vba::{ApplicationOptions, Outcome, Placement, ProjectGrant, WorkbookEvents};
use calc_macro_security::MacroSecurity;
use calc_object_model::addin_calls::AddinObjects;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, ObjectModel, ObjectRef};
use dnacalc_formulas::functions::value::{Builder, Table, Value};
use dnacalc_formulas::functions::{
    BAD_ARGUMENT, Done, Engine, Fault, NOT_MODELLED, Part, REFUSED, bad, give, on, refused,
    system_clock, text, values,
};
use std::cell::{Cell, RefCell, RefMut};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

const VBA_STEPS: u64 = 50_000_000;

fn model_fault(error: AutoError) -> Fault {
    let status = match &error {
        AutoError::NotModelled { .. } | AutoError::NotAvailableHere { .. } => NOT_MODELLED,
        _ => REFUSED,
    };
    Fault(
        status,
        format!("{} ({})", error.description(), error.number()),
    )
}

type Reader = unsafe extern "system" fn(*mut c_void, *const u16, *mut c_void) -> i32;

/// The application an engine is: the runtime, which its first workbook makes, and the open workbooks.
struct Application {
    level: Cell<MacroSecurity>,
    reader: Cell<Option<(Reader, *mut c_void)>>,
    runtime: RefCell<Option<Rc<HostRuntime>>>,
    books: RefCell<BTreeMap<usize, Box<Book>>>,
}

impl Part for Application {
    fn functions_changed(&self, engine: &Engine) -> Done<()> {
        for book in self.books.borrow().values() {
            let functions = functions_for(engine, &book.project, book.project.grant().is_some())?;
            book.session.borrow_mut().set_user_functions(functions);
        }
        Ok(())
    }
}

pub struct Book {
    engine: *const Engine,
    id: u64,
    session: Rc<RefCell<HostSession>>,
    project: Rc<WorkbookEvents>,
    model: Rc<WorkbookAutomation>,
    objects: RefCell<BTreeMap<u64, ObjectRef>>,
    last_object: Cell<u64>,
    saved: RefCell<Vec<u8>>,
}

/// What the object model asks of the program around it.
struct Surroundings {
    book: RefCell<std::rc::Weak<WorkbookEvents>>,
    model: RefCell<std::rc::Weak<WorkbookAutomation>>,
    events: Cell<bool>,
}

impl ApplicationHost for Surroundings {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, name: &str, arguments: &[AutoValue]) -> Result<AutoValue, AutoError> {
        if !arguments.is_empty() {
            return Err(AutoError::not_modelled(
                "Application.Run with arguments from a program",
                "dc-gxib3",
            ));
        }
        let (Some(book), Some(model)) =
            (self.book.borrow().upgrade(), self.model.borrow().upgrade())
        else {
            return Err(AutoError::Disconnected);
        };
        let ran = model
            .with_lent_session(|session| book.run_procedure(session, name, &[]))
            .ok_or(AutoError::Disconnected)?;
        match ran.outcome {
            Outcome::Success(_) => Ok(AutoValue::Empty),
            Outcome::RuntimeError {
                number,
                description,
                ..
            } => Err(AutoError::excel(number, description)),
            Outcome::NotCallable(why) | Outcome::Failed(why) => Err(AutoError::excel(1004, why)),
            other => Err(AutoError::not_modelled(format!("{other:?}"), "dc-gxib3")),
        }
    }
    fn events_enabled(&self) -> bool {
        self.events.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
}

impl AutomationHost for Surroundings {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        None
    }
    fn with_session(
        &self,
        _: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        Err(AutoError::Disconnected)
    }
}

struct Sink(Option<Vec<u8>>);

fn functions_for(
    engine: &Engine,
    project: &WorkbookEvents,
    with_project: bool,
) -> Done<CallableTable> {
    let mut table = if with_project {
        project.functions()
    } else {
        CallableTable::new()
    };
    dnacalc_formulas::session::add_functions(engine, &mut table)?;
    Ok(table)
}

fn application(engine: &Engine) -> Done<Rc<Application>> {
    engine.part(|| {
        Ok(Application {
            level: Cell::new(MacroSecurity::Off),
            reader: Default::default(),
            runtime: Default::default(),
            books: Default::default(),
        })
    })
}

impl Application {
    fn runtime(&self, engine: &Engine, locale: FormatProfile) -> Rc<HostRuntime> {
        let mut held = self.runtime.borrow_mut();
        held.get_or_insert_with(|| {
            let runtime = HostRuntime::new();
            runtime.set_regional_options(&HostOptions {
                locale: Some(locale),
            numeric: engine.numeric.clone(),
            excel_version: engine.excel_version,
                ..HostOptions::default()
            });
            let loader = self.reader.get().map(|(read, user)| {
                Rc::new(move |path: &str| {
                    let path = dnacalc_functions::value::terminated(path);
                    let mut sink = Sink(None);
                    // SAFETY: the caller of dna_read_files_with vouches for the callback and its data.
                    let status = unsafe { read(user, path.as_ptr(), (&raw mut sink).cast()) };
                    sink.0
                        .filter(|_| status == 0)
                        .ok_or_else(|| "the program gave no such file".to_owned())
                }) as Rc<dyn Fn(&str) -> Result<Vec<u8>, String>>
            });
            calc_host_vba::install_application_in(
                &runtime,
                ApplicationOptions {
                    max_steps: VBA_STEPS,
                    backend: None,
                    loader,
                    saver: None,
                    grant: self
                        .level
                        .get()
                        .vba_policy()
                        .map(|policy| ProjectGrant::trust_all("dnacalc.h", policy)),
                    context: Default::default(),
                },
            );
            runtime
        })
        .clone()
    }

    fn open(&self, engine: &Engine, name: &str, bytes: Vec<u8>) -> Done<Box<Book>> {
        let locale = FormatProfile::for_culture(&engine.locale).expect("the engine checked it");
        let runtime = self.runtime(engine, locale);
        let level = self.level.get();
        let options = HostOptions {
            locale: Some(locale),
            numeric: engine.numeric.clone(),
            excel_version: engine.excel_version,
            ..HostOptions::default()
        };
        let source = Arc::new(MemorySource::new(bytes).named(name));
        let mut session =
            HostSession::open(source, &OpenPolicy::default(), options).map_err(refused)?;
        session.set_clock(Some(engine.now.unwrap_or_else(system_clock)));
        session.set_formula_policy(FormulaPolicy::from_level(level));
        if let Some(seed) = engine.seed {
            session.set_random_seed(seed);
        }
        session.set_file_location(name.to_owned());
        let session = Rc::new(RefCell::new(session));
        let id = runtime.adopt(session.clone());
        let placement = Placement::in_runtime(&runtime, id);
        let own = match level.vba_policy() {
            Some(policy) => calc_host_vba::prepare_file_project(
                &placement,
                &ProjectGrant::trust_all("dnacalc.h", policy),
                session.borrow().host(),
                name,
                VBA_STEPS,
                None,
            )
            .map_err(refused)?,
            None => None,
        };
        let has_project = own.is_some();
        let project = match own {
            Some(own) => own,
            None => calc_host_vba::prepare_plain_workbook(
                &placement,
                session.borrow().host(),
                name,
                VBA_STEPS,
                None,
            )
            .map_err(refused)?,
        };
        let functions = functions_for(engine, &project, has_project)?;
        if has_project {
            project
                .clone()
                .install_with_registry(&mut session.borrow_mut(), functions);
        } else {
            session.borrow_mut().set_user_functions(functions);
        }
        project.adopt_shared(session.clone(), true);
        session.borrow_mut().notify_workbook_open();
        let application = Rc::new(Surroundings {
            book: RefCell::new(Rc::downgrade(&project)),
            model: Default::default(),
            events: Cell::new(true),
        });
        // The program is a caller of its own: it wrote the call, whatever the workbook's macros may do.
        let context = CallerContext::new(
            Actor::Face,
            Grant::new(MacroSecurity::Unguarded, FileOrigin::Local),
        );
        let model = Rc::new(WorkbookAutomation::with_caller(
            application.clone(),
            &runtime,
            context,
        ));
        *application.model.borrow_mut() = Rc::downgrade(&model);
        Ok(Box::new(Book {
            engine,
            id,
            session,
            project,
            model,
            objects: Default::default(),
            last_object: Cell::new(0),
            saved: Default::default(),
        }))
    }

    fn keep(&self, book: Box<Book>) -> *mut Book {
        let mut books = self.books.borrow_mut();
        let at = &*book as *const Book as usize;
        books.insert(at, book);
        at as *mut Book
    }
}

impl Book {
    /// The workbook for one call. A function of the program that a calculation of this book calls cannot use it.
    fn session(&self) -> Done<RefMut<'_, HostSession>> {
        self.session.try_borrow_mut().map_err(|_| bad("the workbook is calculating"))
    }

    /// The cells of an address. One that names no sheet is on the active sheet, the same one as for `Application.Range`.
    fn area(&self, session: &HostSession, address: &str) -> Done<GridArea> {
        let host = session.host();
        let sheet = WorkbookAutomation::session_active_sheet(session);
        let at =
            CellKey::new(sheet.ok_or_else(|| bad("the workbook has no sheet"))?, 1, 1).expect("A1");
        match host.resolve_reference_text(at, address) {
            ReferenceTarget::Area(area) => Ok(area),
            _ => Err(bad(format!("{address:?} names no cells of this workbook"))),
        }
    }

    /// Bring what the edits so far have left to calculate to its end.
    fn settle(session: &mut HostSession) -> Done<()> {
        while session.has_pending_calculation() {
            match session.advance_calculation() {
                HostProgress::Failed(why) => return Err(refused(why)),
                HostProgress::Manual | HostProgress::Cancelled | HostProgress::Current => break,
                HostProgress::Waiting { .. } => {
                    return Err(Fault(
                        NOT_MODELLED,
                        "the calculation waits for data from outside".into(),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn member(&self, object: u64, member: &str, how: &str, args: Vec<AutoValue>) -> Done<Table> {
        let model = self.model.as_ref();
        application(self.engine_ref())?
            .runtime
            .borrow()
            .as_ref()
            .expect("it has a workbook")
            .activate_workbook(self.id);
        let mut session = self.session()?;
        let answer =
            self.model
                .with_event_session(&mut session, false, || -> Done<AutoValue> {
                    let target = if object == 0 {
                        model.application()
                    } else {
                        self.object(object)?
                    };
                    Ok(AddinObjects::member(model, &target, member, how, args)
                        .map_err(model_fault)?)
                })?;
        value::table_of(answer, &mut |object| {
            let number = self.last_object.get() + 1;
            self.last_object.set(number);
            self.objects.borrow_mut().insert(number, object);
            number
        })
        .map_err(|why| Fault(NOT_MODELLED, why))
    }

    fn object(&self, number: u64) -> Done<ObjectRef> {
        self.objects
            .borrow()
            .get(&number)
            .cloned()
            .ok_or_else(|| bad("the object was released"))
    }

    fn engine_ref(&self) -> &Engine {
        // SAFETY: the engine owns its books.
        unsafe { &*self.engine }
    }
}

unsafe fn on_book(book: *const Book, call: impl FnOnce(&Book) -> Done<()>) -> i32 {
    let Some(book) = (unsafe { book.as_ref() }) else {
        return BAD_ARGUMENT;
    };
    unsafe { on(book.engine, |_| call(book)) }
}

fn before_books(engine: &Engine) -> Done<Rc<Application>> {
    let application = application(engine)?;
    if application.runtime.borrow().is_some() {
        return Err(bad("this comes before the engine's first workbook"));
    }
    Ok(application)
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_allow_macros(engine: *mut Engine, level: u32) -> i32 {
    unsafe {
        on(engine, |engine| {
            before_books(engine)?.level.set(match level {
                0 => MacroSecurity::Off,
                1 => MacroSecurity::Guarded,
                2 => MacroSecurity::Unguarded,
                _ => return Err(bad(format!("{level} is no level of macro permission"))),
            });
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_read_files_with(
    engine: *mut Engine,
    reader: Option<Reader>,
    user: *mut c_void,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            before_books(engine)?
                .reader
                .set(reader.map(|reader| (reader, user)));
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_give_file(
    sink: *mut c_void,
    bytes: *const c_void,
    length: usize,
) {
    if let Some(sink) = unsafe { sink.cast::<Sink>().as_mut() } {
        sink.0 = match length {
            0 => Some(Vec::new()),
            _ if bytes.is_null() || length > isize::MAX as usize => None,
            _ => Some(unsafe { std::slice::from_raw_parts(bytes.cast(), length) }.to_vec()),
        };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_new(engine: *mut Engine, book: *mut *mut Book) -> i32 {
    unsafe {
        on(engine, |engine| {
            place(book)?;
            let books = application(engine)?;
            let name = format!("Book{}", books.books.borrow().len() + 1);
            *book = books.keep(books.open(engine, &name, calc_host::blank_package())?);
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_open(
    engine: *mut Engine,
    path: *const u16,
    book: *mut *mut Book,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            place(book)?;
            let path = text(path)?;
            let bytes = std::fs::read(&path).map_err(|why| refused(format!("{path}: {why}")))?;
            let books = application(engine)?;
            *book = books.keep(books.open(engine, &path, bytes)?);
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_open_bytes(
    engine: *mut Engine,
    name: *const u16,
    bytes: *const u8,
    length: usize,
    book: *mut *mut Book,
) -> i32 {
    unsafe {
        on(engine, |engine| {
            place(book)?;
            if bytes.is_null() || length > isize::MAX as usize {
                return Err(bad("the workbook's bytes are null or too many"));
            }
            let books = application(engine)?;
            *book = books.keep(books.open(
                engine,
                &text(name)?,
                std::slice::from_raw_parts(bytes, length).to_vec(),
            )?);
            Ok(())
        })
    }
}

/// Whether the program gave a place to write to.
fn place<T>(to: *mut T) -> Done<()> {
    if to.is_null() { Err(bad("there is no place for the answer")) } else { Ok(()) }
}

fn saved(book: &Book) -> Done<Vec<u8>> {
    let mut session = book.session()?;
    Book::settle(&mut session)?;
    let mut bytes = Vec::new();
    session
        .save(&SavePolicy::default(), &mut bytes)
        .map_err(refused)?;
    Ok(bytes)
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_save(book: *mut Book, path: *const u16) -> i32 {
    unsafe {
        on_book(book, |book| {
            let path = text(path)?;
            std::fs::write(&path, saved(book)?).map_err(|why| refused(format!("{path}: {why}")))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_save_bytes(
    book: *mut Book,
    bytes: *mut *const u8,
    length: *mut usize,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            place(bytes)?;
            place(length)?;
            *book.saved.borrow_mut() = saved(book)?;
            let held = book.saved.borrow();
            (*bytes, *length) = (held.as_ptr(), held.len());
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_close(book: *mut Book) {
    if book.is_null() {
        return;
    }
    // No reference to the book, for it goes while the call still runs.
    unsafe {
        let engine = (&raw const (*book).engine).read();
        on(engine, |engine| {
            let application = application(engine)?;
            let gone = {
                let mut books = application.books.borrow_mut();
                let at = book as usize;
                // A function of the program that a calculation of this book calls cannot close it.
                if books.get(&at).is_some_and(|book| book.session.try_borrow_mut().is_err()) {
                    return Err(bad("the workbook is calculating"));
                }
                books.remove(&at)
            };
            if let Some(gone) = gone {
                application
                    .runtime
                    .borrow()
                    .as_ref()
                    .expect("it has a workbook")
                    .detach_workbook(gone.id);
            }
            Ok(())
        });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_enter(
    book: *mut Book,
    address: *const u16,
    entry: *const u16,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let mut session = book.session()?;
            let at = book.area(&session, &text(address)?)?.first();
            let receipt = session.execute(SessionCommand::EnterCell {
                at,
                text: text(entry)?,
            });
            receipt.error.map_or(Ok(()), |why| Err(refused(why)))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_set(
    book: *mut Book,
    address: *const u16,
    cells: *const Value,
    count: u32,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let mut session = book.session()?;
            let area = book.area(&session, &text(address)?)?;
            let rows = (area.last().row() - area.first().row() + 1) as usize;
            let cols = (area.last().column() - area.first().column() + 1) as usize;
            if rows as u64 * cols as u64 != u64::from(count) || cells.is_null() {
                return Err(bad(format!(
                    "{rows} rows of {cols} cells take {} values, and {count} were given",
                    rows as u64 * cols as u64
                )));
            }
            let given = std::slice::from_raw_parts(cells, count as usize);
            let date_1904 = session.host().declared_date1904();
            let given = given
                .iter()
                .map(|cell| cell.calc_from(date_1904))
                .collect::<Result<Vec<_>, _>>()
                .map_err(bad)?;
            let given = CalcValue::array(
                CalcArray::new(ArrayShape { rows, cols }, given).expect("the count was checked"),
            );
            let model = &book.model;
            model
                .with_event_session(&mut session, false, || {
                    model.xl_set(
                        &ReferenceLike::from_areas(vec![area]).expect("one area"),
                        Some(&given),
                    )
                })
                .map_err(model_fault)?;
            Ok(())
        })
    }
}

fn projected(book: &Book, address: &str) -> Done<(u32, u32, Vec<ProjectedValue>)> {
    let mut session = book.session()?;
    Book::settle(&mut session)?;
    let area = book.area(&session, address)?;
    let (first, last) = (area.first(), area.last());
    let (rows, columns) = (
        last.row() - first.row() + 1,
        last.column() - first.column() + 1,
    );
    if u64::from(rows) * u64::from(columns) > 16_000_000 {
        return Err(bad(format!("{address} is too large to read at once")));
    }
    let mut cells = Vec::with_capacity((rows * columns) as usize);
    for row in first.row()..=last.row() {
        for column in first.column()..=last.column() {
            cells.push(CellKey::new(area.sheet(), row, column).expect("within an area"));
        }
    }
    let request = ProjectionRequest { cells };
    let values = project_values(session.host(), &request)
        .map_err(refused)?
        .collect();
    Ok((rows, columns, values))
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_get(
    book: *mut Book,
    address: *const u16,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let (rows, columns, values) = projected(book, &text(address)?)?;
            let mut made = Builder::default();
            for value in &values {
                let state = match value {
                    ProjectedValue::Empty | ProjectedValue::Literal(_) => value::ENTERED,
                    ProjectedValue::Calculated { .. } => value::CALCULATED,
                    ProjectedValue::FileCached(_) => value::FROM_FILE,
                    ProjectedValue::NotModeled { .. } => value::UNSUPPORTED,
                    ProjectedValue::Stale(_) => value::OUT_OF_DATE,
                };
                let shown = value.shown();
                made.push(shown.as_deref().unwrap_or(&CalcValue::empty()), state)
                    .map_err(|why| Fault(NOT_MODELLED, why))?;
            }
            give(answer, made.table(rows, columns))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_why(
    book: *mut Book,
    address: *const u16,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let (rows, columns, values) = projected(book, &text(address)?)?;
            let mut made = Builder::default();
            for value in &values {
                match value {
                    ProjectedValue::NotModeled { refusal, .. } => made.text(&refusal.to_string()),
                    _ => made
                        .push(&CalcValue::empty(), value::ENTERED)
                        .map_err(bad)?,
                }
            }
            give(answer, made.table(rows, columns))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_calculate(book: *mut Book, everything: i32) -> i32 {
    unsafe {
        on_book(book, |book| {
            let mut session = book.session()?;
            Book::settle(&mut session)?;
            if book.engine_ref().now.is_none() {
                session.set_clock(Some(system_clock()));
            }
            let selection = if everything != 0 {
                calc_host::EvalSelection::ForceAll
            } else {
                calc_host::EvalSelection::DirtyAndVolatile
            };
            let receipt = session.execute(SessionCommand::Calculate {
                scope: calc_host::CalcScope::Workbook,
                selection,
            });
            if let Some(why) = receipt.error {
                return Err(refused(why));
            }
            Book::settle(&mut session)
        })
    }
}

/// Look at the formula in one cell: its text as Excel shows it, open for its parts.
fn formula(
    book: &Book,
    address: &str,
    look: impl FnOnce(&str, calc_host::FormulaInspection<'_>) -> Done<Table>,
) -> Done<Table> {
    let mut session = book.session()?;
    Book::settle(&mut session)?;
    let at = book.area(&session, address)?.first();
    let host = session.host();
    let Some(calc_doc_model::CellInput::Formula(held)) = host.model().cell(at) else {
        return Err(bad(format!("{address} has no formula")));
    };
    let shown = host.shown_formula_text(at, &format!("={}", held.text().to_string_lossy()));
    look(&shown, host.inspect_formula(at).map_err(refused)?)
}

fn inspection_fault(why: calc_host::InspectionRefusal) -> Fault {
    Fault(NOT_MODELLED, calc_host::inspection_reason(&why).to_owned())
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_formula(
    book: *mut Book,
    cell: *const u16,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let shown = formula(book, &text(cell)?, |shown, _| {
                let mut made = Builder::default();
                made.text(shown);
                Ok(made.table(1, 1))
            })?;
            give(answer, shown)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_steps(
    book: *mut Book,
    cell: *const u16,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let steps = formula(book, &text(cell)?, |shown, open| {
                let (_, nodes) = open.trace(shown).map_err(inspection_fault)?;
                dnacalc_formulas::steps(shown, nodes)
            })?;
            give(answer, steps)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_workbook_part(
    book: *mut Book,
    cell: *const u16,
    start: u32,
    length: u32,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let part = formula(book, &text(cell)?, |shown, open| {
                let mut evaluate =
                    |text: &str| open.evaluate(text).map_err(|why| inspection_fault(why).1);
                dnacalc_formulas::part(shown, start, length, &mut evaluate)
            })?;
            give(answer, part)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_member(
    book: *mut Book,
    object: u64,
    member: *const u16,
    how: i32,
    arguments: *const Value,
    count: u32,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let how = match how {
                0 => "get",
                1 => "put",
                2 => "call",
                _ => return Err(bad("how is DNA_GET, DNA_PUT or DNA_CALL")),
            };
            let given = values(arguments, count)?
                .iter()
                .map(|given| value::auto(given, &|number| book.object(number).ok()));
            let given = given.collect::<Result<Vec<_>, _>>().map_err(bad)?;
            let table = book.member(object, &text(member)?, how, given)?;
            if !answer.is_null() {
                *answer = Box::into_raw(Box::new(table));
            }
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_class(
    book: *mut Book,
    object: u64,
    answer: *mut *const Table,
) -> i32 {
    unsafe {
        on_book(book, |book| {
            let object = if object == 0 {
                book.model.application()
            } else {
                book.object(object)?
            };
            let mut made = Builder::default();
            made.text(
                calc_object_model::Descriptor::get()
                    .ty(object.interface)
                    .name
                    .trim_start_matches('_'),
            );
            give(answer, made.table(1, 1))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn dna_release(book: *mut Book, object: u64) {
    unsafe {
        on_book(book, |book| {
            if let Some(object) = book.objects.borrow_mut().remove(&object) {
                book.model.released(&object);
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dnacalc_formulas::functions::value::{ARRAY, BOOL, Cells, DATE, NUMBER, Payload, RANGE, terminated};
    use dnacalc_formulas::functions::{Settings, dna_call, dna_engine_free, dna_engine_new, dna_free, dna_processor};
    use dnacalc_formulas::{CallContext, dna_define, dna_formula_new, dna_formula_set, dna_formula_value};
    use std::ptr::null;

    /// LN of a number whose logarithm Intel's and AMD's processors round differently, in a formula and in a cell.
    #[test]
    fn a_formula_and_a_workbook_calculate_as_the_engines_processor() {
        for (processor, bits) in [(2, 0x4037_6dee_bfb7_f46d), (3, 0x4037_6dee_bfb7_f46e)] {
            let given = Value {
                kind: 1,
                state: 0,
                length: 0,
                payload: Payload {
                    number: f64::from_bits(0x420b_e30a_078f_ed72),
                },
            };
            let settings = Settings {
                size: size_of::<Settings>() as u32,
                date_1904: 0,
                locale: null(),
                now: 0.0,
                seed: 0,
                processor,
                excel_version: 0,
            };
            let mut engine = std::ptr::null_mut();
            let mut formula = std::ptr::null_mut();
            let mut book = std::ptr::null_mut();
            let mut answer: *const Table = null();
            let (a1, b1, logarithm) = (terminated("A1"), terminated("B1"), terminated("=LN(A1)"));
            unsafe {
                assert_eq!(dna_engine_new(&settings, &mut engine), 0);
                assert_eq!(dna_processor(engine), processor);
                assert_eq!(dna_formula_new(engine, logarithm.as_ptr(), &mut formula), 0);
                assert_eq!(dna_formula_set(formula, a1.as_ptr(), &given, 1), 0);
                assert_eq!(dna_formula_value(formula, &mut answer), 0);
                assert_eq!((*(*answer).at.cells).payload.number.to_bits(), bits);
                dna_free(answer);
                assert_eq!(dna_workbook_new(engine, &mut book), 0);
                assert_eq!(dna_set(book, a1.as_ptr(), &given, 1), 0);
                assert_eq!(dna_enter(book, b1.as_ptr(), logarithm.as_ptr()), 0);
                assert_eq!(dna_get(book, b1.as_ptr(), &mut answer), 0);
                assert_eq!((*(*answer).at.cells).payload.number.to_bits(), bits);
                dna_free(answer);
                dna_engine_free(engine);
            }
        }
    }

    unsafe extern "system" fn close_it(book: *mut c_void, _: *mut CallContext, _: *const Value, _: u32) {
        unsafe {
            let (book, a1) = (*book.cast::<*mut Book>(), terminated("A1"));
            dna_engine_free((*book).engine.cast_mut());
            assert_eq!(dna_enter(book, a1.as_ptr(), a1.as_ptr()), BAD_ARGUMENT);
            dna_workbook_close(book);
        }
    }

    /// Closing takes one workbook and leaves the others. A function that a calculation calls cannot close its workbook,
    /// change it or free the engine.
    #[test]
    fn a_workbook_closes_only_when_it_is_not_calculating() {
        let [mut engine, mut first, mut second] = [std::ptr::null_mut::<c_void>(); 3];
        let mut answer: *const Table = null();
        let (a1, text, name) = (terminated("A1"), terminated("=CLOSEIT()"), terminated("CLOSEIT"));
        let settings = Settings {
            size: size_of::<Settings>() as u32,
            date_1904: 0,
            locale: null(),
            now: 0.0,
            seed: 0,
            processor: 0,
            excel_version: 0,
        };
        unsafe {
            assert_eq!(dna_engine_new(&settings, (&raw mut engine).cast()), 0);
            assert_eq!(dna_define(engine.cast(), name.as_ptr(), Some(close_it), (&raw mut first).cast()), 0);
            assert_eq!(dna_workbook_new(engine.cast(), std::ptr::null_mut()), BAD_ARGUMENT);
            assert_eq!(dna_workbook_new(engine.cast(), (&raw mut first).cast()), 0);
            assert_eq!(dna_workbook_new(engine.cast(), (&raw mut second).cast()), 0);
            assert_eq!(dna_enter(first.cast(), a1.as_ptr(), text.as_ptr()), 0);
            let books = || application(&*engine.cast()).ok().unwrap().books.borrow().len();
            assert_eq!(dna_get(first.cast(), a1.as_ptr(), &mut answer), 0);
            dna_free(answer);
            assert_eq!(books(), 2);
            dna_workbook_close(first.cast());
            assert_eq!(books(), 1);
            assert_eq!(dna_get(second.cast(), a1.as_ptr(), &mut answer), 0);
            dna_free(answer);
            dna_engine_free(engine.cast());
        }
    }

    /// An address without a sheet is one of the active sheet, as `Application.Range` takes it: after a sheet was added or
    /// activated, and after the sheet the file was saved on was deleted (split-table of the reviewer's findings).
    #[test]
    fn an_address_without_a_sheet_and_the_object_model_mean_the_same_sheet() {
        unsafe fn member(book: *mut Book, object: u64, name: &str, how: i32, given: &[Value]) -> Payload {
            let (name, mut answer): (_, *const Table) = (terminated(name), null());
            unsafe {
                assert_eq!(dna_member(book, object, name.as_ptr(), how, given.as_ptr(), given.len() as u32, &mut answer), 0);
                let cells = &(*answer).at;
                let payload = if cells.rows * cells.columns == 0 { Payload { number: 0.0 } } else { (*cells.cells).payload };
                dna_free(answer);
                payload
            }
        }
        unsafe fn both(book: *mut Book) -> [f64; 2] {
            let (b2, mut answer): (_, *const Table) = (terminated("B2"), null());
            let given = Value { kind: 2, state: 0, length: 2, payload: Payload { text: b2.as_ptr() } };
            unsafe {
                assert_eq!(dna_get(book, b2.as_ptr(), &mut answer), 0);
                let own = (*(*answer).at.cells).payload.number;
                dna_free(answer);
                let range = member(book, 0, "Range", 0, &[given]).object;
                [own, member(book, range, "Value2", 0, &[]).number]
            }
        }
        unsafe fn enter(book: *mut Book, at: &str, entry: &str) {
            let (at, entry) = (terminated(at), terminated(entry));
            unsafe { assert_eq!(dna_enter(book, at.as_ptr(), entry.as_ptr()), 0) }
        }
        let (mut engine, mut book) = (std::ptr::null_mut(), std::ptr::null_mut());
        unsafe {
            assert_eq!(dna_engine_new(null(), &mut engine), 0);
            assert_eq!(dna_workbook_new(engine, &mut book), 0);
            enter(book, "B2", "29");
            assert_eq!(both(book), [29.0, 29.0]);
            let first = member(book, 0, "ActiveSheet", 0, &[]).object;
            let active = member(book, 0, "ActiveWorkbook", 0, &[]).object;
            let sheets = member(book, active, "Worksheets", 0, &[]).object;
            let second = member(book, sheets, "Add", 2, &[]).object;
            enter(book, "B2", "85");
            assert_eq!(both(book), [85.0, 85.0], "a sheet that was added is active");
            member(book, first, "Activate", 2, &[]);
            assert_eq!(both(book), [29.0, 29.0]);
            member(book, second, "Activate", 2, &[]);
            assert_eq!(both(book), [85.0, 85.0]);
            member(book, first, "Activate", 2, &[]);
            member(book, first, "Delete", 2, &[]);
            assert_eq!(both(book), [85.0, 85.0], "the sheet the workbook began with is gone");
            dna_engine_free(engine);
        }
    }

    fn typed(kind: u16, number: f64) -> Value {
        Value { kind, state: 0, length: 0, payload: Payload { number } }
    }

    fn engine_from(date_1904: bool) -> *mut Engine {
        let settings = Settings {
            size: size_of::<Settings>() as u32,
            date_1904: date_1904.into(),
            locale: null(),
            now: 0.0,
            seed: 0,
            processor: 0,
            excel_version: 0,
        };
        let mut engine = std::ptr::null_mut();
        assert_eq!(unsafe { dna_engine_new(&settings, &mut engine) }, 0);
        engine
    }

    unsafe fn numbers(answer: *const Table) -> Vec<f64> {
        unsafe {
            let table = &(*answer).at;
            let cells = std::slice::from_raw_parts(table.cells, (table.rows * table.columns) as usize);
            let numbers = cells.iter().map(|cell| {
                assert_eq!(cell.kind, NUMBER);
                cell.payload.number
            }).collect();
            dna_free(answer);
            numbers
        }
    }

    /// Noon on 7 February 2026, six in the morning and the first day of 1904, given as dates, and a number.
    #[test]
    fn a_date_is_the_same_day_in_a_workbook_that_counts_from_1904() {
        for date_1904 in [false, true] {
            // The workbook has a calendar of its own, whatever the engine's is.
            let engine = engine_from(!date_1904);
            let mut book = std::ptr::null_mut();
            let mut answer: *const Table = null();
            let [cells, dates, days, first] = ["A1:B2", "C1", "D1", "A5"].map(terminated);
            let given = [typed(DATE, 46_060.5), typed(DATE, 0.25), typed(DATE, 1462.0), typed(NUMBER, 46_060.5)];
            unsafe {
                assert_eq!(dna_workbook_new(engine, &mut book), 0);
                let (active, setting) = (terminated("ActiveWorkbook"), terminated("Date1904"));
                assert_eq!(dna_member(book, 0, active.as_ptr(), 0, null(), 0, &mut answer), 0);
                let workbook = (*(*answer).at.cells).payload.object;
                dna_free(answer);
                let on = Value { kind: BOOL, state: 0, length: 0, payload: Payload { integer: date_1904.into() } };
                assert_eq!(dna_member(book, workbook, setting.as_ptr(), 1, &on, 1, std::ptr::null_mut()), 0);

                assert_eq!(dna_set(book, cells.as_ptr(), given.as_ptr(), 4), 0);
                assert_eq!(dna_enter(book, dates.as_ptr(), terminated("=DATE(2026,2,7)+0.5").as_ptr()), 0);
                assert_eq!(dna_enter(book, days.as_ptr(), terminated("=A1-C1").as_ptr()), 0);
                let day = if date_1904 { 1462.0 } else { 0.0 };
                assert_eq!(dna_get(book, cells.as_ptr(), &mut answer), 0);
                assert_eq!(numbers(answer), [46_060.5 - day, 0.25, 1462.0 - day, 46_060.5]);
                assert_eq!(dna_get(book, days.as_ptr(), &mut answer), 0);
                assert_eq!(numbers(answer), [0.0]);
                // The last day of 1903.
                let early = typed(DATE, 1461.0);
                assert_eq!(dna_set(book, first.as_ptr(), &early, 1), if date_1904 { BAD_ARGUMENT } else { 0 });
                dna_engine_free(engine);
            }
        }
    }

    #[test]
    fn a_date_is_the_same_day_for_a_function_that_counts_from_1904() {
        for date_1904 in [false, true] {
            let engine = engine_from(date_1904);
            let mut formula = std::ptr::null_mut();
            let mut answer: *const Table = null();
            let [a1, year, text] = ["A1", "YEAR", "=YEAR(A1)"].map(terminated);
            let date = typed(DATE, 46_060.5);
            let table = Cells { rows: 1, columns: 1, cells: &date };
            let range = Value { kind: RANGE, state: 0, length: 0, payload: Payload { array: &table } };
            let array = Value { kind: ARRAY, state: 0, length: 0, payload: Payload { array: &table } };
            unsafe {
                assert_eq!(dna_formula_new(engine, text.as_ptr(), &mut formula), 0);
                assert_eq!(dna_formula_set(formula, a1.as_ptr(), &date, 1), 0);
                assert_eq!(dna_formula_value(formula, &mut answer), 0);
                assert_eq!(numbers(answer), [2026.0]);
                for given in [date, range, array] {
                    assert_eq!(dna_call(engine, year.as_ptr(), &given, 1, &mut answer), 0);
                    assert_eq!(numbers(answer), [2026.0]);
                }
                dna_engine_free(engine);
            }
        }
    }
}
