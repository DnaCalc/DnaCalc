//! dc-xiqbe.1: Add-in Manager removal runs xlAutoRemove then xlAutoClose; the XLM UNREGISTER /
//! shutdown route (`unload`, `close`) runs xlAutoClose only.
#![cfg(unix)]

use calc_xll_host::XllHost;
use std::{path::PathBuf, process::Command, sync::Mutex};

static ENV: Mutex<()> = Mutex::new(());

fn build(tag: &str) -> (PathBuf, PathBuf) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("lifecycle-{tag}-{}", std::process::id()));
    // An earlier run may have had the same process id and left its log.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("lifecycle_addin.so");
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-I"])
        .arg(&include)
        .arg(manifest.join("tests/fixtures/lifecycle_addin.c"))
        .arg(include.join("xlcall.c"))
        .arg("-ldl")
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    (library, dir.join("log.txt"))
}
fn lines(log: &PathBuf) -> Vec<String> {
    std::fs::read_to_string(log).unwrap_or_default().lines().map(str::to_owned).collect()
}
fn mapped(library: &PathBuf) -> bool {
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

// Native-only: runs the system C compiler, dlopens the result and reads which images are loaded.
#[test]
fn unregister_route_runs_xl_auto_close_only_and_leaves_the_pinned_image_mapped() {
    let _serial = ENV.lock().unwrap();
    let (library, log) = build("close");
    // SAFETY: tests in this file set the variable before any host thread exists; names differ per test.
    unsafe { std::env::set_var("DNA_LIFECYCLE_LOG", &log) };
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    host.unload(&library).unwrap();
    assert_eq!(lines(&log), ["xlAutoOpen", "xlAutoClose"]);
    drop(host);
    assert!(mapped(&library), "without xlAutoRemove the add-in's self-pin keeps the image mapped");
}

// Native-only: runs the system C compiler, dlopens the result and reads which images are loaded.
#[test]
fn manager_removal_runs_xl_auto_remove_before_xl_auto_close_and_unmaps_the_image() {
    let _serial = ENV.lock().unwrap();
    let (library, log) = build("remove");
    // SAFETY: see above.
    unsafe { std::env::set_var("DNA_LIFECYCLE_LOG", &log) };
    let host = XllHost::new(0);
    host.load(&library).unwrap();
    assert!(mapped(&library));
    host.remove(&library).unwrap();
    assert_eq!(lines(&log), ["xlAutoOpen", "xlAutoRemove", "xlAutoClose"]);
    assert!(host.registrations().iter().all(|r| r.use_count == 0));
    drop(host);
    assert!(!mapped(&library), "the balanced pin lets the image unmap");
}
