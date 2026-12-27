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
    let front = part_text(book, "xl/workbook.xml");
    let front = front.replacen("<workbookView ", &format!("<workbookView activeTab=\"{active}\" "), 1);
    asked_in("info.xlsm", &replace_part(book, "xl/workbook.xml", front.as_bytes()), rows)
}

/// What InfoList hears in the workbook `book` with the name `name`. A row is a question's name, a function and its operands.
fn asked_in(name: &str, book: &[u8], rows: &[Vec<&str>]) -> Vec<String> {
    // The add-in reads its questions beside itself, and the workbook keeps its name: Excel's answers have it.
    let addin = native_addin::build_from("information_addin");
    let folder = addin.parent().unwrap();
    let path = folder.join(name);
    std::fs::write(&path, book).unwrap();
    let questions: String = rows.iter().map(|row| row.join("\t") + "\n").collect();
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
        let questions: Vec<_> = rows.iter().map(|row| row[..7].to_vec()).collect();
        let own = answered(BOOK, index, &questions);
        asked += rows.len();
        for (row, answer) in rows.iter().zip(own) {
            if !same(row[7], &answer) {
                wrong.push(format!("{}: Excel {} and here {answer}", row[0], row[7]));
            }
        }
    }
    assert_eq!(asked, 5979);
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

/// A chart sheet's page is as its file says, and upright where the file says nothing, as Excel 16.0.20729 answers. Which
/// sheet is active makes no difference.
///
/// Native-only: compiles a C add-in and loads it.
#[test]
fn the_page_of_a_chart_sheet_is_the_files() {
    let part = "xl/chartsheets/sheet1.xml";
    let landscape = part_text(BOOK, part);
    let start = landscape.find("<pageSetup ").unwrap();
    let end = start + landscape[start..].find("/>").unwrap() + 2;
    let without = format!("{}{}", &landscape[..start], &landscape[end..]);
    let portrait = landscape.replacen("orientation=\"landscape\"", "orientation=\"portrait\"", 1);
    assert_ne!(landscape, portrait);
    for (text, expected) in [(landscape, "2"), (portrait, "1"), (without, "1")] {
        let book = replace_part(BOOK, part, text.as_bytes());
        for active in [0, 3] {
            let said = answered(&book, active, &[vec!["page", "188", "53", "\"Chart1\"", "", "", ""]]);
            assert_eq!(said, [expected], "sheet {active} in front");
        }
    }
}

/// The colour of the gridlines, a sheet's stored consolidation, a circular reference, and a text for GET.FORMULA while a chart
/// is active, as Excel 16.0.20729 answers them. The `link` of a consolidation is from Microsoft's reference alone.
///
/// Native-only: compiles a C add-in and loads it.
#[test]
fn items_that_the_workbook_of_the_answers_lacks() {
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
    let said = answered(&book, 1, &[row("gridlines", "187", "12"), row("areas", "188", "30"), row("function", "188", "31"), row("labels", "188", "32"), row("no chart", "106", "\"S1\"")]);
    assert_eq!(said, ["3", "array 1x1 {\"Data!$A$1:$B$2\"}", "1", "array 1x3 {TRUE,FALSE,TRUE}", "#VALUE!"]);
    let said = answered(BOOK, 3, &[row("series", "106", "\"S1\""), row("no series", "106", "\"S9\"")]);
    assert_eq!(said, ["\"\"", "\"\""]);
    let [first, second] = ["[play.xlsx]Play!R33C3", "[play.xlsx]Play!R34C4"];
    let said = asked_in("play.xlsx", COMMANDS_BOOK, &[
        vec!["one", "32864", "\"=R34C4+1\"", first],
        vec!["no circle", "188", "84"],
        vec!["other", "32864", "\"=R33C3+1\"", second],
        vec!["calculate", "32799"],
        vec!["circle", "188", "84"],
    ]);
    assert_eq!(said, ["TRUE", "#N/A", "TRUE", "TRUE", "sref R34C4:R34C4"]);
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
        vec!["converted", "241", "\"=RC[-1]+R1C1\"", "FALSE", "TRUE", "", b60],
        vec!["to R1C1", "241", "\"=A60+$A$1\"", "TRUE", "FALSE", "", b60],
        vec!["select", select, area, c61, "", "", ""],
        vec!["selection", "95", "", "", "", "", ""],
        vec!["active cell", "94", "", "", "", "", ""],
    ];
    let said = answered(BOOK, 0, &rows);
    assert_eq!(said[..5], ["TRUE", "\"=3+4\"", "\"=A60+$A$1\"", "\"=RC[-1]+R1C1\"", "TRUE"]);
    assert!(said[5].ends_with("R60C2:R62C3") && said[6].ends_with("R61C3:R61C3"), "{said:?}");
}

const COMMANDS_BOOK: &[u8] = include_bytes!("../../../crates/calc-host/tests/fixtures/information/play.xlsx");
const COMMANDS: &str = include_str!("../../../crates/calc-host/tests/fixtures/information/commands.tsv");
const COMMANDS_THAT_DIFFER: &str = include_str!("../../../crates/calc-host/tests/fixtures/information/commands-that-differ.txt");

