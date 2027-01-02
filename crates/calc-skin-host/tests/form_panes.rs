//! A form that a command of a C API add-in shows in a task pane (`xlDnaPane`), over packets.

use calc_host::c_api_macros::MacroWorkbook;
use calc_host::value::{CalcArray, CalcValue, CellKey, ExcelText, GridArea};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_macro_security::MacroPolicy;
use calc_skin::grid::Sheet;
use calc_skin::query::Query;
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

/// The rows of an answer of `xlDnaObject`: a word and what is beside it.
fn ask(workbook: &dyn MacroWorkbook, operands: &[CalcValue]) -> Vec<(String, CalcValue)> {
    let answer = workbook.object(operands);
    let rows: Vec<_> = answer.as_array().unwrap().iter_row_major().cloned().collect();
    rows.chunks(2).map(|row| (row[0].as_text().map_or_else(String::new, |word| word.to_string_lossy()), row[1].clone())).collect()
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
            "WIDE" => {
                show(text("place:{\"width\":300,\"dock\":\"floating\"}"));
            }
            "SEEN" => {
                show(text("place:{\"visible\":true}"));
            }
            "WEB" => {
                show(text("web#view:{\"start\":\"a.html\"}"));
            }
            "CLOSE" => {
                show(text(""));
            }
            "DIALOG" => {
                show(text("dialog:{\"title\":\"New\"}"));
            }
            "ASK" => {
                let asked = "box:{\"text\":\"Go on?\",\"title\":\"Orders\",\"buttons\":\"YesNoCancel\",\"icon\":\"Question\",\"default\":2}";
                workbook.pane(&[text("Question"), text(""), text(asked), text("Answered")]).unwrap();
            }
            "ANSWERED" => {
                self.seen.push(workbook.pane(&[text("Question")]).unwrap().as_text().unwrap().to_string_lossy());
            }
            "LISTEN" | "QUIET" | "WRONG" => {
                let call = |target: f64, member: &str, how: &str, argument: &str| {
                    ask(workbook, &[CalcValue::number(target), text(member), text(how), text(""), text(argument)])
                };
                let (class, sheet) = call(0., "Worksheets", "get", "Sheet1").remove(0);
                assert_eq!(class, "o:Worksheet");
                let heard = match command {
                    "LISTEN" => "HEARD",
                    "WRONG" => "NOBODY",
                    _ => "",
                };
                for (target, event) in [(0., "SheetChange"), (0., "SheetCalculate"), (sheet.as_number().unwrap(), "Change")] {
                    // The sheet has another number each time, so that only the Application falls silent.
                    assert_eq!(call(target, event, "listen", heard)[0].0, "v");
                }
                let refused = call(0., "WorkbookBeforeClose", "listen", "HEARD").remove(0);
                assert_eq!(refused, ("x".into(), CalcValue::number(1004.)));
            }
            "HEARD" => loop {
                let none = || text("");
                let mut told = ask(workbook, &[CalcValue::number(0.), none(), text("event"), none()]).into_iter();
                let (kind, source) = told.next().unwrap();
                if kind == "n" {
                    break;
                }
                let source = if source.as_number() == Some(0.) { "Application" } else { "Worksheet" };
                let mut line = format!("{source}.{}", told.next().unwrap().0);
                for (class, object) in told {
                    let member = if class == "o:Range" { "Address" } else { "Name" };
                    let name = ask(workbook, &[object, text(member), text("get"), none()]).remove(0).1;
                    line += &format!(" {}", name.as_text().unwrap().to_string_lossy());
                }
                self.seen.push(line);
            },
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
        let commands = ["SHOW", "TOLD", "CLOSE", "PAGE", "SAY", "WIDE", "SEEN", "WEB", "LOOK", "LISTEN", "QUIET", "HEARD", "WRONG", "DIALOG", "ASK", "ANSWERED"];
        let commands = commands.map(str::to_owned).to_vec();
        AddinLoaded::Loaded { features: AddinFeatures { commands, ..Default::default() }, notes: Vec::new() }
    }
    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        self.macros.forget(&addin.id);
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

