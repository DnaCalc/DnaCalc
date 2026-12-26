//! dc-xiqbe.1: the add-in set's removal is the Add-in Manager's: xlAutoRemove, then xlAutoClose,
//! and an equivalent non-canonical path finds the same entry.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use std::{path::PathBuf, process::Command};

fn mapped(library: &std::path::Path) -> bool {
    let full = std::fs::canonicalize(library).unwrap();
    #[cfg(target_os = "macos")]
    unsafe extern "C" {
        fn _dyld_image_count() -> u32;
        fn _dyld_get_image_name(index: u32) -> *const std::ffi::c_char;
    }
    #[cfg(target_os = "macos")]
    return (0..unsafe { _dyld_image_count() }).any(|index| {
        let name = unsafe { _dyld_get_image_name(index) };
        !name.is_null() && unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy() == full.to_string_lossy()
    });
    #[cfg(not(target_os = "macos"))]
    std::fs::read_to_string("/proc/self/maps").unwrap().contains(&*full.to_string_lossy())
}

/// Native-only: runs the system C compiler, dlopens the result and reads which images are loaded.
#[test]
fn removal_runs_remove_then_close_unmaps_and_accepts_an_equivalent_path() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("addin-lifecycle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("lifecycle_addin.so");
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-I"])
        .arg(&include)
        .arg(manifest.join("../calc-xll-host/tests/fixtures/lifecycle_addin.c"))
        .arg(include.join("xlcall.c"))
        .arg("-ldl")
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let log = dir.join("log.txt");
    // SAFETY: this is the only test in this binary.
    unsafe { std::env::set_var("DNA_LIFECYCLE_LOG", &log) };

    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&library).unwrap();
    let roundabout = dir.join("..").join(dir.file_name().unwrap()).join("lifecycle_addin.so");
    host.unload(&roundabout).unwrap();
    let order: Vec<String> = std::fs::read_to_string(&log).unwrap().lines().map(str::to_owned).collect();
    assert_eq!(order, ["xlAutoOpen", "xlAutoRemove", "xlAutoClose"]);
    assert!(host.xlls().is_empty(), "no stale entry: {:?}", host.xlls());
    host.close_addins().unwrap();
    assert!(!mapped(&library));
}
