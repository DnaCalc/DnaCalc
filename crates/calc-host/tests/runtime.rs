//! dc-nm4hb (HOSTING_API 8.M1): two `HostRuntime`s on one thread keep separate open-workbook
//! registries, and dropping a runtime drops the runners it holds (no leak).
use calc_host::{
    automation::{AutomationHost, HostRuntime, WorkbookAutomation, busy},
    *,
};
use calc_object_model::profile::ApplicationHost;
use calc_value::{CellKey, GridArea};
use calc_host::automation::{Actor, CallerContext, FileOrigin, Grant};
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
    fn keep_sheets(&self, _: Vec<String>, _: String) -> Result<(), AutoError> {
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

fn opened() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

/// dc-87f1t (HOST_LAYERS 5.8): the sessions lent to running events and macros are frames of their runtime's call
/// stack. Loans of two runtimes interleave without hiding each other, a nested loan leaves the outer one reachable,
/// the innermost loan of a workbook serves it, and a frame is gone when its call returns or unwinds.
/// Native-only: opens a workbook from a fixture file and catches a panic.
#[test]
fn lent_sessions_are_frames_of_their_runtimes_call_stack() {
    let drops = Rc::new(Cell::new(0));
    let (a, b) = (HostRuntime::new(), HostRuntime::new());
    let (a1, a2, b1) = (book(&a, &drops), book(&a, &drops), book(&b, &drops));
    let (mut a1_session, mut a2_session, mut b1_session, mut inner) = (opened(), opened(), opened(), opened());
    let address = |session: &HostSession| std::ptr::from_ref(session) as usize;
    let lent = |model: &WorkbookAutomation| model.with_lent_session(|session| address(session));
    let (a1_at, a2_at, b1_at, inner_at) = (address(&a1_session), address(&a2_session), address(&b1_session), address(&inner));
    let all = || [lent(&a1), lent(&b1), lent(&a2)];

    a1.with_event_session(&mut a1_session, false, || {
        assert_eq!(all(), [Some(a1_at), None, None]);
        b1.with_event_session(&mut b1_session, false, || {
            a2.with_event_session(&mut a2_session, false, || {
                assert_eq!(all(), [Some(a1_at), Some(b1_at), Some(a2_at)]);
                a1.with_event_session(&mut inner, false, || assert_eq!(lent(&a1), Some(inner_at)));
                assert_eq!(lent(&a1), Some(a1_at), "the outer loan serves again");
            });
            assert_eq!(all(), [Some(a1_at), Some(b1_at), None]);
            // A session in use is not handed out twice, and a loan made while another is in use works.
            a1.with_lent_session(|_| {
                assert_eq!(lent(&a1), None);
                a2.with_event_session(&mut a2_session, false, || assert_eq!(lent(&a2), Some(a2_at)));
            })
            .unwrap();
        });
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            a2.with_event_session(&mut a2_session, false, || panic!("a handler unwinds"));
        }));
        assert!(unwound.is_err());
        assert_eq!(all(), [Some(a1_at), None, None]);
    });
    assert_eq!(all(), [None; 3]);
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

struct SharedHost {
    session: Rc<RefCell<HostSession>>,
}
impl ApplicationHost for SharedHost {
    fn hwnd(&self) -> isize {
        1
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
        Err(AutoError::not_modelled("Run in test host", "dc-mjtfh"))
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}
impl AutomationHost for SharedHost {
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

/// dc-mjtfh (HOST_LAYERS 5.5): the runtime executes a view command against the workbook's session
/// it holds, with the ingress derived from the actor; the object model reads the same selection,
/// and a refused target changes nothing.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn runtime_executes_a_select_the_object_model_reads() {
    use calc_host::automation::{Actor, ViewCommand};
    use calc_value::{CellKey, GridArea};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());

    let sheet = session.borrow().host().sheets()[0].id();
    let cell = |r, c| CellKey::new(sheet, r, c).unwrap();
    let area = GridArea::new(cell(2, 2), cell(3, 3)).unwrap();
    let selection = Selection { active: Some(cell(2, 2)), areas: vec![area] };

    runtime
        .execute_view(Actor::Hosting, ViewCommand::Select { window: 1, workbook, selection: selection.clone() })
        .unwrap();
    assert_eq!(session.borrow().selection(), selection);
    // dc-gfac4: the selection is the window record's; the session holds no copy of its own.
    assert_eq!(runtime.window_selection(workbook, 1), selection);
    let range = match get(&model, "Selection") {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let address = model.invoke(&range, &window_call(&range, "Address", InvokeKind::Get, vec![])).unwrap();
    assert_eq!(address.as_text().as_deref(), Some("$B$2:$C$3"));

    // A workbook the runtime does not hold is refused and changes nothing.
    assert!(
        runtime
            .execute_view(Actor::Hosting, ViewCommand::Select { window: 1, workbook: workbook + 99, selection: Selection::default() })
            .is_err()
    );
    assert_eq!(session.borrow().selection(), selection);
}

/// dc-mjtfh (HOST_LAYERS 5.5): ingress follows from the actor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ingress_follows_from_the_actor() {
    use calc_host::automation::Actor;
    assert_eq!(Actor::User.ingress(), CommandIngress::UserInterface);
    for actor in [Actor::Macro, Actor::Face, Actor::Hosting, Actor::Agent] {
        assert_eq!(actor.ingress(), CommandIngress::Automation, "{actor:?}");
    }
}

/// dc-9cbv9 (HOST_LAYERS 5.8): the runtime's registry is the calculation domain. A session the runtime
/// holds is a domain member under the same identity; a second runtime on the thread sees none of it;
/// releasing the workbook removes it from the domain.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn runtime_registry_is_the_calculation_domain() {
    let open = || {
        Rc::new(RefCell::new(
            HostSession::open(
                Arc::new(MemorySource::new(calc_host::blank_package())),
                &OpenPolicy::default(),
                HostOptions::default(),
            )
            .unwrap(),
        ))
    };
    let (first, second) = (HostRuntime::new(), HostRuntime::new());
    let (a, b) = (open(), open());
    let (id_a, id_b) = (first.adopt(a.clone()), first.adopt(b.clone()));
    let ids: Vec<u64> = first.calculation_domain().workbook_ids().map(|id| id.get()).collect();
    assert_eq!(ids, vec![id_a, id_b]);
    assert_eq!(second.calculation_domain().workbook_ids().count(), 0, "two runtimes do not cross-talk");
    // The domain lends the very session the holder has: one set, not a copy.
    let id = first.calculation_domain().workbook_ids().next().unwrap();
    let before = a.borrow().host().revision();
    let shared = first.calculation_domain().session(id).unwrap().host().revision();
    assert_eq!(shared, before);
    // Linked calculation over the runtime's own registry.
    {
        let mut domain = first.calculation_domain();
        let ids: Vec<_> = domain.workbook_ids().collect();
        domain.request_calculation(&ids, true).unwrap();
        while !matches!(domain.advance(calc_host::WorkBudget::evaluations(100)), calc_host::DomainProgress::Complete) {}
    }
    first.release_session(1);
    let left: Vec<u64> = first.calculation_domain().workbook_ids().map(|id| id.get()).collect();
    assert_eq!(left, vec![2]);
}

