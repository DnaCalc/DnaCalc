//! GET.CELL and the other information functions of Excel's macro language, asked through the C API as an add-in asks
//! them, against Excel's answers (crates/calc-host/tests/fixtures/information/README.md; dc-9x1fr).
#![cfg(target_os = "linux")]

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod package;
#[path = "support/native_addin.rs"]
mod native_addin;

use package::d1::{part_text, replace_part};
use serde_json::Value;
use std::collections::HashSet;

const BOOK: &[u8] = include_bytes!("../../../crates/calc-host/tests/fixtures/information/info.xlsm");
const ANSWERS: &str = include_str!("../../../crates/calc-host/tests/fixtures/information/answers.tsv");
const DIFFERENT: &str = include_str!("../../../crates/calc-host/tests/fixtures/information/cells-that-differ.txt");

fn dnacalc(args: &[&str]) -> (Value, String) {
    let args: Vec<String> = args.iter().map(|own| (*own).to_owned()).collect();
    let run = move || {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        dnacalc::run(&args, &mut out, &mut err);
        let out = String::from_utf8(out).unwrap();
        (serde_json::from_str(&out).unwrap_or(Value::Null), out + &String::from_utf8(err).unwrap())
    };
    std::thread::Builder::new().stack_size(256 * 1024 * 1024).spawn(run).unwrap().join().unwrap()
}

fn same(excel: &str, own: &str) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * a.abs().max(b.abs());
    excel == own || matches!((excel.parse(), own.parse()), (Ok(a), Ok(b)) if close(a, b))
}

/// Native-only: compiles a C add-in and loads it.
#[test]
fn a_command_gets_excels_answers() {
    let sheets = ["Cells", "Settings", "Data", "Chart1", "Pivot"];
    let mut wrong = Vec::new();
    let mut asked = 0;
    for (index, sheet) in sheets.iter().enumerate().filter(|(_, name)| **name != "Data") {
        // The add-in reads its questions beside itself, and the workbook keeps its name: Excel's answers have it.
        let addin = native_addin::build_from("information_addin");
        let folder = addin.parent().unwrap();
        let front = part_text(BOOK, "xl/workbook.xml");
        let front = front.replacen("<workbookView ", &format!("<workbookView activeTab=\"{index}\" "), 1);
        let book = folder.join("info.xlsm");
        std::fs::write(&book, replace_part(BOOK, "xl/workbook.xml", front.as_bytes())).unwrap();
        let rows: Vec<Vec<&str>> =
            ANSWERS.lines().map(|line| line.split('\t').collect::<Vec<_>>()).filter(|row| row[0].starts_with(&format!("{sheet}:"))).collect();
        let questions: String = rows.iter().map(|row| row[..7].join("\t") + "\n").collect();
        std::fs::write(folder.join("questions.tsv"), questions).unwrap();
        let (_, said) = dnacalc(&[
            "run",
            book.to_str().unwrap(),
            "--macro",
            "InfoList",
            "--addin",
            addin.to_str().unwrap(),
            "--macro-level",
            "unguarded",
        ]);
        let own = std::fs::read_to_string(folder.join("answers.tsv")).unwrap_or_else(|why| panic!("{sheet}: {why}: {said}"));
        assert_eq!(own.lines().count(), rows.len(), "{sheet}: {said}");
        asked += rows.len();
        for (row, line) in rows.iter().zip(own.lines()) {
            let (name, answer) = line.split_once('\t').unwrap();
            assert_eq!(name, row[0]);
            if !same(row[7], answer) {
                wrong.push(format!("{name}: Excel {} and here {answer}", row[7]));
            }
        }
    }
    assert_eq!(asked, 5976);
    assert!(wrong.is_empty(), "{} answers differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// Native-only: compiles a C add-in and loads it.
#[test]
fn functions_in_cells_and_defined_names_get_excels_answers() {
    let addin = native_addin::build_from("information_addin");
    let book = addin.with_file_name("info.xlsm");
    std::fs::write(&book, BOOK).unwrap();
    let (report, said) =
        dnacalc(&["diff", book.to_str().unwrap(), "--addin", addin.to_str().unwrap(), "--macro-level", "unguarded", "--json"]);
    let cells = report["cells"].as_array().unwrap_or_else(|| panic!("{said}"));
    let different: HashSet<&str> = DIFFERENT.lines().collect();
    let wrong: Vec<_> = cells
        .iter()
        .filter(|cell| cell["status"] != "matched" && !different.contains(cell["cell"].as_str().unwrap()))
        .map(Value::to_string)
        .collect();
    assert!(wrong.is_empty(), "{} cells differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(cells.len() > 5000, "{}", cells.len());
}
