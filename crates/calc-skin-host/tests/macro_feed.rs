//! dc-wwu4t (review-2026-12-02-construction F6, HOST_LAYERS 8.2): a real VBA macro, run from a page connection the
//! way the operator runs it, reaches the runtime's stores and every face's feed. The assertions read the owning
//! store (the runtime's feed and window table, the session), never the macro's own scope.
//! Native-only: loads a VBA project through the shared calc-doc fixture helpers.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::automation::{HostRuntime, RuntimeEvent};
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::grid::{Area, Key, Sheet};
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
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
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
    assert_eq!(runtime.window_selection(issued, 1).active, Some(at));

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
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let id = session.borrow().host().sheets()[0].id();
    let sheet = calc_skin::grid::Sheet::of(id);
    let report = |row, column, seq| {
        request(&page, seq, WorkbookRequest::ReportScroll { sheet, row, column, client_seq: seq, workbook: None })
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
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    assert!(session.borrow().screen_updating());
    run_fill(&page);
    assert!(session.borrow().screen_updating(), "the macro's end restores ScreenUpdating, as Excel does for a macro it started");
}

/// dc-svebc (review F5): a `SelectionChange` handler that calls back into the page connection while the page's own
/// select is running gets a typed refusal, not a panic, and the select itself completes. The page's State borrow is
/// released before the runtime raises the event.
#[test]
fn dc_svebc__a_selection_change_handler_calling_the_page_gets_a_refusal_not_a_panic() {
    use calc_host::WorkbookEventObserver;
    struct Calls {
        page: Rc<RefCell<Option<Rc<calc_skin_host::Connection>>>>,
        replies: Rc<RefCell<Vec<Message>>>,
        sheet: calc_skin::grid::Sheet,
    }
    impl WorkbookEventObserver for Calls {
        fn selection_changed(&self, _: &mut HostSession, _: calc_host::value::SheetId, _: &[calc_host::value::GridArea]) -> Result<(), String> {
            let page = self.page.borrow().clone().expect("the page is set");
            let reply = request(&page, 90, WorkbookRequest::ReportScroll { sheet: self.sheet, row: 5, column: 5, client_seq: 90, workbook: None });
            self.replies.borrow_mut().push(reply);
            Ok(())
        }
    }
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session("Public Sub Fill()\nEnd Sub\n")));
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = Rc::new(host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit));
    page.welcome().unwrap();
    let id = session.borrow().host().sheets()[0].id();
    let sheet = calc_skin::grid::Sheet::of(id);
    let slot = Rc::new(RefCell::new(Some(page.clone())));
    let replies = Rc::new(RefCell::new(Vec::new()));
    session.borrow_mut().add_workbook_event_observer(Rc::new(Calls { page: slot.clone(), replies: replies.clone(), sheet }));
    let b2 = calc_host::value::GridArea::cell(calc_host::value::CellKey::new(id, 2, 2).unwrap());
    let outer = request(
        &page,
        1,
        WorkbookRequest::Navigate(Target::Source(SourceRef::Cells { sheet, areas: vec![calc_skin::grid::Area::of(b2)] })),
    );
    slot.borrow_mut().take();
    assert!(!matches!(outer, Message::Failure(_)), "the page's own select completes: {outer:?}");
    let replies = replies.borrow();
    assert_eq!(replies.len(), 1, "the handler ran once");
    assert!(matches!(replies[0], Message::Failure(_)), "a typed refusal, not a panic: {:?}", replies[0]);
    assert_eq!(session.borrow().selection().active, Some(calc_host::value::CellKey::new(id, 2, 2).unwrap()));
}

/// dc-svebc (review F4): the page connection follows the runtime's marked copy like it follows the status bar. A
/// macro's `Range.Copy` reaches the page as one `CopyMark` event with the area, and clearing the mark reaches it too.
#[test]
fn dc_svebc__a_macro_copy_mark_reaches_the_page_as_an_event() {
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(SOURCE)));
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let _ = page.next_frame();
    run_fill(&page);
    let mut events = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        events.extend(frame.events);
    }
    let marks: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::CopyMark { mark } => Some(mark.map(|m| (m.top, m.left, m.bottom, m.right, m.cut))),
            _ => None,
        })
        .collect();
    assert_eq!(marks, vec![Some((2, 2, 3, 3, false))], "{events:?}");
    runtime.execute_app(calc_host::automation::Actor::Hosting, calc_host::automation::AppCommand::ClearMark).unwrap();
    let mut cleared = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        cleared.extend(frame.events);
    }
    assert!(cleared.contains(&Event::CopyMark { mark: None }), "{cleared:?}");
}

/// dc-svebc (review F4): the page's view toggles and zoom land in the runtime's window record, which is what a macro
/// reads as `ActiveWindow.DisplayGridlines` / `Zoom`.
#[test]
fn dc_svebc__a_page_view_toggle_and_zoom_are_what_a_macro_reads_from_the_window() {
    let read = "Public Sub Fill()\n Range(\"A1\").Value2 = IIf(ActiveWindow.DisplayGridlines, 1, 0)\n Range(\"B1\").Value2 = ActiveWindow.Zoom\nEnd Sub\n";
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(read)));
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let stamp_workbook = page.next_frame().unwrap().expect("a first frame").stamp.workbook;
    let id = session.borrow().host().sheets()[0].id();
    let sheet = calc_skin::grid::Sheet::of(id);
    let workbook = page.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Run(Operation::ToggleGridlines { workbook: stamp_workbook, sheet }))), bytes: None });
    assert!(!matches!(workbook.envelope.message, Message::Failure(_)), "{:?}", workbook.envelope.message);
    page.handle(Packet { envelope: Envelope::new(2, Message::WorkbookRequest(WorkbookRequest::Run(Operation::StepWorksheetZoom { workbook: stamp_workbook, sheet, inward: false }))), bytes: None });
    run_fill(&page);
    let number = |row, column| {
        let at = Key(sheet.0, sheet.1, row, column);
        let q = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
        let answer = query::Cells::decode(page.ask(q.request(), Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 }).unwrap()).unwrap();
        answer.body.cells[0].shown.value.clone()
    };
    assert_eq!(number(1, 1), RawValue::Number { bits: 0f64.to_bits() }, "gridlines toggled off");
    assert_eq!(number(1, 2), RawValue::Number { bits: 80f64.to_bits() }, "zoom stepped out one notch (x0.8)");
}

/// dc-svebc (review F5): releasing a workbook's session (a closed `serve` tab) takes its window records with it; the
/// selection the window held does not outlive the workbook.
#[test]
fn dc_svebc__releasing_a_session_forgets_its_window_records() {
    use calc_host::automation::{Actor, ViewCommand};
    let runtime = HostRuntime::new();
    let (tab, id) = calc_skin_host::WireSession::open_blank_in(runtime.clone()).unwrap();
    let held = runtime.session_of(id).expect("adopted");
    let sheet = held.borrow().host().sheets()[0].id();
    let at = calc_host::value::CellKey::new(sheet, 4, 2).unwrap();
    runtime.execute_view(Actor::Hosting, ViewCommand::Select { window: 1, workbook: id, selection: calc_host::value::Selection::cell(at) }).unwrap();
    assert_eq!(runtime.window_selection(id, 1).active, Some(at));
    runtime.release_session(id);
    assert!(runtime.session_of(id).is_none());
    assert_eq!(runtime.window_selection(id, 1).active, None, "the window record is gone");
    drop(tab);
}

/// dc-6rq9o (HOST_LAYERS 5.7): a page attached to window N selects and follows window N's selection. A runtime
/// `Select` on window 2 reaches the page on window 2 as one Selection event and the page on window 1 sees none; a
/// page gesture on window 2 lands in window 2's record and leaves window 1's alone.
#[test]
fn dc_6rq9o__a_page_follows_the_selection_of_its_own_window() {
    use calc_host::automation::{Actor, ViewCommand};
    use calc_host::value::{CellKey, Selection as HostSelection};
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(SOURCE)));
    let issued = runtime.adopt(session.clone());
    let sheet = session.borrow().host().sheets()[0].id();
    assert_eq!(runtime.open_window(issued), Some(2));
    let profile = || HostProfile::new(HostKind::local());
    let one = SkinHost::attach(runtime.clone(), issued, false, profile()).unwrap();
    let two = calc_skin_host::SkinHost::attach_window(
        runtime.clone(),
        issued,
        calc_skin_host::WindowAttachment::Window(2),
        false,
        profile(),
    )
    .unwrap();
    let origin = || Origin::User { view: ViewId("classic".into()) };
    let page_one = one.connect(origin(), WritePolicy::Commit);
    page_one.welcome().unwrap();
    let page_two = two.connect(origin(), WritePolicy::Commit);
    page_two.welcome().unwrap();
    let drain = |page: &calc_skin_host::Connection| {
        let mut events = Vec::new();
        while let Some(frame) = page.next_frame().unwrap() {
            events.extend(frame.events);
        }
        events
    };
    drain(&page_one);
    drain(&page_two);
    let at = CellKey::new(sheet, 5, 3).unwrap();
    runtime
        .execute_view(Actor::Macro, ViewCommand::Select { workbook: issued, window: 2, selection: HostSelection::cell(at) })
        .unwrap();
    assert_eq!(runtime.window_selection(issued, 2).active, Some(at));
    assert_ne!(runtime.window_selection(issued, 1).active, Some(at), "window 1 did not move");
    let selections = |events: &[Event]| events.iter().filter(|e| matches!(e, Event::Selection { .. })).count();
    let seen_one = drain(&page_one);
    assert_eq!(selections(&seen_one), 0, "{seen_one:?}");
    let seen_two = drain(&page_two);
    assert!(
        seen_two.iter().any(|e| matches!(e, Event::Selection { selection, .. } if selection.active == Some(Key::of(at)))),
        "{seen_two:?}"
    );
    // A window that is not open is refused.
    assert!(runtime
        .execute_view(Actor::Macro, ViewCommand::Select { workbook: issued, window: 9, selection: HostSelection::cell(at) })
        .is_err());
}

fn open_events_book() -> Vec<u8> {
    vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", "Public Sub Auto_Open()\n Range(\"A1\").Value2 = Range(\"A1\").Value2 + 1\nEnd Sub\n"),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", "Public Sub Workbook_Open()\n Range(\"A1\").Value2 = 40\nEnd Sub\n"),
    ]))
}

fn macro_status(page: &calc_skin_host::Connection) -> (WorkbookId, FileMacros, bool) {
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
    let summary = query::Summary::decode(page.ask(query::Summary.request(), budget).unwrap()).unwrap();
    (summary.stamp.workbook, summary.body.file_macros.unwrap(), summary.body.edited)
}

/// Native-only: uses a real file project and the desktop operator's skin carrier.
#[test]
fn desktop_enable_belongs_to_one_file_and_never_uses_another_files_origin() {
    use calc_host_vba::FileOrigin;
    let host = SkinHost::new(session(SOURCE));
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::default(), FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let bytes = open_events_book();
    let name = "New.xlsm";
    let open = |origin, staged: Vec<u8>| {
        host.stage_desktop_file(name.into(), "/books/New.xlsm".into(), staged, origin);
        let packet = page.handle(Packet {
            envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name: name.into() })),
            bytes: Some(bytes.clone()),
        });
        assert!(matches!(packet.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{packet:?}");
        macro_status(&page)
    };
    let enable = |workbook| page.run(Operation::EnableFileMacros { workbook });
    let (book, held, edited) = open(FileOrigin::Local, bytes.clone());
    assert!(!held.enabled && !edited && held.blocked.is_none());
    assert_eq!(host.file().unwrap().location.as_deref(), Some("/books/New.xlsm"));
    let first = enable(book).unwrap();
    assert_eq!(enable(book).unwrap(), first);
    let (_, enabled, edited) = macro_status(&page);
    assert!(enabled.enabled && enabled.error.is_none() && edited, "{enabled:?}");
    // The person chose Unguarded for this file, and no other file has it.
    assert_eq!((enabled.policy.level(), enabled.policy.default_level()), (MacroSecurity::Unguarded, MacroSecurity::Off));
    for origin in [FileOrigin::Zone(3), FileOrigin::Zone(4), FileOrigin::Network, FileOrigin::Unknown] {
        let (next, held, edited) = open(origin, bytes.clone());
        assert_ne!(next, book);
        assert!(held.blocked.is_some() && !held.enabled && !edited);
        assert!(enable(next).is_err());
        assert_eq!(enable(book), Err(Refusal::PolicyRefused));
        assert!(!macro_status(&page).2);
    }
    let (other, held, _) = open(FileOrigin::Local, MACRO_FIXTURE.to_vec());
    assert!(held.blocked.is_some() && enable(other).is_err());
    assert!(host.file().unwrap().location.is_none());
}

/// What a program keeps for its workbooks, in memory.
#[derive(Default)]
struct Kept(RefCell<std::collections::BTreeMap<String, calc_skin_host::WorkbookChoice>>);

impl calc_skin_host::WorkbookChoices for Kept {
    fn windows_compatibility(&self) -> calc_skin_host::WindowsCompatibility {
        calc_skin_host::WindowsCompatibility::PerWorkbook
    }
    fn read(&self, workbook: &str) -> calc_skin_host::WorkbookChoice {
        self.0.borrow().get(workbook).cloned().unwrap_or_default()
    }
    fn keep(&self, workbook: &str, choice: &calc_skin_host::WorkbookChoice) -> Result<(), String> {
        self.0.borrow_mut().insert(workbook.into(), choice.clone());
        Ok(())
    }
}

/// dc-15dk: each workbook has the level its person chose for its file, as the file was or as DNA Calc saved it since, and
/// the default holds for the others. Native-only: compiles a real VBA file.
#[test]
fn a_workbook_keeps_the_level_its_person_chose_for_it() {
    use calc_host_vba::FileOrigin;
    use MacroSecurity::{Guarded, Off, Unguarded};
    let kept = Rc::new(Kept::default());
    let host = SkinHost::new(session(SOURCE));
    host.remember_choices(kept.clone(), None);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::default(), FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let open_bytes = |path: &str, origin, bytes: &[u8]| {
        let name = path.rsplit('/').next().unwrap();
        host.stage_desktop_file(name.into(), path.into(), bytes.to_vec(), origin);
        let packet = page.handle(Packet {
            envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name: name.into() })),
            bytes: Some(bytes.to_vec()),
        });
        assert!(matches!(packet.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{path} {origin:?}: {packet:?}");
    };
    let open = |path: &str, origin, bytes: &[u8]| {
        open_bytes(path, origin, bytes);
        let (workbook, status, _) = macro_status(&page);
        // Formulas follow the level too.
        let formulas = host.with_session(SelectionCause::Open, |session| session.formula_policy().level());
        assert_eq!(formulas, status.policy.level());
        (workbook, status)
    };
    let set = |workbook, level, unblock| page.run(Operation::SetWorkbookMacros { workbook, level, unblock });
    let level = |status: &FileMacros| (status.policy.level(), status.enabled, status.changed);
    let bytes = open_events_book();
    let (one, two) = ("/books/One.xlsm", "/books/Two.xlsm");

    // Nothing decided: the default, Off. Chosen: the workbook's macros start at once, and it is kept for the file.
    let (book, status) = open(one, FileOrigin::Local, &bytes);
    assert_eq!((level(&status), &status.levels[..]), ((Off, false, None), &MacroSecurity::ALL[..]));
    set(book, Some(Guarded), false).unwrap();
    assert_eq!(level(&macro_status(&page).1), (Guarded, true, None));
    assert_eq!(level(&open(two, FileOrigin::Local, &bytes).1), (Off, false, None));
    assert!(set(book, Some(Guarded), false).is_err(), "it is not open any more");
    assert_eq!(level(&open(one, FileOrigin::Local, &bytes).1), (Guarded, true, None));

    // Changed by something else, it is back at the default. The default never raises a file that was chosen lower.
    let other = reviewed_book();
    assert_eq!(level(&open(one, FileOrigin::Local, &other).1), (Off, false, Some(Guarded)));
    page.run(Operation::SetMacroSecurity(Unguarded)).unwrap();
    assert_eq!(level(&open(one, FileOrigin::Local, &other).1), (Guarded, true, None));
    assert_eq!(level(&open(two, FileOrigin::Local, &bytes).1), (Unguarded, true, None));
    // But the default would not start a new download, so neither does the choice for the file it replaced.
    assert_eq!(level(&open(one, FileOrigin::Zone(3), &other).1), (Off, false, Some(Guarded)));

    // The default does not start a file from the internet or the network. Its person can, and hears where it came from
    // before it gets everything.
    for (index, origin) in [FileOrigin::Zone(3), FileOrigin::Zone(4), FileOrigin::Network, FileOrigin::Unknown].into_iter().enumerate() {
        let path = format!("/books/Far{index}.xlsm");
        let (book, status) = open(&path, origin, &bytes);
        assert_eq!(level(&status), (Off, false, None));
        assert!(status.policy.held() && status.blocked.is_some());
        assert!(set(book, Some(Unguarded), false).is_err());
        assert_eq!(level(&macro_status(&page).1), (Off, false, None));
        set(book, Some(Guarded), false).unwrap();
        assert_eq!(level(&macro_status(&page).1), (Guarded, true, None));
        set(book, Some(Unguarded), true).unwrap();
        assert_eq!(level(&open(&path, origin, &bytes).1), (Unguarded, true, None));
        set(macro_status(&page).0, None, false).unwrap();
        assert_eq!(level(&macro_status(&page).1), (Off, false, None));
    }
    // Its formulas wait too when it has no macros.
    let (book, status) = open("/books/Plain.xlsx", FileOrigin::Zone(3), &calc_host::blank_package());
    assert!(status.formulas_only && level(&status) == (Off, false, None), "{status:?}");
    set(book, Some(Unguarded), true).unwrap();
    assert_eq!(level(&macro_status(&page).1).0, Unguarded);
    page.run(Operation::SetMacroSecurity(Off)).unwrap();

    // DNA Calc's own saves go on counting as the file that was chosen, also under another name.
    let save = |path: &str| {
        let mut file = Vec::new();
        let format = calc_host::SpreadsheetFormat::Xlsm;
        assert!(host.save_as(path, format, |bytes| { file = bytes.to_vec(); Ok(()) }).unwrap());
        file
    };
    let (book, _) = open(two, FileOrigin::Local, &bytes);
    set(book, Some(Guarded), false).unwrap();
    let saved = save(two);
    assert_ne!(saved, bytes);
    let three = save("/books/Three.xlsm");
    assert_eq!(level(&open(two, FileOrigin::Local, &saved).1), (Guarded, true, None));
    assert_eq!(level(&open("/books/Three.xlsm", FileOrigin::Local, &three).1), (Guarded, true, None));
    // Saving a held file loses the mark of where it came from, and not that nobody chose a level for it.
    open("/books/Far.xlsm", FileOrigin::Zone(3), &bytes);
    let far = save("/books/Far.xlsm");
    page.run(Operation::SetMacroSecurity(Unguarded)).unwrap();
    assert_eq!(level(&open("/books/Far.xlsm", FileOrigin::Local, &far).1), (Off, false, None));
}

