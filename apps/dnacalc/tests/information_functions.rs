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

/// What the add-in's command InfoList hears for each question while the sheet at place `active` is active.
fn answered(book: &[u8], active: usize, rows: &[Vec<&str>]) -> Vec<String> {
    // The add-in reads its questions beside itself, and the workbook keeps its name: Excel's answers have it.
    let addin = native_addin::build_from("information_addin");
    let folder = addin.parent().unwrap();
    let front = part_text(book, "xl/workbook.xml");
    let front = front.replacen("<workbookView ", &format!("<workbookView activeTab=\"{active}\" "), 1);
    let path = folder.join("info.xlsm");
    std::fs::write(&path, replace_part(book, "xl/workbook.xml", front.as_bytes())).unwrap();
    let questions: String = rows.iter().map(|row| row[..7].join("\t") + "\n").collect();
    std::fs::write(folder.join("questions.tsv"), questions).unwrap();
    let (_, said) = dnacalc(&[
        "run",
        path.to_str().unwrap(),
        "--macro",
        "InfoList",
        "--addin",
        addin.to_str().unwrap(),
        "--macro-level",
        "unguarded",
    ]);
    let own = std::fs::read_to_string(folder.join("answers.tsv")).unwrap_or_else(|why| panic!("{why}: {said}"));
    let own: Vec<_> = own.lines().map(|line| line.split_once('\t').unwrap()).collect();
    assert_eq!(own.iter().map(|(name, _)| *name).collect::<Vec<_>>(), rows.iter().map(|row| row[0]).collect::<Vec<_>>(), "{said}");
    own.into_iter().map(|(_, answer)| answer.to_owned()).collect()
}

/// Native-only: compiles a C add-in and loads it.
#[test]
fn a_command_gets_excels_answers() {
    let sheets = ["Cells", "Settings", "Data", "Chart1", "Pivot"];
    let mut wrong = Vec::new();
    let mut asked = 0;
    for (index, sheet) in sheets.iter().enumerate().filter(|(_, name)| **name != "Data") {
        let rows: Vec<Vec<&str>> =
            ANSWERS.lines().map(|line| line.split('\t').collect::<Vec<_>>()).filter(|row| row[0].starts_with(&format!("{sheet}:"))).collect();
        let own = answered(BOOK, index, &rows);
        asked += rows.len();
        for (row, answer) in rows.iter().zip(own) {
            if !same(row[7], &answer) {
                wrong.push(format!("{}: Excel {} and here {answer}", row[0], row[7]));
            }
        }
    }
    assert_eq!(asked, 5980);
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

/// What only Microsoft's Excel 4.0 Macro Reference says, and no answer of Excel's shows yet: the colour of the gridlines, a
/// sheet's stored consolidation, and the formula of a series of the active chart.
///
/// Native-only: compiles a C add-in and loads it.
#[test]
fn what_the_macro_reference_alone_says() {
    let settings = part_text(BOOK, "xl/worksheets/sheet2.xml");
    let colored = settings.replacen("<sheetView ", "<sheetView defaultGridColor=\"0\" colorId=\"10\" ", 1);
    let consolidated = colored.replacen(
        "<dataConsolidate/>",
        "<dataConsolidate function=\"average\" topLabels=\"1\" link=\"1\"><dataRefs count=\"1\"><dataRef ref=\"A1:B2\" sheet=\"Data\"/></dataRefs></dataConsolidate>",
        1,
    );
    assert_ne!(colored, consolidated);
    let book = replace_part(BOOK, "xl/worksheets/sheet2.xml", consolidated.as_bytes());
    let row = |name: &'static str, function: &'static str, operand: &'static str| vec![name, function, operand, "", "", "", ""];
    let said = answered(&book, 1, &[row("gridlines", "187", "12"), row("function", "188", "31"), row("labels", "188", "32"), row("no chart", "106", "\"S1\"")]);
    assert_eq!(said, ["3", "1", "array 1x3 {TRUE,FALSE,TRUE}", "#VALUE!"]);
    let said = answered(BOOK, 3, &[row("series", "106", "\"S1\""), row("no series", "106", "\"S9\"")]);
    assert_eq!(said, ["\"=SERIES(Data!R1C3,,Data!R2C3:R6C3,1)\"", "#VALUE!"]);
}

/// Native-only: compiles a C add-in and loads it.
#[test]
fn a_command_takes_references_to_cells() {
    let cells = "[info.xlsm]Cells!";
    let [b60, c61, area] = &["R60C2", "R61C3", "R60C2:R62C3"].map(|own| format!("{cells}{own}"));
    let (formula, select) = ("32864", "32877");
    let rows = [
        vec!["enter", formula, "\"=3+4\"", b60, "", "", ""],
        vec!["entered", "185", "6", b60, "", "", ""],
        vec!["select", select, area, c61, "", "", ""],
        vec!["selection", "95", "", "", "", "", ""],
        vec!["active cell", "94", "", "", "", "", ""],
    ];
    let said = answered(BOOK, 0, &rows);
    assert_eq!(said[..3], ["TRUE", "\"=3+4\"", "TRUE"]);
    assert!(said[3].ends_with("R60C2:R62C3") && said[4].ends_with("R61C3:R61C3"), "{said:?}");
}
