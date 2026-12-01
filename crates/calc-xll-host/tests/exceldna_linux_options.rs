//! dc-viod1: the .dna runtime options the Excel-DNA Linux host reads (`RuntimeVersion`, `RollForward`,
//! `RuntimeFrameworkVersion`, `CustomRuntimeConfiguration`), as the Windows host does. One test per process file:
//! CoreCLR starts once per process. Set `EXCELDNA_LINUX_BUILD` (see exceldna_linux.rs).
#![cfg(unix)]

use calc_xll_host::XllHost;
use std::path::{Path, PathBuf};

fn copy_with_dna(dna: &str, extra: &[(&str, &str)]) -> PathBuf {
    let src = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    let dst = std::env::temp_dir().join(format!("exceldna-options-{}", std::process::id()));
    std::fs::create_dir_all(&dst).unwrap();
    for f in ["ExcelDnaTest.xll", "ExcelDna.ManagedHost.dll", "ExcelDna.Loader.dll", "ExcelDna.Integration.dll", "ExcelDnaTestAddIn.dll"] {
        std::fs::copy(src.join(f), dst.join(f)).unwrap();
    }
    std::fs::write(dst.join("ExcelDnaTest.dna"), dna).unwrap();
    for (n, c) in extra {
        std::fs::write(dst.join(n), c).unwrap();
    }
    dst
}
fn registers(dir: &Path) -> bool {
    let host = XllHost::new(0);
    host.load(&dir.join("ExcelDnaTest.xll")).is_ok() && host.registrations().iter().any(|r| r.name == "DnaAdd")
}

/// Native-only: dlopens the Excel-DNA Linux host and starts CoreCLR in the test process.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn a_dna_runtime_framework_version_with_roll_forward_disable_is_honoured() {
    // Only a newer runtime than 6.0.0 is installed here at most; Disable forbids rolling to it, so start-up must fail.
    let dir = copy_with_dna(
        r#"<DnaLibrary Name="T" RuntimeVersion="v6.0" RollForward="Disable" RuntimeFrameworkVersion="6.0.0"><ExternalLibrary Path="ExcelDnaTestAddIn.dll" ComServer="false" Pack="false" /></DnaLibrary>"#,
        &[],
    );
    assert!(!registers(&dir));
}
