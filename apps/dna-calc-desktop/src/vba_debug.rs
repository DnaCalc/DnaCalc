//! Debug VBA (dc-21icn): the workbook's enabled VBA project under CalcVBA's debugger, on the
//! thread that owns the page's server, so an IDE (DNA Kode, through `calcvba-cli dap`) attaches to
//! this process by its id.
//!
//! [`VbaDebugging::start`] compiles the project again for the debugger
//! (`Workbook::begin_debugging`) and hands its session to `calc-vba-debug`'s [`DebugHost`], which
//! listens on a loopback port and writes the rendezvous file. A recalculation or macro that reaches
//! a breakpoint then stops on this thread, inside the call into the server; while it is stopped the
//! agent runs the host's pump between the IDE's requests, and [`VbaDebugging::in_break`] says so:
//! a page message the pump dispatches then must not reach the server, which the stopped call holds.
//! The page is told VBA stopped, and that it went on once the call returned (`Event::VbaStopped`);
//! meanwhile it sends a cell entry as made while stopped, which goes to the session the stopped
//! macro or event lent ([`StoppedEntries`], dc-dkxbo).
//! When no VBA runs, the waker tells the owner thread to call [`VbaDebugging::idle`]. Edits the IDE
//! applies at a stop are taken into the workbook's VBA project once the call returned
//! ([`VbaDebugging::settle`]). [`VbaDebugging::stop`] drops the agent (an attached IDE sees the
//! connection close) and compiles the project, edits included, to run again.
//!
//! Native only, as `calc-vba-debug` is; the Windows app wires the waker to a thread message and
//! the pump to its window messages, and while VBA is stopped inside a calculation ([`Stopped`])
//! it turns down external COM calls meanwhile, as Excel rejects them there (dc-kimh9).
#![cfg_attr(not(windows), allow(dead_code))]

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use calc_vba_debug::{DebugHost, Options};
use dna_calc_worker::message::PageMessage;
use dna_calc_worker::server::Server;
use dna_calc_worker::workbook::StoppedEntries;

/// How often the agent runs the host's pump while VBA is stopped and no request arrives.
pub const PUMP_INTERVAL: Duration = Duration::from_millis(15);

/// Where VBA stopped, as the pump is told each time it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Inside a calculation (a worksheet function a recalculation called): Excel takes nothing in
    /// there, neither the person's typing (dba1's VBE answers D1 b) nor an external COM call,
    /// which it rejects with RPC_E_CALL_REJECTED (D1 a). The Windows app turns those calls down
    /// meanwhile (dc-kimh9).
    InCalculation,
    /// In a macro or event run, whose session is lent: entries are taken (D3 b) and external COM
    /// calls are served, as Excel serves them at a macro's Stop (D1 a, D3).
    InRun,
}

/// The answer to a page message the pump dispatched while VBA is stopped ([`answer_in_break`]).
#[derive(Debug, PartialEq, Eq)]
pub struct BreakAnswer {
    /// The reply to post to the page; `None` for a message that is not a request (a new page's
    /// start), which is dropped: a page that starts while VBA is stopped is not served.
    pub reply: Option<String>,
    /// Show VBA's message box ([`dna_calc_worker::message::BREAK_MODE_TITLE`],
    /// [`dna_calc_worker::message::BREAK_MODE`], OK): the message starts a macro.
    pub break_mode_box: bool,
}

/// What the app answers a page message (its text and the bytes beside it) while VBA is stopped
/// in the debugger: never the server, which the stopped call holds. As in Excel's break mode, a
/// macro does not run and VBA says so in its message box; an entry the page made while stopped
/// goes to `entries` ([`VbaDebugging::entries`]); anything else is refused
/// ([`PageMessage::in_break`]).
pub fn answer_in_break(
    text: &str,
    bytes: Option<Vec<u8>>,
    entries: Option<&StoppedEntries>,
) -> BreakAnswer {
    match PageMessage::decode(text, bytes) {
        Ok(page) => {
            let (reply, break_mode_box) = page.in_break(entries);
            BreakAnswer {
                reply: Some(reply),
                break_mode_box,
            }
        }
        Err(_) => BreakAnswer {
            reply: None,
            break_mode_box: false,
        },
    }
}

/// The page's Debug VBA switch (`Request::SetVbaDebugging`), for the server's workbook: on starts
/// debugging ([`VbaDebugging::start`]) unless it runs, off stops it ([`VbaDebugging::stop`]).
/// Debugging of a workbook the server no longer holds is dropped first. The answer is the process
/// an IDE attaches to while debugging is on.
pub fn switch(
    debugging: &mut Option<VbaDebugging>,
    server: &mut Server,
    on: bool,
    wake: Arc<dyn Fn() + Send + Sync>,
    pump: Box<dyn FnMut(Stopped)>,
    notice: Rc<dyn Fn(String)>,
) -> Result<Option<u32>, String> {
    if debugging
        .as_ref()
        .is_some_and(|current| !current.debugs(server))
    {
        *debugging = None;
    }
    match (on, debugging.take()) {
        (true, Some(current)) => *debugging = Some(current),
        (true, None) => *debugging = Some(VbaDebugging::start(server, wake, pump, notice)?),
        (false, Some(current)) => current.stop(server)?,
        (false, None) => {}
    }
    Ok(debugging.is_some().then(std::process::id))
}

