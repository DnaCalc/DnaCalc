//! Jinx, a commercial add-in for Java, unmodified in the engine on Windows. It is not a part of this repository: the test
//! takes the one that is installed. `JINX_XLL` is its jinx64.xll and `JINX_JAR` the library jinx-*.jar of the same version,
//! which its download and Maven Central have. `JINX_JDK` is the folder of a 64-bit JDK, 8 or later. `JINX_COM4J` is a folder
//! with the jars jinx-com4j and com4j (jitpack.io), for the test of Excel's objects. `DNACALC_EXE` names the engine for a
//! test that was built on Linux.
#![cfg(windows)]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

fn installed(name: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set")));
    assert!(path.exists(), "{name}: nothing at {}", path.display());
    path
}

/// A folder with the compiled classes of `sources` and a jinx.ini that loads them.
fn prepared(label: &str, sources: &[(&str, &str)], jars: &[PathBuf]) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dnacalc-jinx-{label}-{}", std::process::id()));
    let classes = folder.join("classes");
    std::fs::create_dir_all(&classes).unwrap();
    let path = std::env::join_paths(std::iter::once(&installed("JINX_JAR")).chain(jars)).unwrap();
    let mut compile = Command::new(installed("JINX_JDK").join("bin/javac.exe"));
    compile.args(["-encoding", "UTF-8", "-parameters", "-d"]).arg(&classes).arg("-cp").arg(path);
    for (name, text) in sources {
        let file = folder.join(format!("{name}.java"));
        std::fs::write(&file, text).unwrap();
        compile.arg(file);
    }
    let ran = compile.output().unwrap();
    assert!(ran.status.success(), "{ran:?}");
    let lines = |items: Vec<String>| items.iter().map(|item| format!("    {item}\n")).collect::<String>();
    let settings = format!(
        "[JINX]\ndeveloper_mode = 0\nclasses =\n{}\n[JAVA]\njava_home = {}\nclasspath =\n{}\n[LOG]\npath = {}\nfile = jinx.log\n",
        lines(sources.iter().map(|(name, _)| format!("dnacalc.sample.{name}")).collect()),
        installed("JINX_JDK").display(),
        lines(std::iter::once(&classes).chain(jars).map(|path| path.display().to_string()).collect()),
        folder.display(),
    );
    std::fs::write(folder.join("jinx.ini"), settings).unwrap();
    folder
}

