//! dc-n3p3t: the add-in set loads a recompiled C add-in on Linux, with no window chain.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use calc_value::CalcValue;
use std::{path::PathBuf, process::Command};

fn build_addin() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("addin-host-linux-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("portable_addin.so");
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-shared",
            "-fPIC",
            "-fshort-wchar",
            "-I",
        ])
        .arg(&include)
        .arg(manifest.join("../calc-xll-host/tests/fixtures/portable_addin.c"))
        .arg(include.join("xlcall.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required");
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    library
}

/// Native-only: runs the system C compiler and dlopens the result.
#[test]
fn the_add_in_set_loads_calls_unloads_and_reloads_a_c_addin_without_a_shell() {
    let library = build_addin();
    let document = Document {
        workbook: "Book1",
        active_sheet: Some("Sheet1"),
        sheets: &[],
    };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&library).unwrap();
    assert_eq!(host.xlls(), [library.clone()]);
    let functions = host.xll_functions();
    assert_eq!(functions.len(), 1);
    assert!(
        functions[0].1.iter().any(|n| n == "DnaPortableAdd"),
        "{functions:?}"
    );

    let table = host.callables().unwrap();
    assert!(table.contains("DnaPortableAdd"));
    let sum = table
        .call(
            "DnaPortableAdd",
            &[CalcValue::number(2.), CalcValue::number(3.)],
        )
        .unwrap();
    assert_eq!(sum, CalcValue::number(5.));

    host.unload(&library).unwrap();
    assert!(host.xlls().is_empty());
    assert!(!host.callables().unwrap().contains("DnaPortableAdd"));
    host.load(&library).unwrap();
    assert!(host.callables().unwrap().contains("DnaPortableAdd"));
    host.close_addins().unwrap();
}

fn build_late_addin() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("addin-host-late-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("late_register_addin.so");
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-shared",
            "-fPIC",
            "-fshort-wchar",
            "-I",
        ])
        .arg(&include)
        .arg(manifest.join("../calc-xll-host/tests/fixtures/late_register_addin.c"))
        .arg(include.join("xlcall.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required");
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    library
}

/// Native-only: runs the system C compiler and dlopens the result.
/// dc-xiqbe.5: a function an add-in registers after another add-in loaded stays that add-in's.
#[test]
fn a_late_registration_is_attributed_to_the_add_in_that_made_it_and_survives_another_unload() {
    let a = build_late_addin();
    let b = build_addin();
    let document = Document {
        workbook: "Book1",
        active_sheet: Some("Sheet1"),
        sheets: &[],
    };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&a).unwrap();
    host.load(&b).unwrap();
    host.run("RegisterLateInA", &[]).unwrap();
    let functions = host.xll_functions();
    let of = |path: &PathBuf| functions.iter().find(|(p, _)| p == path).unwrap().1.clone();
    assert!(of(&a).iter().any(|n| n == "LATE_FROM_A"), "{functions:?}");
    assert!(!of(&b).iter().any(|n| n == "LATE_FROM_A"), "{functions:?}");
    host.unload(&b).unwrap();
    let after = host.xll_functions();
    assert_eq!(after.len(), 1);
    assert!(
        after[0].1.iter().any(|n| n == "LATE_FROM_A")
            && after[0].1.iter().any(|n| n == "EARLY_FROM_A"),
        "{after:?}"
    );
    host.close_addins().unwrap();
}
