//! dc-r6wjb: what shows, and what is calculated, under Manual calculation, with iteration on, and when the mode
//! changes: the findings of the review of 25 December 2026.
use calc_doc_model::{IterationSettings, SheetEdit, SheetKey, SheetName};
use calc_host::value::{CalcValue, CellKey, CoreRef, ExcelText, GridArea};
use calc_host::{
    CalcMode::{self, Automatic, AutomaticExceptTables, Manual},
    CalcScope, CellEdit, EvalSelection, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, SavePolicy, SkinIntent, project,
};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
}
fn blank() -> HostSession {
    open(calc_host::blank_package())
}
/// `B3`, or `!B3` on the second sheet.
fn key(book: &HostSession, address: &str) -> CellKey {
    let (sheet, address) = address.strip_prefix('!').map_or((0, address), |address| (1, address));
    let column = u32::from(address.as_bytes()[0] - b'A') + 1;
    CellKey::new(book.host().sheets()[sheet].id(), address[1..].parse().unwrap(), column).unwrap()
}
fn go(book: &mut HostSession, intent: SkinIntent) {
    let receipt = book.dispatch(intent);
    assert!(receipt.accepted(), "{:?}", receipt.error);
}
fn enter(book: &mut HostSession, cells: &[(&str, &str)]) {
    for (address, text) in cells {
        let at = key(book, address);
        go(book, SkinIntent::EnterCell { at, text: (*text).into() });
    }
}
fn edit(book: &mut HostSession, edit: CellEdit) {
    go(book, SkinIntent::Edit { edits: vec![edit] });
}
fn mode(book: &mut HostSession, mode: CalcMode) {
    go(book, SkinIntent::SetCalcMode(mode));
}
fn second_sheet(book: &mut HostSession) {
    let name = SheetName::new(ExcelText::from_interop_assignment("Other")).unwrap();
    edit(book, CellEdit::Sheet(SheetEdit::Insert { key: SheetKey::new(2), name, position: 2.try_into().unwrap() }));
}
fn iterate(book: &mut HostSession, count: u32) {
    edit(book, CellEdit::SetIteration(IterationSettings::new(true, count, 0.001)));
}
fn range(book: &mut HostSession, first: &str, last: &str) -> bool {
    let area = GridArea::new(key(book, first), key(book, last)).unwrap();
    book.dispatch(SkinIntent::CalculateRange { areas: vec![area] }).accepted()
}
fn calculate_sheet(book: &mut HostSession, cell: &str) {
    let scope = CalcScope::Sheet(key(book, cell).sheet());
    go(book, SkinIntent::Calculate { scope, selection: EvalSelection::DirtyAndVolatile });
}
fn insert_row(book: &mut HostSession, row: u32) {
    use calc_doc_model::{Axis, AxisChange, AxisEdit};
    let sheet = book.host().sheets()[0].id();
    go(book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, row, 1).unwrap()));
}
fn drain(book: &mut HostSession) {
    for _ in 0..50 {
        if !book.has_pending_calculation() {
            return;
        }
        book.advance_calculation();
    }
    panic!("the calculation goes on");
}
/// Each cell as it shows: `12`, `12?` while it waits for a calculation, `-` without a value.
fn shown(book: &HostSession, cells: &str) -> String {
    let cells: Vec<_> = cells.split(' ').map(|address| key(book, address)).collect();
    let page = project(book.host(), &ProjectionRequest { cells }).unwrap();
    let texts = page.cells().iter().map(|cell| {
        let value = cell.value().shown().map_or("-".into(), |value| match value.core_ref() {
            CoreRef::Number(number) => number.to_string(),
            CoreRef::Text(text) => text.to_string_lossy().to_string(),
            CoreRef::Empty => "-".into(),
            other => format!("{other:?}"),
        });
        value + if matches!(cell.value(), ProjectedValue::Stale(_)) { "?" } else { "" }
    });
    texts.collect::<Vec<_>>().join(" ")
}
fn saved(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    bytes
}
/// A what-if table in C2:D4 over A1: D3 and D4 show A1 + B1 for 10 and 20.
fn with_table() -> HostSession {
    let mut book = blank();
    enter(&mut book, &[("A1", "1"), ("B1", "5"), ("D2", "=A1+B1"), ("C3", "10"), ("C4", "20")]);
    let area = GridArea::new(key(&book, "C2"), key(&book, "D4")).unwrap();
    let edits = calc_host::prepare_data_table(book.host(), area, None, Some(key(&book, "A1"))).unwrap();
    go(&mut book, SkinIntent::Edit { edits });
    enter(&mut book, &[("E3", "=D3*2")]);
    book
}
fn reopened_table() -> HostSession {
    let mut book = with_table();
    mode(&mut book, Manual);
    go(&mut book, SkinIntent::SetCalculateBeforeSave(false));
    let bytes = saved(&mut book);
    open(bytes)
}

