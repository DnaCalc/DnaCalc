//! dc-svxa0: DNA Calc's demo add-in (crates/calc-xll-demo, Rust) through the portable loader on
//! Linux: it registers with its argument names, category and help, its functions calculate in a
//! workbook session, and the stage's record shows each call crossing the boundary.
#![cfg(unix)]

use calc_host::value::{CellKey, CoreRef};
use calc_host::{
    CalcMode, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest,
    SkinIntent, project,
};
use calc_xll_host::{CallOutcome, ResultRelease, XllHost};
use std::{path::PathBuf, sync::Arc};

/// The shared object cargo built for the dev-dependency, copied to a name of its own as an add-in
/// file would have.
fn demo_addin() -> PathBuf {
    assert_eq!(calc_xll_demo::FUNCTIONS.len(), 4);
    let test = std::env::current_exe().unwrap();
    let deps = test.parent().unwrap();
    let library = format!("{}calc_xll_demo{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let built = [deps.join(&library), deps.parent().unwrap().join(&library)]
        .into_iter()
        .find(|path| path.is_file())
        .expect("cargo builds the demo add-in's library beside the tests");
    let dir = std::env::temp_dir().join(format!("dna-demo-xll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let addin = dir.join("dna-demo.xll");
    std::fs::copy(built, &addin).unwrap();
    addin
}
fn book() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() },
    )
    .unwrap()
}
fn at(book: &HostSession, row: u32, column: u32) -> CellKey {
    CellKey::new(book.host().sheets()[0].id(), row, column).unwrap()
}
fn enter(book: &mut HostSession, row: u32, column: u32, text: &str) {
    let cell = at(book, row, column);
    let receipt = book.dispatch(SkinIntent::EnterCell { at: cell, text: text.into() });
    assert!(receipt.accepted(), "{:?}", receipt.error);
    while book.has_pending_calculation() {
        book.advance_calculation();
    }
}
fn value(book: &HostSession, row: u32, column: u32) -> calc_host::value::CalcValue {
    match project(book.host(), &ProjectionRequest { cells: vec![at(book, row, column)] }).unwrap().cells()[0].value() {
        ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => value.clone(),
        other => panic!("{other:?}"),
    }
}
fn text(book: &HostSession, row: u32, column: u32) -> String {
    match value(book, row, column).core_ref() {
        CoreRef::Text(t) => String::from_utf16_lossy(t.utf16_code_units()),
        other => panic!("not text: {other:?}"),
    }
}

