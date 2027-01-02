//! The application a program drives from outside (`ProgramAutomation`): it starts with no workbook, and opens,
//! saves and closes them. The COM server of `dnacalc.dll` serves this model.
use calc_func::UserFunctionContext;
use calc_host::HostSession;
use calc_host::automation::{
    Actor, AutomationHost, CallerContext, FileOrigin, Grant, HostRuntime, MadeBy, ProgramAutomation, ProgramFiles, WorkbookAutomation,
};
use calc_host_vba::{ApplicationOptions, ProjectGrant, install_application_in};
use calc_macro_security::MacroSecurity;
use calc_object_model::addin_calls::AddinObjects;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, Descriptor, EventSource, InvokeKind, ObjectKey, ObjectModel, ObjectRef};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

type Reply = Result<AutoValue, AutoError>;

#[derive(Default, Clone)]
struct Disk(Rc<RefCell<BTreeMap<String, Vec<u8>>>>);

impl ProgramFiles for Disk {
    fn full_path(&self, path: &str) -> String {
        if path.starts_with('/') { path.into() } else { format!("/books/{path}") }
    }
    fn exists(&self, path: &str) -> bool {
        self.0.borrow().contains_key(path)
    }
}

struct Program {
    disk: Disk,
    events: Cell<bool>,
}

impl ApplicationHost for Program {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
        Err(AutoError::Disconnected)
    }
    fn events_enabled(&self) -> bool {
        self.events.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        self.disk.0.borrow_mut().insert(path.into(), bytes.into());
        Ok(())
    }
}

impl AutomationHost for Program {
    fn with_invocation(&self, _: &mut dyn FnMut(&mut dyn UserFunctionContext) -> Reply) -> Option<Reply> {
        None
    }
    fn with_session(&self, _: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
        Err(AutoError::Disconnected)
    }
    fn local_time(&self) -> Option<f64> {
        Some(46_000.5)
    }
}

#[derive(Default)]
struct Heard(RefCell<Vec<String>>);

impl EventSource for Heard {
    fn raise(&self, _: &ObjectRef, _: &str, event: &str, _: &[AutoValue]) -> Result<(), AutoError> {
        self.0.borrow_mut().push(event.into());
        Ok(())
    }
}

/// Asks the workbook of each application event for its application and sheets, through the object model `asked`.
#[derive(Default)]
struct Asks {
    asked: RefCell<Option<Rc<WorkbookAutomation>>>,
    answers: RefCell<Vec<(String, bool)>>,
}

impl EventSource for Asks {
    fn raise(&self, _: &ObjectRef, _: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        if let (Some(model), Some(AutoValue::Object(book))) = (&*self.asked.borrow(), args.first())
            && matches!(book.key, ObjectKey::Workbook(_))
        {
            let answered = ["Application", "Worksheets"].iter().all(|name| {
                let member = Descriptor::get().member(book.interface, name, InvokeKind::Get).unwrap();
                matches!(model.invoke(book, &Call { interface: book.interface, member, args: vec![], lcid: 0 }), Ok(AutoValue::Object(_)))
            });
            self.answers.borrow_mut().push((event.into(), answered));
        }
        Ok(())
    }
}

struct Client {
    model: ProgramAutomation,
    runtime: Rc<HostRuntime>,
    disk: Disk,
    heard: Rc<Heard>,
}

fn client() -> Client {
    let heard = Rc::new(Heard::default());
    let (model, runtime, disk) = program(heard.clone());
    Client { model, runtime, disk, heard }
}

fn program(events: Rc<dyn EventSource>) -> (ProgramAutomation, Rc<HostRuntime>, Disk) {
    let disk = Disk::default();
    let runtime = HostRuntime::new();
    let (read, write) = (disk.clone(), disk.clone());
    let policy = MacroSecurity::Guarded.vba_policy().expect("Guarded runs macros");
    install_application_in(
        &runtime,
        ApplicationOptions {
            max_steps: 1_000_000,
            backend: None,
            loader: Some(Rc::new(move |path| read.0.borrow().get(path).cloned().ok_or_else(|| "no file".into()))),
            saver: Some(Rc::new(move |path, bytes| {
                write.0.borrow_mut().insert(path.into(), bytes.into());
                Ok(())
            })),
            grant: Some(ProjectGrant::trust_all("test", policy)),
            context: Default::default(),
        },
    );
    let model = ProgramAutomation::new(
        &runtime,
        Rc::new(Program { disk: disk.clone(), events: Cell::new(true) }),
        Box::new(disk.clone()),
        CallerContext::new(Actor::Face, Grant::new(MacroSecurity::Unguarded, FileOrigin::Local)),
        events,
    );
    (model, runtime, disk)
}

