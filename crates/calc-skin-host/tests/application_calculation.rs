//! dc-r6wjb: what the page's calculation commands do to the other workbooks of the application, and what its Strip
//! says. One mode for the application: dc-6jt0v, measured in Excel 16.0.20625.
use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::value::{CellKey, CoreRef};
use calc_host::{CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectionRequest, SkinIntent, project};
use calc_skin::query::{self, Query};
use calc_skin::{
    Budget, CalculationMode, Envelope, Message, Operation, Origin, Packet, SourceRef, ViewId, WorkbookPort, WorkbookReply,
    WorkbookRequest, WritePolicy,
};
use calc_skin_host::SkinHost;
use std::{cell::RefCell, rc::Rc, sync::Arc};

type Book = Rc<RefCell<HostSession>>;

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
}
fn enter(book: &Book, column: u32, text: &str) {
    let mut book = book.borrow_mut();
    let at = CellKey::new(book.host().sheets()[0].id(), 1, column).unwrap();
    assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
}
fn set_mode(book: &Book, mode: CalcMode) {
    assert!(book.borrow_mut().dispatch(SkinIntent::SetCalcMode(mode)).accepted());
}
/// B1 = A1 + 1 as it shows.
fn b1(book: &Book) -> f64 {
    let book = book.borrow();
    let at = CellKey::new(book.host().sheets()[0].id(), 1, 2).unwrap();
    let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value().shown().unwrap().core_ref() {
        CoreRef::Number(number) => number,
        other => panic!("{other:?}"),
    }
}
/// Under Manual calculation, B1 shows 2 where 10 is due.
fn waiting() -> Book {
    let book = Rc::new(RefCell::new(open(calc_host::blank_package())));
    enter(&book, 1, "1");
    enter(&book, 2, "=A1+1");
    set_mode(&book, CalcMode::Manual);
    assert!(book.borrow_mut().dispatch(SkinIntent::SetCalculateBeforeSave(true)).accepted());
    enter(&book, 1, "9");
    assert_eq!(b1(&book), 2.0);
    book
}
fn attach(runtime: &Rc<HostRuntime>, book: &Book) -> SkinHost {
    let id = runtime.adopt(book.clone());
    SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap()
}
fn page(host: &SkinHost) -> impl WorkbookPort {
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    page
}
fn strip(host: &SkinHost) -> query::CalcStatus {
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 10_000 };
    query::CalcState::decode(page(host).ask(query::CalcState.request(), budget).unwrap()).unwrap().body
}
fn drain(host: &SkinHost) {
    while host.has_pending_calculation() {
        host.advance();
    }
}

#[test]
fn the_applications_calculation_commands_calculate_every_open_workbook() {
    for command in [
        Operation::Calculate { scope: SourceRef::Workbook },
        Operation::CalculateFull,
        Operation::CalculateRebuild,
        Operation::SetCalculation(CalculationMode::Automatic),
    ] {
        let runtime = HostRuntime::new();
        let (one, other) = (waiting(), waiting());
        let (host, beside) = (attach(&runtime, &one), attach(&runtime, &other));
        assert_eq!(strip(&beside).word(), "Calculate");
        page(&host).run(command.clone()).unwrap();
        drain(&host);
        assert_eq!((b1(&one), b1(&other)), (10.0, 10.0), "{command:?}");
        assert_eq!(strip(&beside).word(), "", "{command:?}");
    }
}

#[test]
fn a_calculation_before_a_save_is_of_every_open_workbook() {
    let runtime = HostRuntime::new();
    let (one, other) = (waiting(), waiting());
    let (host, _beside) = (attach(&runtime, &one), attach(&runtime, &other));
    assert!(host.save_as("saved.xlsx", calc_host::SpreadsheetFormat::Xlsx, |_| Ok(())).unwrap());
    assert_eq!((b1(&one), b1(&other)), (10.0, 10.0));
}

fn file(mode: CalcMode) -> Vec<u8> {
    let book = Rc::new(RefCell::new(open(calc_host::blank_package())));
    set_mode(&book, mode);
    saved(&book)
}
fn saved(book: &Book) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    bytes
}
fn opened(runtime: &HostRuntime, mode: CalcMode, name: &str) -> (Book, u64) {
    let mut session = open(file(mode));
    session.set_file_location(format!("C:\\Models\\{name}"));
    let book = Rc::new(RefCell::new(session));
    let id = runtime.adopt(book.clone());
    (book, id)
}

