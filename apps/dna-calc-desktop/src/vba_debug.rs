//! Debug VBA (dc-21icn): the project of Classic's workbook under CalcVBA's debugger, on the thread
//! that owns the page's workbook, so an IDE (DNA Calc IDE, through `calcvba-cli dap`) attaches to this
//! process by its id.
//!
//! [`VbaDebugging::start`] compiles the window's project again for the debugger
//! (`SkinHost::begin_vba_debugging`) and hands its session to `calc-vba-debug`'s [`DebugHost`],
//! which listens on a loopback port and writes the rendezvous file. A recalculation or macro that
//! reaches a breakpoint then stops on this thread, inside the call into the workbook; while it is
//! stopped the agent runs the host's pump between the IDE's requests, and
//! [`VbaDebugging::in_break`] says so: a page message the pump dispatches then must not reach the
//! workbook, which the stopped call holds. [`refusal_in_break`] answers the page's requests that
//! Excel's break mode turns down; the app holds the others until the stopped call returned.
//! When no VBA runs, the waker tells the owner thread to call [`VbaDebugging::idle`]. Edits the IDE
//! applies at a stop are taken into the workbook's VBA project once the call returned
//! ([`VbaDebugging::settle`]). Dropping it drops the agent (an attached IDE sees the connection
//! close); it goes with the workbook it debugs.
//!
//! Native only, as `calc-vba-debug` is; the Windows app wires the pump to its window messages, and
//! while VBA is stopped inside a calculation ([`Stopped`]) it turns down external COM calls
//! meanwhile, as Excel rejects them there (dc-kimh9).
#![cfg_attr(not(windows), allow(dead_code))]

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use calc_skin::{Envelope, Message, Operation, Refusal, WorkbookId, WorkbookRequest};
use calc_skin_host::SkinHost;
use calc_vba_debug::{DebugHost, Options};

/// How often the agent runs the host's pump while VBA is stopped and no request arrives.
pub const PUMP_INTERVAL: Duration = Duration::from_millis(15);

/// VBA's message for a macro started while VBA is stopped in the debugger, in a message box
/// titled [`BREAK_MODE_TITLE`] with OK and Help (Excel 16.0 build 20625, dba1's VBE answer D3 a).
pub const BREAK_MODE: &str = "Can't execute code in break mode";
/// The title of VBA's message box.
pub const BREAK_MODE_TITLE: &str = "Microsoft Visual Basic for Applications";
/// The answer to a command from the page while VBA is stopped in the debugger.
pub const VBA_STOPPED: &str = "VBA is stopped in the debugger: continue or reset it there";
/// The answer to an entry while VBA is stopped inside a calculation, where Excel ignores typing
/// (dba1 D1 b).
pub const VBA_STOPPED_IN_CALCULATION: &str =
    "VBA is stopped inside a calculation: continue or reset it in the debugger before editing";

/// Where VBA stopped, as the pump is told each time it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Inside a calculation (a worksheet function a recalculation called): Excel takes nothing in
    /// there, neither the person's typing (dba1's VBE answers D1 b) nor an external COM call,
    /// which it rejects with RPC_E_CALL_REJECTED (D1 a). The Windows app turns those calls down
    /// meanwhile (dc-kimh9).
    InCalculation,
    /// In a macro or event run, whose session is lent: external COM calls are served, as Excel
    /// serves them at a macro's Stop (D1 a, D3).
    InRun,
}

/// The page's request that break mode turns down: the reply to post, and whether VBA's message box
/// shows first.
#[derive(Debug, PartialEq, Eq)]
pub struct BreakRefusal {
    pub reply: String,
    /// Show VBA's message box ([`BREAK_MODE_TITLE`], [`BREAK_MODE`], OK): the request runs a macro.
    pub break_mode_box: bool,
}