/// Native-only: dlopens the demo add-in's shared object.
#[test]
fn the_demo_addin_loads_documents_itself_calculates_and_shows_on_the_stage() {
    let addin = demo_addin();
    let host = XllHost::new(0);
    if let Err(e) = host.load(&addin) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    assert!(host.diagnostics().is_empty(), "{:?}", host.diagnostics());
    let registrations = host.registrations();
    let names: Vec<_> = registrations.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, calc_xll_demo::FUNCTIONS);
    let mix = &registrations[1];
    assert_eq!(mix.type_text, "QC%C%B");
    assert_eq!(mix.docs.category, calc_xll_demo::CATEGORY);
    assert_eq!(mix.docs.argument_names, ["first", "second", "share"]);
    assert_eq!(mix.docs.function_help, "Mixes two colours written as #RRGGBB.");
    assert_eq!(mix.docs.argument_help.len(), 3);
    assert_eq!(mix.descriptor().signature(), "DnaMixColour(first, second, share)");
    assert_eq!(mix.origin.file_name().unwrap(), "dna-demo.xll");

    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    for (row, number) in [3., 1., 4., 1., 5., 9., 2., 6.].into_iter().enumerate() {
        enter(&mut session, row as u32 + 1, 1, &number.to_string());
    }
    host.trace_calls(8);

    enter(&mut session, 1, 3, "=DnaSparkline(A1:A8)");
    assert_eq!(text(&session, 1, 3), "▃▁▄▁▅█▂▅");
    let traces = host.take_call_traces();
    let spark = traces.last().unwrap();
    assert_eq!((spark.arguments[0].code.as_str(), spark.arguments[0].wire.as_str()), ("Q", "xltypeMulti"));
    assert_eq!(spark.arguments[0].steps, ["reference read"]);
    let calls: Vec<_> = spark.callbacks.iter().map(|c| (c.name.as_str(), c.status)).collect();
    assert_eq!(calls, [("MIN", 0), ("MAX", 0)]);
    let CallOutcome::Returned { wire, release, .. } = &spark.outcome else { panic!("{:?}", spark.outcome) };
    assert_eq!((wire.as_str(), *release), ("xltypeStr", ResultRelease::None));

    enter(&mut session, 2, 3, "=DnaMixColour(\"#FF0000\",\"#0000FF\",0.25)");
    assert_eq!(text(&session, 2, 3), "#BF0040");
    let traces = host.take_call_traces();
    let mixed = traces.last().unwrap();
    let wires: Vec<_> = mixed.arguments.iter().map(|a| a.wire.as_str()).collect();
    assert_eq!(wires, ["wchar_t * (null-terminated)", "wchar_t * (null-terminated)", "double"]);
    let CallOutcome::Returned { wire, release, .. } = &mixed.outcome else { panic!("{:?}", mixed.outcome) };
    assert_eq!((wire.as_str(), *release), ("xltypeStr | xlbitDLLFree", ResultRelease::AutoFree12));
    assert_eq!(host.live_callback_allocations(), 0);

    // A number where text is declared is converted before entry, as Excel converts it.
    enter(&mut session, 3, 3, "=DnaMixColour(123456,\"#000000\",0)");
    assert_eq!(text(&session, 3, 3), "#123456");
    let traces = host.take_call_traces();
    assert_eq!(traces.last().unwrap().arguments[0].steps, ["coerced to xltypeStr"]);

    enter(&mut session, 4, 3, "=DnaMixColour(\"red\",\"#000000\",0)");
    assert!(value(&session, 4, 3).as_error().is_some(), "no colour: #VALUE! from the add-in");
    let traces = host.take_call_traces();
    let CallOutcome::Returned { wire, .. } = &traces.last().unwrap().outcome else { panic!() };
    assert_eq!(wire, "xltypeErr");

    enter(&mut session, 5, 3, "=SUM(DnaColourParts(\"#102030\"))");
    assert_eq!(value(&session, 5, 3).as_number(), Some(96.0));
    let traces = host.take_call_traces();
    let parts = traces.last().unwrap();
    assert_eq!(parts.result_code, "K%");
    let CallOutcome::Returned { wire, .. } = &parts.outcome else { panic!("{:?}", parts.outcome) };
    assert_eq!(wire, "FP12 *");

    enter(&mut session, 6, 3, "=DnaDescribe(A1:A8)");
    let described = text(&session, 6, 3);
    assert!(described.starts_with("xltypeRef") || described.starts_with("xltypeSRef of 8 rows and 1 columns"), "{described}");
    let traces = host.take_call_traces();
    let crossing = &traces.last().unwrap().arguments[0];
    assert_eq!(crossing.code, "U");
    assert!(crossing.steps.is_empty(), "a U parameter takes the reference unread: {:?}", crossing.steps);
    assert!(crossing.passed.as_ref().unwrap().as_reference().is_some());
    enter(&mut session, 7, 3, "=DnaDescribe({1,2;3,4})");
    assert_eq!(text(&session, 7, 3), "xltypeMulti of 2 rows and 2 columns");
    enter(&mut session, 8, 3, "=DnaDescribe()");
    assert_eq!(text(&session, 8, 3), "xltypeMissing");

    session.set_user_functions(calc_host::CallableTable::new());
    host.unload(&addin).unwrap();
    host.close().unwrap();
}
