//! dc-omcmb (Debug VBA on Classic's workbook, dc-21icn): the window's own project is compiled again for
//! CalcVBA's debugger and back, an edit the debugger took stays in the project and marks the workbook
//! changed, and a workbook whose macros do not run is not debugged.
//! Native-only: loads a VBA project through the shared calc-doc fixture helpers.
#![cfg(not(target_arch = "wasm32"))]

use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, SkinIntent};
use calc_skin::{MacroPolicy, MacroSecurity, SelectionCause};
use calc_skin_host::SkinHost;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
mod vba_project;

const MACRO_FIXTURE: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");

/// `Scale` takes its factor from `Three`, which the debugger's edit changes.
const UDFS: &str = "Attribute VB_Name = \"Module1\"\nPublic Function Scale(ByVal x As Double) As Double\n    Dim factor As Double\n    factor = Three()\n    Scale = x * factor\nEnd Function\n\nPrivate Function Three() As Double\n    Three = 3\nEnd Function\n";

fn window(level: MacroSecurity) -> (SkinHost, Rc<RefCell<HostSession>>) {
    let bytes = vba_project::replace_sources(
        MACRO_FIXTURE,
        &[("Module1", UDFS), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")],
    );
    let session = HostSession::open_named(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
        "Debugged.xlsm",
    )
    .unwrap();
    let runtime = HostRuntime::new();
    let session = Rc::new(RefCell::new(session));
    let issued = runtime.adopt(session.clone());
    let host = SkinHost::attach(runtime, issued, false, HostProfile::new(HostKind::local())).unwrap();
    host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), calc_host_vba::FileOrigin::Local).unwrap();
    (host, session)
}

fn enter(host: &SkinHost, session: &Rc<RefCell<HostSession>>, column: u32, text: &str) {
    let sheet = session.borrow().host().sheets()[0].id();
    let at = calc_host::value::CellKey::new(sheet, 1, column).unwrap();
    let receipt = host.with_session(SelectionCause::Open, |session| {
        session.dispatch(SkinIntent::EnterCell { at, text: text.into() })
    });
    assert!(receipt.accepted(), "{receipt:?}");
    while host.advance() {}
}

fn b1(session: &Rc<RefCell<HostSession>>) -> Option<f64> {
    let held = session.borrow();
    let sheet = held.host().sheets()[0].id();
    let at = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
    let page = calc_host::project(held.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => value.as_number(),
        other => panic!("B1 is not calculated: {other:?}"),
    }
}

/// Native-only: loads a VBA project. Debug VBA on compiles the running project for the debugger with
/// the same functions; an edit the debugger took is the project from then on, and the workbook has
/// changes to save; Debug VBA off runs the edited project without the debugger, and on again shows it.
#[test]
fn dc_omcmb__the_window_project_goes_under_the_debugger_and_keeps_its_edit() {
    let (host, session) = window(MacroSecurity::Unguarded);
    assert!(host.file_macros_enabled());
    enter(&host, &session, 1, "7");
    enter(&host, &session, 2, "=Scale(A1)");
    assert_eq!(b1(&session), Some(21.0));
    assert!(host.running_project().is_some_and(|project| project.stopped_in_calculation()), "nothing runs, nothing is lent");

    let debugger = host.begin_vba_debugging().unwrap();
    assert!(host.vba_debugging());
    assert!(host.begin_vba_debugging().is_err(), "one debugger at a time");
    assert!(debugger.modules().iter().any(|module| module.name == "Module1"));
    drop(debugger);
    enter(&host, &session, 1, "8");
    assert_eq!(b1(&session), Some(24.0), "the project compiled for the debugger publishes the same functions");

    // Excel opens a file only under a name of its format, and macros are not left out without a word (dc_1nzde).
    for (name, format) in [("Debugged.xlsx", calc_host::SpreadsheetFormat::Xlsx), ("Debugged.xlsx", calc_host::SpreadsheetFormat::Xlsm), ("Debugged.xlsb", calc_host::SpreadsheetFormat::Xlsm)] {
        assert!(host.save_as(name, format, |_| panic!("{name} was written")).is_err());
    }
    assert!(host.file().unwrap().macros);
    assert_eq!(host.save_without_macros("Debugged.xlsx", calc_host::SpreadsheetFormat::Xlsx, |_| Ok(())), Ok(true));
    assert!(host.file().unwrap().macros, "the open workbook keeps them");
    assert_eq!(host.save_as("Debugged.xlsm", calc_host::SpreadsheetFormat::Xlsm, |_| Ok(())), Ok(true));
    assert!(!host.file().unwrap().unsaved);
    // The module as the VBE shows it: no Attribute lines.
    let shown = UDFS.split_once('\n').unwrap().1.replace("Three = 3", "Three = 4");
    host.take_debugger_edit("Module1", &shown).unwrap();
    assert!(host.file().unwrap().unsaved, "an edit in the debugger is a change to save");
    host.end_vba_debugging().unwrap();
    assert!(!host.vba_debugging());
    enter(&host, &session, 1, "9");
    assert_eq!(b1(&session), Some(36.0), "the edited project runs without the debugger");

    let debugger = host.begin_vba_debugging().unwrap();
    let module = debugger.modules().iter().find(|module| module.name == "Module1").unwrap().text.clone();
    assert!(module.contains("Three = 4") && !module.contains("Three = 3"), "{module}");
    drop(debugger);
    host.end_vba_debugging().unwrap();
}

/// Native-only: loads a VBA project. A workbook whose macros the level does not run is not debugged.
#[test]
fn dc_omcmb__a_project_that_does_not_run_is_not_debugged() {
    let (host, _session) = window(MacroSecurity::Off);
    assert!(!host.file_macros_enabled());
    assert!(host.begin_vba_debugging().is_err());
    assert!(!host.vba_debugging());
    assert!(host.end_vba_debugging().is_ok());
}