/// What break mode answers a message from Classic's page (its control text) while VBA is stopped
/// in the debugger, as Excel's break mode does: a macro does not run, and VBA says so in its
/// message box (dba1 D3 a); a command or an entry while stopped inside a calculation is turned
/// down (D1 b). `None`: the app holds the message until the stopped call returned: a read, a
/// selection, a scroll, or an entry at a macro's or event's Stop, which Excel takes at the Stop
/// (D3 b) and Classic takes once the macro went on.
pub fn refusal_in_break(text: &str, stopped: Stopped) -> Option<BreakRefusal> {
    let envelope: Envelope = serde_json::from_str(text).ok()?;
    let Message::WorkbookRequest(request) = &envelope.message else {
        return None;
    };
    let (reason, break_mode_box) = match request {
        WorkbookRequest::Run(Operation::RunMacro { .. }) => (BREAK_MODE, true),
        WorkbookRequest::Commit(_) if stopped == Stopped::InRun => return None,
        WorkbookRequest::Commit(_) => (VBA_STOPPED_IN_CALCULATION, false),
        WorkbookRequest::Run(_) | WorkbookRequest::Open { .. } => (VBA_STOPPED, false),
        _ => return None,
    };
    let refusal = Envelope::new(envelope.request, Message::Failure(Refusal::Excel { reason: reason.into() }));
    Some(BreakRefusal { reply: serde_json::to_string(&refusal).ok()?, break_mode_box })
}

/// The workbook's project under the debugger, listening for an IDE.
pub struct VbaDebugging {
    host: DebugHost,
    /// The window's workbook the project belongs to.
    workbook: WorkbookId,
    /// Edits the run took (module name, code as the VBE shows it), waiting for the call into the
    /// workbook to return.
    edits: Rc<RefCell<Vec<(String, String)>>>,
    /// Set while the agent runs the pump inside a stop.
    in_break: Rc<Cell<bool>>,
    /// Set from a stop's first pump until the call that stopped returned: where VBA stopped.
    stopped: Rc<Cell<Option<Stopped>>>,
}

impl std::fmt::Debug for VbaDebugging {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VbaDebugging")
            .field("host", &self.host)
            .field("workbook", &self.workbook)
            .finish_non_exhaustive()
    }
}

/// While this lives the pump runs. A panic that unwinds through the pump ends it too.
struct Inside {
    flag: Rc<Cell<bool>>,
    outer: bool,
}

impl Inside {
    fn of(flag: &Rc<Cell<bool>>) -> Self {
        Self { flag: Rc::clone(flag), outer: flag.replace(true) }
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        self.flag.set(self.outer);
    }
}

impl VbaDebugging {
    /// Debug VBA on for the window's workbook, whose macros run. `wake` is called on another thread
    /// when an IDE attaches or sends a request while no VBA runs: it must make this thread call
    /// [`Self::idle`]. `pump` runs while VBA is stopped (the window's messages), told where it stopped.
    /// `files` are the modules' files in a code editor ([`Options::files`]).
    pub fn start(
        window: &SkinHost,
        files: Vec<(String, String, String)>,
        wake: Arc<dyn Fn() + Send + Sync>,
        mut pump: Box<dyn FnMut(Stopped)>,
    ) -> Result<Self, String> {
        let workbook = window.workbook_id().ok_or("The workbook is busy")?;
        let program = window.file().map_or_else(|| "Book1".to_owned(), |file| file.name);
        let session = window.begin_vba_debugging()?;
        let project = window.running_project();
        let edits: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
        let in_break = Rc::new(Cell::new(false));
        let stopped = Rc::new(Cell::new(None));
        let flag = Rc::clone(&in_break);
        let told = Rc::clone(&stopped);
        let sink = Rc::clone(&edits);
        let options = Options {
            program,
            files,
            wake: Some(wake),
            pump: Some((
                Box::new(move || {
                    let stopped = match &project {
                        Some(project) if !project.stopped_in_calculation() => Stopped::InRun,
                        _ => Stopped::InCalculation,
                    };
                    told.set(Some(stopped));
                    let _inside = Inside::of(&flag);
                    pump(stopped);
                }),
                PUMP_INTERVAL,
            )),
            on_edit: Some(Box::new(move |module: &str, code: &str| {
                sink.borrow_mut().push((module.to_owned(), code.to_owned()));
            })),
        };
        match DebugHost::listen(session, options) {
            Ok(host) => Ok(Self { host, workbook, edits, in_break, stopped }),
            Err(error) => {
                let _ = window.end_vba_debugging();
                Err(format!("The VBA debugger cannot listen: {error}"))
            }
        }
    }

