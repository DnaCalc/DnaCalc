//! A DNA Calc recalculation under the VBA debugger (dc-jz14k.16): a debug adapter
//! (`calcvba_dap::serve`, what `calcvba-cli dap` runs for DNA Kode) attaches to this process by
//! its id, sets a breakpoint in a worksheet function, and the recalculation of a formula calling
//! it stops there on this thread. The adapter reads the stack and the locals, continues, and the
//! formula's result is published once the call returns. The VBE's Reset at the stop ends the call:
//! the cell gets #VALUE!, as in Excel, and the IDE stays attached.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
use calc_host_vba::{ModuleSource, ModuleTarget, Placement, WorkbookEvents};
use calc_vba_debug::{DebugHost, Options};
use serde_json::{Value, json};

#[path = "support/ide.rs"]
pub(crate) mod ide;
use ide::{attached, attached_to};
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
pub(crate) mod vba_project;

const UDFS: &str = "Public Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = 3\n    Scale = x * factor\nEnd Function\n";
/// `Scale` takes its factor from `Three`, which an edit at a stop in `Scale` can change.
const UDFS_CALLING: &str = "Public Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";
/// The same as the VBE writes a module: its name, and Scale's description inside the procedure.
const UDFS_DESCRIBED: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\nAttribute Scale.VB_Description = \"Scales x by three\"\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";
/// A workbook whose project has a standard module `Module1` (calc-doc's source-ingestion
/// fixture; its module texts are replaced, nothing of Excel's is read from it).
pub(crate) const LOCAL: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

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
pub(crate) static ONE_HOST: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
            ..Options::default()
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
            ..Options::default()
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
    // ... and the calculation is done: CalculationState xlDone (0), as Excel reports it there.
    assert_eq!(session.host().calculation_state(), 0);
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
fn ide_editing(source: &Value, line: u32, edited: String, ready: Sender<()>) -> Edit {
    let mut client = attached_to(source, line);
    ready.send(()).unwrap();
    client.event("stopped");
    let applied = client.respond(
        "applyEdits",
        json!({"edits": [{"source": source, "text": edited}]}),
    );
    client.request("continue", json!({"threadId": 1}));
    client.event("stopped");
    let stack = client.request("stackTrace", json!({"threadId": 1}));
    let at = &stack["stackFrames"][0]["source"];
    assert_eq!(at["path"], source["path"], "{at}");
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
    file: Option<&std::path::Path>,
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
    let compiled = debugger
        .modules()
        .iter()
        .find(|m| m.name == module)
        .expect("the module")
        .text
        .clone();
    let (source, files, text) = match file {
        None => (json!({"name": module}), Vec::new(), compiled),
        Some(file) => {
            let path = file.to_str().unwrap().to_owned();
            let text = std::fs::read_to_string(file).unwrap();
            assert_ne!(text, compiled);
            (json!({"path": path}), vec![(module.to_owned(), path, text.clone())], text)
        }
    };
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
            files,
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
        std::thread::spawn(move || ide_editing(&source, line, edited, ready))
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
    let _ = edit_at_a_stop(session, project, "Udfs", None);
}

/// Native-only: as above, for an opened workbook's project (Excel references, Attribute lines);
/// the host takes the edit into the workbook's project, and the workbook saved afterwards carries
/// the edited module, with its attributes, and runs it without the debugger.
#[test]
fn an_edit_at_a_udf_stop_in_an_opened_workbook_project_runs_in_the_next_recalculation_and_is_saved() {
    edited_in_an_opened_workbook(false);
}

/// Native-only: as above, with the module's exported file in the IDE, which has the `Attribute`
/// lines where Excel writes them and not what the compile adds for the private function.
#[test]
fn a_breakpoint_and_an_edit_in_a_modules_exported_file_reach_the_opened_workbook() {
    edited_in_an_opened_workbook(true);
}