#[test]
fn the_first_workbook_opened_sets_the_mode_of_all() {
    use CalcMode::{Automatic, Manual};
    for (first, second) in [(Automatic, Manual), (Manual, Automatic)] {
        let runtime = HostRuntime::new();
        // A new workbook that nobody used gives way to the first file.
        let started = Rc::new(RefCell::new(open(calc_host::blank_package())));
        runtime.adopt(started.clone());
        let ((a, a_id), (b, b_id)) = (opened(&runtime, first, "A.xlsx"), opened(&runtime, second, "B.xlsx"));
        let modes = || [&started, &a, &b].map(|book| book.borrow().calc_mode());
        assert_eq!(modes(), [first; 3]);
        // One that only followed keeps its own mode in its file.
        assert_eq!(open(saved(&b)).calc_mode(), second);
        // Closing the first and opening it again changes nothing.
        runtime.detach_workbook(a_id);
        drop(a);
        let (a, a_id) = opened(&runtime, first, "A.xlsx");
        assert_eq!(b.borrow().calc_mode(), first);
        // A mode that is set is every workbook's, in its file too.
        let host = SkinHost::attach(runtime.clone(), a_id, false, HostProfile::new(HostKind::local())).unwrap();
        let set = if second == Manual { CalculationMode::Manual } else { CalculationMode::Automatic };
        page(&host).run(Operation::SetCalculation(set)).unwrap();
        assert_eq!([&a, &b].map(|book| book.borrow().calc_mode()), [second; 2]);
        assert_eq!([&a, &b].map(|book| open(saved(book)).calc_mode()), [second; 2]);
        let _ = b_id;
    }
}

/// A browser page starts with an empty Book1 and opens a file in its place, of which it knows only the name.
#[test]
fn a_file_opened_in_a_page_sets_the_mode() {
    let runtime = HostRuntime::new();
    let id = runtime.adopt(Rc::new(RefCell::new(open(calc_host::blank_package()))));
    let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let show = |name: &str, bytes: Vec<u8>| {
        let message = Message::WorkbookRequest(WorkbookRequest::Open { name: name.into() });
        let reply = page.handle(Packet { envelope: Envelope::new(1, message), bytes: Some(bytes) });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
        drain(&host);
        runtime.session_of(id).unwrap().borrow().calc_mode()
    };
    assert_eq!(show("Manual.xlsx", file(CalcMode::Manual)), CalcMode::Manual);
    // A new workbook after it follows.
    assert_eq!(show("Book2", calc_host::blank_package()), CalcMode::Manual);
    assert_eq!(show("Automatic.xlsx", file(CalcMode::Automatic)), CalcMode::Automatic);
}

/// Excel 16.0.20729: only the workbook the application starts with gives way to a file, and only while it is untouched.
#[test]
fn a_new_workbook_keeps_the_mode_in_force() {
    use CalcMode::{Automatic, Manual};
    let new = |runtime: &HostRuntime| {
        let book = Rc::new(RefCell::new(open(calc_host::blank_package())));
        let id = runtime.adopt(book.clone());
        (book, id)
    };
    // The starting workbook with an entry stays, and so does its mode.
    let runtime = HostRuntime::new();
    let (started, started_id) = new(&runtime);
    enter(&started, 1, "1");
    let (file, file_id) = opened(&runtime, Manual, "Manual.xlsx");
    assert_eq!(file.borrow().calc_mode(), Automatic);
    runtime.detach_workbook(started_id);
    runtime.detach_workbook(file_id);
    // Beside nothing the file sets the mode; a new workbook takes the mode the last one left, and keeps it.
    let (_, file_id) = opened(&runtime, Manual, "Manual.xlsx");
    runtime.detach_workbook(file_id);
    let (new_book, new_id) = new(&runtime);
    assert_eq!(new_book.borrow().calc_mode(), Manual);
    let (file, file_id) = opened(&runtime, Automatic, "Automatic.xlsx");
    assert_eq!(file.borrow().calc_mode(), Manual);
    runtime.detach_workbook(new_id);
    runtime.detach_workbook(file_id);
    assert_eq!(opened(&runtime, Automatic, "Automatic.xlsx").0.borrow().calc_mode(), Automatic);
}
