//! dc-nm4hb (HOSTING_API 8.M1): two `HostRuntime`s on one thread keep separate open-workbook
//! registries, and dropping a runtime drops the runners it holds (no leak).
use calc_host::{
    automation::{AutomationHost, HostRuntime, WorkbookAutomation, busy},
    *,
};
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

type Reply = Result<AutoValue, AutoError>;

struct Host {
    session: RefCell<HostSession>,
}
impl ApplicationHost for Host {
    fn hwnd(&self) -> isize {
        1
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
        Err(AutoError::not_modelled("Run in test host", "dc-nm4hb"))
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}
impl AutomationHost for Host {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Reply,
    ) -> Option<Reply> {
        None
    }
    fn with_session(&self, f: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
        let session = self.session.try_borrow().map_err(|_| busy())?;
        f(&session)
    }
    fn with_session_mut(&self, f: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        let mut session = self.session.try_borrow_mut().map_err(|_| busy())?;
        f(&mut session)
    }
}

struct Runner(Rc<Cell<u32>>);
impl Drop for Runner {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}
impl automation::BookRunner for Runner {
    fn run(&self, _: &str, _: &str, _: &[AutoValue]) -> Reply {
        Ok(AutoValue::Empty)
    }
    fn knows(&self, _: &str) -> bool {
        false
    }
    fn invoke(&self, _: &ObjectRef, _: &Call<'_>) -> Reply {
        Ok(AutoValue::Empty)
    }
    fn close(&self) -> Result<bool, AutoError> {
        Ok(true)
    }
    fn keep_sheets(&self, _: Vec<String>) -> Result<(), AutoError> {
        Ok(())
    }
    fn calculate(&self, _: automation::AppCalculate) -> Result<(), AutoError> {
        Ok(())
    }
}