fn edited_in_an_opened_workbook(in_a_file: bool) {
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
    let folder = std::env::temp_dir().join(format!("dnacalc-debugged-file-{}", std::process::id()));
    let file = in_a_file.then(|| {
        let project = calc_host_vba::export_file_project(session.host(), &folder).unwrap().unwrap();
        project.with_file_name("Module1.bas")
    });
    let (mut session, edits) = edit_at_a_stop(session, project, "Module1", file.as_deref());
    if in_a_file {
        std::fs::remove_dir_all(&folder).unwrap();
    }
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

/// `Scale` as in [`UDFS`], and `Twice`, which no breakpoint is in.
const UDFS_TWO: &str = "Public Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = 3\n    Scale = x * factor\nEnd Function\n\nPublic Function Twice(ByVal x As Double) As Double\n    Twice = x * 2\nEnd Function\n";

/// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous file
/// in the temp folder. The VBE's design mode (dc-a7y5x): while no VBA runs, a watch and an
/// Immediate line run in the project, in the owner thread's idle handler. (`1 + Twice(4)` is not a
/// statement, so the Immediate line shows its value; `Twice(4) + 1` would call `Twice` with 5.)
#[test]
fn a_watch_and_an_immediate_line_run_in_the_project_while_no_vba_runs() {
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
            source: UDFS_TWO.into(),
            target: ModuleTarget::Standard,
        }],
        10_000,
    )
    .unwrap();
    let debugger = project
        .debugger()
        .expect("a project loaded for the debugger");
    let line = debugger.modules()[0]
        .text
        .lines()
        .position(|text| text.trim() == "Scale = x * factor")
        .map(|index| index as u32 + 1)
        .expect("the statement's line");
    project.clone().install(&mut session);
    let (wake, woken) = mpsc::channel();
    let host = DebugHost::listen(
        debugger,
        Options {
            program: "book.xlsm".into(),
            wake: Some(Arc::new(move || {
                let _ = wake.send(());
            })),
            ..Options::default()
        },
    )
    .unwrap();
    let ide = std::thread::spawn(move || {
        let mut client = attached("Udfs", line);
        let evaluated: Vec<String> = [("Twice(3)", "watch"), ("1 + Twice(4)", "repl")]
            .into_iter()
            .map(|(expression, context)| {
                let reply = client.respond(
                    "evaluate",
                    json!({"expression": expression, "context": context}),
                );
                match reply["success"].as_bool() {
                    Some(true) => reply["body"]["result"].as_str().unwrap().to_string(),
                    _ => format!("error: {}", reply["message"]),
                }
            })
            .collect();
        client.request("disconnect", json!({}));
        evaluated
    });
    // The owner thread's message loop, with no VBA running: the agent answers in the idle handler.
    let deadline = Instant::now() + Duration::from_secs(60);
    while !ide.is_finished() {
        assert!(Instant::now() < deadline, "the adapter did not finish");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            host.idle();
        }
    }
    assert_eq!(ide.join().unwrap(), ["6", "9"]);
}

/// `Scale` counts its calls in a module-level variable, which `Calls` reads.
const UDFS_COUNTED: &str = "Dim counted As Long\n\nPublic Function Scale(ByVal x As Double) As Double\n    counted = counted + 1\n    Scale = x * 3\nEnd Function\n\nPublic Function Calls() As Long\n    Calls = counted\nEnd Function\n";

/// Native-only: the agent listens on a loopback socket and the adapter reads the rendezvous file
/// in the temp folder. One entry calls its worksheet function once and stops at its breakpoint
/// once, as in Excel (dba1's VBE answers D1 c: one stop for one Enter, the value after F5): once
/// the IDE continues, the formula gets its value with no second stop, and a watch read while no
/// VBA runs finds one call.
#[test]
fn one_entry_calls_its_udf_once_and_stops_at_its_breakpoint_once() {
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
            source: UDFS_COUNTED.into(),
            target: ModuleTarget::Standard,
        }],
        10_000,
    )
    .unwrap();
    let debugger = project
        .debugger()
        .expect("a project loaded for the debugger");
    let line = debugger.modules()[0]
        .text
        .lines()
        .position(|text| text.trim() == "Scale = x * 3")
        .map(|index| index as u32 + 1)
        .expect("the statement's line");
    project.clone().install(&mut session);
    let sheet = session.host().sheets()[0].id();
    let (wake, woken) = mpsc::channel();
    let host = DebugHost::listen(
        debugger,
        Options {
            program: "book.xlsm".into(),
            wake: Some(Arc::new(move || {
                let _ = wake.send(());
            })),
            ..Options::default()
        },
    )
    .unwrap();
    let (ready, configured) = mpsc::channel();
    let (finished, calculated) = mpsc::channel::<()>();
    let ide = std::thread::spawn(move || {
        let mut client = attached("Udfs", line);
        ready.send(()).unwrap();
        let mut stops = 0;
        loop {
            client.event("stopped");
            stops += 1;
            client.request("continue", json!({"threadId": 1}));
            // A second stop would hold the calculation: it is continued and counted.
            if calculated.recv_timeout(Duration::from_secs(10)).is_ok() {
                break;
            }
        }
        let calls = client.respond(
            "evaluate",
            json!({"expression": "Calls()", "context": "watch"}),
        );
        client.request("disconnect", json!({}));
        (stops, calls["body"]["result"].clone())
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    while configured.try_recv().is_err() {
        assert!(Instant::now() < deadline, "the adapter did not configure");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            assert!(host.idle());
        }
    }
    for (column, text) in [(1, "7"), (2, "=Scale(A1)")] {
        let at = calc_host::value::CellKey::new(sheet, 1, column).unwrap();
        assert!(
            session
                .dispatch(SkinIntent::EnterCell {
                    at,
                    text: text.into()
                })
                .accepted()
        );
        drain(&mut session);
    }
    assert_eq!(value(&session, 1, 2), calc_value::CalcValue::number(21.0));
    finished.send(()).unwrap();
    while !ide.is_finished() {
        assert!(Instant::now() < deadline, "the adapter did not finish");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            host.idle();
        }
    }
    let (stops, calls) = ide.join().unwrap();
    assert_eq!(stops, 1);
    assert_eq!(calls, "1");
}