#[test]
fn a_reopened_data_table_keeps_each_scenario_with_its_result() {
    let mut book = reopened_table();
    assert_eq!(shown(&book, "D3 D4 E3").replace('?', ""), "15 25 30");
    insert_row(&mut book, 1);
    assert_eq!(shown(&book, "D4 D5 E4").replace('?', ""), "15 25 30");
    let bytes = saved(&mut book);
    assert_eq!(shown(&open(bytes), "D4 D5 E4").replace('?', ""), "15 25 30");
    enter(&mut book, &[("G1", "=D4+1"), ("G2", "=D5+1")]);
    assert_eq!(shown(&book, "G1 G2").replace('?', ""), "16 26");
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(shown(&book, "D4 D5 E4 G1 G2"), "15 25 30 16 26");
}

#[test]
fn a_cycle_that_goes_on_leaves_its_readers_on_other_sheets_waiting() {
    let mut book = blank();
    second_sheet(&mut book);
    iterate(&mut book, 1);
    enter(&mut book, &[("!A1", "=A1+1"), ("A1", "=Other!A1*10"), ("B1", "=A1+1")]);
    mode(&mut book, Manual);
    calculate_sheet(&mut book, "!A1");
    assert_eq!(shown(&book, "!A1").parse::<f64>().unwrap() * 10.0, {
        let before: f64 = shown(&book, "A1").trim_end_matches('?').parse().unwrap();
        before + 10.0
    });
    assert!(shown(&book, "A1").ends_with('?') && shown(&book, "B1").ends_with('?'), "{}", shown(&book, "A1 B1"));
    go(&mut book, SkinIntent::Recalculate);
    assert!(!shown(&book, "A1 B1").contains('?'));
}

#[test]
fn leaving_manual_calculation_calculates_what_reads_the_mode() {
    let mut book = blank();
    enter(&mut book, &[("A1", "=INFO(\"recalc\")"), ("B1", "=IF(A1=\"Manual\",1,0)")]);
    mode(&mut book, Manual);
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(shown(&book, "A1 B1"), "Manual 1");
    mode(&mut book, Automatic);
    drain(&mut book);
    assert_eq!(shown(&book, "A1 B1"), "Automatic 0");
}

#[test]
fn iteration_does_not_calculate_tables_that_the_mode_leaves_waiting() {
    let mut book = with_table();
    iterate(&mut book, 3);
    mode(&mut book, Manual);
    enter(&mut book, &[("B1", "9")]);
    mode(&mut book, AutomaticExceptTables);
    drain(&mut book);
    assert_eq!(shown(&book, "D2 D3 D4"), "10 15? 25?");
    assert!(book.host().values_wait());
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(shown(&book, "D2 D3 D4"), "10 19 29");
    assert!(!book.host().values_wait());
}

/// B1:D1 calculate one formula at a time while something is entered.
fn interrupted(e1: &str, entries: &[(&str, &str)]) -> HostSession {
    let mut book = blank();
    enter(&mut book, &[("A1", "1"), ("B1", "=A1+1"), ("C1", "=B1+1"), ("D1", "=C1+1"), ("E1", e1)]);
    mode(&mut book, Manual);
    enter(&mut book, &[("A1", "10")]);
    book.set_calculation_budget(calc_engine::WorkBudget::evaluations(1));
    assert!(range(&mut book, "B1", "D1"));
    assert!(book.has_pending_calculation());
    enter(&mut book, entries);
    drain(&mut book);
    book
}