/// The desktop program's macros make, open and save further workbooks at Unguarded. At Guarded no way to a file is
/// open to them: not their own statements, not the workbook itself, and not a workbook that they made.
#[test]
fn desktop_macros_open_and_save_further_workbooks_at_unguarded_only() {
    use calc_host_vba::FileOrigin;
    let folder = std::env::temp_dir().join(format!("dna-calc-further-books-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    std::fs::write(folder.join("data.csv"), "7,8\r\n").unwrap();
    std::fs::write(folder.join("kept.xlsx"), "mine").unwrap();
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Dim said As String
Private Sub Note(ByVal what As String)
    said = said & what & " " & Err.Number & "; "
    Err.Clear
End Sub
Public Sub Books()
    Dim at As String, book As Workbook
    at = ThisWorkbook.Path & Application.PathSeparator
    On Error Resume Next
    said = ""
    Set book = Workbooks.Add
    book.Worksheets(1).Range("A1").Value = 5
    Application.DisplayAlerts = False
    book.SaveCopyAs at & "kept.xlsx"
    Note "copy"
    book.SaveAs at & "new.xlsx"
    Note "save"
    book.Close True, at & "closed.xlsx"
    Note "close"
    ThisWorkbook.SaveCopyAs at & "self.xlsm"
    Note "self"
    Set book = Nothing
    Set book = Workbooks.Open("data.csv")
    Note "relative"
    Set book = Workbooks.Open(at & "data.csv")
    Note "open"
    said = said & book.Worksheets(1).Range("B1").Value & "; "
    Err.Clear
    book.Close False
    Err.Clear
    Set book = Workbooks.Add(at & "data.csv")
    said = said & book.Name & "/" & book.Worksheets(1).Name & "/" & book.FileFormat & " "
    Note "template"
    book.Close False
    Err.Clear
    Set book = Workbooks.Open(at & "none.xlsx")
    Note "missing"
    said = said & Dir(at & "data.csv")
    Note "dir"
    Open at & "out.txt" For Output As #1
    Note "write"
    Close #1
    Application.StatusBar = said
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let book = folder.join("Book.xlsm").to_string_lossy().into_owned();
    std::fs::write(&book, &bytes).unwrap();
    let run = |level: MacroSecurity| {
        let mut session = HostSession::open_named(
            Arc::new(MemorySource::new(bytes.clone())), &OpenPolicy::default(), HostOptions::default(), "Book.xlsm",
        ).unwrap();
        session.set_file_location(book.clone());
        let host = SkinHost::new(session);
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), FileOrigin::Local).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        let procedure = Some("Module1.Books".to_owned());
        let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(&page, 2, WorkbookRequest::ReviewMacro { procedure }) else { panic!() };
        let ran = page.run(Operation::RunMacro { approval: review.approval.unwrap() });
        let files: std::collections::BTreeSet<String> = std::fs::read_dir(&folder).unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        let mut said = None;
        while let Some(frame) = page.next_frame().unwrap() {
            for event in frame.events {
                if let Event::StatusBar { text } = event {
                    said = text;
                }
            }
        }
        (said.unwrap_or_else(|| format!("{ran:?}")), files)
    };
    let before = std::collections::BTreeSet::from(["Book.xlsm", "data.csv", "kept.xlsx"].map(str::to_owned));
    let (said, files) = run(MacroSecurity::Guarded);
    assert_eq!(said, "copy 1004; save 1004; close 1004; self 1004; relative 1004; open 1004; template 91; missing 1004; dir 70; write 70; ");
    assert_eq!(files, before);
    assert_eq!(std::fs::read(folder.join("kept.xlsx")).unwrap(), b"mine");
    let (said, files) = run(MacroSecurity::Unguarded);
    // A name alone starts at the current directory, which is not the workbook's folder.
    assert_eq!(said, "copy 0; save 0; close 0; self 0; relative 1004; open 0; 8; data.csv/data/6 template 0; missing 1004; data.csvdir 0; write 0; ");
    let all = ["closed.xlsx", "new.xlsx", "out.txt", "self.xlsm"].map(str::to_owned);
    assert_eq!(files, before.iter().cloned().chain(all).collect());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Native-only: the program asks about every changed workbook as it closes, also those that a macro left open and nobody
/// sees, and saves them under the name the person gives.
#[test]
fn dc_o1yy3__workbooks_that_a_macro_left_open_are_saved_as_the_program_closes() {
    use calc_host::ProjectedValue;
    use calc_host_vba::FileOrigin;
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Books()
    Dim book As Workbook
    Workbooks.Add
    Set book = Workbooks.Add
    book.Worksheets(1).Range("A1").Value = 5
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let host = SkinHost::new(HostSession::open_named(
        Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(), "Book.xlsm",
    ).unwrap());
    let policy = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    assert!(host.other_files().is_empty());
    let ask = WorkbookRequest::ReviewMacro { procedure: Some("Module1.Books".into()) };
    let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(&page, 2, ask) else { panic!() };
    page.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();
    let left = host.other_files();
    let said: Vec<_> = left.iter().map(|(_, file)| (file.name.as_str(), file.location.is_some(), file.unsaved)).collect();
    assert_eq!(said, [("Book1", false, false), ("Book2", false, true)]);
    let id = left[1].0;
    assert!(!host.before_other_closes(id));
    let xlsx = calc_host::SpreadsheetFormat::Xlsx;
    let failed = host.save_other_as(id, "/books/Five.xlsx", xlsx, false, |_| Err("the disk is full".into()));
    assert_eq!(failed, Err("the disk is full".into()));
    assert!(host.other_files()[1].1.unsaved, "a failed write leaves the workbook changed");
    let mut saved = Vec::new();
    let wrote = host.save_other_as(id, "/books/Five.xlsx", xlsx, false, |bytes| {
        saved = bytes.to_vec();
        Ok(())
    });
    assert_eq!(wrote, Ok(true));
    let file = &host.other_files()[1].1;
    assert_eq!((file.name.as_str(), file.location.as_deref(), file.unsaved), ("Five.xlsx", Some("/books/Five.xlsx"), false));
    let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let at = calc_host::value::CellKey::new(again.host().sheets()[0].id(), 1, 1).unwrap();
    let shown = calc_host::project(again.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
    assert!(matches!(shown.cells()[0].value(), ProjectedValue::Literal(value) if value.as_number() == Some(5.)));
}

/// Native-only: the program's one window shows the workbook that is active, whoever activates it, and View, Switch Windows
/// lists the others. Each workbook comes back with its macros, its changes and its undo.
#[test]
fn dc_o1yy3__the_window_shows_the_workbook_that_a_person_or_a_macro_activates() {
    use calc_host_vba::FileOrigin;
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Books()
    Workbooks.Add
    Workbooks.Add.Worksheets(1).Range("A1").Value = 5
End Sub
Public Sub First()
    Workbooks("Book1").Activate
End Sub
Public Sub Listen()
    Set ThisWorkbook.App = Application
    Application.StatusBar = "heard "
End Sub
Public Sub Hide()
    Workbooks("Book1").IsAddin = True
End Sub
Public Sub CloseBoth()
    Workbooks("Book2").Activate
    Workbooks("Book1").IsAddin = False
    Workbooks("Book1").Close False
    Workbooks("Book2").Close False
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", r#"Public WithEvents App As Application
Private Sub Say(ByVal what As String)
    Application.StatusBar = Application.StatusBar & what & "; "
End Sub
Private Sub App_WindowDeactivate(ByVal Wb As Workbook, ByVal Wn As Window)
    Say "window left " & Wb.Name
End Sub
Private Sub App_WorkbookDeactivate(ByVal Wb As Workbook)
    Say "left " & Wb.Name
End Sub
Private Sub App_WorkbookActivate(ByVal Wb As Workbook)
    Say "entered " & Wb.Name
End Sub
Private Sub App_WindowActivate(ByVal Wb As Workbook, ByVal Wn As Window)
    Say "window entered " & Wb.Name
End Sub
"#),
    ]));
    let host = SkinHost::new(HostSession::open_named(
        Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(), "Book.xlsm",
    ).unwrap());
    host.follow_active_workbook();
    let policy = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
    let list = || {
        let answer = page.ask(WorkbookQuery::OpenWorkbooks, budget).unwrap();
        let open = query::OpenWorkbooksOf::decode(answer).unwrap().body;
        let shown = open.workbooks.iter().find(|book| book.workbook == open.shown).unwrap().name.clone();
        let names: Vec<_> = open.workbooks.iter().map(|book| (book.name.clone(), book.unsaved)).collect();
        (shown, names)
    };
    let named = |name: &str| {
        let answer = page.ask(WorkbookQuery::OpenWorkbooks, budget).unwrap();
        let open = query::OpenWorkbooksOf::decode(answer).unwrap().body;
        open.workbooks.into_iter().find(|book| book.name == name).unwrap().workbook
    };
    let frames = || while page.next_frame().unwrap().is_some() {};
    let seq = std::cell::Cell::new(1);
    let macro_named = |name: &str| {
        seq.set(seq.get() + 1);
        let ask = WorkbookRequest::ReviewMacro { procedure: Some(format!("Module1.{name}")) };
        let reviewed = request(&page, seq.get(), ask);
        let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = reviewed else { panic!("{reviewed:?}") };
        page.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();
        // Before a new workbook comes on show, its formulas reach no further than those of the macro's own workbook.
        let active = host.runtime().session_of(host.runtime().active_workbook().unwrap()).unwrap();
        assert_eq!(active.borrow().formula_policy().level(), MacroSecurity::Guarded, "{name}");
        frames();
    };
    let book = |name: &str, unsaved: bool| (name.to_owned(), unsaved);
    frames();
    assert_eq!(list(), ("Book.xlsm".into(), vec![book("Book.xlsm", false)]));
    let main = named("Book.xlsm");

    macro_named("Books");
    let all = |second: bool| vec![book("Book.xlsm", false), book("Book1", false), book("Book2", second)];
    assert_eq!(list(), ("Book2".into(), all(true)));
    assert_eq!(host.file().unwrap().name, "Book2");
    assert_eq!(host.other_files().iter().map(|(_, file)| file.name.clone()).collect::<Vec<_>>(), ["Book.xlsm", "Book1"]);

    // A change in Book2, undone after a visit to the workbook with the macros.
    let value = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
        let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
        format!("{:?}", shown.cells()[0].value())
    });
    let (five, sheet) = (value(&host), host.with_session(SelectionCause::Open, |session| session.host().sheets()[0].id()));
    host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
        session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input: calc_host::interpret_entry("9").unwrap().unwrap() }] });
    });
    let nine = value(&host);
    assert_ne!(five, nine);
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    frames();
    assert_eq!(list().0, "Book.xlsm");
    assert!(host.file_macros_enabled(), "its macros still run");
    assert_eq!(host.runtime().active_workbook(), host.shown_workbook());
    page.run(Operation::SwitchWorkbook { to: named("Book2") }).unwrap();
    assert_eq!(value(&host), nine);
    page.run(Operation::Undo).unwrap();
    assert_eq!(value(&host), five);
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    frames();

    // Macros hear of the person's move in the order that Excel answered.
    macro_named("Listen");
    page.run(Operation::SwitchWorkbook { to: named("Book2") }).unwrap();
    assert_eq!(
        host.runtime().status_bar().as_deref(),
        Some("heard window left Book.xlsm; left Book.xlsm; entered Book2; window entered Book2; ")
    );
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    frames();

    macro_named("First");
    assert_eq!(list().0, "Book1", "the window goes along with Activate");
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    frames();
    macro_named("Hide");
    assert_eq!(list(), ("Book.xlsm".into(), vec![book("Book.xlsm", false), book("Book2", true)]), "a hidden one is not listed");
    macro_named("CloseBoth");
    assert_eq!(list(), ("Book.xlsm".into(), vec![book("Book.xlsm", false)]), "the one that was active before comes back");
    assert!(page.run(Operation::SwitchWorkbook { to: WorkbookId(987_654) }).is_err());
}

/// File, Open and File, New put the workbook beside the others, as in Excel. Only the unused empty one that the window
/// began with gives way to a file. Close closes the one on show and goes back to the one before it.
#[test]
fn dc_o1yy3__a_person_opens_and_makes_workbooks_beside_the_others_and_closes_one() {
    use calc_host_vba::FileOrigin;
    let blank = |name: Option<&str>| {
        let source = Arc::new(MemorySource::new(calc_host::blank_package()));
        match name {
            Some(name) => HostSession::open_named(source, &OpenPolicy::default(), HostOptions::default(), name).unwrap(),
            None => HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap(),
        }
    };
    let host = SkinHost::new(blank(None));
    host.follow_active_workbook();
    let policy = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
    let books = || {
        while page.next_frame().unwrap().is_some() {}
        let answer = page.ask(WorkbookQuery::OpenWorkbooks, budget).unwrap();
        let open = query::OpenWorkbooksOf::decode(answer).unwrap().body;
        assert_eq!(host.runtime().active_workbook(), host.shown_workbook());
        let mark = |book: &OpenWorkbook| if book.workbook == open.shown { "*" } else { "" };
        let mut names: Vec<_> = open.workbooks.iter().map(|book| format!("{}{}", mark(book), book.name)).collect();
        names.sort_by_key(|name| name.trim_start_matches('*').to_owned());
        names.join(" ")
    };
    let seq = std::cell::Cell::new(100);
    let send = |ask: WorkbookRequest, bytes: Option<Vec<u8>>| {
        seq.set(seq.get() + 1);
        page.handle(Packet { envelope: Envelope::new(seq.get(), Message::WorkbookRequest(ask)), bytes })
    };
    let open = |name: &str, bytes: Vec<u8>| match send(WorkbookRequest::Open { name: name.into() }, Some(bytes)).envelope.message {
        Message::Failure(why) => Err(format!("{why:?}")),
        _ => Ok(()),
    };
    let new = || {
        let made = send(WorkbookRequest::BlankWorkbook, None);
        let Message::WorkbookReply(WorkbookReply::SaveCopy { name }) = made.envelope.message else { panic!() };
        open(&name, made.bytes.unwrap()).unwrap();
        name
    };
    let close = || page.run(Operation::CloseWorkbook { workbook: host.file().unwrap().workbook });
    let type_text = |text: &str| host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
        let input = calc_host::interpret_entry(text).unwrap().unwrap();
        session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input }] });
    });

    assert_eq!(books(), "*Book1");
    assert!(host.close_shown_workbook().is_err(), "the only one closes with the program's window");
    assert_eq!(new(), "Book2");
    assert_eq!(books(), "Book1 *Book2", "File, New keeps the empty Book1");
    close().unwrap();
    assert_eq!(books(), "*Book1");
    close().unwrap();
    assert_eq!(books(), "*Book3", "a page shows an empty one instead");
    open("A.xlsx", calc_host::blank_package()).unwrap();
    assert_eq!(books(), "*A.xlsx", "a file takes the place of the unused Book1");

    let counts = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Look()
    Application.StatusBar = Workbooks.Count & " " & Workbooks("A.xlsx").Name & " " & Workbooks("A.xlsx").Worksheets(1).Range("A1").Value
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    type_text("5");
    host.stage_desktop_file("B.xlsm".into(), "/one/B.xlsm".into(), counts.clone(), FileOrigin::Local);
    open("B.xlsm", counts.clone()).unwrap();
    assert_eq!(books(), "A.xlsx *B.xlsm");
    assert_eq!(host.file().unwrap().location.as_deref(), Some("/one/B.xlsm"));
    assert!(host.file_macros_enabled());
    let Message::WorkbookReply(WorkbookReply::MacroReview(review)) =
        request(&page, 1000, WorkbookRequest::ReviewMacro { procedure: Some("Module1.Look".into()) }) else { panic!() };
    page.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();
    assert_eq!(host.runtime().status_bar().as_deref(), Some("2 A.xlsx 5"), "macros reach a workbook that a person opened");

    // The same name: read again when it is unchanged, refused when it has changes or is another file.
    let refused = open("a.xlsx", calc_host::blank_package()).unwrap_err();
    assert!(refused.contains("already open and has changes"), "{refused}");
    host.stage_desktop_file("B.xlsm".into(), "/one/B.xlsm".into(), counts.clone(), FileOrigin::Local);
    open("B.xlsm", counts.clone()).unwrap();
    assert_eq!(books(), "A.xlsx *B.xlsm");
    host.stage_desktop_file("B.xlsm".into(), "/two/B.xlsm".into(), counts.clone(), FileOrigin::Local);
    assert!(open("B.xlsm", counts.clone()).unwrap_err().contains("Another workbook with the name B.xlsm"));
    let (one, two) = (new(), new());
    assert_eq!(books(), format!("A.xlsx B.xlsm {one} *{two}"));

    // Closing goes back through the workbooks in the order they were last used.
    close().unwrap();
    assert_eq!(books(), format!("A.xlsx B.xlsm *{one}"));
    close().unwrap();
    assert_eq!(books(), "A.xlsx *B.xlsm");
    assert!(host.file_macros_enabled());
    close().unwrap();
    assert_eq!(books(), "*A.xlsx");
    open("C.xlsx", calc_host::blank_package()).unwrap();
    assert_eq!(books(), "A.xlsx *C.xlsx", "only an unused empty workbook gives way");
}

/// Whoever listens to the application hears of a workbook that a person makes or opens as Excel tells of it, and can read
/// it from the first event on, before it has its window (dc-r2cxw).
#[test]
fn dc_r2cxw__a_workbook_that_a_person_opens_can_be_read_in_its_events() {
    use calc_host_vba::FileOrigin;
    let heard = |event: &str, more: &str| {
        format!("Private Sub App_{event}(ByVal Wb As Workbook{more})\n    Application.StatusBar = Application.StatusBar & \"{event} \" & Wb.Name & \" of \" & Workbooks.Count & \", \" & ActiveWorkbook.Name & \"; \"\nEnd Sub\n")
    };
    let window = ", ByVal Wn As Window";
    let listener = ["NewWorkbook", "WorkbookOpen", "WorkbookDeactivate", "WorkbookActivate"].map(|event| heard(event, "")).concat()
        + &["WindowDeactivate", "WindowActivate"].map(|event| heard(event, window)).concat();
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", "Public Sub Unused()\nEnd Sub\n"),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", &format!("Private WithEvents App As Application\nPrivate Sub Workbook_Open()\n    Set App = Application\nEnd Sub\n{listener}")),
    ]));
    let source = Arc::new(MemorySource::new(bytes));
    let host = SkinHost::new(HostSession::open_named(source, &OpenPolicy::default(), HostOptions::default(), "First.xlsm").unwrap());
    host.keep_to_own_window(&Default::default());
    let policy = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let runtime = host.runtime();
    let told = |name: &str, how: &str, count: i32, left: &str| {
        let ask = WorkbookRequest::Open { name: name.into() };
        let answer = page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(ask)), bytes: Some(calc_host::blank_package()) });
        assert!(matches!(answer.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{answer:?}");
        let of = [(how, name), ("WindowDeactivate", left), ("WorkbookDeactivate", left), ("WorkbookActivate", name), ("WindowActivate", name)];
        let expected = of.map(|(event, book)| format!("{event} {book} of {count}, {name}; ")).concat();
        let status = runtime.status_bar().unwrap_or_default();
        assert!(status.ends_with(&expected), "{status}");
        assert_eq!(status.matches(&format!("{how} {name}")).count(), 1);
    };
    told("second.xlsx", "WorkbookOpen", 2, "First.xlsm");
    told("Book1", "NewWorkbook", 3, "second.xlsx");
}

