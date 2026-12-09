//! A DNA Calc recalculation under the VBA debugger (dc-jz14k.16): a debug adapter
//! (`calcvba_dap::serve`, what `calcvba-cli dap` runs for DNA Kode) attaches to this process by
//! its id, sets a breakpoint in a worksheet function, and the recalculation of a formula calling
//! it stops there on this thread. The adapter reads the stack and the locals, continues, and the
//! formula's result is published once the call returns. The VBE's Reset at the stop ends the call:
//! the cell gets #VALUE!, as in Excel, and the IDE stays attached.
use std::cell::RefCell;
use std::io::{BufReader, PipeWriter};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
use calc_host_vba::{ModuleSource, ModuleTarget, Placement, WorkbookEvents};
use calc_vba_debug::{DebugHost, Options};
use calcvba_dap::framing::{read_dap, write_dap};
use serde_json::{Value, json};

#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
mod vba_project;

const UDFS: &str = "Public Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = 3\n    Scale = x * factor\nEnd Function\n";
/// `Scale` takes its factor from `Three`, which an edit at a stop in `Scale` can change.
const UDFS_CALLING: &str = "Public Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";
/// The same as the VBE writes a module: its name, and Scale's description inside the procedure.
const UDFS_DESCRIBED: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\nAttribute Scale.VB_Description = \"Scales x by three\"\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";
/// A workbook whose project has a standard module `Module1` (calc-doc's source-ingestion
/// fixture; its module texts are replaced, nothing of Excel's is read from it).
const LOCAL: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

/// The IDE's side of an adapter running on a thread of this process.
struct Client {
    input: PipeWriter,
    messages: Receiver<Value>,
    seq: i64,
    events: Vec<Value>,
}

impl Client {
    fn start() -> Self {
        let (adapter_in, input) = std::io::pipe().unwrap();
        let (output, adapter_out) = std::io::pipe().unwrap();
        std::thread::spawn(move || {
            let config = calcvba_dap::AdapterConfig {
                host: "calcvba-cli".into(),
                host_args: vec!["debug".into()],
            };
            let _ = calcvba_dap::serve(adapter_in, adapter_out, config);
        });
        let (tx, messages) = mpsc::channel();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Ok(Some(message)) = read_dap(&mut output) {
                if tx.send(message).is_err() {
                    return;
                }
            }
        });
        Self {
            input,
            messages,
            seq: 0,
            events: Vec::new(),
        }
    }

    fn next(&mut self) -> Value {
        self.messages
            .recv_timeout(Duration::from_secs(60))
            .expect("a message from the adapter")
    }

    /// The whole response to `command`, whether it succeeded or not.
    fn respond(&mut self, command: &str, arguments: Value) -> Value {
        self.seq += 1;
        let seq = self.seq;
        write_dap(
            &mut self.input,
            &json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
        )
        .unwrap();
        loop {
            let message = self.next();
            if message["type"] == "response" && message["request_seq"] == seq {
                return message;
            }
            self.events.push(message);
        }
    }

    fn request(&mut self, command: &str, arguments: Value) -> Value {
        let message = self.respond(command, arguments);
        assert_eq!(message["success"], true, "{command}: {message}");
        message["body"].clone()
    }

    fn event(&mut self, name: &str) -> Value {
        if let Some(index) = self.events.iter().position(|e| e["event"] == name) {
            return self.events.remove(index)["body"].clone();
        }
        loop {
            let message = self.next();
            if message["type"] == "event" && message["event"] == name {
                return message["body"].clone();
            }
            self.events.push(message);
        }
    }
}

/// What the IDE thread saw while the recalculation was stopped.
#[derive(Debug)]
struct Seen {
    reason: Value,
    frames: Value,
    locals: Vec<(String, String)>,
    /// A watch and an Immediate line evaluated at the stop: the adapter's result, or its error.
    evaluated: Vec<String>,
}