impl Client {
    fn call(&self, target: &ObjectRef, member: &str, how: &str, args: Vec<AutoValue>) -> Reply {
        AddinObjects::member(&self.model, target, member, how, args)
    }
    fn app(&self, member: &str, how: &str, args: Vec<AutoValue>) -> Reply {
        self.call(&self.model.application(), member, how, args)
    }
    /// The object at the end of `path`, `get` by `get` from the application.
    fn at(&self, path: &[(&str, &[AutoValue])]) -> ObjectRef {
        path.iter().fold(self.model.application(), |target, (member, args)| {
            match self.call(&target, member, "get", args.to_vec()) {
                Ok(AutoValue::Object(object)) => object,
                other => panic!("{member}: {other:?}"),
            }
        })
    }
    fn count(&self) -> i32 {
        let AutoValue::I4(count) = self.call(&self.at(&[("Workbooks", &[])]), "Count", "get", vec![]).unwrap() else {
            panic!("Count is a Long")
        };
        count
    }
    fn add(&self) -> ObjectRef {
        self.at(&[("Workbooks", &[]), ("Add", &[])])
    }
    fn cell(&self, book: &ObjectRef, address: &str) -> ObjectRef {
        let AutoValue::Object(sheet) = self.call(book, "ActiveSheet", "get", vec![]).unwrap() else { panic!() };
        let AutoValue::Object(range) = self.call(&sheet, "Range", "get", vec![AutoValue::text(address)]).unwrap() else {
            panic!()
        };
        range
    }
    fn put(&self, book: &ObjectRef, address: &str, value: AutoValue) {
        self.call(&self.cell(book, address), "Value", "put", vec![value]).unwrap();
    }
    fn value(&self, book: &ObjectRef, address: &str) -> AutoValue {
        self.call(&self.cell(book, address), "Value2", "get", vec![]).unwrap()
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_application_starts_with_no_workbook() {
    let client = client();
    assert_eq!(client.count(), 0);
    for member in ["ActiveWorkbook", "ActiveSheet", "ActiveCell", "Selection"] {
        assert!(matches!(client.app(member, "get", vec![]), Ok(AutoValue::Empty)), "{member}");
    }
    assert!(matches!(client.app("Range", "get", vec![AutoValue::text("A1")]), Err(AutoError::Excel { number: 1004, .. })));
    // The application's own settings need no workbook.
    client.app("DisplayAlerts", "put", vec![AutoValue::Bool(false)]).unwrap();
    assert!(matches!(client.app("DisplayAlerts", "get", vec![]), Ok(AutoValue::Bool(false))));
    assert!(matches!(client.app("Name", "get", vec![]), Ok(AutoValue::Text(_))));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn workbooks_are_added_calculated_and_closed() {
    let client = client();
    let first = client.add();
    let second = client.add();
    assert_eq!(client.count(), 2);
    client.put(&first, "A1", AutoValue::R8(20.));
    client.put(&first, "A2", AutoValue::text("=A1*2+2"));
    client.put(&second, "A1", AutoValue::text("=NOW()"));
    assert!(matches!(client.value(&first, "A2"), AutoValue::R8(n) if n == 42.));
    assert!(matches!(client.value(&second, "A1"), AutoValue::R8(n) if n == 46_000.5));
    // An unqualified call is about the active workbook, the last one added.
    let active = client.at(&[("Range", &[AutoValue::text("A1")])]);
    assert!(matches!(client.call(&active, "Formula", "get", vec![]), Ok(AutoValue::Text(t)) if t.to_string_lossy() == "=NOW()"));
    client.model.released(&active);
    client.call(&second, "Close", "call", vec![AutoValue::Bool(false)]).unwrap();
    assert_eq!(client.count(), 1);
    assert!(client.call(&second, "Name", "get", vec![]).is_err(), "a closed workbook answers nothing");
    assert!(matches!(client.value(&first, "A2"), AutoValue::R8(n) if n == 42.));
    client.app("Quit", "call", vec![]).unwrap();
    assert_eq!(client.count(), 0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_workbook_is_saved_and_opened_again() {
    let client = client();
    let book = client.add();
    let saved = |book: &ObjectRef| client.call(book, "Saved", "get", vec![]).unwrap();
    assert!(client.call(&book, "Save", "call", vec![]).is_err(), "it has no file yet");
    client.put(&book, "B2", AutoValue::text("=1/4"));
    assert!(matches!(saved(&book), AutoValue::Bool(false)));
    client.call(&book, "SaveAs", "call", vec![AutoValue::text("Loan")]).unwrap();
    assert!(client.disk.exists("/books/Loan.xlsx"));
    assert!(matches!(saved(&book), AutoValue::Bool(true)));
    let name = |book: &ObjectRef, member: &str| client.call(book, member, "get", vec![]).unwrap().as_text().unwrap();
    assert_eq!((name(&book, "Name"), name(&book, "FullName")), ("Loan.xlsx".into(), "/books/Loan.xlsx".into()));
    client.put(&book, "B3", AutoValue::R8(7.));
    client.call(&book, "Save", "call", vec![]).unwrap();
    client.call(&book, "Close", "call", vec![]).unwrap();

    let opened = client.at(&[("Workbooks", &[]), ("Open", &[AutoValue::text("Loan.xlsx")])]);
    assert!(matches!(client.value(&opened, "B2"), AutoValue::R8(n) if n == 0.25));
    assert!(matches!(client.value(&opened, "B3"), AutoValue::R8(n) if n == 7.));
    assert!(matches!(saved(&opened), AutoValue::Bool(true)));

    // No one is there to say whether a file may be replaced.
    let other = client.add();
    let over = || client.call(&other, "SaveAs", "call", vec![AutoValue::text("Loan.xlsx")]);
    assert!(over().is_err());
    client.app("DisplayAlerts", "put", vec![AutoValue::Bool(false)]).unwrap();
    over().unwrap();
    // The extension says the format; a different one is refused, as in Excel.
    let wrong = vec![AutoValue::text("Loan.xlsx"), AutoValue::I4(52)];
    assert!(client.call(&other, "SaveAs", "call", wrong).is_err());
    assert!(client.at(&[("Workbooks", &[])]).key != opened.key);
    assert!(client.app("Workbooks", "get", vec![AutoValue::text("None.xlsx")]).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn events_reach_the_program_and_nothing_is_left_behind() {
    let client = client();
    let book = client.add();
    client.put(&book, "A1", AutoValue::R8(1.));
    client.call(&book, "SaveAs", "call", vec![AutoValue::text("/a.xlsx")]).unwrap();
    client.call(&client.at(&[("Workbooks", &[])]), "Close", "call", vec![]).unwrap();
    client.at(&[("Workbooks", &[]), ("Open", &[AutoValue::text("/a.xlsx")])]);
    let heard = client.heard.0.borrow().clone();
    for event in ["NewWorkbook", "SheetChange", "WorkbookBeforeSave", "WorkbookBeforeClose", "WorkbookOpen"] {
        assert!(heard.iter().any(|it| it == event), "{event} is not in {heard:?}");
    }
    let runtime = Rc::downgrade(&client.runtime);
    drop(client);
    assert!(runtime.upgrade().is_none(), "the application ends with its model");
}

/// An add-in hears of the workbook that its own macro makes, before the call returns.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_jiaqa__a_listener_of_every_workbook_hears_of_a_new_one_from_its_start() {
    let client = client();
    let heard = Rc::new(Heard::default());
    let kept = Rc::new(RefCell::new(Vec::new()));
    let (events, disk, runtime, models) = (heard.clone(), client.disk.clone(), Rc::downgrade(&client.runtime), kept.clone());
    client.runtime.on_workbook_made(Rc::new(move |id, by| {
        let runtime = runtime.upgrade().unwrap();
        let session = runtime.session_of(id).unwrap();
        let host = Rc::new(Program { disk: disk.clone(), events: Cell::new(true) });
        let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
        let mut session = session.borrow_mut();
        model.context_changed_from_host_in(session.host(), session.file_full_name(), Some(id));
        if by == MadeBy::Person {
            session.set_workbook_event_observer(Some(model.observer_after_open(events.clone())));
            model.announce(&mut session, events.as_ref()).unwrap();
        } else {
            session.set_workbook_event_observer(Some(model.observer_from_start(events.clone())));
        }
        models.borrow_mut().push(model);
    }));
    let told = || {
        let mut told = heard.0.take();
        // The workbook and the application both have events named WindowActivate and WindowDeactivate.
        told.retain(|event| event.contains("Workbook") || event.contains("Window"));
        told.dedup();
        told
    };
    let first = client.add();
    assert_eq!(told(), ["NewWorkbook", "WorkbookActivate", "WindowActivate"]);

    // A person makes one (Ctrl+N) and opens a file, whose own macros may start later (dc-r2cxw). The order is Excel's.
    // The program's own model listens to the workbook that it made, in the listener's place.
    let ObjectKey::Workbook(made) = first.key else { panic!("{first:?}") };
    let again = kept.borrow()[0].observer(heard.clone());
    client.runtime.session_of(made).unwrap().borrow_mut().set_workbook_event_observer(Some(again));
    let switch = ["WindowDeactivate", "WorkbookDeactivate", "WorkbookActivate", "WindowActivate"];
    for (name, event) in [("Book2", "NewWorkbook"), ("/b.xlsx", "WorkbookOpen")] {
        let source = std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package()));
        let mut session = HostSession::open_named(source, &Default::default(), Default::default(), name).unwrap();
        if name.contains('.') {
            session.set_file_location(name.into());
        }
        let id = client.runtime.adopt(Rc::new(RefCell::new(session)));
        client.runtime.person_opened(id, false);
        assert_eq!(told(), [&[event][..], &switch].concat(), "{name}");
        assert_eq!(client.runtime.active_workbook(), Some(id));
        client.runtime.session_of(id).unwrap().borrow_mut().notify_workbook_open();
        assert_eq!(told(), Vec::<String>::new(), "{name} was announced");
    }

    // The object model of a workbook that closed doesn't count it.
    let model = kept.borrow()[0].clone();
    let count = || {
        let app = model.application();
        let get = |of: &ObjectRef, name: &str| {
            let member = Descriptor::get().member(of.interface, name, InvokeKind::Get).unwrap();
            model.invoke(of, &Call { interface: of.interface, member, args: vec![], lcid: 0 }).unwrap()
        };
        let AutoValue::Object(books) = get(&app, "Workbooks") else { panic!("no workbooks") };
        match get(&books, "Count") {
            AutoValue::I4(count) => count,
            other => panic!("{other:?}"),
        }
    };
    let before = count();
    client.call(&first, "Close", "call", vec![AutoValue::Bool(false)]).unwrap();
    assert_eq!(count(), before - 1);
}

/// An add-in keeps the object model of one workbook, and an event of another one gives it that workbook. Closing a
/// workbook activates the one before it, which was busy for the add-in then.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_add_in_reads_the_workbook_of_an_event_through_its_model_of_another() {
    let client = client();
    let asks = Rc::new(Asks::default());
    let (before, closing) = (client.add(), client.add());
    let mut models = Vec::new();
    for book in [&before, &closing] {
        let ObjectKey::Workbook(id) = book.key else { panic!("{book:?}") };
        let host = Rc::new(Program { disk: client.disk.clone(), events: Cell::new(true) });
        let model = Rc::new(WorkbookAutomation::with_runtime(host, &client.runtime));
        let session = client.runtime.session_of(id).unwrap();
        let mut session = session.borrow_mut();
        model.context_changed_from_host_in(session.host(), session.file_full_name(), Some(id));
        session.set_workbook_event_observer(Some(model.observer(asks.clone())));
        models.push(model);
    }
    asks.asked.replace(models.pop());
    client.call(&closing, "Close", "call", vec![AutoValue::Bool(false)]).unwrap();
    let answers = asks.answers.take();
    assert!(answers.contains(&("WorkbookActivate".into(), true)), "{answers:?}");
    assert!(answers.iter().all(|(_, answered)| *answered), "{answers:?}");
}

/// `Application.DnaCalcProcessor` is ours, so the type library has no such member and a client asks for it by name.
/// LN of this number has another last bit on AMD's processors than on Intel's (dc-vnkxi).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_application_calculates_as_the_processor_a_program_chooses() {
    const NAME: &str = "DnaCalcProcessor";
    const X: f64 = f64::from_bits(0x420b_e30a_078f_ed72);
    let client = client();
    let app = client.model.application();
    let own = |invoke, args| {
        let member = client.model.own_members(&app).iter().find(|own| own.name == NAME && own.invoke == invoke).unwrap();
        client.model.invoke(&app, &Call { interface: app.interface, member, args, lcid: 0 })
    };
    let chosen = || match own(InvokeKind::Get, vec![]) {
        Ok(AutoValue::I4(now)) => now,
        other => panic!("{other:?}"),
    };
    let choose = |number| own(InvokeKind::Put, vec![AutoValue::I4(number)]);
    let bits = |book: &ObjectRef| match client.value(book, "B1") {
        AutoValue::R8(value) => value.to_bits(),
        other => panic!("{other:?}"),
    };
    let ln = |book: &ObjectRef| {
        client.put(book, "A1", AutoValue::R8(X));
        client.put(book, "B1", AutoValue::text("=LN(A1)"));
    };
    let descriptor = Descriptor::get();
    let taken = |member: &&calc_object_model::Member| member.name == NAME || client.model.own_members(&app).iter().any(|own| own.dispid == member.dispid);
    assert!(descriptor.members(app.interface).iter().find(|member| taken(member)).is_none());

    let by_default = chosen();
    // Before there is a workbook, then with two open, one of them calculated by hand only.
    choose(2).unwrap();
    let (first, second) = (client.add(), client.add());
    ln(&first);
    ln(&second);
    assert_eq!((chosen(), bits(&first), bits(&second)), (2, 0x4037_6dee_bfb7_f46d, 0x4037_6dee_bfb7_f46d));
    client.app("Calculation", "put", vec![AutoValue::I4(-4135)]).unwrap();
    choose(3).unwrap();
    assert_eq!((chosen(), bits(&first), bits(&second)), (3, 0x4037_6dee_bfb7_f46e, 0x4037_6dee_bfb7_f46e));
    for refused in [-1, 4] {
        assert!(matches!(choose(refused), Err(AutoError::Excel { number: 1004, .. })));
    }
    assert_eq!(chosen(), 3);
    let own_x87 = calc_func::Processor::This.numeric_mode().is_ok();
    assert_eq!(choose(1).is_ok(), own_x87);
    choose(0).unwrap();
    assert_eq!(chosen(), by_default);
}

/// `Application.DnaCalcExcelVersion` is ours too. DATE(10000,0,31) is 31 December 9999 up to 2609 and #NUM! from 2610 on
/// (docs/design/excel-versions.md), and `Application.Build` is the chosen version's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_application_answers_as_the_excel_version_a_program_chooses() {
    let client = client();
    let app = client.model.application();
    let own = |invoke, args| {
        let named = |own: &&calc_object_model::Member| own.name == "DnaCalcExcelVersion" && own.invoke == invoke;
        let member = client.model.own_members(&app).iter().find(named).unwrap();
        client.model.invoke(&app, &Call { interface: app.interface, member, args, lcid: 0 })
    };
    let choose = |number| own(InvokeKind::Put, vec![AutoValue::I4(number)]);
    let now = || match (own(InvokeKind::Get, vec![]), client.app("Build", "get", vec![])) {
        (Ok(AutoValue::I4(version)), Ok(AutoValue::I4(build))) => (version, build),
        other => panic!("{other:?}"),
    };
    let day = |book: &ObjectRef| match client.value(book, "A1") {
        AutoValue::R8(value) => Some(value),
        _ => None,
    };
    let newest = now();
    assert_eq!(newest, (2612, 20729));
    // Chosen before there is a workbook, then with two open, calculated by hand only.
    choose(2609).unwrap();
    let (first, second) = (client.add(), client.add());
    for book in [&first, &second] {
        client.put(book, "A1", AutoValue::text("=N(DATE(10000,0,31))"));
    }
    assert_eq!((now(), day(&first), day(&second)), ((2609, 20430), Some(2_958_465.), Some(2_958_465.)));
    client.app("Calculation", "put", vec![AutoValue::I4(-4135)]).unwrap();
    choose(2610).unwrap();
    assert_eq!((now(), day(&first), day(&second)), ((2610, 20527), None, None));
    for refused in [-1, 2600] {
        assert!(matches!(choose(refused), Err(AutoError::Excel { number: 1004, .. })));
    }
    choose(0).unwrap();
    assert_eq!(now(), newest);
}

/// An add-in or another program asks this of Excel's own controls at its start, before there is a workbook.
#[test]
fn dc_1r82v__excels_controls_answer_with_and_without_a_workbook() {
    let client = client();
    let book = client.add();
    let bars = client.at(&[("CommandBars", &[])]);
    let asks = |member: &str, name: &str| client.call(&bars, member, "call", vec![AutoValue::text(name)]);
    for open in [true, false] {
        assert_eq!(asks("GetEnabledMso", "FileOpen").map_err(|error| error.description()).map(|said| matches!(said, AutoValue::Bool(true))), Ok(true), "{open}");
        assert!(matches!(asks("GetVisibleMso", "FileSave"), Ok(AutoValue::Bool(true))), "{open}");
        assert_eq!(asks("GetEnabledMso", "NoSuchControl").unwrap_err().number(), 5);
        if open {
            client.call(&book, "Close", "call", vec![AutoValue::Bool(false)]).unwrap();
        }
    }
}

/// PyXLL turns Excel's design mode on before it changes its control on a sheet, and off again.
#[test]
fn a_macro_turns_design_mode_on_and_off() {
    let client = client();
    client.add();
    let bars = client.at(&[("CommandBars", &[])]);
    let AutoValue::Object(button) = client.call(&bars, "FindControl", "call", vec![AutoValue::I4(1), AutoValue::I4(1605)]).unwrap() else { panic!() };
    let state = || client.call(&button, "State", "get", vec![]);
    for expected in [0, -1, 0] {
        assert!(matches!(state(), Ok(AutoValue::I4(now)) if now == expected), "{:?}", state());
        client.call(&button, "Execute", "call", vec![]).unwrap();
    }
}

/// Calls members of the workbook of each `SheetCalculate`, as a handler of a program does.
#[derive(Default)]
struct Closes {
    model: RefCell<std::rc::Weak<ProgramAutomation>>,
    calls: RefCell<Vec<(&'static str, Vec<AutoValue>)>>,
    answers: RefCell<Vec<Reply>>,
    heard: RefCell<Vec<String>>,
    /// How many closes are cancelled.
    cancels: Cell<u32>,
}

impl EventSource for Closes {
    fn raise_with_cancel(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue], cancel: &mut bool) -> Result<(), AutoError> {
        if interface == "AppEvents" && event == "WorkbookBeforeClose" && self.cancels.get() > 0 {
            self.cancels.set(self.cancels.get() - 1);
            *cancel = true;
        }
        self.raise(source, interface, event, args)
    }