/// A program with a window for each workbook: one that a person or a macro opens waits for its window, which has the
/// program's functions and default macro security; each window lists them all, and stays on its own.
#[test]
fn dc_o1yy3__each_open_workbook_has_a_window_of_its_own() {
    use calc_host_vba::FileOrigin;
    let source = Arc::new(MemorySource::new(calc_host::blank_package()));
    let first = SkinHost::new(HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap());
    first.keep_to_own_window(&Default::default());
    let policy = MacroPolicy::stored(MacroSecurity::Guarded);
    first.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
    let runtime = first.runtime();
    let connect = |host: &SkinHost| {
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        page
    };
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
    let listed = |page: &calc_skin_host::Connection| {
        while page.next_frame().unwrap().is_some() {}
        let open = query::OpenWorkbooksOf::decode(page.ask(WorkbookQuery::OpenWorkbooks, budget).unwrap()).unwrap().body;
        let of = |book: &OpenWorkbook| {
            let shown = if book.workbook == open.shown { "*" } else { "" };
            format!("{shown}{}{}", book.name, if book.unsaved { "!" } else { "" })
        };
        open.workbooks.iter().map(of).collect::<Vec<_>>().join(" ")
    };
    let open = |page: &calc_skin_host::Connection, name: &str, bytes: Vec<u8>| {
        let ask = WorkbookRequest::Open { name: name.into() };
        let answer = page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(ask)), bytes: Some(bytes) });
        match answer.envelope.message {
            Message::WorkbookReply(WorkbookReply::Stamp(stamp)) => Ok(stamp.workbook),
            other => Err(format!("{other:?}")),
        }
    };
    let type_text = |host: &SkinHost, text: &str| host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
        let input = calc_host::interpret_entry(text).unwrap().unwrap();
        session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input }] });
    });

    let one = connect(&first);
    open(&one, "A.xlsx", calc_host::blank_package()).unwrap();
    assert_eq!(listed(&one), "*A.xlsx", "the unused Book1 gives its window to the file");
    assert!(first.without_window().unwrap().is_empty());
    type_text(&first, "5");

    let counts = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Look()
    Application.StatusBar = CStr(Workbooks("A.xlsx").Worksheets(1).Range("A1").Value)
    Workbooks.Add
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let own = first.workbook_id().unwrap();
    first.stage_desktop_file("B.xlsm".into(), "/one/B.xlsm".into(), counts.clone(), FileOrigin::Local);
    assert_eq!(open(&one, "B.xlsm", counts.clone()).unwrap(), own, "this window keeps its workbook");
    let waiting = first.without_window().unwrap();
    assert_eq!(waiting, [runtime.active_workbook().unwrap()]);
    let second = first.beside(waiting[0]).unwrap();
    let two = connect(&second);
    assert!(!second.file_macros_enabled(), "its macros wait for the page");
    assert!(second.start_with_page() && !second.start_with_page());
    assert_eq!(second.file().unwrap().location.as_deref(), Some("/one/B.xlsm"));
    assert!(second.file_macros_enabled());
    assert_eq!(second.take_opened().unwrap(), ("B.xlsm".to_owned(), counts.clone()));
    assert_eq!(listed(&one), "*A.xlsx! B.xlsm");
    assert_eq!(listed(&two), "A.xlsx! *B.xlsm");

    // A macro reaches the other windows' workbooks, and the one that it makes waits for a window.
    let Message::WorkbookReply(WorkbookReply::MacroReview(review)) =
        request(&two, 1000, WorkbookRequest::ReviewMacro { procedure: Some("Module1.Look".into()) }) else { panic!() };
    two.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();
    assert_eq!(runtime.status_bar().as_deref(), Some("5"));
    let waiting = second.without_window().unwrap();
    assert_eq!(waiting.len(), 1);
    let third = second.beside(waiting[0]).unwrap();
    assert!(first.without_window().unwrap().is_empty());
    assert_eq!(listed(&two), "A.xlsx! *B.xlsm Book1");

    assert_eq!(third.take_opened().unwrap().0, "Book1", "what the macro made is where the person's changes start");

    // View, Switch Windows and opening the same file again make the other the active one. No window changes its own.
    one.run(Operation::SwitchWorkbook { to: second.workbook_id().unwrap() }).unwrap();
    assert_eq!(runtime.active_workbook(), second.shown_workbook());
    assert_eq!(listed(&one), "*A.xlsx! B.xlsm Book1");
    assert_eq!(open(&two, "A.xlsx", calc_host::blank_package()).unwrap(), second.workbook_id().unwrap());
    assert_eq!(runtime.active_workbook(), first.shown_workbook());
    assert!(second.without_window().unwrap().is_empty());

    // Another default holds in every window.
    two.run(Operation::SetMacroSecurity(MacroSecurity::Off)).unwrap();
    first.take_default_policy(second.macro_policy());
    assert_eq!(first.macro_policy().level(), MacroSecurity::Off);
    assert!(!second.file_macros_enabled());

    one.run(Operation::SwitchWorkbook { to: third.workbook_id().unwrap() }).unwrap();
    third.close_with_window().unwrap();
    drop(third);
    assert_eq!(runtime.active_workbook(), first.shown_workbook());
    assert_eq!(listed(&two), "A.xlsx! *B.xlsm");

    // An empty window that the program makes takes the first file opened there.
    let empty = first.make_empty_beside().unwrap();
    assert_eq!(first.without_window().unwrap(), [empty]);
    let fourth = first.beside(empty).unwrap();
    let four = connect(&fourth);
    let kept = open(&four, "C.xlsx", calc_host::blank_package()).unwrap();
    assert_eq!(kept, fourth.workbook_id().unwrap());
    assert_eq!(listed(&four), "A.xlsx! B.xlsm *C.xlsx");
}

/// `Workbooks.Open` returns when the opened workbook's own opening macro has ended (Excel 16.0.20729 answers the same). A
/// form of that macro shows in the page of the workbook whose macro opens it, one at a time.
#[test]
fn dc_gun61__a_macro_waits_for_the_form_of_a_workbook_that_it_opens() {
    use calc_host::automation::HostRuntime;
    let folder = std::env::temp_dir().join(format!("dna-calc-opened-forms-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    let form_book = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/dnacalc/tests/fixtures/userforms/controls.xlsm");
    for name in ["One.xlsm", "Two.xlsm"] {
        std::fs::copy(form_book, folder.join(name)).unwrap();
    }
    let opener = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Both()
    Workbooks.Open ThisWorkbook.Path & Application.PathSeparator & "One.xlsm"
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = Workbooks("One.xlsm").Worksheets(1).Range("B1").Value2
    Workbooks.Open ThisWorkbook.Path & Application.PathSeparator & "Two.xlsm"
    ThisWorkbook.Worksheets(1).Range("A2").Value2 = ActiveWorkbook.Name & ActiveWorkbook.Worksheets(1).Range("B1").Value2
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let mut session = HostSession::open_named(
        Arc::new(MemorySource::new(opener)), &OpenPolicy::default(), HostOptions::default(), "Opener.xlsm",
    ).unwrap();
    session.set_file_location(folder.join("Opener.xlsm").to_string_lossy().into_owned());
    let runtime = HostRuntime::new();
    let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
    let first = SkinHost::attach(runtime.clone(), workbook, false, HostProfile::new(HostKind::local())).unwrap();
    first.remember_choices(Rc::new(Files(Kept::default())), None);
    first.start_file_macros(
        calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(MacroSecurity::Unguarded), calc_host_vba::FileOrigin::Local,
    ).unwrap();
    first.keep_to_own_window(&Rc::default());
    let sent = Rc::new(RefCell::new(Vec::<serde_json::Value>::new()));
    let link = calc_vba::calcforms::MessageLink::start({
        let sent = sent.clone();
        move |message| sent.borrow_mut().push(serde_json::from_str(&message).unwrap())
    });
    let forms = |part: &str| -> Vec<u64> {
        sent.borrow().iter().filter_map(|message| message.get(part)).filter_map(|of| of.get("form").unwrap_or(of).as_u64()).collect()
    };
    let page = first.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let ask = WorkbookRequest::ReviewMacro { procedure: Some("Module1.Both".into()) };
    let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(&page, 2, ask) else { panic!() };
    // A carrier that can get the reply later.
    let run = WorkbookRequest::Run(Operation::RunMacro { approval: review.approval.unwrap() });
    let packet = Packet { envelope: Envelope::new(3, Message::WorkbookRequest(run)), bytes: None };
    assert!(page.handle_later(packet).is_none());

    let cell = |row: u32| {
        let Sheet(slot, generation) = first.with_session(SelectionCause::Open, |book| Sheet::of(book.host().sheets()[0].id()));
        let at = Key(slot, generation, row, 1);
        let query = query::Cells { interest: Interest::Area(Area(at, at)) };
        let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
        let answer = query::Cells::decode(page.ask(query.request(), budget).unwrap()).unwrap();
        answer.body.cells.first().map(|cell| cell.shown.value.display()).unwrap_or_default()
    };
    for at in 0..2 {
        assert!(runtime.macro_waits());
        assert_eq!((forms("open").len(), first.without_window()), (at + 1, None));
        assert_eq!((cell(1), cell(2)), (if at == 1 { "after" } else { "" }.to_owned(), String::new()));
        let form = forms("open")[at];
        assert!(link.take(serde_json::json!({ "form": form, "event": "close" }).to_string()).unwrap());
        assert!(first.form_input_came().unwrap());
        assert!(forms("close").contains(&form));
    }
    assert!(!runtime.macro_waits());
    assert_eq!((cell(1), cell(2)), ("after".to_owned(), "Two.xlsmafter".to_owned()));

    let waiting = first.without_window().unwrap();
    assert_eq!(waiting.len(), 2);
    let failures = |host: &SkinHost| host.with_session(SelectionCause::Open, |book| book.workbook_event_failures().failures.len());
    for id in waiting {
        let window = first.beside(id).unwrap();
        assert!(window.file_macros_enabled() && !window.start_with_page(), "its opening macro has run");
        assert_eq!(failures(&window), 0);
    }
    assert_eq!(forms("open").len(), 2);
    std::fs::remove_dir_all(folder).unwrap();
}

/// The page's journal brings back what the person typed. What a macro did when it heard of that needs a copy.
#[test]
fn dc_o1yy3__what_a_macro_adds_to_a_typed_change_is_not_in_the_journal() {
    let source = Arc::new(MemorySource::new(calc_host::blank_package()));
    let host = SkinHost::new(HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap());
    let policy = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, calc_host_vba::FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let handler = "Private Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)
 If Target.Column = 1 Then Sh.Range(\"C1\").Value2 = 8
End Sub
";
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", ""), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", handler),
    ]));
    host.stage_desktop_file("B.xlsm".into(), "/one/B.xlsm".into(), bytes.clone(), calc_host_vba::FileOrigin::Local);
    let ask = Message::WorkbookRequest(WorkbookRequest::Open { name: "B.xlsm".into() });
    page.handle(Packet { envelope: Envelope::new(2, ask), bytes: Some(bytes) });
    assert!(host.file_macros_enabled());
    while page.next_frame().unwrap().is_some() {}
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
    let sheet = query::Summary::decode(page.ask(query::Summary.request(), budget).unwrap()).unwrap().body.sheets[0].sheet;
    let enter = |id: u64, column: u32| {
        let at = Key(sheet.0, sheet.1, 1, column);
        let changes = vec![Change::Model(ModelChange::Enter { at, text: "5".into(), over: false })];
        let batch = Batch { id: id.to_string(), workbook: None, base: None, expects: vec![], selection_seq: None, label: None, changes };
        let reply = request(&page, id, WorkbookRequest::Commit(batch));
        assert!(matches!(reply, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{reply:?}");
    };
    enter(10, 2);
    assert_eq!(host.unjournaled(), None);
    enter(11, 1);
    assert!(host.unjournaled().is_some());
    enter(12, 2);
    assert!(host.unjournaled().is_some(), "a later change of the person does not hide it");
    assert_eq!(host.copy_for_recovery().unwrap().0, "B.xlsm");
    assert_eq!(host.unjournaled(), None);
    enter(13, 2);
    assert_eq!(host.unjournaled(), None);
}

/// The program ends after a macro's `Application.Quit`. Only a macro with full rights can discard changes unasked.
/// The macro goes on, here in a file that has no styles part, whose numbers are General.
#[test]
fn dc_o1yy3__a_macro_ends_the_program() {
    use calc_host_vba::FileOrigin;
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", ""),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", r#"Private Sub Workbook_Open()
    Application.DisplayAlerts = False
    Application.Quit
    Worksheets(1).Range("B1").Value = 1
    If Worksheets(1).Range("B1").Value = 1 Then Worksheets(1).Range("A1").Value = "went on"
End Sub
"#),
    ]));
    let quits = |level, can_end| {
        let host = SkinHost::new(HostSession::open(
            Arc::new(MemorySource::new(bytes.clone())), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap());
        let runtime = host.runtime();
        if can_end {
            runtime.let_macros_quit();
        }
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), FileOrigin::Local).unwrap();
        let went_on = host.with_session(calc_skin::SelectionCause::Open, |session| {
            let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
            let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
            let calc_host::ProjectedValue::Literal(value) = shown.cells()[0].value() else { return false };
            value.as_text().is_some_and(|text| text.to_string_lossy() == "went on")
        });
        (runtime.take_quit(), went_on)
    };
    assert_eq!(quits(MacroSecurity::Unguarded, false), (None, false), "a page can't end");
    assert_eq!(quits(MacroSecurity::Unguarded, true), (Some(false), true));
    assert_eq!(quits(MacroSecurity::Guarded, true), (Some(true), true));
}

/// `ThisWorkbook.Close` closes the workbook after its macro. Only a macro with full rights can discard changes unasked.
/// Its code ends at the Close, with what called it and whatever `On Error` says (Excel 16.0.20729).
#[test]
fn dc_oxh8w_75__a_macro_closes_its_own_workbook() {
    use calc_host_vba::FileOrigin;
    let closes_by = |call: &str, how: &str, level, can_close| {
        let code = format!(
            "Private Sub Workbook_Open()\n    On Error Resume Next\n    {call}\n    Worksheets(1).Range(\"A1\").Value = \"went on\"\nEnd Sub\n\
             Public Sub Shut()\n    On Error Resume Next\n    {how}\n    Worksheets(1).Range(\"A1\").Value = \"went on\"\nEnd Sub\n"
        );
        let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
            ("Module1", ""), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", &code),
        ]));
        let host = SkinHost::new(HostSession::open(
            Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap());
        let runtime = host.runtime();
        if can_close {
            runtime.let_macros_quit();
        }
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), FileOrigin::Local).unwrap();
        let own = host.file().unwrap().workbook.0;
        let went_on = host.with_session(calc_skin::SelectionCause::Open, |session| {
            let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
            let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
            let calc_host::ProjectedValue::Literal(value) = shown.cells()[0].value() else { return false };
            value.as_text().is_some_and(|text| text.to_string_lossy() == "went on")
        });
        assert_eq!(went_on, !can_close, "{how}");
        let asked = runtime.take_close();
        assert_eq!(runtime.take_close(), None, "asked once");
        asked.map(|(id, ask)| (id == own, ask))
    };
    let closes = |how: &str, level, can_close| closes_by("Shut", how, level, can_close);
    use MacroSecurity::{Guarded, Unguarded};
    assert_eq!(closes_by("Application.Run \"ThisWorkbook.Shut\"", "ThisWorkbook.Close", Unguarded, true), Some((true, true)));
    assert_eq!(closes("ThisWorkbook.Close", Unguarded, true), Some((true, true)));
    assert_eq!(closes("ThisWorkbook.Close SaveChanges:=False", Unguarded, true), Some((true, false)));
    assert_eq!(closes("ActiveWorkbook.Close False", Guarded, true), Some((true, true)));
    assert_eq!(closes("Application.DisplayAlerts = False: ThisWorkbook.Close", Unguarded, true), Some((true, false)));
    // One without a file is asked about, as Excel shows its Save As window.
    assert_eq!(closes("ThisWorkbook.Saved = False: ThisWorkbook.Close True", Unguarded, true), Some((true, true)));
    assert_eq!(closes("Workbooks.Close", Unguarded, true), Some((true, true)));
    assert_eq!(closes("ThisWorkbook.Close False", Unguarded, false), None, "a page keeps it open");
}

/// A bare name in the code of a workbook or a sheet means that workbook or sheet, also while another one is active.
#[test]
fn dc_jiaqa__a_workbooks_and_a_sheets_own_code_mean_themselves() {
    use calc_host_vba::FileOrigin;
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", "Public Sub Active()\n    Range(\"A3\").Value = \"active\"\nEnd Sub\n"),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", "Public Sub Own()\n    Range(\"A2\").Value = \"sheet\"\nEnd Sub\n"),
        ("ThisWorkbook", r#"Private Sub Workbook_Open()
    Workbooks.Add
    Worksheets(1).Range("A1").Value = "workbook"
    Sheet1.Own
    Active
End Sub
"#),
    ]));
    let host = SkinHost::new(HostSession::open(
        Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(),
    ).unwrap());
    let level = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, level, FileOrigin::Local).unwrap();
    let words = |session: &HostSession| -> Vec<_> {
        let sheet = session.host().sheets()[0].id();
        let cells = (1..=3).map(|row| calc_host::value::CellKey::new(sheet, row, 1).unwrap()).collect();
        let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells }).unwrap();
        shown.cells().iter().map(|cell| match cell.value() {
            calc_host::ProjectedValue::Literal(value) => value.as_text().unwrap().to_string_lossy(),
            _ => String::new(),
        }).collect()
    };
    let runtime = host.runtime();
    let books = runtime.open_workbook_ids();
    let said = |id: u64| words(&runtime.session_of(id).unwrap().borrow());
    assert_eq!(said(books[0]), ["workbook", "sheet", ""]);
    assert_eq!(said(books[1]), ["", "", "active"]);
}

/// Excel 16.0.20729 (review-questions.tsv, 26 Dec 2026) on what a bare name means in the code of a workbook, a sheet and
/// a module, with that workbook active and with another one.
#[test]
fn dc_jiaqa__a_bare_name_means_what_excel_says_while_another_workbook_is_active() {
    let book = "Public Function Ask() As String
    Ask = Worksheets(1).Name & \"/\" & Sheets.Count & \"/\" & ActiveSheet.Name & \"/\" & Range(\"A1\").Value & \"/\" & Name
End Function
Private Sub Workbook_Open()
    Worksheets(1).Name = \"First of B\"
    Worksheets(1).Range(\"A1\").Value = \"B first A1\"
    Worksheets.Add After:=Worksheets(1)
    Worksheets(2).Range(\"A1\").Value = \"B second A1\"
    Worksheets(1).Activate
    Dim here As String, there As String, other As Workbook
    here = Ask() & \";\" & Sheet1.Ask() & \";\" & AskPlain()
    Set other = Workbooks.Add
    other.Worksheets(1).Name = \"First of A\"
    other.Worksheets(1).Range(\"A1\").Value = \"A first A1\"
    other.Worksheets.Add Before:=other.Worksheets(1)
    other.Worksheets(1).Name = \"Sheet3\"
    other.Worksheets.Add After:=other.Worksheets(2)
    other.Worksheets(2).Activate
    there = Ask() & \";\" & Sheet1.Ask() & \";\" & AskPlain()
    Application.StatusBar = here & \"|\" & there
End Sub
";
    let sheet = "Public Function Ask() As String
    Ask = Range(\"A1\").Value & \"/\" & Cells(1, 1).Value & \"/\" & Worksheets(1).Name & \"/\" & ActiveSheet.Name
End Function
";
    let module = "Public Function AskPlain() As String
    AskPlain = Worksheets(1).Name & \"/\" & Sheets.Count & \"/\" & Range(\"A1\").Value
End Function
";
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", module), ("PrivateModule", "Option Private Module\n"), ("Sheet1", sheet), ("ThisWorkbook", book),
    ]));
    let source = Arc::new(MemorySource::new(bytes));
    let host = SkinHost::new(HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap());
    let level = MacroPolicy::stored(MacroSecurity::Guarded);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, level, calc_host_vba::FileOrigin::Local).unwrap();
    let said = host.runtime().status_bar().unwrap();
    let said: Vec<Vec<&str>> = said.split('|').map(|part| part.split(';').collect()).collect();
    // The code of a sheet here is the first sheet's, where Excel was asked about the second's.
    let own = |answer: &str| answer.rsplit_once('/').unwrap().0.to_owned();
    assert_eq!(own(said[0][0]), "First of B/2/First of B/B first A1");
    assert_eq!(own(said[1][0]), "First of B/2/First of B/A first A1");
    assert_eq!(said[0][0].rsplit('/').next(), said[1][0].rsplit('/').next(), "the workbook's own name");
    assert_eq!(said[0][1..], ["B first A1/B first A1/First of B/First of B", "First of B/2/B first A1"]);
    assert_eq!(said[1][1..], ["B first A1/B first A1/Sheet3/First of A", "Sheet3/3/A first A1"]);
}

