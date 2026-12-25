//! Add-ins loaded and unloaded from a browser page (dc-flud4): the requests a page sends, and real `.xlam` files.

use crate::{Hosted, build};
use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
use calc_host::value::{CalcValue, CellKey};
use calc_host::{ProjectedValue, ProjectionRequest, SkinIntent, project};
use calc_skin::query::{AddinsOf, Query};
use calc_skin::{
    AddinCommand, AddinKind, AddinList, AddinState, AddinWay, Budget, Envelope, MacroSecurity, Message, Operation,
    Origin, Packet, Refusal, ViewId, WorkbookPort, WorkbookReply, WorkbookRequest as R, WritePolicy,
};
use calc_skin_host::Connection;

fn xlam(module: &str) -> Vec<u8> {
    let book = calc_doc::source_vba_package(&[
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: module },
        SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: "" },
    ])
    .unwrap();
    let source = calc_doc::open(std::sync::Arc::new(calc_doc::MemorySource::new(book)), &Default::default()).unwrap();
    let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
    let mut bytes = Vec::new();
    calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut bytes).unwrap();
    bytes
}

const BUDGET: Budget = Budget { cells: 1_000, nodes: 1_000, edges: 1_000, bytes: 1_000_000, millis: 1_000 };

struct Page {
    hosted: Hosted,
    port: Connection,
}

impl Page {
    fn open() -> Self {
        let hosted = build(None).unwrap();
        let port = hosted.host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        port.welcome().unwrap();
        Self { hosted, port }
    }

    fn send(&self, request: R, bytes: Option<Vec<u8>>) -> Result<(), String> {
        let packet = Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes };
        match self.port.handle(packet).envelope.message {
            Message::WorkbookReply(WorkbookReply::Accepted | WorkbookReply::Stamp(_)) => Ok(()),
            Message::Failure(Refusal::Invalid { reason }) => Err(reason),
            other => panic!("{other:?}"),
        }
    }

    fn offer(&self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.send(R::OfferAddin { name: name.into() }, Some(bytes))
    }

    fn ask(&self, command: AddinCommand) -> Result<(), String> {
        self.send(R::Run(Operation::Addin(command)), None)
    }

    fn level(&self, level: MacroSecurity) {
        self.send(R::Run(Operation::SetMacroSecurity(level)), None).unwrap();
    }

    fn list(&self) -> AddinList {
        let answer = self.port.ask(AddinsOf {}.request(), BUDGET).unwrap();
        AddinsOf::decode(answer).unwrap().body
    }

    fn state(&self, index: usize) -> AddinState {
        self.list().addins[index].state
    }

    /// Load `file` under Guarded with the approval a page's file needs.
    fn load(&self, name: &str, file: &[u8]) -> String {
        self.level(MacroSecurity::Guarded);
        self.offer(name, file.to_vec()).unwrap();
        self.hosted.serve_addins();
        let held = self.list().addins.into_iter().find(|addin| addin.place == name).unwrap();
        assert_eq!(held.state, AddinState::Held, "{held:?}");
        self.ask(AddinCommand::Load { id: held.id.clone(), approved: true }).unwrap();
        self.hosted.serve_addins();
        held.id
    }

    fn enter(&self, row: u32, text: &str) {
        self.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), row, 1).unwrap();
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
        });
    }

    fn shown(&self, row: u32) -> String {
        while self.hosted.host.has_pending_calculation() {
            self.hosted.host.advance();
        }
        self.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), row, 1).unwrap();
            let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
            let text = |value: &CalcValue| match value.as_error() {
                Some(code) => code.excel_spelling().into(),
                None => value.as_number().map_or_else(|| format!("{value:?}"), |number| number.to_string()),
            };
            match page.cells()[0].value() {
                ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => text(value),
                // It waits for an asynchronous function.
                ProjectedValue::Stale(stale) => stale.displayed_value().as_ref().map_or_else(String::new, text),
                other => panic!("{other:?}"),
            }
        })
    }

    fn session<T>(&self, call: impl FnOnce(&mut calc_host::HostSession) -> T) -> T {
        self.hosted.host.with_session(calc_skin::SelectionCause::Open, call)
    }
}

const TWICE: &str = "Public Function Twice(x As Double) As Double\n Twice = 2 * x\nEnd Function\n\
                     Public Function Quarter(x As Double) As Double\n Quarter = x / 4\nEnd Function\n";

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_loads_an_xlam_calculates_with_it_and_unloads_it() {
    let page = Page::open();
    page.enter(1, "=Twice(21)");
    assert!(page.shown(1).contains("#NAME?"), "{}", page.shown(1));

    page.level(MacroSecurity::Guarded);
    page.offer("Tools.xlam", xlam(TWICE)).unwrap();
    assert_eq!(page.state(0), AddinState::Loading);
    assert!(page.hosted.serve_addins());
    let held = page.list().addins.remove(0);
    assert_eq!((held.state, held.label.as_str(), held.kind), (AddinState::Held, "Tools", AddinKind::Vba));
    assert!(held.approval.is_some() && held.features.functions.is_empty(), "nothing of it ran: {held:?}");
    assert!(page.shown(1).contains("#NAME?"));

    page.ask(AddinCommand::Load { id: held.id.clone(), approved: true }).unwrap();
    page.hosted.serve_addins();
    let loaded = page.list().addins.remove(0);
    assert_eq!(loaded.state, AddinState::Loaded, "{loaded:?}");
    assert_eq!(loaded.features.functions, ["QUARTER", "TWICE"]);
    page.enter(2, "=Quarter(A1)");
    assert_eq!((page.shown(1), page.shown(2)), ("42".into(), "10.5".into()));

    page.ask(AddinCommand::Unload { id: held.id.clone() }).unwrap();
    assert_eq!(page.state(0), AddinState::Unloading);
    page.hosted.serve_addins();
    assert_eq!(page.state(0), AddinState::NotLoaded);
    assert!(page.shown(1).contains("#NAME?") && page.shown(2).contains("#NAME?"), "{} {}", page.shown(1), page.shown(2));

    // The page need not send the file again, but the person approves it again.
    page.ask(AddinCommand::Load { id: held.id.clone(), approved: false }).unwrap();
    page.hosted.serve_addins();
    assert_eq!(page.state(0), AddinState::Held);
    page.ask(AddinCommand::Load { id: held.id.clone(), approved: true }).unwrap();
    page.hosted.serve_addins();
    assert_eq!(page.shown(1), "42");
    page.ask(AddinCommand::Unload { id: held.id.clone() }).unwrap();
    page.hosted.serve_addins();
    page.ask(AddinCommand::Remove { id: held.id }).unwrap();
    page.hosted.serve_addins();
    assert!(page.list().addins.is_empty());
}