fn session_sheet(host: &SkinHost, index: usize) -> Sheet {
    host.with_session(SelectionCause::Open, |session| Sheet::of(session.host().sheets()[index].id()))
}

fn inserting(page: &Connection, change: ModelChange) -> Batch {
    let stamp = query::Summary::decode(page.ask(query::Summary.request(), Budget { cells: 100, nodes: 100, edges: 100, bytes: 1 << 20, millis: 10_000 }).unwrap()).unwrap().stamp;
    Batch {
        id: "1".into(), workbook: Some(stamp.workbook), base: Some(stamp.model), expects: Vec::new(), selection_seq: None, label: None,
        changes: vec![Change::Model(change)],
    }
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

#[test]
fn a_pane_has_a_place_and_web_pages_of_its_controls() {
    let source = Arc::new(MemorySource::new(blank_package()));
    let session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let host = SkinHost::new(session);
    let desk = AddinDesk::new(vec![AddinRoute { kind: AddinKind::Xll, way: AddinWay::Send }]);
    host.offer_addins(desk.clone());
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    send(&page, WorkbookRequest::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)));
    let (macros, mut seen) = (AddinMacros::default(), Vec::new());
    desk.offer("Orders.wasm".into(), b"\0asm".to_vec(), MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    let mut serve = || desk.serve(&mut Addin { host: &host, macros: &macros, seen: &mut seen });
    serve();
    let mut run = |command: &str| {
        desk.ask_run("page:orders.wasm".into(), command.into(), host.workbook()).unwrap();
        serve();
    };
    run("WIDE");
    let open = surfaces(&page);
    let [SurfaceMessage::Open(pane)] = open.as_slice() else { panic!("{open:?}") };
    assert!(matches!(&pane.body, SurfaceBody::Pane(Pane { visible: false, .. })), "nothing shows before the add-in says so");
    let post = |text: Value| {
        let SurfaceRequest { id, incarnation, revision, .. } = *pane;
        let input = SurfaceInput::Posted(text.to_string());
        send(&page, WorkbookRequest::SurfaceInput { id, incarnation, revision, input });
    };
    post(json!({ "ready": true }));
    let place = |visible: bool, width: u32| json!({ "place": { "visible": visible, "width": width, "dock": "floating" } });
    assert_eq!(posted(&page), [place(false, 300)]);
    run("SEEN");
    run("WEB");
    run("SHOW");
    let web = json!({ "form": "web#view:{\"start\":\"a.html\"}", "seen": 0 });
    let form = json!({ "form": "{\"first\":true}", "seen": 0 });
    assert_eq!(posted(&page), [place(true, 300), web.clone(), form.clone()]);
    // What the person changes is there again when the page starts again, and so are the web page and the form.
    post(json!({ "number": 1, "event": { "event": "placed", "visible": true, "dock": "floating", "width": 200, "height": 100 } }));
    post(json!({ "ready": true }));
    let moved = json!({ "place": { "visible": true, "width": 200, "height": 100, "dock": "floating" } });
    assert_eq!(posted(&page), [moved, web, form]);
}

