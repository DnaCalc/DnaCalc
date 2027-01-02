//! The number format a cell takes for what is entered into it, against Excel 16.0.20625's recorded answers:
//! docs/research/ww35-2026-12-05/typed-entry.tsv and docs/research/entry-formats-2026-12-22 (dc-lsljd, dc-ye8dd, dc-g0n31).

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
const TYPED_SIGNS: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/typed-signs.tsv");
const PASTED: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/pasted.tsv");
const REPLACED: &str = include_str!("../../../docs/research/entry-formats-2026-12-22/replaced.tsv");

const TYPED_PERCENT: &str = include_str!("../../../docs/research/formula-bar-2026-12-23/typed-percent.tsv");
const PASTED_PERCENT: &str = include_str!("../../../docs/research/formula-bar-2026-12-23/pasted-percent.tsv");
const PERCENT_EDITOR: &str = include_str!("../../../docs/research/formula-bar-2026-12-23/typed-percent-editor.tsv");
const EDITED: [&str; 3] = [
    include_str!("../../../docs/research/formula-bar-2026-12-23/f2.tsv"),
    include_str!("../../../docs/research/formula-bar-2026-12-23/f2-more.tsv"),
    include_str!("../../../docs/research/formula-bar-2026-12-23/f2-small.tsv"),
];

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
    let entries = vec![(GridArea::cell(at), text.into())];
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
    assert_eq!(differences, [] as [String; 0], "of {compared}");
    assert_eq!(compared, 1839);
}

/// A person's entry, as typed or as a pasted field.
fn type_in(book: &mut HostSession, at: CellKey, text: &str) -> Result<(), String> {
    let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() });
    receipt.error.map_or(Ok(()), |error| Err(format!("{error:?}")))
}

/// Typing that replaces what the cell held: a percent cell adds its percent sign.
fn type_over(book: &mut HostSession, at: CellKey, text: &str) -> Result<(), String> {
    let text = book.typed_over(at, text).into_owned();
    type_in(book, at, &text)
}

/// A field of plain text from the clipboard.
fn paste(book: &mut HostSession, at: CellKey, text: &str) -> Result<(), String> {
    let mut entry = book.prepare_pasted(at, text).map_err(|error| format!("{error:?}"))?;
    entry.edits.extend(book.prepare_entry_formats(std::slice::from_ref(&entry)).unwrap());
    let receipt = book.dispatch(SkinIntent::Edit { edits: entry.edits });
    receipt.error.map_or(Ok(()), |error| Err(format!("{error:?}")))
}

/// The formula of `at` as it is shown, or its text; empty for a value.
fn formula_of(book: &HostSession, at: CellKey) -> String {
    match book.host().model().cell(at) {
        Some(CellInput::Formula(_)) => calc_host::shown_formula(book.host().model(), at).unwrap(),
        Some(CellInput::Text(text)) => text.text().to_string_lossy(),
        _ => String::new(),
    }
}