/// A refused or repeated load leaves one add-in at most, and its functions as they were.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn refused_and_repeated_loads_make_no_second_add_in() {
    let page = Page::open();
    // Macros are Off when a page opens.
    page.offer("Tools.xlam", xlam(TWICE)).unwrap();
    page.hosted.serve_addins();
    let refused = page.list().addins.remove(0);
    assert_eq!(refused.state, AddinState::Failed);
    assert!(refused.error.unwrap().contains("Macro security is Off"));

    let id = page.load("Tools.xlam", &xlam(TWICE));
    assert_eq!((page.list().addins.len(), page.state(0)), (1, AddinState::Loaded));
    assert!(page.offer("TOOLS.XLAM", xlam(TWICE)).unwrap_err().contains("already loaded"));
    assert!(page.ask(AddinCommand::Load { id: id.clone(), approved: true }).unwrap_err().contains("already loaded"));
    assert!(page.ask(AddinCommand::Remove { id }).unwrap_err().contains("already loaded"));

    // Another file with one of its functions: it fails and the first one still answers.
    page.load("Other.xlam", &xlam("Public Function Twice(x As Double) As Double\n Twice = 3 * x\nEnd Function\n"));
    assert_eq!(page.state(1), AddinState::Failed, "{:?}", page.list());
    page.enter(1, "=Twice(5)");
    assert_eq!(page.shown(1), "10");

    // A file that is no add-in.
    page.load("Broken.xlam", b"not a package");
    assert_eq!(page.state(2), AddinState::Failed, "{:?}", page.list());
    assert_eq!(page.shown(1), "10");
}

/// What only Windows can load is refused with the reason, before anything is listed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_refuses_native_and_com_add_ins() {
    let page = Page::open();
    for (name, reason) in [("Fast.xll", "XLL"), ("Panel.dll", "COM add-in"), ("Book.xlsx", "not an add-in file")] {
        let refusal = page.offer(name, vec![0x4d, 0x5a]).unwrap_err();
        assert!(refusal.contains(reason), "{name}: {refusal}");
    }
    assert!(page.ask(AddinCommand::Browse).unwrap_err().contains("no file dialog"));
    let list = page.list();
    assert!(list.addins.is_empty());
    for kind in [AddinKind::Xll, AddinKind::Com] {
        assert!(matches!(list.way(kind), Some(AddinWay::Refused { .. })), "{kind:?}");
    }
    assert_eq!(list.way(AddinKind::Vba), Some(&AddinWay::Send));
}

/// Add-ins are the person's: an agent and a page that only looks cannot ask for one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn only_a_person_who_can_change_the_workbook_loads_add_ins() {
    let page = Page::open();
    let agent = Origin::Agent { agent: "helper".into(), proposal: "p".into() };
    let looker = Origin::User { view: ViewId("classic".into()) };
    for (origin, policy) in [(agent, WritePolicy::Commit), (looker, WritePolicy::Look)] {
        let port = page.hosted.host.connect(origin, policy);
        port.welcome().unwrap();
        let request = R::OfferAddin { name: "Tools.xlam".into() };
        let packet = Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes: Some(xlam(TWICE)) };
        assert!(matches!(port.handle(packet).envelope.message, Message::Failure(Refusal::PolicyRefused)));
    }
    assert!(page.list().addins.is_empty());
}

/// A page that watches the list hears of each step, and of nothing between them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_watching_page_hears_each_step() {
    let page = Page::open();
    page.level(MacroSecurity::Guarded);
    page.port.watch(AddinsOf {}.request(), BUDGET).unwrap();
    let told = || {
        let mut states = Vec::new();
        while let Some(frame) = page.port.next_frame().unwrap() {
            for update in frame.updates {
                let calc_skin::Update::Ready { body, .. } = update else { panic!("{update:?}") };
                states.push(serde_json::from_value::<AddinList>(body).unwrap().addins.first().map(|addin| addin.state));
            }
        }
        states
    };
    assert_eq!(told(), [None]);
    assert!(!page.hosted.serve_addins() && told().is_empty());
    page.offer("Tools.xlam", xlam(TWICE)).unwrap();
    assert_eq!(told(), [Some(AddinState::Loading)]);
    page.hosted.serve_addins();
    assert_eq!(told(), [Some(AddinState::Held)]);
    page.enter(1, "=1+1");
    assert!(told().is_empty(), "an entry is no news of the add-ins");
}

/// Native-only: outside a browser the script runs on QuickJS; the page's own engine is in the browser smoke.
#[cfg(not(target_arch = "wasm32"))]
mod office {
    use super::*;
    use calc_js_host::{ExecLimits, FunctionSpec, FunctionsMetadata, JsArgument, JsEngine, JsHostError, JsInvocation, JsSettled, JsStart, QuickJs};
    use calc_skin::{
        Service, ServiceOutcome, SurfaceAnswer, SurfaceBody, SurfaceEnd, SurfaceFault, SurfaceInput, SurfaceMessage, SurfaceRequest,
    };
    use serde_json::json;
    use std::cell::RefCell;