#[test]
fn a_formula_entered_during_a_range_calculation_shows_its_value_when_that_ends() {
    let book = interrupted("=2", &[("E1", "=8"), ("F1", "=E1+1")]);
    assert_eq!(shown(&book, "B1 C1 D1 E1 F1"), "11 12 13 8 9");
}

#[test]
fn an_entry_into_a_spill_during_a_range_calculation_empties_the_spill() {
    let mut book = interrupted("=SEQUENCE(4)", &[("E2", "99")]);
    assert_eq!(shown(&book, "E1 E2 E3 E4"), "Error(Spill) 99 - -");
    enter(&mut book, &[("F1", "=E3+1")]);
    drain(&mut book);
    assert_eq!(shown(&book, "F1"), "1");
}

#[test]
fn a_range_that_holds_part_of_an_array_formula_is_not_calculated() {
    let mut book = blank();
    enter(&mut book, &[("A1", "1"), ("A2", "2"), ("B1", "=A1+1")]);
    let area = GridArea::new(key(&book, "D1"), key(&book, "D2")).unwrap();
    edit(&mut book, CellEdit::SetArray {
        array: calc_host::ArrayFormula::new(area, calc_host::ArrayKind::Legacy),
        formula: calc_host::FormulaText::new(ExcelText::from_interop_assignment("A1:A2*10")).unwrap(),
    });
    mode(&mut book, Manual);
    enter(&mut book, &[("A1", "7")]);
    assert!(!range(&mut book, "B1", "D1"), "D1 without D2");
    assert_eq!(shown(&book, "B1 D1 D2"), "2? 10? 20?");
    assert!(range(&mut book, "B1", "D2"));
    assert_eq!(shown(&book, "B1 D1 D2"), "8 70 20");
}
/// Rows hidden once more, or a filter applied once more, change nothing in the workbook, but what reads the rows waits
/// for a calculation. One who follows a cell is told so, as a fresh read tells it.
#[test]
fn one_who_follows_a_cell_hears_that_it_waits_after_rows_are_hidden_again() {
    use calc_host::{DeltaMirror, FilterChange, FilterCriteria, Interest, WorkbookCommand};
    use std::{cell::RefCell, rc::Rc};
    for (reapply, hidden_before) in [(false, false), (false, true), (true, false)] {
        let mut book = blank();
        let sheet = key(&book, "A1").sheet();
        let total = if reapply { "=SUBTOTAL(9,D4)+0*H2" } else { "=SUBTOTAL(9,D4)" };
        enter(&mut book, &[("A1", "Amount"), ("A2", "2"), ("A3", "4"), ("D4", "8"), ("F1", total), ("G1", "=F1*3")]);
        let hide = || SkinIntent::Command(WorkbookCommand::AxisFormat {
            sheet, rows: true, first: 4, count: 1, size_bits: None, hidden: Some(true),
        });
        let filter = |book: &mut HostSession, change| {
            let revision = book.host().revision().get();
            go(book, SkinIntent::Command(WorkbookCommand::AutoFilter { sheet, revision, change }));
        };
        if hidden_before {
            go(&mut book, hide());
        }
        let area = GridArea::new(key(&book, "A1"), key(&book, "A3")).unwrap();
        filter(&mut book, FilterChange::Enable { area });
        let criteria = Some(FilterCriteria::Values { values: vec!["2".into()], blank: false });
        filter(&mut book, FilterChange::Column { column: 1, criteria });
        if reapply {
            enter(&mut book, &[("H8", "0")]);
        }
        drain(&mut book);
        mode(&mut book, Manual);
        let mirror = Rc::new(RefCell::new(DeltaMirror::default()));
        let sink = Rc::clone(&mirror);
        let cells = [key(&book, "F1"), key(&book, "G1")];
        let follow = Interest::Area(GridArea::new(cells[0], cells[1]).unwrap());
        book.subscribe(follow, Box::new(move |delta| sink.borrow_mut().apply(delta).unwrap())).unwrap();
        assert_eq!(shown(&book, "F1 G1"), "8 24");
        if reapply {
            filter(&mut book, FilterChange::Reapply);
        } else {
            go(&mut book, hide());
        }
        assert_eq!(shown(&book, "F1 G1"), "8? 24?", "{reapply} {hidden_before}");
        let page = project(book.host(), &ProjectionRequest { cells: cells.to_vec() }).unwrap();
        for (at, fresh) in cells.iter().zip(page.cells()) {
            assert_eq!(mirror.borrow().cell(*at), Some(fresh), "{reapply} {hidden_before}");
        }
    }
}


