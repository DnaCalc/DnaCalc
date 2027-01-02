//! dc-n3p3t: the add-in set loads a recompiled C add-in on Linux, with no window chain.
#![cfg(unix)]

use calc_addin_host::{AddinHost, Document};
use calc_value::CalcValue;
use std::{
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

fn build_addin() -> PathBuf {
    static NEXT_BUILD: AtomicUsize = AtomicUsize::new(0);
    let build_id = NEXT_BUILD.fetch_add(1, Ordering::Relaxed);
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!(
        "addin-host-linux-{}-{build_id}",
        std::process::id()
    ));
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

/// Native-only: concurrent C fixture builds need separate shared-object files.
#[test]
fn concurrent_portable_addin_builds_have_distinct_outputs() {
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(build_addin);
        let second = build_addin();
        (first.join().unwrap(), second)
    });
    assert_ne!(first, second);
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
    build_fixture("late_register_addin")
}

fn build_fixture(name: &str) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("addin-host-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join(format!("{name}.so"));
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
        .arg(manifest.join(format!("../calc-xll-host/tests/fixtures/{name}.c")))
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

/// Native-only: the file is unix-only because it loads C add-ins; this case needs none.
/// dc-j9pom: a JavaScript add-in whose names collide with a loaded one is refused with the
/// duplicate-name text, and nothing is loaded; a distinct one loads beside the native add-in.
#[test]
fn a_js_add_in_with_a_taken_name_is_refused_and_a_distinct_one_loads() {
    let document = Document {
        workbook: "Book1",
        active_sheet: Some("Sheet1"),
        sheets: &[],
    };
    let mut host = AddinHost::new(&document).unwrap();
    let library = build_addin();
    host.load(&library).unwrap();
    let metadata = r#"{"functions":[{"id":"RUN","name":"RUN","parameters":[],"result":{}}]}"#;
    let source = "CustomFunctions.associate('RUN', () => 1)";
    let policy = calc_macro_security::MacroSecurity::Unguarded;
    host.load_js_addin(policy, "a", "Probe", source, metadata).unwrap();
    let error = host.load_js_addin(policy, "b", "Probe", source, metadata).unwrap_err();
    assert_eq!(error, "duplicate or empty user function: PROBE.RUN");
    host.load_js_addin(policy, "c", "Other", source, metadata).unwrap();
    let table = host.callables().unwrap();
    assert!(table.contains("Probe.RUN") && table.contains("Other.RUN") && table.contains("DnaPortableAdd"));
    host.close_addins().unwrap();
}

/// Native-only: runs the system C compiler and dlopens the result.
#[test]
fn an_xll_is_described_by_the_file_beside_it() {
    let library = build_addin();
    std::fs::write(library.with_file_name("Portable_Addin.IntelliSense.xml"), r#"<IntelliSense xmlns="http://schemas.excel-dna.net/intellisense/1.0">
        <FunctionInfo><Function Name="dnaportableadd" Description="Adds two numbers" HelpTopic="https://example.com/add!0">
            <Argument Name="first" Description="The one"/><Argument Name="[second]" Description="The other"/>
        </Function></FunctionInfo></IntelliSense>"#).unwrap();
    let mut host = AddinHost::new(&Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] }).unwrap();
    host.load(&library).unwrap();
    let table = host.callables().unwrap();
    let function = table.descriptor(None, "DnaPortableAdd").unwrap();
    assert_eq!((function.description.as_str(), function.help_topic.as_str()), ("Adds two numbers", "https://example.com/add"));
    assert_eq!(function.signature(), "DnaPortableAdd(first, [second])");
    assert_eq!(function.parameters[1].description, "The other");
}

/// Native-only: runs the system C compiler and dlopens the result.
/// An add-in that describes its functions only when ExcelDna.IntelliSense's question comes, and each function once.
#[test]
fn an_xll_is_asked_for_the_descriptions_it_did_not_register() {
    use calc_macro_security::MacroSecurity;
    let library = build_fixture("described_addin");
    let file = library.with_extension("intellisense.xml");
    let _ = std::fs::remove_file(&file);
    let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[] };
    let mut host = AddinHost::new(&document).unwrap();
    host.load(&build_addin()).unwrap();
    host.load(&library).unwrap();
    // Where its code may not run it is not asked: what it says once is still to come.
    host.callables_for_policy(MacroSecurity::Guarded).unwrap();
    let described = |host: &AddinHost, name: &str| {
        let table = host.callables().unwrap();
        let function = table.descriptor(None, name).unwrap();
        (function.signature(), function.description.clone(), function.parameters[1].description.clone(), function.help_topic.clone())
    };
    let told = |signature: &str| (signature.to_owned(), "Told when asked".to_owned(), "The other".to_owned(), String::new());
    for _ in 0..2 {
        assert_eq!(described(&host, "DESCRIBED"), told("DESCRIBED(first, [second])"));
    }
    assert_ne!(described(&host, "DnaPortableAdd").1, "Told when asked", "another add-in's function");
    host.run("DescribeMore", &[]).unwrap();
    assert_eq!(described(&host, "DESCRIBED.LATE"), told("DESCRIBED.LATE(first, [second])"));
    assert_eq!(described(&host, "DESCRIBED"), told("DESCRIBED(first, [second])"));

    // Loaded again it is asked from the start, and the file beside it has the last word.
    host.unload(&library).unwrap();
    std::fs::write(&file, r#"<IntelliSense xmlns="http://schemas.excel-dna.net/intellisense/1.0"><FunctionInfo>
        <Function Name="DESCRIBED" Description="From the file"/></FunctionInfo></IntelliSense>"#).unwrap();
    host.load(&library).unwrap();
    let (signature, description, ..) = described(&host, "DESCRIBED");
    assert_eq!((signature.as_str(), description.as_str()), ("DESCRIBED(first, [second])", "From the file"));
    host.close_addins().unwrap();
}
