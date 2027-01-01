//! dc-i85oz: the Linux loader. A plain C add-in written against the portable xlcall.h is built
//! with the system C compiler, loaded with dlopen, registered through xlAutoOpen's
//! Excel12v(xlfRegister) into the same registry Windows uses, called from workbook formulas,
//! recalculated, unloaded and loaded again. A Windows PE file is refused, not loaded.
#![cfg(unix)]

use calc_host::value::{CellKey, CoreRef};
use calc_host::{
    CalcMode, HostOptions, HostSession, HostState, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, SkinIntent, project,
};
use calc_xll_host::XllHost;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{path::PathBuf, process::Command, sync::Arc};

/// Tests run side by side, so each build gets a folder of its own.
fn fresh_folder(name: &str) -> PathBuf {
    static BUILDS: AtomicUsize = AtomicUsize::new(0);
    let build = BUILDS.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("{name}-{}-{build}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn build_addin(name: &str) -> PathBuf {
    build_addin_with(name, &[], &[])
}
fn build_addin_with(name: &str, defines: &[&str], extra: &[&str]) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let library = fresh_folder(name).join(format!("{name}.so"));
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-I"])
        .arg(&include)
        .args(defines)
        .args(extra.iter().map(|f| manifest.join("tests/fixtures").join(f)))
        .arg(manifest.join("tests/fixtures/portable_addin.c"))
        .arg(include.join("xlcall.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required for the Linux loader test");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    library
}
fn book() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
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
fn value(host: &HostState, cell: CellKey) -> Option<calc_host::value::CalcValue> {
    match project(host, &ProjectionRequest { cells: vec![cell] }).unwrap().cells()[0].value() {
        ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => Some(value.clone()),
        _ => None,
    }
}
fn number(book: &HostSession, row: u32, column: u32) -> Option<f64> {
    value(book.host(), at(book, row, column)).and_then(|v| v.as_number())
}
fn text(book: &HostSession, row: u32, column: u32) -> Option<String> {
    let v = value(book.host(), at(book, row, column))?;
    match v.core_ref() {
        CoreRef::Text(t) => Some(String::from_utf16_lossy(t.utf16_code_units())),
        _ => None,
    }
}

/// Native-only: runs the system C compiler and dlopens the result.
#[test]
fn a_recompiled_c_addin_registers_calculates_recalculates_unloads_and_reloads() {
    let library = build_addin("portable_addin");
    let host = XllHost::new(0);
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    let mut names: Vec<_> = host.registrations().into_iter().map(|r| r.name).collect();
    names.sort();
    assert_eq!(names, ["DnaPortableAdd", "DnaPortableFirstRows", "DnaPortableGreet", "DnaPortableHostSum", "DnaPortableTranspose"]);
    assert!(host.diagnostics().is_empty(), "{:?}", host.diagnostics());
    assert!(host.load(&library).is_err(), "a second load of the same image is refused");

    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=DnaPortableAdd(A1,3)");
    enter(&mut session, 1, 3, "=DnaPortableHostSum(A1,B1)");
    enter(&mut session, 1, 4, "=DnaPortableGreet(\"DNA\")");
    assert_eq!(number(&session, 1, 2), Some(5.0));
    assert_eq!(number(&session, 1, 3), Some(7.0), "Excel12(xlfSum) answered from inside the call");
    assert_eq!(text(&session, 1, 4).as_deref(), Some("Hello, DNA"));
    // An answer in an argument's place, as xlOil's workbook TestTestAddin.xlsx has it from Excel. The cells keep theirs.
    enter(&mut session, 3, 1, "3");
    enter(&mut session, 3, 2, "4");
    enter(&mut session, 4, 1, "5");
    enter(&mut session, 4, 2, "6");
    enter(&mut session, 5, 1, "=SUM(DnaPortableTranspose(A3:B4)*{1,10;100,1000})");
    enter(&mut session, 5, 2, "=ROWS(DnaPortableFirstRows(1,A3:B4))");
    enter(&mut session, 5, 3, "=SUM(DnaPortableFirstRows(1,A3:B4))");
    enter(&mut session, 5, 4, "=B3");
    assert_eq!(number(&session, 5, 1), Some(3. + 50. + 400. + 6000.));
    assert_eq!(number(&session, 5, 2), Some(1.));
    assert_eq!(number(&session, 5, 3), Some(7.));
    assert_eq!(number(&session, 5, 4), Some(4.));

    enter(&mut session, 1, 1, "10");
    assert_eq!(number(&session, 1, 2), Some(13.0));
    assert_eq!(number(&session, 1, 3), Some(23.0));
    assert_eq!(host.live_callback_allocations(), 0, "no callback result leaked");

    // Each call of an add-in's function shows what is finished first. The empty cells read by then may still be filled by
    // the function that is called: the last one fills C21, which the two before it read.
    enter(&mut session, 6, 1, "=ROWS(DnaPortableGreet(Z40))");
    enter(&mut session, 6, 2, "=DnaPortableGreet(\"again\")");
    enter(&mut session, 19, 1, "=C21+0");
    enter(&mut session, 20, 1, "=SUM(DnaPortableFirstRows(1,C21:D21))");
    enter(&mut session, 20, 2, "=DnaPortableTranspose(A3:B4)");
    for _ in 0..2 {
        session.dispatch(SkinIntent::Calculate { scope: calc_host::CalcScope::Workbook, selection: calc_host::EvalSelection::ForceAll });
        while session.has_pending_calculation() {
            if let calc_host::HostProgress::Failed(why) = session.advance_calculation() {
                panic!("{why}");
            }
        }
        assert_eq!(text(&session, 6, 2).as_deref(), Some("Hello, again"));
        assert_eq!([number(&session, 19, 1), number(&session, 20, 1), number(&session, 21, 3)], [Some(6.); 3]);
    }

    session.set_user_functions(calc_host::CallableTable::new());
    host.unload(&library).unwrap();
    assert!(host.registrations().iter().all(|r| r.use_count == 0));

    host.load(&library).unwrap();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "20");
    assert_eq!(number(&session, 1, 2), Some(23.0));
    assert_eq!(number(&session, 1, 3), Some(43.0));
    host.close().unwrap();
}