#[test]
fn another_sheet_waits_after_the_calculation_of_one() {
    let mut book = blank();
    second_sheet(&mut book);
    enter(&mut book, &[("A1", "1"), ("B1", "=A1+1"), ("!A1", "=Sheet1!B1+1")]);
    assert!(!book.host().values_wait());
    mode(&mut book, Manual);
    enter(&mut book, &[("A1", "8")]);
    calculate_sheet(&mut book, "A1");
    assert_eq!(shown(&book, "B1 !A1"), "9 3?");
    assert!(book.host().values_wait());
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(shown(&book, "B1 !A1"), "9 10");
    assert!(!book.host().values_wait());
}

#[test]
fn the_circular_reference_named_is_one_that_stands() {
    for (change, named) in [("replace", None), ("insert", Some(2)), ("delete", None)] {
        let mut book = blank();
        enter(&mut book, &[("A1", "=A1+1")]);
        mode(&mut book, Manual);
        match change {
            "replace" => enter(&mut book, &[("A1", "42")]),
            "insert" => insert_row(&mut book, 1),
            _ => {
                use calc_doc_model::{Axis, AxisChange, AxisEdit};
                let sheet = book.host().sheets()[0].id();
                go(&mut book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Delete, 1, 1).unwrap()));
            }
        }
        assert_eq!(book.host().circular_reported().map(|at| at.row()), named, "{change}");
    }
}

#[test]
fn a_chart_draws_the_values_its_cells_hold() {
    let mut book = open(include_bytes!("fixtures/dc_6yw/charts.xlsx").to_vec());
    go(&mut book, SkinIntent::Recalculate);
    drain(&mut book);
    enter(&mut book, &[("Z1", "10"), ("B2", "=Z1*2")]);
    mode(&mut book, Manual);
    enter(&mut book, &[("Z1", "12")]);
    let sheet = book.host().sheets()[0].id();
    let first = |book: &HostSession| book.host().charts(sheet).0[0].plots[0].series[0].values[0];
    assert_eq!((shown(&book, "B2").as_str(), first(&book)), ("20?", Some(20.0)));
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(first(&book), Some(24.0));
}

/// What a data table's cells hold after its rows' numbers go through formulas that read an array's cells, count a
/// logical under transition evaluation, or round as displayed (Excel 16.0.20625, dc-oojnk).
mod excel_answers {
    use super::*;

    fn what_if(b1: &str, d2: &str, prepare: impl Fn(&mut HostSession)) -> HostSession {
        let mut book = blank();
        prepare(&mut book);
        enter(&mut book, &[("A1", "1"), ("B1", b1), ("D2", d2), ("C3", "5"), ("C4", "6")]);
        let area = GridArea::new(key(&book, "C2"), key(&book, "D4")).unwrap();
        let edits = calc_host::prepare_data_table(book.host(), area, None, Some(key(&book, "A1"))).unwrap();
        go(&mut book, SkinIntent::Edit { edits });
        drain(&mut book);
        book
    }

    #[test]
    fn a_table_follows_an_array_that_its_input_changes() {
        let mut book = what_if("=SEQUENCE(1,2,A1)", "=A1*10+C1", |_| {});
        assert_eq!(shown(&book, "C1 D2 D3 D4"), "2 12 56 67");
        enter(&mut book, &[("A1", "3")]);
        drain(&mut book);
        assert_eq!(shown(&book, "C1 D2 D3 D4"), "4 34 56 67");
        go(&mut book, SkinIntent::Rebuild);
        drain(&mut book);
        assert_eq!(shown(&book, "C1 D2 D3 D4"), "4 34 56 67");
    }

