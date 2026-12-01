//! dc-mnael on Windows: an Excel-DNA add-in loaded through the add-in set is unloaded (xlAutoClose runs, the module is
//! released) and its .xll can then be deleted and rebuilt in place. The add-in is the X0 fixture of calc-xll-reference
//! (net48 and net8.0-windows); its gitignored build output must exist:
//! `dotnet build crates/calc-xll-reference/fixture/X0.csproj -c Release`, then
//! `cargo test -p calc-addin-host --test windows_exceldna_unload -- --ignored`.
#![cfg(windows)]

use calc_addin_host::{AddinHost, Document};
use calc_platform_desktop::Shell;
use calc_value::{CalcValue, CoreRef, ExcelText};
use std::path::{Path, PathBuf};

fn copy_build(framework: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../calc-xll-reference/fixture/bin/Release").join(framework);
    assert!(source.join("X0.dll").exists(), "build the X0 fixture first: {}", source.display());
    let dir = std::env::temp_dir().join(format!("addin-host-dna-{framework}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(&source).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
        }
    }
    dir.join("X0-AddIn64.xll")
}

fn text(value: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_utf16_code_units(value.encode_utf16().collect::<Vec<u16>>()))
}

fn unload_then_delete(framework: &str) {
    let library = copy_build(framework);
    let document = Document { workbook: "X0", active_sheet: Some("X0"), sheets: &[] };
    let shell = Shell::new("calc-addin-host exceldna unload test").unwrap();
    let mut host = AddinHost::new(&shell, &document).unwrap();
    host.load(&library).unwrap();
    let table = host.callables().unwrap();
    match table.call("X0.Hello", &[text("world")]).unwrap().core_ref() {
        CoreRef::Text(t) => assert_eq!(String::from_utf16_lossy(t.utf16_code_units()), "Hello, world"),
        other => panic!("expected text, got {other:?}"),
    }
    drop(table);
    host.unload(&library).unwrap();
    assert!(host.xlls().is_empty());
    // Delete: fails with a sharing violation while the module or its managed host still holds the file.
    std::fs::remove_file(&library).unwrap_or_else(|why| panic!("{framework}: the unloaded .xll cannot be deleted: {why}"));
    assert!(!library.exists());
    // Rebuild in place and load again.
    let again = copy_build(framework);
    host.load(&again).unwrap();
    assert!(host.callables().unwrap().contains("X0.Hello"));
    host.close_addins().unwrap();
}

/// Native-only: loads the Excel-DNA net48 host (CLR) into the test process.
#[test]
#[ignore = "needs the X0 Excel-DNA fixture build (gitignored): see the file header"]
fn excel_dna_net48_unloads_and_the_xll_can_be_deleted() {
    unload_then_delete("net48");
}

/// Native-only: loads the Excel-DNA net8.0-windows host (CoreCLR) into the test process.
#[test]
#[ignore = "needs the X0 Excel-DNA fixture build (gitignored): see the file header"]
fn excel_dna_net8_unloads_and_the_xll_can_be_deleted() {
    unload_then_delete("net8.0-windows");
}