/// A workbook that opens another as it opens itself, which opens a third with a form: each waits for the next, and hears
/// what it did. The one left hears that it is left.
#[test]
fn dc_gun61__workbooks_that_open_each_other_wait_for_each_other() {
    let folder = std::env::temp_dir().join(format!("dna-calc-opened-chain-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/dnacalc/tests/fixtures/userforms/controls.xlsm"), folder.join("Last.xlsm"),
    ).unwrap();
    let book = |next: &str| vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", ""),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", &format!(r#"Private Sub Workbook_Open()
    Dim opened As Workbook
    Set opened = Workbooks.Open(ThisWorkbook.Path & Application.PathSeparator & "{next}")
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = "after " & opened.Name & " " & opened.Worksheets(1).Range("B1").Value2
End Sub
Private Sub Workbook_Deactivate()
    ThisWorkbook.Worksheets(1).Range("B2").Value2 = "left"
End Sub
"#)),
    ]));
    std::fs::write(folder.join("Middle.xlsm"), book("Last.xlsm")).unwrap();
    let mut session = HostSession::open_named(
        Arc::new(MemorySource::new(book("Middle.xlsm"))), &OpenPolicy::default(), HostOptions::default(), "First.xlsm",
    ).unwrap();
    session.set_file_location(folder.join("First.xlsm").to_string_lossy().into_owned());
    let runtime = HostRuntime::new();
    let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), workbook, false, HostProfile::new(HostKind::local())).unwrap();
    let sent = Rc::new(RefCell::new(Vec::<serde_json::Value>::new()));
    let link = calc_vba::calcforms::MessageLink::start({
        let sent = sent.clone();
        move |message| sent.borrow_mut().push(serde_json::from_str(&message).unwrap())
    });
    host.remember_choices(Rc::new(Files(Kept::default())), None);
    host.keep_to_own_window(&Rc::default());
    host.start_file_macros(
        calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(MacroSecurity::Unguarded), calc_host_vba::FileOrigin::Local,
    ).unwrap();
    host.show_waiting_prompt();
    assert!(runtime.macro_waits());
    assert_eq!(runtime.open_workbook_ids().len(), 3);
    let form = sent.borrow().iter().find_map(|message| message.get("open").map(|open| open["form"].clone())).expect("a form");
    assert!(link.take(serde_json::json!({ "form": form, "event": "close" }).to_string()).unwrap());
    assert!(host.form_input_came().unwrap());
    assert!(!runtime.macro_waits());
    let texts = |id: u64| {
        let session = runtime.session_of(id).unwrap();
        let session = session.borrow();
        assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures().failures);
        let sheet = session.host().sheets()[0].id();
        [1, 2].map(|row| {
            match session.host().model().cell(calc_host::value::CellKey::new(sheet, row, 2).unwrap()) {
                Some(calc_host::CellInput::Text(text)) => text.text().to_string_lossy(),
                other => format!("{other:?}"),
            }
        })
    };
    let ids = runtime.open_workbook_ids();
    let (first, middle) = (texts(ids[0]), texts(ids[1]));
    assert_eq!(first, ["after Middle.xlsm after Last.xlsm after", "left"]);
    assert_eq!(middle, ["after Last.xlsm after", "left"]);
    std::fs::remove_dir_all(folder).unwrap();
}

/// The choices kept for each workbook, with its file on this computer.
struct Files(Kept);
impl calc_skin_host::WorkbookChoices for Files {
    fn windows_compatibility(&self) -> calc_skin_host::WindowsCompatibility {
        self.0.windows_compatibility()
    }
    fn read(&self, workbook: &str) -> calc_skin_host::WorkbookChoice {
        self.0.read(workbook)
    }
    fn keep(&self, workbook: &str, choice: &calc_skin_host::WorkbookChoice) -> Result<(), String> {
        self.0.keep(workbook, choice)
    }
    fn file(&self, workbook: &str) -> (calc_host_vba::FileOrigin, Option<Vec<u8>>) {
        use calc_host_vba::FileOrigin;
        let origin = if workbook.contains("download") { FileOrigin::Zone(3) } else { FileOrigin::Local };
        (origin, std::fs::read(workbook).ok())
    }
}

/// A workbook that a macro opens has the level of its own file, not the level of the workbook that opened it, and its macros
/// run as it comes on show. A lower default ends the macros of workbooks that are not on show.
#[test]
fn dc_o1yy3__each_open_workbook_keeps_its_own_macro_security() {
    use calc_host_vba::FileOrigin;
    use MacroSecurity::{Guarded, Off, Unguarded};
    let folder = std::env::temp_dir().join(format!("dna-calc-own-levels-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    for name in ["download.xlsm", "mine.xlsm"] {
        std::fs::write(folder.join(name), open_events_book()).unwrap();
    }
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Download()
    Workbooks.Open ThisWorkbook.Path & Application.PathSeparator & "download.xlsm"
End Sub
Public Sub Mine()
    Workbooks.Open ThisWorkbook.Path & Application.PathSeparator & "mine.xlsm"
End Sub
Public Sub FromDownload()
    Workbooks.Add ThisWorkbook.Path & Application.PathSeparator & "download.xlsm"
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let mut session = HostSession::open_named(
        Arc::new(MemorySource::new(bytes.clone())), &OpenPolicy::default(), HostOptions::default(), "Book.xlsm",
    ).unwrap();
    session.set_file_location(folder.join("Book.xlsm").to_string_lossy().into_owned());
    let host = SkinHost::new(session);
    host.follow_active_workbook();
    host.remember_choices(Rc::new(Files(Kept::default())), Some(&bytes));
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(Unguarded), FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let shows = || {
        while page.next_frame().unwrap().is_some() {}
        let formulas = host.with_session(SelectionCause::Open, |session| session.formula_policy().level());
        let (_, status, _) = macro_status(&page);
        assert_eq!(formulas, status.policy.level());
        (host.file().unwrap().name, status.policy.level(), status.enabled)
    };
    let seq = std::cell::Cell::new(1);
    let run = |name: &str| {
        seq.set(seq.get() + 1);
        let ask = WorkbookRequest::ReviewMacro { procedure: Some(format!("Module1.{name}")) };
        let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(&page, seq.get(), ask) else { panic!() };
        page.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();
    };
    let main = macro_status(&page).0;
    let shown = |name: &str, level, enabled| (name.to_owned(), level, enabled);
    run("Download");
    assert_eq!(shows(), shown("download.xlsm", Off, false), "the default does not reach a download");
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    assert_eq!(shows(), shown("Book.xlsm", Unguarded, true));
    run("FromDownload");
    let (_, level, enabled) = shows();
    assert_eq!((level, enabled), (Off, false), "nor a new workbook made from one");
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    run("Mine");
    assert_eq!(shows(), shown("mine.xlsm", Unguarded, true));
    let mine = macro_status(&page).0;
    page.run(Operation::SetWorkbookMacros { workbook: mine, level: Some(Guarded), unblock: false }).unwrap();
    assert_eq!(shows(), shown("mine.xlsm", Guarded, true));

    // Off from here: the first workbook's macros end at once, and the one with a level of its own keeps it.
    page.run(Operation::SetMacroSecurity(Off)).unwrap();
    assert_eq!(shows(), shown("mine.xlsm", Guarded, true));
    let first = host.other_files().into_iter().find(|(_, file)| file.name == "Book.xlsm").unwrap().0;
    let level = host.runtime().session_of(first).unwrap().borrow().formula_policy().level();
    assert_eq!(level, Off);
    page.run(Operation::SwitchWorkbook { to: main }).unwrap();
    assert_eq!(shows(), shown("Book.xlsm", Off, false));
    page.run(Operation::SetMacroSecurity(Unguarded)).unwrap();
    assert_eq!(shows(), shown("Book.xlsm", Unguarded, true));
    page.run(Operation::SwitchWorkbook { to: mine }).unwrap();
    assert_eq!(shows(), shown("mine.xlsm", Guarded, true));
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: macros of the program on Linux and macOS read and write this computer's files, by its own paths or, where
/// the person chose Windows compatibility for the workbook, by Windows paths.
#[cfg(not(windows))]
#[test]
fn desktop_macros_name_files_as_the_person_chose_for_the_workbook() {
    use calc_host_vba::FileOrigin;
    let folder = std::env::temp_dir().join(format!("dna-calc-own-files-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Note()
    Dim at As String
    at = ThisWorkbook.Path & Application.PathSeparator & "Note.txt"
    Open at For Output As #1
    Print #1, ThisWorkbook.FullName
    Close #1
    Application.StatusBar = at
End Sub
Public Sub Move()
    ThisWorkbook.Worksheets(1).Range("A1").Formula = "=CELL(""filename"",A1)"
    ThisWorkbook.SaveAs ThisWorkbook.Path & Application.PathSeparator & "Moved.xlsm"
    Application.StatusBar = ThisWorkbook.FullName
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let book = path("Book.xlsm");
    std::fs::write(&book, &bytes).unwrap();
    let open = |policy: MacroPolicy, kept: &Rc<Kept>| {
        let mut session = HostSession::open_named(
            Arc::new(MemorySource::new(bytes.clone())), &OpenPolicy::default(), HostOptions::default(), "Book.xlsm",
        ).unwrap();
        session.set_file_location(book.clone());
        let host = SkinHost::new(session);
        host.remember_choices(kept.clone(), Some(&bytes));
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        (host, page)
    };
    let note = || std::fs::read_to_string(folder.join("Note.txt")).ok().map(|text| text.trim_end().to_owned());
    let run = |page: &calc_skin_host::Connection, name: &str| {
        let procedure = Some(format!("Module1.{name}"));
        let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(page, 2, WorkbookRequest::ReviewMacro { procedure }) else { panic!() };
        let approval = review.approval.unwrap();
        page.run(Operation::RunMacro { approval })
    };

    let kept = Rc::new(Kept::default());
    let (host, page) = open(MacroPolicy::stored(MacroSecurity::Unguarded), &kept);
    let (workbook, status, _) = macro_status(&page);
    assert_eq!((status.enabled, status.windows_compatibility), (true, Some(false)), "{status:?}");
    run(&page, "Note").unwrap();
    assert_eq!(note().as_deref(), Some(book.as_str()));

    page.run(Operation::SetWindowsCompatibility { workbook, on: true }).unwrap();
    let (_, status, _) = macro_status(&page);
    assert_eq!((status.enabled, status.windows_compatibility, status.error), (true, Some(true), None));
    assert!(calc_skin_host::WorkbookChoices::read(&*kept, &book).windows_compatibility);
    run(&page, "Note").unwrap();
    let seen = note().unwrap();
    assert!(seen.as_bytes()[1] == b':' && seen.ends_with("\\Book.xlsm"), "{seen}");
    // The program keeps the computer's own path when a macro saves the workbook under a Windows one.
    // An edit goes with it, and the title follows (dc-qqzy2).
    let name = |title: &str, unsaved| (title.to_owned(), unsaved);
    page.watch(WorkbookQuery::Summary, BUDGET).unwrap();
    let titles = || {
        let mut titles = Vec::new();
        while let Some(frame) = page.next_frame().unwrap() {
            for update in frame.updates {
                if let Update::Ready { body, .. } = update {
                    let summary: WorkbookSummary = serde_json::from_value(body).unwrap();
                    titles.push((summary.name, summary.edited));
                }
            }
        }
        titles
    };
    host.with_session(SelectionCause::Open, |session| session.set_saved(false));
    assert_eq!(titles(), [name("Book.xlsm", true)]);
    run(&page, "Move").unwrap();
    assert_eq!(titles().last(), Some(&name("Moved.xlsm", false)));
    assert_eq!(host.file().unwrap().location, Some(path("Moved.xlsm")));
    assert!(!host.file().unwrap().unsaved);
    // Its formulas read the new name as well.
    let at = Key::of(calc_host::value::CellKey::new(host.with_session(SelectionCause::Open, |session| session.host().sheets()[0].id()), 1, 1).unwrap());
    let shown = page.ask(WorkbookQuery::Cells { interest: Interest::Area(Area(at, at)) }, BUDGET).unwrap();
    assert!(shown.body["cells"][0]["text"].as_str().is_some_and(|text| text.contains("[Moved.xlsm]")), "{shown:?}");
    assert!(folder.join("Moved.xlsm").is_file());

    // The choice is kept for the file, and gives no right.
    std::fs::remove_file(folder.join("Note.txt")).unwrap();
    let (_, page) = open(MacroPolicy::stored(MacroSecurity::Guarded), &kept);
    assert_eq!(macro_status(&page).1.windows_compatibility, Some(true));
    let _ = run(&page, "Note");
    assert_eq!(note(), None);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: the desktop program starts with a stored or command-line policy and a real VBA file.
#[test]
fn desktop_levels_run_workbook_open_before_auto_open_and_respect_pins() {
    use calc_host_vba::FileOrigin;
    for policy in [
        MacroPolicy::stored(MacroSecurity::Guarded),
        MacroPolicy::resolve(MacroSecurity::Off, true, None, None),
        MacroPolicy::resolve(MacroSecurity::Unguarded, false, None, Some(MacroSecurity::Off)),
    ] {
        let session = HostSession::open_named(Arc::new(MemorySource::new(open_events_book())),
            &OpenPolicy::default(), HostOptions::default(), "Start.xlsm").unwrap();
        let sheet = session.host().sheets()[0].id();
        let host = SkinHost::new(session);
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        let (workbook, status, edited) = macro_status(&page);
        assert_eq!(status.policy, policy);
        assert_eq!(status.enabled, policy.runs_on_open().is_some(), "{status:?}");
        assert_eq!(edited, status.enabled);
        if status.enabled {
            let at = Key::of(calc_host::value::CellKey::new(sheet, 1, 1).unwrap());
            let q = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
            let answer = query::Cells::decode(page.ask(q.request(), Budget {
                cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000,
            }).unwrap()).unwrap();
            assert_eq!(answer.body.cells[0].shown.value, RawValue::Number { bits: 41f64.to_bits() });
        }
        if policy.pinned().is_some() {
            assert!(page.run(Operation::SetMacroSecurity(MacroSecurity::Guarded)).is_err());
            assert!(page.run(Operation::EnableFileMacros { workbook }).is_err());
            assert_eq!(host.macro_policy(), policy);
        } else {
            page.run(Operation::SetMacroSecurity(MacroSecurity::Off)).unwrap();
            assert!(!macro_status(&page).1.enabled);
        }
    }
}

/// A page of the browser worker or `dnacalc serve`, whose files are opened from bytes the page hands over.
struct PageBook {
    host: SkinHost,
    page: calc_skin_host::Connection,
}

const REVIEWED: &str = "Public Sub Fill()\n Range(\"A1\").Value2 = Range(\"A1\").Value2 + 7\nEnd Sub\n";

fn reviewed_book() -> Vec<u8> {
    vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", REVIEWED),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", "Public Sub Workbook_Open()\n Range(\"B1\").Value2 = 40\nEnd Sub\n"),
    ]))
}

impl PageBook {
    fn new(runtime: &Rc<HostRuntime>, policy: MacroPolicy) -> Self {
        let blank = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap();
        let id = runtime.adopt(Rc::new(RefCell::new(blank)));
        let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
        host.start_file_macros(calc_skin_host::MacroCarrier::Page, policy, calc_skin_host::FileOrigin::Unknown).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        Self { host, page }
    }

    fn open(&self, bytes: Vec<u8>) {
        let reply = self.page.handle(Packet {
            envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name: "Page.xlsm".into() })),
            bytes: Some(bytes),
        });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{reply:?}");
    }

    /// Opens `bytes` as a file the host itself placed: only then does the host know its origin.
    fn open_from(&self, bytes: Vec<u8>, origin: calc_skin_host::FileOrigin) {
        self.host.stage_desktop_file("Page.xlsm".into(), "/books/Page.xlsm".into(), bytes.clone(), origin);
        self.open(bytes);
    }

    fn run(&self, operation: Operation) -> Message {
        request(&self.page, 2, WorkbookRequest::Run(operation))
    }

    fn review(&self) -> MacroReview {
        match request(&self.page, 3, WorkbookRequest::ReviewMacro { procedure: Some("Module1.Fill".into()) }) {
            Message::WorkbookReply(WorkbookReply::MacroReview(review)) => review,
            other => panic!("{other:?}"),
        }
    }

    /// The number shown in column `column` of row 1, 0 for an empty cell.
    fn shown(&self, column: u32) -> f64 {
        let sheet = self.host.with_session(SelectionCause::Open, |session| session.host().sheets()[0].id());
        let at = Key::of(calc_host::value::CellKey::new(sheet, 1, column).unwrap());
        let q = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
        let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
        let answer = query::Cells::decode(self.page.ask(q.request(), budget).unwrap()).unwrap();
        match answer.body.cells.first().map(|cell| cell.shown.value.clone()) {
            Some(RawValue::Number { bits }) => f64::from_bits(bits),
            _ => 0.0,
        }
    }
}

/// dc-5rokn: with macros Off nothing of the file runs and nothing is approved; at Guarded, which the person chose in
/// the page, the procedure they reviewed runs once. A file the browser handed over never runs by itself.
#[test]
fn a_page_runs_only_the_reviewed_procedure_and_only_when_allowed() {
    let book = PageBook::new(&HostRuntime::new(), MacroPolicy::default());
    book.open(reviewed_book());
    let (id, held, edited) = macro_status(&book.page);
    assert!(!held.enabled && !edited && held.blocked.is_some(), "{held:?}");
    let off = book.review();
    assert!(off.approval.is_none() && off.blocked.is_some(), "{off:?}");
    assert_eq!(off.available_modes, [MacroSecurity::Off, MacroSecurity::Guarded]);
    assert!(matches!(book.run(Operation::RunMacro { approval: 1 }), Message::Failure(_)));
    assert!(matches!(book.run(Operation::EnableFileMacros { workbook: WorkbookId(id.0 + 1) }), Message::Failure(_)));
    assert!(matches!(book.run(Operation::SetMacroSecurity(MacroSecurity::Unguarded)), Message::Failure(_)));
    assert_eq!((book.shown(1), book.shown(2)), (0.0, 0.0));

    book.run(Operation::SetMacroSecurity(MacroSecurity::Guarded));
    // Reopened at the level the page chose, the unverified file is still held.
    book.open(reviewed_book());
    assert!(!macro_status(&book.page).1.enabled);
    assert_eq!((book.shown(1), book.shown(2)), (0.0, 0.0));
    let approval = book.review().approval.expect("a Guarded review approves");
    let ran = book.run(Operation::RunMacro { approval });
    assert!(matches!(&ran, Message::WorkbookReply(WorkbookReply::MacroRun(run)) if run.error.is_none()), "{ran:?}");
    assert_eq!((book.shown(1), book.shown(2)), (7.0, 0.0));
    assert!(matches!(book.run(Operation::RunMacro { approval }), Message::Failure(_)), "an approval runs once");
    assert_eq!(book.shown(1), 7.0);

    // Off again takes the approval of a review made before it.
    let approval = book.review().approval.unwrap();
    book.run(Operation::SetMacroSecurity(MacroSecurity::Off));
    assert!(matches!(book.run(Operation::RunMacro { approval }), Message::Failure(_)));
    assert_eq!(book.shown(1), 7.0);
}

/// Govert, 28 December 2026: one press in a page starts all macros of its file at Guarded, as in the Windows app. That
/// holds for the open file alone, and never above Guarded.
#[test]
fn one_press_in_a_page_starts_the_macros_of_its_file_alone() {
    let guarded = |workbook| Operation::SetWorkbookMacros { workbook, level: Some(MacroSecurity::Guarded), unblock: false };
    // Also when the page's default level is Guarded already: that starts nothing by itself.
    for default in [MacroSecurity::Off, MacroSecurity::Guarded] {
        let book = PageBook::new(&HostRuntime::new(), MacroPolicy::default());
        book.run(Operation::SetMacroSecurity(default));
        book.open(reviewed_book());
        let (id, held, edited) = macro_status(&book.page);
        assert_eq!(held.levels, [MacroSecurity::Off, MacroSecurity::Guarded]);
        assert!(held.offers_guarded() && !held.enabled && !edited && held.runs_at() == MacroSecurity::Off, "{held:?}");
        for unblock in [false, true] {
            let above = Operation::SetWorkbookMacros { workbook: id, level: Some(MacroSecurity::Unguarded), unblock };
            assert!(matches!(book.run(above), Message::Failure(_)));
        }
        assert_eq!(book.shown(2), 0.0);

        assert!(!matches!(book.run(guarded(id)), Message::Failure(_)));
        let (_, runs, _) = macro_status(&book.page);
        assert!(runs.enabled && runs.error.is_none() && !runs.offers_guarded() && runs.runs_at() == MacroSecurity::Guarded, "{runs:?}");
        assert_eq!((runs.policy.own(), runs.policy.default_level()), (Some(MacroSecurity::Guarded), default));
        assert_eq!(book.shown(2), 40.0, "Workbook_Open ran");

        // The next file waits again, the same bytes too.
        book.open(reviewed_book());
        let (next, held, _) = macro_status(&book.page);
        assert!(held.offers_guarded() && held.policy.own().is_none(), "{held:?}");
        assert_eq!(book.shown(2), 0.0);
        assert!(matches!(book.run(guarded(id)), Message::Failure(_)), "the word was on the other file");
        // Off is a decision too: nothing runs, and nothing is offered again.
        book.run(guarded(next));
        assert!(macro_status(&book.page).1.enabled);
        book.run(Operation::SetWorkbookMacros { workbook: next, level: Some(MacroSecurity::Off), unblock: false });
        let (_, off, _) = macro_status(&book.page);
        assert!(!off.enabled && !off.offers_guarded() && off.runs_at() == MacroSecurity::Off, "{off:?}");
    }
}

