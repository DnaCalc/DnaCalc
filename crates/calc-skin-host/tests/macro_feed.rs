//! dc-wwu4t (review-2026-12-02-construction F6, HOST_LAYERS 8.2): a real VBA macro, run from a page connection the
//! way the operator runs it, reaches the runtime's stores and every face's feed. The assertions read the owning
//! store (the runtime's feed and window table, the session), never the macro's own scope.
//! Native-only: loads a VBA project through the shared calc-doc fixture helpers.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::automation::{HostRuntime, RuntimeEvent};
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::grid::Key;
use calc_skin::query::Query;
use calc_skin::*;
use calc_skin_host::SkinHost;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
mod vba_project;

const MACRO_FIXTURE: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

const SOURCE: &str = "Public Sub Fill()\n Application.StatusBar = \"Working\"\n Range(\"B2\").Select\n Range(\"B2:C3\").Copy\nEnd Sub\n";

fn session(source: &str) -> HostSession {
    let bytes = vba_project::replace_sources(
        MACRO_FIXTURE,
        &[
            ("Module1", source),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    HostSession::open_named(
        Arc::new(MemorySource::new(vba_project::minimal_control(&bytes))),
        &OpenPolicy::default(),
        HostOptions::default(),
        "Macro Feed.xlsm",
    )
    .unwrap()
}

fn request(page: &calc_skin_host::Connection, seq: u64, request: WorkbookRequest) -> Message {
    page.handle(Packet { envelope: Envelope::new(seq, Message::WorkbookRequest(request)), bytes: None }).envelope.message
}

/// A macro run from the page sets `StatusBar`, selects and copies. The one runtime the page attached to carries all
/// three: its feed announces the status and the marked copy, the window table holds the selection, and the page
/// connection receives the status and the selection caused by the macro.
#[test]
fn dc_a1r06__a_macro_run_from_a_page_reaches_the_runtime_feed_and_the_page_connection() {
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(SOURCE)));
    runtime.adopt_session(1, session.clone());
    let host = SkinHost::attach(runtime.clone(), 1, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let feed = runtime.subscribe();
    let _ = page.next_frame();
    let sheet = session.borrow().host().sheets()[0].id();

    page.handle(Packet {
        envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)))),
        bytes: None,
    });
    let review = match request(&page, 2, WorkbookRequest::ReviewMacro { procedure: Some("Module1.Fill".into()) }) {
        Message::WorkbookReply(WorkbookReply::MacroReview(review)) => review,
        other => panic!("{other:?}"),
    };
    let approval = review.approval.expect("a Guarded review approves");
    let ran = page
        .handle(Packet {
            envelope: Envelope::new(3, Message::WorkbookRequest(WorkbookRequest::Run(Operation::RunMacro { approval }))),
            bytes: None,
        })
        .envelope
        .message;
    assert!(!matches!(ran, Message::Failure(_)), "{ran:?}");

    // The runtime's feed (the owning store's announcements) carries the status, the selection and the marked copy.
    let events: Vec<RuntimeEvent> = feed.next_batch().into_iter().map(|entry| entry.event).collect();
    assert!(events.iter().any(|e| matches!(e, RuntimeEvent::StatusBar(Some(t)) if t == "Working")), "{events:?}");
    assert!(
        events.iter().any(|e| matches!(e, RuntimeEvent::CopyMark(Some(m)) if (m.top, m.left, m.bottom, m.right) == (2, 2, 3, 3))),
        "{events:?}"
    );
    assert!(events.iter().any(|e| matches!(e, RuntimeEvent::Selection { .. })), "{events:?}");
    // The window table's selection is the macro's.
    let at = calc_host::value::CellKey::new(sheet, 2, 2).unwrap();
    assert_eq!(runtime.window_selection(1, 1).active, Some(at));

    // The page connection saw the status and the macro's selection.
    let mut frames = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        frames.push(frame);
    }
    let all: Vec<Event> = frames.into_iter().flat_map(|f| f.events).collect();
    assert!(all.contains(&Event::StatusBar { text: Some("Working".into()) }), "{all:?}");
    assert!(
        all.iter().any(|e| matches!(e, Event::Selection { selection, cause: SelectionCause::Macro { .. } }
            if selection.active == Some(Key::of(at)))),
        "{all:?}"
    );
}

