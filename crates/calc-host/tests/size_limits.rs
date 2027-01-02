//! Short formulas and small files that ask for billions of cells: each answers or refuses at once.
use super::round_trip::{package_with_part_from, part_text};
use calc_host::value::{CellKey, GridArea};
use calc_host::{CellEdit, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, SavePolicy, SkinIntent, project};
use std::sync::Arc;

const SHEET: &str = "xl/worksheets/sheet1.xml";

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
}

/// A workbook whose first sheet has these rows.
fn with_rows(rows: &str) -> HostSession {
    open(package_with_part_from(&calc_host::blank_package(), SHEET, |xml| {
        assert!(xml.contains("<sheetData/>"), "{xml}");
        xml.replacen("<sheetData/>", &format!("<sheetData>{rows}</sheetData>"), 1)
    }))
}

fn at(book: &HostSession, row: u32, column: u32) -> CellKey {
    CellKey::new(book.host().sheets()[0].id(), row, column).unwrap()
}

fn enter(book: &mut HostSession, row: u32, column: u32, text: &str) {
    let at = at(book, row, column);
    let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.into() });
    assert!(receipt.accepted(), "{text}: {:?}", receipt.error);
}

/// The cell as it shows, or `refused`.
fn shown(book: &HostSession, row: u32, column: u32) -> String {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at(book, row, column)] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::NotModeled { .. } => "refused".into(),
        value => value.shown().map_or("-".into(), |value| format!("{:?}", value.core_ref())),
    }
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn formulas_over_the_whole_sheet_answer_or_refuse() {
    let mut book = with_rows("");
    for text in [
        "=A:XFD",
        "=MAP(A:XFD,LAMBDA(x,x))",
        "=REDUCE(0,A:XFD,LAMBDA(a,x,a+x))",
        "=SCAN(0,A:XFD,LAMBDA(a,x,a+x))",
        "=MAP(SEQUENCE(1000000),SEQUENCE(1,1000000),LAMBDA(x,y,x))",
        "=PIVOTBY(SEQUENCE(9000),SEQUENCE(9000),SEQUENCE(9000),SUM)",
    ] {
        enter(&mut book, 1, 1, text);
        assert_eq!(shown(&book, 1, 1), "refused", "{text}");
    }
    enter(&mut book, 1, 1, "=LEN(REGEXREPLACE(REPT(\"a\",32767),\"a\",REPT(\"b\",32767)))");
    assert_eq!(shown(&book, 1, 1), "Error(Calc)");
    // One cell to the right the sheet has no room, whatever its cells hold.
    enter(&mut book, 1, 1, "");
    enter(&mut book, 2, 2, "=A:XFD");
    assert_eq!(shown(&book, 2, 2), "Error(Spill)");
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn a_data_table_over_the_whole_sheet_keeps_its_file() {
    let table = "<c r=\"B2\"><f t=\"dataTable\" ref=\"B2:XFD1048576\" dt2D=\"1\" r1=\"A1\" r2=\"A2\"/><v>7</v></c>";
    let mut book = with_rows(&format!("<row r=\"2\">{table}</row>"));
    assert!(book.host().model().definitions().data_tables().is_empty());
    assert_eq!(shown(&book, 2, 2), "Number(7.0)");
    enter(&mut book, 1, 1, "5");
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    assert!(part_text(&bytes, SHEET).contains("ref=\"B2:XFD1048576\""));

    let area = GridArea::new(at(&book, 1, 3), at(&book, 1_048_576, 16_384)).unwrap();
    assert!(calc_host::prepare_data_table(book.host(), area, None, Some(at(&book, 1, 1))).is_err());
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn an_array_formula_over_the_whole_sheet_is_refused() {
    let mut book = with_rows("<row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:XFD1048576\">1+1</f><v>2</v></c></row>");
    let receipt = book.dispatch(SkinIntent::Calculate { scope: calc_host::CalcScope::Workbook, selection: calc_host::EvalSelection::ForceAll });
    assert!(receipt.accepted(), "{:?}", receipt.error);
    assert_eq!(shown(&book, 1, 1), "refused");
    // Its anchor cleared, the array goes.
    let area = GridArea::new(at(&book, 1, 1), at(&book, 1_048_576, 16_384)).unwrap();
    let receipt = book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::Clear { area }] });
    assert!(receipt.accepted(), "{:?}", receipt.error);
    enter(&mut book, 5, 5, "=1+2");
    assert_eq!(shown(&book, 5, 5), "Number(3.0)");
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn a_data_table_follows_a_chain_of_thousands_of_formulas() {
    let chain: String = (2..=4_000).map(|row| format!("<row r=\"{row}\"><c r=\"A{row}\"><f>A{}+1</f></c></row>", row - 1)).collect();
    let mut book = with_rows(&format!("<row r=\"1\"><c r=\"A1\"><v>1</v></c></row>{chain}"));
    for (row, column, text) in [(1, 4, "=A4000"), (2, 3, "10"), (3, 3, "20")] {
        enter(&mut book, row, column, text);
    }
    let table = |book: &HostSession, last: u32| {
        let area = GridArea::new(at(book, 1, last - 1), at(book, 3, last)).unwrap();
        calc_host::prepare_data_table(book.host(), area, None, Some(at(book, 1, 1))).unwrap()
    };
    let edits = table(&book, 4);
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    assert_eq!((shown(&book, 2, 4), shown(&book, 3, 4)), ("Number(4009.0)".into(), "Number(4019.0)".into()));
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn rtd_values_that_nobody_asks_for_are_not_all_kept() {
    let mut book = with_rows("");
    let topic = calc_host::TopicKey::new("Probe.Progid", "", &["t".to_owned()]);
    let last = 5_000;
    for sequence in 1..=last {
        book.update_rtd(topic.clone(), calc_host::RtdLease(1), sequence, calc_host::value::CalcValue::number(1.0));
    }
    let kept = book.take_rtd_admissions();
    assert_eq!((kept.len(), kept.last().unwrap().sequence), (4_096, last));
    assert!(book.take_rtd_admissions().is_empty());
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn calls_of_a_value_nest_as_deep_as_calls_of_a_name() {
    let mut book = with_rows("");
    let nested = |depth: usize| format!("={}7{}", "LAMBDA(x,x)(".repeat(depth), ")".repeat(depth));
    enter(&mut book, 1, 1, &nested(64));
    assert_eq!(shown(&book, 1, 1), "Number(7.0)");
    let at = at(&book, 1, 1);
    for depth in [65, 600] {
        assert!(!book.dispatch(SkinIntent::EnterCell { at, text: nested(depth).into() }).accepted(), "{depth}");
    }
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn a_mean_of_the_largest_and_smallest_numbers_is_a_number() {
    // Excel 16.0.20729.
    let mut book = with_rows("");
    for (text, mean) in [
        ("=GEOMEAN(SEQUENCE(1000,1,1E300,0))", 1e300),
        ("=GEOMEAN(SEQUENCE(1000,1,9.9E307,0))", 9.9e307),
        ("=GEOMEAN(SEQUENCE(1000,1,1E-300,0))", 1e-300),
        ("=GEOMEAN(SEQUENCE(1000,1,1E-307,0))", 1e-307),
        ("=GEOMEAN({1E200,1E200})", 1e200),
    ] {
        enter(&mut book, 1, 1, text);
        assert_eq!(shown(&book, 1, 1), format!("Number({mean:?})"), "{text}");
    }
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn formulas_that_come_and_go_leave_no_results_behind() {
    let mut book = with_rows("");
    for round in 0..200 {
        enter(&mut book, 1, 1, &format!("={round}+SUM(B1:B{})", round + 1));
        enter(&mut book, 1, 1, "");
    }
    let stats = book.host().result_storage_stats();
    assert!(stats.allocated_slots <= 2, "{stats:?}");
}

/// Native-only: opens a package through the desktop reader.
#[test]
fn calculation_events_that_nobody_asks_for_are_not_all_kept() {
    let mut book = with_rows("");
    enter(&mut book, 1, 1, "=B1+1");
    for round in 0..4_000 {
        enter(&mut book, 1, 2, &round.to_string());
    }
    let kept = book.take_calculation_events().len();
    assert!((4_096..8_192).contains(&kept), "{kept}");
}