    fn raise(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        if interface != "AppEvents" {
            return Ok(());
        }
        self.heard.borrow_mut().push(event.into());
        let Some(model) = self.model.borrow().upgrade().filter(|_| event == "SheetCalculate") else { return Ok(()) };
        let Some(AutoValue::Object(sheet)) = args.first() else { panic!("{source:?}: {args:?}") };
        let Ok(AutoValue::Object(book)) = AddinObjects::member(&*model, sheet, "Parent", "get", vec![]) else { panic!("no workbook") };
        for (member, args) in self.calls.take() {
            let answer = match member {
                "Workbooks.Close" => {
                    let Ok(AutoValue::Object(books)) = AddinObjects::member(&*model, &model.application(), "Workbooks", "get", vec![]) else {
                        panic!("no workbooks")
                    };
                    AddinObjects::member(&*model, &books, "Close", "call", args)
                }
                _ => AddinObjects::member(&*model, &book, member, "call", args),
            };
            self.answers.borrow_mut().push(answer);
        }
        // The handler still has it.
        self.answers.borrow_mut().push(AddinObjects::member(&*model, &book, "Name", "get", vec![]));
        Ok(())
    }
}

/// A program closes a workbook in a handler of its event: it closes when the call that raised the event ends (dc-gfzd1).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_gfzd1__a_workbook_closed_in_its_own_event_closes_after_it() {
    let (yes, no) = (AutoValue::Bool(true), AutoValue::Bool(false));
    for (calls, kept) in [
        (vec![("Close", vec![no.clone()])], 1.),
        (vec![("Close", vec![yes.clone()])], 5.),
        (vec![("Save", vec![]), ("Close", vec![no.clone()])], 5.),
        (vec![("Close", vec![no.clone()]), ("Close", vec![no])], 1.),
    ] {
        let closes = Rc::new(Closes::default());
        let (model, runtime, disk) = program(closes.clone());
        let model = Rc::new(model);
        let on = |target: &ObjectRef, member: &str, how: &str, args: Vec<AutoValue>| AddinObjects::member(&*model, target, member, how, args);
        let object = |reply: Reply| match reply {
            Ok(AutoValue::Object(object)) => object,
            other => panic!("{other:?}"),
        };
        let books = object(on(&model.application(), "Workbooks", "get", vec![]));
        let cell = |address: &str| object(on(&model.application(), "Range", "get", vec![AutoValue::text(address)]));
        object(on(&books, "Add", "get", vec![]));
        let other = runtime.active_workbook();
        let book = object(on(&books, "Add", "get", vec![]));
        on(&cell("A1"), "Value", "put", vec![AutoValue::R8(1.)]).unwrap();
        on(&cell("A2"), "Value", "put", vec![AutoValue::text("=A1+1")]).unwrap();
        on(&book, "SaveAs", "call", vec![AutoValue::text("/a.xlsx")]).unwrap();

        let (name, count) = (format!("{calls:?}"), calls.len());
        closes.heard.take();
        *closes.calls.borrow_mut() = calls;
        *closes.model.borrow_mut() = Rc::downgrade(&model);
        on(&cell("A1"), "Value", "put", vec![AutoValue::R8(5.)]).unwrap();
        *closes.model.borrow_mut() = Default::default();

        let answers = closes.answers.take();
        assert!(answers.iter().all(Result::is_ok), "{name}: {answers:?}");
        assert!(answers.len() > count && matches!(answers.last(), Some(Ok(AutoValue::Text(_)))), "{name}: {answers:?}");
        assert!(matches!(on(&books, "Count", "get", vec![]), Ok(AutoValue::I4(1))), "{name}");
        assert_eq!(runtime.active_workbook(), other, "{name}");
        let heard = closes.heard.take();
        assert_eq!(heard.iter().filter(|event| *event == "WorkbookBeforeClose").count(), 1, "{name}: {heard:?}");
        assert!(matches!(on(&book, "Name", "get", vec![]), Err(AutoError::Disconnected)), "{name}");

        // What the file has.
        assert!(disk.exists("/a.xlsx"));
        object(on(&books, "Open", "get", vec![AutoValue::text("/a.xlsx")]));
        let value = on(&cell("A1"), "Value2", "get", vec![]);
        assert!(matches!(value, Ok(AutoValue::R8(value)) if value == kept), "{name}: {value:?}");
    }
}

