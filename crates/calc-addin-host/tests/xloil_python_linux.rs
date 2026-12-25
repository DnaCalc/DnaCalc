//! dc-vengg: the add-in set (what DNA Calc and OneCalc load add-ins through) loads xlOil_Python on Linux.
//!
//! `xloil_py_test.xll` is an XLL built against xlOil's core rebuilt as an ELF shared object
//! (`migration/xloil-linux/`); its open routine starts an embedded CPython, imports `xloil_py_test.py`
//! beside it and registers the `@xlo.func` functions there. The test needs that build, so it is
//! `#[ignore]`d in a default run: set `XLOIL_LINUX_BUILD` (directory of the build) and
//! `XLOIL_PYTHON_PACKAGE` (the `libs/xlOil_Python/Package` directory of the xlOil clone) and run
//! `cargo test -p calc-addin-host --test xloil_python_linux -- --ignored`.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use calc_value::{CalcValue, CoreRef};
use std::path::PathBuf;

/// Native-only: dlopens the xlOil_Python build and starts an embedded CPython.
#[test]
#[ignore = "needs the xlOil_Python Linux build: XLOIL_LINUX_BUILD and XLOIL_PYTHON_PACKAGE (migration/xloil-linux/README.md)"]
fn the_add_in_set_loads_an_xlo_python_add_in_and_calls_its_functions() {
    let dir = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD"));
    let package = std::env::var("XLOIL_PYTHON_PACKAGE").expect("XLOIL_PYTHON_PACKAGE");
    // SAFETY: set before the add-in set starts any thread of its own.
    unsafe {
        std::env::set_var("PYTHONPATH", &package);
        if std::env::var_os("PYTHONEXECUTABLE").is_none() {
            std::env::set_var("PYTHONEXECUTABLE", "/usr/bin/python3");
        }
    }
    let library = dir.join("xloil_py_test.xll");
    assert!(library.exists(), "{} is missing: build the xlOil patch set first", library.display());
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&library).unwrap();
    let functions = host.xll_functions();
    assert_eq!(functions.len(), 1, "{functions:?}");
    let mut names = functions[0].1.clone();
    names.sort();
    assert_eq!(names, ["PyAdd", "PyGreet", "xloAttr", "xloAttrObj", "xloImport", "xloPyDebug"], "{functions:?}");

    let table = host.callables().unwrap();
    assert_eq!(table.call("PyAdd", &[CalcValue::number(2.), CalcValue::number(3.)]).unwrap(), CalcValue::number(5.));
    let name = calc_value::ExcelText::from_utf16_code_units("DNA".encode_utf16().collect::<Vec<u16>>());
    let greeting = table.call("PyGreet", &[CalcValue::text(name)]).unwrap();
    match greeting.core_ref() {
        CoreRef::Text(t) => assert_eq!(String::from_utf16_lossy(t.utf16_code_units()), "Hello from Python, DNA"),
        other => panic!("expected text, got {other:?}"),
    }
    host.close_addins().unwrap();
}