    /// The owner thread's handler for the waker's message: the agent adopts an IDE that attached
    /// and answers what it sent. `false` while VBA runs or is stopped (the agent answers there).
    pub fn idle(&self) -> bool {
        self.host.idle()
    }

    /// Whether VBA is stopped and the pump is running: the caller is inside the call into the
    /// workbook that stopped, and must not reach it.
    pub fn in_break(&self) -> bool {
        self.in_break.get()
    }

    /// Where VBA is stopped, while a stop's call has not returned.
    pub fn stopped(&self) -> Option<Stopped> {
        self.stopped.get()
    }

    /// The rendezvous file an IDE's adapter reads to attach by process id.
    pub fn rendezvous(&self) -> &Path {
        self.host.rendezvous()
    }

    /// Whether this debugs the workbook the window now shows: another file opened in the window
    /// ends debugging; the caller drops this. A window that is busy is taken to show it still.
    pub fn debugs(&self, window: &SkinHost) -> bool {
        window.workbook_id().is_none_or(|shown| shown == self.workbook)
    }

    /// After a call into the workbook returned: the edits the run took go into the workbook's VBA
    /// project, and whether there were any. Edits for a workbook the window no longer shows are
    /// dropped with it.
    pub fn settle(&self, window: &SkinHost) -> Result<bool, String> {
        self.stopped.set(None);
        let edits = std::mem::take(&mut *self.edits.borrow_mut());
        if !self.debugs(window) || edits.is_empty() {
            return Ok(false);
        }
        for (module, code) in edits {
            window.take_debugger_edit(&module, &code)?;
        }
        Ok(true)
    }

    /// Debug VBA off, between calls into the workbook: the agent goes (an attached IDE sees the
    /// connection close, the rendezvous file is removed) and the project, with the edits the
    /// IDE made, is compiled to run again. The app drops the agent with its workbook instead.
    #[cfg(test)]
    pub fn stop(self, window: &SkinHost) -> Result<(), String> {
        let settled = self.settle(window);
        let debugs = self.debugs(window);
        drop(self.host);
        settled?;
        if !debugs {
            return Ok(());
        }
        window.end_vba_debugging()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ide, vba_project};
    use calc_host::portability::{HostKind, HostProfile};
    use calc_host::{HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, SkinIntent};
    use calc_skin::{Budget, MacroPolicy, MacroSecurity, Origin, Packet, SelectionCause, ViewId, WorkbookQuery, WorkbookReply, WritePolicy};
    use serde_json::json;
    use std::sync::mpsc;
    use std::time::Instant;

    /// `Scale` takes its factor from `Three`, which an edit at a stop in `Scale` can change.
    pub(crate) const UDFS: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";
    /// A workbook whose project has a standard module `Module1` (calc-doc's source-ingestion
    /// fixture; its module texts are replaced, nothing of Excel's is read from it).
    pub(crate) const LOCAL: &[u8] =
        include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

    /// A process has one rendezvous file: one debug host at a time.
    static ONE_HOST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// `FirstMacro` stops at its `Stop`; `OtherMacro` writes D3.
    const MACROS: &str = "Attribute VB_Name = \"Module1\"\nPublic Sub FirstMacro()\n    Range(\"D1\").Value = 1\n    Stop\n    Range(\"D2\").Value = 2\nEnd Sub\n\nPublic Sub OtherMacro()\n    Range(\"D3\").Value = 3\nEnd Sub\n";

    /// Classic's workbook as the program opens it: the file's macros run at the Unguarded level.
    pub(crate) struct Window {
        pub(crate) host: SkinHost,
        session: Rc<RefCell<HostSession>>,
    }