    /// The probe add-in of `dnacalc serve`, its folder zipped: a manifest, a script and its metadata.
    const PROBE: &[u8] = include_bytes!("../../dna-calc-preview/tests/fixtures/office-probe.zip");
    const METADATA: &str = r#"{"functions":[{"id":"ADD","name":"ADD","parameters":[{"name":"a"},{"name":"b"}],"result":{}}]}"#;

    fn page() -> Page {
        let page = Page::open();
        page.hosted.run_worker_addins(
            || Box::new(QuickJs::new(ExecLimits::default())),
            |_| Err("no Worker here".into()),
        );
        page
    }

    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let files: Vec<_> = files.iter().map(|(name, text)| (*name, text.as_bytes())).collect();
        calc_doc::new_archive(&files).unwrap()
    }

    #[test]
    fn a_page_loads_an_office_add_in_beside_a_vba_one() {
        let page = page();
        assert_eq!(page.list().way(AddinKind::Office), Some(&AddinWay::Send));
        page.enter(1, "=Probe.DOUBLE(21)");
        page.enter(2, "=Twice(A1)");
        let office = page.load("Probe.zip", PROBE);
        let loaded = page.list().addins.remove(0);
        assert_eq!((loaded.state, loaded.kind), (AddinState::Loaded, AddinKind::Office), "{loaded:?}");
        assert_eq!(loaded.features.functions, ["Probe.DOUBLE"]);
        assert_eq!(loaded.features.commands, ["Fill from ribbon", "Show Task Pane"]);
        assert_eq!(page.shown(1), "42");
        let vba = page.load("Tools.xlam", &xlam(TWICE));
        assert_eq!((page.shown(1), page.shown(2)), ("42".into(), "84".into()));

        page.ask(AddinCommand::Unload { id: vba }).unwrap();
        page.hosted.serve_addins();
        assert!(page.shown(1) == "42" && page.shown(2).contains("#NAME?"));
        page.ask(AddinCommand::Unload { id: office }).unwrap();
        page.hosted.serve_addins();
        assert!(page.shown(1).contains("#NAME?"), "{}", page.shown(1));
    }

    thread_local! {
        /// The surfaces that hold the add-in's buttons on the ribbon.
        static RIBBON: std::cell::RefCell<Vec<calc_skin::SurfaceId>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// What the host sent the page's surfaces since, without the add-in's buttons on the ribbon.
    fn told(page: &Page) -> Vec<SurfaceMessage> {
        let packets = page.port.next_packets().unwrap();
        packets.into_iter().filter_map(|packet| match packet.envelope.message {
            Message::Surface(SurfaceMessage::Open(SurfaceRequest { id, body: SurfaceBody::Contribution(ribbon), .. })) => {
                // Its group has no label in the manifest, and is shown all the same: only the tab is the program's own.
                let [tab] = &ribbon.controls[..] else { panic!("{ribbon:?}") };
                assert!(tab.props.contains_key("idMso") && !tab.children[0].props.contains_key("idMso"), "{tab:?}");
                RIBBON.with_borrow_mut(|ribbon| ribbon.push(id));
                None
            }
            Message::Surface(SurfaceMessage::Cancel { id, .. }) if RIBBON.with_borrow(|ribbon| ribbon.contains(&id)) => None,
            Message::Surface(message) => Some(message),
            _ => None,
        }).collect()
    }

    fn posts(page: &Page) -> Vec<serde_json::Value> {
        told(page).into_iter().map(|message| match message {
            SurfaceMessage::Posted { text, .. } => serde_json::from_str(&text).unwrap(),
            other => panic!("{other:?}"),
        }).collect()
    }

    fn open(page: &Page, addin: &str, command: &str) -> SurfaceRequest {
        page.ask(AddinCommand::Run { id: addin.into(), command: command.into() }).unwrap();
        page.hosted.serve_addins();
        assert_eq!(page.list().addins[0].error, None);
        match told(page).pop() {
            Some(SurfaceMessage::Open(pane)) => pane,
            other => panic!("{other:?}"),
        }
    }

    fn input(page: &Page, pane: &SurfaceRequest, incarnation: u64, input: SurfaceInput) -> Result<(), SurfaceFault> {
        let request = R::SurfaceInput { id: pane.id, incarnation, revision: pane.revision, input };
        let packet = Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes: None };
        match page.port.handle(packet).envelope.message {
            Message::WorkbookReply(WorkbookReply::Accepted) => Ok(()),
            Message::Failure(Refusal::SurfaceRefused { why, .. }) => Err(why),
            other => panic!("{other:?}"),
        }
    }

    /// Post `message` as the frame does.
    fn say(page: &Page, pane: &SurfaceRequest, message: serde_json::Value) -> Result<(), SurfaceFault> {
        input(page, pane, pane.incarnation, SurfaceInput::Posted(message.to_string()))
    }

    /// A batch that enters `value` in `cell`, and listens to the sheet's changes.
    fn batch(id: u64, cell: &str, value: i32) -> serde_json::Value {
        let text = |text: &str| json!({ "t": "text", "v": text });
        json!({ "id": id, "request": json!({ "id": id, "request": { "AutomationBatch": {
            "batch_id": id, "context": id, "final_release": true, "ops": [
                { "op": "root", "name": "workbook", "out": 1 },
                { "op": "get", "target": 1, "name": "worksheets", "out": 2 },
                { "op": "call", "target": 2, "name": "getItem", "out": 3, "args": [text("Sheet1")] },
                { "op": "subscribe", "target": 3, "subscription": id, "event": "changed" },
                { "op": "call", "target": 3, "name": "getRange", "out": 4, "args": [text(cell)] },
                { "op": "set", "target": 4, "name": "values", "value": { "t": "i4", "v": value } },
            ],
        } } }).to_string() })
    }

    #[test]
    fn dc_o4g6m__an_office_pane_gets_its_files_edits_the_workbook_and_hears_of_changes() {
        let page = page();
        page.enter(2, "=A1*2");
        let addin = page.load("Probe.zip", PROBE);
        assert!(page.list().addins[0].features.functions == ["Probe.DOUBLE"]);
        let pane = open(&page, &addin, "Show Task Pane");
        let SurfaceBody::Pane(body) = &pane.body else { panic!("{pane:?}") };
        assert!(body.visible && body.focus && !pane.modal && body.title == "Office.js Probe", "{body:?}");

        let request = R::PaneContent { id: pane.id, incarnation: pane.incarnation };
        let reply = page.port.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes: None });
        let (Message::WorkbookReply(WorkbookReply::PaneContent(content)), Some(bytes)) = (reply.envelope.message, reply.bytes) else {
            panic!("expected the pane's files")
        };
        assert_eq!(content.start, "office-addin/pane.html");
        assert!(content.client.contains("__dnaOfficePort"));
        assert_eq!(content.files.iter().map(|file| file.length).sum::<u64>(), bytes.len() as u64);

        say(&page, &pane, batch(7, "A1", 17)).unwrap();
        let heard = posts(&page);
        let reply: serde_json::Value = serde_json::from_str(heard[0]["reply"].as_str().unwrap()).unwrap();
        assert!(heard[0]["id"] == 7 && reply["Reply"]["reply"]["AutomationBatch"]["error"].is_null(), "{heard:?}");
        assert_eq!(page.shown(2), "34");
        assert_eq!(heard[1]["event"]["AutomationEvent"]["kind"]["Changed"]["address"]["v"], "$A$1", "{heard:?}");
        // The person's own edit is told too.
        page.enter(3, "5");
        assert_eq!(posts(&page)[0]["event"]["AutomationEvent"]["kind"]["Changed"]["address"]["v"], "$A$3");

        // Asked for again it gets the focus, and what its page posts is still taken.
        page.ask(AddinCommand::Run { id: addin.clone(), command: "Show Task Pane".into() }).unwrap();
        page.hosted.serve_addins();
        assert!(matches!(told(&page)[..], [SurfaceMessage::Update { .. }]));
        say(&page, &pane, batch(8, "A1", 18)).unwrap();
        assert_eq!((page.shown(2), posts(&page)[0]["id"].clone()), ("36".into(), json!(8)));
        say(&page, &pane, json!({ "openDialog": { "id": 3, "url": "dialog.html" } })).unwrap();
        assert_eq!(posts(&page)[0]["dialog"]["status"], "failed");
        say(&page, &pane, json!({ "nonsense": [1] })).unwrap();
        assert!(posts(&page).is_empty());

        // Nothing but this pane, while it is open, reaches the workbook.
        let other = SurfaceInput::Posted(batch(9, "A1", 99).to_string());
        assert_eq!(input(&page, &pane, pane.incarnation + 1, other), Err(SurfaceFault::Stale));
        input(&page, &pane, pane.incarnation, SurfaceInput::Closed).unwrap_err();
        let latest = page.hosted.host.open_surfaces().remove(0);
        input(&page, &latest, latest.incarnation, SurfaceInput::Closed).unwrap();
        assert_eq!(say(&page, &pane, batch(10, "A1", 99)), Err(SurfaceFault::Unknown));
        page.enter(3, "6");
        assert!(told(&page).is_empty() && page.shown(2) == "36");
    }

    #[test]
    fn a_batch_waits_for_the_page_to_measure_text() {
        let page = page();
        let addin = page.load("Probe.zip", PROBE);
        let pane = open(&page, &addin, "Show Task Pane");
        let text = |text: &str| json!({ "t": "text", "v": text });
        let fit = |id: u64, table: &str| json!({ "id": id, "request": json!({ "id": id, "request": { "AutomationBatch": {
            "batch_id": id, "context": id, "final_release": true, "ops": [
                { "op": "root", "name": "workbook", "out": 1 },
                { "op": "get", "target": 1, "name": "worksheets", "out": 2 },
                { "op": "call", "target": 2, "name": "getItem", "out": 3, "args": [text("Sheet1")] },
                { "op": "call", "target": 3, "name": "getRange", "out": 4, "args": [text("A1")] },
                // What the sheet of a sample add-in has: a fill everywhere, a merged title in a large font, and a table.
                { "op": "call", "target": 3, "name": "getRange", "out": 6 },
                { "op": "get", "target": 6, "name": "format", "out": 7 },
                { "op": "get", "target": 7, "name": "fill", "out": 8 },
                { "op": "set", "target": 8, "name": "color", "value": text("white") },
                { "op": "call", "target": 3, "name": "getRange", "out": 9, "args": [text("B4:D4")] },
                { "op": "set", "target": 9, "name": "values", "value": text("Title") },
                { "op": "call", "target": 9, "name": "merge", "args": [{ "t": "bool", "v": false }] },
                { "op": "get", "target": 9, "name": "format", "out": 10 },
                { "op": "get", "target": 10, "name": "font", "out": 11 },
                { "op": "set", "target": 11, "name": "size", "value": { "t": "i4", "v": 30 } },
                { "op": "set", "target": 11, "name": "name", "value": text("Corbel") },
                { "op": "get", "target": 1, "name": "tables", "out": 12 },
                { "op": "call", "target": 12, "name": "add", "out": 13, "args": [text(table), { "t": "bool", "v": true }] },
                { "op": "call", "target": 3, "name": "getUsedRange", "out": 14 },
                { "op": "call", "target": 14, "name": "getEntireColumn", "out": 15 },
                { "op": "get", "target": 15, "name": "format", "out": 5 },
                { "op": "call", "target": 5, "name": "autofitColumns" },
                { "op": "set", "target": 4, "name": "values", "value": { "t": "i4", "v": 21 } },
            ],
        } } }).to_string() });
        let sizes = SurfaceAnswer::Service(ServiceOutcome::Fitted { sizes: vec![(1, 20.0)] });
        let unmeasured = SurfaceAnswer::Refused(Refusal::StaleSelection);
        for (first, table, answer, code) in [(5, "Sheet1!B6:C6", sizes, None), (7, "Sheet1!F6:G6", unmeasured, Some("ApiNotFound"))] {
            page.enter(1, "1");
            page.enter(2, "2");
            told(&page);
            say(&page, &pane, fit(first, table)).unwrap();
            // What the frame asks for meanwhile waits too.
            say(&page, &pane, batch(first + 1, "A2", 8)).unwrap();
            let asked = told(&page);
            let [SurfaceMessage::Open(asked), ..] = asked.as_slice() else { panic!("{asked:?}") };
            let SurfaceBody::Service(Service::FitContents { area, rows: false, .. }) = asked.body else { panic!("{asked:?}") };
            let contents = calc_skin::query::AutoFitContentsFor { area, rows: false, bands: Vec::new() };
            let budget = Budget { cells: 65_536, ..BUDGET };
            let contents = calc_skin::query::AutoFitContentsFor::decode(page.port.ask(contents.request(), budget).unwrap()).unwrap();
            assert!(contents.body.samples.iter().any(|sample| sample.text == "Column1"), "{contents:?}");
            assert_eq!((page.shown(1), page.shown(2)), ("1".into(), "2".into()));
            let SurfaceRequest { id, incarnation, revision, .. } = *asked;
            page.port.handle(Packet {
                envelope: Envelope::new(1, Message::WorkbookRequest(R::AnswerSurface { id, incarnation, revision, answer })),
                bytes: None,
            });
            let heard: Vec<_> = posts(&page).into_iter().filter(|post| post["id"].is_u64()).collect();
            assert_eq!((heard[0]["id"].clone(), heard[1]["id"].clone()), (json!(first), json!(first + 1)));
            let reply: serde_json::Value = serde_json::from_str(heard[0]["reply"].as_str().unwrap()).unwrap();
            assert_eq!(reply["Reply"]["reply"]["AutomationBatch"]["error"]["code"].as_str(), code, "{reply}");
            assert_eq!((page.shown(1), page.shown(2)), (if code.is_none() { "21" } else { "1" }.into(), "8".into()));
        }
    }

    #[test]
    fn dc_o4g6m__a_command_runs_in_a_pane_that_is_not_shown_and_ends_with_it() {
        let page = page();
        let addin = page.load("Probe.zip", PROBE);
        for error in [None, Some("no licence")] {
            let pane = open(&page, &addin, "Fill from ribbon");
            assert!(matches!(&pane.body, SurfaceBody::Pane(body) if !body.visible && !body.focus));
            say(&page, &pane, json!({ "ready": true })).unwrap();
            assert_eq!(posts(&page), [json!({ "command": { "id": 1, "name": "refresh" } })]);
            say(&page, &pane, json!({ "completed": 1, "error": error })).unwrap();
            let told = told(&page);
            assert!(matches!(told[0], SurfaceMessage::Cancel { id, .. } if id == pane.id), "{told:?}");
            match (error, told.get(1)) {
                (None, None) => {}
                (Some(why), Some(SurfaceMessage::Open(alert))) => {
                    assert!(matches!(&alert.body, SurfaceBody::Alert(alert) if alert.text.contains(why)));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn dc_o4g6m__a_pane_ends_with_its_add_in_and_with_its_workbook() {
        let page = page();
        let addin = page.load("Probe.zip", PROBE);
        let pane = open(&page, &addin, "Show Task Pane");
        page.ask(AddinCommand::Unload { id: addin.clone() }).unwrap();
        page.hosted.serve_addins();
        assert!(matches!(told(&page)[..], [SurfaceMessage::Cancel { reason: SurfaceEnd::ProviderUnloaded, .. }]));
        assert_eq!(say(&page, &pane, batch(1, "A1", 1)), Err(SurfaceFault::Unknown));

        page.ask(AddinCommand::Load { id: addin.clone(), approved: true }).unwrap();
        page.hosted.serve_addins();
        let pane = open(&page, &addin, "Show Task Pane");
        page.send(R::Open { name: "Next.xlsx".into() }, Some(calc_host::blank_package())).unwrap();
        assert!(told(&page).iter().any(|message| matches!(message, SurfaceMessage::Cancel { reason: SurfaceEnd::WorkbookReplaced, .. })));
        assert_eq!(say(&page, &pane, batch(1, "A1", 1)), Err(SurfaceFault::Unknown));
    }

    #[test]
    fn a_windows_xll_is_refused_before_anyone_approves_it() {
        let page = page();
        assert_eq!(page.list().way(AddinKind::Xll), Some(&AddinWay::Send));
        assert!(page.offer("Fast.xll", b"MZ".to_vec()).unwrap_err().contains("Windows program file"));
        assert!(page.list().addins.is_empty());
    }

    /// An engine whose one function answers only when the test says so.
    #[derive(Debug)]
    struct Later;

    thread_local! {
        static CALLS: RefCell<Vec<(u64, f64)>> = const { RefCell::new(Vec::new()) };
        static CANCELLED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        static SETTLED: RefCell<Vec<JsSettled>> = const { RefCell::new(Vec::new()) };
    }

    impl JsEngine for Later {
        fn load_module(&mut self, _: &str, _: &str) -> Result<(), JsHostError> {
            Ok(())
        }
        fn register_functions(&mut self, _: &FunctionsMetadata) -> Result<(), JsHostError> {
            Ok(())
        }
        fn invoke_sync(&mut self, _: &FunctionSpec, _: &[JsArgument], _: &JsInvocation) -> Result<CalcValue, JsHostError> {
            panic!("the page's engine waits for Promises");
        }
        fn waits_for_promises(&self) -> bool {
            true
        }
        fn invoke_async(&mut self, _: &FunctionSpec, args: &[JsArgument], _: &JsInvocation, request: u64) -> Result<JsStart, JsHostError> {
            let JsArgument::Value(value) = &args[0] else { panic!("one argument") };
            let number = value.as_number().unwrap();
            if number < 0. {
                return Ok(JsStart::Value(CalcValue::number(number)));
            }
            CALLS.with_borrow_mut(|calls| calls.push((request, number)));
            Ok(JsStart::Pending)
        }
        fn take_settled(&mut self) -> Vec<JsSettled> {
            SETTLED.take()
        }
        fn cancel(&mut self, request: u64) {
            CANCELLED.with_borrow_mut(|cancelled| cancelled.push(request));
        }
    }

    #[test]
    fn a_promise_is_calculated_when_it_settles() {
        const ONE: &str = r#"{"functions":[{"id":"WAIT","name":"WAIT","parameters":[{"name":"a"}],"result":{}}]}"#;
        let page = Page::open();
        page.hosted.run_worker_addins(|| Box::new(Later), |_| Err("no Worker here".into()));
        let id = page.load("Slow.zip", &zip(&[("Slow.js", ""), ("Slow.json", ONE)]));
        assert_eq!(page.state(0), AddinState::Loaded, "{:?}", page.list());
        let settle = |result| {
            let (request, _) = CALLS.with_borrow_mut(Vec::pop).expect("a call waits");
            SETTLED.with_borrow_mut(|settled| settled.push(JsSettled { request, result }));
            page.hosted.deliver_addin_results();
        };
        page.enter(1, "=SLOW.WAIT(4)");
        page.enter(2, "=A1+100");
        page.enter(3, "=SLOW.WAIT(-3)");
        assert_eq!([1, 2].map(|row| page.shown(row)), ["#BUSY!", "#BUSY!"]);
        assert_eq!(CALLS.with_borrow(|calls| calls.last().unwrap().1), 4.);
        CALLS.with_borrow_mut(|calls| drop(calls.drain(..calls.len() - 1)));
        settle(Ok(CalcValue::number(40.)));
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["40", "140", "-3"]);

        // A new argument: the old value stays until the new one is there.
        CANCELLED.take();
        page.enter(1, "=SLOW.WAIT(7)");
        assert_eq!([1, 2].map(|row| page.shown(row)), ["40", "140"]);
        // Changed again before it answered: the first call is cancelled, and its answer is never shown.
        let (late, _) = CALLS.with_borrow(|calls| *calls.last().unwrap());
        page.enter(1, "=SLOW.WAIT(8)");
        assert_eq!(CANCELLED.take(), [late]);
        SETTLED.with_borrow_mut(|settled| settled.push(JsSettled { request: late, result: Ok(CalcValue::number(70.)) }));
        page.hosted.deliver_addin_results();
        assert_eq!(page.shown(1), "40");
        settle(Ok(CalcValue::number(80.)));
        assert_eq!([1, 2].map(|row| page.shown(row)), ["80", "180"]);

        // A rejected Promise is #VALUE!, and unloading the add-in ends a call that waits.
        page.enter(1, "=SLOW.WAIT(9)");
        settle(Err(JsHostError::Execution("boom".into())));
        assert!(page.shown(1).contains("#VALUE!"), "{}", page.shown(1));
        page.enter(1, "=SLOW.WAIT(10)");
        page.ask(AddinCommand::Unload { id }).unwrap();
        page.hosted.serve_addins();
        assert!(page.shown(1).contains("#NAME?"), "{}", page.shown(1));
    }

    /// A page with `LIVE.TICKS(x)`, which streams. Excel's fixture gave 10x + 1, 10x + 2 and so on
    /// (async-mechanisms-excel.md, ww11 and ww12); here the test pushes each value.
    fn streaming() -> (Page, String) {
        const TICKS: &str = r#"{"functions":[{"id":"TICKS","name":"TICKS","parameters":[{"name":"a"}],"result":{},
            "options":{"stream":true}}]}"#;
        CALLS.take();
        CANCELLED.take();
        let page = Page::open();
        page.hosted.run_worker_addins(|| Box::new(Later), |_| Err("no Worker here".into()));
        let id = page.load("Live.zip", &zip(&[("Live.js", ""), ("Live.json", TICKS)]));
        assert_eq!(page.state(0), AddinState::Loaded, "{:?}", page.list());
        (page, id)
    }

    fn push(page: &Page, argument: f64, values: &[f64]) {
        let (request, _) = CALLS.with_borrow(|calls| *calls.iter().rfind(|call| call.1 == argument).expect("a stream runs"));
        for value in values {
            let result = Ok(CalcValue::number(*value));
            SETTLED.with_borrow_mut(|settled| settled.push(JsSettled { request, result }));
        }
        page.hosted.deliver_addin_results();
    }

    fn ended(page: &Page) -> Vec<f64> {
        page.hosted.tend_streams();
        let argument = |request| CALLS.with_borrow(|calls| calls.iter().find(|call| call.0 == request).unwrap().1);
        CANCELLED.take().into_iter().map(argument).collect()
    }

    #[test]
    fn a_streaming_function_shows_each_value_and_ends_with_its_last_formula() {
        let (page, id) = streaming();
        let shows = |expected: [&str; 3]| assert_eq!([1, 2, 3].map(|row| page.shown(row)), expected);
        // Cold: #BUSY!, also in the formula that reads it, until the first value.
        page.enter(1, "=LIVE.TICKS(4)");
        page.enter(2, "=A1+100");
        page.enter(3, "=7");
        shows(["#BUSY!", "#BUSY!", "7"]);
        assert!(ended(&page).is_empty(), "a formula waits for it");
        push(&page, 4., &[41.]);
        shows(["41", "141", "7"]);
        push(&page, 4., &[42.]);
        shows(["42", "142", "7"]);
        // Of several values since the last calculation only the last one shows.
        push(&page, 4., &[43., 44., 46.]);
        shows(["46", "146", "7"]);
        assert!(ended(&page).is_empty());

        // The same call in another cell shows the current value at once, and both go on.
        page.enter(3, "=LIVE.TICKS(4)");
        shows(["46", "146", "46"]);
        push(&page, 4., &[47.]);
        shows(["47", "147", "47"]);
        page.enter(1, "456");
        push(&page, 4., &[48.]);
        shows(["456", "556", "48"]);
        assert!(ended(&page).is_empty(), "A3 still reads it");

        // A new argument: the old value stays until the first new one, and the old call's next value does not show.
        page.enter(3, "=LIVE.TICKS(5)");
        shows(["456", "556", "48"]);
        push(&page, 4., &[49.]);
        shows(["456", "556", "48"]);
        push(&page, 5., &[51.]);
        shows(["456", "556", "51"]);
        assert_eq!(ended(&page), [4.]);
        assert_eq!(CALLS.with_borrow(|calls| calls.iter().map(|call| call.1).collect::<Vec<_>>()), [4., 5.]);

        // The last formula goes, and with it the call. A value that arrives late is for nobody.
        page.enter(3, "");
        assert_eq!(ended(&page), [5.]);
        push(&page, 5., &[52.]);
        page.enter(3, "=LIVE.TICKS(5)");
        assert_eq!(page.shown(3), "#BUSY!", "a new call, and no value from the old one");
        push(&page, 5., &[51.]);
        assert_eq!(page.shown(3), "51");
        page.ask(AddinCommand::Unload { id }).unwrap();
        page.hosted.serve_addins();
        assert!(page.shown(3).contains("#NAME?"), "{}", page.shown(3));
        page.hosted.tend_streams();
        assert!(page.hosted.office.borrow().streams.is_empty());
    }

    #[test]
    fn streams_go_on_while_another_function_waits() {
        let (page, _) = streaming();
        page.enter(1, "=LIVE.TICKS(1)");
        push(&page, 1., &[11.]);
        page.enter(2, "=LIVE.TICKS(2)");
        page.enter(3, "=LIVE.TICKS(1)+LIVE.TICKS(2)");
        for value in [12., 13., 14.] {
            push(&page, 1., &[value]);
            assert_eq!([1, 2].map(|row| page.shown(row)), [value.to_string(), "#BUSY!".into()]);
        }
        assert!(ended(&page).is_empty());
        push(&page, 2., &[21.]);
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["14", "21", "35"]);
        push(&page, 1., &[15.]);
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["15", "21", "36"]);
        assert_eq!(CALLS.with_borrow(Vec::len), 2, "nothing was called again");
    }

    #[test]
    fn a_stream_of_arrays_fills_and_leaves_cells() {
        let (page, _) = streaming();
        let push = |rows: &[f64]| {
            let (request, _) = CALLS.with_borrow(|calls| *calls.last().unwrap());
            let shape = calc_host::value::ArrayShape { rows: rows.len(), cols: 1 };
            let cells = rows.iter().copied().map(CalcValue::number).collect();
            let result = Ok(CalcValue::array(calc_host::value::CalcArray::new(shape, cells).unwrap()));
            SETTLED.with_borrow_mut(|settled| settled.push(JsSettled { request, result }));
            page.hosted.deliver_addin_results();
            page.shown(1);
            page.session(|session| {
                let sheet = session.host().sheets()[0].id();
                let cells = (1..=4).map(|row| CellKey::new(sheet, row, 1).unwrap()).collect();
                let shown = project(session.host(), &ProjectionRequest { cells }).unwrap();
                shown.cells().iter().map(|cell| match cell.value() {
                    ProjectedValue::Calculated { value, .. } => value.as_number(),
                    ProjectedValue::Empty => None,
                    other => panic!("{other:?}"),
                }).collect::<Vec<_>>()
            })
        };
        page.enter(1, "=LIVE.TICKS(3)");
        assert_eq!(push(&[1.]), [Some(1.), None, None, None]);
        assert_eq!(push(&[1., 2., 3.]), [Some(1.), Some(2.), Some(3.), None]);
        assert_eq!(push(&[10., 20.]), [Some(10.), Some(20.), None, None]);
    }

    #[test]
    fn in_manual_calculation_a_stream_waits_for_f9() {
        let (page, _) = streaming();
        let mode = |mode| page.send(R::Run(Operation::SetCalculation(mode)), None).unwrap();
        page.enter(1, "=LIVE.TICKS(10)");
        push(&page, 10., &[101.]);
        assert_eq!(page.shown(1), "101");
        mode(calc_skin::CalculationMode::Manual);
        push(&page, 10., &[102.]);
        push(&page, 10., &[103.]);
        assert!(ended(&page).is_empty());
        page.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
            let shown = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
            let ProjectedValue::Stale(held) = shown.cells()[0].value() else { panic!("{shown:?}") };
            assert_eq!(held.displayed_value(), Some(CalcValue::number(101.)));
            session.dispatch(SkinIntent::Recalculate);
        });
        assert_eq!(page.shown(1), "103");
        push(&page, 10., &[104.]);
        mode(calc_skin::CalculationMode::Automatic);
        assert_eq!(page.shown(1), "104");
    }

    #[test]
    fn calculating_everything_begins_each_stream_anew() {
        let (page, _) = streaming();
        page.enter(1, "=LIVE.TICKS(157)");
        page.enter(2, "=A1+100");
        page.enter(3, "=LIVE.TICKS(2)");
        push(&page, 157., &[1571., 1576.]);
        push(&page, 2., &[21.]);
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["1576", "1676", "21"]);
        page.send(R::Run(Operation::CalculateFull), None).unwrap();
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["#BUSY!"; 3]);
        assert_eq!(ended(&page), [157., 2.]);
        // One gives its second value before the other has its first.
        push(&page, 157., &[1571.]);
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["1571", "1671", "#BUSY!"]);
        push(&page, 157., &[1572.]);
        push(&page, 2., &[21.]);
        page.shown(3);
        page.hosted.tend_streams();
        assert_eq!([1, 2, 3].map(|row| page.shown(row)), ["1572", "1672", "21"]);
        assert_eq!(CALLS.with_borrow(Vec::len), 4, "each stream began once more");
        assert!(ended(&page).is_empty());
    }

    #[test]
    fn a_script_with_its_metadata_needs_no_manifest() {
        let page = page();
        let script = "CustomFunctions.associate('ADD', (a, b) => a + b)";
        page.load("Sums.zip", &zip(&[("Sums.js", script), ("Sums.json", METADATA)]));
        page.enter(1, "=Sums.ADD(2,3)");
        assert_eq!(page.shown(1), "5");
        // A second copy of the same functions is refused, and the first keeps working.
        page.load("Again.zip", &zip(&[("Sums.js", script), ("Sums.json", METADATA)]));
        let again = page.list().addins.remove(1);
        assert_eq!(again.state, AddinState::Failed);
        assert!(again.error.as_ref().unwrap().contains("same name"), "{again:?}");
        page.enter(2, "=Sums.ADD(4,5)");
        assert_eq!(page.shown(2), "9");
    }

    #[test]
    fn an_office_add_in_that_cannot_run_says_why() {
        let page = page();
        page.offer("Probe.zip", PROBE.to_vec()).unwrap();
        page.hosted.serve_addins();
        assert!(page.list().addins[0].error.as_ref().unwrap().contains("Macro security is Off"));
        let pane = r#"<OfficeApp><Id>1</Id><Version>1.0</Version><DisplayName DefaultValue="P"/><Hosts><Host Name="Workbook"/></Hosts>
            <DefaultSettings><SourceLocation DefaultValue="pane.html"/></DefaultSettings></OfficeApp>"#;
        for (name, file, reason) in [
            ("manifest.xml", b"<OfficeApp/>".to_vec(), "Choose the add-in's .zip"),
            ("Empty.zip", zip(&[("readme.txt", "")]), "needs the add-in's manifest"),
            ("Alone.zip", zip(&[("Sums.js", "")]), "Sums.json is not in the .zip"),
            ("Pane.zip", zip(&[("manifest.xml", pane)]), "pane.html is not in the .zip"),
            ("Nothing.zip", zip(&[("manifest.xml", &pane.replace("<SourceLocation DefaultValue=\"pane.html\"/>", ""))]), "no worksheet functions"),
            ("Throws.zip", zip(&[("Sums.js", "throw new Error('no licence')"), ("Sums.json", METADATA)]), "custom function registration"),
        ] {
            let id = page.load(name, &file);
            let failed = page.list().addins.into_iter().find(|addin| addin.id == id).unwrap();
            assert_eq!(failed.state, AddinState::Failed, "{name}");
            assert!(failed.error.as_ref().unwrap().contains(reason), "{name}: {failed:?}");
        }
    }

    #[test]
    fn a_web_address_in_the_manifest_is_a_file_of_the_zip() {
        let page = page();
        let manifest = r#"<OfficeApp xsi:type="ContentApp"><Id>1</Id><Version>1.0</Version><DisplayName DefaultValue="P"/>
            <Hosts><Host Name="Workbook"/></Hosts><DefaultSettings>
            <SourceLocation DefaultValue="https://example.com/site/app/parts/pane.html?at=1"/></DefaultSettings></OfficeApp>"#;
        for (name, file, commands) in [("A.zip", "App/parts/pane.html", 1), ("B.zip", "App/pane.html", 1), ("C.zip", "App/other.html", 0)] {
            page.load(name, &zip(&[("App/manifest.xml", manifest), (file, "<p>Here</p>")]));
            let addin = page.list().addins.pop().unwrap();
            assert_eq!(addin.features.commands.len(), commands, "{file}: {addin:?}");
            assert_eq!(addin.error.is_some(), commands == 0, "{file}: {addin:?}");
        }
    }

    #[test]
    fn the_manifest_names_files_beside_itself_only() {
        let page = page();
        let files = calc_doc::archive_files(PROBE.to_vec(), &Default::default()).unwrap();
        let (_, manifest) = files.into_iter().find(|(name, _)| name.ends_with("manifest.xml")).unwrap();
        let manifest = String::from_utf8(manifest).unwrap();
        for address in ["../Probe.js", "/Probe.js"] {
            let id = page.load("Probe.zip", &zip(&[("manifest.xml", &manifest.replace("\"Probe.js\"", &format!("\"{address}\"")))]));
            let failed = page.list().addins.remove(0);
            assert!(failed.error.as_ref().unwrap().contains("must name files in the .zip"), "{address}: {failed:?}");
            page.ask(AddinCommand::Remove { id }).unwrap();
            page.hosted.serve_addins();
        }
    }
}

/// The help page's table of which add-ins load in the browser is what the page offers.
#[test]
fn the_help_page_says_which_addins_load_in_the_browser() {
    let page = Page::open();
    page.hosted.run_worker_addins(|| unreachable!("nothing is loaded"), |_| Err("no Worker here".into()));
    let guide = std::str::from_utf8(include_bytes!("../../../docs/user/add-ins.md")).unwrap();
    let routes = page.list().routes;
    assert_eq!(routes.len(), 4);
    for route in routes {
        let loads = !matches!(route.way, AddinWay::Refused { .. });
        let says = calc_skin_host::guide_says_it_loads(guide, route.kind, "Browser");
        assert_eq!(says, Some(loads), "docs/user/add-ins.md, column Browser, {:?}", route.kind);
    }
}