/// What the IDE shows when `Go`, holding `statement`, stops at its run-time error: the error's
/// number and the description's lines.
fn exception_in_the_ide(
    policy: calc_macro_security::VbaPolicy,
    statement: &str,
) -> (String, Vec<String>) {
    let source = format!("Public Sub Go()\n    Dim o As Object\n    {statement}\nEnd Sub\n");
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", source.as_str()),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(bytes).named("book.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let project = calc_host_vba::prepare_file_project_for_debugging(
        &Placement::thread_default(),
        &calc_host_vba::ProjectGrant::trust_all("test", policy),
        session.host(),
        "book.xlsm",
        10_000,
        true,
    )
    .unwrap()
    .expect("the workbook's project");
    let debugger = project.debugger().expect("a project loaded for the debugger");
    let line = debugger
        .modules()
        .iter()
        .find(|m| m.name == "Module1")
        .unwrap()
        .text
        .lines()
        .position(|text| text.trim() == statement)
        .unwrap() as u32
        + 1;
    project.clone().install(&mut session);
    let (wake, woken) = mpsc::channel();
    let host = DebugHost::listen(
        debugger,
        Options {
            program: "book.xlsm".into(),
            wake: Some(Arc::new(move || {
                let _ = wake.send(());
            })),
            ..Options::default()
        },
    )
    .unwrap();
    let (ready, configured) = mpsc::channel();
    let ide = std::thread::spawn(move || {
        let mut client = attached("Module1", line);
        // The breakpoint only proves the statement's line; the stop wanted is the error's.
        client.request(
            "setBreakpoints",
            json!({"source": {"name": "Module1"}, "breakpoints": []}),
        );
        client.request("setExceptionBreakpoints", json!({"filters": ["unhandled"]}));
        ready.send(()).unwrap();
        let stopped = client.event("stopped");
        assert_eq!(stopped["reason"], "exception", "{stopped}");
        let info = client.request("exceptionInfo", json!({"threadId": 1}));
        client.request("terminate", json!({}));
        client.request("disconnect", json!({}));
        info
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    while configured.try_recv().is_err() {
        assert!(Instant::now() < deadline, "the adapter did not configure");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            assert!(host.idle());
        }
    }
    let _ = project.run_procedure(&mut session, "Module1.Go", &[]);
    while !ide.is_finished() {
        assert!(Instant::now() < deadline, "the adapter did not finish");
        if woken.recv_timeout(Duration::from_millis(20)).is_ok() {
            host.idle();
        }
    }
    let info = ide.join().unwrap();
    let text = |field: &str| info[field].as_str().unwrap().to_owned();
    (
        text("exceptionId"),
        text("description").lines().map(str::to_owned).collect(),
    )
}

/// Native-only: the agent listens on a loopback socket.
/// dc-63dlo: at an error stop the IDE says what kind of failure it is: an error VBA raised, a
/// member DNA Calc does not have yet, a denial by the Guarded level or a class that is not there.
#[test]
fn an_error_stop_names_the_real_cause() {
    use calc_macro_security::VbaPolicy::{Full, Guarded};
    let _one = ONE_HOST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let create = "Set o = CreateObject(\"No.Such.Class\")";

    let (number, lines) = exception_in_the_ide(Guarded, "Err.Raise 1000, , \"Mine\"");
    assert_eq!((number.as_str(), lines), ("1000", vec!["Mine".to_owned()]));

    let (_, lines) = exception_in_the_ide(Guarded, "Application.ActiveWindow.Split = True");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("DNA Calc does not model Window.Split"), "{lines:?}");

    for (policy, decided) in [(Guarded, "decided by the policy"), (Full, "decided by")] {
        let (number, lines) = exception_in_the_ide(policy, create);
        assert_eq!(number, "429", "{lines:?}");
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].starts_with("create No.Such.Class (late bound)"), "{lines:?}");
        assert!(lines[1].contains(decided), "{lines:?}");
        assert_eq!(lines[1].contains("the policy"), policy == Guarded, "{lines:?}");
    }
}