    #[test]
    fn a_table_sees_as_many_cells_as_the_array_has_for_its_input() {
        // Five and six cells for the rows, two on the sheet, and one that is blocked.
        let book = what_if("=SEQUENCE(1,A1)", "=COUNT(B1:J1)*100+COUNT(B1#)", |_| {});
        assert_eq!(shown(&book, "D2 D3 D4"), "101 505 606");
        let book = what_if("=SEQUENCE(1,7-A1)", "=G1+COUNT(B1:J1)*100", |_| {});
        assert_eq!(shown(&book, "D2 D3 D4"), "606 200 100");
        let book = what_if("=SEQUENCE(1,A1)", "=IFERROR(SUM(B1#),-1)", |book| enter(book, &[("G1", "9")]));
        assert_eq!(shown(&book, "D2 D3 D4"), "1 15 -1");
    }

    #[test]
    fn a_table_rounds_what_its_formulas_read_as_the_cells_show_it() {
        let mut book = what_if("=A1/3", "=B1*3", |book| {
            let patch = calc_host::FormatPatch { number_format: Some("0.0".into()), ..Default::default() };
            let areas = vec![GridArea::cell(key(book, "B1"))];
            go(book, SkinIntent::Command(calc_host::WorkbookCommand::FormatCells { areas, patch }));
            go(book, SkinIntent::SetDisplayedPrecision);
        });
        assert_eq!(shown(&book, "D2 D3 D4"), "0.9 5.1 6");
        enter(&mut book, &[("A1", "3")]);
        drain(&mut book);
        assert_eq!(shown(&book, "D2 D3 D4"), "3 5.1 6");
    }
}

/// A list rule compares an entry with the values that the cells show and the drop-down lists, new or waiting (Excel
/// 16.0.20625, dc-agj9n); one with a bound does the same.
#[test]
fn an_entry_under_manual_calculation_is_compared_with_the_values_shown() {
    let mut book = blank();
    enter(&mut book, &[("C1", "2"), ("A1", "=C1"), ("A2", "=C1*2"), ("A3", "=C1*3")]);
    let rule = |kind: &str, first: &str, at: CellKey| calc_doc_model::Validation {
        kind: kind.into(),
        operator: (if kind == "list" { "between" } else { "equal" }).into(),
        error_style: "stop".into(),
        formula1: Some(first.into()),
        show_error: true,
        areas: vec![(at.row(), at.column(), at.row(), at.column())],
        authored_copy: false,
        source: None,
        allow_blank: true,
        show_input: true,
        in_cell_dropdown: true,
        formula2: None,
        error_title: None,
        error: None,
        prompt_title: None,
        prompt: None,
        ime_mode: None,
    };
    let (list, bound) = (key(&book, "E1"), key(&book, "F1"));
    let sheet = list.sheet();
    let rules = vec![rule("list", "$A$1:$A$3", list), rule("whole", "$A$1", bound)];
    edit(&mut book, CellEdit::Validations { sheet, rules });
    mode(&mut book, Manual);
    enter(&mut book, &[("C1", "10")]);
    for (at, text, taken) in [(list, "10", false), (list, "2", true), (bound, "10", false), (bound, "2", true)] {
        let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.into() });
        assert_eq!(receipt.accepted(), taken, "{text}: {:?}", receipt.error);
    }
    go(&mut book, SkinIntent::Recalculate);
    for (at, text, taken) in [(list, "2", false), (list, "10", true), (bound, "2", false), (bound, "10", true)] {
        let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.into() });
        assert_eq!(receipt.accepted(), taken, "{text}: {:?}", receipt.error);
    }
}

