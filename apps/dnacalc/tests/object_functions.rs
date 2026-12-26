//! Excel's objects as the C API of a rebuilt add-in has them (`xlDnaObject`): its worksheet functions read them while a
//! cell calculates, and `Application.Run` calls what the add-in registered (dc-gm23w).
#![cfg(target_os = "linux")]

#[path = "support/native_addin.rs"]
mod native_addin;

use serde_json::{Value, json};

fn dnacalc(arguments: &[&str]) -> Value {
    let arguments: Vec<String> = arguments.iter().map(|own| (*own).to_owned()).collect();
    let run = move || {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        dnacalc::run(&arguments, &mut out, &mut err);
        serde_json::from_slice(&out).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&err)))
    };
    std::thread::Builder::new().stack_size(256 * 1024 * 1024).spawn(run).unwrap().join().unwrap()
}

fn values(report: &Value) -> Vec<Value> {
    report["cells"].as_array().unwrap().iter().map(|cell| cell["value"]["value"].clone()).collect()
}

fn addin_and_book() -> (String, String) {
    let addin = native_addin::build_from("object_addin");
    let book = addin.with_file_name("objects.xlsx");
    std::fs::write(&book, calc_host::blank_package()).unwrap();
    (addin.to_str().unwrap().to_owned(), book.to_str().unwrap().to_owned())
}

/// Native-only: a C compiler builds the add-in.
#[test]
fn a_worksheet_function_reads_excels_objects_and_changes_none() {
    let (addin, book) = addin_and_book();
    let report = dnacalc(&[
        "set", &book,
        // The cells it reads are calculated after it, or at once when it asks for them.
        "A1", "=ObjRead(\"C3\",\"Value\")", "A2", "=ObjRead(\"C3\",\"Formula\")", "A3", "=ObjSheet()", "A4", "=ObjRun(C3)",
        "A5", "=ObjWrite(\"D9\")", "A6", "=ObjRead(\"C4\",\"Formula\")", "C3", "=20+1", "C4", "7", "D9", "1",
        "--addin", &addin, "--macro-level", "unguarded", "--json",
    ]);
    let all = values(&report);
    assert_eq!(json!(all[..4]), json!([21.0, "=20+1", "Sheet1", 42.0]), "{report}");
    assert_eq!(all[4], "Application-defined or object-defined error", "a function changes nothing: {report}");
    assert_eq!((&all[5], &all[8]), (&json!("7"), &json!(1.0)), "{report}");
}

/// Native-only: a C compiler builds the add-in.
#[test]
fn a_command_runs_another_function_of_its_add_in() {
    let (addin, book) = addin_and_book();
    let report = dnacalc(&[
        "run", &book, "--macro", "ObjCommand", "B9", "--addin", &addin, "--macro-level", "unguarded", "--json",
    ]);
    assert_eq!(json!(values(&report)), json!([42.0]), "{report}");
}
