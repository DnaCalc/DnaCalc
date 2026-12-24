//! A form that a command of a C API add-in shows in a task pane (`xlDnaPane`), over packets.

use calc_host::c_api_macros::MacroWorkbook;
use calc_host::value::{CalcArray, CalcValue, ExcelText};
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
            "CLOSE" => {
                show(text(""));
            }
            _ => {
                let event = workbook.pane(&[text("Orders")]).unwrap().as_text().unwrap().to_string_lossy();
                if !event.contains("closed") {
                    show(text(&format!("after {event}")));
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
        let commands = ["SHOW", "TOLD", "CLOSE"].map(str::to_owned).to_vec();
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
    let host = SkinHost::new(HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap());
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
    // The page starts again, and so do its numbers.
    post(json!({ "ready": true }));
    assert_eq!(posted(&page), [json!({ "form": "after {\"b\":1}", "seen": 0 })]);

    run("CLOSE");
    serve(&desk);
    assert!(matches!(surfaces(&page).as_slice(), [SurfaceMessage::Cancel { .. }]));
    // The person closes the next one, and the add-in hears it.
    run("SHOW");
    serve(&desk);
    let open = surfaces(&page);
    let [SurfaceMessage::Open(SurfaceRequest { id, incarnation, revision, .. })] = open.as_slice() else { panic!("{open:?}") };
    let closed = WorkbookRequest::SurfaceInput { id: *id, incarnation: *incarnation, revision: *revision, input: SurfaceInput::Closed };
    assert_eq!(send(&page, closed), accepted);
    serve(&desk);
    assert_eq!(seen, ["a", "{\"b\":1}", "{\"event\":\"closed\"}"]);
}
