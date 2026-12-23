//! Add-ins loaded and unloaded from a browser page (dc-flud4): the requests a page sends, and real `.xlam` files.

use crate::{Hosted, build};
use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
use calc_host::value::CellKey;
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
            match page.cells()[0].value() {
                ProjectedValue::Calculated { value, .. } => {
                    value.as_number().map_or_else(|| format!("{value:?}"), |number| number.to_string())
                }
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
    assert!(page.shown(1).contains("Name"), "{}", page.shown(1));

    page.level(MacroSecurity::Guarded);
    page.offer("Tools.xlam", xlam(TWICE)).unwrap();
    assert_eq!(page.state(0), AddinState::Loading);
    assert!(page.hosted.serve_addins());
    let held = page.list().addins.remove(0);
    assert_eq!((held.state, held.label.as_str(), held.kind), (AddinState::Held, "Tools", AddinKind::Vba));
    assert!(held.approval.is_some() && held.features.functions.is_empty(), "nothing of it ran: {held:?}");
    assert!(page.shown(1).contains("Name"));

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
    assert!(page.shown(1).contains("Name") && page.shown(2).contains("Name"), "{} {}", page.shown(1), page.shown(2));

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