fn run_fill(page: &calc_skin_host::Connection) {
    let op = |seq, operation| {
        page.handle(Packet { envelope: Envelope::new(seq, Message::WorkbookRequest(WorkbookRequest::Run(operation))), bytes: None })
    };
    op(1, Operation::SetMacroSecurity(MacroSecurity::Guarded));
    let review = match request(page, 2, WorkbookRequest::ReviewMacro { procedure: Some("Module1.Fill".into()) }) {
        Message::WorkbookReply(WorkbookReply::MacroReview(review)) => review,
        other => panic!("{other:?}"),
    };
    let ran = op(3, Operation::RunMacro { approval: review.approval.expect("a Guarded review approves") }).envelope.message;
    assert!(!matches!(ran, Message::Failure(_)), "{ran:?}");
}

/// dc-e3kz8 / dc-h23a0: the page's settled scroll report is the runtime's record. A macro (the COM scope) reads it as
/// `ActiveWindow.ScrollRow/ScrollColumn`, so the assertion reads the store the object model owns, and an older report
/// does not move it back.
#[test]
fn dc_a1r06__a_page_scroll_report_is_what_a_macro_reads_as_the_window_scroll() {
    let read = "Public Sub Fill()\n Range(\"A1\").Value2 = ActiveWindow.ScrollRow\n Range(\"B1\").Value2 = ActiveWindow.ScrollColumn\nEnd Sub\n";
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(read)));
    runtime.adopt_session(1, session.clone());
    let host = SkinHost::attach(runtime.clone(), 1, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let id = session.borrow().host().sheets()[0].id();
    let sheet = calc_skin::grid::Sheet::of(id);
    let report = |row, column, seq| {
        request(&page, seq, WorkbookRequest::ReportScroll { sheet, row, column, client_seq: seq })
    };
    assert_eq!(report(40, 3, 10), Message::WorkbookReply(WorkbookReply::Accepted));
    assert!(matches!(report(2, 2, 10), Message::Failure(_)), "an older report is refused");
    run_fill(&page);
    let number = |row, column| {
        let at = Key(sheet.0, sheet.1, row, column);
        let q = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
        let answer = query::Cells::decode(page.ask(q.request(), Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 }).unwrap()).unwrap();
        answer.body.cells[0].shown.value.clone()
    };
    assert_eq!(number(1, 1), RawValue::Number { bits: 40f64.to_bits() });
    assert_eq!(number(1, 2), RawValue::Number { bits: 3f64.to_bits() });
}

/// dc-x13zl / dc-rnn68: a macro the person starts (OnTime, a button, Alt+F8) that leaves ScreenUpdating False sees it True
/// again when it ends. Excel 16.0.20625 measured 2026-12-03 (codex-runs/ww33/probes/pxl30-screenupdating.txt):
/// the macro started by OnTime ends with ScreenUpdating True, while a COM `Application.Run` leaves it False.
#[test]
fn dc_a1r06__a_page_run_macro_ends_with_screen_updating_back_on() {
    let off = "Public Sub Fill()\n Application.ScreenUpdating = False\n Range(\"A1\").Value2 = 1\nEnd Sub\n";
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(off)));
    runtime.adopt_session(1, session.clone());
    let host = SkinHost::attach(runtime.clone(), 1, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    assert!(session.borrow().screen_updating());
    run_fill(&page);
    assert!(session.borrow().screen_updating(), "the macro's end restores ScreenUpdating, as Excel does for a macro it started");
}
