//! What a person gets who enters a formula on a cell of a linked workbook that isn't open: its value where DNA Calc can
//! read the file, else #REF! and a word on what to do, never the 0 of an empty cell.

use calc_host::portability::{HostKind, HostProfile};
use calc_host::{FormulaPolicy, HostSession, MemorySource, SkinIntent, automation::HostRuntime, blank_package, value::CellKey};
use calc_skin::{grid::Key, *};
use calc_skin_host::SkinHost;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
};

const BUDGET: Budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 10000 };

fn open(runtime: &Rc<HostRuntime>, path: &str, bytes: Vec<u8>) -> SkinHost {
    let session = HostSession::open_named(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default(), path).unwrap();
    let id = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
    while host.advance() {}
    host
}

fn at(host: &SkinHost, row: u32, column: u32) -> CellKey {
    host.with_session(SelectionCause::Open, |s| CellKey::new(s.host().sheets()[0].id(), row, column).unwrap())
}

/// Enters `text` as a page does, and gives what the person is told.
fn enter_as(host: &SkinHost, origin: Origin, row: u32, column: u32, text: &str) -> Option<String> {
    thread_local!(static SEQ: Cell<u32> = const { Cell::new(0) });
    SEQ.set(SEQ.get() + 1);
    let port = host.connect(origin, WritePolicy::Commit);
    let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let key = at(host, row, column);
    let batch = Batch {
        id: SEQ.get().to_string(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: None,
        changes: vec![Change::Model(ModelChange::Enter { at: Key::of(key), text: text.into(), over: true })],
    };
    port.commit(batch).unwrap();
    while host.advance() {}
    host.with_session(SelectionCause::Open, HostSession::take_unread_link)
}

fn enter(host: &SkinHost, row: u32, column: u32, text: &str) -> Option<String> {
    enter_as(host, Origin::User { view: ViewId("page".into()) }, row, column, text)
}

fn shown(host: &SkinHost, row: u32, column: u32) -> String {
    let at = at(host, row, column);
    while host.advance() {}
    host.with_session(SelectionCause::Open, |s| {
        let page = calc_host::project(s.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
        match page.cells()[0].value().shown() {
            Some(value) => value.as_number().map_or_else(|| format!("{value:?}"), |number| number.to_string()),
            None => format!("{:?}", page.cells()[0].value()),
        }
    })
}

fn save(host: &SkinHost) -> Vec<u8> {
    let mut file = Vec::new();
    host.with_session(SelectionCause::Open, |s| s.save(&Default::default(), &mut file).map(|_| ()).unwrap());
    file
}

const SOURCE: &str = "/work/prices.xlsx";
const OWN: &str = "/work/summary.xlsx";

/// The source, with 7, nothing, 31 and 43 in A1:A4, and a workbook that reads A1 and A2 of it.
fn files() -> (Vec<u8>, Vec<u8>) {
    let runtime = HostRuntime::new();
    let source = open(&runtime, SOURCE, blank_package());
    for (row, text) in [(1, "7"), (3, "31"), (4, "43")] {
        enter(&source, row, 1, text);
    }
    let own = open(&runtime, OWN, blank_package());
    enter(&own, 1, 1, "=[prices.xlsx]Sheet1!A1");
    enter(&own, 2, 1, "=[prices.xlsx]Sheet1!A2");
    assert_eq!((shown(&own, 1, 1), shown(&own, 2, 1)), ("7".into(), "0".into()));
    (save(&source), save(&own))
}

fn is_ref(text: &str) -> bool {
    text.contains("Ref")
}

#[test]
fn a_person_reads_a_new_cell_of_a_closed_workbook_from_its_file() {
    let (source, own) = files();
    let runtime = HostRuntime::new();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (disk, asks) = (HashMap::from([(SOURCE.to_owned(), source)]), asked.clone());
    runtime.set_linked_files(Rc::new(move |path| {
        asks.borrow_mut().push(path.to_owned());
        disk.get(path).cloned()
    }));
    let own = open(&runtime, OWN, own);
    assert!(asked.borrow().is_empty(), "nothing is read before the person asks");
    // An agent's formula doesn't read the person's files.
    let agent = Origin::Agent { agent: "agent".into(), proposal: "one".into() };
    enter_as(&own, agent, 1, 3, "=[prices.xlsx]Sheet1!A4");
    assert!(asked.borrow().is_empty() && is_ref(&shown(&own, 1, 3)));
    assert_eq!(enter(&own, 1, 2, "=[prices.xlsx]Sheet1!A3*2"), None);
    assert_eq!((shown(&own, 1, 2), shown(&own, 1, 3)), ("62".into(), "43".into()));
    assert_eq!(enter(&own, 2, 2, "=SUM('/work/[prices.xlsx]Sheet1'!A:A)"), None);
    assert_eq!(shown(&own, 2, 2), "81");
    assert_eq!(asked.borrow().len(), 1);
}

#[test]
fn a_new_cell_of_a_closed_workbook_that_cannot_be_read_is_a_ref_error() {
    let (source, own) = files();
    let runtime = HostRuntime::new();
    let host = open(&runtime, OWN, own);
    let notice = enter(&host, 1, 2, "=[prices.xlsx]Sheet1!A3").unwrap();
    assert!(notice.contains("Open prices.xlsx"), "{notice}");
    assert!(is_ref(&shown(&host, 1, 2)), "{}", shown(&host, 1, 2));
    // What was read before stays, the empty cell too.
    assert_eq!((shown(&host, 1, 1), shown(&host, 2, 1)), ("7".into(), "0".into()));
    assert_eq!(enter(&host, 2, 2, "=[prices.xlsx]Sheet1!A2+1"), None);
    assert_eq!(shown(&host, 2, 2), "1");
    assert!(enter(&host, 3, 2, "=SUM([prices.xlsx]Sheet1!A:A)").is_some());
    assert!(is_ref(&shown(&host, 3, 2)));
    // Far below what could be marked of the column.
    assert!(enter(&host, 4, 2, "=[prices.xlsx]Sheet1!A50000").is_some());
    assert!(is_ref(&shown(&host, 4, 2)));
    for (row, text) in [(5, "=[prices.xlsx]Other!A1"), (6, "=INDIRECT(\"[prices.xlsx]Sheet1!A9\")"), (7, "=[other.xlsx]Sheet1!A9")] {
        enter(&host, row, 2, text);
        assert!(is_ref(&shown(&host, row, 2)), "{text} {}", shown(&host, row, 2));
    }
    for (undo, redo) in [(SkinIntent::Undo, SkinIntent::Redo)] {
        host.with_session(SelectionCause::History, |s| assert!(s.dispatch(undo).accepted() && s.dispatch(redo).accepted()));
    }
    assert!(is_ref(&shown(&host, 1, 2)));

    let runtime = HostRuntime::new();
    let host = open(&runtime, OWN, save(&host));
    assert!(is_ref(&shown(&host, 1, 2)) && is_ref(&shown(&host, 4, 2)));
    assert!(enter(&host, 8, 2, "=[prices.xlsx]Sheet1!A3").is_some());
    assert!(is_ref(&shown(&host, 8, 2)));
    let _source = open(&runtime, SOURCE, source);
    host.with_session(SelectionCause::Open, |s| {
        s.follow_links();
        assert!(s.dispatch(SkinIntent::Recalculate).accepted());
    });
    let values: Vec<String> = (1..=4).chain([8]).map(|row| shown(&host, row, 2)).collect();
    assert_eq!(values, ["31", "1", "81", "0", "31"]);
}

#[test]
fn the_reply_to_the_page_says_that_the_workbook_has_to_be_opened() {
    let (_, own) = files();
    let host = open(&HostRuntime::new(), OWN, own);
    let wire = calc_skin_host::WireSession::from_host(host);
    wire.welcome().unwrap();
    let host = wire.host();
    let stamp = host.connect(Origin::User { view: ViewId("page".into()) }, WritePolicy::Commit).ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let batch = Batch {
        id: "1000".into(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: None,
        changes: vec![Change::Model(ModelChange::Enter { at: Key::of(at(host, 1, 2)), text: "=[prices.xlsx]Sheet1!A3".into(), over: true })],
    };
    let packet = Envelope::new(2, calc_skin::Message::WorkbookRequest(WorkbookRequest::Commit(batch)));
    let replies = wire.handle_text(&serde_json::to_string(&packet).unwrap(), None);
    assert!(replies.iter().any(|(text, _)| text.contains("Open prices.xlsx to get its values")), "{replies:?}");
}

#[test]
fn a_link_of_a_file_reaches_another_computer_only_when_the_workbook_may() {
    let share = r"\\elsewhere\data\prices.xlsx";
    let (source, _) = files();
    let own = {
        let runtime = HostRuntime::new();
        let _source = open(&runtime, share, source.clone());
        let own = open(&runtime, r"C:\work\summary.xlsx", blank_package());
        enter(&own, 1, 1, "=[prices.xlsx]Sheet1!A1");
        save(&own)
    };
    for (policy, place, value) in [
        (FormulaPolicy::off(), r"C:\work\summary.xlsx", None),
        (FormulaPolicy::off(), r"\\elsewhere\data\summary.xlsx", Some("31")),
        (FormulaPolicy::unguarded(), r"C:\work\summary.xlsx", Some("31")),
    ] {
        let runtime = HostRuntime::new();
        let (bytes, reads) = (source.clone(), Rc::new(Cell::new(0)));
        let count = reads.clone();
        runtime.set_linked_files(Rc::new(move |path| {
            count.set(count.get() + 1);
            (path == r"\\elsewhere\data\prices.xlsx").then(|| bytes.clone())
        }));
        let host = open(&runtime, place, own.clone());
        host.with_session(SelectionCause::Open, |s| s.set_formula_policy(policy));
        let notice = enter(&host, 1, 2, "=[prices.xlsx]Sheet1!A3");
        assert_eq!((notice.is_none(), reads.get() > 0), (value.is_some(), value.is_some()));
        match value {
            Some(value) => assert_eq!(shown(&host, 1, 2), value),
            None => assert!(is_ref(&shown(&host, 1, 2))),
        }
    }
}