/// A process has one rendezvous file: one debug host at a time.
static ONE_HOST: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Attach by process id and set a breakpoint at `line` of `module`.
fn attached(module: &str, line: u32) -> Client {
    let mut client = Client::start();
    client.request(
        "initialize",
        json!({"adapterID": "calcvba", "linesStartAt1": true}),
    );
    client.request("attach", json!({"processId": std::process::id()}));
    client.event("initialized");
    let breakpoints = client.request(
        "setBreakpoints",
        json!({"source": {"name": module}, "breakpoints": [{"line": line}]}),
    );
    assert_eq!(
        breakpoints["breakpoints"][0]["verified"], true,
        "{breakpoints}"
    );
    client.request("configurationDone", json!({}));
    client
}

/// The IDE: attach, set the breakpoint, tell the owner thread it may calculate, then read the
/// stop and continue.
fn ide(module: &'static str, line: u32, ready: Sender<()>) -> Seen {
    let mut client = attached(module, line);
    ready.send(()).unwrap();
    let stopped = client.event("stopped");
    // Leave the owner thread waiting long enough to run its pump.
    std::thread::sleep(Duration::from_millis(50));
    let stack = client.request("stackTrace", json!({"threadId": 1}));
    let frame = stack["stackFrames"][0]["id"].clone();
    let scopes = client.request("scopes", json!({"frameId": frame}));
    let locals = scopes["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|scope| scope["name"] == "Locals")
        .expect("a Locals scope")["variablesReference"]
        .clone();
    let variables = client.request("variables", json!({"variablesReference": locals}));
    let locals = variables["variables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["name"].as_str().unwrap().to_string(),
                v["value"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let evaluated = [("x * factor", "watch"), ("x + factor", "repl")]
        .into_iter()
        .map(|(expression, context)| {
            let reply = client.respond(
                "evaluate",
                json!({"expression": expression, "frameId": frame, "context": context}),
            );
            match reply["success"].as_bool() {
                Some(true) => reply["body"]["result"].as_str().unwrap().to_string(),
                _ => format!("error: {}", reply["message"]),
            }
        })
        .collect();
    client.request("continue", json!({"threadId": 1}));
    client.request("disconnect", json!({}));
    Seen {
        reason: stopped["reason"].clone(),
        frames: stack["stackFrames"].clone(),
        locals,
        evaluated,
    }
}

fn drain(session: &mut HostSession) {
    for _ in 0..1000 {
        if !session.has_pending_calculation() {
            return;
        }
        let progress = session.advance_calculation();
        assert!(
            !matches!(
                progress,
                calc_host::HostProgress::Failed(_) | calc_host::HostProgress::Waiting { .. }
            ),
            "{progress:?}"
        );
    }
    panic!("calculation did not complete");
}

fn value(session: &HostSession, row: u32, column: u32) -> calc_value::CalcValue {
    let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
    let page = calc_host::project(
        session.host(),
        &calc_host::ProjectionRequest { cells: vec![at] },
    )
    .unwrap();
    match page.cells()[0].value() {
        calc_host::ProjectedValue::Calculated { value, .. } => value.clone(),
        other => panic!("expected an engine calculation at {at:?}: {other:?}"),
    }
}

/// Debug `project`, installed in `session`, while a formula calling `Scale` is entered: the
/// recalculation stops at `Scale = x * factor` in `module` and the IDE reads the stop and
/// continues.
fn debug_a_recalculation(
    mut session: HostSession,
    project: Rc<WorkbookEvents>,
    module: &'static str,
) {
    let _one = ONE_HOST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let sheet = session.host().sheets()[0].id();
    let debugger = project
        .debugger()
        .expect("a project loaded for the debugger");
    // The line in the text the project compiled, which the adapter shows: a module read from a
    // file keeps its Attribute lines, as an exported .bas file does.
    let line = debugger
        .modules()
        .iter()
        .find(|m| m.name == module)
        .expect("the module")
        .text
        .lines()
        .position(|text| text.trim() == "Scale = x * factor")
        .map(|index| index as u32 + 1)
        .expect("the statement's line");
    project.clone().install(&mut session);
    let (wake, woken) = mpsc::channel();
    // While VBA is stopped the host's pump runs; VBA it would start in the stopped session is
    // refused there, never run inside the stop.
    let competing = Rc::new(RefCell::new(Vec::new()));
    let pump = {
        let project = Rc::clone(&project);
        let competing = Rc::clone(&competing);
        move || {
            if competing.borrow().is_empty() {
                let call = project
                    .functions()
                    .call("Scale", &[calc_value::CalcValue::number(1.0)]);
                competing.borrow_mut().push(call);
            }
        }
    };
    let host = DebugHost::listen(
        debugger,
        Options {
            program: "book.xlsm".into(),
            wake: Some(Arc::new(move || {
                let _ = wake.send(());
            })),
            pump: Some((Box::new(pump), Duration::from_millis(5))),
            on_edit: None,
        },
    )
    .unwrap();
    assert!(host.rendezvous().exists());

    let (ready, configured) = mpsc::channel();
    let ide = std::thread::spawn(move || ide(module, line, ready));
    // The owner thread's message loop: answer the adapter between calls until it is set up.
    let deadline = Instant::now() + Duration::from_secs(60);
    while configured.try_recv().is_err() {
        assert!(Instant::now() < deadline, "the adapter did not configure");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            assert!(host.idle());
        }
    }

    let a1 = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
    let b1 = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: a1,
                text: "7".into()
            })
            .accepted()
    );
    // Entering the formula calculates it: the call stops at the breakpoint on this thread until
    // the adapter continues.
    assert!(
        session
            .dispatch(SkinIntent::EnterCell {
                at: b1,
                text: "=Scale(A1)".into()
            })
            .accepted()
    );
    drain(&mut session);
    assert_eq!(value(&session, 1, 2), calc_value::CalcValue::number(21.0));

    // The adapter's disconnect reaches the agent between calls.
    while !ide.is_finished() {
        assert!(
            Instant::now() < deadline + Duration::from_secs(60),
            "the adapter did not finish"
        );
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            host.idle();
        }
    }
    let seen = ide.join().unwrap();
    assert_eq!(seen.reason, "breakpoint", "{seen:?}");
    assert_eq!(
        seen.frames[0]["name"],
        // As the VBE's Call Stack names it: project, module, procedure.
        format!("VBAProject.{module}.Scale"),
        "{seen:?}"
    );
    assert_eq!(seen.frames[0]["line"], line, "{seen:?}");
    let local = |name: &str| {
        seen.locals
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(local("x"), Some("7"), "{seen:?}");
    assert_eq!(local("factor"), Some("3"), "{seen:?}");
    // Watches and the Immediate window compile in the stopped procedure.
    assert_eq!(seen.evaluated, ["21", "10"], "{seen:?}");
    let competing = competing.borrow();
    assert_eq!(competing.len(), 1, "the pump ran while VBA was stopped");
    let refused = competing[0]
        .as_ref()
        .expect_err("no VBA runs in the stopped session");
    assert!(refused.contains("reentry"), "{refused}");
    drop(host);
    assert!(!calcvba_debug_wire::rendezvous_path(std::process::id()).exists());
}

/// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous file
/// in the temp folder.
#[test]
fn a_recalculation_stops_at_a_breakpoint_in_a_udf_and_continue_publishes_its_result() {
    let session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package()).named("book.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let project = calc_host_vba::prepare_for_debugging(
        &Placement::thread_default(),
        session.host(),
        "book.xlsm",
        &[ModuleSource {
            name: "Udfs".into(),
            source: UDFS.into(),
            target: ModuleTarget::Standard,
        }],
        10_000,
    )
    .unwrap();
    debug_a_recalculation(session, project, "Udfs");
}

/// Native-only: as above, for the project of an opened workbook file, which is how DNA Calc
/// loads a workbook's VBA.
#[test]
fn an_opened_workbook_project_stops_in_its_udf_under_the_debugger() {
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", UDFS),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let session = HostSession::open(
        Arc::new(MemorySource::new(bytes).named("book.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let grant =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Full);
    let project = calc_host_vba::prepare_file_project_for_debugging(
        &Placement::thread_default(),
        &grant,
        session.host(),
        "book.xlsm",
        10_000,
        true,
    )
    .unwrap()
    .expect("the workbook's project");
    debug_a_recalculation(session, project, "Module1");
}

/// What the IDE saw around a Reset.
#[derive(Debug)]
struct Reset {
    /// The stop it reset at, and the next one.
    stops: [Value; 2],
    /// The top frame at the second stop.
    frame: Value,
    /// Events other than the ones it waited for (no `terminated`: it stays attached).
    events: Vec<Value>,
}

/// The IDE for a Reset: at the first stop it asks for the VBE's Reset (DAP `terminate`), then
/// waits for the next stop at the same breakpoint and continues.
fn ide_resetting(module: &'static str, line: u32, ready: Sender<()>) -> Reset {
    let mut client = attached(module, line);
    ready.send(()).unwrap();
    let first = client.event("stopped");
    client.request("terminate", json!({}));
    let second = client.event("stopped");
    let stack = client.request("stackTrace", json!({"threadId": 1}));
    client.request("continue", json!({"threadId": 1}));
    client.request("disconnect", json!({}));
    Reset {
        stops: [first, second],
        frame: stack["stackFrames"][0].clone(),
        events: client.events,
    }
}

/// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous file
/// in the temp folder.
#[test]
fn the_vbes_reset_at_a_udf_stop_gives_value_error_and_the_breakpoint_stops_the_next_recalculation()
{
    let _one = ONE_HOST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package()).named("book.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let project = calc_host_vba::prepare_for_debugging(
        &Placement::thread_default(),
        session.host(),
        "book.xlsm",
        &[ModuleSource {
            name: "Udfs".into(),
            source: UDFS.into(),
            target: ModuleTarget::Standard,
        }],
        10_000,
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let a1 = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
    let b1 = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
    let debugger = project
        .debugger()
        .expect("a project loaded for the debugger");
    project.clone().install(&mut session);
    let (wake, woken) = mpsc::channel();
    let host = DebugHost::listen(
        debugger,
        Options {
            program: "book.xlsm".into(),
            wake: Some(Arc::new(move || {
                let _ = wake.send(());
            })),
            pump: None,
            on_edit: None,
        },
    )
    .unwrap();
    let (ready, configured) = mpsc::channel();
    let ide = std::thread::spawn(move || ide_resetting("Udfs", 4, ready));
    let deadline = Instant::now() + Duration::from_secs(60);
    while configured.try_recv().is_err() {
        assert!(Instant::now() < deadline, "the adapter did not configure");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            assert!(host.idle());
        }
    }
    let enter = |session: &mut HostSession, at, text: &str| {
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at,
                    text: text.into()
                })
                .accepted()
        );
        drain(session);
    };
    enter(&mut session, a1, "7");
    // Stops in Scale; the IDE resets there. The call ends, the recalculation completes and the
    // cell gets #VALUE!, as Excel gives it (dba1's VBE answers D1 d, Excel 16.0 build 20625).
    enter(&mut session, b1, "=Scale(A1)");
    assert_eq!(
        value(&session, 1, 2),
        calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Value)
    );
    // The IDE stayed attached and the breakpoint stays: the next recalculation stops again.
    enter(&mut session, a1, "8");
    assert_eq!(value(&session, 1, 2), calc_value::CalcValue::number(24.0));
    while !ide.is_finished() {
        assert!(Instant::now() < deadline + Duration::from_secs(60));
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            host.idle();
        }
    }
    let seen = ide.join().unwrap();
    assert_eq!(seen.stops[0]["reason"], "breakpoint", "{seen:?}");
    assert_eq!(seen.stops[1]["reason"], "breakpoint", "{seen:?}");
    assert_eq!(seen.frame["name"], "VBAProject.Udfs.Scale", "{seen:?}");
    assert_eq!(seen.frame["line"], 4, "{seen:?}");
    assert!(
        seen.events.iter().all(|e| e["event"] != "terminated"),
        "{seen:?}"
    );
}

