//! dc-3uddm (UI_PLAN U3.02): a macro run from a page waits at its prompts and goes on once when each is answered,
//! while the page stays live and nothing else changes the workbook.
//! Native-only: loads a VBA project through the shared calc-doc fixture helpers.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::value::CellKey;
use calc_host::{DocumentEvent, WorkbookEventObserver, HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
mod vba_project;

const MACRO_FIXTURE: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

/// Counts each statement in column A: A1 before, A2 between and A3 after the prompts; B1 and B2 hold the answers.
const SOURCE: &str = "Private runs As Long
Private Sub Bump(ByVal cell As String)
 Range(cell).Value2 = Range(cell).Value2 + 1
End Sub
Public Sub Ask()
 Dim answer As Long, name As String
 Application.ScreenUpdating = False
 Application.EnableCancelKey = 0
 Bump \"A1\"
 answer = MsgBox(\"Go on with \" & Range(\"A1\").Value2 & \"?\", 3 + 32 + 256, \"Two prompts\")
 Range(\"B1\").Value = answer
 Bump \"A2\"
 name = InputBox(\"Name\", \"Who\", \"nobody\")
 Range(\"B2\").Value = \"[\" & name & \"]\"
 Range(\"B3\").Value = Application.EnableCancelKey
 Bump \"A3\"
End Sub
Public Sub Handled()
 On Error Resume Next
 Range(\"C1\").Value = MsgBox(\"One\")
 Range(\"C2\").Value = Err.Number
End Sub
Public Sub Typed()
 Dim answer As Variant, picked As Range
 Bump \"A1\"
 answer = Application.InputBox(\"How many?\", \"Count\", 3, Type:=1)
 Range(\"B1\").Value2 = TypeName(answer) & \" \" & answer
 answer = Application.InputBox(\"Name\")
 Range(\"B2\").Value2 = TypeName(answer) & \" \" & answer
 Set picked = Application.InputBox(\"Where?\", Default:=Range(\"A1:A2\"), Type:=8)
 Range(\"B3\").Value2 = picked.Address & \" \" & picked.Cells(1, 1).Value2
 answer = Application.InputBox(\"Table\", Type:=64 + 4)
 Range(\"C1\").Value2 = UBound(answer, 1) & \"x\" & UBound(answer, 2) & \" \" & answer(2, 1)
 answer = Application.InputBox(\"Last\", Type:=1 + 2)
 Range(\"C2\").Value2 = TypeName(answer) & \" \" & answer
 Bump \"A2\"
End Sub
Public Sub Page()
 Bump \"A1\"
 Range(\"C1\").Value2 = \"Hello World\"
 Columns(3).AutoFit
 Range(\"B1\").Value2 = Columns(3).ColumnWidth
 ActiveSheet.PrintOut
 Bump \"A2\"
 ActiveSheet.PrintPreview
 Bump \"A3\"
 ActiveSheet.PrintOut
 Range(\"B2\").Value2 = \"done\"
End Sub
Public Sub Nested()
 Range(\"D1\").Value = 1
End Sub
";

/// A handler of the event a write raises, with a prompt of its own.
const SHEET: &str = "Private Sub Worksheet_Change(ByVal Target As Range)
 If Target.Address = \"$D$1\" Then Range(\"D2\").Value = MsgBox(\"Nested\")
End Sub
";

/// Counts the prints the workbook is told of, and cancels the one after `let_through`.
#[derive(Default)]
struct Prints {
    told: Cell<u32>,
    let_through: u32,
}

impl WorkbookEventObserver for Prints {
    fn document_event(&self, _: &mut HostSession, event: &DocumentEvent, cancel: &mut bool) -> Result<(), String> {
        if matches!(event, DocumentEvent::BeforePrint) {
            self.told.set(self.told.get() + 1);
            *cancel |= self.told.get() > self.let_through;
        }
        Ok(())
    }
}

fn package(module: &str, sheet: &str, workbook: &str) -> Vec<u8> {
    vba_project::minimal_control(&vba_project::replace_sources(
        MACRO_FIXTURE,
        &[("Module1", module), ("PrivateModule", "Option Private Module\n"), ("Sheet1", sheet), ("ThisWorkbook", workbook)],
    ))
}

fn session() -> HostSession {
    HostSession::open_named(
        Arc::new(MemorySource::new(package(SOURCE, SHEET, ""))),
        &OpenPolicy::default(),
        HostOptions::default(),
        "Prompts.xlsm",
    )
    .unwrap()
}

const BUDGET: Budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 256 * 1024, millis: 1000 };

struct Bench {
    runtime: Rc<HostRuntime>,
    session: Rc<RefCell<HostSession>>,
    host: SkinHost,
    page: Connection,
    next: Cell<u64>,
}

fn connect(host: &SkinHost) -> Connection {
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    page
}

impl Bench {
    fn new() -> Self {
        let runtime = HostRuntime::new();
        let session = Rc::new(RefCell::new(session()));
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
        let page = connect(&host);
        let bench = Self { runtime, session, host, page, next: Cell::new(1) };
        bench.ask(WorkbookRequest::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded))).unwrap();
        bench
    }
    /// A page whose operator lets the workbook's own code run, with a workbook the page opened.
    fn trusted(module: &str, sheet: &str, workbook: &str) -> Self {
        Self::opened(module, sheet, workbook, HostRuntime::new())
    }
    /// [`Self::trusted`], where the application has a clock.
    fn timed(module: &str, clock: fn() -> Option<f64>) -> Self {
        Self::timed_with_sheet(module, "", clock)
    }
    fn timed_with_sheet(module: &str, sheet: &str, clock: fn() -> Option<f64>) -> Self {
        let runtime = HostRuntime::new();
        runtime.set_scheduled_macro_clock(clock);
        Self::opened(module, sheet, "", runtime)
    }
    fn opened(module: &str, sheet: &str, workbook: &str, runtime: Rc<HostRuntime>) -> Self {
        Self::carried(calc_skin_host::MacroCarrier::Page, module, sheet, workbook, runtime)
    }
    fn carried(
        carrier: calc_skin_host::MacroCarrier,
        module: &str,
        sheet: &str,
        workbook: &str,
        runtime: Rc<HostRuntime>,
    ) -> Self {
        Self::with_file(carrier, package(module, sheet, workbook), runtime)
    }
    fn with_file(carrier: calc_skin_host::MacroCarrier, file: Vec<u8>, runtime: Rc<HostRuntime>) -> Self {
        Self::at_level(MacroSecurity::Guarded, carrier, file, runtime)
    }
    fn at_level(level: MacroSecurity, carrier: calc_skin_host::MacroCarrier, file: Vec<u8>, runtime: Rc<HostRuntime>) -> Self {
        Self::under(MacroPolicy::pinned_for_serve(level), carrier, file, runtime)
    }
    fn under(policy: MacroPolicy, carrier: calc_skin_host::MacroCarrier, file: Vec<u8>, runtime: Rc<HostRuntime>) -> Self {
        let blank = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { locale: Some(calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs)), ..Default::default() },
        ).unwrap();
        let session = Rc::new(RefCell::new(blank));
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
        host.start_file_macros(carrier, policy, calc_skin_host::FileOrigin::Unknown).unwrap();
        let page = connect(&host);
        let bench = Self { runtime, session, host, page, next: Cell::new(1) };
        let request = Message::WorkbookRequest(WorkbookRequest::Open { name: "Events.xlsm".into() });
        let reply = bench.page.handle(Packet { envelope: Envelope::new(1, request), bytes: Some(file) });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))), "{reply:?}");
        bench
    }
    fn enter(&self, row: u32, column: u32, text: &str) -> Result<WorkbookReply, Refusal> {
        let (stamp, Sheet(slot, generation)) = (self.session.borrow().host().skin_stamp(), self.sheet());
        self.next.set(self.next.get() + 1);
        self.ask(WorkbookRequest::Commit(Batch {
            id: self.next.get().to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: vec![Change::Model(ModelChange::Enter { at: Key(slot, generation, row, column), text: text.into(), over: false })],
        }))
    }
    /// Calculate to the end, as a carrier's loop does.
    fn settle(&self) {
        while self.host.advance() {}
    }
    /// Answer the one open message box, whose text is `text`.
    fn press(&self, text: &str, button: i32) {
        let prompt = self.prompt();
        assert!(matches!(&prompt.body, SurfaceBody::Prompt(Prompt::MsgBox { text: shown, .. }) if shown == text), "{prompt:?}");
        self.answer(&prompt, SurfaceAnswer::Button(button)).unwrap();
        self.settle();
    }
    fn column(&self, column: u32) -> Vec<String> {
        (1..=8).map(|row| self.cell(row, column)).take_while(|shown| !shown.is_empty()).collect()
    }
    fn failures(&self) -> Vec<String> {
        self.session.borrow().workbook_event_failures().failures.into_iter().map(|failure| failure.reason).collect()
    }
    fn send(&self, request: WorkbookRequest) -> (u64, Option<Message>) {
        let number = self.next.replace(self.next.get() + 1);
        let packet = Packet { envelope: Envelope::new(number, Message::WorkbookRequest(request)), bytes: None };
        (number, self.page.handle_later(packet).map(|reply| reply.envelope.message))
    }
    fn ask(&self, request: WorkbookRequest) -> Result<WorkbookReply, Refusal> {
        match self.send(request).1.expect("an immediate reply") {
            Message::WorkbookReply(reply) => Ok(reply),
            Message::Failure(reason) => Err(reason),
            other => panic!("{other:?}"),
        }
    }
    fn start(&self, procedure: &str) -> (u64, Option<Message>) {
        let procedure = Some(format!("Module1.{procedure}"));
        let WorkbookReply::MacroReview(review) = self.ask(WorkbookRequest::ReviewMacro { procedure }).unwrap() else {
            panic!("no review")
        };
        self.send(WorkbookRequest::Run(Operation::RunMacro { approval: review.approval.unwrap() }))
    }
    /// Runs a macro that waits for nothing.
    fn runs(&self, procedure: &str) {
        match self.start(procedure).1 {
            Some(Message::WorkbookReply(WorkbookReply::MacroRun(run))) => assert_eq!(run.error, None, "{procedure}"),
            other => panic!("{procedure}: {other:?}"),
        }
        self.settle();
    }
    fn packets(&self) -> Vec<(u64, Message)> {
        let packets = self.page.next_packets().unwrap();
        packets.into_iter().map(|packet| (packet.envelope.request, packet.envelope.message)).collect()
    }
    /// The one prompt the page is sent now.
    fn prompt(&self) -> SurfaceRequest {
        let mut prompts = self.packets().into_iter().filter_map(|(_, message)| match message {
            Message::Surface(SurfaceMessage::Open(request)) => Some(request),
            _ => None,
        });
        let prompt = prompts.next().expect("a prompt");
        assert!(prompts.next().is_none());
        prompt
    }
    fn answer(&self, prompt: &SurfaceRequest, answer: SurfaceAnswer) -> Result<WorkbookReply, Refusal> {
        let SurfaceRequest { id, incarnation, revision, .. } = *prompt;
        self.ask(WorkbookRequest::AnswerSurface { id, incarnation, revision, answer })
    }
    /// The late reply to request `number`, and the run it reports.
    fn finished(&self, number: u64) -> Result<MacroRun, Refusal> {
        let mut replies = self.packets().into_iter().filter(|(request, _)| *request == number);
        let reply = replies.next().expect("the reply to the run");
        assert!(replies.next().is_none(), "one reply");
        match reply.1 {
            Message::WorkbookReply(WorkbookReply::MacroRun(run)) => Ok(run),
            Message::Failure(reason) => Err(reason),
            other => panic!("{other:?}"),
        }
    }
    fn sheet(&self) -> Sheet {
        Sheet::of(self.session.borrow().host().sheets()[0].id())
    }
    fn cell(&self, row: u32, column: u32) -> String {
        let Sheet(slot, generation) = self.sheet();
        let at = Key(slot, generation, row, column);
        let query = query::Cells { interest: Interest::Area(Area(at, at)) };
        let answer = query::Cells::decode(WorkbookPort::ask(&self.page, query.request(), BUDGET).unwrap()).unwrap();
        answer.body.cells.first().map(|cell| cell.shown.value.display()).unwrap_or_default()
    }
    fn cells(&self) -> [String; 6] {
        [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (3, 2)].map(|(row, column)| self.cell(row, column))
    }
    fn form_controls(&self) -> Vec<FormControlObject> {
        let query = query::Objects { sheet: self.sheet() };
        query::Objects::decode(WorkbookPort::ask(&self.page, query.request(), BUDGET).unwrap()).unwrap().body.controls
    }
    /// What the Forms control `name` shows: its mark, its chosen item and its value.
    fn form_control(&self, name: &str) -> String {
        let control = self.form_controls().into_iter().find(|control| control.name == name).expect("the control");
        format!("{} {:?} {}", control.checked, control.selected, control.value)
    }
    fn use_object(&self, name: &str, how: ObjectUse) -> Result<WorkbookReply, Refusal> {
        let object = self.form_controls().into_iter().find(|control| control.name == name).expect("the control").id;
        let workbook = self.session.borrow().host().skin_stamp().workbook;
        let reply = self.ask(WorkbookRequest::Run(Operation::UseObject { workbook, sheet: self.sheet(), object, how }));
        self.settle();
        reply
    }
    fn summary(&self) -> Result<WorkbookReply, Refusal> {
        self.ask(WorkbookRequest::Ask { query: WorkbookQuery::Summary, budget: BUDGET })
    }
    /// Take the last macro back as one step.
    fn restore(&self) {
        let (workbook, entry) = {
            let session = self.session.borrow();
            (session.host().skin_stamp().workbook, session.skin_entry_for_restore(false).expect("a step").id)
        };
        self.ask(WorkbookRequest::Run(Operation::RestoreCheckpoint { workbook, entry })).unwrap();
    }
}

/// `Range.AutoFit` takes the page's measured sizes and printing waits for the page. Each statement and each event runs
/// once.
#[test]
fn a_macro_waits_while_the_page_measures_and_prints() {
    let bench = Bench::new();
    let prints = Rc::new(Prints { let_through: 2, ..Prints::default() });
    let _observing = bench.session.borrow_mut().add_workbook_event_observer(prints.clone());
    let (run, reply) = bench.start("Page");
    assert!(reply.is_none(), "{reply:?}");
    let fit = bench.prompt();
    let SurfaceBody::Service(Service::FitContents { area, rows: false, .. }) = fit.body else { panic!("{fit:?}") };
    assert_eq!((area.0.3, area.1.3), (3, 3));
    // The page reads what it measures while the macro waits.
    let contents = query::AutoFitContentsFor { area, rows: false, bands: Vec::new() };
    let contents = query::AutoFitContentsFor::decode(WorkbookPort::ask(&bench.page, contents.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(contents.body.samples.iter().map(|sample| (sample.band, sample.text.as_str())).collect::<Vec<_>>(), [(3, "Hello World")]);
    let fitted = |band, size| SurfaceAnswer::Service(ServiceOutcome::Fitted { sizes: vec![(band, size)] });
    let elsewhere = bench.answer(&fit, fitted(4, 10.0));
    assert!(matches!(elsewhere, Err(Refusal::SurfaceRefused { why: SurfaceFault::WrongType, .. })), "{elsewhere:?}");
    bench.answer(&fit, fitted(3, 10.0)).unwrap();
    let print = bench.prompt();
    assert!(matches!(print.body, SurfaceBody::Service(Service::PrintSheet { preview: false, sheet, .. }) if sheet == bench.sheet()));
    assert_eq!(bench.cells(), ["1", "", "", "10", "", ""]);
    bench.answer(&print, SurfaceAnswer::Service(ServiceOutcome::Printed { pages: 1 })).unwrap();
    let preview = bench.prompt();
    assert!(matches!(preview.body, SurfaceBody::Service(Service::PrintSheet { preview: true, .. })));
    bench.answer(&preview, SurfaceAnswer::Service(ServiceOutcome::Cancelled)).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    // The workbook cancelled the third print, so the page was not asked.
    assert_eq!(bench.cells(), ["1", "1", "1", "10", "done", ""]);
    assert_eq!(prints.told.get(), 3);
}

/// The sheets of a workbook print as one job, those with nothing on them left out, in the order of their tabs.
#[test]
fn a_macro_prints_several_sheets_and_some_pages_as_one_job() {
    let bench = Bench::trusted("Public Sub PrintAll()
 Range(\"A1\").Value = 1
 Sheets.Add After:=Sheets(1)
 Sheets.Add After:=Sheets(2)
 Range(\"A1\").Value = 1
 ActiveWorkbook.PrintOut
 Sheets(1).PrintOut 2, 3
 Sheets(Array(3, 1)).PrintPreview
 Sheets(1).PrintOut Copies:=1, Collate:=True
 Sheets(1).PrintOut 1, 1, 3
 Range(\"A2\").Value = 2
End Sub
", "", "");
    let (run, reply) = bench.start("PrintAll");
    assert!(reply.is_none(), "{reply:?}");
    let asked = |done: ServiceOutcome| {
        let request = bench.prompt();
        let SurfaceBody::Service(service) = request.body.clone() else { panic!("{request:?}") };
        bench.answer(&request, SurfaceAnswer::Service(done)).unwrap();
        service
    };
    let Service::PrintSheets { sheets: all, from: None, to: None, copies: 1, preview: false, .. } = asked(ServiceOutcome::Printed { pages: 2 }) else { panic!() };
    assert_eq!((all.len(), all[0]), (2, bench.sheet()));
    let some = asked(ServiceOutcome::Printed { pages: 2 });
    assert!(matches!(&some, Service::PrintSheets { sheets, from: Some(2), to: Some(3), preview: false, .. } if sheets[..] == all[..1]), "{some:?}");
    let shown = asked(ServiceOutcome::Previewed { pages: 2 });
    assert!(matches!(&shown, Service::PrintSheets { sheets, preview: true, .. } if *sheets == all), "{shown:?}");
    assert!(matches!(asked(ServiceOutcome::Cancelled), Service::PrintSheet { sheet, preview: false, .. } if sheet == all[0]));
    let thrice = asked(ServiceOutcome::Printed { pages: 3 });
    assert!(matches!(thrice, Service::PrintSheets { from: Some(1), to: Some(1), copies: 3, .. }), "{thrice:?}");
    assert_eq!(bench.finished(run).unwrap().error, None);
}

/// `Application.InputBox` returns what its `Type` asks for, read on the host; an entry of another kind leaves it open.
#[test]
fn application_input_box_takes_the_kinds_of_its_type() {
    let bench = Bench::new();
    let (run, reply) = bench.start("Typed");
    assert!(reply.is_none(), "{reply:?}");
    let entry = |text: &str| SurfaceAnswer::Value(PromptValue::Entry(text.into()));
    let wrong = |prompt: &SurfaceRequest, text: &str| {
        let refused = bench.answer(prompt, entry(text));
        assert!(matches!(refused, Err(Refusal::SurfaceRefused { why: SurfaceFault::Entry { silent: false, .. }, .. })), "{text}: {refused:?}");
    };
    let count = bench.prompt();
    assert_eq!(count.body, SurfaceBody::Prompt(Prompt::ApplicationInput {
        title: Some("Count".into()),
        prompt: "How many?".into(),
        default: Some(PromptValue::Text("3".into())),
        position: None,
        help: None,
        type_mask: 1,
    }));
    wrong(&count, "many");
    bench.answer(&count, entry("=A1+11")).unwrap();
    bench.answer(&bench.prompt(), entry("12")).unwrap();
    let place = bench.prompt();
    assert!(matches!(&place.body, SurfaceBody::Prompt(Prompt::ApplicationInput { default: Some(PromptValue::Text(text)), type_mask: 8, .. })
        if text.ends_with("!$A$1:$A$2")), "{place:?}");
    wrong(&place, "12");
    wrong(&place, "nowhere");
    bench.answer(&place, entry("=$A$1:$B$2")).unwrap();
    let table = bench.prompt();
    wrong(&table, "text");
    bench.answer(&table, entry("={1,2;3,4}")).unwrap();
    bench.answer(&bench.prompt(), SurfaceAnswer::Cancelled).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cells(), ["1", "1", "", "Double 12", "String 12", "$A$1:$B$2 1"]);
    assert_eq!((bench.cell(1, 3), bench.cell(2, 3)), ("2x2 3".into(), "Boolean False".into()));
}

/// What Excel 16.0.20625 returned for these entries with C5 of sheet One selected and 5 in A1 (dc-6jmhe).
#[test]
fn application_input_box_returns_what_excel_does() {
    use EntryFault as F;
    let bench = Bench::trusted("Public Sub Kind()
 Dim got As Variant, shown As String, rows As Long
 Application.DisplayAlerts = Range(\"H2\").Value2 <> \"quiet\"
 If Range(\"H1\").Value2 = 8 Then
  Set got = Application.InputBox(\"?\", Type:=8)
  shown = \"Range \" & got.Worksheet.Name & got.Address
 Else
  got = Application.InputBox(\"?\", Type:=Range(\"H1\").Value2)
  shown = TypeName(got)
  If IsArray(got) Then
   shown = shown & \" \" & UBound(got)
   On Error Resume Next
   shown = shown & \"x\" & UBound(got, 2)
   shown = shown & \" \" & TypeName(got(1, 1)) & \" \" & TypeName(got(2, 1))
   On Error GoTo 0
  ElseIf IsError(got) Then
   shown = shown & \" \" & CStr(got)
  Else
   shown = shown & \" \" & got
  End If
 End If
 Range(\"H3\").Value2 = \"[\" & shown & \"]\"
End Sub
", "", "");
    bench.enter(1, 1, "5").unwrap();
    let five = CellKey::new(bench.sheet().id(), 5, 3).unwrap();
    bench.session.borrow_mut().dispatch(calc_host::SkinIntent::Select(calc_host::Selection::cell(five)));
    let entry = |text: &str| SurfaceAnswer::Value(PromptValue::Entry(text.into()));
    let ask = |kind: u16| {
        bench.enter(1, 8, &kind.to_string()).unwrap();
        let (run, reply) = bench.start("Kind");
        assert!(reply.is_none(), "{kind}: {reply:?}");
        run
    };
    for (kind, text, returned) in [
        (3, "12", "Double 12"), (3, "\"12\"", "String \"12\""), (3, "abc", "String abc"), (3, "=1+2", "Double 3"),
        (3, "TRUE", "Double 1"), (3, "50%", "Double 0.5"), (3, "25 Dec 2026", "Double 46381"), (3, "25/12/2026", "String 25/12/2026"), (3, "=$B$2", "Double 0"),
        (2, "12", "String 12"), (2, "=1+2", "String 3"), (2, "=\"a\"&\"b\"", "String ab"), (2, "abc", "String abc"),
        (2, "\"12\"", "String \"12\""), (2, "", "String "), (2, "=$B$2", "String "),
        (2, "#N/A", "String #N/A"), (2, "={1,2;3,4}", "String 1"), (2, "=A1:A2", "String 5"),
        (0, "=A1+1", "String =R[-4]C[-2]+1"), (0, "=C5+1", "String =RC+1"), (0, "12", "String =12"),
        (0, "TRUE", "String =TRUE"), (0, "abc", "String =\"abc\""), (0, "=$B$2", "String =R2C2"),
        (0, "25 Dec 2026", "String =46381"), (0, "12%", "String =0.12"), (0, "25/12/2026", "String =\"25/12/2026\""),
        (1, "=A1", "Double 5"), (1, "=A1+1", "Double 6"), (1, "TRUE", "Double 1"), (1, "1e3", "Double 1000"), (1, "=$B$2", "Double 0"),
        (1, "25 Dec 2026", "Double 46381"), (1, "2026/12/25", "Double 46381"), (1, "1:30", "Double 0.0625"), (1, "12%", "Double 0.12"),
        (4, "TRUE", "Boolean True"), (4, "true", "Boolean True"), (4, "1", "Boolean True"), (4, "=1=1", "Boolean True"),
        (4, "0", "Boolean False"), (4, "=$B$2", "Boolean False"),
        (16, "#N/A", "Error Error 2042"), (16, "=NA()", "Error Error 2042"), (16, "abc", "Error Error 2015"), (16, "=$B$2", "Error Error 2015"),
        (20, "abc", "Error Error 2015"), (24, "abc", "Error Error 2015"),
        (64, "={1,2;3,4}", "Variant() 2x2 Double Double"), (64, "12", "Variant() 1"), (64, "=A1:B2", "Variant() 2x2 Double Empty"),
        (64, "A1:A2", "Variant() 2x1 Double Empty"), (64, "=$B$2", "Empty "),
        (64, "=A1", "Variant() 1"), (64, "={7}", "Variant() 1"),
        (8, "B2", "Range Cases$B$2"), (8, "=B2", "Range Cases$B$2"), (8, "Cases!B2:C3", "Range Cases$B$2:$C$3"),
    ] {
        let run = ask(kind);
        let taken = bench.answer(&bench.prompt(), entry(text));
        assert!(taken.is_ok(), "{kind} {text}: {taken:?}");
        assert_eq!(bench.finished(run).unwrap().error, None, "{kind} {text}");
        assert_eq!(bench.cell(3, 8), format!("[{returned}]"), "{kind} {text}");
    }
    for (kind, text, why) in [
        (1, "abc", F::Number), (4, "abc", F::Logical), (64, "abc", F::Array), (8, "12", F::Reference),
        (0, "=1+", F::Incomplete), (2, "=1+", F::Incomplete), (1, "", F::Formula), (8, "", F::Formula),
        (1, "25/12/2026", F::Number), (1, "=1/0", F::Number), (1, "=\"x\"", F::Number), (2, "=1/0", F::Text),
        (5, "abc", F::Number), (9, "abc", F::Number), (65, "abc", F::Number), (12, "abc", F::Logical), (72, "abc", F::Reference),
    ] {
        for silent in [false, true] {
            bench.enter(2, 8, if silent { "quiet" } else { "told" }).unwrap();
            ask(kind);
            let prompt = bench.prompt();
            assert_eq!(bench.answer(&prompt, entry(text)),
                Err(Refusal::SurfaceRefused { id: prompt.id, why: SurfaceFault::Entry { why, silent } }), "{kind} {text}");
            assert!(bench.host.end_surface(prompt.id, SurfaceEnd::Cancelled));
        }
    }
}

#[test]
fn a_macro_goes_on_once_from_each_of_two_prompts() {
    let bench = Bench::new();
    let (run, reply) = bench.start("Ask");
    assert!(reply.is_none(), "{reply:?}");
    let first = bench.prompt();
    assert!(first.modal);
    assert_eq!(first.owner, SurfaceOwner::Macro { procedure: "Module1.Ask".into() });
    assert_eq!(first.body, SurfaceBody::Prompt(Prompt::MsgBox {
        title: Some("Two prompts".into()),
        text: "Go on with 1?".into(),
        buttons: MsgBoxButtons::YesNoCancel,
        icon: Some(MsgBoxIcon::Question),
        default_button: 2,
        help: None,
    }));
    assert_eq!(bench.cells(), ["1", "", "", "", "", ""]);

    // A wrong or a second answer runs nothing.
    assert!(matches!(bench.answer(&first, SurfaceAnswer::Button(1)), Err(Refusal::SurfaceRefused { why: SurfaceFault::WrongType, .. })));
    assert_eq!(bench.answer(&first, SurfaceAnswer::Button(7)), Ok(WorkbookReply::Accepted));
    assert!(bench.answer(&first, SurfaceAnswer::Button(7)).is_err());
    let second = bench.prompt();
    assert_eq!(second.body, SurfaceBody::Prompt(Prompt::InputBox {
        title: Some("Who".into()), prompt: "Name".into(), default: "nobody".into(), position: None, help: None,
    }));
    assert_eq!(bench.cells(), ["1", "1", "", "7", "", ""]);
    bench.answer(&second, SurfaceAnswer::Value(PromptValue::Text("Ada".into()))).unwrap();
    let done = bench.finished(run).unwrap();
    assert_eq!((done.error, done.procedure.as_str()), (None, "Module1.Ask"));
    // EnableCancelKey holds from slice to slice, and ScreenUpdating is back on at the end.
    assert_eq!(bench.cells(), ["1", "1", "1", "7", "[Ada]", "0"]);
    assert!(bench.session.borrow().screen_updating());
    assert!(bench.host.open_surfaces().is_empty() && !bench.runtime.macro_waits());

    // The whole run is one step.
    bench.restore();
    assert_eq!(bench.cells(), ["", "", "", "", "", ""]);
    assert!(bench.session.borrow().skin_history().0.is_empty());
}

#[test]
fn the_page_reads_but_nothing_changes_the_workbook_while_a_macro_waits() {
    let bench = Bench::new();
    let other_book = {
        let session = Rc::new(RefCell::new(session()));
        let issued = bench.runtime.adopt(session);
        SkinHost::attach(bench.runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap()
    };
    let elsewhere = connect(&other_book);
    let agent = connect(&bench.host);
    let before = bench.summary().unwrap();
    let WorkbookReply::Answer(Answer { .. }) = before else { panic!("{before:?}") };
    let (run, reply) = bench.start("Ask");
    assert!(reply.is_none());
    let prompt = bench.prompt();

    assert!(bench.summary().is_ok(), "the page still reads");
    let sheet = bench.sheet();
    assert!(bench.ask(WorkbookRequest::AskScroll { sheet }).is_ok());
    assert!(bench.ask(WorkbookRequest::ReportScroll { sheet, row: 9, column: 2, client_seq: 1, workbook: None }).is_ok());
    let waiting = |refused: Refusal| matches!(&refused, Refusal::Excel { reason } if reason.contains("waiting for an answer"));
    assert!(waiting(bench.ask(WorkbookRequest::Run(Operation::Undo)).unwrap_err()));
    for operation in [Operation::CalculateFull, Operation::SetMacroSecurity(MacroSecurity::Off)] {
        assert!(waiting(bench.ask(WorkbookRequest::Run(operation)).unwrap_err()));
    }
    assert!(waiting(bench.ask(WorkbookRequest::ReviewMacro { procedure: None }).unwrap_err()));
    // The application is modal: its other connections and its other workbooks wait too.
    for page in [&agent, &elsewhere] {
        let request = WorkbookRequest::Run(Operation::CalculateFull);
        let reply = page.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes: None });
        let Message::Failure(reason) = reply.envelope.message else { panic!("{reply:?}") };
        assert!(waiting(reason));
    }
    // An answer from another connection is not the macro's.
    let SurfaceRequest { id, incarnation, revision, .. } = prompt;
    let request = WorkbookRequest::AnswerSurface { id, incarnation, revision, answer: SurfaceAnswer::Button(6) };
    let reply = agent.handle(Packet { envelope: Envelope::new(2, Message::WorkbookRequest(request)), bytes: None });
    assert!(matches!(reply.envelope.message, Message::Failure(Refusal::SurfaceRefused { why: SurfaceFault::Foreign, .. })));
    assert_eq!(bench.cells(), ["1", "", "", "", "", ""]);

    bench.answer(&prompt, SurfaceAnswer::Button(2)).unwrap();
    let second = bench.prompt();
    bench.answer(&second, SurfaceAnswer::Cancelled).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cells(), ["1", "1", "1", "2", "[]", "0"]);
    assert!(bench.ask(WorkbookRequest::Run(Operation::CalculateFull)).is_ok());
}

#[test]
fn a_page_that_leaves_ends_the_run_where_it_waits() {
    // The page's client reloads: it says Hello again on the same connection.
    let mut bench = Bench::new();
    let (run, _) = bench.start("Ask");
    bench.prompt();
    bench.page.welcome().unwrap();
    assert!(!bench.runtime.macro_waits());
    assert!(bench.packets().iter().all(|(request, _)| *request != run), "the new client did not ask for the run");
    assert_eq!(bench.cells(), ["1", "", "", "", "", ""]);

    // The macro runs again from its start, on what the first run left.
    let (_, reply) = bench.start("Ask");
    assert!(reply.is_none());
    bench.prompt();
    // The connection goes.
    let next = connect(&bench.host);
    drop(std::mem::replace(&mut bench.page, next));
    assert!(!bench.runtime.macro_waits() && bench.host.open_surfaces().is_empty());
    assert_eq!(bench.cells(), ["2", "", "", "", "", ""]);
    bench.restore();
    assert_eq!(bench.cells(), ["1", "", "", "", "", ""]);

    // The host withdraws the prompt: the page is still there and is told.
    let (run, _) = bench.start("Ask");
    let prompt = bench.prompt();
    assert!(bench.host.end_surface(prompt.id, SurfaceEnd::Cancelled));
    assert!(matches!(bench.finished(run), Err(Refusal::Excel { .. })));
    assert!(!bench.runtime.macro_waits());
}

#[test]
fn on_error_does_not_see_the_wait_and_a_view_that_cannot_show_a_prompt_fails_the_call() {
    let bench = Bench::new();
    let (run, _) = bench.start("Handled");
    let prompt = bench.prompt();
    bench.answer(&prompt, SurfaceAnswer::Button(1)).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!([bench.cell(1, 3), bench.cell(2, 3)], ["1", "0"]);

    let (run, _) = bench.start("Handled");
    let prompt = bench.prompt();
    bench.answer(&prompt, SurfaceAnswer::Refused(Refusal::PolicyRefused)).unwrap();
    let error = bench.finished(run).unwrap().error;
    assert!(matches!(error, Some(Refusal::NotAvailableHere { capability: Capability::Vba, .. })), "{error:?}");
}

/// The typed refusals: a carrier that replies at once, and a prompt inside an event the macro raised.
#[test]
fn a_prompt_that_cannot_wait_is_refused() {
    let bench = Bench::new();
    let WorkbookReply::MacroReview(review) =
        bench.ask(WorkbookRequest::ReviewMacro { procedure: Some("Module1.Ask".into()) }).unwrap() else { panic!() };
    let request = WorkbookRequest::Run(Operation::RunMacro { approval: review.approval.unwrap() });
    let reply = bench.page.handle(Packet { envelope: Envelope::new(90, Message::WorkbookRequest(request)), bytes: None });
    let Message::WorkbookReply(WorkbookReply::MacroRun(run)) = reply.envelope.message else { panic!("{reply:?}") };
    assert!(run.error.is_some());
    assert_eq!(bench.cells(), ["1", "", "", "", "", ""]);
    assert!(!bench.runtime.macro_waits() && bench.host.open_surfaces().is_empty());
}

/// Column D is a log. A write in column A raises the handler, which asks, writes column B (raising itself once more)
/// and asks again there.
const LOG: &str = "Public Sub Note(ByVal text As String)
 Dim row As Long
 row = 1
 Do While Cells(row, 4).Value2 <> \"\"
  row = row + 1
 Loop
 Application.EnableEvents = False
 Cells(row, 4).Value2 = text
 Application.EnableEvents = True
End Sub
Public Sub Write2()
 On Error GoTo Failed
 Note \"start\"
 Range(\"A1\") = 5
 Note \"between\"
 Range(\"A2\").Value = 6
 Note \"end\"
 Exit Sub
Failed:
 Note \"failed\"
End Sub
";
const ASKS: &str = "Private Sub Worksheet_Change(ByVal Target As Range)
 If Target.Column = 4 Then Exit Sub
 Note Target.Address(False, False) & \" is \" & Target.Value2 & \" \" & MsgBox(\"Change \" & Target.Address(False, False), 4)
 If Target.Column = 1 Then
  Target.Offset(0, 1).Value2 = Target.Value2 * 2
  Note \"done \" & Target.Address(False, False)
 End If
End Sub
";
const BOOK: &str = "Private Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)
 If Target.Column <> 4 Then Note \"book \" & Target.Address(False, False)
End Sub
";

/// The macro, the handler of its write and the handler of that handler's write each go on once, in Excel's order.
#[test]
fn a_prompt_in_an_event_a_macro_raised_waits() {
    let bench = Bench::trusted(LOG, ASKS, BOOK);
    let (run, reply) = bench.start("Write2");
    assert!(reply.is_none(), "{reply:?}");
    bench.press("Change A1", 6);
    // The page can look, and sees what is done so far.
    assert_eq!(bench.column(4), ["start", "A1 is 5 6"]);
    bench.press("Change B1", 7);
    let first = ["start", "A1 is 5 6", "B1 is 10 7", "book B1", "done A1", "book A1", "between"];
    assert_eq!(bench.column(4), first);
    bench.press("Change A2", 7);
    bench.press("Change B2", 7);
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cell(13, 4), "end");
    assert_eq!((bench.cell(1, 2), bench.cell(2, 2)), ("10".into(), "12".into()));
    assert!(bench.failures().is_empty(), "{:?}", bench.failures());
    assert!(!bench.runtime.macro_waits() && !bench.session.borrow().events_wait());
    // The whole run is one step.
    bench.restore();
    assert!(bench.column(4).is_empty());
}

/// A page's own edit: it is done and answered, and its handler goes on when the prompt is.
#[test]
fn a_prompt_in_the_handler_of_an_edit_waits() {
    let bench = Bench::trusted(LOG, ASKS, BOOK);
    bench.enter(3, 1, "4").unwrap();
    bench.settle();
    assert!(bench.runtime.macro_waits());
    assert_eq!(bench.cell(3, 1), "4");
    assert!(bench.enter(4, 1, "1").is_err(), "Excel is modal at a message box");
    let prompt = bench.prompt();
    assert_eq!(prompt.owner, SurfaceOwner::Macro { procedure: "Change".into() });
    bench.answer(&prompt, SurfaceAnswer::Button(6)).unwrap();
    bench.press("Change B3", 6);
    assert_eq!(bench.column(4), ["A3 is 4 6", "B3 is 8 6", "book B3", "done A3", "book A3"]);
    assert!(bench.failures().is_empty(), "{:?}", bench.failures());
    assert!(!bench.runtime.macro_waits());
    bench.enter(4, 1, "1").unwrap();
    bench.settle();
    bench.press("Change A4", 6);
    // The page goes while a handler waits: nothing more of it runs, and the workbook is usable.
    let next = bench.prompt();
    assert!(bench.host.end_surface(next.id, SurfaceEnd::Cancelled));
    assert!(!bench.runtime.macro_waits() && !bench.session.borrow().events_wait());
    assert_eq!(bench.column(4).last().unwrap(), "A4 is 1 6");
    bench.enter(5, 3, "1").unwrap();
    bench.settle();
    bench.press("Change C5", 6);
    assert_eq!(bench.cell(7, 4), "C5 is 1 6");
    assert_eq!(bench.cell(8, 4), "book C5");
}

/// `Application.Run` of a macro that asks, itself and in the handler of an event it raises.
#[test]
fn a_prompt_in_a_macro_that_another_runs_waits() {
    let source = format!("{LOG}Public Sub RunThem()
 On Error GoTo Failed
 Note \"start\"
 Note \"got \" & Application.Run(\"Module1.Times\", 4)
 Application.Run \"Breaks\"
 Note \"not here\"
Failed:
 Note \"error \" & Err.Number
End Sub
Public Function Times(ByVal n As Long) As Long
 Note \"times\"
 Range(\"C1\").Value = n
 Times = MsgBox(\"Times\", 3) * n
End Function
Public Sub Breaks()
 Note \"answer \" & Application.Run(\"Times\", MsgBox(\"Break\", 1))
 Err.Raise 11
End Sub
");
    let handler = "Private Sub Worksheet_Change(ByVal Target As Range)
 If Target.Column = 3 Then Note \"C1 \" & MsgBox(\"Change \" & Target.Value2)
 If Target.Column = 5 Then Note \"E1 \" & Application.Run(\"Times\", Target.Value2)
End Sub
";
    let bench = Bench::trusted(&source, handler, "");
    let (run, reply) = bench.start("RunThem");
    assert!(reply.is_none(), "{reply:?}");
    bench.press("Change 4", 1);
    assert_eq!(bench.column(4), ["start", "times", "C1 1"]);
    bench.press("Times", 6);
    assert_eq!(bench.column(4)[3..], ["got 24"]);
    bench.press("Break", 2);
    bench.press("Change 2", 1);
    bench.press("Times", 7);
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.column(4)[4..], ["times", "C1 1", "answer 14", "error 11"]);
    bench.restore();
    assert!(bench.column(4).is_empty());
    // A person's edit, whose handler runs the macro.
    bench.enter(1, 5, "7").unwrap();
    bench.settle();
    bench.press("Change 7", 1);
    bench.press("Times", 2);
    assert_eq!(bench.column(4), ["times", "C1 1", "E1 14"]);
    assert!(bench.failures().is_empty() && !bench.runtime.macro_waits(), "{:?}", bench.failures());
    // Given up in there, nothing more of it runs.
    bench.enter(1, 5, "8").unwrap();
    bench.settle();
    bench.press("Change 8", 1);
    assert!(bench.host.end_surface(bench.prompt().id, SurfaceEnd::Cancelled));
    assert_eq!(bench.column(4)[3..], ["times", "C1 1"]);
    assert!(!bench.runtime.macro_waits() && !bench.session.borrow().events_wait());
}

/// `Range.PrintOut` asks for the pages of its cells, and `PrintPreview` for a look at them (dc-3zb90).
#[test]
fn a_macro_prints_the_cells_of_a_range() {
    let bench = Bench::trusted("Public Sub PrintCells()\n Range(\"B2:C3,E5\").PrintOut\n Range(\"A1\").PrintPreview\nEnd Sub\n", "", "");
    let (run, reply) = bench.start("PrintCells");
    assert!(reply.is_none(), "{reply:?}");
    let corners = |areas: &[Area]| areas.iter().map(|area| (area.0.2, area.0.3, area.1.2, area.1.3)).collect::<Vec<_>>();
    let print = bench.prompt();
    let SurfaceBody::Service(Service::Print { areas, copies: 1, .. }) = &print.body else { panic!("{print:?}") };
    assert_eq!(corners(areas), [(2, 2, 3, 3), (5, 5, 5, 5)]);
    bench.answer(&print, SurfaceAnswer::Service(ServiceOutcome::Printed { pages: 2 })).unwrap();
    let preview = bench.prompt();
    let SurfaceBody::Service(Service::Preview { areas, .. }) = &preview.body else { panic!("{preview:?}") };
    assert_eq!(corners(areas), [(1, 1, 1, 1)]);
    bench.answer(&preview, SurfaceAnswer::Service(ServiceOutcome::Cancelled)).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
}

/// A handler asks, twice, whether the macro may print.
#[test]
fn a_prompt_in_before_print_decides_what_a_macro_prints() {
    let bench = Bench::trusted(&format!("{LOG}Public Sub PrintThem()
 Range(\"F1\").Value = 1
 ActiveSheet.PrintOut
 Note \"first\"
 ActiveSheet.PrintOut
 Note \"second\"
End Sub
"), "", "Private Sub Workbook_BeforePrint(Cancel As Boolean)
 Note \"before\"
 If MsgBox(\"Print?\", 4) = 7 Then Cancel = True
 Range(\"F2\").Value2 = MsgBox(\"Sure?\", 4)
End Sub
");
    let prints = Rc::new(Prints { let_through: 9, ..Prints::default() });
    let _observing = bench.session.borrow_mut().add_workbook_event_observer(prints.clone());
    let (run, reply) = bench.start("PrintThem");
    assert!(reply.is_none(), "{reply:?}");
    bench.press("Print?", 6);
    bench.press("Sure?", 6);
    let print = bench.prompt();
    assert!(matches!(print.body, SurfaceBody::Service(Service::PrintSheet { preview: false, .. })), "{print:?}");
    assert_eq!((bench.column(4), prints.told.get()), (vec!["before".into()], 1));
    bench.answer(&print, SurfaceAnswer::Service(ServiceOutcome::Printed { pages: 1 })).unwrap();
    bench.press("Print?", 7);
    bench.press("Sure?", 7);
    // The page is not asked to print this one. The observer is told, as for one that did not wait.
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.column(4), ["before", "first", "before", "second"]);
    assert_eq!(bench.cell(2, 6), "7");
    assert!(bench.failures().is_empty() && !bench.session.borrow().events_wait(), "{:?}", bench.failures());
    // Given up in the handler, nothing more runs, and the workbook prints again.
    bench.start("PrintThem");
    bench.press("Print?", 6);
    assert!(bench.host.end_surface(bench.prompt().id, SurfaceEnd::Cancelled));
    assert!(!bench.runtime.macro_waits() && !bench.session.borrow().events_wait());
    bench.start("PrintThem");
    bench.press("Print?", 6);
}

/// The common validation handler: ask, then take the person's entry back.
#[test]
fn a_handler_undoes_the_entry_after_its_prompt() {
    let bench = Bench::trusted("", "Private Sub Worksheet_Change(ByVal Target As Range)
 If MsgBox(\"Keep it?\", 4) = 6 Then Exit Sub
 Application.EnableEvents = False
 Application.Undo
 Application.EnableEvents = True
End Sub
", "");
    bench.enter(1, 1, "first").unwrap();
    bench.settle();
    bench.press("Keep it?", 6);
    bench.enter(1, 1, "second").unwrap();
    bench.settle();
    assert_eq!(bench.cell(1, 1), "second");
    bench.press("Keep it?", 7);
    assert_eq!(bench.cell(1, 1), "first");
    assert!(bench.failures().is_empty(), "{:?}", bench.failures());
}

#[test]
fn an_error_after_a_handlers_prompt_is_the_handlers_own() {
    let bench = Bench::trusted(LOG, "Private Sub Worksheet_Change(ByVal Target As Range)
 If Target.Column <> 1 Then Exit Sub
 MsgBox \"One\"
 Err.Raise 11
End Sub
", "");
    bench.enter(1, 1, "4").unwrap();
    bench.settle();
    bench.press("One", 1);
    assert_eq!(bench.failures().len(), 1, "{:?}", bench.failures());
    assert!(!bench.runtime.macro_waits());
    // In a macro it ends the run, as an unhandled error in a handler does.
    let (run, _) = bench.start("Write2");
    bench.press("One", 1);
    assert!(bench.finished(run).unwrap().error.is_some());
    assert_eq!(bench.column(4), ["start"]);
}

/// In a page, and in the Windows app.
#[test]
fn workbook_open_and_auto_open_wait_before_the_first_calculation() {
    for carrier in [calc_skin_host::MacroCarrier::Page, calc_skin_host::MacroCarrier::Desktop] {
        opening_code_waits(carrier);
    }
}

fn opening_code_waits(carrier: calc_skin_host::MacroCarrier) {
    let bench = Bench::carried(
        carrier,
        "Public Sub Auto_Open()\n Range(\"B2\").Value2 = MsgBox(\"Auto\")\nEnd Sub\n",
        "",
        "Private Sub Workbook_Open()\n Range(\"A1\").Value2 = 21\n Range(\"A2\").Formula = \"=A1*2\"\n Range(\"B1\").Value2 = MsgBox(\"Open\", 1)\nEnd Sub\nPrivate Sub Workbook_Activate()\n Range(\"C1\").Value2 = Range(\"B1\").Value2\nEnd Sub\n",
        HostRuntime::new(),
    );
    bench.press("Open", 2);
    assert_eq!((bench.cell(1, 2), bench.cell(1, 3)), ("2".into(), "2".into()));
    bench.press("Auto", 1);
    assert_eq!((bench.cell(2, 1), bench.cell(2, 2)), ("42".into(), "1".into()));
    assert!(bench.failures().is_empty() && !bench.runtime.macro_waits(), "{:?}", bench.failures());
}

/// The page that connects while the opening code waits gets the sheet, also with screen updating off, and
/// what the code changes after that is held back until it ends.
#[test]
fn a_page_that_connects_while_the_opening_code_waits_gets_the_sheet() {
    let bench = Bench::carried(
        calc_skin_host::MacroCarrier::Desktop,
        "",
        "",
        "Private Sub Workbook_Open()\n Application.ScreenUpdating = False\n Range(\"A1\").Value2 = 1\n MsgBox \"One\"\n Range(\"A1\").Value2 = 2\n MsgBox \"Two\"\nEnd Sub\n",
        HostRuntime::new(),
    );
    assert!(!bench.session.borrow().screen_updating());
    let one = bench.prompt();
    let late = connect(&bench.host);
    let shown = || {
        late.next_packets().unwrap().into_iter().map(|packet| match packet.envelope.message {
            Message::Frame(frame) => frame.updates.len(),
            _ => 0,
        }).sum::<usize>()
    };
    assert_eq!(shown(), 0);
    for query in [WorkbookQuery::Geometry { sheet: bench.sheet() }, WorkbookQuery::Formula { at: Key(bench.sheet().0, bench.sheet().1, 1, 1) }] {
        late.watch(query, BUDGET).unwrap();
        assert_eq!(shown(), 1);
    }
    bench.answer(&one, SurfaceAnswer::Button(1)).unwrap();
    assert_eq!(shown(), 0, "screen updating is off");
    bench.press("Two", 1);
    assert!(bench.session.borrow().screen_updating());
    assert_eq!(shown(), 1);
}

/// A part of the page whose answer takes longer than the page allowed gets it all the same, with no change of
/// the workbook to bring it. Finding the runs of these formulas takes well over 1 ms.
#[test]
fn a_late_answer_still_comes() {
    let bench = Bench::new();
    bench.host.with_session(SelectionCause::Open, |session| {
        let sheet = session.host().sheets()[0].id();
        for row in 1..=400 {
            let at = CellKey::new(sheet, row, 1).unwrap();
            assert!(session.dispatch(calc_host::SkinIntent::EnterCell { at, text: format!("=ROW()+{row}") }).accepted());
        }
    });
    bench.packets();
    let query = WorkbookQuery::Structure { scope: SourceRef::Workbook };
    let budget = Budget { cells: 65_536, nodes: 65_536, edges: 65_536, bytes: 4 << 20, millis: 1 };
    let started = std::time::Instant::now();
    let asked = bench.ask(WorkbookRequest::Ask { query: query.clone(), budget });
    let slow = started.elapsed().as_millis() > 2;
    assert!(!slow || matches!(asked, Err(Refusal::OverBudget { .. })), "a single question keeps to its time: {asked:?}");
    bench.ask(WorkbookRequest::Watch { query, budget }).unwrap();
    let updates: Vec<_> = bench.packets().into_iter().filter_map(|(_, message)| match message {
        Message::Frame(frame) => Some(frame.updates),
        _ => None,
    }).flatten().collect();
    assert!(matches!(updates[..], [Update::Ready { .. }]), "{updates:?}");
}

#[test]
fn macros_the_application_starts_wait() {
    thread_local!(static NOW: Cell<f64> = const { Cell::new(45_000.25) });
    let bench = Bench::trusted("Public Sub Arm()
 Application.OnTime TimeSerial(12, 0, 0), \"Later\"
 Application.OnKey \"^+m\", \"Pressed\"
 Range(\"A1\").Value2 = 1
 Application.OnUndo \"Take it back\", \"Back\"
End Sub
Public Sub Later()
 Application.ScreenUpdating = False
 Range(\"B1\").Value2 = MsgBox(\"Later\") + MsgBox(\"Again\", 1)
End Sub
Public Sub Pressed()
 Range(\"B2\").Value2 = MsgBox(\"Pressed\")
 Err.Raise 11
End Sub
Public Sub Back()
 Range(\"A1\").Value2 = MsgBox(\"Back\", 1) * 100
End Sub
", "", "");
    calc_host_vba::files::set_local_clock(|| NOW.get());
    bench.runtime.set_scheduled_macro_clock(|| Some(NOW.get()));
    let (run, _) = bench.start("Arm");
    assert!(run > 0 && bench.cell(1, 1) == "1");
    let _ = bench.packets();
    bench.ask(WorkbookRequest::Run(Operation::Undo)).unwrap();
    bench.press("Back", 2);
    assert_eq!(bench.cell(1, 1), "200");

    assert!(bench.runtime.run_due_scheduled_macro(true).is_none());
    NOW.set(45_000.5);
    assert_eq!(bench.runtime.run_due_scheduled_macro(true), Some(Ok(())));
    bench.host.show_waiting_prompt();
    bench.press("Later", 1);
    assert!(!bench.session.borrow().screen_updating());
    bench.press("Again", 2);
    assert_eq!(bench.cell(1, 2), "3");
    assert!(bench.session.borrow().screen_updating() && bench.failures().is_empty());

    assert_eq!(bench.runtime.press_shortcut("^+m"), Ok(true));
    bench.host.show_waiting_prompt();
    bench.press("Pressed", 1);
    assert_eq!(bench.cell(2, 2), "1");
    assert_eq!(bench.failures().len(), 1, "a failure after the prompt is kept: {:?}", bench.failures());
    assert!(!bench.runtime.macro_waits());
}

/// dc-2qcff: the files a person grants are all a page's macro can reach.
const FILES: &str = "Public Sub ReadThem()
 Dim picked As Variant, one As Variant, line As String, row As Long
 picked = Application.GetOpenFilename(\"Text (*.txt; *.csv),*.txt;*.csv,All,*.*\", 2, \"Which?\", , True)
 If Not IsArray(picked) Then
  Range(\"A1\").Value2 = \"cancelled \" & TypeName(picked)
  Exit Sub
 End If
 For Each one In picked
  row = row + 1
  Open one For Input As #1
  Line Input #1, line
  Close #1
  Cells(row, 1).Value2 = Mid$(one, InStrRev(one, \"\\\") + 1) & \" \" & line
 Next
 On Error Resume Next
 Open picked(1) For Output As #1
 Range(\"B1\").Value2 = Err.Number
 Err.Clear
 Open \"C:\\other.txt\" For Output As #1
 Range(\"B2\").Value2 = Err.Number
End Sub
Public Sub WriteIt()
 Dim named As Variant
 named = Application.GetSaveAsFilename(\"report.txt\", \"Text,*.txt\", , \"Save it\")
 Range(\"A1\").Value2 = TypeName(named)
 If named = False Then Exit Sub
 Open named For Output As #1
 Print #1, \"done\"
 Close #1
 On Error Resume Next
 Open named & \".bak\" For Output As #1
 Range(\"B1\").Value2 = Err.Number
End Sub
Public Sub NameOnly()
 Range(\"A1\").Value2 = Application.GetSaveAsFilename
End Sub
Public Sub PickFolder()
 Dim name As String
 With Application.FileDialog(4)
  .Title = \"Which folder?\"
  .InitialFileName = \"C:\\Data\\\"
  Range(\"A1\").Value2 = .Show
  If .SelectedItems.Count = 0 Then Exit Sub
  Range(\"A2\").Value2 = Mid$(.SelectedItems(1), InStrRev(.SelectedItems(1), \"\\\") + 1)
  name = Dir(.SelectedItems(1) & \"\\*.csv\")
  Do While name <> \"\"
   Range(\"A3\").Value2 = Range(\"A3\").Value2 & name & \" \"
   name = Dir
  Loop
 End With
End Sub
Public Sub PathOf()
 Range(\"A1\").Value2 = Application.GetOpenFilename(\"Text,*.txt\")
End Sub
Public Sub DropSheets()
 Dim book As Workbook, home As Worksheet
 Set home = ActiveSheet
 Set book = Workbooks.Add
 Do While book.Worksheets.Count < 4
  book.Worksheets.Add
 Loop
 home.Range(\"B1\").Value2 = CStr(book.Worksheets(4).Delete)
 home.Range(\"A1\").Value2 = book.Worksheets.Count
 book.Worksheets(3).Range(\"A1\").Value2 = 1
 home.Range(\"B2\").Value2 = CStr(book.Worksheets(3).Delete)
 home.Range(\"A2\").Value2 = book.Worksheets.Count
 book.Worksheets(3).Delete
 home.Range(\"A3\").Value2 = book.Worksheets.Count
 Application.DisplayAlerts = False
 book.Worksheets(2).Range(\"A1\").Value2 = 1
 book.Worksheets(2).Delete
 home.Range(\"A4\").Value2 = book.Worksheets.Count
End Sub
Public Sub DropOwn()
 Worksheets(1).Delete
End Sub
Public Sub DropAdded()
 With Worksheets.Add
  .Range(\"A1\").Value = 1
  .Delete
 End With
End Sub
";

impl Bench {
    fn grant(&self, prompt: &SurfaceRequest, name: &str, bytes: Option<&[u8]>) -> Result<GrantedFile, Refusal> {
        let SurfaceRequest { id, incarnation, revision, .. } = *prompt;
        let message = Message::WorkbookRequest(WorkbookRequest::GrantFile { id, incarnation, revision, name: name.into() });
        match self.page.handle(Packet { envelope: Envelope::new(900, message), bytes: bytes.map(<[u8]>::to_vec) }).envelope.message {
            Message::WorkbookReply(WorkbookReply::Granted(file)) => Ok(file),
            Message::Failure(why) => Err(why),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_macro_reads_and_writes_only_the_files_the_person_grants() {
    let bench = Bench::trusted(FILES, "", "");
    let (run, _) = bench.start("ReadThem");
    let prompt = bench.prompt();
    let SurfaceBody::FilePrompt(shown) = &prompt.body else { panic!("{prompt:?}") };
    let filter = |label: &str, patterns: &[&str]| FileFilter {
        label: label.into(), patterns: patterns.iter().map(|&pattern| pattern.into()).collect(),
    };
    assert_eq!(*shown, FilePrompt {
        kind: FileKind::Open,
        filters: vec![filter("Text (*.txt; *.csv)", &["*.txt", "*.csv"]), filter("All", &["*.*"])],
        filter_index: 2,
        suggested_name: None,
        multi_select: true,
        title: Some("Which?".into()),
    });
    for bad in ["", "..", "C:\\a.txt", "a/b.txt"] {
        assert!(bench.grant(&prompt, bad, Some(b"")).is_err(), "{bad}");
    }
    assert!(bench.grant(&prompt, "a.txt", None).is_err(), "a file to read has content");
    let first = bench.grant(&prompt, "a.txt", Some(b"one\r\ntwo\r\n")).unwrap();
    let _unused = bench.grant(&prompt, "b.txt", Some(b"no\r\n")).unwrap();
    let third = bench.grant(&prompt, "c.csv", Some(b"three\r\n")).unwrap();
    // A handle the host did not issue is no grant.
    let made_up = GrantedFile { handle: "file-99".into(), name: "a.txt".into() };
    assert!(bench.answer(&prompt, SurfaceAnswer::Files(vec![made_up])).is_err());
    bench.answer(&prompt, SurfaceAnswer::Files(vec![first, third])).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.column(1), ["a.txt one", "c.csv three"]);
    assert_eq!((bench.cell(1, 2), bench.cell(2, 2)), ("75".into(), "75".into()));

    let (run, _) = bench.start("ReadThem");
    bench.answer(&bench.prompt(), SurfaceAnswer::Cancelled).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cell(1, 1), "cancelled Boolean");
    // A page that cannot show the dialog leaves the macro without a file.
    let (run, _) = bench.start("ReadThem");
    let refused = Refusal::NotAvailableHere { capability: Capability::Vba, route: None };
    bench.answer(&bench.prompt(), SurfaceAnswer::Refused(refused)).unwrap();
    assert!(bench.finished(run).unwrap().error.is_some());
}

#[test]
fn a_macro_reads_the_folder_the_person_chooses() {
    let bench = Bench::trusted(FILES, "", "");
    let (run, _) = bench.start("PickFolder");
    let prompt = bench.prompt();
    assert!(matches!(&prompt.body, SurfaceBody::FilePrompt(FilePrompt { kind: FileKind::Folder, title: Some(title), .. })
        if title == "Which folder?"), "{prompt:?}");
    for bad in ["a.csv", "Data//a.csv", "Data/../a.csv", "/Data/a.csv"] {
        assert!(bench.grant(&prompt, bad, Some(b"")).is_err(), "{bad}");
    }
    let files = ["Data/a.csv", "Data/b.csv", "Data/c.txt", "Data/old/d.csv"].map(|name| bench.grant(&prompt, name, Some(b"1")).unwrap());
    bench.answer(&prompt, SurfaceAnswer::Files(files.to_vec())).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.column(1), ["-1", "Data", "a.csv b.csv "]);
}

/// A program with file dialogs of its own shows them, and the macro gets the computer's paths (dc-4bn74).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_programs_own_dialog_gives_a_macro_real_paths() {
    let runtime = HostRuntime::new();
    runtime.show_file_dialogs();
    let bench = Bench::carried(calc_skin_host::MacroCarrier::Desktop, FILES, "", "", runtime);
    assert!(bench.host.wanted_files().is_none());
    let path = std::env::temp_dir().join("chosen.txt").to_string_lossy().into_owned();
    let (run, _) = bench.start("PathOf");
    let wanted = bench.host.wanted_files().unwrap();
    assert!(!wanted.save && !wanted.folder && wanted.types[0].patterns == ["*.txt"], "{wanted:?}");
    assert!(bench.host.wanted_files().is_none(), "it is asked for once");
    assert!(bench.runtime.macro_waits());
    assert!(bench.host.choose_files(Some(vec![path.clone()])));
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cell(1, 1), path);

    let (run, _) = bench.start("PickFolder");
    let wanted = bench.host.wanted_files().unwrap();
    assert_eq!((wanted.folder, wanted.title.as_deref(), wanted.suggested.as_deref()), (true, Some("Which folder?"), Some("C:\\Data\\")));
    assert!(bench.host.choose_files(None));
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cell(1, 1), "0");
    assert!(!bench.host.choose_files(None), "nothing waits");
}

#[test]
fn a_file_a_macro_writes_goes_to_the_page_that_named_it() {
    let bench = Bench::trusted(FILES, "", "");
    let (_, _) = bench.start("WriteIt");
    let prompt = bench.prompt();
    assert!(matches!(&prompt.body, SurfaceBody::FilePrompt(FilePrompt { kind: FileKind::SaveAs, suggested_name: Some(name), multi_select: false, .. })
        if name == "report.txt"), "{prompt:?}");
    let named = bench.grant(&prompt, "mine.txt", None).unwrap();
    bench.answer(&prompt, SurfaceAnswer::Files(vec![named.clone()])).unwrap();
    let written: Vec<_> = bench.page.next_packets().unwrap().into_iter()
        .filter_map(|packet| match packet.envelope.message {
            Message::FileWritten(file) => Some((file, packet.bytes)),
            _ => None,
        })
        .collect();
    assert_eq!(written, [(named, Some(b"done\r\n".to_vec()))]);
    assert_eq!((bench.cell(1, 1), bench.cell(1, 2)), ("String".into(), "75".into()));

    let (run, _) = bench.start("WriteIt");
    bench.answer(&bench.prompt(), SurfaceAnswer::Cancelled).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cell(1, 1), "Boolean");
    // Without a name the workbook's is suggested.
    let _ = bench.start("NameOnly");
    let prompt = bench.prompt();
    assert!(matches!(&prompt.body, SurfaceBody::FilePrompt(FilePrompt { suggested_name: Some(name), .. }) if name == "Events.xlsm"), "{prompt:?}");
    bench.answer(&prompt, SurfaceAnswer::Cancelled).unwrap();
}

/// A macro changes the workbook's own macros: the window runs them as they are now.
#[test]
fn macros_that_a_macro_changed_run_in_the_window() {
    let module = "Public Sub Report()
 Range(\"A1\").Value = \"before\"
End Sub
Public Sub Rewrite()
 Dim m As Object, s As Long
 Set m = ThisWorkbook.VBProject.VBComponents(\"Module1\").CodeModule
 m.ReplaceLine 2, \" Range(\"\"A1\"\").Value = \"\"after\"\"\"
 Set m = ThisWorkbook.VBProject.VBComponents(\"Sheet1\").CodeModule
 s = m.CreateEventProc(\"Change\", \"Worksheet\")
 m.InsertLines s + 1, \" If Target.Column = 4 Then Target.Offset(0, 1).Value = \"\"heard\"\"\"
End Sub
";
    let bench = Bench::at_level(MacroSecurity::Unguarded, calc_skin_host::MacroCarrier::Desktop, package(module, "", ""), HostRuntime::new());
    let run = |name| match bench.start(name).1 {
        Some(Message::WorkbookReply(WorkbookReply::MacroRun(run))) => run.error,
        other => panic!("{name}: {other:?}"),
    };
    let error = run("Rewrite");
    assert!(matches!(&error, Some(Refusal::Excel { reason }) if reason.contains("not trusted")), "{error:?}");

    bench.runtime.set_macro_code_access(true);
    for (name, shown) in [("Report", "before"), ("Rewrite", "before"), ("Report", "after")] {
        assert_eq!(run(name), None, "{name}");
        assert_eq!(bench.cell(1, 1), shown, "{name}");
    }
    bench.enter(2, 4, "1").unwrap();
    assert_eq!(bench.cell(2, 5), "heard");
    assert!(bench.failures().is_empty(), "{:?}", bench.failures());
}

/// Keys that a macro sends reach the page that shows the workbook, in order, before it answers what the macro asks.
/// `CommandBars.ExecuteMso` and `Worksheet.CircleInvalid` ask the page for the ribbon's own command.
#[test]
fn ribbon_commands_of_a_macro_reach_the_page() {
    let module = "Public Sub Ask()
 On Error Resume Next
 Application.CommandBars.ExecuteMso \"MinimizeRibbon\"
 Range(\"A1\").Value = Err.Number: Err.Clear
 SendKeys \"a\"
 Application.CommandBars.ExecuteMso \"Underline\"
 Range(\"A2\").Value = Err.Number: Err.Clear
 Application.CommandBars.ExecuteMso \"NoSuchCommand\"
 Range(\"A3\").Value = Err.Number: Err.Clear
 ActiveSheet.CircleInvalid
 ActiveSheet.ClearCircles
 Range(\"A4\").Value = Err.Number
 Range(\"A5\").Value = Application.CommandBars.GetLabelMso(\"MinimizeRibbon\")
End Sub
";
    let asked = |level| {
        let bench = Bench::at_level(level, calc_skin_host::MacroCarrier::Desktop, package(module, "", ""), HostRuntime::new());
        bench.start("Ask");
        bench.settle();
        let events = bench.packets().into_iter().filter_map(|(_, message)| match message {
            Message::Frame(frame) => Some(frame.events),
            _ => None,
        });
        let sent: Vec<_> = events.flatten().filter_map(|event| match event {
            Event::MacroView(ViewRequest::PressKeys { keys }) => Some(keys.into_iter().map(|key| key.key).collect()),
            Event::MacroView(ViewRequest::RunOfficeCommand { id }) => Some(id),
            _ => None,
        }).collect();
        (sent.join(" "), [1, 2, 3, 4, 5].map(|row| bench.cell(row, 1)).join(" "))
    };
    let circles = "DataValidationCircleInvalid DataValidationClearValidationCircles";
    assert_eq!(asked(MacroSecurity::Unguarded), (format!("MinimizeRibbon:on a Underline {circles}"), "0 0 5 0 Collapse the Ribbon".into()));
    assert_eq!(asked(MacroSecurity::Guarded), (format!("MinimizeRibbon:on {circles}"), "0 70 5 0 Collapse the Ribbon".into()));
}

#[test]
fn keys_that_a_macro_sends_reach_the_page() {
    let module = "Public Sub Press()
 Application.SendKeys \"^{HOME}7~\"
 SendKeys \"B\", True
 Range(\"A1\").Value = MsgBox(\"Go on?\", 4)
 SendKeys \"{TAB 2}\"
End Sub
Public Sub Wrong()
 On Error Resume Next
 Application.SendKeys \"{NONE}\"
 Range(\"B1\").Value = Err.Number
 Err.Clear
 SendKeys \"a\"
 Range(\"B2\").Value = Err.Number
 Err.Clear
 Application.SendKeys \"a\"
 Range(\"B3\").Value = Err.Number
End Sub
";
    let pressed = |messages: Vec<(u64, Message)>| {
        let events = messages.into_iter().filter_map(|(_, message)| match message {
            Message::Frame(frame) => Some(frame.events),
            _ => None,
        });
        events.flatten().filter_map(|event| match event {
            Event::MacroView(ViewRequest::PressKeys { keys }) => Some(keys),
            _ => None,
        }).flatten().map(|key| format!("{}{}{}", if key.ctrl { "Ctrl+" } else { "" }, if key.shift { "Shift+" } else { "" }, key.key)).collect::<Vec<_>>()
    };
    let bench = |level| Bench::at_level(level, calc_skin_host::MacroCarrier::Desktop, package(module, "", ""), HostRuntime::new());
    let open = bench(MacroSecurity::Unguarded);
    open.start("Press");
    let sent = open.packets();
    let prompt = sent.iter().find_map(|(_, message)| match message {
        Message::Surface(SurfaceMessage::Open(request)) => Some(request.clone()),
        _ => None,
    }).expect("a prompt with the keys");
    assert_eq!(pressed(sent), ["Ctrl+Home", "7", "Enter", "Shift+B"]);
    open.answer(&prompt, SurfaceAnswer::Button(6)).unwrap();
    open.settle();
    assert_eq!(pressed(open.packets()), ["Tab", "Tab"]);
    assert_eq!(open.cell(1, 1), "6");
    open.start("Wrong");
    assert_eq!([1, 2, 3].map(|row| open.cell(row, 2)), ["5", "0", "0"]);

    let guarded = bench(MacroSecurity::Guarded);
    guarded.start("Wrong");
    assert_eq!([1, 2, 3].map(|row| guarded.cell(row, 2)), ["70", "70", "70"]);
    assert!(pressed(guarded.packets()).is_empty());
}

#[test]
fn deleting_a_sheet_with_a_value_asks_unless_alerts_are_off() {
    let bench = Bench::trusted(FILES, "", "");
    calc_host_vba::install_application_in(&bench.runtime, calc_host_vba::ApplicationOptions {
        max_steps: 1_000_000, backend: None, loader: None, saver: None, grant: None, context: Default::default(),
    });
    let (run, _) = bench.start("DropSheets");
    for choice in [2, 1] {
        let prompt = bench.prompt();
        assert!(matches!(&prompt.body, SurfaceBody::Alert(alert) if alert.reason == "delete-sheet" && alert.choices.len() == 2), "{prompt:?}");
        bench.answer(&prompt, SurfaceAnswer::Choice(choice)).unwrap();
    }
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.column(1), ["3", "3", "2", "1"]);
    assert_eq!(bench.cell(2, 2), "FALSE");
    // The workbook of the macro loses a sheet as any other does.
    let sheets = bench.session.borrow().host().sheets().len();
    let (run, _) = bench.start("DropAdded");
    let prompt = bench.prompt();
    assert!(matches!(&prompt.body, SurfaceBody::Alert(alert) if alert.reason == "delete-sheet"), "{prompt:?}");
    bench.answer(&prompt, SurfaceAnswer::Choice(1)).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.session.borrow().host().sheets().len(), sheets);
    // Its only sheet stays, and nobody is asked about it.
    let (_, reply) = bench.start("DropOwn");
    assert!(matches!(reply, Some(Message::WorkbookReply(WorkbookReply::MacroRun(MacroRun { error: Some(_), .. })))), "{reply:?}");
}

/// The workbook's own `Application` variable hears of a selection after its sheet and its workbook.
#[test]
fn a_prompt_in_an_application_handler_waits() {
    let bench = Bench::trusted(LOG, "Private Sub Worksheet_SelectionChange(ByVal Target As Range)
 Note \"sheet \" & MsgBox(\"Sheet\")
End Sub
", "Private WithEvents App As Application
Private Sub Workbook_Open()
 Set App = Application
End Sub
Private Sub Workbook_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)
 Note \"book\"
End Sub
Private Sub App_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)
 Note \"app \" & Target.Address & \" \" & MsgBox(\"App\", 1) & MsgBox(\"Again\", 4)
End Sub
");
    let sheet = bench.sheet();
    let at = CellKey::new(sheet.id(), 3, 2).unwrap();
    bench.session.borrow_mut().dispatch(calc_host::SkinIntent::Select(calc_host::Selection::cell(at)));
    bench.host.show_waiting_prompt();
    bench.press("Sheet", 1);
    assert_eq!(bench.column(4), ["sheet 1", "book"]);
    bench.press("App", 2);
    bench.press("Again", 7);
    assert_eq!(bench.column(4), ["sheet 1", "book", "app $B$3 27"]);
    assert!(bench.failures().is_empty() && !bench.runtime.macro_waits(), "{:?}", bench.failures());
}

/// `OnEntry`, `OnSheetActivate`, `OnSheetDeactivate` and `OnDoubleClick` run a macro for what the person does, not for what
/// a macro does. A sheet's own macro comes before its workbook's, and that before the application's.
#[test]
fn macros_named_by_on_properties_run_for_the_person() {
    let bench = Bench::trusted(&(LOG.to_owned() + "
Public Sub Arm()
 Worksheets.Add After:=Worksheets(1)
 Application.OnEntry = \"Typed\"
 ActiveWorkbook.OnSheetActivate = \"Shown\"
 Worksheets(1).OnSheetActivate = \"OwnShown\"
 Worksheets(1).OnSheetDeactivate = \"Leaving\"
 Worksheets(1).OnDoubleClick = \"Clicked\"
 Worksheets(1).Activate
 Range(\"B1\").Value2 = 5
 Range(\"B2\").Value2 = Worksheets(1).OnSheetActivate & IsEmpty(Worksheets(2).OnSheetActivate) & IsEmpty(Application.OnSheetActivate)
End Sub
Public Sub Tell(ByVal text As String)
 Worksheets(1).Range(\"E1\").Value2 = Worksheets(1).Range(\"E1\").Value2 & text & \" \"
End Sub
Public Sub Typed()
 Tell \"typed\" & ActiveSheet.Index
End Sub
Public Sub Shown()
 Tell \"shown\" & ActiveSheet.Index
End Sub
Public Sub OwnShown()
 Tell \"own\"
End Sub
Public Sub Leaving()
 Tell \"left\"
End Sub
Public Sub Clicked()
 Tell \"clicked\"
End Sub
"), "", "");
    let due = || while let Some(ran) = bench.runtime.run_due_scheduled_macro(true) { ran.unwrap(); bench.settle(); };
    bench.start("Arm");
    due();
    assert_eq!((bench.cell(2, 2).as_str(), bench.cell(1, 5).as_str()), ("OwnShownTrueTrue", ""));
    bench.enter(3, 1, "7").unwrap();
    due();
    assert_eq!(bench.cell(1, 5).trim(), "typed1");
    let show = |at: usize| {
        let sheet = bench.session.borrow().host().sheets()[at].id();
        bench.session.borrow_mut().dispatch(calc_host::SkinIntent::Select(calc_host::Selection::cell(CellKey::new(sheet, 1, 1).unwrap())));
        due();
    };
    show(1);
    show(0);
    assert_eq!(bench.cell(1, 5).trim(), "typed1 left shown2 own");
    let sheet = bench.session.borrow().host().sheets()[0].id();
    assert_eq!(bench.session.borrow_mut().notify_before_double_click(CellKey::new(sheet, 3, 1).unwrap()).unwrap(), Some(true));
    due();
    assert_eq!(bench.cell(1, 5).trim(), "typed1 left shown2 own clicked");
}

/// The page selects as the mouse button goes down and as it drags, and macros hear of it once, at the release. Excel
/// 16.0.20729 with a real mouse, 27 December 2026.
#[test]
fn macros_hear_of_a_press_when_the_button_is_up() {
    let hears = |sheet: &str| format!("Private Sub Worksheet_Activate()
 Tell \"{sheet} shown\"
End Sub
Private Sub Worksheet_Deactivate()
 Tell \"{sheet} left\"
End Sub
Private Sub Worksheet_Change(ByVal Target As Range)
 Tell \"change \" & Target.Address(0, 0) & \" at \" & ActiveCell.Address(0, 0)
End Sub
Private Sub Worksheet_SelectionChange(ByVal Target As Range)
 Tell \"select \" & Target.Address(0, 0)
 If Target.Address(0, 0) = \"H8\" Then MsgBox \"H8\"
End Sub
");
    let module = "Public Heard As String
Public Sub Tell(ByVal text As String)
 Heard = Heard & text & \"; \"
End Sub
Public Sub Report()
 Application.EnableEvents = False
 Worksheets(1).Range(\"Z1\").Value2 = \"[\" & Heard & \"]\"
 Heard = \"\"
 Application.EnableEvents = True
End Sub
Public Sub Move()
 Range(\"F6\").Select
End Sub
Public Sub Second()
 Application.EnableEvents = False
 Worksheets.Add After:=Worksheets(1)
 Worksheets(1).Activate
 Application.EnableEvents = True
End Sub
";
    let bench = Bench::trusted(module, &hears("one"), "");
    let heard = || {
        bench.settle();
        bench.runs("Report");
        bench.cell(1, 26)
    };
    let sent = Cell::new(0);
    let select = |from: (u32, u32), to: (u32, u32)| {
        let Sheet(slot, generation) = bench.sheet();
        let key = |(row, column): (u32, u32)| Key(slot, generation, row, column);
        let (first, last) = ((from.0.min(to.0), from.1.min(to.1)), (from.0.max(to.0), from.1.max(to.1)));
        sent.set(sent.get() + 1);
        bench.ask(WorkbookRequest::Select {
            selection: calc_skin::Selection {
                seq: 0,
                target: SourceRef::Cells { sheet: bench.sheet(), areas: vec![Area(key(first), key(last))] },
                active: Some(key(from)),
                grouped: Vec::new(),
                item: None,
            },
            client_seq: sent.get(),
        }).unwrap();
    };
    let press = |down: bool| { bench.ask(WorkbookRequest::Press { down }).unwrap(); };
    bench.runs("Second");
    select((3, 3), (3, 3));
    assert_eq!(heard(), "[select C3; ]", "a key selects and is heard at once");

    // B2 to D5, by way of C3 and D4.
    press(true);
    for to in [(2, 2), (3, 3), (4, 4), (5, 4)] {
        select((2, 2), to);
    }
    assert_eq!(heard(), "[]", "the button is down");
    press(false);
    assert_eq!(heard(), "[select B2:D5; ]");

    // The cell that was selected, and a drag that comes back to it.
    select((3, 3), (3, 3));
    heard();
    press(true);
    select((3, 3), (3, 3));
    press(false);
    press(true);
    select((3, 3), (5, 5));
    select((3, 3), (3, 3));
    press(false);
    assert_eq!(heard(), "[]");

    // An entry in C3 that a press on C9 ends, in a workbook that calculates it.
    bench.enter(20, 1, "=C3*2").unwrap();
    heard();
    press(true);
    bench.enter(3, 3, "7").unwrap();
    select((9, 3), (9, 3));
    bench.settle();
    assert_eq!(bench.cell(3, 3), "7");
    assert_eq!(heard(), "[]");
    press(false);
    assert_eq!(heard(), "[change C3 at C9; select C9; ]");
    // The same with a button that is up before the workbook has calculated.
    press(true);
    bench.enter(3, 3, "8").unwrap();
    select((10, 3), (10, 3));
    press(false);
    assert_eq!(heard(), "[change C3 at C10; select C10; ]");
    assert_eq!(bench.cell(20, 1), "16");

    // A macro's own selection during a press.
    press(true);
    select((4, 4), (4, 4));
    bench.runs("Move");
    assert_eq!(heard(), "[select F6; ]");
    press(false);
    heard();

    // A sheet tab.
    press(true);
    let other = Sheet::of(bench.session.borrow().host().sheets()[1].id());
    bench.ask(WorkbookRequest::Navigate(calc_skin::Target::Sheet(other))).unwrap();
    assert_eq!(bench.session.borrow().sheet_in_front(), Some(other.id()));
    assert_eq!(heard(), "[]");
    press(false);
    assert_eq!(heard(), "[one left; ]");
    bench.ask(WorkbookRequest::Navigate(calc_skin::Target::Sheet(bench.sheet()))).unwrap();
    assert_eq!(heard(), "[one shown; ]");

    // The handler can ask, and a page that goes away in a press leaves nothing waiting.
    press(true);
    select((8, 8), (8, 8));
    press(false);
    bench.press("H8", 1);
    assert_eq!(heard(), "[select H8; ]");
    let other = connect(&bench.host);
    other.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Press { down: true })), bytes: None });
    select((9, 9), (9, 9));
    assert_eq!(heard(), "[]");
    drop(other);
    assert_eq!(heard(), "[select I9; ]");
    assert!(bench.failures().is_empty() && !bench.runtime.macro_waits(), "{:?}", bench.failures());
}

/// A double click and a right click reach the sheet, the workbook and the application before they do anything. A handler
/// cancels what the click does, and one that asks first decides it when it has its answer.
#[test]
fn macros_hear_a_click_before_it_does_anything() {
    let bench = Bench::trusted(LOG, "Private Sub Worksheet_BeforeDoubleClick(ByVal Target As Range, Cancel As Boolean)
 Note \"sheet \" & Target.Address(0, 0)
 If Target.Row = 2 Then Cancel = True
 If Target.Row = 3 Then Cancel = (MsgBox(\"Tick?\", 4) = 6)
End Sub
Private Sub Worksheet_BeforeRightClick(ByVal Target As Range, Cancel As Boolean)
 Note \"right \" & Target.Address(0, 0)
 Cancel = Target.Count > 1
End Sub
", "Private WithEvents App As Application
Private Sub Workbook_Open()
 Set App = Application
End Sub
Private Sub Workbook_SheetBeforeDoubleClick(ByVal Sh As Object, ByVal Target As Range, Cancel As Boolean)
 Note \"book \" & Sh.Name & \" \" & Cancel
 If Target.Row = 4 Then MsgBox \"Book\"
End Sub
Private Sub App_SheetBeforeRightClick(ByVal Sh As Object, ByVal Target As Range, Cancel As Boolean)
 Note \"app \" & Target.Address(0, 0) & \" \" & Cancel
End Sub
");
    let WorkbookReply::Answer(answer) = bench.summary().unwrap() else { panic!() };
    assert_eq!(query::Summary::decode(answer).unwrap().body.heard_clicks, HeardClicks { double: true, right: true, links: false });
    let click = |rows: (u32, u32), right: bool| {
        let Sheet(slot, generation) = bench.sheet();
        bench.packets();
        let areas = vec![Area(Key(slot, generation, rows.0, 1), Key(slot, generation, rows.1, 1))];
        let workbook = bench.session.borrow().host().skin_stamp().workbook;
        let reply = bench.ask(WorkbookRequest::TellClick { workbook, areas, right });
        bench.settle();
        match reply.unwrap() {
            WorkbookReply::Clicked { goes_on } => goes_on,
            other => panic!("{other:?}"),
        }
    };
    let logged = || {
        let logged = bench.column(4);
        let mut session = bench.session.borrow_mut();
        let sheet = session.host().sheets()[0].id();
        let column = calc_host::value::GridArea::new(CellKey::new(sheet, 1, 4).unwrap(), CellKey::new(sheet, 20, 4).unwrap()).unwrap();
        session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Clear { area: column }] });
        logged
    };
    let finished = || -> Vec<ViewRequest> {
        bench.packets().into_iter().filter_map(|(_, message)| match message {
            Message::Frame(frame) => Some(frame.events.into_iter().filter_map(|event| match event {
                Event::MacroView(request) => Some(request),
                _ => None,
            }).collect::<Vec<_>>()),
            _ => None,
        }).flatten().collect()
    };
    assert!(click((1, 1), false));
    assert_eq!(logged(), ["sheet A1", "book Cases False"]);
    assert!(!click((2, 2), false));
    assert_eq!(logged(), ["sheet A2", "book Cases True"]);
    assert!(click((1, 1), true));
    assert_eq!(logged(), ["right A1", "app A1 False"]);
    assert!(!click((1, 2), true));
    assert_eq!(logged(), ["right A1:A2", "app A1:A2 True"]);

    // The click waits with its macro. A no leaves it its own effect, which the page is told of then.
    for (answer, says) in [(6, "book Cases True"), (7, "book Cases False")] {
        assert!(!click((3, 3), false));
        bench.press("Tick?", answer);
        let told = finished();
        assert_eq!(logged(), ["sheet A3", says]);
        let Sheet(slot, generation) = bench.sheet();
        let own = ViewRequest::FinishClick { at: Key(slot, generation, 3, 1), right: false };
        assert_eq!(told, if answer == 7 { vec![own] } else { Vec::new() });
    }
    assert!(!click((4, 4), false));
    bench.press("Book", 1);
    assert_eq!(finished().len(), 1);
    assert_eq!(logged(), ["sheet A4", "book Cases False"]);
    assert!(bench.failures().is_empty() && !bench.runtime.macro_waits(), "{:?}", bench.failures());

    // Nobody listens in a workbook without such handlers.
    let quiet = Bench::trusted(LOG, ASKS, BOOK);
    let WorkbookReply::Answer(answer) = quiet.summary().unwrap() else { panic!() };
    assert_eq!(query::Summary::decode(answer).unwrap().body.heard_clicks, HeardClicks::default());
}

/// What the listeners of two charts hear while a macro activates and selects them and their parts, as Excel 16.0.20729 told it
/// (object-model-coverage, chart-events). What a handler finds selected stands in brackets.
#[test]
fn a_chart_tells_its_listeners_what_excel_does() {
    let bench = Bench::trusted("Public heard As String
Public Sub Hear(ByVal what As String)
 heard = heard & what & \"; \"
End Sub
Public Function Chosen() As String
 Chosen = TypeName(Selection)
 If Chosen = \"Range\" Then Chosen = Chosen & \" \" & Selection.Address(0, 0)
 If Not ActiveChart Is Nothing Then Chosen = Chosen & \" in \" & ActiveChart.ChartTitle.Text
End Function
Private Sub Note(ByVal what As String)
 Static row As Long
 row = row + 1
 Application.EnableEvents = False
 Cells(row, 8).Value2 = \"[\" & Trim(what) & \"]\"
 Application.EnableEvents = True
End Sub
Private Function Added(ByVal title As String, ByVal left As Double) As Chart
 With ActiveSheet.ChartObjects.Add(left, 80, 240, 150)
  .Name = title
  Set Added = .Chart
 End With
 Added.ChartType = 51
 Added.SetSourceData Range(\"A1:C4\")
 Added.HasTitle = True
 Added.ChartTitle.Text = title
 Added.HasLegend = True
End Function
Public Sub Steps()
 Dim s As Worksheet, one As Chart, two As Chart
 Set s = ActiveSheet
 s.Range(\"A1:C4\").Value2 = 3
 Set one = Added(\"One\", 200)
 Set two = Added(\"Two\", 460)
 s.Shapes.AddShape(1, 10, 80, 60, 30).Name = \"Box\"
 s.Range(\"A1\").Select
 Set ThisWorkbook.One = one
 Set ThisWorkbook.Two = two
 heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 s.ChartObjects(2).Activate: Note heard: heard = \"\"
 s.Range(\"B2\").Select: Note heard: heard = \"\"
 s.ChartObjects(1).Select: Note heard: heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 s.Shapes(\"Box\").Select: Note heard: heard = \"\"
 s.Range(\"B2\").Activate: Note heard: heard = \"\"
 one.ChartArea.Select: Note heard: heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 one.PlotArea.Select: Note heard: heard = \"\"
 one.ChartTitle.Select: Note heard: heard = \"\"
 one.Legend.Select: Note heard: heard = \"\"
 one.Axes(1).Select: Note heard: heard = \"\"
 one.Axes(2).Select: Note heard: heard = \"\"
 one.Axes(2).MajorGridlines.Select: Note heard: heard = \"\"
 one.SeriesCollection(2).Select: Note heard: heard = \"\"
 one.SeriesCollection(2).Points(3).Select: Note heard: heard = \"\"
 one.Deselect: Note heard: heard = \"\"
 s.Range(\"A1\").Select: Note heard: heard = \"\"
 s.ChartObjects(1).Width = 260: Note heard: heard = \"\"
 one.ChartArea.Height = 140: Note heard: heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 s.Range(\"A1\").Select: Note heard: heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 s.ChartObjects(1).Visible = False: Note heard: heard = \"\"
 s.ChartObjects(1).Visible = True: Note heard: heard = \"\"
 s.ChartObjects(1).Activate: Note heard: heard = \"\"
 Application.EnableEvents = False: s.Range(\"A1\").Select: Application.EnableEvents = True: Note heard: heard = \"\"
 s.ChartObjects(2).Activate: Note heard: heard = \"\"
 s.ChartObjects(2).Delete: Note heard: heard = \"\"
 s.Range(\"A1\").Select: Note heard: heard = \"\"
End Sub
", "Private Sub Worksheet_SelectionChange(ByVal Target As Range)
 Hear \"Sh.SelectionChange \" & Target.Address(0, 0)
End Sub
", "Public WithEvents One As Chart
Public WithEvents Two As Chart
Private Sub One_Activate()
 Hear \"One.Activate [\" & Chosen() & \"]\"
End Sub
Private Sub One_Deactivate()
 Hear \"One.Deactivate [\" & Chosen() & \"]\"
End Sub
Private Sub One_Select(ByVal ElementID As Long, ByVal Arg1 As Long, ByVal Arg2 As Long)
 Hear \"One.Select \" & ElementID & \",\" & Arg1 & \",\" & Arg2
End Sub
Private Sub One_Resize()
 Hear \"One.Resize\"
End Sub
Private Sub Two_Activate()
 Hear \"Two.Activate [\" & Chosen() & \"]\"
End Sub
Private Sub Two_Deactivate()
 Hear \"Two.Deactivate [\" & Chosen() & \"]\"
End Sub
Private Sub Two_Select(ByVal ElementID As Long, ByVal Arg1 As Long, ByVal Arg2 As Long)
 Hear \"Two.Select \" & ElementID & \",\" & Arg1 & \",\" & Arg2
End Sub
Private Sub Two_Resize()
 Hear \"Two.Resize\"
End Sub
");
    bench.runs("Steps");
    let heard: Vec<_> = (1..=32).map(|row| bench.cell(row, 8)).collect();
    let excel = [
        "One.Activate [ChartObject in One]; One.Select 2,0,0;",
        "One.Deactivate [ChartObject in One]; One.Activate [ChartObject in One];",
        "One.Deactivate [ChartObject in Two]; Two.Activate [ChartObject in Two]; Two.Select 2,0,0;",
        "Sh.SelectionChange B2; Two.Deactivate [Range B2];",
        "One.Activate [ChartObject in One];",
        "One.Deactivate [ChartObject in One]; One.Activate [ChartObject in One];",
        "One.Deactivate [Rectangle];",
        "",
        "One.Activate [ChartArea in One];",
        "One.Deactivate [ChartObject in One]; One.Activate [ChartObject in One];",
        "One.Deactivate [PlotArea in One]; One.Activate [PlotArea in One]; One.Select 19,0,0;",
        "One.Deactivate [ChartTitle in One]; One.Activate [ChartTitle in One]; One.Select 4,0,0;",
        "One.Deactivate [Legend in One]; One.Activate [Legend in One]; One.Select 24,0,0;",
        "One.Deactivate [Axis in One]; One.Activate [Axis in One]; One.Select 21,1,1;",
        "One.Deactivate [Axis in One]; One.Activate [Axis in One]; One.Select 21,1,2;",
        "One.Deactivate [Gridlines in One]; One.Activate [Gridlines in One]; One.Select 15,1,2;",
        "One.Deactivate [Series in One]; One.Activate [Series in One]; One.Select 3,2,-1;",
        "One.Deactivate [Point in One]; One.Activate [Point in One]; One.Select 3,2,3;",
        "",
        "Sh.SelectionChange A1; One.Deactivate [Range A1];",
        "One.Resize;",
        "One.Resize;",
        "One.Activate [ChartObject in One]; One.Select 2,0,0;",
        "One.Deactivate [Range A1];",
        "One.Activate [ChartObject in One];",
        "One.Deactivate [Range A1];",
        "",
        "One.Activate [ChartObject in One];",
        "",
        "Two.Activate [ChartObject in Two];",
        "Two.Deactivate [Range A1];",
        "",
    ];
    let differing: Vec<_> = heard.iter().zip(excel).enumerate()
        .filter(|(_, (ours, excel))| **ours != format!("[{excel}]"))
        .map(|(step, (ours, excel))| format!("step {}: {ours} for {excel}", step + 1))
        .collect();
    assert!(differing.is_empty(), "{}", differing.join("\n"));
    assert!(bench.failures().is_empty(), "{:?}", bench.failures());
}

/// What a person selected on the sheet is what a macro finds in `Selection` and `ActiveChart`, and what a macro selects is
/// selected on the page.
#[test]
fn a_macro_and_the_page_select_the_same_objects() {
    let bench = Bench::trusted(&format!("{LOG}Public Sub Make()
 Range(\"A1\").Value2 = 1
 Dim box As Object
 Set box = ActiveSheet.Shapes.AddShape(1, 10, 10, 60, 30)
 box.Name = \"Box\"
 Set box = ActiveSheet.Shapes.AddTextbox(1, 100, 10, 60, 30)
 box.Name = \"Words\"
 Set box = ActiveSheet.ChartObjects.Add(10, 60, 200, 100)
 box.Name = \"Picture of it\"
 box.Chart.SetSourceData Range(\"A1\")
 Range(\"A1\").Select
End Sub
Public Sub Tell()
 Dim said As String
 said = TypeName(Selection)
 If TypeName(Selection) <> \"Range\" Then
  If ActiveChart Is Nothing Then said = said & \" \" & Selection.ShapeRange.Count
 End If
 If Not ActiveChart Is Nothing Then said = said & \" \" & ActiveChart.Parent.Name
 Note said
End Sub
Public Sub Chart()
 ActiveSheet.ChartObjects(1).Activate
End Sub
Public Sub Both()
 ActiveSheet.Shapes.Range(Array(\"Box\", \"Words\")).Select
End Sub
Public Sub Cells1()
 Range(\"B2\").Select
End Sub
"), "", "");
    let watcher = bench.host.connect(Origin::User { view: ViewId("other".into()) }, WritePolicy::Commit);
    watcher.welcome().unwrap();
    let last = RefCell::new(None);
    let shown = || {
        while let Some(frame) = watcher.next_frame().unwrap() {
            for event in frame.events {
                if let Event::Selection { selection, .. } = event {
                    last.replace(Some(selection.target));
                }
            }
        }
        last.borrow().clone().expect("a selection")
    };
    bench.runs("Make");
    let sheet = bench.sheet();
    let active = Some(Key(sheet.0, sheet.1, 1, 1));
    let clicks = Cell::new(0);
    let select = |target: SourceRef| {
        clicks.set(clicks.get() + 1);
        let selection = Selection { seq: 0, target, active, grouped: Vec::new(), item: None };
        WorkbookPort::select(&bench.page, selection, clicks.get()).unwrap();
    };
    let object = |name: &str| SourceRef::Object { sheet, name: name.into() };
    let both = SourceRef::Objects { sheet, names: vec!["Box".into(), "Words".into()] };
    let cells = SourceRef::Cells { sheet, areas: vec![Area(active.unwrap(), active.unwrap())] };
    for target in [object("Box"), object("Words"), object("Picture of it"), both.clone(), cells] {
        select(target.clone());
        bench.runs("Tell");
        assert_eq!(shown(), target);
    }
    assert_eq!(bench.column(4), ["Rectangle 1", "TextBox 1", "ChartArea Picture of it", "DrawingObjects 2", "Range"]);
    bench.runs("Chart");
    assert_eq!(shown(), object("Picture of it"));
    bench.runs("Both");
    assert_eq!(shown(), both);
    bench.runs("Cells1");
    assert!(matches!(shown(), SourceRef::Cells { .. }));
}

/// The sheet, the workbook and the application hear of the followed link of a cell, and not of any other cell.
#[test]
fn macros_hear_of_a_followed_link() {
    let bench = Bench::trusted(&format!("{LOG}Public Sub Follow()
 Range(\"D1:D9\").ClearContents
 Range(\"B2\").Hyperlinks(1).Follow
 Note Selection.Address(0, 0)
End Sub
"), "Private Sub Worksheet_FollowHyperlink(ByVal Target As Hyperlink)
 Note \"sheet \" & Target.SubAddress & \" \" & Target.Range.Address(0, 0)
End Sub
", "Private WithEvents App As Application
Private Sub Workbook_Open()
 Set App = Application
End Sub
Private Sub Workbook_SheetFollowHyperlink(ByVal Sh As Object, ByVal Target As Hyperlink)
 Note \"book \" & Sh.Name & \" \" & Target.TextToDisplay
End Sub
Private Sub App_SheetFollowHyperlink(ByVal Sh As Object, ByVal Target As Hyperlink)
 Note \"app \" & Target.Name
End Sub
");
    let WorkbookReply::Answer(answer) = bench.summary().unwrap() else { panic!() };
    assert_eq!(query::Summary::decode(answer).unwrap().body.heard_clicks, HeardClicks { links: true, ..HeardClicks::default() });
    let at = {
        let mut session = bench.session.borrow_mut();
        let sheet = session.host().sheets()[0].id();
        let at = CellKey::new(sheet, 2, 2).unwrap();
        let link = calc_doc_model::ReviewLink {
            area: calc_host::value::GridArea::cell(at),
            location: Some("Cases!D1".into()),
            display: Some("There".into()),
            source: None,
            target: None,
            tooltip: None,
        };
        session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::ReviewLinks { sheet, links: vec![link] }] });
        at
    };
    let follow = |at: CellKey| {
        let workbook = bench.session.borrow().host().skin_stamp().workbook;
        bench.ask(WorkbookRequest::TellLinkFollowed { workbook, at: Key::of(at) }).unwrap();
        bench.settle();
    };
    follow(at);
    follow(CellKey::new(at.sheet(), 5, 5).unwrap());
    assert_eq!(bench.column(4), ["sheet Cases!D1 B2", "book Cases ", "app There"]);
    bench.runs("Follow");
    assert_eq!(bench.column(4), ["sheet Cases!D1 B2", "book Cases ", "app There", "D1"]);
    assert!(bench.failures().is_empty(), "{:?}", bench.failures());
}

/// A web address that a macro follows is shown to the person, and the page opens it when they agree. The macro goes on
/// either way.
#[test]
fn a_macro_asks_before_it_opens_a_web_address() {
    let bench = Bench::trusted("Public Sub Visit()
 ThisWorkbook.FollowHyperlink \"https://example.com/help?q=1\", \"top\"
 Range(\"A1\").Value = \"on\"
 ThisWorkbook.FollowHyperlink \"mailto:someone@example.com\"
 Range(\"A2\").Value = \"end\"
End Sub
", "", "");
    let (run, _) = bench.start("Visit");
    for (address, choice) in [("https://example.com/help?q=1#top", 0), ("mailto:someone@example.com", 1)] {
        let prompt = bench.prompt();
        let SurfaceBody::Alert(alert) = &prompt.body else { panic!("{prompt:?}") };
        assert_eq!(alert.opens.as_deref(), Some(address));
        assert!(alert.text.ends_with(address), "{}", alert.text);
        assert_eq!(alert.default, alert.choices[0].code);
        bench.choose(&prompt, choice);
    }
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.column(1), ["on", "end"]);
}

/// Three `Application` variables, the one set last first. The second clears a variable and then asks: it goes
/// on as itself, and the third hears the event once, whichever variable was cleared.
#[test]
fn a_waiting_application_handler_goes_on_though_a_variable_was_cleared() {
    for cleared in ["Three", "Two"] {
        let bench = Bench::trusted(LOG, "", &format!("Private WithEvents One As Application
Private WithEvents Two As Application
Private WithEvents Three As Application
Private Sub Workbook_Open()
 Set One = Application
 Set Two = Application
 Set Three = Application
End Sub
Private Sub One_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)
 Note \"one\"
End Sub
Private Sub Two_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)
 Dim place As String
 place = Target.Address
 Set {cleared} = Nothing
 Note \"two \" & MsgBox(\"Two\") & \" \" & place
End Sub
Private Sub Three_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)
 Note \"three\"
End Sub
"));
        let at = CellKey::new(bench.sheet().id(), 3, 2).unwrap();
        bench.session.borrow_mut().dispatch(calc_host::SkinIntent::Select(calc_host::Selection::cell(at)));
        bench.host.show_waiting_prompt();
        assert_eq!(bench.column(4), ["three"], "{cleared}");
        bench.press("Two", 1);
        assert_eq!(bench.column(4), ["three", "two 1 $B$3", "one"], "{cleared}");
        assert!(bench.failures().is_empty() && !bench.runtime.macro_waits(), "{cleared} {:?}", bench.failures());
    }
}

/// What `Workbook_Open` writes may call the workbook's own functions.
#[test]
fn a_formula_written_at_open_calls_the_workbooks_function() {
    let function = "Public Function Twice(ByVal n As Double) As Double\n Twice = n * 2\nEnd Function\n";
    for ask in ["", " MsgBox \"Open\"\n"] {
        let bench = Bench::trusted(function, "", &format!("Private Sub Workbook_Open()
 Range(\"A1\").Formula = \"=Twice(4)\"
{ask} Range(\"A2\").Formula = \"=Twice(A1)\"
 Range(\"B1\").Value2 = Range(\"A1\").Text
End Sub
"));
        if !ask.is_empty() {
            bench.press("Open", 1);
        }
        bench.settle();
        assert_eq!([bench.cell(1, 1), bench.cell(2, 1), bench.cell(1, 2)], ["8", "16", "8"], "{ask:?} {:?}", bench.failures());
    }
}

thread_local!(static AHEAD: Cell<f64> = const { Cell::new(0.0) });

/// The machine's clock, which VBA's `Now` reads too. A test can put its next reading ahead.
fn clock() -> Option<f64> {
    calc_host_vba::files::native_vba_clock()().map(|now| now + AHEAD.take())
}

impl Bench {
    /// The tick every carrier gives its hosts.
    fn tick(&self) -> bool {
        self.host.advance_model_clock(std::time::Duration::from_millis(50))
    }
    /// A tick two hours later, when a wait of an hour is over.
    fn tick_later(&self) -> bool {
        self.tick_after(2.0 / 24.0)
    }
    fn tick_after(&self, days: f64) -> bool {
        AHEAD.set(days);
        self.tick()
    }
    /// The box that says until when the macro waits, with its two choices.
    fn waiting_box(&self, procedure: &str) -> SurfaceRequest {
        assert!(self.tick(), "the box is new");
        let prompt = self.prompt();
        let SurfaceBody::Alert(alert) = &prompt.body else { panic!("{prompt:?}") };
        assert!(alert.text.starts_with(&format!("{procedure} is waiting until ")), "{}", alert.text);
        assert_eq!(alert.choices.iter().map(|choice| choice.label.as_str()).collect::<Vec<_>>(), ["Keep waiting", "Stop"]);
        assert_eq!(alert.default, alert.choices[0].code, "Enter does not stop it");
        prompt
    }
    fn choose(&self, prompt: &SurfaceRequest, choice: usize) {
        let SurfaceBody::Alert(alert) = &prompt.body else { panic!("{prompt:?}") };
        self.answer(prompt, SurfaceAnswer::Choice(alert.choices[choice].code)).unwrap();
    }
}

/// dc-hgdyh: `Application.Wait` parks the run as a prompt does. The page keeps reading, nothing is asked, and the
/// carrier's clock tick takes the run on once the time has come.
#[test]
fn an_auto_open_that_waits_goes_on_when_the_clock_reaches_it() {
    let bench = Bench::timed(
        "Public Sub Auto_Open()\n Range(\"A1\").Value2 = \"before\"\n Range(\"A2\").Value2 = TypeName(Application.Wait(Now() + TimeValue(\"0:00:09\")))\n Range(\"A3\").Value2 = \"after\"\nEnd Sub\n",
        clock,
    );
    assert!(bench.runtime.macro_waits(), "{:?}", bench.failures());
    assert_eq!((bench.cell(1, 1), bench.cell(2, 1)), ("before".into(), "".into()));
    assert!(bench.host.open_surfaces().is_empty(), "nobody is asked");
    assert!(bench.summary().is_ok(), "the page still reads");
    let refused = bench.enter(5, 5, "1");
    assert!(matches!(&refused, Err(Refusal::Excel { reason }) if reason.contains("waiting until")), "{refused:?}");
    assert!(!bench.tick() && bench.cell(3, 1).is_empty(), "it is not time yet");
    assert!(bench.tick_later(), "the run went on");
    assert_eq!((bench.cell(2, 1), bench.cell(3, 1)), ("Boolean".into(), "after".into()));
    assert!(!bench.tick() && !bench.runtime.macro_waits() && bench.failures().is_empty(), "{:?}", bench.failures());
    assert!(bench.enter(5, 5, "1").is_ok());
}

const WAITS: &str = "Public Sub Steps()
 Dim row As Long
 For row = 1 To 2
  Application.Wait Now() + TimeValue(\"0:00:09\")
  Cells(row, 1).Value2 = row
 Next
 Range(\"B1\").Value2 = MsgBox(\"Done\")
End Sub
Public Sub Past()
 Range(\"A1\").Value2 = \"past \" & Application.Wait(Now() - 1) & Application.Wait(Date) & Application.Wait(1)
 Range(\"A2\").Value2 = \"text \" & Application.Wait(CStr(Now() - TimeValue(\"0:00:01\"))) & Application.Wait(\"1\")
 Range(\"A3\").Value2 = \"none \" & Application.Wait(Null) & Application.Wait(-1) & Application.Wait(True)
 Range(\"A4\").Value2 = \"no date\" & Failure(\"no date\") & Failure(\"\") & Failure(CVErr(2042))
End Sub
Private Function Failure(ByVal time As Variant) As String
 On Error Resume Next
 Application.Wait time
 Failure = \" \" & Err.Number
End Function
Public Sub Tomorrow(): Application.Wait TimeValue(Format(Now() - TimeValue(\"0:01:00\"), \"hh:nn:ss\")): Range(\"A1\").Value2 = 1: End Sub
Public Sub TomorrowText(): Application.Wait Format(Now() - TimeValue(\"0:01:00\"), \"hh:nn:ss\"): Range(\"A1\").Value2 = 1: End Sub
Public Sub Midnight(): Application.Wait 0: Range(\"A1\").Value2 = 1: End Sub
Public Sub MidnightEmpty(): Application.Wait Empty: Range(\"A1\").Value2 = 1: End Sub
Public Sub Hour()
 Range(\"A1\").Value2 = \"before\"
 Application.Wait Now() + TimeValue(\"1:00:00\")
 Range(\"A2\").Value2 = \"after\"
End Sub
Public Sub Changes()
 Range(\"D1\").Value2 = 1
 Range(\"A1\").Value2 = \"after the handler\"
End Sub
";

/// A waiting macro the page asked for reports once, at its end, and a prompt after the wait is the page's.
#[test]
fn a_macro_waits_twice_and_then_asks() {
    let bench = Bench::timed(WAITS, clock);
    let (run, reply) = bench.start("Steps");
    assert!(reply.is_none(), "{reply:?}");
    for row in 1..=2 {
        assert!(!bench.tick() && bench.cell(row, 1).is_empty());
        assert!(bench.tick_later());
        assert_eq!(bench.cell(row, 1), row.to_string());
    }
    let prompt = bench.prompt();
    bench.answer(&prompt, SurfaceAnswer::Button(1)).unwrap();
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!(bench.cell(1, 2), "1");
}

#[test]
fn a_time_already_past_does_not_wait() {
    let bench = Bench::timed(WAITS, clock);
    let (_, reply) = bench.start("Past");
    assert!(matches!(&reply, Some(Message::WorkbookReply(WorkbookReply::MacroRun(run))) if run.error.is_none()), "{reply:?}");
    // Excel 16.0 build 20625, 2026-12-22 (the bang1 Windows lane's answers-wait.json).
    let want = ["past TrueTrueTrue", "text TrueTrue", "none TrueTrueTrue", "no date 1004 1004 1004"];
    assert_eq!([1, 2, 3, 4].map(|row| bench.cell(row, 1)), want);
}

/// A time without a date that has gone by today is tomorrow's: Excel 16.0 build 20625 was still waiting after 45 seconds
/// for a minute ago, as a Date and as text, and for 0 and Empty.
#[test]
fn a_time_of_day_already_past_waits_for_tomorrow() {
    for procedure in ["Tomorrow", "TomorrowText", "Midnight", "MidnightEmpty"] {
        let bench = Bench::timed(WAITS, clock);
        let (run, reply) = bench.start(procedure);
        assert!(reply.is_none(), "{procedure}: {reply:?}");
        assert!(bench.runtime.macro_waits() && bench.cell(1, 1).is_empty(), "{procedure}");
        assert!(bench.tick_after(1.01), "{procedure}");
        assert_eq!(bench.finished(run).unwrap().error, None, "{procedure}");
        assert_eq!(bench.cell(1, 1), "1", "{procedure}");
    }
}

/// A wait can last until tomorrow, so the person can stop it. What the macro did before stays.
#[test]
fn a_long_wait_can_be_stopped() {
    let bench = Bench::timed(WAITS, clock);
    let (run, reply) = bench.start("Hour");
    assert!(reply.is_none(), "{reply:?}");
    let shown = bench.waiting_box("Module1.Hour");
    assert!(!bench.tick(), "it is shown once");
    bench.choose(&shown, 0);
    assert!(bench.runtime.macro_waits());
    let shown = bench.waiting_box("Module1.Hour");
    bench.choose(&shown, 1);
    assert!(matches!(bench.finished(run), Err(Refusal::Excel { reason }) if reason.contains("was stopped")));
    assert!(!bench.runtime.macro_waits() && bench.host.open_surfaces().is_empty() && !bench.tick_later());
    assert_eq!((bench.cell(1, 1), bench.cell(2, 1)), ("before".into(), "".into()));
    assert!(bench.enter(5, 5, "1").is_ok());
}

/// The box of a long wait goes when the time comes, and a page that reloads gets it again. An Auto_Open can be stopped too.
#[test]
fn the_box_of_a_long_wait_goes_with_the_wait_and_comes_back_to_a_new_page() {
    let auto = WAITS.replace("Public Sub Hour()", "Public Sub Auto_Open()");
    let bench = Bench::timed(&auto, clock);
    let first = bench.waiting_box("Module1.Auto_Open");
    bench.page.welcome().unwrap();
    assert!(bench.runtime.macro_waits());
    let second = bench.waiting_box("Module1.Auto_Open");
    assert_ne!(first.id, second.id);
    assert!(bench.tick_later());
    let closed = |message: &Message| matches!(message, Message::Surface(SurfaceMessage::Cancel { id, .. }) if *id == second.id);
    assert!(bench.packets().iter().any(|(_, message)| closed(message)));
    assert!(bench.host.open_surfaces().is_empty() && !bench.runtime.macro_waits());
    assert_eq!((bench.cell(1, 1), bench.cell(2, 1)), ("before".into(), "after".into()));

    let bench = Bench::timed(&auto, clock);
    let shown = bench.waiting_box("Module1.Auto_Open");
    bench.choose(&shown, 1);
    assert!(!bench.runtime.macro_waits() && bench.host.open_surfaces().is_empty() && !bench.tick_later());
    assert_eq!((bench.cell(1, 1), bench.cell(2, 1)), ("before".into(), "".into()));
}

/// The page that asked for the macro reloads during the wait: the macro goes on, and nobody is told of its end.
#[test]
fn a_page_that_leaves_does_not_end_a_wait() {
    let bench = Bench::timed(WAITS, clock);
    let (run, _) = bench.start("Steps");
    bench.page.welcome().unwrap();
    assert!(bench.runtime.macro_waits());
    for _ in 0..2 {
        assert!(bench.tick_later());
    }
    let prompt = bench.prompt();
    bench.answer(&prompt, SurfaceAnswer::Button(1)).unwrap();
    assert!(bench.packets().iter().all(|(request, _)| *request != run), "the new client did not ask for the run");
    assert_eq!((bench.cell(2, 1), bench.cell(1, 2)), ("2".into(), "1".into()));
    assert!(!bench.runtime.macro_waits());
}

/// `Application.Wait` in the handler of an event that a macro raised.
#[test]
fn a_wait_in_an_event_handler_parks_the_macro_that_raised_it() {
    let bench = Bench::timed_with_sheet(
        WAITS,
        "Private Sub Worksheet_Change(ByVal Target As Range)\n If Target.Address = \"$D$1\" Then Application.Wait Now() + TimeValue(\"0:00:09\"): Range(\"D2\").Value2 = \"waited\"\nEnd Sub\n",
        clock,
    );
    let (run, reply) = bench.start("Changes");
    assert!(reply.is_none(), "{reply:?}");
    assert!(!bench.tick() && bench.cell(1, 1).is_empty());
    assert!(bench.tick_later());
    assert_eq!((bench.cell(2, 4), bench.cell(1, 1)), ("waited".into(), "after the handler".into()));
    assert_eq!(bench.finished(run).unwrap().error, None);
}

/// An ordinary loop over many rows ends by itself: it needs more than a few hundred thousand steps.
#[test]
fn a_long_loop_runs_to_its_end() {
    let bench = Bench::trusted(
        "Public Sub Rows()\r\n Dim r As Long, n As Long, t As Double\r\n \
         For r = 1 To 300000\r\n If r Mod 3 = 0 Then n = n + 1 Else t = t + r\r\n Next r\r\n \
         Range(\"A1\").Value = n\r\nEnd Sub\r\n",
        "",
        "",
    );
    let (_, ended) = bench.start("Rows");
    let Some(Message::WorkbookReply(WorkbookReply::MacroRun(run))) = ended else { panic!("{ended:?}") };
    assert_eq!(run.error, None);
    assert_eq!(bench.cell(1, 1), "100000");
}

/// dc-jpzps: a run that takes long shows a box that stops it. `Application.EnableCancelKey` decides how, as Esc does.
#[test]
fn a_long_run_can_be_stopped() {
    let bench = Bench::timed(
        "Public Sub Endless()\r\n Range(\"A1\").Value2 = \"before\"\r\n Do\r\n Loop\r\nEnd Sub\r\n\
         Public Sub Handled()\r\n Application.EnableCancelKey = xlErrorHandler\r\n On Error GoTo Stopped\r\n Do\r\n Loop\r\n\
         Stopped:\r\n Range(\"A2\").Value2 = Err.Number\r\nEnd Sub\r\n",
        || Some(46_000.0 + AHEAD.get()),
    );
    let boxes = || bench.packets().iter().any(|(_, message)| matches!(message, Message::Surface(_)));
    let long_run = |procedure: &str| {
        AHEAD.set(0.0);
        let (run, reply) = bench.start(procedure);
        assert!(reply.is_none(), "{reply:?}");
        assert!(bench.host.has_pending_calculation() && bench.host.advance());
        assert!(!boxes(), "no box yet");
        assert!(bench.enter(5, 5, "1").is_err(), "the macro has the workbook");
        AHEAD.set(1.0);
        assert!(bench.host.advance());
        let shown = bench.prompt();
        let SurfaceBody::Alert(alert) = &shown.body else { panic!("{shown:?}") };
        assert_eq!(alert.text, format!("Module1.{procedure} is running. Press Esc to stop it."));
        assert!(bench.host.advance() && !boxes(), "one box");
        bench.choose(&shown, 0);
        bench.settle();
        assert!(!bench.runtime.macro_waits() && bench.host.open_surfaces().is_empty());
        run
    };
    let run = long_run("Endless");
    let stopped = bench.finished(run);
    assert!(matches!(&stopped, Err(Refusal::Excel { reason }) if reason == "Module1.Endless was stopped."), "{stopped:?}");
    let run = long_run("Handled");
    assert_eq!(bench.finished(run).unwrap().error, None);
    assert_eq!((bench.cell(1, 1), bench.cell(2, 1)), ("before".into(), "18".into()));
    assert!(bench.enter(5, 5, "1").is_ok());
}

/// The handler of an edit takes as many turns as it needs.
#[test]
fn a_long_handler_runs_to_its_end() {
    let bench = Bench::trusted(
        "",
        "Private Sub Worksheet_Change(ByVal Target As Range)\r\n Dim r As Long\r\n If Target.Address <> \"$D$1\" Then Exit Sub\r\n \
         For r = 1 To 8000000\r\n Next r\r\n Range(\"A1\").Value2 = r\r\nEnd Sub\r\n",
        "",
    );
    bench.enter(1, 4, "1").unwrap();
    assert!(bench.runtime.macro_waits() && bench.host.has_pending_calculation(), "{:?} {}", bench.failures(), bench.cell(1, 1));
    bench.settle();
    assert_eq!((bench.cell(1, 1), bench.failures()), ("8000001".into(), Vec::new()));
    assert!(!bench.runtime.macro_waits());
}

/// A person's choice in a Forms control goes to its linked cell, or stays in the control.
#[test]
fn a_person_uses_the_form_controls_on_a_sheet() {
    let file = include_bytes!("../../calc-doc/tests/fixtures/drawing/form-controls.xlsx").to_vec();
    let bench = Bench::with_file(calc_skin_host::MacroCarrier::Page, file, HostRuntime::new());
    let mut told = Vec::new();
    for (name, how) in [
        ("Check Box 2", ObjectUse::Press),
        ("Option Button 3", ObjectUse::Press),
        ("Option Button 4", ObjectUse::Press),
        ("List Box 5", ObjectUse::Choose(1)),
        ("List Box 5", ObjectUse::Choose(99)),
        ("Scroll Bar 6", ObjectUse::Step(1)),
        ("Scroll Bar 6", ObjectUse::Page(-1)),
        ("Scroll Bar 6", ObjectUse::Value(1_000_000)),
        ("Spinner 7", ObjectUse::Step(-1)),
        ("Drop Down 8", ObjectUse::Choose(2)),
        ("Option Button 12", ObjectUse::Press),
    ] {
        bench.use_object(name, how).unwrap();
        told.push(format!("{name}: {}", bench.form_control(name)));
    }
    assert_eq!(told, [
        "Check Box 2: Unchecked None 0",
        "Option Button 3: Checked None 1",
        "Option Button 4: Checked None 0",
        "List Box 5: Unchecked Some(0) 1",
        "List Box 5: Unchecked Some(0) 1",
        "Scroll Bar 6: Unchecked None 31",
        "Scroll Bar 6: Unchecked None 21",
        "Scroll Bar 6: Unchecked None 100",
        "Spinner 7: Unchecked None 4",
        "Drop Down 8: Unchecked Some(1) 2",
        "Option Button 12: Checked None 0",
    ]);
    // The option buttons of a group share the cell that one of them names.
    let linked: Vec<_> = (2..=8).map(|row| bench.cell(row, 2)).collect();
    assert_eq!(linked, ["FALSE", "2", "1", "100", "4", "2", "2"]);
}

/// A click on a button, or on a drawing, runs its macro, which knows what was clicked and may ask something first.
#[test]
fn a_click_runs_the_macro_of_an_object() {
    let source = "Sub Clicked()\n Dim Answer As Long\n Answer = MsgBox(\"Go on?\", vbYesNo)\n Range(\"A1\").Value2 = Application.Caller\n Range(\"A2\").Value2 = Answer\nEnd Sub\n\
        Sub Quick()\n Range(\"A3\").Value2 = Application.Caller\nEnd Sub\n\
        Sub Named(ByVal Row As Long, Text As String)\n Cells(Row, 1).Value2 = Text & Application.Caller\n End\nEnd Sub\n";
    let bench = Bench::trusted(source, "", "");
    let sheet = bench.sheet().id();
    let at = |column, row| calc_doc_model::DrawingPoint { column, column_offset: 0, row, row_offset: 0 };
    let control = |row, name: &str, kind: &str, assigned: &str| calc_doc_model::FormControl {
        id: 1025 + row,
        name: name.into(),
        anchor: calc_doc_model::ChartAnchor::TwoCell { from: at(2, row), to: at(4, row + 1) },
        edit_as: None,
        kind: kind.into(),
        caption: Some(name.into()),
        hidden: false,
        checked: None,
        link: None,
        range: None,
        value: None,
        min: None,
        max: None,
        increment: None,
        page: None,
        selected: None,
        drop_lines: None,
        horizontal: false,
        flat: false,
        macro_name: Some(assigned.into()),
        prints: true,
        locked: true,
        disabled: false,
        description: None,
        lock_aspect: false,
        look: Default::default(),
        list: Default::default(),
    };
    let controls = vec![control(1, "Go", "Button", "[0]!Clicked"), control(3, "Tick", "CheckBox", "Quick"), control(5, "Lost", "Button", "[0]!Gone"),
        control(7, "Add", "Button", "[0]!'Named 4, \"by \"'"), control(9, "Few", "Button", "[0]!'Named 4'"), control(11, "Kept", "Button", "[0]!_xludf.Quick"),
        control(13, "Tool", "Button", "[0]!Addin.Clicked")];
    let edit = calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Controls { sheet, controls }] };
    assert!(bench.session.borrow_mut().dispatch(edit).accepted());

    bench.use_object("Go", ObjectUse::Press).unwrap();
    assert_eq!(bench.cell(1, 1), "");
    bench.press("Go on?", 6);
    assert_eq!([bench.cell(1, 1), bench.cell(2, 1)], ["Go", "6"]);
    bench.use_object("Tick", ObjectUse::Press).unwrap();
    assert_eq!(bench.cell(3, 1), "Tick");
    assert!(bench.form_control("Tick").starts_with("Checked"));
    for lost in ["Lost", "Few"] {
        assert!(matches!(bench.use_object(lost, ObjectUse::Press), Err(Refusal::Excel { .. })));
    }
    // The macro ends with End, which is no failure.
    bench.use_object("Add", ObjectUse::Press).unwrap();
    assert_eq!(bench.cell(4, 1), "by Add");
    // Excel's file format marks a macro whose name could be a later function's.
    bench.use_object("Kept", ObjectUse::Press).unwrap();
    assert_eq!(bench.cell(3, 1), "Kept");
    // A command of an add-in runs when the program has time.
    struct Commands(RefCell<Vec<String>>);
    impl calc_host::automation::AddinCommands for Commands {
        fn knows(&self, name: &str) -> bool {
            name.eq_ignore_ascii_case("ADDIN.CLICKED")
        }
        fn run(&self, name: &str) -> Result<(), String> {
            self.0.borrow_mut().push(name.to_owned());
            Ok(())
        }
    }
    let commands = Rc::new(Commands(RefCell::default()));
    bench.runtime.set_addin_commands(commands.clone());
    bench.use_object("Tool", ObjectUse::Press).unwrap();
    let _ = bench.runtime.run_due_scheduled_macro(true);
    assert_eq!(*commands.0.borrow(), ["Addin.Clicked"]);
    assert_eq!(bench.failures(), Vec::<String>::new());
}

/// While nobody has decided about the file's macros, a press on a button says that they are off. The same press works once
/// the person let them run, on an ActiveX control too.
#[test]
fn a_press_while_the_macros_are_off_works_once_they_run() {
    let off = || Err(Refusal::Invalid { reason: MACRO_IS_OFF.into() });
    let opened = |file: &[u8]| {
        Bench::under(MacroPolicy::default(), calc_skin_host::MacroCarrier::Page, file.to_vec(), HostRuntime::new())
    };
    let guarded = |bench: &Bench| {
        let workbook = bench.session.borrow().host().skin_stamp().workbook;
        let level = Some(MacroSecurity::Guarded);
        bench.ask(WorkbookRequest::Run(Operation::SetWorkbookMacros { workbook, level, unblock: false })).unwrap();
        bench.settle();
    };
    let bench = opened(include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/sheet-buttons.xlsm"));
    let shape = |bench: &Bench, name: &str| {
        let query = query::Objects { sheet: bench.sheet() };
        let answer = query::Objects::decode(WorkbookPort::ask(&bench.page, query.request(), BUDGET).unwrap()).unwrap();
        answer.body.drawings.into_iter().find(|drawing| drawing.name == name).expect("the drawing")
    };
    let press = |bench: &Bench, object| {
        let workbook = bench.session.borrow().host().skin_stamp().workbook;
        bench.ask(WorkbookRequest::Run(Operation::UseObject { workbook, sheet: bench.sheet(), object, how: ObjectUse::Press }))
    };
    let badge = shape(&bench, "Badge").id;
    assert_eq!(press(&bench, badge), off());
    assert_eq!(bench.use_object("Go", ObjectUse::Press), off());
    assert_eq!((bench.cell(1, 1), bench.cell(3, 1)), (String::new(), String::new()));
    guarded(&bench);
    press(&bench, badge).unwrap();
    assert_eq!(bench.cell(3, 1), "Badge");

    let bench = opened(include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/sheet-controls.xlsm"));
    let button = shape(&bench, "RunButton");
    assert!(button.has_macro && button.control.is_none());
    assert_eq!(press(&bench, button.id), off());
    assert_eq!(bench.cell(1, 1), "");
    guarded(&bench);
    let runs = shape(&bench, "RunButton");
    assert!(!runs.has_macro && runs.control.is_some());
    press(&bench, button.id).unwrap();
    bench.settle();
    assert_ne!(bench.cell(1, 1), "");
    assert_eq!(bench.failures(), Vec::<String>::new());
}

/// Excel 16.0, a person's clicks on three Forms buttons on 29 December 2026 (dc-zu9zr): the bare name of a Sub in the
/// sheet's own module isn't found, the name with its module and a standard module's Sub run, and `Application.Caller` is
/// the button's name.
#[test]
fn dc_zu9zr_a_click_on_a_forms_button_finds_its_macro_as_excel_does() {
    let module = "Sub Make()\n Dim Number, Action\n For Each Action In Array(\"SheetAction\", \"Sheet1.SheetAction\", \"StandardAction\")\n\
         Number = Number + 1\n With ActiveSheet.Buttons.Add(200, 40 * Number, 90, 24)\n .Name = \"Button \" & Number\n .OnAction = ThisWorkbook.Name & \"!\" & Action\n End With\n Next\nEnd Sub\n\
         Sub StandardAction()\n Range(\"B1\").Value = Val(Range(\"B1\").Value) + 1\n Range(\"B2\").Value = TypeName(Application.Caller)\n\
         Range(\"B3\").Value = Application.Caller\nEnd Sub\n";
    let sheet = "Public Sub SheetAction()\n Range(\"A1\").Value = Val(Range(\"A1\").Value) + 1\n Range(\"A2\").Value = TypeName(Application.Caller)\n\
         Range(\"A3\").Value = Application.Caller\nEnd Sub\n";
    let bench = Bench::trusted(module, sheet, "");
    bench.start("Make");
    bench.settle();
    let column = |column| [1, 2, 3].map(|row| bench.cell(row, column));
    let refused = format!("{:?}", bench.use_object("Button 1", ObjectUse::Press).expect_err("the bare name"));
    let why = "!SheetAction'. The macro may not be available in this workbook or all macros may be disabled.";
    assert!(refused.contains("Cannot run the macro '") && refused.contains(why) && !refused.contains("[0]"), "{refused}");
    assert_eq!(column(1), ["", "", ""]);
    bench.use_object("Button 2", ObjectUse::Press).unwrap();
    bench.use_object("Button 3", ObjectUse::Press).unwrap();
    assert_eq!((column(1), column(2)), (["1", "String", "Button 2"].map(String::from), ["1", "String", "Button 3"].map(String::from)));
}

/// An object inside a group runs its own macro, and what a click on the group's other objects runs is the group's.
#[test]
fn a_click_runs_the_macro_of_an_object_in_a_group() {
    let source = "Sub Draw()\n Dim Number\n For Number = 1 To 2\n ActiveSheet.Shapes.AddShape(1, 10, 40 * Number, 50, 20).Name = \"Part\" & Number\n Next\n\
         ActiveSheet.Shapes(\"Part2\").OnAction = \"Clicked\"\n\
         ActiveSheet.Shapes.Range(Array(\"Part1\", \"Part2\")).Group.Name = \"Both\"\nEnd Sub\n\
        Sub Clicked()\n Range(\"A1\").Value2 = Application.Caller\nEnd Sub\n";
    let bench = Bench::trusted(source, "", "");
    bench.start("Draw");
    bench.settle();
    let sheet = bench.sheet();
    let query = query::Objects { sheet };
    let answer = query::Objects::decode(WorkbookPort::ask(&bench.page, query.request(), BUDGET).unwrap()).unwrap();
    let group = answer.body.drawings.into_iter().find(|drawing| drawing.name == "Both").expect("the group");
    assert!(!group.has_macro);
    let runs: Vec<_> = group.appearance.unwrap().children.iter().map(|child| child.runs).collect();
    let [None, Some(object)] = runs[..] else { panic!("{runs:?}") };
    let workbook = bench.session.borrow().host().skin_stamp().workbook;
    bench.ask(WorkbookRequest::Run(Operation::UseObject { workbook, sheet, object, how: ObjectUse::Press })).unwrap();
    bench.settle();
    assert_eq!(bench.cell(1, 1), "Part2");
    assert_eq!(bench.failures(), Vec::<String>::new());
}

/// Code that sets a control's `Left` or `Width` moves it on the sheet.
#[test]
fn code_moves_a_control_on_a_sheet() {
    let file = include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/sheet-controls.xlsm");
    let source = "Private Sub RunButton_Click()\n Words.Left = 30\n OLEObjects(\"Words\").Width = 150\nEnd Sub\n";
    let file = vba_project::replace_sources(file, &[("Sheet1", source)]);
    let bench = Bench::with_file(calc_skin_host::MacroCarrier::Page, file, HostRuntime::new());
    let sheet = bench.sheet();
    let frame = || {
        let query = query::Objects { sheet };
        let answer = query::Objects::decode(WorkbookPort::ask(&bench.page, query.request(), BUDGET).unwrap()).unwrap();
        answer.body.drawings.into_iter().find(|drawing| drawing.name == "Words").unwrap().frame.unwrap()
    };
    // The file says neither that it moves nor that it grows with its cells, so it has a place on the sheet.
    assert_eq!(frame(), calc_skin::ObjectFrame::Absolute { x: 64.0, y: 40.0, width: 128.0, height: 20.0 });
    for action in [ControlMouse::Down, ControlMouse::Up] {
        let workbook = bench.session.borrow().host().skin_stamp().workbook;
        let input = ControlInput::Mouse { action, x: 10.0, y: 6.0, button: 1, shift: 0 };
        bench.send(WorkbookRequest::Run(Operation::ControlInput { workbook, sheet, control: "RunButton".into(), input }));
        bench.settle();
    }
    assert_eq!(bench.failures(), Vec::<String>::new());
    let calc_skin::ObjectFrame::Absolute { x, width, .. } = frame() else { panic!("{:?}", frame()) };
    assert_eq!((x, width), (40.0, 200.0));
}


/// A control that a macro puts on a sheet shows itself, and its events run once that macro has ended (dc-m2mm5).
#[test]
fn a_macro_puts_a_button_on_the_sheet() {
    let file = include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/sheet-controls.xlsm");
    let source = "Private Sub RunButton_Click()\n Me.OLEObjects.Add \"Forms.CommandButton.1\", Left:=300, Top:=30, Width:=90, Height:=30\nEnd Sub\n\
                  Private Sub CommandButton1_Click()\n Range(\"F30\").Value = CommandButton1.Caption & Range(\"F30\").Value\nEnd Sub\n";
    let file = vba_project::replace_sources(file, &[("Sheet1", source)]);
    let bench = Bench::with_file(calc_skin_host::MacroCarrier::Page, file, HostRuntime::new());
    let sheet = bench.sheet();
    let press = |control: &str| {
        for action in [ControlMouse::Down, ControlMouse::Up] {
            let workbook = bench.session.borrow().host().skin_stamp().workbook;
            let input = ControlInput::Mouse { action, x: 10.0, y: 6.0, button: 1, shift: 0 };
            bench.send(WorkbookRequest::Run(Operation::ControlInput { workbook, sheet, control: control.into(), input }));
            bench.settle();
        }
    };
    press("RunButton");
    let query = query::Objects { sheet };
    let answer = query::Objects::decode(WorkbookPort::ask(&bench.page, query.request(), BUDGET).unwrap()).unwrap();
    let made = answer.body.drawings.into_iter().find(|drawing| drawing.name == "CommandButton1").expect("the new button");
    assert!(made.control.is_some_and(|control| control.picture.starts_with("data:image/svg+xml;base64,")));
    press("CommandButton1");
    press("CommandButton1");
    assert_eq!(bench.cell(30, 6), "CommandButton1CommandButton1");
    assert_eq!(bench.failures(), Vec::<String>::new());
}

/// The ActiveX controls on a sheet come with their own picture, and take the person's input. A handler that asks waits
/// for the answer.
#[test]
fn a_person_uses_the_controls_on_a_sheet() {
    let file = include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/sheet-controls.xlsm").to_vec();
    let bench = Bench::with_file(calc_skin_host::MacroCarrier::Page, file, HostRuntime::new());
    let sheet = bench.sheet();
    let live = |name: &str| {
        let query = query::Objects { sheet };
        let answer = query::Objects::decode(WorkbookPort::ask(&bench.page, query.request(), BUDGET).unwrap()).unwrap();
        let drawing = answer.body.drawings.into_iter().find(|drawing| drawing.name == name).expect("the control");
        *drawing.control.expect("a control that works")
    };
    let send = |control: &str, input: ControlInput| {
        let workbook = bench.session.borrow().host().skin_stamp().workbook;
        bench.send(WorkbookRequest::Run(Operation::ControlInput { workbook, sheet, control: control.into(), input })).1
    };
    let press = |control: &str| {
        for action in [ControlMouse::Down, ControlMouse::Up] {
            send(control, ControlInput::Mouse { action, x: 10.0, y: 6.0, button: 1, shift: 0 });
            bench.settle();
        }
    };
    let first = live("RunButton");
    assert!(first.picture.starts_with("data:image/svg+xml;base64,") && !first.focused, "{first:?}");
    press("RunButton");
    assert_eq!(bench.cell(1, 1), "1");
    let pressed = live("RunButton");
    assert!(pressed.focused && pressed.picture != first.picture);

    press("Words");
    send("Words", ControlInput::Text("fig".into()));
    assert_eq!(bench.cell(2, 1), "fig");
    send("Words", ControlInput::Key { down: true, code: 65, shift: 2 });
    send("Words", ControlInput::Key { down: true, code: 67, shift: 2 });
    assert_eq!(live("Words").copied, Some((1, "fig".into())));
    assert!(!live("RunButton").focused);

    press("Ask");
    bench.press("Go on?", 6);
    assert_eq!(bench.cell(4, 1), "6");
    assert_eq!(bench.failures(), Vec::<String>::new());
}

/// An add-in without VBA runs a macro of the workbook that its command works on. The macro can ask the person nothing: the
/// add-in's command can't wait for the answer.
#[test]
fn an_add_in_runs_a_macro_of_the_workbook_on_show() {
    use calc_host::value::{CalcValue, ExcelText};
    let source = format!("{LOG}Public Function Twice(ByVal n As Long) As Long
 Note \"twice\"
 Twice = 2 * n
End Function
Public Sub Asks()
 Note \"asks\"
 MsgBox \"Well?\"
 Note \"not here\"
End Sub
");
    let bench = Bench::trusted(&source, "", "");
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    let run = |name: &str, given: &[CalcValue]| {
        let mut call = vec![CalcValue::number(0.), text("Run"), text("call"), text(""), text(name)];
        call.extend_from_slice(given);
        let mut answer = Vec::new();
        calc_skin_host::AddinMacros::default()
            .run_unseen(&bench.runtime, &mut bench.session.borrow_mut(), MacroSecurity::Unguarded, "Report", |workbook| {
                answer = workbook.object(&call).as_array().unwrap().iter_row_major().cloned().collect();
                Ok(())
            })
            .unwrap();
        answer
    };
    assert_eq!(run("Twice", &[CalcValue::number(21.)])[1], CalcValue::number(42.));
    assert_eq!(run("Module1.Twice", &[CalcValue::number(2.)])[1], CalcValue::number(4.));
    assert_eq!(bench.column(4), ["twice", "twice"]);
    assert_eq!(run("Nothing", &[])[1], CalcValue::number(1004.));
    let asked = run("Asks", &[]);
    assert_eq!(asked[0], text("x"), "{asked:?}");
    assert_eq!(bench.column(4)[2..], ["asks"]);
    bench.restore();
    assert_eq!(bench.column(4), ["twice", "twice"]);
}

/// An add-in's command puts a picture file on the sheet and saves the workbook: it has the computer's files, with the
/// person's rights. `True` is good for an `MsoTriState`, as in Automation. Native-only: a page has no files.
#[test]
fn an_add_ins_command_has_the_computers_files() {
    use calc_host::value::{CalcValue, ExcelText};
    let bench = Bench::trusted("", "", "");
    let folder = std::env::temp_dir().join(format!("dna-calc-addin-files-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let picture = folder.join("dot.gif");
    let dot = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";
    std::fs::write(&picture, dot).unwrap();
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    let number = CalcValue::number;
    let file = |name: &str| text(folder.join(name).to_str().unwrap());
    calc_skin_host::AddinMacros::default()
        .run_unseen(&bench.runtime, &mut bench.session.borrow_mut(), MacroSecurity::Unguarded, "Report", |workbook| {
            let ask = |target: &CalcValue, member: &str, how: &str, given: &[CalcValue]| -> Vec<CalcValue> {
                let call = [&[target.clone(), text(member), text(how), text("")], given].concat();
                workbook.object(&call).as_array().unwrap().iter_row_major().cloned().collect()
            };
            let get = |target: &CalcValue, member: &str| ask(target, member, "get", &[])[1].clone();
            let shapes = get(&get(&number(0.), "ActiveSheet"), "Shapes");
            let put = |name: &str| {
                let (no, yes) = (CalcValue::logical(false), CalcValue::logical(true));
                ask(&shapes, "AddPicture2", "call", &[file(name), no, yes, number(9.), number(8.), number(30.), number(20.), number(0.)])
            };
            assert_eq!(put("dot.gif")[0], text("o:Shape"));
            assert_eq!(get(&shapes, "Count"), number(1.));
            assert_eq!(put("none.gif")[3], text("The specified file wasn't found."));
            let book = get(&number(0.), "ActiveWorkbook");
            assert_eq!(ask(&book, "SaveCopyAs", "call", &[file("copy.xlsx")])[0], text("v"));
            Ok(())
        })
        .unwrap();
    assert!(std::fs::read(folder.join("copy.xlsx")).unwrap().starts_with(b"PK"));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Entries that a macro adds with `CommandBars` reach the page's right-click menus and its Add-ins tab, run their macros
/// once and go with their workbook. A menu that the macro opens itself closes with its choice (dc-1r82v).
#[test]
fn what_macros_add_to_the_command_bars_reaches_the_page() {
    let bench = Bench::trusted(&format!("{LOG}
Public Sub Chosen()
 With Application.CommandBars.ActionControl
  Note .Tag & \" \" & .Caption & \" \" & ActiveCell.Address(0, 0)
 End With
End Sub
Public Sub Boxed()
 With Application.CommandBars.ActionControl
  Note .Caption & \" \" & .Text & \" \" & .ListIndex
 End With
End Sub
Public Sub Asks()
 If MsgBox(\"Sure?\", 4) = 6 Then Note \"sure \" & Application.CommandBars.ActionControl.Tag
End Sub
Public Sub Change()
 CommandBars(\"Cell\").Controls(\"&Stamp this\").Delete
 CommandBars(\"Ply\").Enabled = False
 With CommandBars.Add(\"Mine\", 5, , True)
  With .Controls.Add
   .Caption = \"Picked\": .Tag = \"popup\": .OnAction = \"Chosen\"
  End With
  .ShowPopup 40, 60
 End With
End Sub
"), "", "Private Sub Workbook_Open()
 With Application.CommandBars(\"Cell\").Controls.Add(Type:=1, Before:=1, Temporary:=True)
  .Caption = \"&Stamp this\": .Tag = \"stamp\": .OnAction = \"Chosen\": .FaceId = 19
 End With
 With Application.CommandBars(\"Cell\").Controls.Add(Type:=10, Temporary:=True)
  .Caption = \"More\": .BeginGroup = True: Application.CommandBars(\"Cell\").Controls(3).BeginGroup = True
  With .Controls.Add(1)
   .Caption = \"Ask\": .Tag = \"deep\": .OnAction = \"Asks\": .State = -1
  End With
  .Controls.Add(1).Caption = \"Nothing\"
 End With
 With Application.CommandBars(\"Worksheet Menu Bar\").Controls.Add(Type:=10, Temporary:=True)
  .Caption = \"&Prices\"
  With .Controls.Add(1)
   .Caption = \"Change\": .OnAction = \"Change\"
  End With
 End With
 With Application.CommandBars.Add(\"My bar\", , , True)
  .Visible = True
  .Controls.Add 1, 541
  With .Controls.Add(4)
   .Caption = \"Region\": .AddItem \"North\": .AddItem \"South\": .ListIndex = 1: .OnAction = \"Boxed\"
  End With
  With .Controls.Add(3)
   .Caption = \"Month\": .AddItem \"May\": .AddItem \"June\": .OnAction = \"Boxed\"
  End With
 End With
End Sub
");
    let shown = |controls: &[ContributedControl]| {
        fn line(control: &ContributedControl) -> String {
            let text = |name: &str| match control.props.get(name) {
                Some(SurfaceValue::Text(text)) => text.clone(),
                Some(SurfaceValue::Boolean(on)) => on.to_string(),
                Some(SurfaceValue::Number(number)) => number.to_string(),
                _ => String::new(),
            };
            let inner: Vec<_> = control.children.iter().map(line).collect();
            let off = if text("enabled") == "false" { " off" } else { "" };
            let (own, held) = (text("officeId"), text("text"));
            let own = if own.is_empty() { own } else { format!(" is {own}") };
            let held = if held.is_empty() { held } else { format!("={held}") };
            format!("{} {}{}{own}{held}{off}{}", control.kind, text("label"), text("faceId"), if inner.is_empty() { String::new() } else { format!(" [{}]", inner.join(", ")) })
        }
        controls.iter().map(line).collect::<Vec<_>>().join("; ")
    };
    let held = RefCell::new(std::collections::BTreeMap::new());
    let menus = || {
        let mut held = held.borrow_mut();
        for (_, message) in bench.packets() {
            match message {
                Message::Surface(SurfaceMessage::Open(request)) => {
                    let SurfaceBody::Contribution(body) = request.body else { continue };
                    held.insert(request.id, (request.incarnation, request.revision, body));
                }
                Message::Surface(SurfaceMessage::Update { id, incarnation, revision, patch: SurfacePatch::Contribution(body) }) => {
                    held.insert(id, (incarnation, revision, body));
                }
                Message::Surface(SurfaceMessage::Cancel { id, .. }) => drop(held.remove(&id)),
                _ => {}
            }
        }
        held.values().map(|(_, _, body)| (match &body.placement {
            ContributionPlacement::Context { menu } => menu.clone(),
            _ => "ribbon".into(),
        }, shown(&body.controls))).collect::<std::collections::BTreeMap<_, _>>()
    };
    let use_it = |label: &str, how: Invocation| {
        fn find<'a>(controls: &'a [ContributedControl], label: &str) -> Option<&'a ActionToken> {
            controls.iter().find_map(|control| match control.props.get("label") {
                Some(SurfaceValue::Text(text)) if text == label && control.action.is_some() => control.action.as_ref(),
                _ => find(&control.children, label),
            })
        }
        let held = held.borrow();
        let (id, action) = held.iter().find_map(|(id, (_, _, body))| Some((*id, find(&body.controls, label)?.clone()))).expect("the entry");
        bench.ask(WorkbookRequest::SurfaceInput { id, incarnation: held[&id].0, revision: held[&id].1, input: SurfaceInput::Invoke { action, how } }).unwrap();
        bench.runtime.run_due_scheduled_macro(true).expect("a macro").unwrap();
        bench.settle();
    };
    let press = |label: &str| use_it(label, Invocation::Click);
    assert_eq!(bench.failures(), Vec::<String>::new());
    let mut first = menus();
    assert_eq!(first.remove("ribbon").unwrap(), "tab  [group Menu Commands [menu Prices [button Change]], \
         group Custom Toolbars [button Row Height...541 is 541, comboBox Region=North [item North, item South], dropDown Month [item May, item June]]]");
    assert_eq!(first.remove("ContextMenuCell").unwrap(),
        "contextMenu  [button Stamp this19, separator , menu More [toggleButton Ask, button Nothing], separator ]");
    assert!(first.is_empty(), "{first:?}");
    press("Stamp this");
    assert_eq!(bench.column(4), ["stamp &Stamp this A1"]);
    // A macro that waits at a prompt still knows its button.
    press("Ask");
    bench.host.show_waiting_prompt();
    bench.press("Sure?", 6);
    assert_eq!(bench.column(4), ["stamp &Stamp this A1", "sure deep"]);
    use_it("Region", Invocation::Text("South".into()));
    use_it("Region", Invocation::Text("West".into()));
    use_it("Month", Invocation::Select("1".into()));
    assert_eq!(bench.column(4)[2..], ["Region South 2", "Region West 0", "Month June 2"]);
    let ribbon = menus().remove("ribbon").unwrap();
    assert!(ribbon.contains("comboBox Region=West") && ribbon.contains("dropDown Month=June"), "{ribbon}");

    press("Change");
    let next = menus();
    assert_eq!(next["ContextMenuCell"], "contextMenu  [separator , menu More [toggleButton Ask, button Nothing], separator ]");
    assert_eq!(next["ContextMenuWorkbookPly"], "contextMenu  off");
    assert_eq!(next["ShowPopup"], "contextMenu Mine [button Picked]");
    press("Picked");
    assert_eq!(bench.column(4)[5], "popup Picked A1");
    assert!(!menus().contains_key("ShowPopup"));
}

/// xlOil gives a workbook functions of its own: its command writes a module line by line, each function with unfinished code
/// before its last line (`WorkbookScopeFunctions.cpp`). When the command is done, cells call them, whether a window shows the
/// workbook or the command line has it open. The next time the module is emptied and written anew.
#[test]
fn cells_call_the_functions_that_an_add_in_writes_into_the_workbook() {
    use calc_host::value::{CalcValue, ExcelText};
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    let number = CalcValue::number;
    for shown in [true, false] {
        for level in [MacroSecurity::Unguarded, MacroSecurity::Guarded] {
            let bench = Bench::at_level(level, calc_skin_host::MacroCarrier::Desktop, calc_host::blank_package().to_vec(), HostRuntime::new());
            let macros = calc_skin_host::AddinMacros::default();
            let access = RefCell::new(Vec::new());
            let write = |factor: &str| {
                let body = |workbook: Rc<dyn calc_host::c_api_macros::MacroWorkbook>| {
                    let ask = |target: &CalcValue, member: &str, how: &str, given: &[CalcValue]| -> Vec<CalcValue> {
                        let call = [&[target.clone(), text(member), text(how), text("")], given].concat();
                        workbook.object(&call).as_array().unwrap().iter_row_major().cloned().collect()
                    };
                    let get = |target: &CalcValue, member: &str| ask(target, member, "get", &[])[1].clone();
                    let book = get(&number(0.), "ActiveWorkbook");
                    *access.borrow_mut() = ask(&book, "VBProject", "get", &[]);
                    if access.borrow()[0] == text("x") {
                        return Ok(());
                    }
                    let components = get(&access.borrow()[1], "VBComponents");
                    let mut module = ask(&components, "Item", "call", &[text("xlOil_AutoGenerated")]);
                    if module[0] == text("x") {
                        module = ask(&components, "Add", "call", &[number(1.)]);
                        assert_eq!(ask(&module[1], "Name", "put", &[text("xlOil_AutoGenerated")])[0], text("v"));
                    }
                    let code = get(&module[1], "CodeModule");
                    ask(&code, "DeleteLines", "call", &[number(1.), get(&code, "CountOfLines")]);
                    let lines = [
                        "Declare PtrSafe Function localFunctionEntryPoint Lib \"xloil.dll\" (ByRef funcId as LongPtr,  ByRef ret as variant,  ByRef args as variant) as Long",
                        "Public Function pySum(Optional x, _",
                        "Optional y)",
                        "  Dim xlo_args: xlo_args=Array(x,y)",
                        &format!("  pySum = {factor} * (xlo_args(0) + xlo_args(1))"),
                        "End Function",
                        "Public Sub pyRun()",
                        "  Dim dummy",
                        "End Sub",
                    ];
                    for (at, line) in lines.iter().enumerate() {
                        let answer = ask(&code, "InsertLines", "call", &[number(at as f64 + 1.), text(line)]);
                        assert_ne!(answer[0], text("x"), "{line}: {answer:?}");
                    }
                    assert_eq!(get(&code, "CountOfLines"), number(lines.len() as f64));
                    Ok(())
                };
                if shown {
                    macros.run(&bench.host, None, "xlOil", body).unwrap();
                } else {
                    macros.run_unseen(&bench.runtime, &mut bench.session.borrow_mut(), level, "xlOil", body).unwrap();
                }
            };
            write("1");
            assert_eq!(access.borrow()[0], text("x"), "the person has not allowed it");
            bench.runtime.set_macro_code_access(true);
            write("1");
            if level == MacroSecurity::Guarded {
                assert_eq!(access.borrow()[0], text("x"), "never for Guarded code");
                continue;
            }
            bench.enter(1, 1, "=pySum(2,3)").unwrap();
            assert_eq!(bench.cell(1, 1), "5", "shown: {shown}");
            write("10");
            bench.enter(1, 2, "=pySum(2,A1)").unwrap();
            bench.settle();
            assert_eq!((bench.cell(1, 1), bench.cell(1, 2)), ("50".into(), "520".into()), "shown: {shown}");
        }
    }
}

/// An exclamation mark in the text that a button hands its macro names no workbook (docs/reviews/codex/button.md).
#[test]
fn a_button_hands_its_macro_a_text_with_an_exclamation_mark() {
    for mark in ["?", "!", "Go!"] {
        let module = format!(r#"Sub Make()
 With ActiveSheet.Buttons.Add(20, 20, 90, 24)
  .Name = "Go"
  .OnAction = ThisWorkbook.Name & "!'MarkIt ""{mark}""'"
  Range("B1").Value = .OnAction
 End With
End Sub
Sub MarkIt(ByVal arg As String)
 Range("A1").Value = arg
End Sub
"#);
        let bench = Bench::trusted(&module, "", "");
        bench.start("Make");
        bench.settle();
        assert!(bench.failures().is_empty());
        bench.use_object("Go", ObjectUse::Press).unwrap();
        assert_eq!(bench.cell(1, 1), mark);
        assert!(bench.cell(1, 2).ends_with(&format!("!'MarkIt \"{mark}\"'")), "{}", bench.cell(1, 2));
    }
}
