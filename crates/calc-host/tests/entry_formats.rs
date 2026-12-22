//! The number format a cell takes for what is entered into it, against Excel 16.0.20625's recorded answers:
//! docs/research/ww35-2026-12-05/typed-entry.tsv and docs/research/entry-formats-2026-12-22 (dc-lsljd, dc-ye8dd).

#![allow(non_snake_case)]

use calc_host::value::{CalcValue, CellKey, GridArea, SheetId};
use calc_host::{
    CalcMode, CellInput, FormatPatch, FormatProfile, FormulaForm, HostOptions, HostSession, MemorySource, OpenPolicy,
    SkinIntent, blank_package,
};
use std::sync::Arc;

const TYPED: &str = include_str!("../../../docs/research/ww35-2026-12-05/typed-entry.tsv");
const LITERALS: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/literals.tsv");
const EXISTING: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/existing.tsv");
const EXISTING2: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/existing2.tsv");
const FORMULAS: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/formulas.tsv");
const FORMULAS2: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/formulas2.tsv");

/// A workbook in the South African region of the recording PC, late on 22 December 2026.
fn book(group: &str) -> HostSession {
    let locale = FormatProfile::for_culture("en-ZA").and_then(|profile| profile.with_separators(".", group));
    let options = HostOptions { locale, time_leading_zero: true, ..HostOptions::default() };
    let source = Arc::new(MemorySource::new(blank_package()));
    let mut book = HostSession::open(source, &OpenPolicy::default(), options).expect("it opens");
    book.set_clock(Some(46_378.75));
    assert!(book.dispatch(SkinIntent::SetCalcMode(CalcMode::Manual)).accepted());
    book
}

fn rows(table: &str) -> Vec<Vec<&str>> {
    table.trim_start_matches('\u{feff}').lines().skip(1).map(|line| line.split('\t').collect()).collect()
}

fn sheet(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}

fn put(book: &mut HostSession, at: CellKey, text: &str, regional: bool, form: FormulaForm) -> Result<(), String> {
    let entries = vec![(GridArea::cell(at), text.to_owned())];
    let receipt = book.dispatch(SkinIntent::EnterEntries { entries, form, regional });
    receipt.error.map_or(Ok(()), |error| Err(format!("{error:?}")))
}

fn enter(book: &mut HostSession, at: CellKey, text: &str) {
    put(book, at, text, false, FormulaForm::Legacy).unwrap_or_else(|error| panic!("{text}: {error}"));
}

fn set_format(book: &mut HostSession, at: CellKey, code: &str) {
    let patch = FormatPatch { number_format: Some(code.to_owned()), ..FormatPatch::default() };
    let edits = calc_host::prepare_format_cells(book.host(), &[GridArea::cell(at)], &patch, &calc_host::RangeEdges::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted(), "{code}");
}

/// A recorded NumberFormat in the spelling of a file: the first recording had a space between thousands.
fn recorded(code: &str) -> String {
    code.replace("# ##0", "#,##0").replace("#\" \"?/?", "# ?/?")
}

fn format_of(book: &HostSession, at: CellKey) -> String {
    book.host().number_format(at).expect("a known format").replace("AM/PM", "am/pm")
}

/// What differs from the recorded row: `[format, type, value, text]`.
fn compare(book: &HostSession, at: CellKey, row: &[&str]) -> Option<String> {
    let format = format_of(book, at);
    if format != recorded(row[0]) {
        return Some(format!("format {format}, Excel {}", row[0]));
    }
    let value = match book.host().model().cell(at) {
        Some(CellInput::Number(number)) => {
            let excel: f64 = if row[1] == "Double" { row[2].parse().unwrap() } else { f64::NAN };
            if (number.get() - excel).abs() > 1e-12 * excel.abs().max(1.0) || excel.is_nan() {
                return Some(format!("value {}, Excel {} {}", number.get(), row[1], row[2]));
            }
            CalcValue::number(number.get())
        }
        Some(CellInput::Text(text)) => {
            let text = text.text().to_string_lossy();
            return (row[1] != "String" || text != row[2]).then(|| format!("text {text}, Excel {} {}", row[1], row[2]));
        }
        _ => return None,
    };
    // Narrow columns hid some of Excel's texts, and shortened General numbers.
    if row[3].starts_with('#') || format == "General" {
        return None;
    }
    let environment = book.host().entry_environment();
    let shown = calc_func::cell_text(
        environment.profile.as_ref().unwrap(), environment.date_system, &value, book.host().number_format(at).unwrap(),
    );
    (shown.as_deref() != Ok(row[3])).then(|| format!("shows {shown:?}, Excel {:?}", row[3]))
}