/// What the IDE saw around an edit.
#[derive(Debug)]
struct Edit {
    /// The adapter's answer to the edit.
    applied: Value,
    /// The watch `factor` at the stop after the edit.
    factor: Value,
}

/// The IDE for edit and continue: at the first stop it applies `edited` (the module's whole new
/// text) and continues; at the next stop it reads the watch `factor` and continues.
fn ide_editing(module: &'static str, line: u32, edited: String, ready: Sender<()>) -> Edit {
    let mut client = attached(module, line);
    ready.send(()).unwrap();
    client.event("stopped");
    let applied = client.respond(
        "applyEdits",
        json!({"edits": [{"source": {"name": module}, "text": edited}]}),
    );
    client.request("continue", json!({"threadId": 1}));
    client.event("stopped");
    let stack = client.request("stackTrace", json!({"threadId": 1}));
    let factor = client.respond(
        "evaluate",
        json!({"expression": "factor", "frameId": stack["stackFrames"][0]["id"], "context": "watch"}),
    );
    client.request("continue", json!({"threadId": 1}));
    client.request("disconnect", json!({}));
    Edit { applied, factor }
}

/// Edit `project`'s `module` (UDFS_CALLING) at a stop in `Scale` during a recalculation: `Three`
/// returns 4 from its next call, and the host gets the module's new text.
/// Stops in Scale, edits Three at the stop, continues, and returns the session with the edits
/// the run took (module name and text), as the host got them.
fn edit_at_a_stop(
    mut session: HostSession,
    project: Rc<WorkbookEvents>,
    module: &'static str,
) -> (HostSession, Vec<(String, String)>) {
    let _one = ONE_HOST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let sheet = session.host().sheets()[0].id();
    let a1 = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
    let b1 = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
    let debugger = project
        .debugger()
        .expect("a project loaded for the debugger");
    // The text the project compiled (a file's module keeps its Attribute lines), as the IDE
    // shows and edits it.
    let text = debugger
        .modules()
        .iter()
        .find(|m| m.name == module)
        .expect("the module")
        .text
        .clone();
    let line = text
        .lines()
        .position(|text| text.trim() == "Scale = x * factor")
        .map(|index| index as u32 + 1)
        .expect("the statement's line");
    let edited = text.replace("Three = 3", "Three = 4");
    assert_ne!(edited, text);
    project.clone().install(&mut session);
    let (wake, woken) = mpsc::channel();
    let edits = Rc::new(RefCell::new(Vec::new()));
    let host = DebugHost::listen(
        debugger,
        Options {
            program: "book.xlsm".into(),
            wake: Some(Arc::new(move || {
                let _ = wake.send(());
            })),
            pump: None,
            on_edit: Some(Box::new({
                let edits = Rc::clone(&edits);
                move |module: &str, text: &str| {
                    edits
                        .borrow_mut()
                        .push((module.to_string(), text.to_string()));
                }
            })),
        },
    )
    .unwrap();
    let (ready, configured) = mpsc::channel();
    let ide = {
        let edited = edited.clone();
        std::thread::spawn(move || ide_editing(module, line, edited, ready))
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while configured.try_recv().is_err() {
        assert!(Instant::now() < deadline, "the adapter did not configure");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            assert!(host.idle());
        }
    }
    let enter = |session: &mut HostSession, at, text: &str| {
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at,
                    text: text.into()
                })
                .accepted()
        );
        drain(session);
    };
    enter(&mut session, a1, "7");
    // Stopped in Scale after `factor = Three()` ran: the edit changes Three from its next call.
    enter(&mut session, b1, "=Scale(A1)");
    assert_eq!(value(&session, 1, 2), calc_value::CalcValue::number(21.0));
    enter(&mut session, a1, "8");
    assert_eq!(value(&session, 1, 2), calc_value::CalcValue::number(32.0));
    while !ide.is_finished() {
        assert!(Instant::now() < deadline + Duration::from_secs(60));
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            host.idle();
        }
    }
    let seen = ide.join().unwrap();
    assert_eq!(seen.applied["success"], true, "{seen:?}");
    assert_eq!(seen.factor["body"]["result"], "4", "{seen:?}");
    // The host gets the module's code as the VBE shows it.
    let got = edits.borrow().clone();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, module);
    assert!(got[0].1.contains("    Three = 4"), "{got:?}");
    assert!(!got[0].1.contains("Attribute"), "{got:?}");
    assert!(!got[0].1.contains("DnaCalcWorksheetPrivate"), "{got:?}");
    assert!(
        !got[0]
            .1
            .lines()
            .any(|line| !line.is_empty() && line.trim().is_empty()),
        "{got:?}"
    );
    drop(host);
    let edits = edits.take();
    (session, edits)
}

/// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous file
/// in the temp folder.
#[test]
fn an_edit_at_a_udf_stop_runs_in_the_next_recalculation_and_reaches_the_host() {
    let session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package()).named("book.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let project = calc_host_vba::prepare_for_debugging(
        &Placement::thread_default(),
        session.host(),
        "book.xlsm",
        &[ModuleSource {
            name: "Udfs".into(),
            source: UDFS_CALLING.into(),
            target: ModuleTarget::Standard,
        }],
        10_000,
    )
    .unwrap();
    let _ = edit_at_a_stop(session, project, "Udfs");
}

/// Native-only: as above, for an opened workbook's project (Excel references, Attribute lines);
/// the host takes the edit into the workbook's project, and the workbook saved afterwards carries
/// the edited module, with its attributes, and runs it without the debugger.
#[test]
fn an_edit_at_a_udf_stop_in_an_opened_workbook_project_runs_in_the_next_recalculation_and_is_saved()
{
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", UDFS_DESCRIBED),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let open = |bytes: Vec<u8>| {
        HostSession::open(
            Arc::new(MemorySource::new(bytes).named("book.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap()
    };
    let session = open(bytes);
    let module = |session: &HostSession| {
        calc_host_vba::file_module_source(session.host(), "Module1")
            .unwrap()
            .expect("the module")
    };
    let before = module(&session);
    assert!(
        before.contains("Attribute VB_Name = \"Module1\""),
        "{before}"
    );
    assert!(
        before.contains("Attribute Scale.VB_Description"),
        "{before}"
    );
    let grant =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Full);
    let project = calc_host_vba::prepare_file_project_for_debugging(
        &Placement::thread_default(),
        &grant,
        session.host(),
        "book.xlsm",
        10_000,
        true,
    )
    .unwrap()
    .expect("the workbook's project");
    let (mut session, edits) = edit_at_a_stop(session, project, "Module1");
    // The host takes the run's edits into the workbook's project once the recalculation returned.
    for (name, text) in &edits {
        calc_host_vba::take_debugger_edit(&mut session, name, text).unwrap();
    }
    let expected = before.replace("Three = 3", "Three = 4");
    assert_ne!(expected, before);
    assert_eq!(module(&session), expected);
    let mut saved = Vec::new();
    session
        .save(&calc_host::SavePolicy::default(), &mut saved)
        .unwrap();
    let mut reopened = open(saved);
    assert_eq!(module(&reopened), expected);
    let project = calc_host_vba::prepare_file_project(
        &Placement::thread_default(),
        &grant,
        reopened.host(),
        "book.xlsm",
        10_000,
        None,
    )
    .unwrap()
    .expect("the saved workbook's project");
    project.install(&mut reopened);
    let sheet = reopened.host().sheets()[0].id();
    for (column, text) in [(1, "8"), (2, "=Scale(A1)")] {
        let at = calc_host::value::CellKey::new(sheet, 1, column).unwrap();
        assert!(
            reopened
                .dispatch(SkinIntent::EnterCell {
                    at,
                    text: text.into()
                })
                .accepted()
        );
        drain(&mut reopened);
    }
    assert_eq!(value(&reopened, 1, 2), calc_value::CalcValue::number(32.0));
}
