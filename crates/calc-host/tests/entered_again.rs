//! Entering again what the cell shows changes neither its value nor what the workbook does next. The workbooks are those
//! of the reviewer's reports of their names on codex/findings (docs/reviews/findings-codex-lanes.tsv, cause reenter-shown).

use calc_host::value::{CalcValue, CellKey, SheetId};
use calc_host::{
    CalcMode, CellInput, FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, SkinIntent,
    blank_package, project,
};
use std::sync::Arc;

fn open(bytes: &[u8], culture: &str) -> (HostSession, SheetId) {
    let options = HostOptions {
        calc_mode: Some(CalcMode::Automatic),
        locale: FormatProfile::for_culture(culture),
        ..HostOptions::default()
    };
    let mut book = HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), options).expect("it opens");
    book.set_macros_disabled(true);
    assert!(book.dispatch(SkinIntent::Rebuild).accepted());
    calculate(&mut book);
    let sheet = book.host().sheets()[0].id();
    (book, sheet)
}

fn at(sheet: SheetId, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet, row, column).unwrap()
}

fn enter(book: &mut HostSession, at: CellKey, text: &str) {
    let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.to_owned() });
    assert!(receipt.accepted(), "{text}: {:?}", receipt.error);
    calculate(book);
}

fn calculate(book: &mut HostSession) {
    while book.has_pending_calculation() {
        assert!(!matches!(book.advance_calculation(), calc_host::HostProgress::Failed(_)));
    }
}

/// F2 and Enter.
fn enter_again(book: &mut HostSession, at: CellKey) {
    let text = match book.host().shown_formula(at) {
        Some(formula) => formula,
        None => calc_host::search::edited_text(book.host(), at, book.host().model().cell(at)),
    };
    enter(book, at, &text);
}

fn value(book: &HostSession, at: CellKey) -> CalcValue {
    match project(book.host(), &ProjectionRequest { cells: vec![at] }).expect("projected").cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => value.clone(),
        other => panic!("{other:?}"),
    }
}

fn number(book: &HostSession, at: CellKey) -> Option<f64> {
    value(book, at).as_number()
}

/// arrival-times: a region with a 24 hour clock reads no AM and PM, so a time was entered again as a text.
#[test]
fn a_time_entered_again_stays_a_time_in_every_region() {
    for culture in ["en-US", "en-ZA", "de-DE", "fi-FI", "ja-JP", "ko-KR", "zh-CN", "tr-TR"] {
        let (mut book, sheet) = open(&blank_package(), culture);
        let (time, double) = (at(sheet, 1, 1), at(sheet, 1, 2));
        enter(&mut book, time, "8:30");
        enter(&mut book, double, "=A1*48");
        enter_again(&mut book, time);
        assert!(matches!(book.host().model().cell(time), Some(CellInput::Number(_))), "{culture}: {:?}", book.host().model().cell(time));
        assert!(number(&book, double).is_some_and(|n| (n - 17.0).abs() < 1e-9), "{culture}: {:?}", value(&book, double));
    }
}

/// sales-link: two linked files of one name in two folders; the shown text names the file without the folder.
#[test]
fn a_link_entered_again_stays_with_its_file() {
    let (mut book, sheet) = open(include_bytes!("fixtures/entered-again/sales-link.xlsx"), "en-US");
    let stored = |book: &HostSession, row| match book.host().model().cell(at(sheet, row, 2)) {
        Some(CellInput::Formula(formula)) => formula.text().to_string_lossy(),
        other => panic!("{other:?}"),
    };
    let before = (stored(&book, 1), stored(&book, 2));
    assert_eq!((before.0.as_str(), before.1.as_str()), ("[1]Sheet1!$B$1", "[2]Sheet1!$B$1"));
    enter_again(&mut book, at(sheet, 1, 2));
    enter_again(&mut book, at(sheet, 2, 2));
    assert_eq!((stored(&book, 1), stored(&book, 2)), before);
}

/// cancelled-charge: a name with GET.CELL in a workbook without macros, while the host keeps macros off.
#[test]
fn a_name_with_get_cell_needs_no_macros() {
    let (mut book, sheet) = open(include_bytes!("fixtures/entered-again/cancelled-charge.xlsx"), "en-US");
    for _ in 0..2 {
        enter_again(&mut book, at(sheet, 3, 3));
        assert_eq!((number(&book, at(sheet, 3, 3)), number(&book, at(sheet, 4, 3))), (Some(0.0), Some(75.0)));
    }
}

/// unbilled-milk: the table takes the next order after the formula of its column was entered again.
#[test]
fn a_table_grows_after_its_formula_was_entered_again() {
    let (mut book, sheet) = open(include_bytes!("fixtures/entered-again/unbilled-milk.xlsx"), "en-US");
    enter_again(&mut book, at(sheet, 3, 3));
    enter(&mut book, at(sheet, 5, 1), "Milk");
    enter(&mut book, at(sheet, 5, 2), "4");
    assert_eq!(number(&book, at(sheet, 5, 3)), Some(600.0));
    assert_eq!((number(&book, at(sheet, 7, 6)), number(&book, at(sheet, 8, 6))), (Some(1735.0), Some(4.0)));
}

/// choose-first-span: CHOOSE hands on a run of sheets from its first value as from the later ones (16.0.20729).
#[test]
fn choose_hands_on_a_run_of_sheets_from_its_first_value() {
    let (mut book, north) = open(&blank_package(), "en-US");
    let added = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
        sheet: None,
        change: calc_host::SheetChange::Add { name: "East".into() },
    }));
    assert!(added.accepted(), "{added:?}");
    let east = book.host().sheets()[1].id();
    let first = String::from_utf16_lossy(book.host().sheets()[0].name().text().utf16_code_units());
    enter(&mut book, at(north, 1, 1), "12");
    enter(&mut book, at(east, 1, 1), "34");
    enter(&mut book, at(north, 1, 3), &format!("=SUM(CHOOSE(1,{first}:East!A1))"));
    enter(&mut book, at(north, 2, 3), &format!("=SUM(CHOOSE(2,0,{first}:East!A1))"));
    enter(&mut book, at(north, 3, 3), &format!("=CHOOSE(1,{first}:East!A1)"));
    assert_eq!((number(&book, at(north, 1, 3)), number(&book, at(north, 2, 3))), (Some(46.0), Some(46.0)));
    assert!(format!("{:?}", value(&book, at(north, 3, 3))).contains("Value"), "{:?}", value(&book, at(north, 3, 3)));
}
