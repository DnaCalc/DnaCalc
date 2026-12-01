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
use std::{path::PathBuf, process::Command, sync::Arc};

fn build_addin(name: &str) -> PathBuf {
    build_addin_with(name, &[], &[])
}
fn build_addin_with(name: &str, defines: &[&str], extra: &[&str]) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join(format!("{name}.so"));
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
    assert_eq!(names, ["DnaPortableAdd", "DnaPortableGreet", "DnaPortableHostSum"]);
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

    enter(&mut session, 1, 1, "10");
    assert_eq!(number(&session, 1, 2), Some(13.0));
    assert_eq!(number(&session, 1, 3), Some(23.0));
    assert_eq!(host.live_callback_allocations(), 0, "no callback result leaked");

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
    assert_eq!(names, ["DnaPortableAdd", "DnaPortableGreet", "DnaPortableHostSum"]);
    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=DnaPortableHostSum(A1,3)");
    assert_eq!(number(&session, 1, 2), Some(5.0));
    host.close().unwrap();
}
