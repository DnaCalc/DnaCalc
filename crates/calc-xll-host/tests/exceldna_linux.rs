//! dc-viod1: an Excel-DNA add-in (plain `[ExcelFunction]` UDFs, C#) loaded on Linux. The native loader is an ELF
//! shared object (`ExcelDnaTest.xll`) built against calc-xll-abi's portable xlcall header from the `linux` branch of
//! the Excel-DNA source; it hosts CoreCLR through hostfxr and runs the managed loader, which registers every UDF
//! through `xlfRegister`. Set `EXCELDNA_LINUX_BUILD` to the directory `migration/exceldna-linux/build.sh` writes.
//! The tests are `#[ignore]`d in a default run (they need that build and a .NET runtime); run them with
//! `cargo test -p calc-xll-host --test exceldna_linux -- --ignored --test-threads=1`.
#![cfg(unix)]

use calc_host::value::{CellKey, CoreRef};
use calc_host::{
    CalcMode, HostOptions, HostSession, HostState, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, SkinIntent, project,
};
use calc_xll_host::XllHost;
use std::{path::PathBuf, sync::Arc};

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


fn load() -> (XllHost, PathBuf) {
    let dir = PathBuf::from(
        std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD names the Excel-DNA Linux build directory"),
    );
    let library = dir.join("ExcelDnaTest.xll");
    assert!(library.exists(), "{} is missing: run migration/exceldna-linux/build.sh", library.display());
    let host = XllHost::new(0);
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    (host, library)
}
fn text(session: &HostSession, row: u32, column: u32) -> String {
    match value(session.host(), at(session, row, column)).expect("a value").core_ref() {
        CoreRef::Text(t) => String::from_utf16_lossy(t.utf16_code_units()),
        other => format!("{other:?}"),
    }
}
fn number(session: &HostSession, row: u32, column: u32) -> Option<f64> {
    value(session.host(), at(session, row, column)).and_then(|v| v.as_number())
}

/// Native-only: dlopens the Excel-DNA Linux host and starts CoreCLR in the test process.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn an_exceldna_addin_registers_and_calculates_on_linux() {
    let (host, library) = load();
    // Excel-DNA registers its own RegistrationInfo_<guid> and SyncMacro_<guid> (the queued-macro entry) helpers beside the add-in's functions, as it does in Excel, and off Windows a command for its task panes.
    let mut names: Vec<_> =
        host.registrations().into_iter().map(|r| r.name).filter(|n| !n.starts_with("RegistrationInfo_") && !n.starts_with("SyncMacro_") && n != "_EXCELDNA.PANES").collect();
    names.sort();
    assert_eq!(
        names,
        [
            "DnaAdd", "DnaAsyncDouble", "DnaDivide", "DnaGreet", "DnaKind", "DnaOptional", "DnaQueueWorkspace", "DnaQueuedResult", "DnaRtd",
            "DnaRtdLog", "DnaRtdPush", "DnaRunDouble", "DnaRunThrow", "DnaSquares", "DnaSumRange", "DnaTicks", "DnaTicksThenFail"
        ],
        "{:?}",
        host.diagnostics()
    );
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=DnaAdd(A1,3)");
    enter(&mut session, 1, 3, "=DnaGreet(\"DNA\")");
    assert_eq!(number(&session, 1, 2), Some(5.0), "{:?}", host.diagnostics());
    assert_eq!(text(&session, 1, 3), "Hello, DNA");
    enter(&mut session, 1, 1, "10");
    assert_eq!(number(&session, 1, 2), Some(13.0));
    // Native async (ExcelAsyncHandle, completed from a thread-pool thread through xlAsyncReturn).
    enter(&mut session, 2, 1, "=DnaAsyncDouble(A1)");
    assert_eq!(number(&session, 2, 1), Some(20.0), "{:?}", host.diagnostics());

    // ExcelAsyncUtil.QueueAsMacro: the action waits for the host's command frame (Excel runs it after the calculation), where
    // XlCall.Excel(xlfGetWorkspace, 2) answers the version as it does in any macro (dc-f3f0p).
    enter(&mut session, 2, 2, "=DnaQueuedResult()");
    assert_eq!(text(&session, 2, 2), "none");
    enter(&mut session, 2, 3, "=DnaQueueWorkspace(2)");
    assert_eq!(text(&session, 2, 3), "queued");
    assert_eq!(host.run_queued_macros(), Ok(1), "{:?}", host.diagnostics());
    assert_eq!(host.run_queued_macros(), Ok(0));
    enter(&mut session, 2, 4, "=DnaQueuedResult()");
    assert_eq!(text(&session, 2, 4), "16.0", "{:?}", host.diagnostics());

    // Arrays in (double[,]), arrays out (object[,]), errors, optional arguments, and the object-typed argument kinds.
    enter(&mut session, 3, 1, "1");
    enter(&mut session, 4, 1, "2.5");
    enter(&mut session, 5, 1, "4");
    enter(&mut session, 1, 4, "=DnaSumRange(A3:A5)");
    enter(&mut session, 1, 5, "=SUM(DnaSquares(3))");
    enter(&mut session, 1, 6, "=DnaDivide(1,0)");
    enter(&mut session, 1, 7, "=DnaDivide(9,3)");
    enter(&mut session, 1, 8, "=DnaOptional(\"a\")");
    enter(&mut session, 1, 9, "=DnaOptional(\"a\",\"?\")");
    for (column, formula) in [(10, "=DnaKind(1)"), (11, "=DnaKind(\"x\")"), (12, "=DnaKind(TRUE)"), (13, "=DnaKind(#N/A)"), (14, "=DnaKind(A20)")] {
        enter(&mut session, 1, column, formula);
    }
    assert_eq!(number(&session, 1, 4), Some(7.5), "{:?}", host.diagnostics());
    assert_eq!(number(&session, 1, 5), Some(20.0), "{:?}", host.diagnostics());
    match value(session.host(), at(&session, 1, 6)).unwrap().core_ref() {
        CoreRef::Error(code) => assert_eq!(format!("{code:?}"), "Div0"),
        other => panic!("expected #DIV/0!, got {other:?}"),
    }
    assert_eq!(number(&session, 1, 7), Some(3.0));
    assert_eq!(text(&session, 1, 8), "a!");
    assert_eq!(text(&session, 1, 9), "a?");
    let kinds: Vec<String> = (10..=14).map(|c| text(&session, 1, c)).collect();
    assert_eq!(kinds, ["number", "text", "logical", "error", "empty"], "{:?}", host.diagnostics());
    session.set_user_functions(calc_host::CallableTable::new());
    host.unload(&library).unwrap();
    host.close().unwrap();
}