/// dc-5rokn: a page changes neither the operator's pin nor what the host knows about a file's origin.
#[test]
fn a_page_overrides_neither_a_pin_nor_a_denied_origin() {
    use calc_skin_host::FileOrigin;
    for (level, runs) in [(MacroSecurity::Off, false), (MacroSecurity::Guarded, true)] {
        let policy = MacroPolicy::pinned_for_serve(level);
        let book = PageBook::new(&HostRuntime::new(), policy);
        book.open(reviewed_book());
        for other in MacroSecurity::ALL.into_iter().filter(|other| *other != level) {
            assert!(matches!(book.run(Operation::SetMacroSecurity(other)), Message::Failure(_)), "{other:?}");
        }
        assert_eq!(book.host.macro_policy(), policy);
        let (id, status, _) = macro_status(&book.page);
        assert_eq!(status.enabled, runs, "the operator's level decides what runs on open: {status:?}");
        assert!(matches!(book.run(Operation::EnableFileMacros { workbook: id }), Message::Failure(_)));
        assert_eq!(book.shown(2), if runs { 40.0 } else { 0.0 });
        let review = book.review();
        assert_eq!(review.approval.is_some(), runs, "{review:?}");
        assert!(review.available_modes.is_empty());
    }
    let book = PageBook::new(&HostRuntime::new(), MacroPolicy::default());
    book.run(Operation::SetMacroSecurity(MacroSecurity::Guarded));
    for origin in [FileOrigin::Zone(3), FileOrigin::Zone(4), FileOrigin::Network] {
        book.open_from(reviewed_book(), origin);
        let (id, status, _) = macro_status(&book.page);
        assert!(!status.enabled && status.blocked.is_some() && status.levels.is_empty() && !status.offers_guarded(), "{status:?}");
        let chosen = Operation::SetWorkbookMacros { workbook: id, level: Some(MacroSecurity::Guarded), unblock: true };
        assert!(matches!(book.run(chosen), Message::Failure(_)));
        let review = book.review();
        assert!(review.approval.is_none() && review.blocked == status.blocked.map(|why| why + "."), "{review:?}");
        assert!(matches!(book.run(Operation::EnableFileMacros { workbook: id }), Message::Failure(_)));
        assert_eq!((book.shown(1), book.shown(2)), (0.0, 0.0));
    }
    // A file the host opened itself from this computer runs at the chosen level, and Enable gives it Guarded.
    book.open_from(reviewed_book(), FileOrigin::Local);
    assert!(macro_status(&book.page).1.enabled);
    assert_eq!(book.shown(2), 40.0);
    book.run(Operation::SetMacroSecurity(MacroSecurity::Off));
    book.open_from(reviewed_book(), FileOrigin::Local);
    let (id, held, _) = macro_status(&book.page);
    assert!(!held.enabled && held.blocked.is_none());
    assert!(!matches!(book.run(Operation::EnableFileMacros { workbook: id }), Message::Failure(_)));
    assert!(book.review().reach.iter().any(|line| line.contains("Guarded")));
}

/// dc-5rokn: two pages of one runtime. The one the person acts in is `ActiveWorkbook`; each macro writes its own
/// book, and what a stopped project registered with the application goes with it.
#[test]
fn two_page_books_keep_their_scopes_when_focus_changes() {
    let runtime = HostRuntime::new();
    let books = [(); 2].map(|()| PageBook::new(&runtime, MacroPolicy::default()));
    let keys = "Public Sub Fill()\n Range(\"A1\").Value2 = Range(\"A1\").Value2 + 7\n Application.OnKey \"^+m\", \"Press\"\nEnd Sub\n\
        Public Sub Press()\n ActiveWorkbook.Worksheets(1).Range(\"C1\").Value2 = ActiveWorkbook.Worksheets(1).Range(\"C1\").Value2 + 1\nEnd Sub\n";
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", keys), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", ""),
    ]));
    let ids: Vec<u64> = books.iter().map(|book| {
        book.open(bytes.clone());
        runtime.active_workbook().unwrap()
    }).collect();
    assert_ne!(ids[0], ids[1]);
    let fill = |book: &PageBook| {
        book.run(Operation::SetMacroSecurity(MacroSecurity::Guarded));
        let approval = book.review().approval.unwrap();
        let ran = book.run(Operation::RunMacro { approval });
        assert!(matches!(&ran, Message::WorkbookReply(WorkbookReply::MacroRun(run)) if run.error.is_none()), "{ran:?}");
    };
    fill(&books[0]);
    assert_eq!(runtime.active_workbook(), Some(ids[0]));
    assert_eq!((books[0].shown(1), books[1].shown(1)), (7.0, 0.0));
    // Reading does not take the focus.
    let _ = books[1].shown(1);
    assert_eq!(runtime.active_workbook(), Some(ids[0]));
    assert!(runtime.press_shortcut("^+m").unwrap());
    assert_eq!((books[0].shown(3), books[1].shown(3)), (1.0, 0.0));
    // The person acts in the second page: the first book's key now reaches the second book, as in Excel.
    let _ = books[1].review();
    assert_eq!(runtime.active_workbook(), Some(ids[1]));
    // The page learns which keys macros have, and says that the person pressed one.
    let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
    let summary = query::Summary::decode(books[1].page.ask(WorkbookQuery::Summary, budget).unwrap()).unwrap();
    assert_eq!(summary.body.macro_keys, ["^+m"]);
    assert!(matches!(books[1].run(Operation::PressMacroKey { key: "^+x".into() }), Message::Failure(_)));
    assert!(!matches!(books[1].run(Operation::PressMacroKey { key: "^+m".into() }), Message::Failure(_)));
    assert_eq!(runtime.run_due_scheduled_macro(false), None, "it waits for the calculation");
    assert_eq!(runtime.run_due_scheduled_macro(true), Some(Ok(())));
    assert_eq!((books[0].shown(3), books[1].shown(3)), (1.0, 1.0));
    fill(&books[1]);
    assert_eq!((books[0].shown(1), books[1].shown(1)), (7.0, 7.0));
    // The second book registered the key last; turning its macros off takes the key back.
    books[1].run(Operation::SetMacroSecurity(MacroSecurity::Off));
    assert!(!runtime.press_shortcut("^+m").unwrap());
    // Opening another file ends what the first book's project scheduled.
    fill(&books[0]);
    assert!(runtime.press_shortcut("^+m").unwrap());
    books[0].open(reviewed_book());
    assert!(!runtime.press_shortcut("^+m").unwrap());
}

/// Undo on a page takes back what the person did since, then runs the macro's `Application.OnUndo` command once.
#[test]
fn a_pages_undo_runs_a_macros_custom_undo_after_the_persons_own_edits() {
    let runtime = HostRuntime::new();
    let book = PageBook::new(&runtime, MacroPolicy::default());
    let source = "Public Sub Fill()\n Range(\"A1\").Value2 = 7\n Application.OnUndo \"Take back\", \"TakeBack\"\nEnd Sub\n\
        Public Sub TakeBack()\n Application.ScreenUpdating = False\n Range(\"A1\").Value2 = 3\n \
        Range(\"C1\").Value2 = Range(\"C1\").Value2 + 1\nEnd Sub\n";
    book.open(vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", source), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", ""),
    ])));
    book.run(Operation::SetMacroSecurity(MacroSecurity::Guarded));
    let approval = book.review().approval.unwrap();
    let ran = book.run(Operation::RunMacro { approval });
    assert!(matches!(&ran, Message::WorkbookReply(WorkbookReply::MacroRun(run)) if run.error.is_none()), "{ran:?}");
    let edit = |book: &PageBook| {
        book.host.with_session(SelectionCause::Open, |session| {
            let sheet = session.host().sheets()[0].id();
            let at = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
            assert!(session.dispatch(calc_host::SkinIntent::EnterCell { at, text: "5".into() }).accepted());
        });
    };
    edit(&book);
    assert_eq!((book.shown(1), book.shown(2), book.shown(3)), (7.0, 5.0, 0.0));
    book.run(Operation::Undo);
    assert_eq!((book.shown(1), book.shown(2), book.shown(3)), (7.0, 0.0, 0.0), "the person's edit goes first");
    book.run(Operation::Undo);
    assert_eq!((book.shown(1), book.shown(3)), (3.0, 1.0), "then the macro's own Undo");
    assert!(book.host.with_session(SelectionCause::Open, |session| session.screen_updating()));
    let again = book.run(Operation::Undo);
    assert!(matches!(again, Message::Failure(_)), "{again:?}");
    assert_eq!((book.shown(1), book.shown(3)), (3.0, 1.0), "it runs once");
    // Turning macros off takes the command back: Undo runs no VBA.
    let approval = book.review().approval.unwrap();
    book.run(Operation::RunMacro { approval });
    book.run(Operation::SetMacroSecurity(MacroSecurity::Off));
    book.run(Operation::Undo);
    assert_eq!(book.shown(3), 1.0);
}

/// `member` of `Application` as a COM client of this runtime reads or writes it.
fn com(
    runtime: &Rc<HostRuntime>,
    session: &Rc<RefCell<HostSession>>,
    member: &str,
    value: Option<calc_object_model::AutoValue>,
) -> calc_object_model::AutoValue {
    use calc_host::automation::{AutomationHost, WorkbookAutomation, busy};
    use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind};
    type Reply = Result<AutoValue, AutoError>;
    struct Host(Rc<RefCell<HostSession>>);
    impl calc_object_model::profile::ApplicationHost for Host {
        fn hwnd(&self) -> isize {
            1
        }
        fn run(&self, _: &str, _: &[AutoValue]) -> Reply {
            Err(AutoError::not_modelled("Run in this test", "dc-20efh"))
        }
        fn events_enabled(&self) -> bool {
            true
        }
        fn set_events_enabled(&self, _: bool) {}
    }
    impl AutomationHost for Host {
        fn with_invocation(&self, _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Reply) -> Option<Reply> {
            None
        }
        fn with_session(&self, f: &mut dyn FnMut(&HostSession) -> Reply) -> Reply {
            f(&*self.0.try_borrow().map_err(|_| busy())?)
        }
        fn with_session_mut(&self, f: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
            f(&mut *self.0.try_borrow_mut().map_err(|_| busy())?)
        }
    }
    let model = WorkbookAutomation::with_runtime(Rc::new(Host(session.clone())), runtime);
    model.context_changed(&session.borrow());
    use calc_object_model::ObjectModel;
    let application = model.application();
    let kind = if value.is_some() { InvokeKind::Put } else { InvokeKind::Get };
    let member = Descriptor::get().member(application.interface, member, kind).unwrap();
    let call = Call { interface: application.interface, member, args: value.into_iter().collect(), lcid: 0 };
    model.invoke(&application, &call).unwrap()
}

/// The status text and the marked area of each frame a connection is told, as a carrier's tick would send them.
fn told(page: &calc_skin_host::Connection) -> Vec<(Option<Option<String>>, Option<Option<CopyMarkArea>>)> {
    let mut frames = Vec::new();
    loop {
        let packets = page.next_packets().unwrap();
        if packets.is_empty() {
            return frames;
        }
        for packet in packets {
            let Message::Frame(frame) = packet.envelope.message else { continue };
            let (mut status, mut mark) = (None, None);
            for event in frame.events {
                match event {
                    Event::StatusBar { text } => status = Some(text),
                    Event::CopyMark { mark: now } => mark = Some(now),
                    _ => {}
                }
            }
            frames.push((status, mark));
        }
    }
}

const BUDGET: Budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };

struct Joined {
    runtime: Rc<HostRuntime>,
    session: Rc<RefCell<HostSession>>,
    workbook: u64,
    host: SkinHost,
    page: calc_skin_host::Connection,
}

fn joined(source: &str) -> Joined {
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session(source)));
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    Joined { runtime, session, workbook: issued, host, page }
}

/// dc-20efh: while idle with `ScreenUpdating` False the status passes at once and nothing else does; the marked copy
/// comes with the painting. Page and COM read the same.
#[test]
fn dc_20efh__status_passes_while_screen_updating_is_off_and_the_mark_waits_for_painting() {
    use calc_host::automation::{Actor, AppCommand};
    use calc_object_model::AutoValue;
    let Joined { runtime, session, workbook, host: _host, page } = joined(SOURCE);
    told(&page);
    com(&runtime, &session, "ScreenUpdating", Some(AutoValue::Bool(false)));
    com(&runtime, &session, "StatusBar", Some(AutoValue::text("Working")));
    assert_eq!(told(&page), vec![(Some(Some("Working".into())), None)]);
    assert!(told(&page).is_empty(), "once");
    let sheet = session.borrow().host().sheets()[0].id();
    let mark = |runtime: &HostRuntime| {
        let at = calc_host::value::CellKey::new(sheet, 2, 2).unwrap();
        let snapshot = calc_host::CopySnapshot::capture(session.borrow().host(), calc_host::value::GridArea::cell(at)).unwrap();
        let token = calc_host::automation::PageCopy { workbook: 0, id: 9, areas: vec![] };
        let copy = calc_host::automation::MarkedCopy::from_page(workbook, vec![snapshot], token, false);
        runtime.execute_app(Actor::Face, AppCommand::MarkCopy(copy.unwrap())).unwrap();
    };
    mark(&runtime);
    assert!(told(&page).is_empty(), "the outline is painting");
    com(&runtime, &session, "StatusBar", Some(AutoValue::Bool(false)));
    assert_eq!(told(&page), vec![(Some(None), None)], "the status clears while painting is held");
    com(&runtime, &session, "ScreenUpdating", Some(AutoValue::Bool(true)));
    let shown = told(&page);
    assert_eq!(shown.len(), 1, "{shown:?}");
    let area = shown[0].1.clone().flatten().expect("the mark comes with the painting");
    assert_eq!((area.top, area.left, area.bottom, area.right, area.cut, area.copy), (2, 2, 2, 2, false, None));
    assert!(matches!(com(&runtime, &session, "CutCopyMode", None), AutoValue::I4(1)));
    com(&runtime, &session, "CutCopyMode", Some(AutoValue::Bool(false)));
    assert_eq!(told(&page), vec![(None, Some(None))]);
}

/// dc-20efh: a page that attaches, or says Hello again, is told what stands now, including that nothing does.
#[test]
fn dc_20efh__a_new_connection_and_a_reconnect_are_seeded_with_status_and_mark() {
    use calc_object_model::AutoValue;
    let Joined { runtime, session, workbook: issued, host, page } = joined(SOURCE);
    run_fill(&page);
    told(&page);
    // Another connection of this host, and another host of the runtime.
    let other = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    for host in [&host, &other] {
        let late = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        late.welcome().unwrap();
        let first = told(&late);
        assert_eq!(first[0].0, Some(Some("Working".into())), "{first:?}");
        assert_eq!(first[0].1.flatten().map(|m| (m.top, m.left, m.bottom, m.right)), Some((2, 2, 3, 3)));
    }
    // Both end while the page is away. Its next Hello says so.
    com(&runtime, &session, "StatusBar", Some(AutoValue::Bool(false)));
    com(&runtime, &session, "CutCopyMode", Some(AutoValue::Bool(false)));
    page.welcome().unwrap();
    assert_eq!(told(&page)[0], (Some(None), Some(None)));
    // A reconnect while painting is held gets the status, and a first picture of what stands now.
    com(&runtime, &session, "ScreenUpdating", Some(AutoValue::Bool(false)));
    com(&runtime, &session, "StatusBar", Some(AutoValue::text("Still working")));
    page.welcome().unwrap();
    assert_eq!(told(&page), vec![(Some(Some("Still working".into())), Some(None))]);
}

/// dc-rp33q: a page takes over what a macro's `Range.Copy` marked and pastes it as it was copied. COM and the other
/// connection still read the same mark; a page that names other cells, or a cut, is refused.
#[test]
fn dc_rp33q__a_page_takes_over_a_macros_copy_and_pastes_it() {
    use calc_object_model::AutoValue;
    let Joined { runtime, session, host, page, .. } = joined(SOURCE);
    let second = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    second.welcome().unwrap();
    let sheet = calc_skin::grid::Sheet::of(session.borrow().host().sheets()[0].id());
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |a: Key, b: Key| calc_skin::grid::Area(a, b);
    let commit = |id: u64, change| {
        let stamp = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        page.commit(Batch {
            id: id.to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(change)],
        })
    };
    let named = |page: &calc_skin_host::Connection| {
        told(page).into_iter().filter_map(|(_, mark)| mark).next_back().map(|mark| mark.map(|m| m.copy))
    };
    let paste = |copy, to| ModelChange::PasteCopied { copy, to: area(to, to), contents: PasteContents::Formulas };
    let value = |row: u32, column: u32| {
        let interest = calc_skin::Interest::Area(area(at(row, column), at(row, column)));
        let answer = page.ask(WorkbookQuery::Cells { interest }, BUDGET).unwrap();
        answer.body["cells"][0]["text"].as_str().map(str::to_owned)
    };

    commit(1, ModelChange::Enter { at: at(2, 2), text: "=1+1".into(), over: false }).unwrap();
    run_fill(&page);
    assert_eq!((named(&page), named(&second)), (Some(Some(None)), Some(Some(None))));
    let copied = value(2, 2);
    let workbook = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    let marked = area(at(2, 2), at(3, 3));
    assert!(commit(2, paste(4, at(8, 2))).is_err(), "it is not the page's yet");
    page.run(Operation::TakeMarkedCopy { workbook, copy: 4, from: area(at(2, 2), at(2, 2)), elsewhere: false }).unwrap_err();
    page.run(Operation::TakeMarkedCopy { workbook, copy: 4, from: marked, elsewhere: false }).unwrap();
    assert_eq!((named(&page), named(&second)), (Some(Some(Some(4))), None));
    assert!(matches!(com(&runtime, &session, "CutCopyMode", None), AutoValue::I4(1)));
    commit(3, paste(4, at(8, 2))).unwrap();
    assert_eq!(value(8, 2), copied);

    // The second page takes it from the first, which hears that.
    second.run(Operation::TakeMarkedCopy { workbook, copy: 9, from: marked, elsewhere: false }).unwrap();
    assert_eq!((named(&page), named(&second)), (Some(Some(None)), Some(Some(Some(9)))));
    assert!(commit(4, paste(4, at(9, 2))).is_err());

    // Nothing to take once it is cleared, and never a cut.
    com(&runtime, &session, "CutCopyMode", Some(AutoValue::Bool(false)));
    page.run(Operation::TakeMarkedCopy { workbook, copy: 10, from: marked, elsewhere: false }).unwrap_err();
    second.run(Operation::CutCells { workbook, copy: 10, from: marked }).unwrap();
    page.run(Operation::TakeMarkedCopy { workbook, copy: 11, from: marked, elsewhere: false }).unwrap_err();
}