/// The engine with Jinx and the classes in `folder`, in a process of its own: a process can start Java only once.
fn engine(folder: &Path, arguments: &[&str]) -> Value {
    let engine = std::env::var("DNACALC_EXE").unwrap_or_else(|_| env!("CARGO_BIN_EXE_dnacalc").into());
    let ran = Command::new(engine)
        .env("JINX_CONFIG_FILE", folder.join("jinx.ini"))
        .args(arguments)
        .args(["--json", "--macro-level", "unguarded", "--addin", installed("JINX_XLL").to_str().unwrap()])
        .output()
        .unwrap();
    serde_json::from_slice(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
}

fn values(report: &Value) -> Value {
    report["cells"].as_array().unwrap_or_else(|| panic!("{report}")).iter().map(|cell| cell["value"]["value"].clone()).collect()
}

// Cargo starts a test in the folder of its package.
const BOOK: &str = "../dna-calc-preview/tests/fixtures/diff.xlsx";
const SAMPLE: (&str, &str) = ("Sample", include_str!("fixtures/jinx/Sample.java"));

#[test]
#[ignore = "needs Jinx and a JDK: JINX_XLL, JINX_JAR, JINX_JDK"]
fn java_functions_run_in_the_engine() {
    let folder = prepared("functions", &[SAMPLE], &[]);
    let cases = [
        ("=jx.area(6,7)", json!(42.0)),
        ("=jx.not(FALSE)", json!(true)),
        ("=jx.text(\"a\u{e9}\u{1f600}\")", json!("[a\u{e9}\u{1f600}]")),
        ("=jx.kind(1)&jx.kind(\"a\")&jx.kind(TRUE)", json!("DoubleStringBoolean")),
        ("=jx.day(DATE(2026,12,28))", json!("2026-12-28")),
        ("=jx.moment(DATE(2026,12,28)+0.5)", json!(46386.0)),
        ("=SUM(INDEX(jx.turned({1,2;3,4;5,6}),1,0))", json!(9.0)),
        ("=jx.join(\"-\",\"a\",\"b\",\"c\")", json!("a-b-c")),
        ("=jx.other_side(\"left\")", json!("right")),
        ("=jx.name(jx.person(\"Ann\"))", json!("Ann")),
        ("=jx.null_fault(100000)", json!(100000.0)),
        ("=jx.deep()", json!("stack overflow caught")),
        ("=jx.thread(21)", json!(42.0)),
        ("=jx.live(\"x\")", json!("live x")),
    ];
    let mut arguments = vec!["set", BOOK, "--wait", "10"];
    let cells: Vec<String> = (1..=cases.len()).map(|row| format!("AD{row}")).collect();
    for (cell, (formula, _)) in cells.iter().zip(&cases) {
        arguments.extend([cell.as_str(), *formula]);
    }
    let report = engine(&folder, &arguments);
    assert_eq!(values(&report), cases.iter().map(|(_, value)| value.clone()).collect::<Value>(), "{report}");
    std::fs::remove_dir_all(&folder).unwrap();
}

fn com4j() -> Vec<PathBuf> {
    std::fs::read_dir(installed("JINX_COM4J"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "jar"))
        .collect()
}

const OBJECTS: (&str, &str) = ("Objects", include_str!("fixtures/jinx/Objects.java"));

#[test]
#[ignore = "needs Jinx, a JDK and jinx-com4j: JINX_XLL, JINX_JAR, JINX_JDK, JINX_COM4J"]
fn java_and_the_macros_of_a_workbook_call_each_other() {
    let folder = prepared("macros", &[SAMPLE, OBJECTS], &com4j());
    let source = r#"Public Function Twice(x)
 Twice = x * 2
End Function
Public Function Plain()
 Plain = Run("jx.area", 6, 7) & " " & Application.Run("jx.add", 2, 3) & " " & Run("jx.join", "-", "a", "b") & " " & Run("jx.fail")
End Function
Public Function Objects()
 Dim person
 person = Run("jx.person", "Ann")
 Objects = TypeName(person) & " " & Run("jx.name", person) & " " & Run("jx.release", person) & " " & Run("jx.release", person)
End Function
Public Function ThroughJava()
 ThroughJava = Run("jo.twice", 21)
End Function
"#;
    let module = calc_doc::SourceModule { name: "Ours", kind: calc_doc::SourceModuleKind::Standard, source };
    let book = folder.join("ours.xlsm");
    std::fs::write(&book, calc_doc::source_vba_package(&[module]).unwrap()).unwrap();
    for (name, answer) in [
        ("Plain", "42 5 a-b ## macro failed"),
        ("Objects", "String Ann True False"),
        ("ThroughJava", "42.0"),
    ] {
        let report = engine(&folder, &["run", book.to_str().unwrap(), "--macro", name]);
        assert_eq!(report["result"]["value"], json!(answer), "{name}: {report}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
#[ignore = "needs Jinx, a JDK and jinx-com4j: JINX_XLL, JINX_JAR, JINX_JDK, JINX_COM4J"]
fn java_macros_use_excels_objects_in_the_engine() {
    let folder = prepared("objects", &[SAMPLE, OBJECTS], &com4j());
    // com4j (native/safearray.h) makes the outer index of a Java array the second one of Automation's, so rows and columns
    // are exchanged before Excel or DNA Calc sees them. A text that reads as a number is entered as one.
    let report = engine(&folder, &["run", BOOK, "--macro", "jo.fill", "H1", "I1", "H2", "I2", "H3", "H4"]);
    assert_eq!(values(&report), json!([1.0, 2.5, "a", true, 1.0, 1.0]), "{report}");
    let report = engine(&folder, &["run", BOOK, "--macro", "jo.plain", "K1", "L1", "K2", "L2", "K3", "L3"]);
    assert_eq!(values(&report), json!(["Ticker", "Price", 1.5, 2.5, 3.0, 4.0]), "{report}");
    let report = engine(&folder, &["run", BOOK, "--macro", "jo.litter", "H7"]);
    assert_eq!(values(&report), json!(["done"]), "{report}");
    std::fs::remove_dir_all(&folder).unwrap();
}