/// `Workbooks.Close` in a handler closes them all, and a handler of `WorkbookBeforeClose` can keep one that waited.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_gfzd1__all_workbooks_close_in_an_event_and_a_close_that_waits_can_be_cancelled() {
    for (member, cancels, left) in [("Workbooks.Close", 0, 0), ("Close", 1, 2)] {
        let closes = Rc::new(Closes::default());
        let (model, runtime, _) = program(closes.clone());
        let model = Rc::new(model);
        let object = |target: &ObjectRef, member: &str, how: &str, args: Vec<AutoValue>| {
            match AddinObjects::member(&*model, target, member, how, args) {
                Ok(AutoValue::Object(object)) => object,
                other => panic!("{member}: {other:?}"),
            }
        };
        let app = model.application();
        let books = object(&app, "Workbooks", "get", vec![]);
        object(&books, "Add", "get", vec![]);
        object(&books, "Add", "get", vec![]);
        let cell = object(&app, "Range", "get", vec![AutoValue::text("A1")]);
        let put = |value: &str| AddinObjects::member(&*model, &cell, "Value", "put", vec![AutoValue::text(value)]).unwrap();
        *closes.calls.borrow_mut() = vec![(member, vec![])];
        closes.cancels.set(cancels);
        *closes.model.borrow_mut() = Rc::downgrade(&model);
        put("=1+1");
        *closes.model.borrow_mut() = Default::default();
        let answers = closes.answers.take();
        assert!(answers.len() > 1 && answers.iter().all(Result::is_ok), "{member}: {answers:?}");
        assert_eq!(runtime.open_workbook_ids().len(), left, "{member}");
        // A close that was cancelled is not tried again.
        if left > 0 {
            put("=2+2");
            assert_eq!(runtime.open_workbook_ids().len(), left, "{member}");
        }
    }
}