/// Excel counts the worksheets of every open workbook in INFO("numfile"), and SHEETS() its own workbook's
/// (dc-mdn6p.6). A sheet added to the other workbook, and that workbook closing, show at the next recalculation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn info_numfile_counts_the_worksheets_of_all_open_workbooks() {
    let open = || {
        let blank = Arc::new(MemorySource::new(calc_host::blank_package()));
        Rc::new(RefCell::new(HostSession::open(blank, &OpenPolicy::default(), HostOptions::default()).unwrap()))
    };
    let accept = |book: &Rc<RefCell<HostSession>>, intent| assert!(book.borrow_mut().dispatch(intent).accepted());
    let runtime = HostRuntime::new();
    let (a, b) = (open(), open());
    let first = |book: &Rc<RefCell<HostSession>>, column| {
        CellKey::new(book.borrow().host().sheets()[0].id(), 1, column).unwrap()
    };
    let read = |column| {
        let page = project(a.borrow().host(), &ProjectionRequest { cells: vec![first(&a, column)] }).unwrap();
        match page.cells()[0].value() {
            ProjectedValue::Calculated { value, .. } => value.as_number(),
            other => panic!("{other:?}"),
        }
    };
    let (_, other) = (runtime.adopt(a.clone()), runtime.adopt(b.clone()));
    for (column, text) in [(1, "=INFO(\"numfile\")"), (2, "=SHEETS()")] {
        accept(&a, SkinIntent::EnterCell { at: first(&a, column), text: text.into() });
    }
    assert_eq!((read(1), read(2)), (Some(2.0), Some(1.0)));

    let name = calc_doc_model::SheetName::new(calc_value::ExcelText::from_interop_assignment("Other")).unwrap();
    let sheet = calc_doc_model::SheetEdit::Insert {
        key: calc_doc_model::SheetKey::new(2),
        name,
        position: std::num::NonZeroU32::new(2).unwrap(),
    };
    accept(&b, SkinIntent::Edit { edits: vec![CellEdit::Sheet(sheet)] });
    accept(&a, SkinIntent::Recalculate);
    assert_eq!((read(1), read(2)), (Some(3.0), Some(1.0)));

    runtime.release_session(other);
    accept(&a, SkinIntent::Recalculate);
    assert_eq!(read(1), Some(1.0));
}