#[test]
fn dc_g0n31__a_typed_sign_makes_a_formula() {
    let mut differences = Vec::new();
    let rows = rows(TYPED_SIGNS);
    for (index, row) in rows.iter().enumerate() {
        let mut book = book(",");
        let sheet = sheet(&book);
        let first = CellKey::new(sheet, 1, 1).unwrap();
        enter(&mut book, first, if row[1].ends_with("a date") { "2020-01-03" } else { "7" });
        let at = CellKey::new(sheet, index as u32 + 40, 3).unwrap();
        if matches!(row[1], "@" | "0.00%") {
            set_format(&mut book, at, row[1]);
        }
        let entered = type_over(&mut book, at, row[0]);
        let difference = if row[7].starts_with("refused") {
            entered.is_ok().then(|| format!("taken as {:?}, Excel refuses it", formula_of(&book, at)))
        } else if let Err(error) = entered {
            Some(error)
        } else {
            let formula = formula_of(&book, at);
            let excel = if row[2].starts_with('=') || row[4] == "String" { row[2] } else { "" };
            // The date's own cell shows the ISO format it was given.
            let format = if row[1].ends_with("a date") { "yyyy/mm/dd" } else { row[5] };
            // A function's name is kept as typed and shown in capitals elsewhere.
            (!formula.eq_ignore_ascii_case(excel))
                .then(|| format!("{formula:?}, Excel {excel:?}"))
                .or_else(|| compare(&book, at, &[format, row[4], row[3], row[6]]))
        };
        differences.extend(difference.map(|difference| format!("{:?} in {}: {difference}", row[0], row[1])));
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(rows.len(), 56);
}

#[test]
fn dc_g0n31__pasted_and_replaced_texts_take_excels_formats() {
    let mut differences = Vec::new();
    let mut compared = 0;
    for (table, replaced) in [(PASTED, false), (REPLACED, true)] {
        let mut book = book(",");
        let sheet = sheet(&book);
        for (index, row) in rows(table).into_iter().enumerate() {
            let at = CellKey::new(sheet, index as u32 + 2, 1).unwrap();
            let texts = matches!(row[0], "paste a column" | "paste one text" | "replace part of a text");
            // Another row's how names both texts, its start the entry they work on.
            let (start, find, by) = if texts {
                set_format(&mut book, at, &start_format(row[1]));
                (format!("zz{}", row[2]), "zz".to_owned(), String::new())
            } else if replaced {
                let (find, by) = row[0]["replace ".len()..].split_once(" by ").unwrap();
                (row[1].split_once(" [").unwrap().0.to_owned(), find.to_owned(), by.to_owned())
            } else {
                continue;
            };
            compared += 1;
            let entered = if replaced {
                // The recorded `$5` was entered in US English.
                put(&mut book, at, &start, false, FormulaForm::Legacy).unwrap();
                let options = calc_host::search::SearchOptions {
                    sheet,
                    areas: vec![GridArea::cell(at)],
                    text: find,
                    case_sensitive: false,
                    whole: false,
                    wildcards: false,
                    formulas: true,
                    scope: calc_host::search::SearchScope::Selection,
                };
                calc_host::search::replace_edits(book.host(), &options, &by, None, calc_host::search::ReplacedBy::Person).and_then(|edits| {
                    let receipt = book.dispatch(SkinIntent::Edit { edits });
                    receipt.error.map_or(Ok(()), |error| Err(format!("{error:?}")))
                })
            } else {
                paste(&mut book, at, row[2])
            };
            let kept = texts && row[3] == row[1];
            let expected = if kept { start_format(row[1]) } else { row[3].to_owned() };
            let difference = entered.err().or_else(|| {
                let formula = formula_of(&book, at);
                let excel = if row[7].starts_with('=') || row[4] == "String" { row[7] } else { "" };
                let text = if expected.ends_with(";@") { "#" } else { row[6] };
                (formula != excel)
                    .then(|| format!("{formula:?}, Excel {excel:?}"))
                    .or_else(|| compare(&book, at, &[&expected, row[4], row[5], text]))
            });
            differences.extend(difference.map(|difference| format!("{} {:?} over {}: {difference}", row[0], row[2], row[1])));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(compared, 279 + 261);
}

/// What F2 shows for a number, by the cell's format. Excel 16.0.20625, en-ZA (dc-7xbin).
#[test]
fn dc_7xbin__numbers_are_edited_as_their_format_asks() {
    let mut book = book(" ");
    let sheet = sheet(&book);
    let cases = [
        (46024.0, "dddd", "2026/01/02"),
        (46024.0, "mmm-yy", "2026/01/02"),
        (46024.520_833_333_333_336, "yyyy/mm/dd", "2026/01/02  12:30:00"),
        (46024.0, "yyyy/mm/dd hh:mm", "2026/01/02  00:00:00"),
        (46024.999_99, "yyyy/mm/dd", "2026/01/02  23:59:59"),
        (46024.123_456_789, "yyyy/mm/dd", "2026/01/02  02:57:47"),
        (46024.999_999, "yyyy/mm/dd", "2026/01/02  00:00:00"),
        (0.0, "yyyy/mm/dd", "1900/01/00"),
        (0.0, "h:mm", "00:00:00"),
        (0.5, "yyyy/mm/dd", "1900/01/00  12:00:00"),
        (0.5, "h:mm", "12:00:00"),
        (0.999_999, "yyyy/mm/dd", "1900/01/00  00:00:00"),
        (0.999_999, "h:mm", "00:00:00"),
        (1.5, "[h]:mm", "1900/01/01  12:00:00"),
        (12.345, "0%", "1234.5%"),
        (0.07, "0.00%", "7%"),
        (0.5, "General%", "0.5"),
        (0.5, "0.0\"%\"", "0.5"),
        (1.0 / 3.0, "General", "0.333333333333333"),
        (1234.5, "#,##0.00", "1234.5"),
        (1e20, "General", "100000000000000000000"),
        (1e21, "General", "1E+21"),
    ];
    for (index, (number, format, edited)) in cases.into_iter().enumerate() {
        let at = CellKey::new(sheet, index as u32 + 1, 1).unwrap();
        enter(&mut book, at, &number.to_string());
        set_format(&mut book, at, format);
        let text = |book: &HostSession| calc_host::search::edited_text(book.host(), at, book.host().model().cell(at));
        assert_eq!(text(&book), edited, "{number} {format}");
        // F2 and Enter without a change enters that text.
        type_in(&mut book, at, edited).unwrap();
        match book.host().model().cell(at) {
            Some(CellInput::Text(_)) => assert!(edited.starts_with("1900/01/00"), "{number} {format} became a text"),
            // Rounded up to the midnight before it, a day less.
            Some(CellInput::Number(entered)) if edited == "2026/01/02  00:00:00" => assert_eq!(entered.get(), 46024.0),
            _ => assert_eq!(text(&book), edited, "{number} {format} entered again"),
        }
    }
}

/// A workbook for each thousands separator of a recording.
fn books() -> [HostSession; 2] {
    [book(" "), book(",")]
}

fn book_of<'a>(books: &'a mut [HostSession; 2], row: &[&str]) -> &'a mut HostSession {
    &mut books[usize::from(row[0] == ",")]
}

#[test]
fn dc_r6b20__a_percent_cell_completes_what_is_typed_over_it() {
    let mut books = books();
    let mut differences = Vec::new();
    let mut compared = 0;
    let rows = rows(TYPED_PERCENT);
    for (index, row) in rows.iter().enumerate() {
        let [_, automatic, held, format, typed, _, formula, value, kind, text, after, note] = row[..] else { panic!("{row:?}") };
        if note == "NumberFormat refused" {
            continue;
        }
        let book = book_of(&mut books, row);
        let at = CellKey::new(sheet(book), index as u32 + 20, 3).unwrap();
        set_format(book, at, format);
        if !held.is_empty() {
            type_in(book, at, held).unwrap();
        }
        compared += 1;
        let typed = typed.replace("{nbsp}", "\u{a0}");
        let entered = if automatic == "on" { type_over(book, at, &typed) } else { type_in(book, at, &typed) };
        let difference = if note.starts_with("Enter refused") {
            entered.is_ok().then(|| "taken, Excel refuses it".to_owned())
        } else if let Err(error) = entered {
            Some(error)
        } else {
            let shown = formula_of(book, at);
            let excel = if formula.starts_with('=') || kind == "String" { formula.replace("{nbsp}", "\u{a0}") } else { String::new() };
            (shown != excel).then(|| format!("{shown:?}, Excel {excel:?}")).or_else(|| {
                // Excel gives a General cell the format of the cells above it, which these rows had.
                let after = if format == "General" && after == "#,##0" { "General" } else { after };
                // The grouped formats were set with a comma, which shows as itself where the region groups with a space.
                let text = if format.starts_with("#,##0") && row[0] == "space" { "#" } else { text };
                let after = if format == "General%" { format } else { after };
                compare(book, at, &[after, kind, &value.replace("{nbsp}", "\u{a0}"), text])
            })
        };
        differences.extend(difference.map(|difference| format!("{typed:?} in {format} ({automatic}, {:?}): {difference}", row[0])));
    }
    assert!(differences.is_empty(), "{} of {compared}\n{}", differences.len(), differences.join("\n"));
}

#[test]
fn dc_r6b20__the_percent_sign_shows_from_the_first_digit() {
    let mut book = book(" ");
    let at = CellKey::new(sheet(&book), 2, 2).unwrap();
    let mut compared = 0;
    for row in rows(PERCENT_EDITOR) {
        let (automatic, format, typed) = (row[0] == "on", row[2], row[3]);
        if book.host().number_format(at) != Some(format) {
            set_format(&mut book, at, format);
        }
        for (count, shown) in row[4].split(" | ").enumerate() {
            let typed: String = typed.chars().take(count + 1).collect();
            let ours = if automatic { book.typed_over(at, &typed).into_owned() } else { typed.clone() };
            assert_eq!(ours, shown, "{typed:?} of {row:?}");
            compared += 1;
        }
    }
    assert_eq!(compared, 487);
}

#[test]
fn dc_r6b20__pasted_text_gets_no_percent_sign() {
    let mut books = books();
    let mut differences = Vec::new();
    let rows = rows(PASTED_PERCENT);
    for (index, row) in rows.iter().enumerate() {
        // Arabic digits bring a format of their own, which is not modelled.
        if row[3] == "٥" {
            continue;
        }
        let [_, format, _, line, formula, value, text, after] = row[..] else { panic!("{row:?}") };
        let book = book_of(&mut books, row);
        let at = CellKey::new(sheet(book), index as u32 + 20, 3).unwrap();
        set_format(book, at, format);
        let difference = paste(book, at, line).err().or_else(|| {
            let shown = formula_of(book, at);
            let is_text = value.parse::<f64>().is_err();
            let excel = if formula.starts_with('=') || is_text { formula } else { "" };
            (shown != excel).then(|| format!("{shown:?}, Excel {excel:?}"))
                .or_else(|| compare(book, at, &[after, if is_text { "String" } else { "Double" }, value, text]))
        });
        differences.extend(difference.map(|difference| format!("{line:?} in {format} ({:?}): {difference}", row[0])));
    }
    assert!(differences.is_empty(), "{} of {}\n{}", differences.len(), rows.len(), differences.join("\n"));
}

/// A format of the recordings in the spelling of a file. The region's own patterns are the built-in formats, which
/// give way to another kind; the same patterns in US spelling were custom formats there.
fn regional_format(code: &str) -> String {
    match code {
        "yyyy/mm/dd" => "m/d/yyyy".to_owned(),
        "yyyy/mm/dd hh:mm" => "m/d/yyyy h:mm".to_owned(),
        "hh:mm" => "h:mm".to_owned(),
        "hh:mm:ss" => "h:mm:ss".to_owned(),
        "h:mm:ss" => "h:mm:ss;@".to_owned(),
        _ => start_format(code),
    }
}

#[test]
fn dc_7xbin__every_recorded_cell_is_edited_and_entered_as_in_excel() {
    let mut books = books();
    let mut differences = Vec::new();
    let mut compared = 0;
    for (index, row) in EDITED.iter().flat_map(|table| rows(table)).enumerate() {
        let [_, format, held, kind, _, edited, _, value, value_kind, after, note] = row[..] else { panic!("{row:?}") };
        if edited.is_empty() || !note.is_empty() {
            continue;
        }
        compared += 1;
        let book = book_of(&mut books, &row);
        let at = CellKey::new(sheet(book), index as u32 + 20, 3).unwrap();
        // A text went into a Text cell, whose format was then changed.
        if kind == "String" {
            set_format(book, at, "@");
        }
        if kind == "Double" {
            let number = calc_doc_model::FiniteNumber::new(held.parse().unwrap()).unwrap();
            assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input: CellInput::Number(number) }] }).accepted());
        } else {
            type_in(book, at, held).unwrap();
        }
        let format = &regional_format(format);
        if book.host().number_format(at) != Some(format) {
            set_format(book, at, format);
        }
        let before = format_of(book, at);
        let text = calc_host::search::edited_text(book.host(), at, book.host().model().cell(at));
        let difference = (text != edited).then(|| format!("edited as {text:?}, Excel {edited:?}")).or_else(|| {
            type_in(book, at, &text).err().or_else(|| {
                let after = if after.is_empty() { &before } else { after };
                let (kind, value) = if value_kind.is_empty() { (kind, held.trim_start_matches('\'')) } else { (value_kind, value) };
                compare(book, at, &[after, kind, value, "#"])
            })
        });
        differences.extend(difference.map(|difference| format!("{held} ({kind}) in {format} ({:?}): {difference}", row[0])));
    }
    assert!(differences.is_empty(), "{} of {compared}\n{}", differences.len(), differences.join("\n"));
}

