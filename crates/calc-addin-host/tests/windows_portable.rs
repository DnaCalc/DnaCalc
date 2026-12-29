//! dc-mk9xs on Windows: the portable C add-in (`calc-xll-host/tests/fixtures/portable_addin.c`, written against the
//! portable xlcall.h) built with MSVC `cl` and linked to calc-xll-shim's XLCALL32.DLL (the Windows counterpart of the
//! Linux build, which compiles xlcall.c in), loads through the add-in set, registers three functions through
//! Excel12v(xlfRegister) and calls them: DnaPortableAdd(2,3)=5, DnaPortableHostSum(2,5)=7 (the add-in calls back into the
//! host) and DnaPortableGreet("DNA")="Hello, DNA".
#![cfg(windows)]

use calc_addin_host::{AddinHost, Document};
use calc_platform_desktop::Shell;
use calc_value::{CalcValue, CoreRef, ExcelText};
use std::path::{Path, PathBuf};
use std::process::Command;

fn msvc_environment_script() -> String {
    let installer = std::env::var("ProgramFiles(x86)").expect("ProgramFiles(x86)");
    let vswhere = Path::new(&installer).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let (tools, script) = if cfg!(target_arch = "aarch64") {
        ("Microsoft.VisualStudio.Component.VC.Tools.ARM64", "vcvarsarm64.bat")
    } else {
        ("Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "vcvars64.bat")
    };
    let found = Command::new(vswhere)
        .args(["-latest", "-products", "*", "-requires", tools, "-property", "installationPath"])
        .output()
        .expect("vswhere");
    let root = String::from_utf8_lossy(&found.stdout).trim().to_owned();
    assert!(!root.is_empty(), "{tools} is required to build the portable add-in");
    format!("{root}\\VC\\Auxiliary\\Build\\{script}")
}

/// Builds the fixture with cl into a fresh directory, beside a copy of the shim it links to.
fn build_addin() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let source = manifest.join("../calc-xll-host/tests/fixtures/portable_addin.c");
    // The test executable is target/<profile>/deps/<name>.exe; the shim (xlcall32.dll and its import library), built because
    // calc-xll-shim is a dependency of this package, is beside it, and one folder up only when it was asked for by name.
    let shim = std::env::current_exe().unwrap().parent().unwrap().to_owned();
    let dir = std::env::temp_dir().join(format!("addin-host-portable-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(shim.join("xlcall32.dll"), dir.join("xlcall32.dll")).expect("the shim xlcall32.dll");
    let library = dir.join("portable_addin.xll");
    let script = dir.join("build.cmd");
    std::fs::write(
        &script,
        format!(
            "@echo off\r\ncall \"{}\" >nul\r\nif errorlevel 1 exit /b 1\r\ncl /nologo /LD /W4 /WX /I \"{}\" \"{}\" /Fo\"{}\\\\\" /Fe\"{}\" /link \"{}\"\r\n",
            msvc_environment_script(),
            include.display(),
            source.display(),
            dir.display(),
            library.display(),
            shim.join("xlcall32.dll.lib").display(),
        ),
    )
    .unwrap();
    let build = Command::new("cmd").args(["/d", "/c"]).arg(&script).output().expect("cmd");
    assert!(
        build.status.success(),
        "{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    library
}

fn text(value: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_utf16_code_units(value.encode_utf16().collect::<Vec<u16>>()))
}

/// Native-only: runs cl, loads the DLL into the test process and needs a window chain (Shell).
#[test]
fn the_portable_c_addin_loads_registers_and_calls_back_into_the_host() {
    let library = build_addin();
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let shell = Shell::new("calc-addin-host portable test").unwrap();
    let mut host = AddinHost::new(&shell, &document).unwrap();
    host.load(&library).unwrap();
    let table = host.callables().unwrap();
    assert_eq!(table.call("DnaPortableAdd", &[CalcValue::number(2.), CalcValue::number(3.)]).unwrap(), CalcValue::number(5.));
    assert_eq!(
        table.call("DnaPortableHostSum", &[CalcValue::number(2.), CalcValue::number(5.)]).unwrap(),
        CalcValue::number(7.)
    );
    match table.call("DnaPortableGreet", &[text("DNA")]).unwrap().core_ref() {
        CoreRef::Text(t) => assert_eq!(String::from_utf16_lossy(t.utf16_code_units()), "Hello, DNA"),
        other => panic!("expected text, got {other:?}"),
    }
    host.unload(&library).unwrap();
    assert!(!host.callables().unwrap().contains("DnaPortableAdd"));
    host.close_addins().unwrap();
}