/// dc-1fbu1 (HOST_LAYERS 5.5): Zoom and Scroll are runtime view commands; the window the object model
/// shows reads what a runtime caller commanded, and a macro's `Window.Zoom` is the same command.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn runtime_zoom_and_scroll_are_what_the_window_reads() {
    use calc_host::automation::{Actor, ViewCommand};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let sheet = session.borrow().host().sheets()[0].id();
    let window = match get(&model, "ActiveWindow") {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let read = |member: &str| {
        model.invoke(&window, &window_call(&window, member, InvokeKind::Get, vec![])).unwrap()
    };

    runtime.execute_view(Actor::Hosting, ViewCommand::Zoom { workbook, window: 1, sheet, percent: 150 }).unwrap();
    runtime.execute_view(Actor::User, ViewCommand::Scroll { workbook, window: 1, sheet, row: 5, column: 3 }).unwrap();
    assert!(matches!(read("Zoom"), AutoValue::I4(150)));
    assert!(matches!(read("ScrollRow"), AutoValue::I4(5)));
    assert!(matches!(read("ScrollColumn"), AutoValue::I4(3)));
    // Out of range is refused and nothing changes.
    assert!(runtime.execute_view(Actor::Hosting, ViewCommand::Zoom { workbook, window: 1, sheet, percent: 9 }).is_err());
    assert!(matches!(read("Zoom"), AutoValue::I4(150)));
    // The object model's setter is the same command.
    model.invoke(&window, &window_call(&window, "Zoom", InvokeKind::Put, vec![AutoValue::I4(80)])).unwrap();
    assert!(matches!(read("Zoom"), AutoValue::I4(80)));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn window_visible_range_uses_only_its_displayed_worksheet() {
    let runtime = HostRuntime::new();
    let bytes = calc_doc::blank_package_for_sheets(&["First", "Second"]).unwrap();
    let session = Rc::new(RefCell::new(
        HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap(),
    ));
    let model = Rc::new(WorkbookAutomation::with_runtime(Rc::new(SharedHost { session: session.clone() }), &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let (sheet, other_sheet) = {
        let held = session.borrow();
        let sheets = held.host().sheets();
        (sheets[0].id(), sheets[1].id())
    };
    let window = obj_of(get(&model, "ActiveWindow"));
    let visible_range = |window: &ObjectRef| {
        model.invoke(window, &window_call(window, "VisibleRange", InvokeKind::Get, vec![]))
    };
    // Without a page that says what it shows, the window's size does.
    let by_size = |window: &ObjectRef| {
        let range = obj_of(visible_range(window).unwrap());
        let address = model.invoke(&range, &call(&range, "Address")).unwrap();
        let address = address.as_text().unwrap();
        assert!(["$A$1:", "$C$5:"].iter().any(|start| address.starts_with(start)) && address != "$C$5:$L$13", "{address}");
    };
    by_size(&window);

    let area = GridArea::new(CellKey::new(sheet, 5, 3).unwrap(), CellKey::new(sheet, 13, 12).unwrap()).unwrap();
    runtime.report_window_visible_range(workbook, 1, Some(area));
    by_size(&window);
    runtime.execute_view(Actor::User, automation::ViewCommand::Scroll { workbook, window: 1, sheet, row: 5, column: 3 }).unwrap();
    let range = obj_of(visible_range(&window).unwrap());
    let address = model.invoke(&range, &call(&range, "Address")).unwrap();
    assert_eq!(address.as_text().as_deref(), Some("$C$5:$L$13"));

    runtime.execute_view(Actor::User, automation::ViewCommand::Activate { workbook, window: 1, sheet: other_sheet }).unwrap();
    by_size(&window);
    runtime.execute_view(Actor::User, automation::ViewCommand::Activate { workbook, window: 1, sheet }).unwrap();

    assert_eq!(runtime.open_window(workbook), Some(2));
    by_size(&obj_of(get(&model, "ActiveWindow")));
    runtime.report_window_visible_range(workbook, 1, None);
    by_size(&window);
}

/// dc-29zzx (HOST_LAYERS 5.5): Zoom and Scroll view commands name the window they act on; a command for window 2
/// changes window 2's record only, window 1 keeps its own, and a window that is not open is refused.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn view_commands_act_on_the_window_they_name() {
    use calc_host::automation::{Actor, ViewCommand};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let sheet = session.borrow().host().sheets()[0].id();
    let first = match get(&model, "ActiveWindow") {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let second = match model.invoke(&first, &window_call(&first, "NewWindow", InvokeKind::Method, vec![])).unwrap() {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let read = |w: &ObjectRef, member: &str| model.invoke(w, &window_call(w, member, InvokeKind::Get, vec![])).unwrap();
    runtime.execute_view(Actor::User, ViewCommand::Zoom { workbook, window: 2, sheet, percent: 150 }).unwrap();
    runtime.execute_view(Actor::User, ViewCommand::Scroll { workbook, window: 2, sheet, row: 9, column: 4 }).unwrap();
    assert!(matches!(read(&second, "Zoom"), AutoValue::I4(150)));
    assert!(matches!(read(&second, "ScrollRow"), AutoValue::I4(9)));
    assert!(matches!(read(&second, "ScrollColumn"), AutoValue::I4(4)));
    assert!(matches!(read(&first, "Zoom"), AutoValue::I4(100)), "window 1 is untouched");
    assert!(matches!(read(&first, "ScrollRow"), AutoValue::I4(1)));
    runtime.execute_view(Actor::User, ViewCommand::Zoom { workbook, window: 1, sheet, percent: 70 }).unwrap();
    assert!(matches!(read(&first, "Zoom"), AutoValue::I4(70)));
    assert!(matches!(read(&second, "Zoom"), AutoValue::I4(150)));
    assert!(runtime.execute_view(Actor::User, ViewCommand::Zoom { workbook, window: 5, sheet, percent: 90 }).is_err());
    assert!(runtime.execute_view(Actor::User, ViewCommand::Zoom { workbook, window: 2, sheet, percent: 9 }).is_err());
    assert_eq!(runtime.window_numbers(workbook), vec![1, 2]);
    assert_eq!(runtime.active_window(workbook), 2, "NewWindow made window 2 the active one");
}

/// dc-hsr68 (HOST_LAYERS 5.4): tracked `Range` leases are one table in the runtime. A range one
/// workbook's caller acquired is a lease in the runtime's table (not that caller's private one), a second
/// caller of the same runtime reads it through the same lease, a second runtime holds none, and a caller
/// that goes away gives its leases back.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn range_leases_are_one_table_in_the_runtime() {
    let drops = Rc::new(Cell::new(0));
    let (a, b) = (HostRuntime::new(), HostRuntime::new());
    let shared = |runtime: &Rc<HostRuntime>| {
        let session = Rc::new(RefCell::new(
            HostSession::open(
                Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
                &OpenPolicy::default(),
                HostOptions::default(),
            )
            .unwrap(),
        ));
        let model = Rc::new(WorkbookAutomation::with_runtime(Rc::new(SharedHost { session: session.clone() }), runtime));
        model.context_changed(&session.borrow());
        model.register_owned(Rc::new(Runner(drops.clone())), true);
        let workbook = model.workbook_identity().unwrap();
        runtime.bind_session(workbook, session.clone());
        let sheet = session.borrow().host().sheets()[0].id();
        let cell = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        runtime
            .execute_view(
                calc_host::automation::Actor::Hosting,
                calc_host::automation::ViewCommand::Select { window: 1, workbook, selection: calc_host::Selection::cell(cell) },
            )
            .unwrap();
        model
    };
    let (a1, a2, _b1) = (shared(&a), shared(&a), shared(&b));
    assert_eq!(a.range_lease_count(), 0);
    let range = match get(&a2, "Selection") {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    assert_eq!(a.range_lease_count(), 1, "the acquisition is a lease in the runtime's table");
    assert_eq!(b.range_lease_count(), 0, "another runtime holds none");
    // The other caller of the runtime reaches the very lease; it takes none of its own.
    // (The runner of this test's workbooks is a stub, so the routed answer itself is `Empty`.)
    a1.invoke(&range, &window_call(&range, "Address", InvokeKind::Get, vec![])).unwrap();
    assert_eq!(a.range_lease_count(), 1);
    drop(a2);
    assert_eq!(a.range_lease_count(), 0, "a caller that goes away gives its leases back");
}

/// dc-r4or6 (HOST_LAYERS 5.3): `NewWindow` gives a workbook a second window with its own flags and the
/// caption `Book:2`; `Windows.Count` counts windows; closing it restores the plain caption.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn new_window_adds_a_window_with_its_own_flags_and_caption() {
    let drops = Rc::new(Cell::new(0));
    let (a, b) = (HostRuntime::new(), HostRuntime::new());
    let (a1, b1) = (book(&a, &drops), book(&b, &drops));
    let object = |value: AutoValue| match value {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let read = |m: &WorkbookAutomation, w: &ObjectRef, member: &str| {
        m.invoke(w, &window_call(w, member, InvokeKind::Get, vec![])).unwrap()
    };
    let count = |m: &WorkbookAutomation| {
        let windows = object(get(m, "Windows"));
        match read(m, &windows, "Count") {
            AutoValue::I4(n) => n,
            other => panic!("{other:?}"),
        }
    };
    let first = object(get(&a1, "ActiveWindow"));
    let plain = read(&a1, &first, "Caption").as_text().unwrap();
    assert!(!plain.contains(':'), "{plain}");
    assert_eq!(count(&a1), 1);

    let second = object(
        a1.invoke(&first, &window_call(&first, "NewWindow", InvokeKind::Method, vec![])).unwrap(),
    );
    assert_eq!(count(&a1), 2);
    assert_eq!(count(&b1), 1, "another runtime has its own windows");
    assert!(matches!(read(&a1, &second, "WindowNumber"), AutoValue::I4(2)));
    assert_eq!(read(&a1, &first, "Caption").as_text().unwrap(), format!("{plain}:1"));
    assert_eq!(read(&a1, &second, "Caption").as_text().unwrap(), format!("{plain}:2"));
    // The new window is the active one, and its flags are its own.
    let active = object(get(&a1, "ActiveWindow"));
    assert!(matches!(read(&a1, &active, "WindowNumber"), AutoValue::I4(2)));
    let workbook = a1.workbook_object().unwrap();
    let collections = [
        object(get(&a1, "Windows")),
        object(read(&a1, &workbook, "Windows")),
    ];
    let item = |windows: &ObjectRef, key| {
        object(a1.invoke(windows, &window_call(windows, "Item", InvokeKind::Get, vec![key])).unwrap())
    };
    for windows in &collections {
        assert_eq!(item(windows, AutoValue::I4(1)), second);
        assert_eq!(item(windows, AutoValue::I4(2)), first);
        assert_eq!(item(windows, AutoValue::text(&format!("{plain}:1"))), first);
    }
    assert!(matches!(read(&a1, &second, "Index"), AutoValue::I4(1)));
    assert!(matches!(read(&a1, &first, "Index"), AutoValue::I4(2)));
    a1.invoke(&second, &window_call(&second, "DisplayWorkbookTabs", InvokeKind::Put, vec![AutoValue::Bool(false)]))
        .unwrap();
    assert!(matches!(read(&a1, &second, "DisplayWorkbookTabs"), AutoValue::Bool(false)));
    assert!(matches!(read(&a1, &first, "DisplayWorkbookTabs"), AutoValue::Bool(true)));

    a1.invoke(&first, &window_call(&first, "Activate", InvokeKind::Method, vec![])).unwrap();
    for windows in &collections {
        assert_eq!(item(windows, AutoValue::I4(1)), first);
        assert_eq!(item(windows, AutoValue::I4(2)), second);
    }
    assert!(matches!(read(&a1, &second, "WindowNumber"), AutoValue::I4(2)));

    a1.invoke(&second, &window_call(&second, "Close", InvokeKind::Method, vec![])).unwrap();
    assert_eq!(count(&a1), 1);
    assert_eq!(read(&a1, &first, "Caption").as_text().unwrap(), plain);
    assert!(a1.invoke(&second, &window_call(&second, "Caption", InvokeKind::Get, vec![])).is_err());
}

/// dc-h23a0: zoom and scroll belong to the window x sheet in the window table, so a second window of the
/// workbook holds its own zoom and scroll for the sheet, and closing it drops them.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn zoom_and_scroll_are_per_window() {
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let a1 = book(&runtime, &drops);
    let object = |value: AutoValue| match value {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let read = |w: &ObjectRef, member: &str| a1.invoke(w, &window_call(w, member, InvokeKind::Get, vec![])).unwrap();
    let put = |w: &ObjectRef, member: &str, n: i32| {
        a1.invoke(w, &window_call(w, member, InvokeKind::Put, vec![AutoValue::I4(n)])).unwrap();
    };
    let first = object(get(&a1, "ActiveWindow"));
    let second = object(a1.invoke(&first, &window_call(&first, "NewWindow", InvokeKind::Method, vec![])).unwrap());
    put(&second, "Zoom", 150);
    put(&second, "ScrollRow", 7);
    assert!(matches!(read(&second, "Zoom"), AutoValue::I4(150)));
    assert!(matches!(read(&second, "ScrollRow"), AutoValue::I4(7)));
    assert!(matches!(read(&first, "Zoom"), AutoValue::I4(100)), "window 1 keeps its own zoom");
    assert!(matches!(read(&first, "ScrollRow"), AutoValue::I4(1)), "window 1 keeps its own scroll");
    put(&first, "Zoom", 80);
    assert!(matches!(read(&second, "Zoom"), AutoValue::I4(150)));
    assert!(matches!(read(&first, "Zoom"), AutoValue::I4(80)));
}

/// dc-r4or6: the window table is the runtime's, not a workbook automation's: a window opened through one
/// automation is counted by another on the same runtime, and a window that is not open has no record.
/// Native-only: opens workbooks from a fixture file.
#[test]
fn window_table_is_shared_by_every_automation_of_the_runtime() {
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let (a1, a2) = (book(&runtime, &drops), book(&runtime, &drops));
    let object = |value: AutoValue| match value {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    };
    let count = |m: &WorkbookAutomation| {
        let windows = object(get(m, "Windows"));
        match m.invoke(&windows, &window_call(&windows, "Count", InvokeKind::Get, vec![])).unwrap() {
            AutoValue::I4(n) => n,
            other => panic!("{other:?}"),
        }
    };
    let before = count(&a1);
    let first = object(get(&a1, "ActiveWindow"));
    let second = object(a2.invoke(&first, &window_call(&first, "NewWindow", InvokeKind::Method, vec![])).unwrap());
    assert_eq!(count(&a1), before + 1, "the other automation counts the window a2 opened");
    a2.invoke(&second, &window_call(&second, "DisplayWorkbookTabs", InvokeKind::Put, vec![AutoValue::Bool(false)]))
        .unwrap();
    assert_eq!(runtime.window_record_count(), 1, "the runtime holds the record the owner wrote");
    a2.invoke(&second, &window_call(&second, "Close", InvokeKind::Method, vec![])).unwrap();
    assert_eq!(count(&a1), before);
    assert_eq!(runtime.window_record_count(), 0, "a closed window leaves no record behind");
}

/// dc-tz46c (ScreenUpdating): the runtime's `Application.ScreenUpdating` is the one value; a session
/// that sets it (RestoreMacroCheckpoint, a skin) changes what the object model reads, and the other way.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn screen_updating_has_one_owner_the_runtime() {
    let runtime = HostRuntime::new();
    let session = HostSession::open(
        Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    let model = Rc::new(WorkbookAutomation::with_runtime(host.clone(), &runtime));
    model.context_changed(&host.session.borrow());
    let read = || matches!(get(&model, "ScreenUpdating"), AutoValue::Bool(true));
    assert!(read());
    host.session.borrow().set_screen_updating(false);
    assert!(!read(), "a session-side change is what the object model reads");
    let app = model.application();
    model.invoke(&app, &window_call(&app, "ScreenUpdating", InvokeKind::Put, vec![AutoValue::Bool(true)])).unwrap();
    assert!(host.session.borrow().screen_updating(), "an object-model change is what the session reads");
}

/// `Application.DefaultFilePath` has one owner (dc-tz46c): the runtime's cell. A directory the application
/// sets on a session, and one a macro assigns, are the value every reader of the runtime sees.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn default_file_path_has_one_owner_the_runtime() {
    let runtime = HostRuntime::new();
    let session = HostSession::open(
        Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    host.session.borrow_mut().set_default_file_path(Some(r"C:\Seed".into()));
    let model = Rc::new(WorkbookAutomation::with_runtime(host.clone(), &runtime));
    model.context_changed(&host.session.borrow());
    let read = || match get(&model, "DefaultFilePath") {
        AutoValue::Text(t) => t.to_string_lossy(),
        other => format!("{other:?}"),
    };
    assert_eq!(read(), r"C:\Seed");
    let app = model.application();
    model
        .invoke(&app, &window_call(&app, "DefaultFilePath", InvokeKind::Put, vec![AutoValue::text(r"C:\Macro")]))
        .unwrap();
    assert_eq!(read(), r"C:\Macro");
    host.session.borrow_mut().set_default_file_path(Some(r"C:\Later".into()));
    assert_eq!(read(), r"C:\Later", "the application's later change is what the object model reads");
}

fn obj_of(value: AutoValue) -> ObjectRef {
    match value {
        AutoValue::Object(o) => o,
        other => panic!("{other:?}"),
    }
}
fn member(model: &WorkbookAutomation, object: &ObjectRef, name: &str, kind: InvokeKind, args: Vec<AutoValue>) -> AutoValue {
    model.invoke(object, &window_call(object, name, kind, args)).unwrap()
}

/// dc-hsr68 (HOST_LAYERS 5.4): the callers of one workbook (a COM client and a VBA project hold two
/// object-model scopes on one session) are one workbook of the runtime: a sheet protection or a
/// `Goto` made through one is what the other reads, and the `Range` a caller acquired is the one
/// lease in the runtime's table. `ThisWorkbook` stays per scope.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn two_callers_of_one_workbook_share_its_state() {
    let runtime = HostRuntime::new();
    let session = HostSession::open(
        Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    let vba = Rc::new(WorkbookAutomation::with_runtime(host.clone(), &runtime));
    vba.context_changed(&host.session.borrow());
    vba.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let com = Rc::new(WorkbookAutomation::with_runtime(host.clone(), &runtime));
    com.context_changed(&host.session.borrow());
    assert_eq!(vba.workbook_identity().unwrap(), com.workbook_identity().unwrap());

    let sheet = |m: &WorkbookAutomation| obj_of(get(m, "ActiveSheet"));
    let (vba_sheet, com_sheet) = (sheet(&vba), sheet(&com));
    assert!(matches!(
        member(&com, &com_sheet, "ProtectContents", InvokeKind::Get, vec![]),
        AutoValue::Bool(false)
    ));
    member(&vba, &vba_sheet, "Protect", InvokeKind::Method, vec![]);
    assert!(matches!(
        member(&com, &com_sheet, "ProtectContents", InvokeKind::Get, vec![]),
        AutoValue::Bool(true)
    ));

    // One lease: a Range the VBA scope acquired and the COM scope releases leaves the table empty.
    let before = runtime.range_lease_count();
    let range = obj_of(member(&vba, &vba_sheet, "Range", InvokeKind::Get, vec![AutoValue::text("C3:D4")]));
    assert_eq!(runtime.range_lease_count(), before + 1);
    let app = vba.application();
    member(&vba, &app, "Goto", InvokeKind::Method, vec![AutoValue::Object(range)]);
    // Goto with no Reference goes back to what was selected before, whichever scope went on from there: the cell the
    // workbook opened on, and then the area again.
    for (scope, back) in [(&com, "$A$1"), (&vba, "$C$3:$D$4")] {
        member(scope, &scope.application(), "Goto", InvokeKind::Method, vec![]);
        let selection = obj_of(get(&com, "Selection"));
        assert_eq!(member(&com, &selection, "Address", InvokeKind::Get, vec![]).as_text().as_deref(), Some(back));
    }

    // A macro of the VBA scope holds the session and calls an add-in, whose scope reads and writes through that loan.
    let mut held = host.session.borrow_mut();
    vba.with_event_session(&mut held, false, || {
        assert!(vba.is_lent() && !com.is_lent());
        member(&com, &com_sheet, "Unprotect", InvokeKind::Method, vec![]);
        let cell = obj_of(member(&com, &com_sheet, "Range", InvokeKind::Get, vec![AutoValue::text("C3")]));
        member(&com, &cell, "Value", InvokeKind::Put, vec![AutoValue::R8(7.0)]);
        assert!(matches!(member(&vba, &cell, "Value2", InvokeKind::Get, vec![]), AutoValue::R8(7.0)));
    });
}

/// dc-w9w0r: a workbook's file name is the runtime's record of it, not a scope's cache: a Save As the VBA scope
/// reports is what the COM scope matches a workbook qualifier against at once.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn file_name_is_the_runtimes_record_of_the_workbook() {
    let runtime = HostRuntime::new();
    let session = HostSession::open(
        Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    let vba = Rc::new(WorkbookAutomation::with_runtime(host.clone(), &runtime));
    vba.context_changed(&host.session.borrow());
    let com = Rc::new(WorkbookAutomation::with_runtime(host.clone(), &runtime));
    com.context_changed(&host.session.borrow());
    vba.set_full_name("C:\\data\\Renamed.xlsx");
    // Read outside any access, so no session refresh hides a stale scope.
    assert!(com.matches_workbook_name("Renamed.xlsx").unwrap());
    assert!(!com.matches_workbook_name("Book1").unwrap());
}

/// dc-rnn68 (HOST_LAYERS 5.5, 5.6, G10, G12): a macro's `StatusBar` and `Range.Copy` are application commands the
/// runtime executes and publishes on its one change feed; every subscriber (a page connection is one) receives
/// them, `ScreenUpdating = False` withholds the view events (the marked copy) but not the status, and the reset
/// the session does at a macro's end releases them.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn status_bar_and_marked_copy_reach_every_subscriber_through_the_runtime_feed() {
    use calc_host::automation::{Actor, AppCommand, RuntimeEvent};
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let a1 = book(&runtime, &drops);
    let (page, other) = (runtime.subscribe(), runtime.subscribe());
    let sheet = obj_of(get(&a1, "ActiveSheet"));
    let range = |at: &str| obj_of(member(&a1, &sheet, "Range", InvokeKind::Get, vec![AutoValue::text(at)]));

    put(&a1, "StatusBar", AutoValue::text("working"));
    member(&a1, &range("B2:C3"), "Copy", InvokeKind::Method, vec![]);
    for subscriber in [&page, &other] {
        let batch: Vec<_> = subscriber.next_batch().into_iter().map(|e| e.event).collect();
        match batch.as_slice() {
            [RuntimeEvent::StatusBar(Some(text)), RuntimeEvent::CopyMark(Some(mark))] => {
                assert_eq!(text, "working");
                assert_eq!((mark.top, mark.left, mark.bottom, mark.right, mark.cut), (2, 2, 3, 3, false));
            }
            other => panic!("{other:?}"),
        }
        assert!(subscriber.next_batch().is_empty());
    }

    // ScreenUpdating False: the status passes, the marked copy waits.
    put(&a1, "ScreenUpdating", AutoValue::Bool(false));
    put(&a1, "StatusBar", AutoValue::text("two"));
    member(&a1, &range("D4"), "Cut", InvokeKind::Method, vec![]);
    put(&a1, "CutCopyMode", AutoValue::Bool(false));
    let batch: Vec<_> = page.next_batch().into_iter().map(|e| e.event).collect();
    assert!(
        matches!(batch.as_slice(), [RuntimeEvent::ScreenUpdating(false), RuntimeEvent::StatusBar(Some(t))] if t == "two"),
        "{batch:?}"
    );
    // The macro ends: the session resets ScreenUpdating (RestoreMacroCheckpoint's path) and the page gets both marks.
    runtime.execute_app(Actor::Hosting, AppCommand::SetScreenUpdating(true)).unwrap();
    let batch: Vec<_> = page.next_batch().into_iter().map(|e| e.event).collect();
    assert!(
        matches!(
            batch.as_slice(),
            [RuntimeEvent::CopyMark(Some(m)), RuntimeEvent::CopyMark(None), RuntimeEvent::ScreenUpdating(true)] if m.cut
        ),
        "{batch:?}"
    );
    // A subscriber that went away stops receiving.
    drop(other);
    put(&a1, "StatusBar", AutoValue::Bool(false));
    assert!(matches!(
        page.next_batch().into_iter().map(|e| e.event).collect::<Vec<_>>().as_slice(),
        [RuntimeEvent::StatusBar(None)]
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn addin_compatibility_the_application_caption_is_shared_within_one_runtime() {
    use calc_host::automation::RuntimeEvent;

    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let first = book(&runtime, &drops);
    let second = book(&runtime, &drops);
    let separate = HostRuntime::new();
    let isolated = book(&separate, &drops);
    let feed = runtime.subscribe();

    assert_eq!(get(&first, "Caption").as_text().as_deref(), Some("Microsoft Excel"));
    put(&first, "Caption", AutoValue::text("Caption witness"));
    assert_eq!(get(&second, "Caption").as_text().as_deref(), Some("Caption witness"));
    assert_eq!(get(&isolated, "Caption").as_text().as_deref(), Some("Microsoft Excel"));
    let events = feed.next_batch();
    assert!(matches!(events.as_slice(), [event]
        if matches!(&event.event, RuntimeEvent::Caption(Some(text)) if text.to_string_lossy() == "Caption witness")
    ));
    put(&second, "Caption", AutoValue::text("Caption witness"));
    assert!(feed.next_batch().is_empty());
    put(&second, "Caption", AutoValue::text(""));
    assert_eq!(get(&first, "Caption").as_text().as_deref(), Some("Microsoft Excel"));
    assert!(matches!(feed.next_batch().as_slice(),
        [event] if event.event == RuntimeEvent::Caption(None)
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn application_reference_style_is_shared_within_one_runtime() {
    use calc_host::automation::RuntimeEvent;
    use calc_object_model::geometry::ReferenceStyle;

    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let first = book(&runtime, &drops);
    let second = book(&runtime, &drops);
    let separate = HostRuntime::new();
    let isolated = book(&separate, &drops);
    let feed = runtime.subscribe();

    assert!(matches!(get(&first, "ReferenceStyle"), AutoValue::I4(1)));
    put(&first, "ReferenceStyle", AutoValue::I4(-4150));
    assert!(matches!(get(&second, "ReferenceStyle"), AutoValue::I4(-4150)));
    assert!(matches!(get(&isolated, "ReferenceStyle"), AutoValue::I4(1)));
    assert!(matches!(feed.next_batch().as_slice(), [event]
        if event.event == RuntimeEvent::ReferenceStyle(ReferenceStyle::R1C1)
    ));
    put(&second, "ReferenceStyle", AutoValue::I4(-4150));
    assert!(feed.next_batch().is_empty());

    let app = second.application();
    let invalid = Call {
        interface: app.interface,
        member: Descriptor::get().member(app.interface, "ReferenceStyle", InvokeKind::Put).unwrap(),
        args: vec![AutoValue::I4(11)],
        lcid: 0,
    };
    assert!(matches!(second.invoke(&app, &invalid), Err(AutoError::Excel { .. })));
    assert!(matches!(get(&first, "ReferenceStyle"), AutoValue::I4(-4150)));
    assert!(feed.next_batch().is_empty());

    put(&second, "ReferenceStyle", AutoValue::I4(1));
    assert!(matches!(get(&first, "ReferenceStyle"), AutoValue::I4(1)));
    assert!(matches!(feed.next_batch().as_slice(), [event]
        if event.event == RuntimeEvent::ReferenceStyle(ReferenceStyle::A1)
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn application_default_save_format_is_xlsx() {
    let runtime = HostRuntime::new();
    let model = book(&runtime, &Rc::new(Cell::new(0)));

    assert!(matches!(get(&model, "DefaultSaveFormat"), AutoValue::I4(51)));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn office_focus_cell_tracks_the_application_toggle() {
    use calc_host::automation::{AppCommand, RuntimeEvent};

    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let first = book(&runtime, &drops);
    let second = book(&runtime, &drops);
    let separate = HostRuntime::new();
    let isolated = book(&separate, &drops);
    let feed = runtime.subscribe();
    let command = |model: &WorkbookAutomation, name, control| {
        let AutoValue::Object(bars) = get(model, "CommandBars") else {
            panic!("Application.CommandBars did not return an object");
        };
        model.invoke(&bars, &Call {
            interface: bars.interface,
            member: Descriptor::get().member(bars.interface, name, InvokeKind::Method).unwrap(),
            args: vec![AutoValue::text(control)],
            lcid: 0,
        })
    };
    let pressed = |model: &WorkbookAutomation| {
        let AutoValue::Bool(pressed) = command(model, "GetPressedMso", "FocusActiveCell").unwrap() else {
            panic!("GetPressedMso did not return a Boolean");
        };
        pressed
    };

    assert!(!pressed(&first));
    assert!(matches!(command(&first, "ExecuteMso", "FocusActiveCell"), Ok(AutoValue::Empty)));
    assert!(pressed(&second));
    assert!(!pressed(&isolated));
    assert!(matches!(feed.next_batch().as_slice(), [event]
        if event.event == RuntimeEvent::FocusCell(true)));
    assert!(command(&second, "ExecuteMso", "NotAFocusCellCommand").is_err());
    assert!(pressed(&first));
    command(&second, "ExecuteMso", "FocusActiveCell").unwrap();
    assert!(!pressed(&first));
    runtime.execute_app(Actor::User, AppCommand::SetFocusCell(true)).unwrap();
    assert!(pressed(&first));
    assert!(!pressed(&isolated));

    // How an add-in asks whether the ribbon can be used now.
    let answer = |name, control| command(&first, name, control);
    assert!(matches!(answer("GetEnabledMso", "FileNewDefault"), Ok(AutoValue::Bool(true))));
    assert!(matches!(answer("GetVisibleMso", "Bold"), Ok(AutoValue::Bool(true))));
    assert!(matches!(answer("GetPressedMso", "Bold"), Ok(AutoValue::Bool(false))));
    assert_eq!(answer("GetEnabledMso", "NoSuchControl").unwrap_err().number(), 5);
    // The names go by their case, and a macro's own changes can't be undone from the ribbon.
    assert_eq!(answer("GetVisibleMso", "bold").unwrap_err().number(), 5);
    assert!(matches!(answer("GetEnabledMso", "Undo"), Ok(AutoValue::Bool(false))));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn application_cursor_keeps_its_pointer_until_changed() {
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let first = book(&runtime, &drops);
    let second = book(&runtime, &drops);
    let separate = HostRuntime::new();
    let isolated = book(&separate, &drops);
    let feed = runtime.subscribe();

    assert!(matches!(get(&first, "Cursor"), AutoValue::I4(-4143)));
    for pointer in [2, 3, 1, -4143] {
        put(&first, "Cursor", AutoValue::I4(pointer));
        assert!(matches!(get(&second, "Cursor"), AutoValue::I4(actual) if actual == pointer));
        assert!(matches!(get(&isolated, "Cursor"), AutoValue::I4(-4143)));
        assert_eq!(feed.next_batch().len(), 1);
        put(&second, "Cursor", AutoValue::I4(pointer));
        assert!(feed.next_batch().is_empty());
    }
    let app = second.application();
    let invalid = Call {
        interface: app.interface,
        member: Descriptor::get().member(app.interface, "Cursor", InvokeKind::Put).unwrap(),
        args: vec![AutoValue::I4(88)],
        lcid: 0,
    };
    assert!(matches!(
        second.invoke(&app, &invalid),
        Err(AutoError::Excel { number: 1004, .. })
    ));
    assert!(matches!(get(&first, "Cursor"), AutoValue::I4(-4143)));
    assert!(feed.next_batch().is_empty());
}

/// dc-nddci (HOST_LAYERS 5.8, review F4): the session resets ScreenUpdating itself when a macro's checkpoint is
/// restored (`HostSession::set_screen_updating`); the feed still tells every subscriber, once, after the marks
/// it withheld.
/// Native-only: opens a workbook from a fixture file.
pub(super) fn a_session_side_screen_updating_reset_is_published_on_the_feed() {
    use calc_host::automation::{Actor, AppCommand, RuntimeEvent};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let a1 = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    a1.context_changed(&session.borrow());
    a1.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    runtime.bind_session(a1.workbook_identity().unwrap(), session.clone());
    let page = runtime.subscribe();
    put(&a1, "ScreenUpdating", AutoValue::Bool(false));
    let first: Vec<_> = page.next_batch().into_iter().map(|e| e.event).collect();
    assert!(matches!(first.as_slice(), [RuntimeEvent::ScreenUpdating(false)]), "{first:?}");
    session.borrow().set_screen_updating(true);
    let batch: Vec<_> = page.next_batch().into_iter().map(|e| e.event).collect();
    assert!(matches!(batch.as_slice(), [RuntimeEvent::ScreenUpdating(true)]), "{batch:?}");
    assert!(page.next_batch().is_empty(), "published once");
    // An explicit command and the cell agree: nothing is published twice.
    runtime.execute_app(Actor::Hosting, AppCommand::SetScreenUpdating(false)).unwrap();
    let batch: Vec<_> = page.next_batch().into_iter().map(|e| e.event).collect();
    assert!(matches!(batch.as_slice(), [RuntimeEvent::ScreenUpdating(false)]), "{batch:?}");
}

/// dc-nddci (HOST_LAYERS 5.8): a handler running under the workbook's session loan (a VBA `SelectionChange`
/// handler) that issues a runtime view command on the same workbook is served through that loan, not refused as busy.
/// Native-only: the object model is driven through its descriptor.
pub(super) fn a_handler_can_run_a_view_command_on_its_own_workbook() {
    use calc_host::automation::{Actor, ViewCommand};
    use calc_value::CellKey;
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let sheet = session.borrow().host().sheets()[0].id();
    let at = CellKey::new(sheet, 4, 4).unwrap();
    let result = {
        let mut held = session.borrow_mut();
        model.with_event_session(&mut held, false, || {
            runtime.execute_view(Actor::Macro, ViewCommand::Select { window: 1, workbook, selection: Selection::cell(at) })
        })
    };
    result.expect("served through the handler's loan");
    assert_eq!(session.borrow().selection().active, Some(at));
}

/// A host with no workbook: every session access is refused.
struct NoWorkbook;
impl ApplicationHost for NoWorkbook {
    fn hwnd(&self) -> isize {
        1
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
        Err(AutoError::Disconnected)
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}
impl AutomationHost for NoWorkbook {
    fn with_invocation(&self, _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Reply) -> Option<Reply> {
        None
    }
    fn with_session(&self, _: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
        Err(AutoError::Disconnected)
    }
    fn with_session_mut(&self, _: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        Err(AutoError::Disconnected)
    }
}

/// dc-hsr68 (nrv1 review): the application-level collections (`Workbooks`, `Application.Windows`) need no workbook,
/// so an object model that holds none (a runtime with no workbook open, a face made before the first `Workbooks.Add`)
/// answers them; a workbook-less caller of a runtime that has one sees it.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn application_collections_answer_on_a_runtime_with_no_workbook() {
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let bare = Rc::new(WorkbookAutomation::with_runtime(Rc::new(NoWorkbook), &runtime));
    // No snapshot: nothing was ever connected to this object model.
    assert_eq!(count(&bare), 0);
    let app = bare.application();
    let windows = obj_of(member(&bare, &app, "Windows", InvokeKind::Get, vec![]));
    assert!(matches!(member(&bare, &windows, "Count", InvokeKind::Get, vec![]), AutoValue::I4(0)));
    // Workbooks.Add without a factory is a typed refusal, not a disconnected object model.
    let books = obj_of(member(&bare, &app, "Workbooks", InvokeKind::Get, vec![]));
    let added = bare.invoke(&books, &window_call(&books, "Add", InvokeKind::Method, vec![]));
    assert!(matches!(added, Err(AutoError::NotModelled { .. })), "{added:?}");

    let b1 = book(&runtime, &drops);
    assert_eq!(count(&bare), 1);
    assert_eq!(count(&b1), 1);
}

/// dc-hsr68 (HOST_LAYERS 5.4): each object-model scope carries the actor it speaks for, so one feed tells a macro's
/// `StatusBar` from a COM client's.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn each_scope_speaks_for_its_own_actor() {
    use calc_host::automation::Actor;
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let vba = book(&runtime, &drops);
    vba.set_actor(Actor::Macro);
    let com = book(&runtime, &drops);
    assert_eq!((vba.actor(), com.actor()), (Actor::Macro, Actor::Face));
    let feed = runtime.subscribe();
    put(&vba, "StatusBar", AutoValue::text("from a macro"));
    put(&com, "StatusBar", AutoValue::text("from com"));
    let actors: Vec<_> = feed.next_batch().into_iter().map(|e| e.actor).collect();
    assert_eq!(actors, [Actor::Macro, Actor::Face]);
}

/// dc-hsr68 acceptance: `ThisWorkbook` differs per scope while `ActiveWorkbook` is the runtime's one answer, and a
/// `Range` a scope acquires is one lease in the runtime's table that its own release gives back.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn this_workbook_differs_per_scope_and_active_workbook_does_not() {
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let (first, second) = (book(&runtime, &drops), book(&runtime, &drops));
    let name = |m: &WorkbookAutomation, member_name: &str| {
        let workbook = obj_of(get(m, member_name));
        member(m, &workbook, "Name", InvokeKind::Get, vec![]).as_text()
    };
    assert_eq!(name(&first, "ThisWorkbook"), name(&first, "ThisWorkbook"));
    assert!(name(&first, "ThisWorkbook").is_some());
    assert_ne!(
        obj_of(get(&first, "ThisWorkbook")).key,
        obj_of(get(&second, "ThisWorkbook")).key,
        "two scopes of two workbooks"
    );
    // The second book was opened last and is the active one (a call on the first is routed to it, which a stub
    // runner cannot answer, so the active workbook is read from the second scope).
    assert_eq!(obj_of(get(&second, "ActiveWorkbook")).key, obj_of(get(&second, "ThisWorkbook")).key);

    let sheet = obj_of(get(&second, "ActiveSheet"));
    let before = runtime.range_lease_count();
    let range = obj_of(member(&second, &sheet, "Range", InvokeKind::Get, vec![AutoValue::text("A1")]));
    assert_eq!(runtime.range_lease_count(), before + 1);
    second.released(&range);
    assert_eq!(runtime.range_lease_count(), before);
}

/// `Application.EnableEvents` has one owner (dc-tz46c): the runtime's cell. A macro in one workbook switching it
/// off is what the other workbook's object model and the other workbook's session see; two runtimes do not share it.
/// Native-only: opens workbooks from a fixture file.
#[test]
fn enable_events_has_one_owner_the_runtime() {
    let open = |runtime: &Rc<HostRuntime>| {
        let session = HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let host = Rc::new(Host { session: RefCell::new(session) });
        let model = Rc::new(WorkbookAutomation::with_runtime(host.clone(), runtime));
        model.context_changed(&host.session.borrow());
        (model, host)
    };
    let (a, b) = (HostRuntime::new(), HostRuntime::new());
    let (a1, h1) = open(&a);
    let (a2, h2) = open(&a);
    let (b1, h3) = open(&b);
    put(&a1, "EnableEvents", AutoValue::Bool(false));
    assert!(matches!(get(&a2, "EnableEvents"), AutoValue::Bool(false)));
    assert!(!h2.session.borrow().workbook_events_enabled(), "the other workbook's session reads the runtime's switch");
    assert!(matches!(get(&b1, "EnableEvents"), AutoValue::Bool(true)));
    assert!(h3.session.borrow().workbook_events_enabled());
    h2.session.borrow_mut().set_workbook_events_enabled(true);
    assert!(matches!(get(&a1, "EnableEvents"), AutoValue::Bool(true)), "a session-side change is what the object model reads");
    assert!(h1.session.borrow().workbook_events_enabled());
}

/// dc-s684m (3): a sheet the object model adds becomes the active one, and that selection reaches the runtime's feed
/// like a `Range.Select` does.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn adding_a_worksheet_announces_the_selection_it_makes() {
    use calc_host::automation::RuntimeEvent;
    let drops = Rc::new(Cell::new(0));
    let runtime = HostRuntime::new();
    let model = book(&runtime, &drops);
    let feed = runtime.subscribe();
    let app = model.application();
    let workbook = obj_of(member(&model, &app, "ActiveWorkbook", InvokeKind::Get, vec![]));
    let sheets = obj_of(member(&model, &workbook, "Worksheets", InvokeKind::Get, vec![]));
    model.invoke(&sheets, &window_call(&sheets, "Add", InvokeKind::Method, vec![])).unwrap();
    let selections = feed
        .next_batch()
        .into_iter()
        .filter(|entry| matches!(entry.event, RuntimeEvent::Selection { .. }))
        .count();
    assert_eq!(selections, 1);
}

/// dc-o8nc0: a macro's `Range.Select` and a runtime `Select` are one selection of the one session: the object
/// model reads what either made, each raises `SelectionChange` once, and the feed carries each once.
/// Native-only: the object model is driven through its descriptor.
#[test]
fn macro_and_runtime_select_show_one_selection_and_raise_selection_change_once_each() {
    use calc_host::automation::{Actor, RuntimeEvent, ViewCommand};
    use calc_value::{CellKey, GridArea};
    struct Counter(Rc<RefCell<usize>>);
    impl WorkbookEventObserver for Counter {
        fn selection_changed(&self, _: &mut HostSession, _: calc_value::SheetId, _: &[GridArea]) -> Result<(), String> {
            *self.0.borrow_mut() += 1;
            Ok(())
        }
    }
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let changes = Rc::new(RefCell::new(0usize));
    session.borrow_mut().add_workbook_event_observer(Rc::new(Counter(changes.clone())));
    let feed = runtime.subscribe();
    let sheet = session.borrow().host().sheets()[0].id();
    let cell = |r, c| CellKey::new(sheet, r, c).unwrap();
    let shown = || {
        let selection = obj_of(get(&model, "Selection"));
        member(&model, &selection, "Address", InvokeKind::Get, vec![]).as_text().unwrap().to_string()
    };
    let announced = || feed.next_batch().into_iter().filter(|e| matches!(e.event, RuntimeEvent::Selection { .. })).count();

    let active = obj_of(get(&model, "ActiveSheet"));
    let range = obj_of(member(&model, &active, "Range", InvokeKind::Get, vec![AutoValue::text("B2")]));
    member(&model, &range, "Select", InvokeKind::Method, vec![]);
    assert_eq!(shown(), "$B$2");
    assert_eq!(session.borrow().selection().active, Some(cell(2, 2)));
    assert_eq!((*changes.borrow(), announced()), (1, 1), "macro select");

    runtime.execute_view(Actor::Hosting, ViewCommand::Select { window: 1, workbook, selection: Selection::cell(cell(3, 3)) }).unwrap();
    assert_eq!(shown(), "$C$3");
    assert_eq!((*changes.borrow(), announced()), (2, 1), "runtime select");
}

/// dc-o8nc0 (2): activating a sheet and freezing panes are view commands: the runtime brings a sheet back with the
/// selection it last held, announces the selection once, and stores the freeze.
/// Native-only: the object model is driven through its descriptor.
#[test]
fn activate_and_freeze_are_view_commands() {
    use calc_host::automation::{Actor, RuntimeEvent, ViewCommand};
    use calc_value::{CellKey, GridArea};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let first = session.borrow().host().sheets()[0].id();
    // Worksheets.Add makes a second sheet the active one.
    let book = obj_of(get(&model, "ActiveWorkbook"));
    let sheets = obj_of(member(&model, &book, "Worksheets", InvokeKind::Get, vec![]));
    member(&model, &sheets, "Add", InvokeKind::Method, vec![]);
    let at = CellKey::new(first, 3, 2).unwrap();
    // Leave a selection on the first sheet by selecting there, then go to the second sheet again.
    runtime.execute_view(Actor::Hosting, ViewCommand::Select { window: 1, workbook, selection: Selection::cell(at) }).unwrap();
    let second = session
        .borrow()
        .host()
        .sheets()
        .iter()
        .map(|s| s.id())
        .find(|id| *id != first)
        .expect("a second sheet");
    runtime.execute_view(Actor::Hosting, ViewCommand::Activate { workbook, window: 1, sheet: second }).unwrap();
    assert_eq!(session.borrow().selection().active.map(|c| c.sheet()), Some(second));
    let feed = runtime.subscribe();
    runtime.execute_view(Actor::Hosting, ViewCommand::Activate { workbook, window: 1, sheet: first }).unwrap();
    assert_eq!(session.borrow().selection().active, Some(at), "the sheet comes back with the selection it held");
    let selections = feed.next_batch().into_iter().filter(|e| matches!(e.event, RuntimeEvent::Selection { .. })).count();
    assert_eq!(selections, 1);
    let _ = GridArea::cell(at);

    runtime.execute_view(Actor::Hosting, ViewCommand::Freeze { workbook, sheet: first, rows: 2, columns: 1 }).unwrap();
    let frozen = session.borrow().host().sheet_view(first).and_then(|v| v.frozen);
    assert!(frozen.is_some(), "the freeze is stored");
    runtime.execute_view(Actor::Hosting, ViewCommand::Freeze { workbook, sheet: first, rows: 0, columns: 0 }).unwrap();
    assert!(session.borrow().host().sheet_view(first).and_then(|v| v.frozen).is_none());
}

/// dc-6974d: Activate names a window; window 2's active sheet follows its own selection (with the one each sheet
/// last held there) and window 1 keeps its sheet; a window that is not open is refused.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn activate_names_a_window_and_each_window_keeps_its_own_active_sheet() {
    use calc_host::automation::{Actor, ViewCommand};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(
        HostSession::open(
            Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    ));
    let host = Rc::new(SharedHost { session: session.clone() });
    let model = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
    model.context_changed(&session.borrow());
    model.register_owned(Rc::new(Runner(Rc::new(Cell::new(0)))), true);
    let workbook = model.workbook_identity().unwrap();
    runtime.bind_session(workbook, session.clone());
    let first = session.borrow().host().sheets()[0].id();
    let book = obj_of(get(&model, "ActiveWorkbook"));
    let sheets = obj_of(member(&model, &book, "Worksheets", InvokeKind::Get, vec![]));
    member(&model, &sheets, "Add", InvokeKind::Method, vec![]);
    let second = session.borrow().host().sheets().iter().map(|s| s.id()).find(|id| *id != first).expect("a second sheet");
    let window = obj_of(get(&model, "ActiveWindow"));
    let second_window = obj_of(member(&model, &window, "NewWindow", InvokeKind::Method, vec![]));
    let on = |n: u32| runtime.window_selection(workbook, n).active.map(|c| c.sheet());
    assert_eq!(on(1), Some(second));
    assert_eq!(on(2), Some(second), "the new window starts on window 1's sheet");

    runtime.execute_view(Actor::User, ViewCommand::Activate { workbook, window: 2, sheet: first }).unwrap();
    assert_eq!(on(2), Some(first));
    assert_eq!(on(1), Some(second), "window 1 keeps its sheet");
    assert_eq!(session.borrow().selection().active.map(|c| c.sheet()), Some(second));
    let selected_tab = |window: &ObjectRef| {
        let collection = obj_of(member(&model, window, "SelectedSheets", InvokeKind::Get, vec![]));
        let selected = obj_of(member(&model, &collection, "Item", InvokeKind::Get, vec![AutoValue::I4(1)]));
        let calc_object_model::ObjectKey::Worksheet { sheet, .. } = selected.key else {
            panic!("expected a selected worksheet");
        };
        sheet
    };
    assert_eq!(selected_tab(&window), second);
    assert_eq!(selected_tab(&second_window), first);

    let at = CellKey::new(first, 3, 2).unwrap();
    runtime.execute_view(Actor::User, ViewCommand::Select { workbook, window: 2, selection: Selection::cell(at) }).unwrap();
    runtime.execute_view(Actor::User, ViewCommand::Activate { workbook, window: 2, sheet: second }).unwrap();
    assert_eq!(on(2), Some(second));
    runtime.execute_view(Actor::User, ViewCommand::Activate { workbook, window: 2, sheet: first }).unwrap();
    assert_eq!(runtime.window_selection(workbook, 2).active, Some(at), "the sheet comes back with the selection window 2 held");
    let feed = runtime.subscribe();
    runtime.execute_view(Actor::User, ViewCommand::Activate { workbook, window: 2, sheet: first }).unwrap();
    assert!(feed.next_batch().is_empty(), "the active sheet already is a no-op");
    assert!(runtime.execute_view(Actor::User, ViewCommand::Activate { workbook, window: 7, sheet: first }).is_err());
}

fn book_as(runtime: &Rc<HostRuntime>, context: CallerContext) -> Rc<WorkbookAutomation> {
    book_with_sheet(runtime, context).0
}

fn book_with_sheet(runtime: &Rc<HostRuntime>, context: CallerContext) -> (Rc<WorkbookAutomation>, calc_value::SheetId) {
    let session = HostSession::open(
        Arc::new(MemorySource::new(include_bytes!("fixtures/dc_09v/formats.xlsx").to_vec())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let host = Rc::new(Host { session: RefCell::new(session) });
    let model = Rc::new(WorkbookAutomation::with_caller(host.clone(), runtime, context));
    model.context_changed(&host.session.borrow());
    let sheet = host.session.borrow().host().sheets()[0].id();
    (model, sheet)
}

/// dc-s5etu acceptance: a Guarded downloaded `.xlsm` and an Unguarded `.xlam` share one runtime without sharing
/// reach (`Application.Run` reaches the file system: refused in Guarded), and a downloaded file stays Guarded
/// whatever level it was given until a person approves it. `ThisWorkbook` differs per scope.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn a_guarded_download_and_an_unguarded_add_in_share_a_runtime_without_sharing_reach() {
    use calc_object_model::policy::MacroSecurity;
    let runtime = HostRuntime::new();
    let xlsm = book_as(&runtime, CallerContext::new(Actor::Macro, Grant::new(MacroSecurity::Unguarded, FileOrigin::Internet)));
    let xlam = book_as(&runtime, CallerContext::new(Actor::Macro, Grant::new(MacroSecurity::Unguarded, FileOrigin::Local)));
    let run = |model: &WorkbookAutomation| {
        let app = model.application();
        let member = Descriptor::get().member(app.interface, "Run", InvokeKind::Method).unwrap();
        model.invoke(&app, &Call { interface: app.interface, member, args: vec![AutoValue::text("M")], lcid: 0 })
    };
    assert!(matches!(run(&xlsm), Err(AutoError::PolicyDenied { capability: "fs.read", number: 70, .. })));
    assert!(!matches!(run(&xlam), Err(AutoError::PolicyDenied { .. })));
    assert_ne!(obj_of(get(&xlsm, "ThisWorkbook")).key, obj_of(get(&xlam, "ThisWorkbook")).key);

    let mut approved = xlsm.context();
    approved.grant.approved = true;
    xlsm.set_context(approved);
    assert!(!matches!(run(&xlsm), Err(AutoError::PolicyDenied { .. })));
    assert_eq!(xlsm.actor(), Actor::Macro);
}

/// dc-s5etu: the invocation's cell is what `Application.Caller` answers for a scope invoked from a cell's formula.
/// Native-only: opens a workbook from a fixture file.
#[test]
fn caller_answers_the_invoking_cell() {
    let runtime = HostRuntime::new();
    let (model, session_sheet) = book_with_sheet(&runtime, CallerContext::default());
    assert!(matches!(get(&model, "Caller"), AutoValue::Error(2023)));
    let cell = CellKey::new(session_sheet, 1, 1).unwrap();
    model.set_context(model.context().invoked_from(cell));
    let range = obj_of(get(&model, "Caller"));
    assert_eq!(member(&model, &range, "Address", InvokeKind::Get, vec![]).as_text().as_deref(), Some("$A$1"));
}

/// dc-svebc (review F5): a subscriber that never drains does not grow the feed without limit. The queue keeps the
/// newest events (each kind of event supersedes the one before it), so the last status is still the latest.
/// Native-only: opens a workbook from a fixture file.
pub(super) fn a_subscriber_that_never_drains_holds_a_bounded_queue() {
    use calc_host::automation::{Actor, AppCommand, RuntimeEvent};
    let runtime = HostRuntime::new();
    let idle = runtime.subscribe();
    for n in 0..20_000u32 {
        runtime.execute_app(Actor::Hosting, AppCommand::SetStatusBar(Some(format!("step {n}")))).unwrap();
    }
    let batch = idle.next_batch();
    assert!(batch.len() <= 4096, "{} events queued", batch.len());
    assert!(matches!(&batch.last().unwrap().event, RuntimeEvent::StatusBar(Some(t)) if t == "step 19999"));
}