/// dc-hnxds: what a macro copied in one workbook, the window of another one pastes, and its Undo takes it back.
///
/// Native-only: macros run on a thread of their own.
#[test]
fn dc_hnxds__a_page_pastes_what_a_macro_copied_in_another_workbook() {
    let Joined { runtime, session, page, .. } = joined(SOURCE);
    let other = HostSession::open_named(
        Arc::new(MemorySource::new(calc_host::blank_package())), &OpenPolicy::default(), HostOptions::default(), "other.xlsx",
    ).unwrap();
    let other = Rc::new(RefCell::new(other));
    let issued = runtime.adopt(other.clone());
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let second = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    second.welcome().unwrap();
    let sheet = |session: &Rc<RefCell<HostSession>>| calc_skin::grid::Sheet::of(session.borrow().host().sheets()[0].id());
    let at = |sheet: calc_skin::grid::Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let commit = |page: &calc_skin_host::Connection, id: &str, change| {
        let stamp = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        page.commit(Batch {
            id: id.into(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(change)],
        })
    };
    let (from, to) = (sheet(&session), sheet(&other));
    commit(&page, "1", ModelChange::Enter { at: at(from, 2, 2), text: "=1+1".into(), over: false }).unwrap();
    run_fill(&page);
    let mark = told(&second).into_iter().filter_map(|(_, mark)| mark).next_back().flatten().expect("the other window hears of the copy");
    assert!(mark.elsewhere && !mark.cut);
    let workbook = second.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    let marked = calc_skin::grid::Area(at(from, 2, 2), at(from, 3, 3));
    second.run(Operation::TakeMarkedCopy { workbook, copy: 7, from: marked, elsewhere: true }).unwrap();
    let target = calc_skin::grid::Area(at(to, 8, 2), at(to, 8, 2));
    let contents = PasteContents::Special { part: PastePart::All, transpose: false, skip_blanks: false, arithmetic: None };
    commit(&second, "2", ModelChange::PasteCopied { copy: 7, to: target, contents }).unwrap();
    let shown = |session: &Rc<RefCell<HostSession>>, row, column| {
        let session = session.borrow();
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
        calc_host::search::entry_text(session.host().model().cell(at))
    };
    for (row, column) in [(2, 2), (2, 3), (3, 2), (3, 3)] {
        assert_eq!(shown(&other, row + 6, column), shown(&session, row, column));
    }
    assert_ne!(shown(&other, 8, 2), "");
    second.run(Operation::Undo).unwrap();
    assert_eq!(shown(&other, 8, 2), "");
    // What a macro changes in the marked cells comes along (Excel 16.0.20729, 1 January 2027).
    let first = calc_host::value::CellKey::new(from.id(), 2, 2).unwrap();
    let change = calc_host::SkinIntent::EnterCell { at: first, text: "31".into() };
    assert!(session.borrow_mut().dispatch_from(calc_host::CommandIngress::Automation, change).accepted());
    commit(&second, "3", ModelChange::PasteCopied { copy: 7, to: target, contents }).unwrap();
    assert_eq!(shown(&other, 8, 2), "31");
}

/// Every window of the application hears what one of them put on the system clipboard, also after the cut was pasted and
/// when it connects later. A new copy takes its place, and a late word about an older one doesn't.
#[test]
fn every_window_hears_what_one_put_on_the_system_clipboard() {
    use calc_skin::WrittenCopy;
    let runtime = HostRuntime::new();
    let [first, second] = ["one.xlsx", "two.xlsx"].map(|name| {
        let bytes = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = HostSession::open_named(bytes, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        Rc::new(RefCell::new(session))
    });
    let [one_host, two_host] = [&first, &second].map(|session| {
        let issued = runtime.adopt(session.clone());
        SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap()
    });
    let connect = |host: &SkinHost| {
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        page
    };
    let (one, two) = (connect(&one_host), connect(&two_host));
    // What a page was told since the last look: `None` for nothing.
    let heard = |page: &calc_skin_host::Connection| {
        let mut last = None;
        loop {
            let packets = page.next_packets().unwrap();
            if packets.is_empty() {
                return last;
            }
            for packet in packets {
                let Message::Frame(frame) = packet.envelope.message else { continue };
                last = frame.events.into_iter().rev().find_map(|event| match event {
                    Event::ClipboardWritten { written } => Some(written),
                    _ => None,
                }).or(last);
            }
        }
    };
    assert_eq!((heard(&one), heard(&two)), (None, None));
    let workbook = |page: &calc_skin_host::Connection| page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    let (here, there) = (workbook(&one), workbook(&two));
    let cell = |session: &Rc<RefCell<HostSession>>, row| {
        let sheet = calc_skin::grid::Sheet::of(session.borrow().host().sheets()[0].id());
        let at = Key(sheet.0, sheet.1, row, 1);
        calc_skin::grid::Area(at, at)
    };
    let written = |copy, text: &str, cut| WrittenCopy { copy, text: calc_skin::clipboard::text_name(text), cut };

    let cut = written(5, "17\r\n", true);
    one.run(Operation::CutCells { workbook: here, copy: 5, from: cell(&first, 1) }).unwrap();
    one.run(Operation::WroteCopy { workbook: here, written: cut.clone() }).unwrap();
    assert_eq!((heard(&one), heard(&two)), (Some(Some(cut.clone())), Some(Some(cut.clone()))));
    two.run(Operation::PasteCut { workbook: there, to: cell(&second, 1) }).unwrap();
    assert_eq!((heard(&one), heard(&two)), (None, None), "it is still on the clipboard");
    let late = connect(&two_host);
    assert_eq!(heard(&late), Some(Some(cut)));

    two.run(Operation::CopyCells { workbook: there, copy: 2, from: cell(&second, 2) }).unwrap();
    assert_eq!((heard(&one), heard(&two)), (Some(None), Some(None)), "the new copy is not written yet");
    one.run(Operation::WroteCopy { workbook: here, written: written(6, "29", false) }).unwrap();
    assert_eq!(heard(&two), None, "an older copy that the clipboard took late");
    let copy = written(2, "7\r\n", false);
    two.run(Operation::WroteCopy { workbook: there, written: copy.clone() }).unwrap();
    assert_eq!((heard(&one), heard(&late)), (Some(Some(copy.clone())), Some(Some(copy))));
    one.run(Operation::WroteCopy { workbook: there, written: written(9, "", false) }).unwrap_err();
}

/// dc-20efh: a page's copy and cut are the application's. Each connection knows its own by number, Esc ends the mark
/// for every face and keeps the page's copy, and an edit ends a cut.
#[test]
fn dc_20efh__a_page_copy_and_cut_are_what_com_reads() {
    use calc_object_model::AutoValue;
    let Joined { runtime, session, workbook: adopted, host, page } = joined(SOURCE);
    let second = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    second.welcome().unwrap();
    told(&page);
    told(&second);
    let sheet = calc_skin::grid::Sheet::of(session.borrow().host().sheets()[0].id());
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = calc_skin::grid::Area(at(4, 1), at(5, 2));
    let workbook = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    let mode = || com(&runtime, &session, "CutCopyMode", None);
    let marked = |page: &calc_skin_host::Connection| {
        told(page).into_iter().filter_map(|(_, mark)| mark).next_back().map(|mark| mark.map(|m| (m.top, m.bottom, m.cut, m.copy)))
    };

    page.run(Operation::CopyCells { workbook, copy: 1, from: area }).unwrap();
    assert!(matches!(mode(), AutoValue::I4(1)));
    assert_eq!(marked(&page), Some(Some((4, 5, false, Some(1)))));
    assert_eq!(marked(&second), Some(Some((4, 5, false, None))), "another connection did not make it");
    page.run(Operation::ClearCopyMark { workbook, all: false }).unwrap();
    assert!(matches!(mode(), AutoValue::I4(0)));
    assert_eq!((marked(&page), marked(&second)), (Some(None), Some(None)));
    assert!(runtime.page_copy(adopted).is_some(), "the page can paste its copy again");

    // Typing leaves nothing to paste, whether or not the copy was still marked.
    page.run(Operation::ClearCopyMark { workbook, all: true }).unwrap();
    assert!(runtime.page_copy(adopted).is_none());
    page.run(Operation::CopyCells { workbook, copy: 1, from: area }).unwrap();
    page.run(Operation::ClearCopyMark { workbook, all: true }).unwrap();
    assert!(matches!(mode(), AutoValue::I4(0)));
    assert!(runtime.page_copy(adopted).is_none());

    page.run(Operation::CutCells { workbook, copy: 2, from: area }).unwrap();
    assert!(matches!(mode(), AutoValue::I4(2)));
    assert_eq!(marked(&page), Some(Some((4, 5, true, Some(2)))));
    assert!(runtime.page_copy(adopted).is_none(), "a cut is moved, not pasted from a snapshot");
    let stamp = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let edit = Batch {
        id: "1".into(),
        workbook: Some(workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes: vec![Change::Model(ModelChange::Enter { at: at(9, 9), text: "1".into(), over: false })],
    };
    page.commit(edit).unwrap();
    assert_eq!(marked(&page), Some(None), "an edit ends a cut");
    assert!(matches!(mode(), AutoValue::I4(0)));
}

/// Excel 16.0.20527 opening local.xlsm with its macros disabled: the VBA function's saved 102 stays until a
/// recalculation, which gives #NAME? (VBA_UDF_NAMES_IN_FILES.md section 3). Enabling the macros calculates it.
/// Native-only: compiles a real VBA file.
#[test]
fn dc_838pc__with_macros_off_a_vba_functions_saved_value_stays_until_a_recalculation_gives_name() {
    let mut session = HostSession::open_named(Arc::new(MemorySource::new(MACRO_FIXTURE.to_vec())),
        &OpenPolicy::default(), HostOptions::default(), "local.xlsm").unwrap();
    // In automatic mode the first calculation follows at once.
    session.dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
    let sheet = session.host().sheets()[0].id();
    let host = SkinHost::new(session);
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::default(), calc_host_vba::FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let shown = || {
        for _ in 0..1000 {
            if !host.has_pending_calculation() { break }
            host.advance();
        }
        // MyFunc(2) and the qualified [0]!MyFunc(2).
        [1, 3].map(|row| {
            let at = Key::of(calc_host::value::CellKey::new(sheet, row, 2).unwrap());
            let q = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
            let answer = query::Cells::decode(page.ask(q.request(), Budget {
                cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000,
            }).unwrap()).unwrap();
            let shown = answer.body.cells[0].shown.clone();
            (shown.value, shown.provenance)
        })
    };
    let number = |bits: f64| RawValue::Number { bits: bits.to_bits() };
    for (value, provenance) in shown() {
        assert_eq!((value, provenance), (number(102.), Provenance::AsSaved));
    }
    page.run(Operation::CalculateFull).unwrap();
    for (value, provenance) in shown() {
        assert_eq!(value, RawValue::Error("#NAME?".into()), "{provenance:?}");
        assert!(matches!(provenance, Provenance::Calculated { .. }), "{provenance:?}");
    }
    let (workbook, ..) = macro_status(&page);
    page.run(Operation::EnableFileMacros { workbook }).unwrap();
    page.run(Operation::CalculateFull).unwrap();
    for (value, provenance) in shown() {
        assert_eq!(value, number(102.), "{provenance:?}");
    }
    page.run(Operation::SetWorkbookMacros { workbook, level: Some(MacroSecurity::Off), unblock: false }).unwrap();
    page.run(Operation::CalculateFull).unwrap();
    for (value, provenance) in shown() {
        assert_eq!(value, RawValue::Error("#NAME?".into()), "{provenance:?}");
    }
}

/// Excel 16.0.20625 opening a manual workbook (stale-values-calcid, 24 Dec 2026): Format Stale Values strikes every
/// saved value through when an older engine or an unknown one calculated the file, and only the volatile cells'
/// when the same or a newer one did. F9 clears the lines.
/// Native-only: loads a real file through the shared calc-doc fixture helpers.
#[test]
fn dc_wfr1q__saved_values_are_stale_when_a_manual_workbook_opens_as_in_excel() {
    let part = "xl/workbook.xml";
    let text = support::d1::part_text(MACRO_FIXTURE, part);
    for (id, stale) in [
        (r#"calcId="191029""#, false),
        (r#"calcId="179021""#, true),
        ("", true),
        (r#"fullCalcOnLoad="1""#, true),
        (r#"calcId="999999""#, false),
    ] {
        let manual = text.replace(r#"<calcPr calcId="191029"/>"#, &format!(r#"<calcPr {id} calcMode="manual"/>"#));
        assert_ne!(manual, text);
        let bytes = support::d1::replace_part(MACRO_FIXTURE, part, manual.as_bytes());
        let session = HostSession::open_named(Arc::new(MemorySource::new(bytes)),
            &OpenPolicy::default(), HostOptions::default(), "local.xlsm").unwrap();
        let sheet = session.host().sheets()[0].id();
        let host = SkinHost::new(session);
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::default(), calc_host_vba::FileOrigin::Local).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        // B9 is =SUM(2); B5 is =NotThere(2), which Excel saved with ca="1".
        let shown = || {
            while host.has_pending_calculation() {
                host.advance();
            }
            [9, 5].map(|row| {
                let at = Key::of(calc_host::value::CellKey::new(sheet, row, 2).unwrap());
                let q = query::Cells { interest: Interest::Area(calc_skin::grid::Area(at, at)) };
                let answer = query::Cells::decode(page.ask(q.request(), Budget {
                    cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000,
                }).unwrap()).unwrap();
                answer.body.cells[0].shown.provenance.clone()
            })
        };
        let [plain, always] = shown();
        let waits = |shown: &Provenance| matches!(shown, Provenance::Stale { cause: StaleCause::ManualMode, .. });
        assert_eq!(waits(&plain), stale, "{id}: {plain:?}");
        assert!(stale || plain == Provenance::AsSaved, "{id}: {plain:?}");
        assert!(waits(&always), "{id}: {always:?}");
        page.run(Operation::CalculateFull).unwrap();
        for calculated in shown() {
            assert!(matches!(calculated, Provenance::Calculated { .. }), "{id}: {calculated:?}");
        }
    }
}

/// dc-p89s2: a macro add-in hears of the workbooks that a person makes and opens in the page, though they have no
/// macros, and of what is entered in them.
#[test]
fn a_macro_addin_hears_of_new_and_opened_workbooks() {
    use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
    const LISTENER: &str = "Public WithEvents App As Application
Private Sub App_NewWorkbook(ByVal Wb As Workbook)
 Wb.Worksheets(1).Range(\"B1\").Value2 = 11
End Sub
Private Sub App_WorkbookOpen(ByVal Wb As Workbook)
 If Not Wb.IsAddin Then Wb.Worksheets(1).Range(\"B1\").Value2 = 22
End Sub
Private Sub App_SheetChange(ByVal Sh As Object, ByVal Target As Range)
 If Target.Column = 1 Then Sh.Range(\"C1\").Value2 = Target.Value2 + 1
End Sub
";
    const BOOK: &str = "Private Watcher As Listener
Private Sub Workbook_Open()
 Set Watcher = New Listener
 Set Watcher.App = Application
End Sub
";
    let bytes = calc_doc::source_vba_package(&[
        SourceModule { name: "Listener", kind: SourceModuleKind::Class, source: LISTENER },
        SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: BOOK },
    ]).unwrap();
    let source = calc_doc::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default()).unwrap();
    let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
    let mut addin = Vec::new();
    calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut addin).unwrap();
    let runtime = HostRuntime::new();
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Full);
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let addin = calc_host_vba::VbaAddin::prepare(&placement, "Ear.xlam", "Ear.xlam", addin, &grant, 100_000).unwrap();
    assert_eq!(addin.install(false), Vec::<String>::new());

    let book = PageBook::new(&runtime, MacroPolicy::default());
    assert_eq!(book.shown(2), 11.0);
    book.host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
        assert!(session.dispatch(calc_host::SkinIntent::EnterCell { at, text: "5".into() }).accepted());
    });
    assert_eq!(book.shown(3), 6.0);
    book.open(calc_host::blank_package());
    assert_eq!(book.shown(2), 22.0);
}

/// A link follows an open workbook after the copy for a recovery too, which keeps only what the formulas read.
#[test]
fn a_link_follows_on_after_the_workbook_was_kept_for_a_recovery() {
    use calc_doc_model::{Axis, AxisChange, AxisEdit};
    let runtime = HostRuntime::new();
    let open = |name: &str| {
        let bytes = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = HostSession::open_named(bytes, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        let session = Rc::new(RefCell::new(session));
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        (session, host, page)
    };
    let (source, _source_host, _source_page) = open("source.xlsx");
    let sheet = source.borrow().host().sheets()[0].id();
    let enter = |session: &Rc<RefCell<HostSession>>, row, column, text: &str| {
        let sheet = session.borrow().host().sheets()[0].id();
        let at = calc_host::value::CellKey::new(sheet, row, column).unwrap();
        assert!(session.borrow_mut().dispatch(calc_host::SkinIntent::EnterCell { at, text: text.into() }).accepted());
    };
    let name = |name: &str| {
        let name = calc_doc_model::SheetName::new(calc_host::value::ExcelText::from_interop_assignment(name)).unwrap();
        let edit = calc_host::CellEdit::Sheet(calc_doc_model::SheetEdit::Rename { sheet, name });
        assert!(source.borrow_mut().dispatch(calc_host::SkinIntent::Edit { edits: vec![edit] }).accepted());
    };
    let row = |change| {
        let edit = calc_host::CellEdit::Axis(AxisEdit::new(sheet, Axis::Rows, change, 1, 1).unwrap());
        assert!(source.borrow_mut().dispatch(calc_host::SkinIntent::Edit { edits: vec![edit] }).accepted());
    };
    enter(&source, 3, 1, "3");
    name("Data");

    // The first change of the source is a structural one, in a workbook of its own each time.
    for first in ["row", "name"] {
        let (link, host, page) = open(&format!("{first}.xlsx"));
        let data = source.borrow().host().sheets()[0].name().text().to_string_lossy();
        enter(&link, 1, 1, &format!("=[source.xlsx]{data}!A3"));
        let shown = |formula: &str, value: &str| {
            told(&page);
            let sheet = link.borrow().host().sheets()[0].id();
            let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
            assert_eq!(calc_host::shown_formula(link.borrow().host().model(), at).as_deref(), Some(formula), "{first}");
            let key = Key(calc_skin::grid::Sheet::of(sheet).0, calc_skin::grid::Sheet::of(sheet).1, 1, 1);
            let interest = calc_skin::Interest::Area(calc_skin::grid::Area(key, key));
            let answer = page.ask(WorkbookQuery::Cells { interest }, BUDGET).unwrap();
            assert_eq!(answer.body["cells"][0]["text"], *value, "{first}: {formula}");
            host.copy_for_recovery().expect("a copy");
        };
        shown("=[source.xlsx]Data!A3", "3");
        if first == "row" {
            row(AxisChange::Insert);
            shown("=[source.xlsx]Data!A4", "3");
            enter(&source, 4, 1, "40");
            shown("=[source.xlsx]Data!A4", "40");
            for _ in 0..2 {
                assert!(source.borrow_mut().dispatch(calc_host::SkinIntent::Undo).accepted());
            }
            shown("=[source.xlsx]Data!A3", "3");
        } else {
            name("Other");
            shown("=[source.xlsx]Other!A3", "3");
            enter(&source, 3, 1, "30");
            shown("=[source.xlsx]Other!A3", "30");
        }
    }
}

/// A name brings what it reads of another workbook along, however it is made or changed: the first copy has the price.
#[test]
fn a_name_that_reads_another_workbook_saves_its_price() {
    use calc_host::SkinIntent::{self, EnterCell, Rebuild, Redo, Undo};
    use calc_host::value::CellKey;
    use calc_host::{SheetChange, WorkbookCommand};
    let first = "=[source.xlsx]Sheet1!$A$1";
    let second = "=[source.xlsx]West!$B$1";
    for (case, comment, other_first, change, expected) in [
        ("plain", None, false, "", 129.),
        ("comment", Some("Per unit"), false, "", 129.),
        ("other link first", None, true, "", 129.),
        ("comment, other link first", Some("Per unit"), true, "", 129.),
        ("changed", None, false, "change", 213.),
        ("changed back", None, false, "change undo", 129.),
        ("changed again", None, false, "change undo redo", 213.),
    ] {
        let runtime = HostRuntime::new();
        let [source, link] = ["source.xlsx", "link.xlsx"].map(|name| {
            let bytes = Arc::new(MemorySource::new(calc_host::blank_package()));
            let session = HostSession::open_named(bytes, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
            let id = runtime.adopt(Rc::new(RefCell::new(session)));
            SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap()
        });
        let run = |host: &SkinHost, intent: SkinIntent| {
            assert!(host.with_session(calc_skin::SelectionCause::Open, |session| session.dispatch(intent).accepted()), "{case}");
            while host.advance() {}
        };
        let at = |host: &SkinHost, sheet: usize, row, column| {
            let sheet = host.with_session(calc_skin::SelectionCause::Open, |session| session.host().sheets()[sheet].id());
            CellKey::new(sheet, row, column).unwrap()
        };
        run(&source, EnterCell { at: at(&source, 0, 1, 1), text: "43".into() });
        run(&source, SkinIntent::Command(WorkbookCommand::Sheet { sheet: None, change: SheetChange::Add { name: "West".into() } }));
        run(&source, EnterCell { at: at(&source, 1, 1, 1), text: "53".into() });
        run(&source, EnterCell { at: at(&source, 1, 1, 2), text: "71".into() });
        let page = link.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut seq = 0;
        let mut name = |change| {
            seq += 1;
            let stamp = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            let changes = vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })];
            let (workbook, base) = (Some(stamp.workbook), Some(stamp.model));
            page.commit(Batch { id: seq.to_string(), workbook, base, expects: vec![], selection_seq: None, label: None, changes }).unwrap();
            while link.advance() {}
        };
        let other = || run(&link, EnterCell { at: at(&link, 0, 1, 2), text: "=[source.xlsx]West!A1+1".into() });
        if other_first { other() }
        name(NameChange::Define { name: "Price".into(), formula: first.into(), comment: comment.map(str::to_owned) });
        run(&link, EnterCell { at: at(&link, 0, 1, 1), text: "=Price*3".into() });
        if !other_first && change.is_empty() { other() }
        for step in change.split_whitespace() {
            match step {
                "change" => name(NameChange::SetFormula { name: "Price".into(), formula: second.into(), comment: None }),
                "undo" => run(&link, Undo),
                _ => run(&link, Redo),
            }
        }
        run(&link, Rebuild);
        let mut file = Vec::new();
        link.with_session(calc_skin::SelectionCause::Open, |session| session.save(&Default::default(), &mut file).unwrap());
        let file = Arc::new(MemorySource::new(file));
        let mut saved = HostSession::open_named(file, &OpenPolicy::default(), HostOptions::default(), "link.xlsx").unwrap();
        assert!(saved.dispatch(Rebuild).accepted());
        while saved.has_pending_calculation() {
            saved.advance_calculation();
        }
        let cells = vec![CellKey::new(saved.host().sheets()[0].id(), 1, 1).unwrap()];
        let shown = calc_host::project(saved.host(), &calc_host::ProjectionRequest { cells }).unwrap();
        assert_eq!(shown.cells()[0].value().shown().and_then(|value| value.as_number()), Some(expected), "{case}");
    }
}

/// A price is cut to a sheet that was added after the link was made. Undo and Redo on both sides give the formula that reads it.
#[test]
fn a_link_follows_a_cell_to_a_sheet_that_was_added_later() {
    use calc_host::SkinIntent::{self, Redo, Undo};
    use calc_host::value::{CellKey, GridArea};
    use calc_host::{SheetChange, WorkbookCommand};
    let runtime = HostRuntime::new();
    let [source, link] = ["source.xlsx", "link.xlsx"].map(|name| {
        let bytes = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = HostSession::open_named(bytes, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        let id = runtime.adopt(Rc::new(RefCell::new(session)));
        let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
        let window = calc_skin_host::WireSession::from_host(host);
        window.welcome().unwrap();
        window
    });
    let rest = |window: &calc_skin_host::WireSession| {
        for turn in 0.. {
            if window.tick(std::time::Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
                return;
            }
            assert!(turn < 100, "the window comes to rest");
        }
    };
    let run = |window: &calc_skin_host::WireSession, intent: SkinIntent| {
        assert!(window.host().with_session(calc_skin::SelectionCause::Open, |session| session.dispatch(intent).accepted()));
        rest(window);
        rest(&link);
    };
    let at = |window: &calc_skin_host::WireSession, sheet: usize, row, column| {
        let sheet = window.host().with_session(calc_skin::SelectionCause::Open, |session| session.host().sheets()[sheet].id());
        CellKey::new(sheet, row, column).unwrap()
    };
    let enter = |window, column, text: &str| run(window, SkinIntent::EnterCell { at: at(window, 0, 1, column), text: text.into() });
    let shows = |column, formula: Option<&str>, value: Option<f64>, after: &str| {
        let at = at(&link, 0, 1, column);
        link.host().with_session(calc_skin::SelectionCause::Open, |session| {
            assert_eq!(session.host().shown_formula(at).as_deref(), formula, "{after}");
            let page = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
            // A value that is only there after the next change is saved-link-price.md's.
            if value.is_some() {
                assert_eq!(page.cells()[0].value().shown().and_then(|value| value.as_number()), value, "{after}");
            }
        });
    };
    let (old, new) = (Some("=[source.xlsx]Sheet1!A1*2"), Some("=[source.xlsx]Rates!D3*2"));
    enter(&source, 1, "17");
    enter(&link, 1, "=[source.xlsx]Sheet1!A1*2");
    enter(&link, 2, "=[source.xlsx]Sheet1!A1*2");
    run(&link, Undo);
    shows(1, old, Some(34.), "the link is made");
    run(&source, SkinIntent::Command(WorkbookCommand::Sheet { sheet: None, change: SheetChange::Add { name: "Rates".into() } }));
    let (from, to) = (GridArea::cell(at(&source, 0, 1, 1)), GridArea::cell(at(&source, 1, 3, 4)));
    run(&source, SkinIntent::Copy { from, to, cut: true });
    shows(1, new, None, "the price is cut");
    // What Undo had taken back comes with the cell as it is called now.
    run(&link, Redo);
    shows(2, new, None, "Redo in the workbook with the link");
    enter(&source, 1, "29");
    shows(1, new, Some(34.), "another price in the old cell");
    run(&source, Undo);
    run(&source, Undo);
    shows(1, old, None, "Undo of the cut");
    shows(2, old, None, "Undo of the cut");
    run(&source, Redo);
    shows(1, new, None, "Redo of the cut");
    // A revision from before the sheet was added.
    run(&link, Undo);
    run(&link, Undo);
    shows(1, None, None, "Undo of the link");
    run(&link, Redo);
    shows(1, new, None, "Redo of the link");
    run(&source, SkinIntent::EnterCell { at: at(&source, 1, 3, 4), text: "20".into() });
    shows(1, new, Some(40.), "a new price");
}

/// A window whose workbook links to another one hears of each change there, also where nothing calculates while it looks: Undo
/// and Redo bring their results along.
#[test]
fn dc_9420z__a_link_in_another_window_follows_undo_and_redo_in_its_source() {
    use calc_doc_model::{Axis, AxisChange, AxisEdit, SheetEdit, SheetName};
    use calc_host::SkinIntent::{self, Redo, Undo};
    let runtime = HostRuntime::new();
    let [(source, source_id), (link, _), (last, _)] = ["source.xlsx", "link.xlsx", "last.xlsx"].map(|name| {
        let bytes = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = HostSession::open_named(bytes, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        let id = runtime.adopt(Rc::new(RefCell::new(session)));
        let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
        let window = calc_skin_host::WireSession::from_host(host);
        window.welcome().unwrap();
        (window, id)
    });
    // A window's turn as its program gives it: only where the window says that there is something to do.
    let rest = |window: &calc_skin_host::WireSession| {
        for turn in 0.. {
            if window.tick(std::time::Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
                return;
            }
            assert!(turn < 100, "the window comes to rest");
        }
    };
    let run = |window: &calc_skin_host::WireSession, intent: SkinIntent| {
        assert!(window.host().with_session(calc_skin::SelectionCause::Open, |session| session.dispatch(intent).accepted()));
        rest(window);
    };
    let at = |window: &calc_skin_host::WireSession, row| {
        let sheet = window.host().with_session(calc_skin::SelectionCause::Open, |session| session.host().sheets()[0].id());
        calc_host::value::CellKey::new(sheet, row, 1).unwrap()
    };
    let enter = |window, row, text: &str| run(window, SkinIntent::EnterCell { at: at(window, row), text: text.into() });
    enter(&source, 1, "5");
    enter(&source, 2, "=A1*2");
    enter(&source, 3, "=SUM(A1:A2)");
    enter(&link, 1, "=[source.xlsx]Sheet1!A3");
    // A link to the link: it hears of a change only by way of the workbook between.
    enter(&last, 1, "=[link.xlsx]Sheet1!A1");
    rest(&source);
    let shows = |formula: &str, value: f64, after: &str| {
        [&link, &last].map(rest);
        for window in [&link, &last] {
            let at = at(window, 1);
            window.host().with_session(calc_skin::SelectionCause::Open, |session| {
                let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
                assert_eq!(shown.cells()[0].value().shown().and_then(|value| value.as_number()), Some(value), "{after}");
            });
        }
        let at = at(&link, 1);
        link.host().with_session(calc_skin::SelectionCause::Open, |session| {
            assert_eq!(calc_host::shown_formula(session.host().model(), at), Some(format!("=[source.xlsx]{formula}")), "{after}");
        });
    };
    shows("Sheet1!A3", 15., "the link is made");
    enter(&source, 1, "6");
    shows("Sheet1!A3", 18., "an entry");
    run(&source, Undo);
    shows("Sheet1!A3", 15., "Undo of the entry");
    run(&source, Redo);
    shows("Sheet1!A3", 18., "Redo of the entry");
    let sheet = at(&source, 1).sheet();
    let edit = |edit| run(&source, SkinIntent::Edit { edits: vec![edit] });
    edit(calc_host::CellEdit::Axis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 1, 1).unwrap()));
    shows("Sheet1!A4", 18., "a row");
    run(&source, Undo);
    shows("Sheet1!A3", 18., "Undo of the row");
    run(&source, Redo);
    shows("Sheet1!A4", 18., "Redo of the row");
    let called = SheetName::new(calc_host::value::ExcelText::from_interop_assignment("Data")).unwrap();
    edit(calc_host::CellEdit::Sheet(SheetEdit::Rename { sheet, name: called }));
    shows("Data!A4", 18., "a new name");
    run(&source, Undo);
    shows("Sheet1!A4", 18., "Undo of the name");
    // Without automatic calculation the link waits for it, as each formula does.
    let calculates = |mode| [&source, &link, &last].map(|window| run(window, SkinIntent::SetCalcMode(mode)));
    calculates(calc_host::CalcMode::Manual);
    enter(&source, 4, "7");
    shows("Sheet1!A4", 18., "an entry without calculation");
    calculates(calc_host::CalcMode::Automatic);
    shows("Sheet1!A4", 7., "automatic calculation again");
    run(&source, Undo);
    shows("Sheet1!A4", 18., "Undo of that entry");
    // A workbook that is gone leaves nothing to follow, also for a revision that Undo brings back.
    enter(&link, 2, "1");
    edit(calc_host::CellEdit::Axis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 1, 1).unwrap()));
    rest(&link);
    runtime.release_session(source_id);
    drop(source);
    rest(&link);
    run(&link, Undo);
    run(&link, Redo);
}