/// The same before the first calculation of a workbook opened in Manual: its cells show the values that the file saved
/// (manual-list of the reviewer's findings).
#[test]
fn an_entry_after_opening_in_manual_is_compared_with_the_saved_values() {
    let mut book = blank();
    enter(&mut book, &[("A1", "=1+1"), ("A2", "=A1*2"), ("A3", "=1/4")]);
    let rules = [
        ("E1", "list", "$A$1:$A$2"), ("E2", "list", "OFFSET($A$1,0,0,$A$1,1)"), ("E3", "whole", "$A$1"), ("E4", "decimal", "$A$1+0"),
        ("E5", "date", "$A$1"), ("E6", "time", "$A$3"), ("E7", "textLength", "$A$1"), ("E8", "custom", "E8<=$A$1"),
    ];
    let sheet = key(&book, "A1").sheet();
    let made = rules.map(|(at, kind, first)| {
        let at = key(&book, at);
        calc_doc_model::Validation {
            kind: kind.into(),
            operator: "lessThanOrEqual".into(),
            error_style: "stop".into(),
            formula1: Some(first.into()),
            show_error: true,
            areas: vec![(at.row(), at.column(), at.row(), at.column())],
            authored_copy: false,
            source: None,
            allow_blank: true,
            show_input: true,
            in_cell_dropdown: true,
            formula2: None,
            error_title: None,
            error: None,
            prompt_title: None,
            prompt: None,
            ime_mode: None,
        }
    });
    edit(&mut book, CellEdit::Validations { sheet, rules: made.to_vec() });
    mode(&mut book, Manual);
    go(&mut book, SkinIntent::SetCalculateBeforeSave(false));
    let bytes = saved(&mut book);
    for calculated in [false, true] {
        let mut book = open(bytes.clone());
        if calculated {
            go(&mut book, SkinIntent::Recalculate);
        }
        for at in ["E1", "E2"] {
            let list = book.host().validation_list(key(&book, at)).unwrap_or_default();
            assert_eq!(list, [2.0, 4.0].map(CalcValue::number), "{at}, calculated: {calculated}");
        }
        for (at, wrong, right) in [
            ("E1", "77", "4"), ("E2", "77", "4"), ("E3", "77", "2"), ("E4", "77", "1.5"), ("E5", "77", "2"), ("E6", "0.5", "0.25"),
            ("E7", "abc", "ab"), ("E8", "77", "2"), ("E1", "=70+7", "=2+2"), ("E3", "=70+7", "=1+1"),
        ] {
            for (text, taken) in [(wrong, false), (right, true)] {
                let at_cell = key(&book, at);
                let receipt = book.dispatch(SkinIntent::EnterCell { at: at_cell, text: text.into() });
                assert_eq!(receipt.accepted(), taken, "{at} {text}, calculated: {calculated}: {:?}", receipt.error);
            }
        }
        // Each cell of an array formula by its own value: E3 allows at most 2.
        let area = GridArea::new(key(&book, "E3"), key(&book, "E4")).unwrap();
        for (formula, taken) in [("=A1:A2", false), ("=A2:A3", false), ("=A1:A2/2", true)] {
            assert_eq!(book.prepare_legacy_array(area, formula).is_ok(), taken, "{formula}, calculated: {calculated}");
        }
    }
}

/// Excel 16.0.20625: `Application.CalculationState` is pending while only a data table waits, and while a reader on
/// another sheet waits after the calculation of one.
#[test]
fn the_calculation_state_is_pending_while_a_table_or_another_sheet_waits() {
    let mut book = with_table();
    mode(&mut book, AutomaticExceptTables);
    enter(&mut book, &[("B1", "9")]);
    drain(&mut book);
    assert_eq!((shown(&book, "D2 D3"), book.host().calculation_state()), ("10 15?".into(), 2));
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!((shown(&book, "D2 D3"), book.host().calculation_state()), ("10 19".into(), 0));
    let mut book = blank();
    second_sheet(&mut book);
    enter(&mut book, &[("A1", "1"), ("B1", "=A1+1"), ("!A1", "=Sheet1!A1+1")]);
    mode(&mut book, Manual);
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(book.host().calculation_state(), 0);
    enter(&mut book, &[("A1", "2")]);
    calculate_sheet(&mut book, "A1");
    assert_eq!((shown(&book, "B1 !A1"), book.host().calculation_state()), ("3 2?".into(), 2));
}

