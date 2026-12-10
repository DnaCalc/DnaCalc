//! dc-viod1: the add-in set (what DNA Calc and OneCalc load add-ins through) loads an Excel-DNA add-in on Linux.
//!
//! `ExcelDnaTest.xll` is the ELF native host built from the `linux` branch of the Excel-DNA source
//! (`migration/exceldna-linux/build.sh`); it starts CoreCLR through hostfxr and the managed loader registers the
//! `[ExcelFunction]` methods of `ExcelDnaTestAddIn.dll` beside it. The test needs that build and a .NET runtime, so it
//! is `#[ignore]`d in a default run: set `EXCELDNA_LINUX_BUILD` (the directory the script writes) and run
//! `cargo test -p calc-addin-host --test exceldna_linux -- --ignored`.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use calc_value::{CalcValue, CoreRef};
use std::path::PathBuf;

/// Native-only: dlopens the Excel-DNA Linux host and starts CoreCLR in the test process.
#[test]
#[ignore = "needs the Excel-DNA Linux build: EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn the_add_in_set_loads_an_excel_dna_add_in_and_calls_its_functions() {
    let dir = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    let library = dir.join("ExcelDnaTest.xll");
    assert!(library.exists(), "{} is missing: run migration/exceldna-linux/build.sh", library.display());
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&library).unwrap();
    let functions = host.xll_functions();
    assert_eq!(functions.len(), 1, "{functions:?}");
    let mut names: Vec<String> = functions[0].1.iter().filter(|n| !n.starts_with("RegistrationInfo_")).cloned().collect();
    names.sort();
    assert_eq!(
        names,
        [
            "DnaAdd", "DnaAsyncDouble", "DnaDivide", "DnaGreet", "DnaKind", "DnaOptional", "DnaQueueWorkspace", "DnaQueuedResult", "DnaRtd",
            "DnaRtdLog", "DnaRtdPush", "DnaRunDouble", "DnaRunThrow", "DnaSquares", "DnaSumRange", "DnaTicks", "DnaTicksThenFail"
        ],
        "{functions:?}"
    );

    let table = host.callables().unwrap();
    assert_eq!(table.call("DnaAdd", &[CalcValue::number(2.), CalcValue::number(3.)]).unwrap(), CalcValue::number(5.));
    let name = calc_value::ExcelText::from_utf16_code_units("DNA".encode_utf16().collect::<Vec<u16>>());
    match table.call("DnaGreet", &[CalcValue::text(name)]).unwrap().core_ref() {
        CoreRef::Text(t) => assert_eq!(String::from_utf16_lossy(t.utf16_code_units()), "Hello, DNA"),
        other => panic!("expected text, got {other:?}"),
    }
    host.close_addins().unwrap();
}