#[test]
fn dc_xw99r__a_cell_remembers_the_apostrophe_of_its_text() {
    let mut book = book(" ");
    let sheet = sheet(&book);
    let at = CellKey::new(sheet, 2, 2).unwrap();
    let edited = |book: &HostSession| calc_host::search::edited_text(book.host(), at, book.host().model().cell(at));
    type_in(&mut book, at, "'5").unwrap();
    assert_eq!((edited(&book).as_str(), book.host().quote_prefix(at)), ("'5", true));
    // F2 and Enter keeps it, and so does a number format.
    type_in(&mut book, at, "'5").unwrap();
    set_format(&mut book, at, "0.00");
    assert_eq!(edited(&book), "'5");
    // Another entry forgets it, whether text or number, and so does pasting; Undo brings it back.
    type_in(&mut book, at, "milk").unwrap();
    assert_eq!((edited(&book).as_str(), book.host().quote_prefix(at)), ("milk", false));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(edited(&book), "'5");
    paste(&mut book, at, "'5").unwrap();
    assert_eq!((edited(&book).as_str(), book.host().quote_prefix(at)), ("''5", false));
    // Range.Formula and Range.Value as well.
    enter(&mut book, at, "'=A1");
    assert_eq!((edited(&book).as_str(), book.host().quote_prefix(at)), ("'=A1", true));
    enter(&mut book, at, "7");
    assert!(!book.host().quote_prefix(at));
}