    impl Window {
        pub(crate) fn open(level: MacroSecurity, modules: &[(&str, &str)]) -> Self {
            let bytes = vba_project::replace_sources(LOCAL, modules);
            let session = HostSession::open_named(
                std::sync::Arc::new(MemorySource::new(bytes)),
                &OpenPolicy::default(),
                calc_host::HostOptions::default(),
                "book.xlsm",
            )
            .unwrap();
            let runtime = calc_host::automation::HostRuntime::new();
            let session = Rc::new(RefCell::new(session));
            let issued = runtime.adopt(session.clone());
            let host = SkinHost::attach(runtime, issued, false, HostProfile::new(HostKind::local())).unwrap();
            host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), calc_host_vba::FileOrigin::Local).unwrap();
            Self { host, session }
        }

        fn cell(&self, row: u32, column: u32) -> calc_value::CellKey {
            let sheet = self.session.borrow().host().sheets()[0].id();
            calc_value::CellKey::new(sheet, row, column).unwrap()
        }

        /// An entry as the page makes it, then its calculation, as the carrier's ticks run it.
        pub(crate) fn enter(&self, row: u32, column: u32, text: &str) {
            let at = self.cell(row, column);
            let receipt = self.host.with_session(SelectionCause::Open, |session| {
                session.dispatch(SkinIntent::EnterCell { at, text: text.into() })
            });
            assert!(receipt.accepted(), "{receipt:?}");
            self.settle();
        }

        fn settle(&self) {
            let deadline = Instant::now() + Duration::from_secs(60);
            while self.host.advance() {
                assert!(Instant::now() < deadline, "the workbook did not settle");
            }
        }

        /// The value a cell holds: its literal, or what the engine calculated.
        pub(crate) fn held(&self, row: u32, column: u32) -> Option<f64> {
            let at = self.cell(row, column);
            let session = self.session.borrow();
            let page = calc_host::project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
            match page.cells()[0].value() {
                ProjectedValue::Literal(value) | ProjectedValue::Calculated { value, .. } => value.as_number(),
                _ => None,
            }
        }

        /// A procedure run from the page, as the person runs it: reviewed, then run.
        fn run(&self, procedure: &str) -> calc_skin::MacroRun {
            let page = self.host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            page.welcome().expect("this build's own contract version");
            let ask = |request: u64, message: WorkbookRequest| {
                page.handle(Packet { envelope: Envelope::new(request, Message::WorkbookRequest(message)), bytes: None })
                    .envelope
                    .message
            };
            let Message::WorkbookReply(WorkbookReply::MacroReview(review)) =
                ask(1, WorkbookRequest::ReviewMacro { procedure: Some(procedure.into()) })
            else {
                panic!("not a review");
            };
            let approval = review.approval.expect("the review approves");
            match ask(2, WorkbookRequest::Run(Operation::RunMacro { approval })) {
                Message::WorkbookReply(WorkbookReply::MacroRun(run)) => run,
                other => panic!("not a macro run: {other:?}"),
            }
        }
    }

    /// The page's messages while VBA is stopped, as the app's pump receives them.
    fn page_message(request: u64, message: WorkbookRequest) -> String {
        serde_json::to_string(&Envelope::new(request, Message::WorkbookRequest(message))).unwrap()
    }

    fn entry(request: u64) -> String {
        page_message(request, WorkbookRequest::Commit(calc_skin::Batch {
            id: "entry".into(),
            workbook: None,
            base: None,
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: Vec::new(),
        }))
    }

    fn refused(answer: &Option<BreakRefusal>) -> (u64, String, bool) {
        let answer = answer.as_ref().expect("refused");
        let envelope: Envelope = serde_json::from_str(&answer.reply).unwrap();
        match envelope.message {
            Message::Failure(Refusal::Excel { reason }) => (envelope.request, reason, answer.break_mode_box),
            other => panic!("not a refusal: {other:?}"),
        }
    }

    /// The IDE: attach, break at `Scale = x * factor`, read the stop, give `Three` a new body in
    /// the module text the adapter shows, continue, and disconnect.
    fn ide(line: u32, ready: mpsc::Sender<()>) -> (serde_json::Value, serde_json::Value, serde_json::Value) {
        let mut client = ide::attached("Module1", line);
        ready.send(()).unwrap();
        client.event("stopped");
        // Leave the owner thread waiting long enough to run its pump.
        std::thread::sleep(Duration::from_millis(50));
        let stack = client.request("stackTrace", json!({"threadId": 1}));
        let frame = stack["stackFrames"][0]["id"].clone();
        let factor = client.request(
            "evaluate",
            json!({"expression": "factor", "frameId": frame, "context": "watch"}),
        );
        let source = stack["stackFrames"][0]["source"].clone();
        let shown = client.request("source", json!({"source": source, "sourceReference": source["sourceReference"]}));
        let shown = shown["content"].as_str().expect("the module's text");
        let edited = shown.replace("Three = 3", "Three = 4");
        assert_ne!(edited, shown);
        let applied = client.respond("applyEdits", json!({"edits": [{"source": {"name": "Module1"}, "text": edited}]}));
        client.request("continue", json!({"threadId": 1}));
        client.request("disconnect", json!({}));
        (stack["stackFrames"].clone(), factor["result"].clone(), applied)
    }

    /// Answers the adapter on the owner thread until it has configured.
    fn configure(debugging: &VbaDebugging, configured: &mpsc::Receiver<()>, woken: &mpsc::Receiver<()>) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while configured.try_recv().is_err() {
            assert!(Instant::now() < deadline, "the adapter did not configure");
            if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
                assert!(debugging.idle());
            }
        }
    }

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. Debug VBA on Classic's workbook: an entry recalculates into the
    /// stopped UDF, the pump runs (the page's messages, which must not reach the workbook: an entry
    /// there is turned down, as Excel ignores typing inside a calculation), the IDE edits `Three` at
    /// the stop, continue publishes 21; the next entry runs the edited code (32); Debug VBA off takes
    /// the edit into the workbook, which then runs it without the debugger and has changes to save,
    /// and Debug VBA on again shows the IDE the edited module.
    #[test]
    fn an_entry_stops_in_a_udf_under_the_debugger_and_its_edit_stays_after_debugging() {
        let _one = ONE_HOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let modules = [("Module1", UDFS), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")];
        let off = Window::open(MacroSecurity::Off, &modules);
        assert!(
            VbaDebugging::start(&off.host, Vec::new(), Arc::new(|| {}), Box::new(|_| {})).is_err(),
            "macros the person did not enable are not debugged"
        );
        let window = Window::open(MacroSecurity::Unguarded, &modules);
        let (wake, woken) = mpsc::channel();
        let pumped = Rc::new(Cell::new(0u32));
        let stops = Rc::new(RefCell::new(Vec::new()));
        let entered = Rc::new(RefCell::new(None));
        let pump = {
            let pumped = Rc::clone(&pumped);
            let stops = Rc::clone(&stops);
            let entered = Rc::clone(&entered);
            move |stopped| {
                stops.borrow_mut().push(stopped);
                pumped.set(pumped.get() + 1);
                if entered.borrow().is_none() {
                    *entered.borrow_mut() = Some(refusal_in_break(&entry(8), stopped));
                }
            }
        };
        let debugging = VbaDebugging::start(&window.host, Vec::new(), Arc::new(move || { let _ = wake.send(()); }), Box::new(pump)).unwrap();
        assert!(debugging.rendezvous().exists());
        assert!(window.host.vba_debugging());
        let rendezvous = debugging.rendezvous().to_path_buf();

        // The line in the module text the adapter shows: the module keeps its Attribute line.
        let line = UDFS.lines().position(|text| text.trim() == "Scale = x * factor").map(|index| index as u32 + 1).unwrap();
        let (ready, configured) = mpsc::channel();
        let ide = std::thread::spawn(move || ide(line, ready));
        configure(&debugging, &configured, &woken);
        window.enter(1, 1, "7");
        assert!(!debugging.in_break());
        // The entry recalculates the formula: the calculation stops at the breakpoint until the IDE
        // continues.
        window.enter(1, 2, "=Scale(A1)");
        assert!(!debugging.in_break());
        assert!(pumped.get() > 0, "the pump ran while VBA was stopped");
        // Stopped inside the recalculation: the app turns down external COM calls meanwhile, as
        // Excel rejects them there (dba1 D1 a, dc-kimh9).
        assert!(stops.borrow().iter().all(|stopped| *stopped == Stopped::InCalculation), "{stops:?}");
        assert_eq!(debugging.stopped(), Some(Stopped::InCalculation));
        let (frames, factor, applied) = ide.join().unwrap();
        assert_eq!(frames[0]["name"], "VBAProject.Module1.Scale", "{frames}");
        assert_eq!(factor, "3");
        assert_eq!(applied["success"], true, "{applied}");
        // The stopped call kept its factor; the next call runs the edit.
        assert_eq!(window.held(1, 2), Some(21.0));
        let entered = entered.take().expect("the pump answered the entry");
        assert_eq!(refused(&entered), (8, VBA_STOPPED_IN_CALCULATION.to_owned(), false));
        debugging.settle(&window.host).unwrap();
        assert_eq!(debugging.stopped(), None);
        assert!(window.host.file().unwrap().unsaved);
        window.enter(1, 1, "8");
        assert_eq!(window.held(1, 2), Some(32.0));

        // Debug VBA off: the IDE's connection closes, the rendezvous file goes, the edited project
        // runs without the debugger.
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.settle(&window.host).unwrap();
        drop(debugging);
        window.host.end_vba_debugging().unwrap();
        assert!(!rendezvous.exists());
        assert!(!window.host.vba_debugging());
        window.enter(1, 1, "9");
        assert_eq!(window.held(1, 2), Some(36.0));

        // Debug VBA on again: the IDE is shown the module as edited.
        let session = window.host.begin_vba_debugging().unwrap();
        let module = session.modules().iter().find(|module| module.name == "Module1").expect("Module1").text.clone();
        assert!(module.contains("Three = 4") && !module.contains("Three = 3"), "{module}");
        drop(session);
        window.host.end_vba_debugging().unwrap();
    }

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. A macro the page runs stops at its `Stop` under the debugger;
    /// the page's messages the pump dispatches meanwhile are answered without the workbook, as in
    /// Excel's break mode (dba1's VBE answers D3 a): another macro gets VBA's "Can't execute code in
    /// break mode" and does not run, a command is turned down, and an entry and a read wait for the
    /// stopped call. Continue finishes the macro.
    #[test]
    fn a_macro_started_while_vba_is_stopped_at_a_stop_does_not_run() {
        let _one = ONE_HOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let window = Window::open(
            MacroSecurity::Unguarded,
            &[("Module1", MACROS), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")],
        );
        let answers = Rc::new(RefCell::new(Vec::new()));
        let stops = Rc::new(RefCell::new(Vec::new()));
        let pump = {
            let answers = Rc::clone(&answers);
            let stops = Rc::clone(&stops);
            move |stopped| {
                stops.borrow_mut().push(stopped);
                if !answers.borrow().is_empty() {
                    return;
                }
                let budget = Budget { cells: 10, nodes: 10, edges: 10, bytes: 1 << 16, millis: 100 };
                for message in [
                    page_message(7, WorkbookRequest::Run(Operation::RunMacro { approval: 1 })),
                    page_message(7, WorkbookRequest::Run(Operation::Undo)),
                    entry(7),
                    page_message(7, WorkbookRequest::Ask { query: WorkbookQuery::Summary, budget }),
                ] {
                    answers.borrow_mut().push(refusal_in_break(&message, stopped));
                }
            }
        };
        let (wake, woken) = mpsc::channel();
        let debugging = VbaDebugging::start(&window.host, Vec::new(), Arc::new(move || { let _ = wake.send(()); }), Box::new(pump)).unwrap();
        // The IDE: attached with a breakpoint in OtherMacro, which never runs; the stop is the
        // `Stop` statement's.
        let line = MACROS.lines().position(|text| text.trim() == "Range(\"D3\").Value = 3").map(|index| index as u32 + 1).unwrap();
        let (ready, configured) = mpsc::channel();
        let ide = std::thread::spawn(move || {
            let mut client = ide::attached("Module1", line);
            ready.send(()).unwrap();
            client.event("stopped");
            // Leave the owner thread waiting long enough to run its pump.
            std::thread::sleep(Duration::from_millis(50));
            let stack = client.request("stackTrace", json!({"threadId": 1}));
            client.request("continue", json!({"threadId": 1}));
            client.request("disconnect", json!({}));
            stack["stackFrames"].clone()
        });
        configure(&debugging, &configured, &woken);
        let run = window.run("Module1.FirstMacro");
        assert_eq!(run.error, None, "{run:?}");
        let frames = ide.join().unwrap();
        assert_eq!(frames[0]["name"], "VBAProject.Module1.FirstMacro", "{frames}");
        // Stopped in a macro run: external COM calls are served, as Excel serves them (dba1 D3).
        let stops = stops.take();
        assert!(!stops.is_empty());
        assert!(stops.iter().all(|stopped| *stopped == Stopped::InRun), "{stops:?}");
        let answers = answers.take();
        assert_eq!(answers.len(), 4, "{answers:?}");
        assert_eq!(refused(&answers[0]), (7, BREAK_MODE.to_owned(), true));
        assert_eq!(refused(&answers[1]), (7, VBA_STOPPED.to_owned(), false));
        assert_eq!(answers[2], None, "an entry at a macro's Stop waits for the macro");
        assert_eq!(answers[3], None, "a read waits for the macro");
        // The macro ran on after the stop; the other macro never reached the workbook.
        window.settle();
        assert_eq!(window.held(1, 4), Some(1.0));
        assert_eq!(window.held(2, 4), Some(2.0));
        assert_eq!(window.held(3, 4), None);
        // Not a page request: a new page's start and the program's own commands wait too.
        assert_eq!(refusal_in_break("hello:skin-v1", Stopped::InRun), None);
        assert_eq!(refusal_in_break("desktop:file.save", Stopped::InCalculation), None);
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.stop(&window.host).unwrap();
    }

    /// Sheet1's `Worksheet_Change`: an entry into E1 doubles into F1, stops at `Stop`, then
    /// writes F2. The Change of F1 (the handler's own write) sets G1.
    const SHEET_CHANGE: &str = "Private Sub Worksheet_Change(ByVal Target As Range)\n    If Target.Address = \"$F$1\" Then Range(\"G1\").Value = 1\n    If Target.Address <> \"$E$1\" Then Exit Sub\n    Range(\"F1\").Value = Target.Value * 2\n    Stop\n    Range(\"F2\").Value = 2\nEnd Sub\n";
    /// A line the IDE's breakpoint holds and nothing runs.
    const UNUSED: &str = "Attribute VB_Name = \"Module1\"\nPublic Sub Unused()\n    Range(\"H1\").Value = 1\nEnd Sub\n";

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. dc-95pu4: under the debugger a workbook's document event
    /// handlers attach and run in VM3 frames. The entry E1 = 7 raises Sheet1's Worksheet_Change,
    /// which writes F1 = 14 (whose own Change, raised inside the handler, runs nested on its run and
    /// sets G1) and stops at its `Stop`, an event run (an entry the page makes there waits for the
    /// handler). On continue the handler finishes (F2).
    #[test]
    fn a_worksheet_change_under_the_debugger_stops_at_its_stop_in_the_events_run() {
        let _one = ONE_HOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let window = Window::open(
            MacroSecurity::Unguarded,
            &[("Module1", UNUSED), ("PrivateModule", "Option Private Module\n"), ("Sheet1", SHEET_CHANGE), ("ThisWorkbook", "")],
        );
        let stops = Rc::new(RefCell::new(Vec::new()));
        let entered = Rc::new(RefCell::new(None));
        let pump = {
            let stops = Rc::clone(&stops);
            let entered = Rc::clone(&entered);
            move |stopped| {
                stops.borrow_mut().push(stopped);
                if entered.borrow().is_none() {
                    *entered.borrow_mut() = Some(refusal_in_break(&entry(9), stopped));
                }
            }
        };
        let (wake, woken) = mpsc::channel();
        let debugging = VbaDebugging::start(&window.host, Vec::new(), Arc::new(move || { let _ = wake.send(()); }), Box::new(pump)).unwrap();
        let line = UNUSED.lines().position(|text| text.trim() == "Range(\"H1\").Value = 1").map(|index| index as u32 + 1).unwrap();
        let (ready, configured) = mpsc::channel();
        let ide = std::thread::spawn(move || {
            let mut client = ide::attached("Module1", line);
            ready.send(()).unwrap();
            client.event("stopped");
            // Leave the owner thread waiting long enough to run its pump.
            std::thread::sleep(Duration::from_millis(200));
            let stack = client.request("stackTrace", json!({"threadId": 1}));
            let frame = stack["stackFrames"][0]["id"].clone();
            let mut read = |expression: &str| {
                client.respond("evaluate", json!({"expression": expression, "frameId": frame, "context": "watch"}))["body"]["result"].clone()
            };
            let reads = [read("Range(\"F1\").Value"), read("Range(\"G1\").Value")];
            client.request("continue", json!({"threadId": 1}));
            client.request("disconnect", json!({}));
            (stack["stackFrames"].clone(), reads)
        });
        configure(&debugging, &configured, &woken);
        // The entry into E1: its Change stops at the handler's Stop.
        window.enter(1, 5, "7");
        let (frames, reads) = ide.join().unwrap();
        assert_eq!(frames[0]["name"], "VBAProject.Sheet1.Worksheet_Change", "{frames}");
        // Stopped in an event run: external COM calls are served, as at a macro's Stop.
        let stops = stops.take();
        assert!(!stops.is_empty());
        assert!(stops.iter().all(|stopped| *stopped == Stopped::InRun), "{stops:?}");
        assert_eq!(entered.take(), Some(None), "an entry at the handler's Stop waits for it");
        assert_eq!(reads, [json!("14"), json!("1")]);
        assert_eq!(window.held(1, 5), Some(7.0));
        assert_eq!(window.held(1, 6), Some(14.0));
        assert_eq!(window.held(2, 6), Some(2.0));
        assert_eq!(window.held(1, 7), Some(1.0));
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.stop(&window.host).unwrap();
    }

    /// `Feed` writes A1, which B1 = Scale(A1) reads, then copies B1 to C1.
    const FEED: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\n    Scale = x * 3\nEnd Function\n\nPublic Sub Feed()\n    Range(\"A1\").Value = 7\n    Range(\"C1\").Value = Range(\"B1\").Value\nEnd Sub\n";

    /// Native-only: the agent listens on a loopback socket (its rendezvous file is in the temp
    /// folder). dc-95pu4: under the debugger every call runs in VM3 frames, so the VBA function a
    /// macro's write recalculates runs on that macro's run, as `Application.Run` from the macro
    /// does: B1 = Scale(A1) becomes 21 inside the macro, which copies it to C1.
    #[test]
    fn a_vba_function_a_macro_recalculates_under_the_debugger_runs_on_the_macros_run() {
        let _one = ONE_HOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let window = Window::open(
            MacroSecurity::Unguarded,
            &[("Module1", FEED), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")],
        );
        window.enter(1, 1, "1");
        window.enter(1, 2, "=Scale(A1)");
        assert_eq!(window.held(1, 2), Some(3.0));
        let debugging = VbaDebugging::start(&window.host, Vec::new(), Arc::new(|| {}), Box::new(|_| {})).unwrap();
        let run = window.run("Module1.Feed");
        assert_eq!(run.error, None, "{run:?}");
        window.settle();
        assert_eq!(window.held(1, 2), Some(21.0));
        assert_eq!(window.held(1, 3), Some(21.0));
        debugging.stop(&window.host).unwrap();
    }
}