/// The workbook's project under the debugger, listening for an IDE.
pub struct VbaDebugging {
    host: DebugHost,
    /// The server's workbook the project belongs to ([`Server::workbook_id`]).
    workbook: u64,
    /// Edits the run took (module name, code as the VBE shows it), waiting for the call into the
    /// server to return.
    edits: Rc<RefCell<Vec<(String, String)>>>,
    /// Set while the agent runs the pump inside a stop.
    in_break: Rc<Cell<bool>>,
    /// Set from a stop's first pump until the call that stopped returned: where VBA stopped, as
    /// the page was last told.
    stopped: Rc<Cell<Option<Stopped>>>,
    /// Posts a message to the page.
    notice: Rc<dyn Fn(String)>,
    /// What takes the page's entries at a stop: the debugged project's lent session.
    entries: Option<StoppedEntries>,
}

impl std::fmt::Debug for VbaDebugging {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VbaDebugging")
            .field("host", &self.host)
            .field("workbook", &self.workbook)
            .finish_non_exhaustive()
    }
}

impl VbaDebugging {
    /// Debug VBA on for the server's workbook, whose macros the person enabled. `wake` is called
    /// on another thread when an IDE attaches or sends a request while no VBA runs: it must make
    /// this thread call [`Self::idle`]. `pump` runs while VBA is stopped (the window's messages),
    /// told where it stopped. `notice` posts to the page: at a stop's first pump, that VBA stopped.
    pub fn start(
        server: &mut Server,
        wake: Arc<dyn Fn() + Send + Sync>,
        mut pump: Box<dyn FnMut(Stopped)>,
        notice: Rc<dyn Fn(String)>,
    ) -> Result<Self, String> {
        let workbook = server.workbook_id();
        let book = server.book_mut();
        let program = book.name().to_owned();
        let session = book.begin_debugging()?;
        let entries = book.stopped_entries();
        let edits: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
        let in_break = Rc::new(Cell::new(false));
        let stopped = Rc::new(Cell::new(None));
        let flag = Rc::clone(&in_break);
        let told = Rc::clone(&stopped);
        let tell = Rc::clone(&notice);
        let sink = Rc::clone(&edits);
        let lent = entries.clone();
        let options = Options {
            program,
            wake: Some(wake),
            pump: Some((
                Box::new(move || {
                    let stopped = match &lent {
                        Some(entries) if !entries.in_calculation() => Stopped::InRun,
                        _ => Stopped::InCalculation,
                    };
                    // The page hears of a stop, and again when a later stop of the same call is
                    // of the other kind (dc-ghy0n).
                    if told.replace(Some(stopped)) != Some(stopped) {
                        tell(dna_calc_worker::message::vba_stopped(
                            workbook,
                            true,
                            stopped == Stopped::InCalculation,
                        ));
                    }
                    let outer = flag.replace(true);
                    pump(stopped);
                    flag.set(outer);
                }),
                PUMP_INTERVAL,
            )),
            on_edit: Some(Box::new(move |module: &str, code: &str| {
                sink.borrow_mut().push((module.to_owned(), code.to_owned()));
            })),
        };
        match DebugHost::listen(session, options) {
            Ok(host) => Ok(Self {
                host,
                workbook,
                edits,
                in_break,
                stopped,
                notice,
                entries,
            }),
            Err(error) => {
                let _ = book.end_debugging();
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
    /// server that stopped, and must not reach the server.
    pub fn in_break(&self) -> bool {
        self.in_break.get()
    }

    /// What takes the page's entries while VBA is stopped ([`answer_in_break`]).
    pub fn entries(&self) -> Option<&StoppedEntries> {
        self.entries.as_ref()
    }

    /// The rendezvous file an IDE's adapter reads to attach by process id.
    pub fn rendezvous(&self) -> &Path {
        self.host.rendezvous()
    }

    /// Whether this debugs the workbook `server` now holds: a replaced workbook (a page's Open,
    /// New, or a new page's server) ends debugging; the caller drops this.
    pub fn debugs(&self, server: &Server) -> bool {
        server.workbook_id() == self.workbook
    }

    /// After a call into the server returned: a page told VBA stopped is told it went on, and the
    /// edits the run took go into the workbook's VBA project. Edits for a workbook the server no
    /// longer holds are dropped with it.
    pub fn settle(&self, server: &mut Server) -> Result<(), String> {
        if self.stopped.replace(None).is_some() {
            (self.notice)(dna_calc_worker::message::vba_stopped(
                self.workbook,
                false,
                false,
            ));
        }
        let edits = std::mem::take(&mut *self.edits.borrow_mut());
        if !self.debugs(server) {
            return Ok(());
        }
        for (module, code) in edits {
            server.book_mut().take_debugger_edit(&module, &code)?;
        }
        Ok(())
    }

    /// Debug VBA off, between calls into the server: the agent goes (an attached IDE sees the
    /// connection close, the rendezvous file is removed) and the project, with the edits the
    /// IDE made, is compiled to run again.
    pub fn stop(self, server: &mut Server) -> Result<(), String> {
        let settled = self.settle(server);
        let Self { host, workbook, .. } = self;
        drop(host);
        settled?;
        if server.workbook_id() != workbook {
            return Ok(());
        }
        server.book_mut().end_debugging()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ide, vba_project};
    use dna_calc_worker::message::{
        BREAK_MODE, VBA_STOPPED, VBA_STOPPED_IN_CALCULATION, vba_stopped,
    };
    use dna_calc_worker::wire::{self, FromServer, Intent, Key, Reply, Request, ToServer};
    use dna_calc_worker::workbook::FileOrigin;
    use serde_json::json;
    use std::sync::mpsc;
    use std::time::Instant;

    /// `Scale` takes its factor from `Three`, which an edit at a stop in `Scale` can change.
    const UDFS: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";
    /// A workbook whose project has a standard module `Module1` (calc-doc's source-ingestion
    /// fixture; its module texts are replaced, nothing of Excel's is read from it).
    const LOCAL: &[u8] =
        include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

    /// A process has one rendezvous file: one debug host at a time.
    static ONE_HOST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// `FirstMacro` stops at its `Stop`; `OtherMacro` writes D3.
    const MACROS: &str = "Attribute VB_Name = \"Module1\"\nPublic Sub FirstMacro()\n    Range(\"D1\").Value = 1\n    Stop\n    Range(\"D2\").Value = 2\nEnd Sub\n\nPublic Sub OtherMacro()\n    Range(\"D3\").Value = 3\nEnd Sub\n";

    fn settle(server: &mut Server) {
        for _ in 0..1000 {
            if !server.has_pending_calculation() {
                return;
            }
            server.advance_calculation();
        }
        panic!("the worker did not settle");
    }

    fn enter(server: &mut Server, row: u32, column: u32, text: &str) {
        let sheet = server.book().host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, row, column).unwrap();
        let answer = server.execute_current(
            Request::Intent(Intent::EnterCell {
                at: Key::of(at),
                text: text.into(),
            }),
            None,
        );
        assert!(answer.reply.is_ok(), "{:?}", answer.reply);
    }

    fn number(server: &Server, row: u32, column: u32) -> Option<f64> {
        let sheet = server.book().host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, row, column).unwrap();
        match server.book().project(vec![at])[0].value() {
            calc_host::ProjectedValue::Calculated { value, .. } => value.as_number(),
            other => panic!("expected an engine calculation at {at:?}: {other:?}"),
        }
    }

    fn opened(bytes: Vec<u8>) -> Server {
        let mut server = Server::new();
        server.set_open_origin(FileOrigin::Local);
        let answer = server.execute_current(
            Request::Open {
                name: "book.xlsm".into(),
            },
            Some(bytes),
        );
        assert!(answer.reply.is_ok(), "{:?}", answer.reply);
        server
    }

    /// What the IDE did at the stop.
    #[derive(Debug)]
    struct Seen {
        frames: serde_json::Value,
        factor: serde_json::Value,
        applied: serde_json::Value,
    }

    /// The IDE: attach, break at `Scale = x * factor`, read the stop, give `Three` a new body in
    /// the module text the adapter shows, continue, and disconnect.
    fn ide(line: u32, ready: mpsc::Sender<()>) -> Seen {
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
        let shown = client.request(
            "source",
            json!({"source": source, "sourceReference": source["sourceReference"]}),
        );
        let shown = shown["content"].as_str().expect("the module's text");
        let edited = shown.replace("Three = 3", "Three = 4");
        assert_ne!(edited, shown);
        let applied = client.respond(
            "applyEdits",
            json!({"edits": [{"source": {"name": "Module1"}, "text": edited}]}),
        );
        client.request("continue", json!({"threadId": 1}));
        client.request("disconnect", json!({}));
        Seen {
            frames: stack["stackFrames"].clone(),
            factor: factor["result"].clone(),
            applied,
        }
    }

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. Debug VBA through the page's own server: a cell edit the page
    /// sends recalculates into the stopped UDF, the pump runs (the page's messages, which must
    /// not reach the server), the IDE edits `Three` at the stop, continue publishes 21; the next
    /// edit runs the edited code (32); Debug VBA off takes the edit into the workbook, which then
    /// runs it without the debugger, and Debug VBA on again shows the IDE the edited module.
    #[test]
    fn a_page_edit_stops_in_a_udf_under_the_debugger_and_its_edit_stays_after_debugging() {
        let _one = ONE_HOST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", UDFS),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", ""),
                ("ThisWorkbook", ""),
            ],
        );
        let mut server = opened(bytes);
        assert!(
            VbaDebugging::start(
                &mut server,
                Arc::new(|| {}),
                Box::new(|_| {}),
                Rc::new(|_| {})
            )
            .is_err(),
            "macros the person did not enable are not debugged"
        );
        assert!(
            server
                .execute_current(Request::EnableMacros, None)
                .reply
                .is_ok()
        );
        let (wake, woken) = mpsc::channel();
        let pumped = Rc::new(Cell::new(0u32));
        let stops = Rc::new(RefCell::new(Vec::new()));
        // An entry the page makes at the stop, inside a calculation: refused (dba1 D1 b).
        let entries = Rc::new(RefCell::new(None));
        let entered = Rc::new(RefCell::new(None));
        let c1 = cell(&server, 1, 3);
        let pump = {
            let pumped = Rc::clone(&pumped);
            let stops = Rc::clone(&stops);
            let entries = Rc::clone(&entries);
            let entered = Rc::clone(&entered);
            move |stopped| {
                stops.borrow_mut().push(stopped);
                pumped.set(pumped.get() + 1);
                if entered.borrow().is_none() {
                    let text = entry(8, c1, "9");
                    let answer = answer_in_break(&text, None, entries.borrow().as_ref());
                    *entered.borrow_mut() = Some(answer);
                }
            }
        };
        let (notices, notice) = notices();
        let debugging = VbaDebugging::start(
            &mut server,
            Arc::new(move || {
                let _ = wake.send(());
            }),
            Box::new(pump),
            notice,
        )
        .unwrap();
        *entries.borrow_mut() = debugging.entries().cloned();
        assert!(debugging.rendezvous().exists());
        assert!(server.book().debugging());
        let rendezvous = debugging.rendezvous().to_path_buf();

        // The line in the module text the adapter shows: the module keeps its Attribute line.
        let line = UDFS
            .lines()
            .position(|text| text.trim() == "Scale = x * factor")
            .map(|index| index as u32 + 1)
            .unwrap();
        let (ready, configured) = mpsc::channel();
        let ide = std::thread::spawn(move || ide(line, ready));
        // The owner thread's message loop: answer the adapter between calls.
        let deadline = Instant::now() + Duration::from_secs(60);
        while configured.try_recv().is_err() {
            assert!(Instant::now() < deadline, "the adapter did not configure");
            if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
                assert!(debugging.idle());
            }
        }
        enter(&mut server, 1, 1, "7");
        settle(&mut server);
        assert!(!debugging.in_break());
        // The page's edit recalculates the formula: the call stops at the breakpoint inside this
        // request until the IDE continues.
        enter(&mut server, 1, 2, "=Scale(A1)");
        settle(&mut server);
        assert!(!debugging.in_break());
        assert!(pumped.get() > 0, "the pump ran while VBA was stopped");
        // Stopped inside the recalculation: the app turns down external COM calls meanwhile, as
        // Excel rejects them there (dba1 D1 a, dc-kimh9).
        assert!(
            stops
                .borrow()
                .iter()
                .all(|stopped| *stopped == Stopped::InCalculation),
            "{stops:?}"
        );
        let seen = ide.join().unwrap();
        assert_eq!(
            seen.frames[0]["name"], "VBAProject.Module1.Scale",
            "{seen:?}"
        );
        assert_eq!(seen.factor, "3", "{seen:?}");
        assert_eq!(seen.applied["success"], true, "{seen:?}");
        // The stopped call kept its factor; the next call runs the edit.
        assert_eq!(number(&server, 1, 2), Some(21.0));
        let entered = entered.take().expect("the pump answered the entry");
        assert_eq!(
            failed(&entered),
            (Some(8), VBA_STOPPED_IN_CALCULATION.to_owned())
        );
        assert_eq!(held(&server, 1, 3), None);
        let workbook = server.workbook_id();
        assert_eq!(*notices.borrow(), [vba_stopped(workbook, true, true)]);
        debugging.settle(&mut server).unwrap();
        assert_eq!(
            *notices.borrow(),
            [vba_stopped(workbook, true, true), vba_stopped(workbook, false, false)]
        );
        assert!(server.book().changed());
        enter(&mut server, 1, 1, "8");
        settle(&mut server);
        assert_eq!(number(&server, 1, 2), Some(32.0));

        // Debug VBA off: the IDE's connection closes, the rendezvous file goes, the edited project
        // runs without the debugger.
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.stop(&mut server).unwrap();
        assert!(!rendezvous.exists());
        assert!(!server.book().debugging());
        enter(&mut server, 1, 1, "9");
        settle(&mut server);
        assert_eq!(number(&server, 1, 2), Some(36.0));

        // Debug VBA on again: the IDE is shown the module as edited.
        let session = server.book_mut().begin_debugging().unwrap();
        let module = session
            .modules()
            .iter()
            .find(|module| module.name == "Module1")
            .expect("Module1")
            .text
            .clone();
        assert!(module.contains("Three = 4"), "{module}");
        assert!(!module.contains("Three = 3"), "{module}");
        drop(session);
        server.book_mut().end_debugging().unwrap();
    }

    fn cell(server: &Server, row: u32, column: u32) -> calc_value::CellKey {
        let sheet = server.book().host().sheets()[0].id();
        calc_value::CellKey::new(sheet, row, column).unwrap()
    }

    /// The page's message for an entry made while VBA is stopped.
    fn entry(id: u64, at: calc_value::CellKey, text: &str) -> String {
        let request = Request::EnterWhileStopped {
            at: Key::of(at),
            text: text.into(),
        };
        wire::encode(&ToServer { id, request })
    }

    /// What the app posted to the page, and the notice that posts it.
    fn notices() -> (Rc<RefCell<Vec<String>>>, Rc<dyn Fn(String)>) {
        let notices: Rc<RefCell<Vec<String>>> = Rc::default();
        let sink = Rc::clone(&notices);
        (notices, Rc::new(move |text| sink.borrow_mut().push(text)))
    }

    fn failed(answer: &BreakAnswer) -> (Option<u64>, String) {
        match answer.reply.as_deref().map(wire::decode) {
            Some(Ok(FromServer::Failed { id, message })) => (id, message),
            other => panic!("not a failure: {other:?}"),
        }
    }

    fn replied(answer: &BreakAnswer) -> (u64, Reply) {
        match answer.reply.as_deref().map(wire::decode) {
            Some(Ok(FromServer::Reply { id, reply })) => (id, reply),
            other => panic!("not a reply: {other:?}"),
        }
    }

    /// The value a cell holds: its literal, or what the engine calculated.
    fn held(server: &Server, row: u32, column: u32) -> Option<f64> {
        let sheet = server.book().host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, row, column).unwrap();
        match server.book().project(vec![at])[0].value() {
            calc_host::ProjectedValue::Literal(value)
            | calc_host::ProjectedValue::Calculated { value, .. } => value.as_number(),
            _ => None,
        }
    }

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. A macro the page runs stops at its `Stop` under the debugger;
    /// the page's messages the pump dispatches meanwhile are answered without the server, as in
    /// Excel's break mode (dba1's VBE answers D3 a, D1 b): another macro gets VBA's "Can't execute
    /// code in break mode" and does not run, a cell edit is refused. Continue finishes the macro.
    #[test]
    fn a_macro_started_while_vba_is_stopped_at_a_stop_does_not_run() {
        let _one = ONE_HOST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", MACROS),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", ""),
                ("ThisWorkbook", ""),
            ],
        );
        let mut server = opened(bytes);
        assert!(
            server
                .execute_current(Request::EnableMacros, None)
                .reply
                .is_ok()
        );
        let c1 = cell(&server, 1, 3);
        let c2 = cell(&server, 2, 3);
        // The page's messages while the macro is stopped, as the app's pump dispatches them.
        let answers = Rc::new(RefCell::new(Vec::new()));
        let stops = Rc::new(RefCell::new(Vec::new()));
        let entries = Rc::new(RefCell::new(None));
        let pump = {
            let answers = Rc::clone(&answers);
            let stops = Rc::clone(&stops);
            let entries = Rc::clone(&entries);
            move |stopped| {
                stops.borrow_mut().push(stopped);
                if !answers.borrow().is_empty() {
                    return;
                }
                for request in [
                    Request::RunVbaProcedure {
                        procedure: "Module1.OtherMacro".into(),
                    },
                    Request::Intent(Intent::EnterCell {
                        at: Key::of(c1),
                        text: "9".into(),
                    }),
                ] {
                    let text = wire::encode(&ToServer { id: 7, request });
                    let answer = answer_in_break(&text, None, entries.borrow().as_ref());
                    answers.borrow_mut().push(answer);
                }
                let answer = answer_in_break(&entry(7, c2, "6"), None, entries.borrow().as_ref());
                answers.borrow_mut().push(answer);
            }
        };
        let (wake, woken) = mpsc::channel();
        let debugging = VbaDebugging::start(
            &mut server,
            Arc::new(move || {
                let _ = wake.send(());
            }),
            Box::new(pump),
            Rc::new(|_| {}),
        )
        .unwrap();
        *entries.borrow_mut() = debugging.entries().cloned();
        // The IDE: attached with a breakpoint in OtherMacro, which never runs; the stop is the
        // `Stop` statement's.
        let line = MACROS
            .lines()
            .position(|text| text.trim() == "Range(\"D3\").Value = 3")
            .map(|index| index as u32 + 1)
            .unwrap();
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
        let deadline = Instant::now() + Duration::from_secs(60);
        while configured.try_recv().is_err() {
            assert!(Instant::now() < deadline, "the adapter did not configure");
            if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
                assert!(debugging.idle());
            }
        }
        let run = server.execute_current(
            Request::RunVbaProcedure {
                procedure: "Module1.FirstMacro".into(),
            },
            None,
        );
        match run.reply {
            Ok(Reply::VbaRun(outcome)) => assert!(
                matches!(outcome.outcome, wire::VbaOutcome::Success { .. }),
                "{outcome:?}"
            ),
            other => panic!("not a macro run: {other:?}"),
        }
        let frames = ide.join().unwrap();
        assert_eq!(
            frames[0]["name"], "VBAProject.Module1.FirstMacro",
            "{frames}"
        );
        // Stopped in a macro run: external COM calls are served, as Excel serves them (dba1 D3).
        let stops = stops.take();
        assert!(!stops.is_empty());
        assert!(
            stops.iter().all(|stopped| *stopped == Stopped::InRun),
            "{stops:?}"
        );
        let answers = answers.take();
        assert_eq!(answers.len(), 3, "{answers:?}");
        assert!(answers[0].break_mode_box);
        assert_eq!(failed(&answers[0]), (Some(7), BREAK_MODE.to_owned()));
        assert!(!answers[1].break_mode_box);
        assert_eq!(failed(&answers[1]), (Some(7), VBA_STOPPED.to_owned()));
        // An entry the page made while stopped (not a command) is taken at the macro's Stop.
        assert!(!answers[2].break_mode_box);
        assert_eq!(
            replied(&answers[2]),
            (7, Reply::EnteredWhileStopped),
            "{answers:?}"
        );
        // The macro ran on after the stop; the other macro and the command never reached the
        // workbook; the entry did.
        assert_eq!(held(&server, 1, 4), Some(1.0));
        assert_eq!(held(&server, 2, 4), Some(2.0));
        assert_eq!(held(&server, 3, 4), None);
        assert_eq!(held(&server, 1, 3), None);
        assert_eq!(held(&server, 2, 3), Some(6.0));
        // Not a request: a new page's start is dropped.
        assert_eq!(
            answer_in_break("hello", None, None),
            BreakAnswer {
                reply: None,
                break_mode_box: false
            }
        );
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.stop(&mut server).unwrap();
    }

    /// Native-only: the agent listens on a loopback socket and writes the rendezvous file in the
    /// temp folder. The page's Debug VBA switch: refused before the person enabled the macros;
    /// on listens (the summary says so), on again keeps it, off removes the rendezvous file, and
    /// a replaced workbook drops the old one's debugging.
    #[test]
    fn the_pages_debug_vba_switch_turns_the_debugger_on_and_off() {
        let _one = ONE_HOST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", MACROS),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", ""),
                ("ThisWorkbook", ""),
            ],
        );
        let mut server = opened(bytes.clone());
        let mut debugging = None;
        let turn = |server: &mut Server, debugging: &mut Option<VbaDebugging>, on| {
            switch(
                debugging,
                server,
                on,
                Arc::new(|| {}),
                Box::new(|_| {}),
                Rc::new(|_| {}),
            )
        };
        assert!(turn(&mut server, &mut debugging, true).is_err());
        assert!(debugging.is_none());
        assert!(
            server
                .execute_current(Request::EnableMacros, None)
                .reply
                .is_ok()
        );
        let summary =
            |server: &mut Server| match server.execute_current(Request::Summary, None).reply {
                Ok(Reply::Summary(summary)) => summary.vba_debugging,
                other => panic!("not a summary: {other:?}"),
            };
        assert!(!summary(&mut server));
        let process = Some(std::process::id());
        assert_eq!(turn(&mut server, &mut debugging, true), Ok(process));
        let rendezvous = debugging.as_ref().unwrap().rendezvous().to_path_buf();
        assert!(rendezvous.exists());
        assert!(summary(&mut server));
        assert_eq!(turn(&mut server, &mut debugging, true), Ok(process));
        assert_eq!(turn(&mut server, &mut debugging, false), Ok(None));
        assert!(!rendezvous.exists());
        assert!(!summary(&mut server));
        assert_eq!(turn(&mut server, &mut debugging, false), Ok(None));

        // A replaced workbook: the old one's debugging goes, the new one is not debugged.
        assert_eq!(turn(&mut server, &mut debugging, true), Ok(process));
        assert!(
            server
                .execute_current(
                    Request::Open {
                        name: "other.xlsm".into()
                    },
                    Some(bytes)
                )
                .reply
                .is_ok()
        );
        assert_eq!(turn(&mut server, &mut debugging, false), Ok(None));
        assert!(!rendezvous.exists());
        assert!(!summary(&mut server));
    }

    /// `StopMacro` stops at a `Stop` between two writes; `Unused` never runs (the IDE's
    /// breakpoint).
    /// `State` reads Application.CalculationState for a watch at the Stop (a watch naming it
    /// directly is refused while the project does not use it, dc-k7ic2).
    const STOP_MACRO: &str = "Attribute VB_Name = \"Module1\"\nPublic Sub StopMacro()\n    Range(\"F1\").Value = 1\n    Stop\n    Range(\"F2\").Value = 2\nEnd Sub\n\nPublic Sub Unused()\n    Range(\"H1\").Value = 1\nEnd Sub\n\nPublic Function State() As Long\n    State = Application.CalculationState\nEnd Function\n";

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. A macro (run as COM's Application.Run runs it; the page has no
    /// macro route, dc-euei) stops at its `Stop` under the debugger, and the page is told VBA
    /// stopped. The entry the page then makes (A1 = 5) is taken through the session the stopped
    /// macro lent, as Excel's break mode at a macro's Stop takes it (dba1's VBE answers D3 b): at
    /// the stop A1 reads 5 and B1 = A1*3 still 3. On continue the macro finishes and the waiting
    /// calculation runs (B1 = 15), and the page is told VBA went on. (That the entry's Change is
    /// dropped: a_worksheet_change_under_the_debugger_stops_at_its_stop_and_an_entry_there_is_taken.)
    #[test]
    fn an_entry_at_a_macro_stop_is_taken_and_its_calculation_waits_for_the_macro() {
        let _one = ONE_HOST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", STOP_MACRO),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", ""),
                ("ThisWorkbook", ""),
            ],
        );
        let mut server = opened(bytes);
        assert!(
            server
                .execute_current(Request::EnableMacros, None)
                .reply
                .is_ok()
        );
        enter(&mut server, 1, 1, "1");
        enter(&mut server, 1, 2, "=A1*3");
        settle(&mut server);
        assert_eq!(number(&server, 1, 2), Some(3.0));

        let a1 = cell(&server, 1, 1);
        let entries = Rc::new(RefCell::new(None));
        let entered = Rc::new(RefCell::new(None));
        let pump = {
            let entries = Rc::clone(&entries);
            let entered = Rc::clone(&entered);
            move |_| {
                if entered.borrow().is_none() {
                    let text = entry(9, a1, "5");
                    let answer = answer_in_break(&text, None, entries.borrow().as_ref());
                    *entered.borrow_mut() = Some(answer);
                }
            }
        };
        let (notices, notice) = notices();
        let (wake, woken) = mpsc::channel();
        let debugging = VbaDebugging::start(
            &mut server,
            Arc::new(move || {
                let _ = wake.send(());
            }),
            Box::new(pump),
            notice,
        )
        .unwrap();
        *entries.borrow_mut() = debugging.entries().cloned();
        let line = STOP_MACRO
            .lines()
            .position(|text| text.trim() == "Range(\"H1\").Value = 1")
            .map(|index| index as u32 + 1)
            .unwrap();
        let (ready, configured) = mpsc::channel();
        let ide = std::thread::spawn(move || {
            let mut client = ide::attached("Module1", line);
            ready.send(()).unwrap();
            client.event("stopped");
            // Leave the owner thread waiting long enough to run its pump, which takes the entry.
            std::thread::sleep(Duration::from_millis(200));
            let stack = client.request("stackTrace", json!({"threadId": 1}));
            let frame = stack["stackFrames"][0]["id"].clone();
            let mut read = |expression: &str| {
                client.respond(
                    "evaluate",
                    json!({"expression": expression, "frameId": frame, "context": "watch"}),
                )
            };
            let read_a1 = read("Range(\"A1\").Value");
            let read_b1 = read("Range(\"B1\").Value");
            let state = read("State()");
            client.request("continue", json!({"threadId": 1}));
            client.request("disconnect", json!({}));
            (stack["stackFrames"].clone(), read_a1, read_b1, state)
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        while configured.try_recv().is_err() {
            assert!(Instant::now() < deadline, "the adapter did not configure");
            if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
                assert!(debugging.idle());
            }
        }
        let run = server.execute_current(
            Request::RunVbaProcedure {
                procedure: "Module1.StopMacro".into(),
            },
            None,
        );
        match run.reply {
            Ok(Reply::VbaRun(outcome)) => assert!(
                matches!(outcome.outcome, wire::VbaOutcome::Success { .. }),
                "{outcome:?}"
            ),
            other => panic!("not a macro run: {other:?}"),
        }
        let (frames, read_a1, read_b1, state) = ide.join().unwrap();
        assert_eq!(
            frames[0]["name"], "VBAProject.Module1.StopMacro",
            "{frames}"
        );
        let entered = entered.take().expect("the pump answered the entry");
        assert_eq!(replied(&entered), (9, Reply::EnteredWhileStopped));
        // At the stop: A1 took the entry, B1 had not recalculated.
        assert_eq!(read_a1["body"]["result"], "5", "{read_a1}");
        assert_eq!(read_b1["body"]["result"], "3", "{read_b1}");
        // Its calculation is pending: xlPending (2), as Excel reports it there (dba1 D3 b).
        assert_eq!(state["body"]["result"], "2", "{state}");
        settle(&mut server);
        assert_eq!(held(&server, 1, 1), Some(5.0));
        assert_eq!(number(&server, 1, 2), Some(15.0));
        assert_eq!(held(&server, 1, 6), Some(1.0));
        assert_eq!(held(&server, 2, 6), Some(2.0));
        let workbook = server.workbook_id();
        assert_eq!(*notices.borrow(), [vba_stopped(workbook, true, false)]);
        debugging.settle(&mut server).unwrap();
        assert_eq!(
            *notices.borrow(),
            [vba_stopped(workbook, true, false), vba_stopped(workbook, false, false)]
        );
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.stop(&mut server).unwrap();
    }

    /// Sheet1's `Worksheet_Change`: an entry into E1 doubles into F1, stops at `Stop`, then
    /// writes F2. The Change of F1 (the handler's own write) sets G1; each Change of A1 counts
    /// in H2.
    const SHEET_CHANGE: &str = "Private Sub Worksheet_Change(ByVal Target As Range)\n    If Target.Address = \"$A$1\" Then Range(\"H2\").Value = Range(\"H2\").Value + 1\n    If Target.Address = \"$F$1\" Then Range(\"G1\").Value = 1\n    If Target.Address <> \"$E$1\" Then Exit Sub\n    Range(\"F1\").Value = Target.Value * 2\n    Stop\n    Range(\"F2\").Value = 2\nEnd Sub\n";
    /// A line the IDE's breakpoint holds and nothing runs.
    const UNUSED: &str = "Attribute VB_Name = \"Module1\"\nPublic Sub Unused()\n    Range(\"H1\").Value = 1\nEnd Sub\n";

    /// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous
    /// file from the temp folder. dc-95pu4: under the debugger a workbook's document event
    /// handlers attach and run in VM3 frames. The page's entry E1 = 7 raises Sheet1's
    /// Worksheet_Change, which writes F1 = 14 (whose own Change, raised inside the handler, runs
    /// nested on its run and sets G1) and stops at its `Stop`. The entry the page makes at the stop
    /// (A1 = 5) is taken through the session the event lent, with its calculation pending (B1 =
    /// A1*3 still 3) and its own Change dropped (H2 stays 1), as Excel's break mode takes it
    /// (dba1 D3 b, D4). On continue the handler finishes (F2) and the waiting calculation runs
    /// (B1 = 15).
    #[test]
    fn a_worksheet_change_under_the_debugger_stops_at_its_stop_and_an_entry_there_is_taken() {
        let _one = ONE_HOST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", UNUSED),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", SHEET_CHANGE),
                ("ThisWorkbook", ""),
            ],
        );
        let mut server = opened(bytes);
        assert!(
            server
                .execute_current(Request::EnableMacros, None)
                .reply
                .is_ok()
        );
        enter(&mut server, 1, 1, "1");
        enter(&mut server, 1, 2, "=A1*3");
        settle(&mut server);
        assert_eq!(number(&server, 1, 2), Some(3.0));

        let a1 = cell(&server, 1, 1);
        let entries = Rc::new(RefCell::new(None));
        let entered = Rc::new(RefCell::new(None));
        let stops = Rc::new(RefCell::new(Vec::new()));
        let pump = {
            let stops = Rc::clone(&stops);
            let entries = Rc::clone(&entries);
            let entered = Rc::clone(&entered);
            move |stopped| {
                stops.borrow_mut().push(stopped);
                if entered.borrow().is_none() {
                    let text = entry(9, a1, "5");
                    let answer = answer_in_break(&text, None, entries.borrow().as_ref());
                    *entered.borrow_mut() = Some(answer);
                }
            }
        };
        let (notices, notice) = notices();
        let (wake, woken) = mpsc::channel();
        let debugging = VbaDebugging::start(
            &mut server,
            Arc::new(move || {
                let _ = wake.send(());
            }),
            Box::new(pump),
            notice,
        )
        .unwrap();
        *entries.borrow_mut() = debugging.entries().cloned();
        let line = UNUSED
            .lines()
            .position(|text| text.trim() == "Range(\"H1\").Value = 1")
            .map(|index| index as u32 + 1)
            .unwrap();
        let (ready, configured) = mpsc::channel();
        let ide = std::thread::spawn(move || {
            let mut client = ide::attached("Module1", line);
            ready.send(()).unwrap();
            client.event("stopped");
            // Leave the owner thread waiting long enough to run its pump, which takes the entry.
            std::thread::sleep(Duration::from_millis(200));
            let stack = client.request("stackTrace", json!({"threadId": 1}));
            let frame = stack["stackFrames"][0]["id"].clone();
            let mut read = |expression: &str| {
                client.respond(
                    "evaluate",
                    json!({"expression": expression, "frameId": frame, "context": "watch"}),
                )["body"]["result"]
                    .clone()
            };
            let reads = [
                read("Range(\"A1\").Value"),
                read("Range(\"B1\").Value"),
                read("Range(\"F1\").Value"),
                read("Range(\"G1\").Value"),
            ];
            client.request("continue", json!({"threadId": 1}));
            client.request("disconnect", json!({}));
            (stack["stackFrames"].clone(), reads)
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        while configured.try_recv().is_err() {
            assert!(Instant::now() < deadline, "the adapter did not configure");
            if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
                assert!(debugging.idle());
            }
        }
        // The page's entry into E1: its Change stops at the handler's Stop.
        enter(&mut server, 1, 5, "7");
        let (frames, reads) = ide.join().unwrap();
        assert_eq!(
            frames[0]["name"], "VBAProject.Sheet1.Worksheet_Change",
            "{frames}"
        );
        // Stopped in an event run: external COM calls are served, as at a macro's Stop.
        let stops = stops.take();
        assert!(!stops.is_empty());
        assert!(
            stops.iter().all(|stopped| *stopped == Stopped::InRun),
            "{stops:?}"
        );
        let entered = entered.take().expect("the pump answered the entry");
        assert_eq!(replied(&entered), (9, Reply::EnteredWhileStopped));
        // At the stop: A1 took the entry, B1 had not recalculated, F1 and G1 were written.
        assert_eq!(reads, [json!("5"), json!("3"), json!("14"), json!("1")]);
        settle(&mut server);
        assert_eq!(held(&server, 1, 1), Some(5.0));
        assert_eq!(number(&server, 1, 2), Some(15.0));
        assert_eq!(held(&server, 1, 5), Some(7.0));
        assert_eq!(held(&server, 1, 6), Some(14.0));
        assert_eq!(held(&server, 2, 6), Some(2.0));
        assert_eq!(held(&server, 1, 7), Some(1.0));
        // A1's Change ran for the entry before debugging, not for the one made at the stop.
        assert_eq!(held(&server, 2, 8), Some(1.0));
        let workbook = server.workbook_id();
        assert_eq!(*notices.borrow(), [vba_stopped(workbook, true, false)]);
        debugging.settle(&mut server).unwrap();
        assert_eq!(
            *notices.borrow(),
            [vba_stopped(workbook, true, false), vba_stopped(workbook, false, false)]
        );
        while woken.try_recv().is_ok() {
            debugging.idle();
        }
        debugging.stop(&mut server).unwrap();
    }

    /// `Feed` writes A1, which B1 = Scale(A1) reads, then copies B1 to C1.
    const FEED: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\n    Scale = x * 3\nEnd Function\n\nPublic Sub Feed()\n    Range(\"A1\").Value = 7\n    Range(\"C1\").Value = Range(\"B1\").Value\nEnd Sub\n";

    /// Native-only: the agent listens on a loopback socket (its rendezvous file is in the temp
    /// folder). dc-95pu4: under the debugger every call runs in VM3 frames, so the VBA function a
    /// macro's write recalculates runs on that macro's run, as `Application.Run` from the macro
    /// does: B1 = Scale(A1) becomes 21 inside the macro, which copies it to C1.
    #[test]
    fn a_vba_function_a_macro_recalculates_under_the_debugger_runs_on_the_macros_run() {
        let _one = ONE_HOST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", FEED),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", ""),
                ("ThisWorkbook", ""),
            ],
        );
        let mut server = opened(bytes);
        assert!(
            server
                .execute_current(Request::EnableMacros, None)
                .reply
                .is_ok()
        );
        enter(&mut server, 1, 1, "1");
        enter(&mut server, 1, 2, "=Scale(A1)");
        settle(&mut server);
        assert_eq!(number(&server, 1, 2), Some(3.0));

        let (_notices, notice) = notices();
        let debugging =
            VbaDebugging::start(&mut server, Arc::new(|| {}), Box::new(|_| {}), notice).unwrap();
        let run = server.execute_current(
            Request::RunVbaProcedure {
                procedure: "Module1.Feed".into(),
            },
            None,
        );
        match run.reply {
            Ok(Reply::VbaRun(outcome)) => assert!(
                matches!(outcome.outcome, wire::VbaOutcome::Success { .. }),
                "{outcome:?}"
            ),
            other => panic!("not a macro run: {other:?}"),
        }
        settle(&mut server);
        let b1 = cell(&server, 1, 2);
        assert_eq!(
            number(&server, 1, 2),
            Some(21.0),
            "{:?}",
            server.book().project(vec![b1])[0].value()
        );
        assert_eq!(held(&server, 1, 3), Some(21.0));
        debugging.stop(&mut server).unwrap();
    }
}