/// The commands that an add-in gives to a key, a time and a calculation while it opens run there, and one that makes a
/// workbook goes on in that one until it closes. A command can close the workbook that it began with. Its worksheet functions read
/// the cells and the clock.
///
/// Native-only: compiles a C add-in and loads it.
#[test]
fn keys_times_and_calculations_run_an_add_ins_commands() {
    let addin = native_addin::build_from("registered_addin");
    let book = addin.with_file_name("Home.xlsx");
    std::fs::write(&book, calc_doc::blank_package()).unwrap();
    let (report, said) = dnacalc(&[
        "run", book.to_str().unwrap(), "--open", "A1", "B1", "C1", "A2", "A3", "A4", "A5", "B5", "C5", "A6",
        "--addin", addin.to_str().unwrap(), "--macro-level", "unguarded",
        "--key", "^+n", "--key", "^+m", "--key", "^+f", "--key", "^+b", "--key", "^+q",
        "--enter", "E1", "=1+1", "--enter", "E1", "=1+2", "--json",
    ]);
    let shown: Vec<_> = (0..10).map(|at| report["cells"][at]["value"]["value"].clone()).collect();
    let expected = serde_json::json!([
        "[Sheet1]Sheet1", 42.0, "[Home.xlsx]Sheet1", 2.0, true, 32.0, 2.5, 34.5, true, "[Home.xlsx]Sheet1",
    ]);
    assert_eq!(Value::from(shown), expected, "{said}");
    assert_eq!(said.matches("xlcGoalSeek").count(), 1, "{said}");
}

/// Excel's own commands (`xlc...`), each followed by questions that show what it did. All run in one workbook, one after
/// the other, as Excel was asked.
///
/// Native-only: compiles a C add-in and loads it.
#[test]
fn commands_do_what_excels_commands_do() {
    let different: HashSet<&str> = COMMANDS_THAT_DIFFER.lines().collect();
    let mut wrong = Vec::new();
    let mut seen = HashSet::new();
    for scene in ["Play:", "Names:"] {
        let rows: Vec<Vec<&str>> =
            COMMANDS.lines().filter(|line| line.starts_with(scene)).map(|line| line.split('\t').collect()).collect();
        let questions: Vec<_> = rows.iter().map(|row| row[..12].to_vec()).collect();
        for (row, answer) in rows.iter().zip(asked_in("play.xlsx", COMMANDS_BOOK, &questions)) {
            seen.insert(row[0]);
            if same(row[12], &answer) == different.contains(row[0]) {
                wrong.push(format!("{}: Excel {} and here {answer}", row[0], row[12]));
            }
        }
    }
    assert_eq!(seen.len(), 300);
    assert!(different.is_subset(&seen), "a name in the list is no question");
    assert!(wrong.is_empty(), "{} answers are not as expected:\n{}", wrong.len(), wrong.join("\n"));
}

/// dc-unq82: what the samples of Excel's SDK (Generic, Example) do and few other add-ins. Native-only: compiles a C add-in
/// and loads it.
#[test]
fn a_command_does_what_the_samples_of_the_sdk_do() {
    let addin = native_addin::build_from("sdk_idioms_addin");
    let book = addin.with_file_name("info.xlsm");
    let front = part_text(BOOK, "xl/workbook.xml").replacen("<workbookView ", "<workbookView activeTab=\"2\" ", 1);
    std::fs::write(&book, replace_part(BOOK, "xl/workbook.xml", front.as_bytes())).unwrap();
    let cells = ["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8", "B9", "B10", "B11", "B12", "D1", "B50"].map(|cell| format!("Data!{cell}"));
    let (book, addin) = (book.to_str().unwrap(), addin.to_str().unwrap());
    let (_, said) = dnacalc(&["set", book, "Data!A1", "Test Text", "--out", book]);
    let (_, more_said) = dnacalc(&["set", book, "Data!D1", "=Nowhere()", "--addin", addin, "--macro-level", "unguarded", "--out", book]);
    let said = said + &more_said;
    let mut args = vec!["run", book, "--macro", "idioms", "--addin", addin, "--macro-level", "unguarded", "--json"];
    args.extend(cells.iter().map(String::as_str));
    let (report, more) = dnacalc(&args);
    let got: Vec<_> = report["cells"].as_array().unwrap_or_else(|| panic!("{said}{more}")).iter().map(|cell| cell["value"]["value"].clone()).collect();
    // SET.NAME's status, the name's second item, a reference (8), what the cell holds, no refusal of it by ALERT, XOR, and the menu's entry.
    // Then what Excel 16.0.20729 answers to calls that lead nowhere: SELECT and xlUDF of an error, a name in a book that is not
    // open, a toolbar, the scroll bars, and a formula whose function writes a cell and returns an error Excel does not have.
    let want = serde_json::json!([0.0, "Fry", 8.0, "Test Text", 0.0, false, 1.0, 32.0, 8.0, "Ref", "Value", 0.0, "Num", null]);
    assert_eq!(Value::Array(got), want, "{more}");
}

/// dc-17spk.18: a command of an add-in for Excel 2003 names cells without their sheet, which is the active one. Native-only:
/// compiles a C add-in and loads it.
#[test]
fn a_command_for_excel_2003_writes_and_selects_cells_of_the_active_sheet() {
    let addin = native_addin::build_from("excel4_command_addin");
    let book = addin.with_file_name("old.xlsm");
    std::fs::write(&book, BOOK).unwrap();
    let (book, addin) = (book.to_str().unwrap(), addin.to_str().unwrap());
    let (report, said) = dnacalc(&["run", book, "--macro", "Old", "--addin", addin, "--macro-level", "unguarded", "--json", "B1", "B2", "B3"]);
    let cells = report["cells"].as_array().unwrap_or_else(|| panic!("{said}"));
    let got: Vec<_> = cells.iter().map(|cell| cell["value"]["value"].clone()).collect();
    assert_eq!(Value::Array(got), serde_json::json!(["caf\u{e9}", 2.0, 7.0]), "{said}");
}