#[test]
fn a_dialog_box_and_a_message_box_go_before_the_panes() {
    let source = Arc::new(MemorySource::new(blank_package()));
    let session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let host = SkinHost::new(session);
    let desk = AddinDesk::new(vec![AddinRoute { kind: AddinKind::Xll, way: AddinWay::Send }]);
    host.offer_addins(desk.clone());
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    send(&page, WorkbookRequest::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)));
    let (macros, mut seen) = (AddinMacros::default(), Vec::new());
    desk.offer("Orders.wasm".into(), b"\0asm".to_vec(), MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    desk.serve(&mut Addin { host: &host, macros: &macros, seen: &mut seen });
    let mut run = |command: Option<&str>| {
        if let Some(command) = command {
            desk.ask_run("page:orders.wasm".into(), command.into(), host.workbook()).unwrap();
        }
        while desk.waits() {
            desk.serve(&mut Addin { host: &host, macros: &macros, seen: &mut seen });
        }
    };
    let opened = || {
        let open = surfaces(&page);
        let [SurfaceMessage::Open(request)] = open.as_slice() else { panic!("{open:?}") };
        request.clone()
    };
    let input = |surface: &SurfaceRequest, input| {
        let SurfaceRequest { id, incarnation, revision, .. } = *surface;
        send(&page, WorkbookRequest::SurfaceInput { id, incarnation, revision, input })
    };
    let ready = || SurfaceInput::Posted(json!({ "ready": true }).to_string());

    run(Some("DIALOG"));
    let dialog = opened();
    assert!(dialog.modal && matches!(dialog.body, SurfaceBody::Pane(_)), "{dialog:?}");
    run(Some("ASK"));
    let question = opened();
    assert!(question.modal);
    let SurfaceBody::Prompt(Prompt::MsgBox { title, text, buttons, icon, default_button, .. }) = &question.body else { panic!("{question:?}") };
    assert_eq!((title.as_deref(), text.as_str(), *buttons), (Some("Orders"), "Go on?", MsgBoxButtons::YesNoCancel));
    assert_eq!((*icon, *default_button), (Some(MsgBoxIcon::Question), 2));

    // The page of the box behind it can still say that it is ready. The person can't close it.
    let accepted = Message::WorkbookReply(WorkbookReply::Accepted);
    assert_eq!(input(&dialog, ready()), accepted);
    assert_eq!(posted(&page), [json!({ "form": "{\"title\":\"New\"}", "seen": 0 })]);
    assert!(matches!(input(&dialog, SurfaceInput::Closed), Message::Failure(_)));

    let SurfaceRequest { id, incarnation, revision, .. } = question;
    let answer = WorkbookRequest::AnswerSurface { id, incarnation, revision, answer: SurfaceAnswer::Button(7) };
    assert_eq!(send(&page, answer), accepted);
    run(None);
    assert_eq!(input(&dialog, SurfaceInput::Closed), accepted);
    run(None);
    assert_eq!(seen, [r#"{"button":7,"event":"answered"}"#, r#"{"event":"closed"}"#]);
}

#[test]
fn an_add_in_hears_that_cells_changed() {
    let source = Arc::new(MemorySource::new(blank_package()));
    let options = HostOptions { calc_mode: Some(calc_host::CalcMode::Automatic), ..HostOptions::default() };
    let session = HostSession::open(source, &OpenPolicy::default(), options).unwrap();
    let sheet = session.host().sheets()[0].id();
    let host = SkinHost::new(session);
    let desk = AddinDesk::new(vec![AddinRoute { kind: AddinKind::Xll, way: AddinWay::Send }]);
    host.offer_addins(desk.clone());
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    let operation = |operation| {
        let answer = send(&page, WorkbookRequest::Run(operation));
        assert!(!matches!(answer, Message::Failure(_)), "{answer:?}");
        while host.has_pending_calculation() {
            host.advance();
        }
    };
    operation(Operation::SetMacroSecurity(MacroSecurity::Guarded));
    let enter = |row, text: &str| {
        host.with_session(SelectionCause::Open, |session| {
            let at = CellKey::new(sheet, row, 1).unwrap();
            assert!(session.dispatch(calc_host::SkinIntent::EnterCell { at, text: text.into() }).accepted());
        });
        while host.has_pending_calculation() {
            host.advance();
        }
    };

    let macros = AddinMacros::default();
    let serve = || {
        let mut seen = Vec::new();
        macros.tell_events(&host, &desk);
        while desk.waits() {
            desk.serve(&mut Addin { host: &host, macros: &macros, seen: &mut seen });
            assert_eq!(desk.list().addins[0].error, None);
            macros.tell_events(&host, &desk);
        }
        seen
    };
    desk.offer("Orders.wasm".into(), b"\0asm".to_vec(), MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    let id = || "page:orders.wasm".to_owned();
    serve();
    enter(1, "5");
    enter(2, "=A1*2");
    // A command that isn't there can't hear anything, and the person sees why.
    desk.ask_run(id(), "WRONG".into(), host.workbook()).unwrap();
    serve();
    enter(1, "3");
    assert!(serve().is_empty());
    assert!(desk.list().addins[0].error.as_ref().unwrap().contains("NOBODY"));

    desk.ask_run(id(), "LISTEN".into(), host.workbook()).unwrap();
    assert_eq!(serve(), Vec::<String>::new(), "it hears nothing of what was before");

    let changed = ["Application.SheetCalculate Sheet1", "Worksheet.Change $A$1", "Application.SheetChange Sheet1 $A$1"];
    enter(1, "6");
    assert_eq!(serve(), changed);
    // Hearing it is no step of the history: Undo and Redo still find the person's own.
    operation(Operation::Undo);
    assert_eq!(serve(), changed);
    operation(Operation::Redo);
    assert_eq!(serve(), changed);

    // A calculation that waits to be told is told once.
    enter(1, "7");
    enter(3, "8");
    enter(1, "9");
    let heard = serve();
    assert_eq!(heard.iter().filter(|line| line.contains("Calculate")).count(), 1, "{heard:?}");
    assert_eq!(heard.iter().filter(|line| line.contains("SheetChange")).count(), 3, "{heard:?}");

    desk.ask_run(id(), "QUIET".into(), host.workbook()).unwrap();
    serve();
    enter(1, "1");
    assert_eq!(serve(), ["Worksheet.Change $A$1"]);
    desk.ask(AddinCommand::Unload { id: id() }, MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    serve();
    enter(1, "2");
    assert!(!desk.waits() && serve().is_empty());
}

/// Take the events that wait for the add-in whose command runs, as lines, and answer those that ask with `cancel`.
fn take_events(workbook: &dyn MacroWorkbook, seen: &mut Vec<String>, cancel: bool) {
    loop {
        let mut told = ask(workbook, &[CalcValue::number(0.), text(""), text("event"), text("")]).into_iter();
        if told.next().unwrap().0 == "n" {
            return;
        }
        let mut line = told.next().unwrap().0;
        for (kind, value) in told {
            if kind.starts_with("o:") {
                let member = if kind == "o:Range" { "Address" } else { "Name" };
                let name = ask(workbook, &[value, text(member), text("get"), text("")]).remove(0).1;
                line += &format!(" {}", name.as_text().unwrap().to_string_lossy());
            } else {
                line += &format!(" {}", value.as_logical().unwrap());
            }
        }
        if line.contains("Before") {
            let answer = ask(workbook, &[CalcValue::number(0.), text(""), text("cancel"), text(""), CalcValue::logical(cancel)]);
            assert_eq!(answer[0].0, "v");
        }
        seen.push(line);
    }
}

/// An add-in hears of saving, closing, printing and sheets, and can stop what asks: its command runs before the program
/// goes on. The workbook that is shown next is new to it.
#[test]
fn dc_gm23w__an_add_in_can_stop_a_save_and_a_close() {
    use std::cell::{Cell, RefCell};
    // The windows of one program.
    let runtime = calc_host::automation::HostRuntime::new();
    let start = || {
        let session = HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
        let profile = calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local());
        let host = SkinHost::attach(runtime.clone(), workbook, false, profile).unwrap();
        let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
        send(&page, WorkbookRequest::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)));
        host
    };
    let macros = AddinMacros::default();
    let (seen, cancel) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(false)));
    let listen = |host: &SkinHost, events: &[&str]| {
        macros.run(host, Some("A"), "LISTEN", |workbook| {
            for event in events {
                let answer = ask(workbook.as_ref(), &[CalcValue::number(0.), text(event), text("listen"), text(""), text("HEARD")]);
                if answer[0].0 != "v" {
                    return Err((*event).to_owned());
                }
            }
            Ok(())
        })
    };
    let host = start();
    assert_eq!(listen(&host, &["WorkbookBeforeClose"]), Err("WorkbookBeforeClose".into()), "nothing runs commands at once");
    let (told, answer) = (seen.clone(), cancel.clone());
    macros.runs_at_once(Rc::new(move |addin, command, workbook| {
        assert_eq!((addin, command), ("A", "HEARD"));
        take_events(workbook.as_ref(), &mut told.borrow_mut(), answer.get());
        Ok(())
    }));
    let events = [
        "WorkbookBeforeSave", "WorkbookAfterSave", "WorkbookBeforeClose", "WorkbookBeforePrint", "WorkbookNewSheet", "SheetActivate",
        "SheetDeactivate", "SheetBeforeDoubleClick", "SheetBeforeRightClick", "WorkbookOpen", "NewWorkbook",
    ];
    listen(&host, &events).unwrap();
    let take = |host: &SkinHost| {
        macros.run(host, Some("A"), "HEARD", |workbook| {
            take_events(workbook.as_ref(), &mut seen.borrow_mut(), false);
            Ok(())
        }).unwrap();
        seen.take()
    };
    let session = |call: &mut dyn FnMut(&mut HostSession) -> bool| host.with_session(SelectionCause::Open, call);

    let xlsx = calc_host::SpreadsheetFormat::Xlsx;
    cancel.set(true);
    assert_eq!(host.save_as("/tmp/a.xlsx", xlsx, |_| panic!("it was stopped")), Ok(false));
    assert!(session(&mut |session| session.notify_before_close()));
    assert!(session(&mut |session| session.notify_before_print()));
    let name = seen.borrow()[1].strip_prefix("WorkbookBeforeClose ").unwrap().strip_suffix(" false").unwrap().to_owned();
    let expected = [format!("WorkbookBeforeSave {name} false false"), format!("WorkbookBeforeClose {name} false"), format!("WorkbookBeforePrint {name} false")];
    assert_eq!(take(&host), expected);
    cancel.set(false);
    assert_eq!(host.save_as("/tmp/a.xlsx", xlsx, |_| Ok(())), Ok(true));
    assert!(!session(&mut |session| session.notify_before_close()));
    // The command that is asked takes what waited before it, in order.
    let expected = ["WorkbookBeforeSave Book1 false false", "WorkbookAfterSave a.xlsx true", "WorkbookBeforeClose a.xlsx false"];
    assert_eq!(take(&host), expected);
    let at = session(&mut |session| {
        let at = CellKey::new(session.host().sheets()[0].id(), 3, 2).unwrap();
        session.notify_before_double_click(at).unwrap() == Some(true)
    });
    assert!(!at);
    assert_eq!(take(&host), ["SheetBeforeDoubleClick Sheet1 $B$3 false"]);
    let stopped = session(&mut |session| {
        let at = CellKey::new(session.host().sheets()[0].id(), 3, 2).unwrap();
        assert!(session.hears_clicks(true));
        session.notify_before_right_click(vec![calc_host::value::GridArea::cell(at)]).unwrap() == Some(true)
    });
    assert!(!stopped);
    assert_eq!(take(&host), ["SheetBeforeRightClick Sheet1 $B$3 false"]);
    // A sheet that a macro adds becomes the active one.
    macros.run(&host, Some("A"), "ADD", |workbook| {
        let (class, sheets) = ask(workbook.as_ref(), &[CalcValue::number(0.), text("Worksheets"), text("get"), text("")]).remove(0);
        assert_eq!(class, "o:Sheets");
        assert_eq!(ask(workbook.as_ref(), &[sheets, text("Add"), text("call"), text("")])[0].0, "o:Worksheet");
        Ok(())
    }).unwrap();
    let mut told = take(&host);
    told.sort();
    assert_eq!(told, ["SheetActivate Sheet2", "SheetDeactivate Sheet1", "WorkbookNewSheet a.xlsx Sheet2"]);

    // So does one that a person inserts.
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    let after = session_sheet(&host, 1);
    assert_eq!(take(&host), Vec::<String>::new());
    let reply = send(&page, WorkbookRequest::Commit(inserting(&page, ModelChange::InsertWorksheetAfter { after })));
    assert!(matches!(reply, Message::WorkbookReply(WorkbookReply::Receipt(_) | WorkbookReply::Stamp(_))), "{reply:?}");
    assert_eq!(take(&host), ["WorkbookNewSheet a.xlsx Sheet3", "SheetDeactivate Sheet2", "SheetActivate Sheet3"]);

    // Another workbook, without a file, and one from a file.
    let (second, third) = (start(), start());
    // The add-in hears of a workbook when it is shown, and runs its command for that then.
    let shown = |host: &SkinHost| {
        assert_eq!(take(host), Vec::<String>::new());
        take(host)
    };
    let told = shown(&second);
    assert!(told.len() == 1 && told[0].starts_with("NewWorkbook "), "{told:?}");
    third.set_file_location("/tmp/b.xlsx".into());
    assert_eq!(shown(&third), ["WorkbookOpen b.xlsx"]);
    assert_eq!(take(&host), Vec::<String>::new(), "it was open before");
}

