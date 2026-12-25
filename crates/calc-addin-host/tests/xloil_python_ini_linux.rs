//! dc-g5mi9: the settings file beside an xlOil XLL (`foo.xll` reads `foo.ini`) on Linux.
//!
//! A separate test binary from `xloil_python_linux.rs`: an embedded CPython starts once per process.
//! Needs the same build and the same two variables; `#[ignore]`d in a default run.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use calc_value::CalcValue;
use std::path::PathBuf;

/// Native-only: dlopens the xlOil_Python build and starts an embedded CPython.
///
/// dc-g5mi9: the add-in's `.ini` beside the XLL is read as xlOil reads it. `[Addin]` `LogFile` and `LogLevel`
/// send xlOil's log lines (UTF-8) to a file; `[xlOil_Python]` `LoadModules` imports a second module whose
/// function then registers.
#[test]
#[ignore = "needs the xlOil_Python Linux build: XLOIL_LINUX_BUILD and XLOIL_PYTHON_PACKAGE (migration/xloil-linux/README.md)"]
fn the_ini_beside_the_xll_sets_the_log_file_level_and_the_modules_python_loads() {
    let dir = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD"));
    let package = std::env::var("XLOIL_PYTHON_PACKAGE").expect("XLOIL_PYTHON_PACKAGE");
    // SAFETY: set before the add-in set starts any thread of its own.
    unsafe {
        std::env::set_var("PYTHONPATH", &package);
        if std::env::var_os("PYTHONEXECUTABLE").is_none() {
            std::env::set_var("PYTHONEXECUTABLE", "/usr/bin/python3");
        }
    }
    let work = std::env::temp_dir().join(format!("dc-g5mi9-ini-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    for file in ["xloil_py_test.xll", "xloil_py_test.py"] {
        std::fs::copy(dir.join(file), work.join(file)).unwrap();
    }
    std::fs::write(work.join("xloil_py_extra.py"), "import xloil as xlo\n\n@xlo.func\ndef PyExtra(a: float) -> float:\n    return a * 10\n").unwrap();
    let log = work.join("xloil.log");
    std::fs::write(
        work.join("xloil_py_test.ini"),
        format!(
            "[Addin]\nLogFile = \"{}\"\nLogLevel = \"debug\"\n\n[xlOil_Python]\nLoadModules = [\"xloil_py_extra\"]\n",
            log.display()
        ),
    )
    .unwrap();
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&work.join("xloil_py_test.xll")).unwrap();
    let mut names = host.xll_functions()[0].1.clone();
    names.sort();
    assert_eq!(names, ["PyAdd", "PyExtra", "PyGreet", "xloAttr", "xloAttrObj", "xloImport", "xloPyDebug"]);
    let table = host.callables().unwrap();
    assert_eq!(table.call("PyExtra", &[CalcValue::number(4.)]).unwrap(), CalcValue::number(40.));
    host.close_addins().unwrap();
    let text = std::fs::read_to_string(&log).expect("the log file named in the ini is written");
    assert!(text.contains("[debug]") && text.contains("Python importing xloil_core"), "{text}");
    let _ = std::fs::remove_dir_all(&work);
}