fn book(runtime: &Rc<HostRuntime>, drops: &Rc<Cell<u32>>) -> Rc<WorkbookAutomation> {
    let session = HostSession::open(
        Arc::new(MemorySource::new(
            include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec(),
        )),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    let model = Rc::new(WorkbookAutomation::with_runtime(host.clone(), runtime));
    model.context_changed(&host.session.borrow());
    model.register_owned(Rc::new(Runner(drops.clone())), true);
    model
}

fn count(model: &WorkbookAutomation) -> i32 {
    let app = model.application();
    let books = match model
        .invoke(&app, &call(&app, "Workbooks"))
        .unwrap()
    {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    match model.invoke(&books, &call(&books, "Count")).unwrap() {
        AutoValue::I4(n) => n,
        other => panic!("{other:?}"),
    }
}
fn call<'a>(object: &ObjectRef, name: &str) -> Call<'a> {
    Call {
        interface: object.interface,
        member: Descriptor::get().member(object.interface, name, InvokeKind::Get).unwrap(),
        args: vec![],
        lcid: 0,
    }
}

/// Native-only: opens a workbook from a fixture file.
#[test]
fn two_runtimes_on_one_thread_do_not_cross_talk_and_drop_cleanly() {
    let (a_drops, b_drops) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let a = HostRuntime::new();
    let b = HostRuntime::new();
    let a1 = book(&a, &a_drops);
    let b1 = book(&b, &b_drops);
    let b2 = book(&b, &b_drops);
    assert_eq!((a.open_workbook_count(), b.open_workbook_count()), (1, 2));
    assert_eq!(count(&a1), 1);
    assert_eq!(count(&b1), 2);
    assert_eq!(count(&b2), 2);
    // Workbook identities are per runtime: both runtimes issue 1 first.
    assert_eq!(a1.workbook_identity().unwrap(), b1.workbook_identity().unwrap());

    // Dropping runtime A drops its runner and nothing of B's.
    drop(a1);
    drop(a);
    assert_eq!((a_drops.get(), b_drops.get()), (1, 0));
    assert_eq!(count(&b1), 2);
    drop((b1, b2));
    drop(b);
    assert_eq!(b_drops.get(), 2);
}

fn put(model: &WorkbookAutomation, member: &str, value: AutoValue) {
    let app = model.application();
    let call = Call {
        interface: app.interface,
        member: Descriptor::get().member(app.interface, member, InvokeKind::Put).unwrap(),
        args: vec![value],
        lcid: 0,
    };
    model.invoke(&app, &call).unwrap();
}
fn get(model: &WorkbookAutomation, member: &str) -> AutoValue {
    let app = model.application();
    model.invoke(&app, &call(&app, member)).unwrap()
}

/// dc-0dh68 (HOST_LAYERS 5.4, G2/G4): application state belongs to the runtime, so a macro's
/// `Application.StatusBar` is what a COM client reads, and two runtimes do not share it.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn application_state_is_one_per_runtime() {
    let drops = Rc::new(Cell::new(0));
    let (a, b) = (HostRuntime::new(), HostRuntime::new());
    let (a1, a2, b1) = (book(&a, &drops), book(&a, &drops), book(&b, &drops));

    put(&a1, "StatusBar", AutoValue::text("working"));
    assert_eq!(get(&a2, "StatusBar").as_text().as_deref(), Some("working"));
    assert!(matches!(get(&b1, "StatusBar"), AutoValue::Bool(false)));

    put(&a1, "ScreenUpdating", AutoValue::Bool(false));
    assert!(matches!(get(&a2, "ScreenUpdating"), AutoValue::Bool(false)));
    assert!(matches!(get(&b1, "ScreenUpdating"), AutoValue::Bool(true)));

    put(&a2, "DisplayAlerts", AutoValue::Bool(false));
    assert!(matches!(get(&a1, "DisplayAlerts"), AutoValue::Bool(false)));
    assert!(matches!(get(&b1, "DisplayAlerts"), AutoValue::Bool(true)));

    put(&a2, "DefaultFilePath", AutoValue::text("C:\\work"));
    assert_eq!(get(&a1, "DefaultFilePath").as_text().as_deref(), Some("C:\\work"));
}

fn window_call<'a>(window: &ObjectRef, member: &str, kind: InvokeKind, args: Vec<AutoValue>) -> Call<'a> {
    Call {
        interface: window.interface,
        member: Descriptor::get().member(window.interface, member, kind).unwrap(),
        args,
        lcid: 0,
    }
}

/// dc-1rixo (HOST_LAYERS 5.3): window-level display flags belong to the window, not to the sheet
/// shown in it, and the window table is one per runtime. (Reading a window another workbook's
/// object model made needs the one object model of dc-hsr68.)
/// Native-only: opens a workbook from a fixture file.
#[test]
fn window_flags_belong_to_the_window_not_the_sheet() {
    let drops = Rc::new(Cell::new(0));
    let (a, b) = (HostRuntime::new(), HostRuntime::new());
    let (a1, b1) = (book(&a, &drops), book(&b, &drops));
    let window = |m: &WorkbookAutomation| match get(m, "ActiveWindow") {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let read = |m: &WorkbookAutomation, member: &str| {
        let w = window(m);
        m.invoke(&w, &window_call(&w, member, InvokeKind::Get, vec![])).unwrap()
    };
    let w = window(&a1);
    a1.invoke(&w, &window_call(&w, "DisplayWorkbookTabs", InvokeKind::Put, vec![AutoValue::Bool(false)]))
        .unwrap();
    assert!(matches!(read(&a1, "DisplayWorkbookTabs"), AutoValue::Bool(false)));

    // Activate another sheet: Worksheets.Add makes the new sheet active.
    let app = a1.application();
    let book_ref = match a1.invoke(&app, &call(&app, "ActiveWorkbook")).unwrap() {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let sheets = match a1.invoke(&book_ref, &call(&book_ref, "Worksheets")).unwrap() {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    a1.invoke(&sheets, &window_call(&sheets, "Add", InvokeKind::Method, vec![])).unwrap();
    assert!(matches!(read(&a1, "DisplayWorkbookTabs"), AutoValue::Bool(false)));

    // Another runtime has its own table.
    assert!(matches!(read(&b1, "DisplayWorkbookTabs"), AutoValue::Bool(true)));
}
