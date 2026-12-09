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
//! When no VBA runs, the waker tells the owner thread to call [`VbaDebugging::idle`]. Edits the IDE
//! applies at a stop are taken into the workbook's VBA project once the call returned
//! ([`VbaDebugging::settle`]). [`VbaDebugging::stop`] drops the agent (an attached IDE sees the
//! connection close) and compiles the project, edits included, to run again.
//!
//! Native only, as `calc-vba-debug` is; the Windows app wires the waker to a thread message and
//! the pump to its window messages.
// The Windows app calls it once its message loop wires Debug VBA (dc-21icn); until then only the
// test does.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use calc_vba_debug::{DebugHost, Options};
use dna_calc_worker::server::Server;

/// How often the agent runs the host's pump while VBA is stopped and no request arrives.
pub const PUMP_INTERVAL: Duration = Duration::from_millis(15);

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
    /// this thread call [`Self::idle`]. `pump` runs while VBA is stopped (the window's messages).
    pub fn start(
        server: &mut Server,
        wake: Arc<dyn Fn() + Send + Sync>,
        mut pump: Box<dyn FnMut()>,
    ) -> Result<Self, String> {
        let workbook = server.workbook_id();
        let book = server.book_mut();
        let program = book.name().to_owned();
        let session = book.begin_debugging()?;
        let edits: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
        let in_break = Rc::new(Cell::new(false));
        let flag = Rc::clone(&in_break);
        let sink = Rc::clone(&edits);
        let options = Options {
            program,
            wake: Some(wake),
            pump: Some((
                Box::new(move || {
                    let outer = flag.replace(true);
                    pump();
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

    /// The flag behind [`Self::in_break`], for a handler that runs inside the pump.
    pub fn break_flag(&self) -> Rc<Cell<bool>> {
        Rc::clone(&self.in_break)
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

    /// After a call into the server returned: the edits the run took go into the workbook's VBA
    /// project. Edits for a workbook the server no longer holds are dropped with it.
    pub fn settle(&self, server: &mut Server) -> Result<(), String> {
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
    use dna_calc_worker::wire::{Intent, Key, Request};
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
            VbaDebugging::start(&mut server, Arc::new(|| {}), Box::new(|| {})).is_err(),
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
        let pump = {
            let pumped = Rc::clone(&pumped);
            move || pumped.set(pumped.get() + 1)
        };
        let debugging = VbaDebugging::start(
            &mut server,
            Arc::new(move || {
                let _ = wake.send(());
            }),
            Box::new(pump),
        )
        .unwrap();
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
        let seen = ide.join().unwrap();
        assert_eq!(
            seen.frames[0]["name"], "VBAProject.Module1.Scale",
            "{seen:?}"
        );
        assert_eq!(seen.factor, "3", "{seen:?}");
        assert_eq!(seen.applied["success"], true, "{seen:?}");
        // The stopped call kept its factor; the next call runs the edit.
        assert_eq!(number(&server, 1, 2), Some(21.0));
        debugging.settle(&mut server).unwrap();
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
}
