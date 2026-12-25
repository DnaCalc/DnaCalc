//! dc-vengg: xlOil's plugin loading and log rotation on Linux.
//!
//! A separate test binary from the other xlOil tests: an embedded CPython starts once per process.
//! Needs the xlOil_Python build and the same two variables; `#[ignore]`d in a default run.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use calc_value::CalcValue;
use std::path::PathBuf;

/// Native-only: dlopens the xlOil_Python build and starts an embedded CPython.
///
/// An XLL that knows nothing of Python (`xloil_plugin_test.xll`) opens its add-in context; the settings file
/// beside it names the plugin (`[Addin] Plugins = ["xlOil_Python"]`), and xlOil loads that plugin, attaches the
/// add-in and registers the Python functions, as `AddinContext::loadPlugins` does on Windows. The same file
/// turns on log rotation (`LogMaxSize` in KB, `LogNumberOfFiles`): the log keeps `xloil.log` and at most
/// `xloil.1.log` and `xloil.2.log` (spdlog's naming), each no bigger than the limit plus one line.
#[test]
#[ignore = "needs the xlOil_Python Linux build: XLOIL_LINUX_BUILD and XLOIL_PYTHON_PACKAGE (migration/xloil-linux/README.md)"]
fn the_plugin_named_in_the_ini_loads_and_the_log_rotates() {
    let dir = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD"));
    let package = std::env::var("XLOIL_PYTHON_PACKAGE").expect("XLOIL_PYTHON_PACKAGE");
    // SAFETY: set before the add-in set starts any thread of its own.
    unsafe {
        std::env::set_var("PYTHONPATH", &package);
        if std::env::var_os("PYTHONEXECUTABLE").is_none() {
            std::env::set_var("PYTHONEXECUTABLE", "/usr/bin/python3");
        }
    }
    let work = std::env::temp_dir().join(format!("dc-vengg-plugins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(dir.join("xloil_plugin_test.xll"), work.join("xloil_plugin_test.xll")).unwrap();
    std::fs::copy(dir.join("xloil_py_test.py"), work.join("xloil_plugin_test.py")).unwrap();
    let log = work.join("xloil.log");
    std::fs::write(
        work.join("xloil_plugin_test.ini"),
        format!(
            "[Addin]\nPlugins = [\"xlOil_Python\"]\nLogFile = \"{}\"\nLogLevel = \"debug\"\nLogMaxSize = 1\nLogNumberOfFiles = 2\n\n\
             [xlOil_Python]\nUseLoaderThread = false\n",
            log.display()
        ),
    )
    .unwrap();
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&work.join("xloil_plugin_test.xll")).unwrap();
    let mut names = host.xll_functions()[0].1.clone();
    names.sort();
    assert_eq!(names, ["PyAdd", "PyGreet", "xloAttr", "xloAttrObj", "xloImport", "xloPyDebug"]);
    let table = host.callables().unwrap();
    assert_eq!(table.call("PyAdd", &[CalcValue::number(2.), CalcValue::number(3.)]).unwrap(), CalcValue::number(5.));
    host.close_addins().unwrap();

    let text = std::fs::read_to_string(&log).expect("the log file named in the ini is written");
    // the plugin's own load lines have rotated out by now; the newest file holds the tail of the run
    assert!(text.contains("[xlOil] [debug]"), "{text}");
    let first = work.join("xloil.1.log");
    assert!(first.exists(), "debug output past 1 KB rotates to xloil.1.log: {:?}", std::fs::read_dir(&work).unwrap().collect::<Vec<_>>());
    assert!(!work.join("xloil.3.log").exists(), "LogNumberOfFiles = 2 keeps two rotated files");
    for name in ["xloil.log", "xloil.1.log", "xloil.2.log"] {
        if let Ok(meta) = std::fs::metadata(work.join(name)) {
            assert!(meta.len() <= 1024 + 400, "{name} is {} bytes, past LogMaxSize = 1 (KB)", meta.len());
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}