/// Undoing a cut of formulas that have no value yet shows their values, also when a calculation ran meanwhile.
#[test]
fn an_undone_cut_during_a_range_calculation_shows_what_it_shows_without_one() {
    use calc_host::{CopySnapshot, PasteMode, PasteSource, WorkbookCommand, prepare_paste};
    for working in [false, true] {
        let mut book = blank();
        mode(&mut book, Manual);
        for (cell, text) in [("A1", "=1"), ("B1", "=2"), ("C1", "=3"), ("D1", "=4"), ("E1", "=5")] {
            let edits = book.prepare_cell_entry(key(&book, cell), text).unwrap();
            go(&mut book, SkinIntent::Edit { edits });
        }
        if working {
            book.set_calculation_budget(calc_engine::WorkBudget::evaluations(1));
            assert!(range(&mut book, "D1", "E1"));
        }
        let source = GridArea::new(key(&book, "A1"), key(&book, "B1")).unwrap();
        let snapshot = CopySnapshot::capture(book.host(), source).unwrap();
        let to = GridArea::cell(key(&book, "D1"));
        let plan = prepare_paste(book.host(), PasteSource::Snapshot { snapshot: &snapshot, cut: true }, to, PasteMode::All).unwrap();
        go(&mut book, SkinIntent::Command(WorkbookCommand::Paste(plan)));
        go(&mut book, SkinIntent::Undo);
        drain(&mut book);
        assert_eq!(shown(&book, "A1 B1 C1 D1 E1"), "1 2 -? 4 5", "{working}");
    }
}

/// Allowing iteration: 0 becomes FALSE without a change that iteration counts, so the reader above the circle keeps 0
/// until the next calculation, and the one below it does not (Excel 16.0.20625, 25 December 2026, dc-v3ikr.62).
#[test]
fn a_reader_above_a_circle_waits_when_iteration_is_allowed() {
    let mut book = blank();
    enter(&mut book, &[("C3", "=COUNT(A1:C4)>1"), ("G1", "=C3"), ("G9", "=C3")]);
    assert_eq!(shown(&book, "C3 G1 G9"), "0 0 0");
    iterate(&mut book, 100);
    assert_eq!(shown(&book, "C3 G1 G9"), "Logical(false) 0 Logical(false)");
    go(&mut book, SkinIntent::Recalculate);
    drain(&mut book);
    assert_eq!(shown(&book, "C3 G1 G9"), "Logical(false) Logical(false) Logical(false)");
}

/// Choosing automatic calculation calculates what a person's Cancel left (dc-v3ikr.18; planted fault
/// automatic-again-keeps-the-cancellation).
#[test]
fn automatic_calculation_chosen_again_calculates_what_was_cancelled() {
    let mut book = blank();
    enter(&mut book, &[("A1", "1"), ("B1", "=A1+1"), ("C1", "=B1+1")]);
    book.set_calculation_budget(calc_engine::WorkBudget::evaluations(1));
    enter(&mut book, &[("A1", "5")]);
    book.cancel_calculation();
    mode(&mut book, Automatic);
    drain(&mut book);
    assert_eq!(shown(&book, "B1 C1"), "6 7");
}

fn number_format(book: &mut HostSession, address: &str, code: &str) {
    let patch = calc_host::FormatPatch { number_format: Some(code.into()), ..Default::default() };
    let areas = vec![GridArea::cell(key(book, address))];
    go(book, SkinIntent::Command(calc_host::WorkbookCommand::FormatCells { areas, patch }));
}

/// Under precision as displayed every number format given calculates the volatile formulas, of an empty cell and the
/// one it has too; without it none does (Excel 16.0.20729, round 16, showspill-looks).
#[test]
fn a_number_format_calculates_volatile_formulas_under_precision_as_displayed() {
    let mut book = blank();
    enter(&mut book, &[("A1", "=RAND()"), ("C1", "3"), ("B1", "=SEQUENCE(2)/INDIRECT(\"C1\")"), ("D1", "=B2")]);
    let mut last = shown(&book, "A1");
    number_format(&mut book, "J9", "0.0");
    assert_eq!(shown(&book, "A1"), last);
    go(&mut book, SkinIntent::SetDisplayedPrecision);
    for (cell, code) in [("J9", "0.00"), ("J9", "0.00"), ("J8", "General"), ("C1", "0"), ("B2", "0.00"), ("B2", "0.00")] {
        last = shown(&book, "A1");
        number_format(&mut book, cell, code);
        assert_ne!(shown(&book, "A1"), last, "{cell} {code}");
    }
    assert_eq!(shown(&book, "B2 D1"), "0.67 0.67");
    last = shown(&book, "A1");
    go(&mut book, SkinIntent::SetDisplayedPrecision);
    assert_ne!(shown(&book, "A1"), last);
}

