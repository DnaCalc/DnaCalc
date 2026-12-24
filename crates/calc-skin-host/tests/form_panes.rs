//! A form that a command of a C API add-in shows in a task pane (`xlDnaPane`), over packets.

use calc_host::c_api_macros::MacroWorkbook;
use calc_host::value::{CalcArray, CalcValue, CellKey, ExcelText, GridArea};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_macro_security::MacroPolicy;
use calc_skin::*;
use calc_skin_host::{
    AddinDesk, AddinLoad, AddinLoaded, AddinMacros, AddinProvider, AddinUnloaded, Connection, SkinHost,
};
use serde_json::{Value, json};
use std::rc::Rc;
use std::sync::Arc;

fn text(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

/// An add-in with a form that says what the person did last.
struct Addin<'a> {
    host: &'a SkinHost,
    macros: &'a AddinMacros,
    seen: &'a mut Vec<String>,
}

impl Addin<'_> {
    fn command(&mut self, command: &str, workbook: &dyn MacroWorkbook) {
        let show = |form: CalcValue| workbook.pane(&[text("Orders"), text("Orders"), form, text("Told")]).unwrap();
        match command {
            "SHOW" => {
                // A long form comes in pieces.
                let pieces = vec![vec![text("{\"first\":")], vec![text("true}")]];
                show(CalcValue::array(CalcArray::from_rows(pieces).unwrap()));
            }
            "LOOK" => {
                // xlfActiveCell, xlfSelection and xlfGetCell
                let (active_cell, selected, get_cell) = (94, 95, 185);
                let look = |function, operands: &[CalcValue]| workbook.look(function, operands).unwrap();
                let selection = look(selected, &[]);
                let area = selection.as_reference().unwrap().areas()[0];
                let active = look(active_cell, &[]).as_reference().unwrap().areas()[0].first();
                self.seen.push(format!("{} cells from {}, {}", area.cell_count(), area.first().row(), active.column()));
                workbook.set(selection.as_reference().unwrap(), Some(&CalcValue::number(1.))).unwrap();
                assert_eq!(look(get_cell, &[CalcValue::number(48.), selection]), CalcValue::logical(false));
            }
            "PAGE" => {
                show(text("html:<p>Orders</p>"));
            }
            "SAY" => {
                show(text("message:\"hello\""));
            }
            "CLOSE" => {
                show(text(""));
            }
            _ => {
                let event = workbook.pane(&[text("Orders")]).unwrap();
                let whole = |event: &CalcValue| event.as_text().unwrap().to_string_lossy();
                // One that is longer than the longest text comes in pieces, like a long form.
                let event = event.as_array().map_or_else(|| whole(&event), |pieces| pieces.iter_row_major().map(whole).collect());
                if !event.contains("closed") {
                    show(text(&format!("after {}", if event.len() < 100 { event.as_str() } else { "long" })));
                }
                self.seen.push(event);
            }
        }
    }
}

impl AddinProvider for Addin<'_> {
    fn browse(&mut self) -> Result<Option<AddinSummary>, String> {
        Ok(None)
    }
    fn load(&mut self, _: AddinLoad<'_>) -> AddinLoaded {
        let commands = ["SHOW", "TOLD", "CLOSE", "PAGE", "SAY", "LOOK"].map(str::to_owned).to_vec();
        AddinLoaded::Loaded { features: AddinFeatures { commands, ..Default::default() }, notes: Vec::new() }
    }
    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        self.host.unload_provider(&addin.id);
        AddinUnloaded::Unloaded { notes: Vec::new() }
    }
    fn run(&mut self, addin: &AddinSummary, command: &str, _: WorkbookId) -> Result<(), String> {
        let (host, macros) = (self.host, self.macros);
        macros.run(host, Some(&addin.id), command, |workbook| {
            self.command(command, workbook.as_ref());
            Ok(())
        })
    }
}

fn send(page: &Connection, request: WorkbookRequest) -> Message {
    page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(request)), bytes: None }).envelope.message
}

fn surfaces(page: &Connection) -> Vec<SurfaceMessage> {
    let packets = page.next_packets().unwrap().into_iter();
    packets.filter_map(|packet| match packet.envelope.message {
        Message::Surface(message) => Some(message),
        _ => None,
    }).collect()
}

fn posted(page: &Connection) -> Vec<Value> {
    surfaces(page).into_iter().map(|message| match message {
        SurfaceMessage::Posted { text, .. } => serde_json::from_str(&text).unwrap(),
        other => panic!("{other:?}"),
    }).collect()
}

