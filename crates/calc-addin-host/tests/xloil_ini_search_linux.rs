//! dc-vengg: where xlOil finds an add-in's settings file on Linux.
//!
//! xlOil looks for `<xll name>.ini` in the user's settings directory first (`%APPDATA%\xlOil` on Windows, or the
//! directory `XLOIL_SETTINGS_DIR` names) and then beside the XLL. On Linux the user's directory is
//! `$APPDATA/xlOil` when APPDATA is set (Windows persona), else `$XDG_CONFIG_HOME/xlOil`, else `~/.config/xlOil`.
//! Needs the xlOil build (no Python); `#[ignore]`d in a default run.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use std::path::{Path, PathBuf};

fn ini(log: &Path) -> String {
    format!("[Addin]\nLogFile = \"{}\"\nLogLevel = \"info\"\n", log.display())
}

/// Opens a fresh copy of the XLL and reports which of the candidate logs it wrote to.
fn open(build: &Path, root: &Path, label: &str, logs: &[&Path]) -> Vec<bool> {
    let dir = root.join(label);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(build.join("xloil_plugin_test.xll"), dir.join("xloil_plugin_test.xll")).unwrap();
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&dir.join("xloil_plugin_test.xll")).unwrap();
    host.close_addins().unwrap();
    logs.iter().map(|l| std::fs::read_to_string(l).map(|t| t.contains("Found settings file")).unwrap_or(false)).collect()
}

/// Native-only: dlopens the xlOil build and sets process environment variables.
#[test]
#[ignore = "needs the xlOil Linux build: XLOIL_LINUX_BUILD (migration/xloil-linux/README.md)"]
fn the_settings_file_is_found_in_the_settings_dir_then_the_user_config_dir_then_beside_the_xll() {
    let build = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD"));
    let root = std::env::temp_dir().join(format!("dc-vengg-ini-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (beside, over, xdg) = (root.join("beside.log"), root.join("over.log"), root.join("xdg.log"));
    std::fs::create_dir_all(root.join("override")).unwrap();
    std::fs::create_dir_all(root.join("config/xlOil")).unwrap();
    std::fs::create_dir_all(root.join("one")).unwrap();
    std::fs::create_dir_all(root.join("two")).unwrap();
    std::fs::create_dir_all(root.join("three")).unwrap();
    std::fs::write(root.join("override/xloil_plugin_test.ini"), ini(&over)).unwrap();
    std::fs::write(root.join("config/xlOil/xloil_plugin_test.ini"), ini(&xdg)).unwrap();
    for label in ["one", "two", "three"] {
        std::fs::write(root.join(label).join("xloil_plugin_test.ini"), ini(&beside)).unwrap();
    }
    let logs = [beside.as_path(), over.as_path(), xdg.as_path()];
    // SAFETY: no thread of this process reads the environment while the test sets it.
    unsafe {
        std::env::remove_var("APPDATA");
        std::env::set_var("XLOIL_SETTINGS_DIR", root.join("override"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    }
    assert_eq!(open(&build, &root, "one", &logs), [false, true, false], "XLOIL_SETTINGS_DIR wins over beside the XLL");
    let _ = std::fs::remove_file(&over);
    unsafe { std::env::remove_var("XLOIL_SETTINGS_DIR") };
    assert_eq!(open(&build, &root, "two", &logs), [false, false, true], "the user config directory wins over beside the XLL");
    let _ = std::fs::remove_file(&xdg);
    std::fs::remove_file(root.join("config/xlOil/xloil_plugin_test.ini")).unwrap();
    assert_eq!(open(&build, &root, "three", &logs), [true, false, false], "else the ini beside the XLL");
    // a log file another process holds is not shared: xlOil writes "<stem>.<id>.log" instead (as on Windows)
    std::fs::create_dir_all(root.join("four")).unwrap();
    std::fs::write(root.join("four/xloil_plugin_test.ini"), ini(&beside)).unwrap();
    let _ = std::fs::remove_file(&beside);
    let held = std::fs::OpenOptions::new().create(true).append(true).open(&beside).unwrap();
    held.try_lock().expect("the test takes the lock first");
    let used = open(&build, &root, "four", &logs);
    assert_eq!(used, [false, false, false], "the held file stays untouched");
    let other: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("beside.") && n.ends_with(".log") && n != "beside.log").collect();
    assert_eq!(other.len(), 1, "{other:?}");
    drop(held);
    let _ = std::fs::remove_dir_all(&root);
}