/// Native-only: dlopens the Excel-DNA Linux host. The add-in manager asks the .xll for its name (xlAddInManagerInfo12);
/// Excel-DNA answers with the `Name` attribute of the .dna file, as the Windows host does.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn the_addin_manager_name_is_the_dna_name_attribute() {
    use std::ffi::CString;
    let dir = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    let path = CString::new(dir.join("ExcelDnaTest.xll").to_str().unwrap()).unwrap();
    unsafe {
        let lib = libc::dlopen(path.as_ptr(), libc::RTLD_NOW);
        assert!(!lib.is_null(), "dlopen failed");
        let sym = libc::dlsym(lib, c"xlAddInManagerInfo12".as_ptr());
        assert!(!sym.is_null());
        // XLOPER12 (LP64): 24-byte value union, then xltype (u32).
        let mut arg = [0u8; 32];
        arg[..8].copy_from_slice(&1.0f64.to_le_bytes());
        arg[24..28].copy_from_slice(&1u32.to_le_bytes()); // xltypeNum
        let f: extern "C" fn(*const u8) -> *const u8 = std::mem::transmute(sym);
        let r = f(arg.as_ptr());
        let xltype = u32::from_le_bytes(std::slice::from_raw_parts(r.add(24), 4).try_into().unwrap());
        assert_eq!(xltype, 2, "xltypeStr");
        let s = usize::from_le_bytes(std::slice::from_raw_parts(r, 8).try_into().unwrap()) as *const u16;
        let n = *s as usize;
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(s.add(1), n));
        assert_eq!(name, "Excel-DNA Linux Test");
    }
}

/// Native-only: dlopens the packed Excel-DNA Linux host and starts CoreCLR in the test process.
/// `pack.sh` appends the managed assemblies and the .dna to the ELF host: the one file in `packed/` is the whole add-in.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn a_packed_exceldna_addin_is_one_file() {
    let dir = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("packed");
    let files: Vec<_> = std::fs::read_dir(&dir).expect("packed/ missing: run build.sh").map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let host = XllHost::new(0);
    let library = dir.join("ExcelDnaTestAddIn.xll");
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "=DnaAdd(2,3)");
    assert_eq!(number(&session, 1, 1), Some(5.0), "{:?}", host.diagnostics());
    session.set_user_functions(calc_host::CallableTable::new());
    host.unload(&library).unwrap();
    host.close().unwrap();
}

/// Native-only: dlopens an Excel-DNA Linux add-in built from the `ExcelDna.AddIn.Linux` NuGet package (`package-addin/`): its one
/// PackageReference imports the targets, which pack the add-in with the package's host, managed assemblies and task (dc-viod1).
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn an_addin_built_from_the_nuget_package_packs_itself() {
    let dir = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("package-addin/packed");
    let library = dir.join("PackageAddIn.xll");
    assert!(library.exists(), "{} is missing: run build.sh", library.display());
    let host = XllHost::new(0);
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "=DnaAdd(4,3)");
    assert_eq!(number(&session, 1, 1), Some(7.0), "{:?}", host.diagnostics());
    session.set_user_functions(calc_host::CallableTable::new());
    host.unload(&library).unwrap();
    host.close().unwrap();
}
