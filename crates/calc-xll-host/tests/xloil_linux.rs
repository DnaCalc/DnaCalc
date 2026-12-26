//! dc-vengg: xlOil's core, rebuilt from source as an ELF shared object (libxloil_core.so) against
//! calc-xll-abi's portable xlcall header, with a UDF written against the xlOil C++ API
//! (XLO_FUNC_START / registrationMemo), loaded by the Linux dispatcher and called from formulas.
//!
//! The build is the patch set kept outside this repository (xlOil is Apache-2.0, upstream
//! github.com/cunnane/xlOil at 920c71f; our edits are a local patch, nothing is pushed upstream).
//! Set `XLOIL_LINUX_BUILD` to the directory holding `xloil_udf_test.so` and `libxloil_core.so`.
//! The test is `#[ignore]`d in a default run (it needs that build, which `cargo xtask check` does not
//! make); run it with `cargo test -p calc-xll-host --test xloil_linux -- --ignored`. It is never
//! reported as passed without the build.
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

/// Native-only: dlopens the xlOil build produced by the Linux patch set.
#[test]
#[ignore = "needs the xlOil Linux build: set XLOIL_LINUX_BUILD (migration/xloil-linux/README.md)"]
fn an_xloil_udf_registers_calculates_and_recalculates_on_linux() {
    let dir = PathBuf::from(
        std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD names the xlOil Linux build directory"),
    );
    let library = dir.join("xloil_udf_test.so");
    assert!(library.exists(), "{} is missing: build the xlOil patch set first", library.display());
    let host = XllHost::new(0);
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    let mut names: Vec<_> = host.registrations().into_iter().map(|r| r.name).collect();
    names.sort();
    assert_eq!(names, ["XlOilAdd", "XlOilGreet"], "{:?}", host.diagnostics());

    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=XlOilAdd(A1,3)");
    enter(&mut session, 1, 3, "=XlOilGreet(\"DNA\")");
    let projection = project(session.host(), &ProjectionRequest { cells: vec![at(&session, 1, 2)] }).unwrap();
    assert_eq!(
        value(session.host(), at(&session, 1, 2)).and_then(|v| v.as_number()),
        Some(5.0),
        "{:?} {:?}",
        projection.cells()[0].value(),
        host.diagnostics()
    );
    let greeting = value(session.host(), at(&session, 1, 3)).unwrap();
    match greeting.core_ref() {
        CoreRef::Text(t) => assert_eq!(String::from_utf16_lossy(t.utf16_code_units()), "Hello, DNA"),
        other => panic!("expected text, got {other:?}"),
    }
    enter(&mut session, 1, 1, "10");
    assert_eq!(value(session.host(), at(&session, 1, 2)).and_then(|v| v.as_number()), Some(13.0));
    session.set_user_functions(calc_host::CallableTable::new());
    host.unload(&library).unwrap();
    host.close().unwrap();
}