/// A program with one window: the workbook on show follows a link that goes through a workbook that isn't.
#[test]
fn dc_9420z__the_one_window_follows_a_link_through_a_workbook_that_is_not_shown() {
    let runtime = HostRuntime::new();
    let [source, link, last] = ["source.xlsx", "link.xlsx", "last.xlsx"].map(|name| {
        let bytes = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = HostSession::open_named(bytes, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        let session = Rc::new(RefCell::new(session));
        (runtime.adopt(session.clone()), session)
    });
    let host = SkinHost::attach(runtime.clone(), source.0, false, HostProfile::new(HostKind::local())).unwrap();
    host.follow_active_workbook();
    let window = calc_skin_host::WireSession::from_host(host);
    window.welcome().unwrap();
    let rest = || {
        for turn in 0.. {
            if window.tick(std::time::Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
                return;
            }
            assert!(turn < 100, "the window comes to rest");
        }
    };
    let at = |session: &Rc<RefCell<HostSession>>| calc_host::value::CellKey::new(session.borrow().host().sheets()[0].id(), 1, 1).unwrap();
    let enter = |session: &Rc<RefCell<HostSession>>, text: &str| {
        let at = at(session);
        assert!(session.borrow_mut().dispatch(calc_host::SkinIntent::EnterCell { at, text: text.into() }).accepted());
    };
    let shows = |value: f64, after: &str| {
        rest();
        let at = at(&last.1);
        let session = last.1.borrow();
        let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
        assert_eq!(shown.cells()[0].value().shown().and_then(|value| value.as_number()), Some(value), "{after}");
    };
    // Each comes on show once, as when it is opened.
    for workbook in [link.0, last.0] {
        rest();
        runtime.activate_workbook(workbook);
    }
    enter(&source.1, "5");
    enter(&link.1, "=[source.xlsx]Sheet1!A1");
    enter(&last.1, "=[link.xlsx]Sheet1!A1");
    shows(5., "the links are made");
    enter(&source.1, "6");
    shows(6., "an entry");
    assert!(source.1.borrow_mut().dispatch(calc_host::SkinIntent::Undo).accepted());
    shows(5., "Undo");
}

/// dc-mlgfi: what one window copies, another workbook's window pastes with its formulas, links, formats and Undo; what it
/// cuts moves, and both workbooks read it where it went. Each workbook takes back its own part.
#[test]
fn dc_mlgfi__a_window_pastes_what_the_window_of_another_workbook_copied_or_cut() {
    let runtime = HostRuntime::new();
    let open = |name: &str| {
        let bytes = calc_host::blank_package();
        let session = HostSession::open_named(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        let session = Rc::new(RefCell::new(session));
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        (session, host, page)
    };
    let (first, _first_host, one) = open("one.xlsx");
    let (second, _second_host, two) = open("two.xlsx");
    let stamp = |page: &calc_skin_host::Connection| page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let sheet = |session: &Rc<RefCell<HostSession>>| calc_skin::grid::Sheet::of(session.borrow().host().sheets()[0].id());
    let (from, to) = (sheet(&first), sheet(&second));
    let at = |sheet: calc_skin::grid::Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let numbers = std::cell::Cell::new(0);
    let commit = |page: &calc_skin_host::Connection, change: ModelChange| {
        numbers.set(numbers.get() + 1);
        let stamp = stamp(page);
        page.commit(Batch {
            id: numbers.get().to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(change)],
        })
    };
    let mark = |page: &calc_skin_host::Connection| told(page).into_iter().filter_map(|(_, mark)| mark).next_back().flatten();
    let formula = |session: &Rc<RefCell<HostSession>>, row, column| {
        let session = session.borrow();
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
        calc_host::shown_formula(session.host().model(), at)
    };
    let text = |page: &calc_skin_host::Connection, sheet, row: u32, column: u32| {
        let interest = calc_skin::Interest::Area(calc_skin::grid::Area(at(sheet, row, column), at(sheet, row, column)));
        let answer = page.ask(WorkbookQuery::Cells { interest }, BUDGET).unwrap();
        (answer.body["cells"][0]["text"].as_str().unwrap_or_default().to_owned(), answer.body["cells"][0]["style"].clone())
    };
    for (row, column, entry) in [(1, 1, "4"), (2, 1, "=A1*2"), (3, 1, "=Sheet1!A1+1"), (5, 5, "=A2+1")] {
        commit(&one, ModelChange::Enter { at: at(from, row, column), text: entry.into(), over: false }).unwrap();
    }
    commit(&two, ModelChange::Enter { at: at(to, 9, 9), text: "=C4*10".into(), over: false }).unwrap();
    let area = |sheet, top, left, bottom, right| calc_skin::grid::Area(at(sheet, top, left), at(sheet, bottom, right));

    // A copy: the other window hears of it, takes it over, and pastes everything.
    let source = area(from, 1, 1, 3, 1);
    one.run(Operation::CopyCells { workbook: stamp(&one).workbook, copy: 1, from: source }).unwrap();
    let heard = mark(&two).expect("the other window hears of the copy");
    assert!(heard.elsewhere && !heard.cut, "{heard:?}");
    assert!(mark(&one).is_some_and(|mark| !mark.elsewhere));
    let there = stamp(&two).workbook;
    two.run(Operation::TakeMarkedCopy { workbook: there, copy: 1, from: source, elsewhere: false }).unwrap_err();
    two.run(Operation::TakeMarkedCopy { workbook: there, copy: 1, from: source, elsewhere: true }).unwrap();
    let contents = |part| PasteContents::Special { part, transpose: false, skip_blanks: false, arithmetic: None };
    let target = area(to, 3, 3, 3, 3);
    commit(&two, ModelChange::PasteCopied { copy: 1, to: target, contents: contents(PastePart::All) }).unwrap();
    assert_eq!(formula(&second, 4, 3).as_deref(), Some("=C3*2"));
    assert_eq!(formula(&second, 5, 3).as_deref(), Some("=[one.xlsx]Sheet1!C3+1"));
    assert_eq!((text(&two, to, 4, 3).0.as_str(), text(&two, to, 9, 9).0.as_str()), ("8", "80"));
    // The same copy once more, and the first window can still paste it at home.
    commit(&two, ModelChange::PasteCopied { copy: 1, to: area(to, 3, 5, 3, 5), contents: contents(PastePart::Values) }).unwrap();
    assert_eq!((formula(&second, 4, 5), text(&two, to, 4, 5).0.as_str()), (None, "8"));
    commit(&one, ModelChange::PasteCopied { copy: 1, to: area(from, 1, 2, 1, 2), contents: contents(PastePart::All) }).unwrap();
    assert_eq!(formula(&first, 2, 2).as_deref(), Some("=B1*2"));
    commit(&two, ModelChange::PasteCopied { copy: 1, to: area(to, 3, 6, 3, 6), contents: PasteContents::Link }).unwrap();
    assert_eq!(formula(&second, 4, 6).as_deref(), Some("=[one.xlsx]Sheet1!A2"));
    assert_eq!(text(&two, to, 4, 6).0, "8");
    // The link follows its workbook.
    commit(&one, ModelChange::Enter { at: at(from, 1, 1), text: "6".into(), over: true }).unwrap();
    mark(&two);
    assert_eq!(text(&two, to, 4, 6).0, "12");
    // It reads the same cell when rows come or go there, and what Undo brings back does too (dc-c2k3y).
    let row = |change| {
        let sheet = first.borrow().host().sheets()[0].id();
        let edit = calc_host::CellEdit::Axis(calc_doc_model::AxisEdit::new(sheet, calc_doc_model::Axis::Rows, change, 1, 2).unwrap());
        assert!(first.borrow_mut().dispatch(calc_host::SkinIntent::Edit { edits: vec![edit] }).accepted());
        mark(&two);
    };
    row(calc_doc_model::AxisChange::Insert);
    assert_eq!((formula(&second, 4, 6).as_deref(), text(&two, to, 4, 6).0.as_str()), (Some("=[one.xlsx]Sheet1!A4"), "12"));
    two.run(Operation::Undo).unwrap();
    assert_eq!(formula(&second, 4, 6), None);
    one.run(Operation::Undo).unwrap();
    two.run(Operation::Redo).unwrap();
    assert_eq!((formula(&second, 4, 6).as_deref(), text(&two, to, 4, 6).0.as_str()), (Some("=[one.xlsx]Sheet1!A2"), "12"));
    for _ in 0..3 {
        two.run(Operation::Undo).unwrap();
    }
    assert_eq!(formula(&second, 4, 3), None);

    // A cut moves: both workbooks read the cells where they are now.
    let source = area(from, 1, 1, 2, 1);
    one.run(Operation::CutCells { workbook: stamp(&one).workbook, copy: 2, from: source }).unwrap();
    assert!(mark(&two).is_some_and(|mark| mark.elsewhere && mark.cut));
    two.run(Operation::PasteCut { workbook: there, to: target }).unwrap();
    assert_eq!(formula(&second, 4, 3).as_deref(), Some("=C3*2"));
    assert_eq!((text(&two, to, 4, 3).0.as_str(), text(&two, to, 9, 9).0.as_str()), ("12", "#REF!"));
    assert_eq!((mark(&one), mark(&two)), (None, None));
    assert_eq!((formula(&first, 2, 1), text(&one, from, 1, 1).0.as_str()), (None, ""));
    assert_eq!(formula(&first, 5, 5).as_deref(), Some("=[two.xlsx]Sheet1!C4+1"));
    assert_eq!(formula(&first, 3, 1).as_deref(), Some("=[two.xlsx]Sheet1!C3+1"));
    assert_eq!((text(&one, from, 5, 5).0.as_str(), text(&one, from, 3, 1).0.as_str()), ("13", "7"));
    two.run(Operation::PasteCut { workbook: there, to: target }).unwrap_err();
    // Each window takes back what happened in its workbook.
    two.run(Operation::Undo).unwrap();
    assert_eq!((formula(&second, 4, 3), formula(&second, 9, 9).as_deref()), (None, Some("=C4*10")));
    one.run(Operation::Undo).unwrap();
    assert_eq!((formula(&first, 2, 1).as_deref(), formula(&first, 5, 5).as_deref()), (Some("=A1*2"), Some("=A2+1")));
    assert_eq!(text(&one, from, 5, 5).0, "13");

    // A cut table is one in the other workbook too, and both files hold what the windows show.
    let table = |row, column, text: &str| {
        commit(&one, ModelChange::Enter { at: at(from, row, column), text: text.into(), over: true }).unwrap();
    };
    for (row, column, entry) in [(11, 1, "Item"), (11, 2, "Amount"), (12, 1, "x"), (12, 2, "5"), (13, 1, "y"), (13, 2, "9")] {
        table(row, column, entry);
    }
    let whole = {
        let session = first.borrow();
        let key = |row, column| calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
        calc_host::value::GridArea::new(key(11, 1), key(13, 2)).unwrap()
    };
    let create = calc_host::TableChange::Create { area: whole, name: "Sales".into() };
    let revision = first.borrow().host().revision().get();
    let made = first.borrow_mut().dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Table { revision, change: create }));
    assert!(made.accepted(), "{:?}", made.error);
    mark(&one);
    let cut = area(from, 11, 1, 13, 2);
    one.run(Operation::CutCells { workbook: stamp(&one).workbook, copy: 9, from: cut }).unwrap();
    mark(&two);
    two.run(Operation::PasteCut { workbook: there, to: area(to, 20, 1, 20, 1) }).unwrap();
    let tables = |session: &HostSession| {
        session.host().model().definitions().tables().iter()
            .map(|table| (table.display_name.clone(), table.area.first().row(), table.area.last().row())).collect::<Vec<_>>()
    };
    for (session, expected) in [(&first, vec![]), (&second, vec![("Sales".to_owned(), 20, 22)])] {
        assert_eq!(tables(&session.borrow()), expected);
        let mut bytes = Vec::new();
        session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        let again = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert_eq!(tables(&again), expected, "saved and opened again");
    }

    // A note and a comment with its reply move too, though the other workbook has a comment of its own (dc-5mava).
    let review = |session: &Rc<RefCell<HostSession>>, row, threaded, parent, author: &str, text: &str| {
        let sheet = session.borrow().host().sheets()[0].id();
        let at = calc_host::value::CellKey::new(sheet, row, 1).unwrap();
        let action = calc_host::ReviewAction::Create { parent, threaded, author: author.into(), text: text.into(), timestamp: "2026-12-27T00:00:00Z".into() };
        let revision = session.borrow().host().revision().get();
        let made = session.borrow_mut().dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::ReviewAction { at, revision, action }));
        assert!(made.accepted(), "{:?}", made.error);
    };
    review(&first, 31, true, None, "Ann", "Is this right?");
    review(&first, 31, true, Some(0), "Cas", "It is");
    review(&first, 32, false, None, "Ann", "A note");
    review(&second, 31, true, None, "Bea", "Stays");
    mark(&one);
    mark(&two);
    let notes = |session: &HostSession| {
        let sheet = session.host().sheets()[0].id();
        let notes = session.host().model().definitions().review_notes(sheet).iter().filter(|note| !note.compatibility)
            .map(|note| (note.at.row(), note.at.column(), note.author.clone(), note.text.clone())).collect::<std::collections::BTreeSet<_>>();
        notes
    };
    let (home, before) = (notes(&first.borrow()), notes(&second.borrow()));
    assert_eq!((home.len(), before.len()), (3, 1));
    one.run(Operation::CutCells { workbook: stamp(&one).workbook, copy: 10, from: area(from, 31, 1, 32, 1) }).unwrap();
    mark(&two);
    two.run(Operation::PasteCut { workbook: there, to: area(to, 31, 4, 31, 4) }).unwrap();
    let moved = home.iter().map(|(row, _, author, text)| (*row, 4, author.clone(), text.clone())).chain(before.clone()).collect();
    for (session, expected) in [(&first, Default::default()), (&second, moved)] {
        assert_eq!(notes(&session.borrow()), expected);
        let mut bytes = Vec::new();
        session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        let again = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert_eq!(notes(&again), expected, "saved and opened again");
    }
    two.run(Operation::Undo).unwrap();
    one.run(Operation::Undo).unwrap();
    assert_eq!((notes(&first.borrow()), notes(&second.borrow())), (home, before));
}