/// Precision as displayed set under manual calculation, the first time or again, rounds the constants and what the
/// formulas show, also in a spill. What reads them waits (Excel 16.0.20729, round 16, showspill-manual and -first).
#[test]
fn precision_as_displayed_under_manual_calculation_rounds_what_shows() {
    let sheet = [("A1", "3"), ("A3", "1.26"), ("B1", "=SEQUENCE(2)/A1"), ("D1", "=B2"), ("G2", "=1/3")];
    let mut book = blank();
    enter(&mut book, &sheet);
    mode(&mut book, Manual);
    number_format(&mut book, "A3", "0.0");
    number_format(&mut book, "B2", "0.00");
    go(&mut book, SkinIntent::SetDisplayedPrecision);
    assert_eq!(shown(&book, "A3 B1 B2 D1 G2").replace('?', ""), "1.3 0.333333333333333 0.67 0.666666666666667 0.333333333333333");
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(shown(&book, "A3 B2 D1"), "1.3 0.67 0.67");

    let mut book = blank();
    enter(&mut book, &sheet);
    go(&mut book, SkinIntent::SetDisplayedPrecision);
    mode(&mut book, Manual);
    for (cell, code) in [("B2", "0.00"), ("G2", "0.0")] {
        let before = shown(&book, "B2 G2").replace('?', "");
        number_format(&mut book, cell, code);
        assert_eq!(shown(&book, "B2 G2").replace('?', ""), before);
    }
    let before = shown(&book, "D1").replace('?', "");
    go(&mut book, SkinIntent::SetDisplayedPrecision);
    assert_eq!(shown(&book, "B2 D1 G2").replace('?', ""), format!("0.67 {before} 0.3"));
    enter(&mut book, &[("A1", "7")]);
    go(&mut book, SkinIntent::SetDisplayedPrecision);
    assert_eq!(shown(&book, "B2 D1 G2").replace('?', ""), format!("0.67 {before} 0.3"));
    go(&mut book, SkinIntent::Recalculate);
    assert_eq!(shown(&book, "B2 D1 G2"), "0.29 0.29 0.3");
}

/// undo-iteration: a formula that has not been calculated yet starts at zero, also after Undo of a row inserted elsewhere.
/// What the cell held before, or that it held nothing, doesn't count.
#[test]
fn a_counter_that_waits_starts_at_zero_after_an_undone_row() {
    for before in [None, Some("=23+50")] {
        let mut book = blank();
        mode(&mut book, Manual);
        iterate(&mut book, 1);
        enter(&mut book, &before.map(|text| ("A1", text)).into_iter().collect::<Vec<_>>());
        let at = key(&book, "A1");
        let edits = book.prepare_cell_entry(at, "=IFERROR(A1+7,100)").unwrap();
        go(&mut book, SkinIntent::Edit { edits });
        insert_row(&mut book, 10);
        go(&mut book, SkinIntent::Undo);
        for wanted in ["7", "14"] {
            go(&mut book, SkinIntent::Recalculate);
            drain(&mut book);
            assert_eq!(shown(&book, "A1"), wanted, "before: {before:?}");
        }
    }
}

/// A formula typed beside the header of a table makes the table one column wider, also when a calculation that stops
/// after each formula has not come to it yet.
#[test]
fn a_table_grows_for_a_header_formula_while_the_workbook_calculates() {
    use calc_host::{TableChange, WorkbookCommand, WorkBudget};
    let mut book = blank();
    let area = GridArea::new(key(&book, "E1"), key(&book, "G4")).unwrap();
    let change = TableChange::Create { area, name: "Stock".into() };
    let revision = book.host().revision().get();
    go(&mut book, SkinIntent::Command(WorkbookCommand::Table { revision, change }));
    // A volatile formula, calculated before the new one.
    enter(&mut book, &[("A1", "=INDIRECT(\"B1\")")]);
    book.set_calculation_budget(WorkBudget::evaluations(1));
    enter(&mut book, &[("H1", "=1")]);
    drain(&mut book);
    let tables = book.host().model().definitions().tables();
    assert_eq!(tables[0].area, GridArea::new(key(&book, "E1"), key(&book, "H4")).unwrap());
}