/// Native-only: dlopens the xlOil_Python build and starts an embedded CPython.
///
/// `xloil_py_test.so` calls `xloil_python_init` (Load, then Attach), which imports `xloil_py_test.py` beside
/// it; the `@xlo.func` functions it defines are registered through xlOil's dynamic registration (here a pool of
/// exported trampolines in `libxloil_host.so`) and called from formulas. `XLOIL_PYTHON_PACKAGE` names the
/// directory holding xlOil's `xloil` Python package (`libs/xlOil_Python/Package` in the xlOil clone).
#[test]
#[ignore = "needs the xlOil_Python Linux build: XLOIL_LINUX_BUILD and XLOIL_PYTHON_PACKAGE (migration/xloil-linux/README.md)"]
fn an_xloil_python_udf_registers_calculates_and_recalculates_on_linux() {
    let dir = PathBuf::from(
        std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD names the xlOil Linux build directory"),
    );
    let package = std::env::var("XLOIL_PYTHON_PACKAGE").expect("XLOIL_PYTHON_PACKAGE names the xloil package parent");
    // SAFETY: set before the host starts any thread of its own.
    unsafe {
        std::env::set_var("PYTHONPATH", &package);
        if std::env::var_os("PYTHONEXECUTABLE").is_none() {
            std::env::set_var("PYTHONEXECUTABLE", "/usr/bin/python3");
        }
    }
    let library = dir.join("xloil_py_test.xll");
    assert!(library.exists(), "{} is missing: build the xlOil patch set first", library.display());
    let host = XllHost::new(0);
    if let Err(e) = host.load(&library) {
        panic!("{e}: {:?}", host.diagnostics());
    }
    let mut names: Vec<_> = host.registrations().into_iter().map(|r| r.name).collect();
    names.sort();
    // The last four are xlOil's own (xloil/excelfuncs.py).
    let expected = ["PyAdd", "PyGreet", "xloAttr", "xloAttrObj", "xloImport", "xloPyDebug"];
    assert_eq!(names, expected, "{:?}", host.diagnostics());

    let mut session = book();
    session.set_user_functions(host.functions().unwrap());
    enter(&mut session, 1, 1, "2");
    enter(&mut session, 1, 2, "=PyAdd(A1,3)");
    enter(&mut session, 1, 3, "=PyGreet(\"DNA\")");
    assert_eq!(
        value(session.host(), at(&session, 1, 2)).and_then(|v| v.as_number()),
        Some(5.0),
        "{:?}",
        host.diagnostics()
    );
    match value(session.host(), at(&session, 1, 3)).unwrap().core_ref() {
        CoreRef::Text(t) => assert_eq!(String::from_utf16_lossy(t.utf16_code_units()), "Hello from Python, DNA"),
        other => panic!("expected text, got {other:?}"),
    }
    enter(&mut session, 1, 1, "10");
    assert_eq!(value(session.host(), at(&session, 1, 2)).and_then(|v| v.as_number()), Some(13.0));
    session.set_user_functions(calc_host::CallableTable::new());
    // The interpreter stays loaded for the life of the process (xlOil_Python is unloaded with the process).
    host.close().unwrap();
}

/// Native-only: reads the dynamic symbols of the xlOil build with `nm`.
///
/// The xlOil libraries are built with a 16-bit `wchar_t` (`-fshort-wchar`, like `XCHAR`), so no library may bind to
/// glibc's 32-bit wide-string routines or to libstdc++'s 32-bit `std::wstring` members. At `-O1` and above the
/// distribution's `_FORTIFY_SOURCE` turned `wmemcpy` into `__wmemcpy_chk`, a glibc import that copies four bytes per
/// element and corrupted the heap; this holds the build to its own 16-bit routines at any optimisation level.
#[test]
#[ignore = "needs the xlOil Linux build: set XLOIL_LINUX_BUILD (migration/xloil-linux/README.md)"]
fn the_xloil_libraries_import_no_32_bit_wide_string_routine() {
    let dir = PathBuf::from(
        std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD names the xlOil Linux build directory"),
    );
    let nm = |file: &std::path::Path, which: &str| -> Vec<String> {
        let out = std::process::Command::new("nm").args(["-D", which]).arg(file).output().expect("nm is installed");
        assert!(out.status.success(), "nm {}: {}", file.display(), String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_whitespace().last().map(str::to_owned))
            .collect()
    };
    let mut checked = 0;
    for name in [
        "libxloil_core.so",
        "libxloil_host.so",
        "libxloil_python.so",
        "xlOil_Functions.so",
        "xlOil_SQL.so",
        "xlOil_Utils.so",
        "TestAddin.xll",
        "xloil_udf_test.so",
        "xloil_py_test.xll",
    ] {
        let file = dir.join(name);
        if !file.exists() {
            continue;
        }
        checked += 1;
        for symbol in nm(&file, "--undefined-only") {
            let base = symbol.split('@').next().unwrap();
            let wide_libc = ["wmem", "wcs", "__wmem", "__wcs", "__swprintf", "__vswprintf", "__mbsrtowcs", "mbsrtowcs", "__isoc23_"]
                .iter()
                .any(|p| base.starts_with(p));
            assert!(!wide_libc, "{name} imports {symbol}: glibc's 32-bit wide-string routine");
        }
        for symbol in nm(&file, "--defined-only") {
            assert!(
                !symbol.starts_with("_ZNSt7__cxx1112basic_stringIw") && !symbol.starts_with("_ZNKSt7__cxx1112basic_stringIw"),
                "{name} exports {symbol}: the 16-bit std::wstring members must stay private to the library"
            );
        }
    }
    assert!(checked > 0, "no xlOil library found in {}", dir.display());
}