/// A command of an add-in closes its own workbook, as an XLL's or a Python add-in's can on every system: the workbook closes
/// when the command has ended, and another one comes in front (dc-gfzd1). Native-only: the desktop app's windows.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_gfzd1__a_command_closes_its_own_workbook_when_it_has_ended() {
    let runtime = calc_host::automation::HostRuntime::new();
    runtime.close_for_programs_later();
    let desk = Rc::<calc_skin_host::OwnWindows>::default();
    let start = |name: &str| {
        let blank = Arc::new(MemorySource::new(blank_package()));
        let session = HostSession::open_named(blank, &OpenPolicy::default(), HostOptions::default(), name).unwrap();
        let workbook = runtime.adopt(Rc::new(std::cell::RefCell::new(session)));
        let profile = calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local());
        let host = SkinHost::attach(runtime.clone(), workbook, false, profile).unwrap();
        host.keep_to_own_window(&desk);
        let policy = MacroPolicy::stored(MacroSecurity::Unguarded);
        host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, policy, calc_skin_host::FileOrigin::Local).unwrap();
        (host, workbook)
    };
    let macros = AddinMacros::default();
    let close = |host: &SkinHost| {
        macros.run(host, Some("A"), "CLOSE", |workbook| {
            let (class, book) = ask(workbook.as_ref(), &[CalcValue::number(0.), text("ActiveWorkbook"), text("get"), text("")]).remove(0);
            assert_eq!(class, "o:Workbook");
            let answer = ask(workbook.as_ref(), &[book.clone(), text("Close"), text("call"), text(""), CalcValue::logical(false)]);
            // The rest of the command still has it, whatever the program does meanwhile.
            assert!(macros.close_for_programs().is_empty());
            assert_eq!(ask(workbook.as_ref(), &[book, text("Name"), text("get"), text("")])[0].0, "v");
            match answer[0].0.as_str() {
                "x" => Err(answer[1].1.as_text().unwrap().to_string_lossy()),
                _ => Ok(()),
            }
        })
    };
    let ((first, kept), (second, closes)) = (start("Kept"), start("Closes"));
    runtime.activate_workbook(closes);
    close(&second).unwrap();
    assert!(runtime.session_of(closes).is_some(), "it closes between the program's other work");
    for _ in 0..2 {
        assert!(macros.close_for_programs().is_empty());
        assert!(runtime.session_of(closes).is_none() && runtime.session_of(kept).is_some());
        assert_eq!(runtime.active_workbook(), Some(kept));
    }

    // The only one too. Its window can still make an empty workbook, which a command closes as well.
    close(&first).unwrap();
    assert!(macros.close_for_programs().is_empty());
    assert!(runtime.session_of(kept).is_none());
    let empty = first.make_empty_beside().unwrap();
    let third = first.beside(empty).unwrap();
    close(&third).unwrap();
    assert!(macros.close_for_programs().is_empty());
    assert!(runtime.session_of(empty).is_none());
}