/// dc-sqheu: the page is told where code scrolled its window, once and when the screen is drawn again, also in the part
/// that scrolls beside frozen panes, where the page's own report is what a macro reads.
#[test]
fn dc_sqheu__a_page_follows_a_window_that_code_scrolls() {
    let Joined { runtime, session, workbook, host, page } = joined(
        "Public Sub Rows()\n Application.ScreenUpdating = False\n ActiveWindow.ScrollRow = 40\n ActiveWindow.ScrollColumn = 3\n \
         Application.ScreenUpdating = True\nEnd Sub\n\
         Public Sub Small()\n ActiveWindow.SmallScroll Down:=2\n Range(\"C5\").Select\nEnd Sub\n\
         Public Sub Frozen()\n ActiveWindow.ScrollRow = 1\n ActiveWindow.ScrollColumn = 1\n Range(\"B3\").Select\n \
         ActiveWindow.FreezePanes = True\n ActiveWindow.ScrollRow = 50\nEnd Sub\n\
         Public Sub Read()\n Range(\"A1\").Value2 = ActiveWindow.ScrollRow\nEnd Sub\n",
    );
    page.run(Operation::SetMacroSecurity(MacroSecurity::Guarded)).unwrap();
    let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
    told(&page);
    let scrolls = |page: &calc_skin_host::Connection| {
        let mut found = Vec::new();
        while let Some(frame) = page.next_frame().unwrap() {
            found.extend(frame.events.into_iter().filter_map(|event| match event {
                Event::MacroView(ViewRequest::ScrollTo { sheet: on, row, column, show_active }) => {
                    assert_eq!(on, sheet);
                    Some((row, column, show_active))
                }
                _ => None,
            }));
        }
        found
    };
    let run = |name: &str| {
        let procedure = Some(format!("Module1.{name}"));
        let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(&page, 2, WorkbookRequest::ReviewMacro { procedure }) else { panic!() };
        page.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();
        scrolls(&page)
    };
    assert_eq!(run("Rows"), [(40, 3, false)]);
    assert_eq!(scrolls(&page), []);
    assert_eq!(run("Small"), [(42, 3, true)], "the cell selected after the scroll is to be shown");
    assert_eq!(run("Frozen"), [(50, 2, false)]);
    // A page that comes later asks for the place itself.
    let late = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    late.welcome().unwrap();
    assert_eq!(scrolls(&late), []);
    let place = |row| Message::WorkbookReply(WorkbookReply::Scroll { sheet, row, column: 2, zoom: 100 });
    assert_eq!(request(&late, 3, WorkbookRequest::AskScroll { sheet }), place(50));
    // The person scrolls on, which is no news to the page.
    let report = WorkbookRequest::ReportScroll { sheet, row: 60, column: 2, client_seq: 1, workbook: None };
    assert_eq!(request(&page, 4, report), Message::WorkbookReply(WorkbookReply::Accepted));
    assert_eq!(run("Read"), []);
    assert_eq!(runtime.window_view(workbook, 1, sheet.id()).unwrap().1, (60, 2));
    let at = calc_host::value::CellKey::new(sheet.id(), 1, 1).unwrap();
    let area = Area(Key::of(at), Key::of(at));
    let answer = page.ask(WorkbookQuery::Cells { interest: Interest::Area(area) }, BUDGET).unwrap();
    assert_eq!(answer.body["cells"][0]["text"], "60");
}

/// `Application.DecimalSeparator` and `ThousandsSeparator`: the page shows and reads numbers with them, in every open
/// workbook and in one that is opened later, and with the region's again after `UseSystemSeparators`.
#[test]
fn dc_3zb90__a_page_shows_and_reads_numbers_with_a_macros_separators() {
    use calc_object_model::AutoValue;
    let runtime = HostRuntime::new();
    let opened = |name: &str| {
        let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
        let source = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = Rc::new(RefCell::new(HostSession::open_named(source, &OpenPolicy::default(), options, name).unwrap()));
        let id = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.welcome().unwrap();
        (session, host, page)
    };
    type Opened = (Rc<RefCell<HostSession>>, SkinHost, calc_skin_host::Connection);
    let at = |book: &Opened, row| {
        let Sheet(slot, generation) = Sheet::of(book.0.borrow().host().sheets()[0].id());
        Key(slot, generation, row, 1)
    };
    let shown = |book: &Opened, row| {
        let at = at(book, row);
        let query = query::Cells { interest: Interest::Area(Area(at, at)) };
        query::Cells::decode(book.2.ask(query.request(), BUDGET).unwrap()).unwrap().body.cells.first().map(|cell| cell.text.clone()).unwrap_or_default()
    };
    let enter = |book: &Opened, id: &str, row, text: &str| {
        let stamp = book.2.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let batch = Batch {
            id: id.into(), workbook: Some(stamp.workbook), base: Some(stamp.model), expects: Vec::new(), selection_seq: None, label: None,
            changes: vec![Change::Model(ModelChange::Enter { at: at(book, row), text: text.into(), over: false })],
        };
        book.2.commit(batch).unwrap();
    };
    let (one, two) = (opened("one.xlsx"), opened("two.xlsx"));
    for book in [&one, &two] {
        enter(book, "1", 1, "1,234.50");
        enter(book, "2", 2, "=A1/4");
        assert_eq!((shown(book, 1), shown(book, 2)), ("1,234.50".to_owned(), "308.625".to_owned()));
    }
    com(&runtime, &one.0, "DecimalSeparator", Some(AutoValue::text(",")));
    com(&runtime, &one.0, "ThousandsSeparator", Some(AutoValue::text(".")));
    assert_eq!(shown(&one, 1), "1,234.50", "the system's are still in use");
    com(&runtime, &one.0, "UseSystemSeparators", Some(AutoValue::Bool(false)));
    let three = opened("three.xlsx");
    enter(&three, "1", 1, "1.234,50");
    enter(&three, "2", 2, "=A1/4");
    for book in [&one, &two, &three] {
        assert_eq!((shown(book, 1), shown(book, 2)), ("1.234,50".to_owned(), "308,625".to_owned()));
    }
    com(&runtime, &one.0, "UseSystemSeparators", Some(AutoValue::Bool(true)));
    for book in [&one, &two, &three] {
        assert_eq!((shown(book, 1), shown(book, 2)), ("1,234.50".to_owned(), "308.625".to_owned()));
    }
}

/// A chart of a file that draws the cells of another open workbook follows them as a cell does, also when Undo brings back
/// a deleted row there or an earlier chart here.
#[test]
fn a_chart_follows_the_other_workbook_and_its_undo() {
    use calc_doc_model::{Axis, AxisChange, AxisEdit, SheetEdit, SheetName};
    use calc_host::SkinIntent::{self, Redo, Undo};
    use calc_host::value::{CellKey, ExcelText, GridArea};
    use calc_host::{CellEdit, WorkbookCommand};
    let session = |bytes: Vec<u8>, name: &str| {
        HostSession::open_named(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default(), name).unwrap()
    };
    let mut drawn = session(calc_host::blank_package(), "link.xlsx");
    let sheet = drawn.host().sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    for (row, text) in [(1, "4"), (2, "9")] {
        assert!(drawn.dispatch(SkinIntent::EnterCell { at: at(row, 1), text: text.into() }).accepted());
    }
    let create = WorkbookCommand::ChartCreate {
        revision: drawn.host().revision().get(), area: GridArea::new(at(1, 1), at(2, 1)).unwrap(), kind: "column".into(), rows: false, headers: false, categories: false,
    };
    assert!(drawn.dispatch(SkinIntent::Command(create)).accepted());
    let mut file = Vec::new();
    drawn.save(&Default::default(), &mut file).unwrap();

    let runtime = HostRuntime::new();
    let [source, link] = [("source.xlsx", calc_host::blank_package()), ("link.xlsx", file)].map(|(name, bytes)| {
        let id = runtime.adopt(Rc::new(RefCell::new(session(bytes, name))));
        SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap()
    });
    let page = link.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let run = |host: &SkinHost, intent: SkinIntent| {
        assert!(host.with_session(calc_skin::SelectionCause::Open, |session| session.dispatch(intent).accepted()));
        while host.advance() {}
        told(&page);
        while link.advance() {}
    };
    let first = |host: &SkinHost| host.with_session(calc_skin::SelectionCause::Open, |session| session.host().sheets()[0].id());
    let charts = || link.with_session(calc_skin::SelectionCause::Open, |session| session.host().model().definitions().charts(first_sheet(session)).to_vec());
    let values = || charts()[0].plots[0].series[0].values.as_ref().and_then(|data| data.formula.clone()).unwrap();
    let (theirs, ours) = (first(&source), first(&link));
    // The cell brings the link, and shows what a chart must do.
    run(&link, SkinIntent::EnterCell { at: CellKey::new(ours, 5, 5).unwrap(), text: "=[source.xlsx]Sheet1!$A$2".into() });
    let mut linked = charts();
    linked[0].plots[0].series[0].values.as_mut().unwrap().formula = Some("[source.xlsx]Sheet1!$A$2:$A$4".into());
    run(&link, SkinIntent::Edit { edits: vec![CellEdit::Charts { sheet: ours, charts: linked }] });
    let rows = |change, first, count| SkinIntent::Edit { edits: vec![CellEdit::Axis(AxisEdit::new(theirs, Axis::Rows, change, first, count).unwrap())] };
    let shows = |expected: &str| assert_eq!(values(), expected);
    shows("[source.xlsx]Sheet1!$A$2:$A$4");
    run(&source, rows(AxisChange::Insert, 1, 1));
    shows("[source.xlsx]Sheet1!$A$3:$A$5");
    // The chart as it was before reads its own cells, and Redo brings the link back where the cells are now.
    run(&link, Undo);
    shows("Sheet1!$A$1:$A$2");
    let name = SheetName::new(ExcelText::from_interop_assignment("Prices")).unwrap();
    run(&source, SkinIntent::Edit { edits: vec![CellEdit::Sheet(SheetEdit::Rename { sheet: theirs, name })] });
    run(&link, Redo);
    shows("[source.xlsx]Prices!$A$3:$A$5");
    run(&source, rows(AxisChange::Delete, 3, 1));
    shows("[source.xlsx]Prices!$A$3:$A$4");
    run(&source, Undo);
    shows("[source.xlsx]Prices!$A$3:$A$5");

    let mut file = Vec::new();
    link.with_session(calc_skin::SelectionCause::Open, |session| session.save(&Default::default(), &mut file).unwrap());
    let saved = session(file, "link.xlsx");
    let held = saved.host().model().definitions().charts(first_sheet(&saved))[0].plots[0].series[0].values.as_ref().unwrap().formula.clone();
    assert_eq!(held.as_deref(), Some("[source.xlsx]Prices!$A$3:$A$5"));
}

fn first_sheet(session: &HostSession) -> calc_host::value::SheetId {
    session.host().sheets()[0].id()
}

/// Files that are asked for and never there.
#[derive(Debug)]
struct NoFiles;
impl calc_func::ImportRoute for NoFiles {
    fn read(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
}

/// What a Guarded macro put in a workbook at Unguarded waits for the person, who hears what it asks for. It waits again
/// after the file was saved and opened, and no longer once the person allowed it. Native-only: runs a real VBA file.
#[test]
fn formulas_from_a_guarded_macro_wait_for_the_person() {
    use calc_host_vba::FileOrigin;
    use MacroSecurity::{Guarded, Unguarded};
    let folder = std::env::temp_dir().join(format!("dna-calc-held-formulas-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let bytes = vba_project::minimal_control(&vba_project::replace_sources(MACRO_FIXTURE, &[
        ("Module1", r#"Public Sub Plant()
    Workbooks.Add.Worksheets(1).Range("A1").Formula2 = "=IMPORTTEXT(""C:\Users\me\secret.txt"","","")"
End Sub
"#),
        ("PrivateModule", "Option Private Module\n"),
        ("Sheet1", ""),
        ("ThisWorkbook", ""),
    ]));
    let mut session = HostSession::open_named(
        Arc::new(MemorySource::new(bytes.clone())), &OpenPolicy::default(), HostOptions::default(), "Guarded.xlsm",
    ).unwrap();
    session.set_file_location(path("Guarded.xlsm"));
    let kept = Rc::new(Kept::default());
    let host = SkinHost::new(session);
    host.follow_active_workbook();
    host.remember_choices(kept.clone(), Some(&bytes));
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(Unguarded), FileOrigin::Local).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let settle = || while page.next_frame().unwrap().is_some() {};
    let held = || {
        settle();
        let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
        let summary = query::Summary::decode(page.ask(query::Summary.request(), budget).unwrap()).unwrap();
        (summary.stamp.workbook, summary.body.file_macros)
    };
    let main = macro_status(&page).0;
    page.run(Operation::SetWorkbookMacros { workbook: main, level: Some(Guarded), unblock: false }).unwrap();
    let ask = WorkbookRequest::ReviewMacro { procedure: Some("Module1.Plant".into()) };
    let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = request(&page, 7, ask) else { panic!() };
    page.run(Operation::RunMacro { approval: review.approval.unwrap() }).unwrap();

    // The new workbook has the default level, which its maker doesn't.
    settle();
    let with_files = || {
        host.with_session(SelectionCause::Open, |session| session.set_import_route(Rc::new(NoFiles)));
        page.run(Operation::CalculateFull).unwrap();
        held()
    };
    let (made, status) = with_files();
    assert_ne!(made, main);
    let status = status.expect("there is something to decide");
    assert_eq!((status.policy.level(), status.policy.own(), status.formulas_only), (Unguarded, None, true));
    assert_eq!(status.held_formulas, [r"IMPORTTEXT C:\Users\me\secret.txt"]);

    let mut file = Vec::new();
    let place = path("Made.xlsx");
    assert!(host.save_as(&place, calc_host::SpreadsheetFormat::Xlsx, |bytes| { file = bytes.to_vec(); Ok(()) }).unwrap());
    assert!(kept.0.borrow()[&place].formulas_limited);
    let open = || {
        host.stage_desktop_file("Made.xlsx".into(), place.clone(), file.clone(), FileOrigin::Local);
        let packet = page.handle(Packet {
            envelope: Envelope::new(8, Message::WorkbookRequest(WorkbookRequest::Open { name: "Made.xlsx".into() })),
            bytes: Some(file.clone()),
        });
        assert!(matches!(packet.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{packet:?}");
        with_files()
    };
    let (again, status) = open();
    assert_eq!(status.expect("still undecided").held_formulas, [r"IMPORTTEXT C:\Users\me\secret.txt"]);

    page.run(Operation::SetWorkbookMacros { workbook: again, level: None, unblock: true }).unwrap();
    assert_eq!(held().1, None);
    assert!(!kept.0.borrow()[&place].formulas_limited);
    assert_eq!(open().1, None);
    std::fs::remove_dir_all(folder).unwrap();
}