#[test]
fn dc_lsljd__typed_texts_take_excels_format() {
    let mut differences = Vec::new();
    let mut compared = 0;
    for (table, group) in [(TYPED, " "), (LITERALS, ",")] {
        let mut book = book(group);
        let sheet = sheet(&book);
        for (index, row) in rows(table).into_iter().enumerate() {
            let at = CellKey::new(sheet, index as u32 + 1, 1).unwrap();
            // Arabic digits bring a format of their own, which is not modelled.
            if row[1].chars().any(|c| ('٠'..='٩').contains(&c)) {
                continue;
            }
            compared += 1;
            let difference = match put(&mut book, at, row[1], row[0] == "FormulaLocal", FormulaForm::Legacy) {
                Ok(()) => compare(&book, at, &row[2..]),
                Err(error) => Some(error),
            };
            differences.extend(difference.map(|difference| format!("{} {:?}: {difference}", row[0], row[1])));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(compared, 630);
}

/// The formats job.ps1 set as text were custom ones in its region; a custom format of the same kind stands in.
fn start_format(code: &str) -> String {
    match code {
        "m/d/yyyy" | "h:mm" | "d-mmm" | "d-mmm-yy" | "m/d/yyyy h:mm" => format!("{code};@"),
        _ => code.to_owned(),
    }
}

/// The columns of job2.ps1's sheet In, which take their formats from typed texts.
const KINDS: [(u32, &str); 19] = [
    (1, "1/3/2020"), (2, "1/3/2020 1:30"), (3, "1:30"), (4, "1 PM"), (5, "$1.5"), (6, "$5"), (7, "5%"), (8, "1 1/2"),
    (9, "3 Jan 2020"), (10, "3-Jan"), (11, "Jan 2020"), (12, "1:30:45"), (13, "1:30.5"), (14, "1,234"),
    (15, "1,234.5"), (16, "25:00"), (17, "5"), (18, "1.5%"), (19, "1e3"),
];

/// The first round's sheet In: a format for each cell of column A, over one value.
fn first_inputs(book: &mut HostSession, sheet: SheetId) {
    let formats = [
        "m/d/yyyy", "h:mm", "m/d/yyyy h:mm", "0%", "0.00%", "$#,##0.00", "#,##0.00", "0.00E+00", "0.000", "@",
        "d-mmm-yy", "[h]:mm:ss", "#,##0", "\"x\"0",
    ];
    for (row, code) in (1..).zip(formats) {
        let at = CellKey::new(sheet, row, 1).unwrap();
        enter(book, at, "43833.25");
        set_format(book, at, &start_format(code));
    }
    enter(book, CellKey::new(sheet, 1, 3).unwrap(), "=A1");
    set_format(book, CellKey::new(sheet, 1, 4).unwrap(), "m/d/yyyy;@");
}

fn second_inputs(book: &mut HostSession, sheet: SheetId) {
    for row in 1..=3 {
        for (column, text) in KINDS {
            enter(book, CellKey::new(sheet, row, column).unwrap(), text);
        }
        for (column, code, text) in [(20, "0", "5"), (21, "0.00", "5"), (22, "@", "x")] {
            let at = CellKey::new(sheet, row, column).unwrap();
            set_format(book, at, code);
            enter(book, at, text);
        }
    }
    enter(book, CellKey::new(sheet, 1, 23).unwrap(), "=A1");
    let empty = CellKey::new(sheet, 1, 24).unwrap();
    enter(book, empty, "1/3/2020");
    enter(book, empty, "");
}

#[test]
fn dc_lsljd__an_entry_over_a_format_keeps_or_changes_it_as_excel_does() {
    let mut differences = Vec::new();
    let mut compared = 0;
    for (table, inputs) in [(EXISTING, first_inputs as fn(&mut HostSession, SheetId)), (EXISTING2, second_inputs)] {
        let mut book = book(",");
        let sheet = sheet(&book);
        inputs(&mut book, sheet);
        for (index, row) in rows(table).into_iter().enumerate() {
            let at = CellKey::new(sheet, index as u32 + 1, 40).unwrap();
            let expected = if row[0] == "entered" {
                enter(&mut book, at, &row[1].replace("In!", ""));
                row[3].to_owned()
            } else {
                let start = start_format(row[1]);
                set_format(&mut book, at, &start);
                if row[3] == row[1] { start } else { row[3].to_owned() }
            };
            compared += 1;
            // A reference is text in a text cell, and is compared as it was typed.
            let text = if row[1] == "@" { row[2].to_owned() } else { row[2].replace("In!", "") };
            let difference = match put(&mut book, at, &text, false, FormulaForm::Legacy) {
                Ok(()) => {
                    let mut answer = row[3..].to_vec();
                    answer[0] = &expected;
                    if expected.ends_with(";@") {
                        answer[3] = "#";
                    }
                    compare(&book, at, &answer)
                }
                Err(error) => Some(error),
            };
            differences.extend(difference.map(|difference| format!("{} {:?} over {:?}: {difference}", row[0], row[2], row[1])));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(compared, 366 + 560);
}

#[test]
fn dc_lsljd__formulas_take_the_format_of_what_they_call_and_read() {
    let mut differences = Vec::new();
    let mut compared = 0;
    for (table, inputs) in [(FORMULAS, first_inputs as fn(&mut HostSession, SheetId)), (FORMULAS2, second_inputs)] {
        let mut book = book(",");
        let sheet = sheet(&book);
        inputs(&mut book, sheet);
        for (index, row) in rows(table).into_iter().enumerate() {
            // A recorded entry of Formula2 also has the cell below it, which keeps its format.
            if row[0] == "Formula2 below" {
                continue;
            }
            let at = CellKey::new(sheet, index as u32 + 1, 40).unwrap();
            let form = if row[0] == "Formula2" { FormulaForm::Dynamic } else { FormulaForm::Legacy };
            compared += 1;
            let difference = match put(&mut book, at, &row[1].replace("In!", "Sheet1!"), false, form) {
                Ok(()) => compare(&book, at, &row[2..]),
                Err(error) => Some(error),
            };
            differences.extend(difference.map(|difference| format!("{} {:?}: {difference}", row[0], row[1])));
        }
    }
    // Column N is taken for the function N when the formula is stored (dc-rypkt).
    let known = ["Formula \"=SUM(In!N:N)\": format General, Excel #,##0"];
    assert_eq!(differences, known, "of {compared}");
    assert_eq!(compared, 1839);
}