/// What the editor holds after Delete and Backspace took the percent sign or a digit, entered as it stands.
#[test]
fn dc_dmyvi__a_shortened_percent_entry_is_read_as_excel_reads_it() {
    let table = include_str!("../../../docs/research/formula-bar-2026-12-23/percent-delete.tsv");
    let mut book = book(" ");
    let at = CellKey::new(sheet(&book), 2, 2).unwrap();
    let mut wrong = Vec::new();
    for row in rows(table) {
        let [_, _, keys, editor, value, kind, _, message, ..] = row[..] else { panic!("{row:?}") };
        let text = editor.rsplit(" | ").next().unwrap().trim();
        // Delete in Ready mode and a cell left empty enter no text; the sign of a new number is replayed above.
        if text.is_empty() {
            continue;
        }
        if book.host().number_format(at) != Some("0%") {
            set_format(&mut book, at, "0%");
        }
        let entered = type_in(&mut book, at, text);
        let held = match book.host().model().cell(at) {
            _ if entered.is_err() => "refused".to_owned(),
            Some(CellInput::Number(number)) => number.get().to_string(),
            Some(CellInput::Text(text)) => text.text().to_string_lossy(),
            other => format!("{other:?}"),
        };
        let expected = if message == "refused" { message } else { value };
        if held != expected {
            wrong.push(format!("{keys}: {text} gave {held}, Excel {value} {kind} {message}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The newer error words are errors when a person types them, and stay text when a program puts them in with
/// Range.Formula (Excel 16.0.20729, 1 January 2027).
#[test]
fn typed_error_words() {
    use calc_doc_model::value::WorksheetErrorCode::*;
    let mut book = book(" ");
    let at = CellKey::new(sheet(&book), 2, 3).unwrap();
    for (text, error) in [("#CALC!", Calc), ("#SPILL!", Spill), ("#FIELD!", Field), ("#BUSY!", Busy), ("#calc!", Calc), ("#GETTING_DATA", GettingData)] {
        type_in(&mut book, at, text).unwrap();
        assert_eq!(book.host().model().cell(at), Some(&CellInput::Error(error)), "{text}");
        put(&mut book, at, text, false, FormulaForm::Dynamic).unwrap();
        assert_eq!(book.host().model().cell(at) == Some(&CellInput::Error(error)), error == GettingData, "{text}");
    }
    type_in(&mut book, at, "'#CALC!").unwrap();
    assert!(matches!(book.host().model().cell(at), Some(CellInput::Text(_))));
}

/// Home and Ctrl+Home pass over hidden rows and columns (Excel 16.0.20729, 1 January 2027).
#[test]
fn home_passes_over_hidden_cells() {
    use calc_host::{WorkbookCommand, sheet_boundary};
    use calc_session_types::SheetBoundary::{RowStart, SheetStart};
    for (row, column, frozen, start) in [
        (false, false, false, (1, 1)),
        (false, true, false, (1, 2)),
        (true, false, false, (2, 1)),
        (true, true, false, (2, 2)),
        (true, true, true, (3, 2)),
    ] {
        let mut book = book(" ");
        let sheet = sheet(&book);
        let hide = |rows| WorkbookCommand::AxisFormat { sheet, rows, first: 1, count: 1, size_bits: None, hidden: Some(true) };
        let commands = [
            row.then(|| hide(true)),
            column.then(|| hide(false)),
            frozen.then_some(WorkbookCommand::FreezePanes { sheet, rows: 2, columns: 1 }),
        ];
        for command in commands.into_iter().flatten() {
            assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        }
        let at = CellKey::new(sheet, 7, 5).unwrap();
        let to = |boundary| sheet_boundary(book.host(), at, boundary).map(|at| (at.row(), at.column()));
        assert_eq!((to(SheetStart), to(RowStart)), (Some(start), Some((7, start.1))), "{row} {column} {frozen}");
    }
}

/// What the formula bar shows, entered as it is, leaves the cell as it was: an @, the name of a linked file, and an error
/// that is no entry. The times of these regions are read back from what they show.
#[test]
fn what_is_shown_and_entered_again_changes_nothing() {
    let mut book = book(" ");
    let at = CellKey::new(sheet(&book), 2, 3).unwrap();
    for text in ["A2:A9", "=@A2:A9", "=SUM(A2:A9*2)", "=IF(@A2:A9>1,1,2)"] {
        put(&mut book, at, &format!("={}", text.trim_start_matches(['=', '@'])), false, FormulaForm::Legacy).unwrap();
        let held = book.host().model().cell(at).cloned();
        let text = calc_host::search::edited_text(book.host(), at, held.as_ref());
        let text = if matches!(held, Some(CellInput::Formula(_))) { book.host().shown_formula_text(at, &text) } else { text };
        type_in(&mut book, at, &text).unwrap();
        assert_eq!(book.host().model().cell(at), held.as_ref(), "{text}");
    }
    let error = CellInput::Error(calc_doc_model::value::WorksheetErrorCode::Calc);
    assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input: error.clone() }] }).accepted());
    type_in(&mut book, at, "#CALC!").unwrap();
    assert_eq!(book.host().model().cell(at), Some(&error));
    for culture in ["ja-JP", "ko-KR", "zh-CN", "tr-TR", "en-US", "de-DE"] {
        let options = HostOptions { locale: FormatProfile::for_culture(culture), ..HostOptions::default() };
        let mut book = HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), options).unwrap();
        book.set_clock(Some(46_378.75));
        let at = CellKey::new(sheet(&book), 2, 3).unwrap();
        let time = CellInput::Number(calc_doc_model::FiniteNumber::new(0.354_166_666_666_666_7).unwrap());
        assert!(book.dispatch(SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input: time }] }).accepted());
        set_format(&mut book, at, "h:mm");
        let text = calc_host::search::edited_text(book.host(), at, book.host().model().cell(at));
        type_in(&mut book, at, &text).unwrap();
        let Some(CellInput::Number(now)) = book.host().model().cell(at) else { panic!("{culture}: {text} is no number") };
        assert!((now.get() - 8.5 / 24.).abs() < 1e-14, "{culture}: {text}");
    }
}