#[test]
fn a_command_shows_a_form_and_hears_what_the_person_does_in_it() {
    let source = Arc::new(MemorySource::new(blank_package()));
    let session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let sheet = session.host().sheets()[0].id();
    let host = SkinHost::new(session);
    let desk = AddinDesk::new(vec![AddinRoute { kind: AddinKind::Xll, way: AddinWay::Send }]);
    host.offer_addins(desk.clone());
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    let accepted = Message::WorkbookReply(WorkbookReply::Accepted);
    assert!(!matches!(send(&page, WorkbookRequest::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded))), Message::Failure(_)));

    let (macros, mut seen) = (AddinMacros::default(), Vec::new());
    let mut serve = |desk: &Rc<AddinDesk>| {
        desk.serve(&mut Addin { host: &host, macros: &macros, seen: &mut seen });
    };
    desk.offer("Orders.wasm".into(), b"\0asm".to_vec(), MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    serve(&desk);
    let run = |command: &str| desk.ask_run("page:orders.wasm".into(), command.into(), host.workbook()).unwrap();
    run("Show");
    serve(&desk);
    let open = surfaces(&page);
    let [SurfaceMessage::Open(pane)] = open.as_slice() else { panic!("{open:?}") };
    let SurfaceBody::Pane(Pane { title, content, .. }) = &pane.body else { panic!("{pane:?}") };
    assert_eq!((title.as_str(), content.0.as_str()), ("Orders", "form:Orders"));

    let post = |text: Value| {
        let SurfaceRequest { id, incarnation, revision, .. } = *pane;
        let input = SurfaceInput::Posted(text.to_string());
        assert_eq!(send(&page, WorkbookRequest::SurfaceInput { id, incarnation, revision, input }), accepted);
    };
    post(json!({ "ready": true }));
    assert_eq!(posted(&page), [json!({ "form": "{\"first\":true}", "seen": 0 })]);
    // Two things before the add-in's turn: each form says how much of them it knows.
    post(json!({ "number": 1, "event": "a" }));
    post(json!({ "number": 2, "event": { "b": 1 } }));
    serve(&desk);
    serve(&desk);
    assert_eq!(posted(&page), [json!({ "form": "after a", "seen": 1 }), json!({ "form": "after {\"b\":1}", "seen": 2 })]);
    let long = "b".repeat(40_000);
    post(json!({ "number": 3, "event": long }));
    serve(&desk);
    assert_eq!(posted(&page), [json!({ "form": "after long", "seen": 3 })]);
    // The page starts again, and so do its numbers.
    post(json!({ "ready": true }));
    assert_eq!(posted(&page), [json!({ "form": "after long", "seen": 0 })]);

    // A web page is kept for a page that starts again, and what is said to it is not.
    run("PAGE");
    run("SAY");
    serve(&desk);
    serve(&desk);
    post(json!({ "ready": true }));
    let page_form = json!({ "form": "html:<p>Orders</p>", "seen": 0 });
    assert_eq!(posted(&page), [page_form, json!({ "form": "message:\"hello\"", "seen": 0 }), json!({ "form": "html:<p>Orders</p>", "seen": 0 })]);

    run("CLOSE");
    serve(&desk);
    // Nothing shows the page any more.
    run("SAY");
    serve(&desk);
    assert!(matches!(surfaces(&page).as_slice(), [SurfaceMessage::Cancel { .. }]));
    // A command sees what the person has selected.
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    let areas = vec![grid::Area::of(GridArea::new(at(2, 2), at(4, 3)).unwrap())];
    let select = Target::Source(SourceRef::Cells { sheet: grid::Sheet::of(sheet), areas });
    assert!(!matches!(send(&page, WorkbookRequest::Navigate(select)), Message::Failure(_)));
    host.with_session(SelectionCause::Open, |session| {
        assert!(session.dispatch(calc_host::SkinIntent::EnterCell { at: at(1, 1), text: "5".into() }).accepted());
    });
    run("LOOK");
    serve(&desk);
    // Undo takes back what the add-in wrote, then what the person had written before it.
    let shown = || {
        host.with_session(SelectionCause::Open, |session| {
            [at(1, 1), at(2, 2), at(4, 3)].map(|at| session.host().model().cell(at).is_some())
        })
    };
    assert_eq!(shown(), [true, true, true]);
    for (operation, expected) in [
        (Operation::Undo, [true, false, false]),
        (Operation::Redo, [true, true, true]),
        (Operation::Undo, [true, false, false]),
        (Operation::Undo, [false, false, false]),
    ] {
        let answer = send(&page, WorkbookRequest::Run(operation));
        assert!(!matches!(answer, Message::Failure(_)), "{answer:?}");
        assert_eq!(shown(), expected);
    }
    // The person closes the next one, and the add-in hears it.
    run("SHOW");
    serve(&desk);
    let open = surfaces(&page);
    let [SurfaceMessage::Open(SurfaceRequest { id, incarnation, revision, .. })] = open.as_slice() else { panic!("{open:?}") };
    let closed = WorkbookRequest::SurfaceInput { id: *id, incarnation: *incarnation, revision: *revision, input: SurfaceInput::Closed };
    assert_eq!(send(&page, closed), accepted);
    serve(&desk);
    assert_eq!(seen, ["a", "{\"b\":1}", long.as_str(), "6 cells from 2, 2", "{\"event\":\"closed\"}"]);
}