/// Native-only: a Windows PE .xll is not a loadable image here and says so.
#[test]
fn a_windows_pe_xll_is_refused_off_windows() {
    let dir = std::env::temp_dir().join(format!("pe-xll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let xll = dir.join("windows.xll");
    let mut bytes = vec![0u8; 512];
    bytes[..2].copy_from_slice(b"MZ");
    std::fs::write(&xll, bytes).unwrap();
    let host = XllHost::new(0);
    let refusal = host.load(&xll).unwrap_err();
    assert!(refusal.contains("dlopen"), "{refusal}");
    assert!(host.registrations().is_empty());
}

/// Native-only: runs the system C compiler and dlopens the result.
/// dc-xiqbe.3: an add-in with SetExcel12EntryPt and no DnaCalcBindMdCallBack12 export is bound.
#[test]
fn an_addin_exporting_only_set_excel12_entry_pt_is_bound_before_xl_auto_open() {
    let library = build_addin_with("set_entry_addin", &["-DDnaCalcBindMdCallBack12=DnaCalcPrivateBind"], &["set_entry_pt.c"]);
    let host = XllHost::new(0);
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    let mut names: Vec<_> = host.registrations().into_iter().map(|r| r.name).collect();
    names.sort();
    assert_eq!(names, ["DnaPortableAdd", "DnaPortableFirstRows", "DnaPortableGreet", "DnaPortableHostSum", "DnaPortableTranspose"]);
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=DnaPortableHostSum(A1,3)");
    assert_eq!(number(&session, 1, 2), Some(5.0));
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// dc-svxa0: the stage's record of one call crossing the boundary. Each argument is listed with the
/// registered type code, the value the formula gave, the value that crossed and the operand type it
/// crossed as; the callbacks made from inside the call; the returned operand with its ownership
/// bits and how it was released; and a call that never entered the add-in says why.
#[test]
fn a_traced_call_records_its_arguments_callbacks_return_and_refusals() {
    use calc_xll_host::{CallOutcome, ResultRelease};
    let library = build_addin("stage_addin");
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    assert!(host.take_call_traces().is_empty(), "nothing is recorded until tracing is on");
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=DnaPortableAdd(A1,3)");
    assert!(host.take_call_traces().is_empty(), "an untraced call leaves no record");

    host.trace_calls(16);
    enter(&mut session, 2, 2, "=DnaPortableAdd(A1,TRUE)");
    let traces = host.take_call_traces();
    assert_eq!(traces.len(), 1, "{traces:?}");
    let add = &traces[0];
    assert_eq!((add.name.as_str(), add.procedure.as_str(), add.type_text.as_str()), ("DnaPortableAdd", "DnaPortableAdd", "BBB"));
    assert_eq!(add.result_code, "B");
    assert_eq!(add.arguments.len(), 2);
    let first = &add.arguments[0];
    assert_eq!((first.code.as_str(), first.wire.as_str()), ("B", "double"));
    assert!(first.given.as_reference().is_some(), "the formula gave a reference: {:?}", first.given);
    assert_eq!(first.passed.as_ref().and_then(|v| v.as_number()), Some(2.0));
    assert_eq!(first.steps, ["reference read"]);
    let second = &add.arguments[1];
    assert_eq!(second.passed.as_ref().and_then(|v| v.as_number()), Some(1.0), "TRUE crossed as 1");
    assert_eq!(second.steps, ["coerced to xltypeNum"]);
    assert!(add.callbacks.is_empty());
    let CallOutcome::Returned { wire, value, release, .. } = &add.outcome else { panic!("{:?}", add.outcome) };
    assert_eq!((wire.as_str(), value.as_number(), *release), ("double", Some(3.0), ResultRelease::None));

    enter(&mut session, 3, 2, "=DnaPortableHostSum(A1,5)");
    let traces = host.take_call_traces();
    assert_eq!(traces.len(), 1);
    let calls: Vec<_> = traces[0].callbacks.iter().map(|c| (c.name.as_str(), c.count, c.status)).collect();
    assert_eq!(calls, [("SUM", 2, 0)], "the add-in called back into the host's SUM");

    enter(&mut session, 4, 2, "=DnaPortableGreet(\"DNA\")");
    let traces = host.take_call_traces();
    let greet = &traces[0];
    assert_eq!((greet.arguments[0].code.as_str(), greet.arguments[0].wire.as_str()), ("Q", "xltypeStr"));
    let CallOutcome::Returned { wire, value, release, .. } = &greet.outcome else { panic!("{:?}", greet.outcome) };
    assert_eq!(wire, "xltypeStr | xlbitDLLFree");
    assert_eq!(*release, ResultRelease::AutoFree12);
    assert!(matches!(value.core_ref(), CoreRef::Text(_)));
    assert_eq!(text(&session, 4, 2).as_deref(), Some("Hello, DNA"));

    // A missing argument crosses a Q parameter as xltypeMissing.
    enter(&mut session, 5, 2, "=DnaPortableGreet()");
    let traces = host.take_call_traces();
    assert_eq!(traces[0].arguments[0].wire, "xltypeMissing");
    assert_eq!(traces[0].arguments[0].steps, ["omitted"]);
    let CallOutcome::Returned { wire, .. } = &traces[0].outcome else { panic!() };
    assert_eq!(wire, "xltypeErr | xlbitDLLFree");

    // Text that is no number never reaches a B parameter: Excel answers #VALUE! without entering.
    enter(&mut session, 6, 2, "=DnaPortableAdd(\"x\",1)");
    let traces = host.take_call_traces();
    assert_eq!(traces.len(), 1);
    let CallOutcome::NotEntered { argument, value } = &traces[0].outcome else { panic!("{:?}", traces[0].outcome) };
    assert_eq!(*argument, 0);
    assert!(value.as_error().is_some());
    assert!(traces[0].arguments[0].passed.is_none());
    assert_eq!(traces[0].arguments.len(), 2, "every declared parameter is listed, entered or not");

    // The record is bounded: the oldest calls fall out.
    host.trace_calls(2);
    for row in 7..11 {
        enter(&mut session, row, 2, &format!("=DnaPortableAdd({row},1)"));
    }
    let traces = host.take_call_traces();
    assert_eq!(traces.len(), 2);
    assert_eq!(traces[1].arguments[0].passed.as_ref().and_then(|v| v.as_number()), Some(10.0));
    assert!(traces[0].sequence < traces[1].sequence);
    host.trace_calls(0);
    enter(&mut session, 11, 2, "=DnaPortableAdd(1,1)");
    assert!(host.take_call_traces().is_empty());
    host.close().unwrap();
}

fn build_fixture(name: &str) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let library = fresh_folder(name).join(format!("{name}.so"));
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-I"])
        .arg(&include)
        .arg(manifest.join(format!("tests/fixtures/{name}.c")))
        .arg(include.join("xlcall.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required for the Linux loader test");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    library
}

/// Native-only: runs the system C compiler and dlopens the result.
/// dc-snz.2: xlfCaller gives a formula's own cell in DNA Calc. A values-only host (the Formula
/// Explorer) has no cell to give: the call is refused as needing a workbook, the refusal
/// ROW() gets there, and the formula has no value. Nothing the callback allocated is left.
#[test]
fn xlf_caller_gives_the_calling_cell_and_a_values_only_host_refuses_it() {
    let library = build_fixture("caller_addin");
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 3, 2, "=DnaCallerKind()");
    assert_eq!(text(&session, 3, 2).as_deref(), Some("R3C2"));

    host.set_values_only(true);
    enter(&mut session, 4, 2, "=DnaCallerKind()");
    let projection = project(session.host(), &ProjectionRequest { cells: vec![at(&session, 4, 2)] }).unwrap();
    match projection.cells()[0].value() {
        ProjectedValue::NotModeled {
            refusal: calc_host::NotModeled::Evaluation(calc_fml::EvalFault::NotModelled { owner, .. }),
            ..
        } => assert_eq!(*owner, "dc-iopjy"),
        other => panic!("expected the requires-a-workbook refusal, got {other:?}"),
    }
    assert_eq!(host.live_callback_allocations(), 0, "no callback result leaked");
    host.close().unwrap();
}

/// Arguments read before a call goes to a calculation thread: the first one the function cannot take ends the
/// call, and what comes after it is not read, here more cells than can be read at once.
#[test]
fn an_argument_after_one_the_function_cannot_take_is_not_read() {
    let library = build_fixture("thread_safe_addin");
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    host.set_async_continuations(true).unwrap();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "=IFERROR(ThreadSafeAdd(#N/A,C:S),42)");
    assert_eq!(number(&session, 1, 1), Some(42.0));
    enter(&mut session, 2, 1, "=IFERROR(ThreadSafeAdd(\"x\",C:S),43)");
    assert_eq!(number(&session, 2, 1), Some(43.0));
    enter(&mut session, 1, 2, "4");
    enter(&mut session, 3, 1, "=ThreadSafeAdd(B1,B1)");
    assert_eq!(number(&session, 3, 1), Some(8.0));
    host.close().unwrap();
}

fn mapped(library: &std::path::Path) -> bool {
    let full = std::fs::canonicalize(library).unwrap();
    #[cfg(target_os = "macos")]
    #[allow(deprecated)] // libc names another crate for these; they are dyld's own, documented functions
    return (0..unsafe { libc::_dyld_image_count() }).any(|index| {
        let name = unsafe { libc::_dyld_get_image_name(index) };
        !name.is_null() && unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy() == full.to_string_lossy()
    });
    #[cfg(not(target_os = "macos"))]
    std::fs::read_to_string("/proc/self/maps").unwrap().contains(&*full.to_string_lossy())
}

/// Native-only: runs the system C compiler and dlopens the result.
/// An add-in that runs an export through xlfCall is called while the host answers it: the
/// export's own callbacks are answered, and the caller's again after it. A result goes back to
/// xlAutoFree12 once, also one that can't be read; a counted text of an impossible length is
/// not read at all.
#[test]
fn an_export_run_through_xlf_call_may_call_back_and_gets_its_memory_again() {
    let library = build_fixture("nested_addin");
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    let run = |name: &str| host.run(name, &[]).map(|value| value.as_number().unwrap());
    assert_eq!(run("NestedOuter"), Ok(42.0));
    assert_eq!(run("NestedFreed"), Ok(1.0));
    assert!(host.diagnostics().is_empty(), "{:?}", host.diagnostics());
    let refused = |name: &str, because: &str| {
        let before = host.diagnostics().len();
        let _ = run(name);
        let said = host.diagnostics()[before..].join("; ");
        assert!(said.contains(because), "{name}: {said}");
    };
    refused("NestedCallsUnreadable", "XLL type 0x20");
    assert_eq!(run("NestedFreed"), Ok(2.0), "the unreadable result went back too");
    refused("NestedCallsTooLong", "40000");
    assert_eq!(run("NestedOuter"), Ok(42.0));
    assert_eq!(host.live_callback_allocations(), 0);
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// A thread-safe function runs on the host's workers and has no asynchronous handle, so its
/// add-in leaves memory when it is unloaded and a rebuilt file can be loaded.
#[test]
#[cfg(target_os = "linux")]
fn an_addin_with_thread_safe_functions_leaves_memory_when_it_is_unloaded() {
    let library = build_addin("unloaded_addin");
    let nested = build_fixture("nested_addin").with_file_name("nested_thread_safe.so");
    std::fs::copy(build_fixture("nested_addin"), &nested).unwrap();
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    host.load(&nested).unwrap();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "=NestedSafe(4)");
    assert_eq!(number(&session, 1, 1), Some(8.0));
    drop(session);
    assert!(mapped(&nested));
    host.unload(&nested).unwrap();
    assert!(!mapped(&nested));
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// A macro without arguments runs from the queue, and one that still waits when its add-in is
/// unloaded does not run in the add-in that is loaded next.
#[test]
fn queued_macros_take_no_argument_and_go_with_their_addin() {
    let library = build_fixture("nested_addin").with_file_name("nested_queue.so");
    std::fs::copy(build_fixture("nested_addin"), &library).unwrap();
    let name: Vec<u16> = "NestedCommand\0".encode_utf16().collect();
    // SAFETY: the name is NUL-terminated and lives across the calls.
    let post = || unsafe { calc_xll_host::post_macro12(name.as_ptr()) };
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    post();
    assert_eq!(host.run_queued_macros(), Ok(1));
    assert_eq!(host.run("NestedCommands", &[]).unwrap().as_number(), Some(1.0));
    post();
    host.unload(&library).unwrap();
    host.load(&library).unwrap();
    assert_eq!(host.run_queued_macros(), Ok(0));
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// A function that one add-in registers from another belongs to the first, and can't be called
/// once the second is closed.
#[test]
fn a_registration_of_another_addins_export_ends_with_that_addin() {
    // A registration names its files by their full paths; a Mac's temporary folder is behind a link.
    let portable = std::fs::canonicalize(build_addin("lent_addin")).unwrap();
    let nested = build_fixture("nested_addin").with_file_name("nested_lent.so");
    std::fs::copy(build_fixture("nested_addin"), &nested).unwrap();
    let nested = std::fs::canonicalize(nested).unwrap();
    let host = XllHost::new(0);
    host.load(&portable).unwrap();
    host.load(&nested).unwrap();
    let path = calc_host::value::ExcelText::from_interop_assignment(&portable.to_string_lossy());
    host.run("NestedRegisterFrom", &[calc_host::value::CalcValue::text(path)]).unwrap();
    let lent = |host: &XllHost| {
        host.registrations().iter().filter(|r| r.module == portable && r.origin == nested && r.use_count > 0).count()
    };
    assert_eq!(lent(&host), 1);
    host.unload(&portable).unwrap();
    assert_eq!(lent(&host), 0);
    assert!(host.run("DnaPortableAdd", &[]).is_err());
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// xlEventRegister: an edit's automatic calculation tells the add-in that it ended; a cancelled
/// one that it was cancelled, and then that it ended.
#[test]
fn an_addin_hears_that_a_calculation_ended_or_was_cancelled() {
    let library = build_fixture("nested_addin").with_file_name("nested_events.so");
    std::fs::copy(build_fixture("nested_addin"), &library).unwrap();
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    assert!(host.hears_calculations());
    let heard = |session: &mut HostSession| {
        let ended = session.take_calculation_endings();
        host.tell_calculations(ended.cancelled, ended.completed);
        host.run("NestedEndings", &[]).unwrap().as_number().unwrap()
    };
    let mut session = book();
    let _ = session.take_calculation_endings();
    enter(&mut session, 1, 1, "=1+1");
    assert_eq!(heard(&mut session), 1.0);
    assert_eq!(heard(&mut session), 1.0, "told once");
    host.tell_calculations(1, 0);
    assert_eq!(host.run("NestedEndings", &[]).unwrap().as_number(), Some(101.0));
    host.unload(&library).unwrap();
    assert!(!host.hears_calculations());
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// The types P and R, the XLOPER of Excel 2003, with Excel 16.0.20729's answers to the same calls (dc-injyo).
#[test]
fn functions_with_the_old_operand_types_answer_as_in_excel() {
    let library = build_fixture("old_addin");
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    host.set_sheet(session.host().sheets()[0].id(), "[Book1]Sheet1".into(), true);
    for (row, value) in [(1, "1"), (2, "2"), (4, "text"), (70000, "6")] {
        enter(&mut session, row, 1, value);
    }
    enter(&mut session, 1, 3, "=LAMBDA(x,x)");
    let cases = [
        ("Seen(1.5)", "num 1.5"),
        ("Seen(\"\u{e9}t\u{e9}\")", "str 3 e9"),
        ("Seen(\"\u{65e5}\")", "str 1 3f"),
        ("Seen(REPT(\"k\",255))", "str 255 6b"),
        ("Seen(REPT(\"k\",256))", "err 42"),
        ("Seen(A5)", "type 256"),
        ("Seen()", "type 128"),
        ("Seen(A70000)", "num 6"),
        ("Seen(A1:A4)", "multi 4x1, last 2"),
        ("Seen(A1:A65537)", "err 42"),
        ("Seen(#REF!)", "err 23"),
        ("SeenRef(A1)", "sref 0-0 0-0"),
        ("SeenRef(IV65536)", "sref 65535-65535 255-255"),
        ("SeenRef((A1,B2:C3))", "ref 2, second 1-2 1-2"),
        ("SeenRef(A65537)", "err 23"),
        ("SeenRef(IW1)", "err 23"),
        ("SeenRef(7)", "num 7"),
        ("Back(1)", "8"),
        ("Freed(1)", "1"),
        ("Back(2)", "\u{e9}\u{20ac}\u{201c}\u{ff}"),
        ("ERROR.TYPE(Back(3))", "6"),
        ("Back(4)", "-7"),
        ("SUM(Back(5))", "10"),
        ("INDEX(Back(5),2,1)", "3"),
        ("Back(6)+0", "1"),
        ("ERROR.TYPE(Back(7))", "6"),
        ("ERROR.TYPE(Back(9))", "6"),
        ("Change(5)", "77"),
        // An argument the function doesn't expect (16.0.20729).
        ("Any(LAMBDA(x,x))", "err 15"),
        ("Any(SUM)", "err 15"),
        ("Any(HSTACK(1,LAMBDA(x,x)))", "last err 15"),
        ("Seen(LAMBDA(x,x))", "err 15"),
        ("Any(C1)", "err 15"),
        ("Seen(C1)", "err 15"),
        ("ERROR.TYPE(Real(LAMBDA(x,x)))", "3"),
        ("Whole(0.5)", "int 1"),
        ("Whole(-0.5)", "int 0"),
        ("Whole(-1.5)", "int -2"),
        ("Whole(-2147483648.9)", "int -2147483648"),
        ("ERROR.TYPE(Whole(-2147483649))", "6"),
        ("ERROR.TYPE(Whole(2147483647.5))", "6"),
        ("Half(\"2.7\")", "short 3"),
        ("ERROR.TYPE(Half(32767.5))", "6"),
        ("Bare(-0.5)", "ushort 1"),
        ("Bare(-32769)", "ushort 32769"),
        ("ERROR.TYPE(Bare(65535.5))", "6"),
        ("ERROR.TYPE(Strange(1))", "6"),
        // A function called through a value.
        ("LET(g,Real,g(4))", "double 4"),
        ("LET(g,Real,h,g,h())", "double 0"),
        ("LAMBDA(f,f(4))(Real)", "double 4"),
        ("LET(g,Real+0,g(4))", "double 4"),
        ("INDEX(MAP({1,2},LAMBDA(n,LET(g,Real,g(n)))),2)", "double 2"),
        ("LET(g,SeenRef,g(A1))", "sref 0-0 0-0"),
        ("ERROR.TYPE(LET(g,Real,g(1,2)))", "3"),
        ("ERROR.TYPE(LET(g,5,g(4)))", "3"),
        ("ERROR.TYPE(INDEX(MAP({1,2},Real),1))", "3"),
    ];
    for (row, (formula, _)) in (1..).zip(cases) {
        enter(&mut session, row, 5, &format!("=\"\"&{formula}"));
    }
    let got: Vec<_> = (1..).zip(cases).map(|(row, (formula, _))| (formula, text(&session, row, 5))).collect();
    let want: Vec<_> = cases.iter().map(|(formula, said)| (*formula, Some((*said).to_owned()))).collect();
    assert_eq!(got, want);
    host.close().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
/// An add-in that knows only Excel4 and the types of Excel 2003, with Excel 16.0.20729's answers (dc-17spk.18).
#[test]
fn an_addin_for_excel_2003_registers_calls_back_and_answers_as_in_excel() {
    let library = build_fixture("excel4_addin");
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    host.set_sheet(session.host().sheets()[0].id(), "[Book1]Sheet1".into(), true);
    for (row, column, value) in [(1, 1, "1"), (2, 1, "2"), (4, 1, "text"), (1, 2, "=REPT(\"L\",300)"), (2, 2, "a\u{e9}\u{65e5}")] {
        enter(&mut session, row, column, value);
    }
    let cases = [
        ("Ask(1)", "0 num 3.5"),
        ("Ask(2)", "32 err 42"),
        ("Ask(3)", "0 multi 4x1, free 0 type 80"),
        ("Ask(4)", "32 err 42"),
        ("Ask(5)", "0 int 2"),
        ("Ask(6)", "0 num 40000"),
        ("Ask(7)", "0 str 13 5b, free 0 type 80"),
        ("Ask(8)", "0 sref 7 4"),
        ("Ask(9)", "0 str 255 6b, free 0 type 80"),
        ("Ask(10)", "32 err 42"),
        ("Ask(11)", "0 sref 1 0"),
        ("Ask(12)", "0 err 23"),
        ("Ask(13)", "0 multi 65535x1, free 0 type 80"),
        ("Ask(14)", "32 err 42"),
        ("Ask(15)", "0 sref 1 0"),
        ("Ask(16)", "0 err 15"),
        ("Ask(17)", "0 str 1 3f, free 0 type 80"),
        ("Ask(18)", "0 str 1 c9, free 0 type 80"),
        ("Ask(19)", "0 num 0"),
        ("Ask(20)", "0 num 3"),
        ("Ask(21)", "8 err 15"),
        ("Ask(22)", "2 err 15"),
        ("Ask(23)", "4 err 15"),
        ("Ask(24)", "0"),
        ("SUM(Give(1))", "50"),
        ("Chars(1.5)", "3 31"),
        ("Chars(A5)", "0 00"),
        ("Chars(B2)", "3 61"),
        ("Chars(A1:A4)", "1 31"),
        ("Chars(REPT(\"k\",255))", "255 6b"),
        ("ERROR.TYPE(Chars(B1))", "3"),
        ("ERROR.TYPE(Chars(#N/A))", "3"),
        ("CharsF(TRUE)", "4 54"),
        ("Counted(\"\u{e9}\")", "1 e9"),
        ("ERROR.TYPE(Counted(B1))", "3"),
        ("CountedG(\"abc\")", "3 61"),
        ("LEN(Long(255))", "255"),
        ("LEN(Long(300))", "255"),
        ("ERROR.TYPE(Long(-1))", "6"),
        ("Short(1)", "\u{e9}\u{20ac}z"),
        ("LEN(Fill(\"a\"))", "255"),
        ("Tally(\"abc\")", "3"),
        ("Grid(1.5)", "1x1 1.5"),
        ("Grid(\"3\")", "1x1 3"),
        ("Grid({TRUE,2})", "1x2 1"),
        ("Grid(C1:D2)", "2x2 0"),
        ("Grid(SEQUENCE(65537))", "1x1 1"),
        ("ERROR.TYPE(Grid(A1:A4))", "3"),
        ("ERROR.TYPE(Grid())", "3"),
        ("SUM(Made(1))", "21"),
        ("COLUMNS(Made(1))", "3"),
        ("SUM(Shrink({1,2;3,4}))", "52"),
        ("Three(7,A1:A2,9)", "7 2x1 2 9"),
        ("ERROR.TYPE(Three(7,\"x\",9))", "3"),
        ("SUM(Cut(0,{1,2;3,4}))", "62"),
    ];
    let before = host.live_callback_allocations();
    for (row, (formula, _)) in (1..).zip(cases) {
        enter(&mut session, row, 5, &format!("=\"\"&{formula}"));
    }
    let got: Vec<_> = (1..).zip(cases).map(|(row, (formula, _))| (formula, text(&session, row, 5))).collect();
    let want: Vec<_> = cases.iter().map(|(formula, said)| (*formula, Some((*said).to_owned()))).collect();
    assert_eq!(got, want);
    assert_eq!(host.live_callback_allocations(), before, "every result went back");
    host.close().unwrap();
}

/// Fast-calc calls the functions of a C add-in and ends with the reason when one does more than work on its arguments.
#[test]
fn fast_calc_watches_the_functions_of_an_addin() {
    use calc_host::{Why, value::{CalcValue, GridArea}};
    let host = XllHost::new(0);
    host.load(&build_fixture("trial_addin")).unwrap();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "3");
    enter(&mut session, 1, 10, "40");
    let formulas = [
        "=DnaTrialTwice(A1)+1", "=DnaTrialReads(A1)", "=DnaTrialRow(A1)", "=DnaTrialRestless(A1)", "=DnaTrialElsewhere(A1)",
        "=DnaTrialLooks(A1)", "=DnaTrialMacro(A1)", "=DnaTrialLater(A1)", "=IFERROR(DnaTrialElsewhere(A1),7)",
    ];
    for (row, formula) in (2..).zip(formulas) {
        enter(&mut session, row, 1, formula);
    }
    let cell = |row| at(&session, row, 1);
    let (input, results) = (cell(1), (2..11).map(cell).collect::<Vec<_>>());
    let elsewhere = Why::ReadsOtherCells(GridArea::cell(at(&session, 1, 10)));
    let known = session.host().with_fast_calc(|fast| results.iter().map(|result| {
        fast.survey(&[input], &[*result]).obstacles.into_iter().map(|obstacle| obstacle.why).next()
    }).collect::<Vec<_>>()).unwrap();
    // The last calculation has shown what each did with 3; an asynchronous one is known from its registration.
    assert_eq!(known, [
        None, None, None, None, Some(elsewhere.clone()), Some(Why::AsksTheWorkbook), Some(Why::Volatile), Some(Why::Asynchronous),
        Some(elsewhere.clone()),
    ]);
    let tried = session.host().fast_calc([5., 500.].map(|x| vec![(input, CalcValue::number(x))]), &results, || true).unwrap();
    let told = |trial: usize| tried[trial].iter().map(|answer| match answer {
        Ok(value) => Ok(value.as_number().unwrap()),
        Err(obstacle) => Err(obstacle.why.clone()),
    }).collect::<Vec<_>>();
    let refused = [Err(elsewhere.clone()), Err(Why::AsksTheWorkbook), Err(Why::Volatile), Err(Why::Asynchronous), Err(elsewhere)];
    assert_eq!(told(0), [[Ok(11.), Ok(6.), Ok(9.), Ok(5.)].as_slice(), &refused].concat());
    assert_eq!(told(1), [[Ok(1001.), Ok(501.), Ok(504.), Err(Why::Volatile)].as_slice(), &refused].concat());
    // The sheet gives the same.
    enter(&mut session, 1, 1, "500");
    assert_eq!([2, 3, 4].map(|row| number(&session, row, 1)), [Some(1001.), Some(501.), Some(504.)]);
}

/// A C add-in asks with `xlUDF` what its function is called for, also one that is safe on other threads, and may end a
/// call without a value.
#[test]
fn dc_5htuu__an_addin_hears_what_its_function_is_called_for_and_may_hold_back() {
    use calc_host::{Why, value::CalcValue};
    let host = XllHost::new(0);
    host.load(&build_fixture("trial_addin")).unwrap();
    let before = host.live_callback_allocations();
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "3");
    enter(&mut session, 2, 1, "=DnaTrialPurpose(A1)");
    enter(&mut session, 3, 1, "=IFERROR(DnaTrialHolds(A1),7)");
    assert_eq!([2, 3].map(|row| number(&session, row, 1)), [Some(3.1), Some(3.)]);
    let (input, results) = (at(&session, 1, 1), [at(&session, 2, 1), at(&session, 3, 1)]);
    for (exploring, purpose) in [(false, 5.2), (true, 5.3)] {
        let told = session.host().with_fast_calc_of(|fast| {
            if exploring { fast.exploring() } else { fast }.trial([(input, CalcValue::number(5.))].into(), &results)
        }).unwrap();
        assert_eq!(told[0].as_ref().unwrap().as_number(), Some(purpose));
        assert_eq!(told[1].as_ref().unwrap_err().why, Why::HeldBack("it asks the bank".into()));
    }
    assert_eq!(host.live_callback_allocations(), before, "every result went back");
}
