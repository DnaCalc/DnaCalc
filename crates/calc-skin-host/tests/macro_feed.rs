//! dc-wwu4t (review-2026-12-02-construction F6, HOST_LAYERS 8.2): a real VBA macro, run from a page connection the
//! way the operator runs it, reaches the runtime's stores and every face's feed. The assertions read the owning
//! store (the runtime's feed and window table, the session), never the macro's own scope.
//! Native-only: loads a VBA project through the shared calc-doc fixture helpers.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::automation::{HostRuntime, RuntimeEvent};
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::grid::Key;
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

fn session() -> HostSession {
    let bytes = vba_project::replace_sources(
        MACRO_FIXTURE,
        &[
            ("Module1", SOURCE),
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
fn dc_wwu4t__a_macro_run_from_a_page_reaches_the_runtime_feed_and_the_page_connection() {
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session()));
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
