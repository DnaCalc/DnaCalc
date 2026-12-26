//! Changes around a PivotTable that lost cells or showed wrong numbers (review of 25 December 2026, dc-2y7n7). Each case
//! is a small table made here; the numbers follow from its records.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::pivot_filters::{cell, open};
use super::pivot_m5::{commit, refresh, saved, set_layout_full};
use calc_doc_model::{NameScope, SheetEdit, SheetName};
use calc_doc_model::pivot::{PivotCache, PivotTable};
use calc_host::value::{CellKey, CoreRef, ExcelText, GridArea, SheetId};
use calc_host::*;

const ABC: &str = "Key,Val A,10 B,20 C,50";
const PAGE: &str = "Group,Key,Val X,A,10 Y,B,20 X,C,50";

fn table(book: &HostSession) -> PivotTable {
    book.host().model().definitions().pivots().tables().next().unwrap().clone()
}
fn cache(book: &HostSession) -> &PivotCache {
    &book.host().model().definitions().pivots().caches.caches[&table(book).cache_id]
}
fn at(sheet: SheetId, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet, row, column).unwrap()
}
fn shown(book: &HostSession, at: CellKey) -> String {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => match value.core_ref() {
            CoreRef::Error(error) => error.excel_spelling().into(),
            _ => cell(book, at),
        },
        ProjectedValue::Empty => String::new(),
        other => format!("{other:?}"),
    }
}
/// The cells of an area by rows, as `A|10 / B|20`.
fn cells(book: &HostSession, area: GridArea) -> String {
    (area.first().row()..=area.last().row()).map(|row| {
        (area.first().column()..=area.last().column()).map(|column| shown(book, at(area.sheet(), row, column))).collect::<Vec<_>>().join("|")
    }).collect::<Vec<_>>().join(" / ")
}
/// The rows of the first PivotTable under its first line.
fn body(book: &HostSession) -> String {
    cells(book, table(book).area).split_once(" / ").map_or_else(String::new, |(_, body)| body.into())
}
fn run(book: &mut HostSession, intent: SkinIntent) {
    let done = book.dispatch(intent);
    assert!(done.accepted(), "{done:?}");
    while book.has_unfinished_calculation() {
        book.advance_calculation();
    }
}
fn enter(book: &mut HostSession, at: CellKey, text: &str) {
    run(book, SkinIntent::EnterCell { at, text: text.into() });
}
fn again(book: &mut HostSession) -> HostSession {
    let mut book = open(&saved(book));
    run(&mut book, SkinIntent::Recalculate);
    book
}
/// What the last change made, with undo, redo, saving and opening, and a refresh.
fn holds(book: &mut HostSession, look: impl Fn(&HostSession) -> String, before: &str, after: &str) {
    assert_eq!(look(book), after);
    run(book, SkinIntent::Undo);
    assert_eq!(look(book), before, "undone");
    run(book, SkinIntent::Redo);
    assert_eq!(look(book), after, "done again");
    let mut book = again(book);
    assert_eq!(look(&book), after, "opened again");
    refresh(&mut book).unwrap();
    assert_eq!(look(&book), after, "refreshed");
}
/// Records from A60 of the first worksheet, a line for each record.
fn records(book: &mut HostSession, sheet: SheetId, lines: &str) -> GridArea {
    let first = at(sheet, 60, 1);
    let mut last = first;
    for (row, line) in lines.split(' ').enumerate() {
        for (column, text) in line.split(',').enumerate() {
            last = at(sheet, 60 + row as u32, 1 + column as u32);
            if !text.is_empty() {
                enter(book, last, text);
            }
        }
    }
    GridArea::new(first, last).unwrap()
}
/// A PivotTable at A3 of a new worksheet that sums up the last column in these ways, and the worksheet of its records.
fn made(lines: &str, rows: &[u32], columns: &[u32], pages: &[u32], ways: &[&str]) -> (HostSession, SheetId) {
    let mut book = open(include_bytes!("fixtures/pivot/filters/plain.xlsx"));
    let area = table(&book).area;
    run(&mut book, SkinIntent::Edit { edits: vec![CellEdit::Clear { area }] });
    let source = records(&mut book, area.sheet(), lines);
    let fields = PivotFields {
        rows: rows.to_vec(),
        columns: columns.to_vec(),
        values: ways.iter().map(|way| (source.last().column() - 1, (*way).into())).collect(),
        pages: pages.to_vec(),
    };
    let edits = book.prepare_pivot_on_new_sheet(source, area.sheet(), &fields).unwrap().edits;
    commit(&mut book, edits);
    (book, area.sheet())
}
fn arrow(book: &HostSession, field: usize) -> CellKey {
    pivot_arrows(book.host(), table(book).area.sheet()).into_iter().find(|arrow| arrow.fields.contains(&field)).unwrap().at
}
fn tick(book: &mut HostSession, field: usize, items: &[usize]) {
    let edits = prepare_pivot_filter(book.host(), arrow(book, field), field, items).unwrap().unwrap();
    commit(book, edits);
}
fn rule(book: &mut HostSession, field: usize, rule: PivotRule) {
    let edits = prepare_pivot_rule(book.host(), arrow(book, field), field, Some(rule)).unwrap().unwrap();
    commit(book, edits);
}
fn top(items: &str) -> PivotRule {
    PivotRule::Top { measure: 0, by: PivotTop::Items, smallest: false, amount: items.into() }
}
fn equals(text: &str) -> PivotRule {
    PivotRule::Label(PivotCondition { test: PivotTest::Equal, operand: text.into(), upper: None, whole_days: false })
}
fn show(book: &mut HostSession, measure: u32, kind: PivotShowAs, item: Option<u32>) {
    let change = PivotValueChange { show: Some((kind, Some(0), item.map(PivotBaseItem::Item))), ..Default::default() };
    let edits = prepare_pivot_value(book.host(), table(book).area.first(), measure, &change).unwrap();
    commit(book, edits);
}
fn edit_axis(book: &mut HostSession, sheet: SheetId, axis: Axis, change: AxisChange, first: u32, count: u32) -> bool {
    book.dispatch(SkinIntent::EditAxis(AxisEdit::new(sheet, axis, change, first, count).unwrap())).accepted()
}
fn move_to(book: &mut HostSession, destination: &str) -> bool {
    let table = table(book);
    book.dispatch(SkinIntent::Command(WorkbookCommand::PivotMove {
        sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part, destination: destination.into(),
    })).accepted()
}

/// The left table loses both fields; the frame that stands for it would take in a cell of the person's.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_refresh_that_empties_a_table_leaves_the_cells_beside_it() {
    let mut book = open(include_bytes!("fixtures/pivot/ww11-shared-cache/before.xlsx"));
    let source = book.host().sheets().iter().find(|sheet| sheet.name().text().to_string_lossy() == "Source").unwrap().id();
    let own = at(table(&book).area.sheet(), 15, 3);
    enter(&mut book, own, "mine");
    for column in [4, 1] {
        assert!(edit_axis(&mut book, source, Axis::Columns, AxisChange::Delete, column, 1));
    }
    refresh(&mut book).unwrap();
    let look = |book: &HostSession| format!("{} {} {}", shown(book, own), shown(book, table(book).area.first()), table(book).collapsed);
    assert_eq!(look(&book), "mine #SPILL! true");
    let mut opened = again(&mut book);
    assert_eq!(look(&opened), "mine #SPILL! true");
    // The empty frame appears when there is room.
    enter(&mut opened, own, "");
    assert_eq!((table(&opened).collapsed, table(&opened).area.row_count()), (false, 18));
    run(&mut book, SkinIntent::Undo);
    assert_eq!(shown(&book, own), "mine");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__no_row_comes_between_a_table_and_its_report_filters() {
    let (mut book, _) = made(PAGE, &[1], &[], &[0], &["sum"]);
    let sheet = table(&book).area.sheet();
    enter(&mut book, at(sheet, 2, 2), "mine");
    let look = |book: &HostSession| cells(book, GridArea::new(at(sheet, 1, 1), at(sheet, 5, 2)).unwrap());
    let before = look(&book);
    for row in [2, 3, 4] {
        assert!(!edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Insert, row, 1), "{row}");
        assert_eq!(look(&book), before);
    }
    // The table alone can't go, the table with its filters can.
    assert!(!edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Delete, 3, 5));
    assert!(edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Insert, 1, 1));
    assert_eq!(arrow(&book, 0), at(sheet, 2, 2));
    assert_eq!(shown(&book, at(sheet, 2, 2)), "(All)");
    assert!(edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Delete, 2, 8));
    assert_eq!(book.host().model().definitions().pivots().tables().count(), 0);
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__the_numbers_of_a_table_move_with_its_rows() {
    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    let sheet = table(&book).area.sheet();
    enter(&mut book, at(sheet, 1, 5), "=B7+1");
    let look = |book: &HostSession| cells(book, GridArea::new(at(sheet, 3, 1), at(sheet, 8, 2)).unwrap());
    let before = "Row Labels|Sum of Val / A|10 / B|20 / C|50 / Grand Total|80 / |";
    let after = "| / Row Labels|Sum of Val / A|10 / B|20 / C|50 / Grand Total|80";
    assert!(edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Insert, 2, 1));
    assert_eq!(shown(&book, at(sheet, 1, 5)), "81");
    let look_at = |book: &HostSession| {
        let sheet = table(book).area.sheet();
        cells(book, GridArea::new(at(sheet, 3, 1), at(sheet, 8, 2)).unwrap())
    };
    assert_eq!(look(&book), after);
    holds(&mut book, look_at, before, after);
    // A formula reads the cells where they stand now.
    enter(&mut book, at(sheet, 1, 6), "=B8+B3");
    assert_eq!(shown(&book, at(sheet, 1, 6)), "80");
    assert!(edit_axis(&mut book, sheet, Axis::Columns, AxisChange::Insert, 1, 2));
    assert_eq!(shown(&book, at(sheet, 8, 4)), "80");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__nothing_of_a_deleted_table_stays() {
    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    let sheet = table(&book).area.sheet();
    assert!(edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Delete, 3, 5));
    let look = |book: &HostSession| cells(book, GridArea::new(at(sheet, 3, 1), at(sheet, 7, 2)).unwrap());
    assert_eq!(look(&book), "| / | / | / | / |");
    enter(&mut book, at(sheet, 4, 2), "123");
    enter(&mut book, at(sheet, 1, 6), "=B4+1");
    assert_eq!((shown(&book, at(sheet, 4, 2)), shown(&book, at(sheet, 1, 6))), ("123".into(), "124".into()));
    for _ in 0..3 {
        run(&mut book, SkinIntent::Undo);
    }
    assert_eq!(look(&book), "Row Labels|Sum of Val / A|10 / B|20 / C|50 / Grand Total|80");
}

/// A moved table takes its first cell, whatever that holds, and no other filled cell (Excel 16.0.20625,
/// pivot-edges.tsv).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_table_moves_onto_a_filled_first_cell_only() {
    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    let sheet = table(&book).area.sheet();
    enter(&mut book, at(sheet, 10, 4), "mine");
    assert!(move_to(&mut book, "D9"));
    assert_eq!((shown(&book, at(sheet, 10, 4)), shown(&book, at(sheet, 9, 4))), ("mine".into(), "#SPILL!".into()));
    assert!(move_to(&mut book, "A3"));
    assert_eq!(body(&book), "A|10 / B|20 / C|50 / Grand Total|80");
    assert!(move_to(&mut book, "D10"));
    holds(&mut book, |book| shown(book, at(table(book).area.sheet(), 10, 4)), "mine", "Row Labels");
    assert_eq!(body(&book), "A|10 / B|20 / C|50 / Grand Total|80");
}

/// A value compared with an item that the table no longer shows is #N/A in every row, and in the total when the item
/// was unticked (Excel 16.0.20625, pivot-edges.tsv).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_value_compared_with_an_absent_item_is_not_available() {
    let before = "A|-10 / B| / C|30 / Grand Total|";
    let compared = || {
        let (mut book, source) = made(ABC, &[0], &[], &[], &["sum"]);
        show(&mut book, 0, PivotShowAs::Difference, Some(1));
        (book, source)
    };
    let (mut book, _) = compared();
    rule(&mut book, 0, top("1"));
    holds(&mut book, body, before, "C|#N/A / Grand Total|");

    let (mut book, _) = compared();
    tick(&mut book, 0, &[0, 2]);
    holds(&mut book, body, before, "A|#N/A / C|#N/A / Grand Total|#N/A");

    let (mut book, source) = compared();
    enter(&mut book, at(source, 62, 1), "Z");
    refresh(&mut book).unwrap();
    holds(&mut book, body, before, "A|#N/A / C|#N/A / Z|#N/A / Grand Total|");
    let listed = |book: &HostSession| table(book).fields[0].items.iter().map(|item| (item.index, item.missing)).collect::<Vec<_>>();
    assert_eq!(listed(&book), [(Some(0), false), (Some(1), true), (Some(2), false), (Some(3), false), (None, false)]);
    assert_eq!(table(&book).data_fields[0].attributes["baseItem"], "1");
    // The table still knows the item, and finds it again.
    enter(&mut book, at(source, 62, 1), "B");
    refresh(&mut book).unwrap();
    assert_eq!(body(&book), before);

    let (mut book, source) = compared();
    enter(&mut book, at(source, 60, 1), "Other");
    refresh(&mut book).unwrap();
    let look = |book: &HostSession| cells(book, table(book).area);
    holds(&mut book, look, "Row Labels|Sum of Val / A|-10 / B| / C|30 / Grand Total|", "Sum of Val / 80");
}

/// The remaining answers of pivot-edges.tsv: columns inside a filtered table, a number beside the same number as text,
/// and an error in the totals of values on the rows.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__more_edges_that_excel_answered() {
    let (mut book, source) = made(PAGE, &[1], &[], &[0], &["sum"]);
    let sheet = table(&book).area.sheet();
    assert!(!edit_axis(&mut book, sheet, Axis::Columns, AxisChange::Insert, 2, 1));
    assert!(!edit_axis(&mut book, sheet, Axis::Rows, AxisChange::Delete, 2, 1));
    // The chosen item loses its last record.
    tick(&mut book, 0, &[1]);
    enter(&mut book, at(source, 62, 1), "X");
    refresh(&mut book).unwrap();
    assert_eq!((shown(&book, at(sheet, 1, 2)), body(&book)), ("X".into(), "A|10 / B|20 / C|50 / Grand Total|80".into()));

    let (mut book, _) = made("Key,Val 5,10 '5,20 7,50", &[0], &[], &[], &["sum"]);
    assert_eq!(body(&book), "5|10 / 7|50 / 5|20 / Grand Total|80");
    let place = at(table(&book).area.sheet(), 60, 12);
    for (item, value) in [("5", "10"), ("\"5\"", "20")] {
        enter(&mut book, place, &format!("=GETPIVOTDATA(\"Sum of Val\",$A$3,\"Key\",{item})"));
        assert_eq!(shown(&book, place), value);
    }

    let (book, _) = made("Key,Val A,10 A,=NA() B,20", &[0], &[], &[], &["sum", "count"]);
    assert_eq!(body(&book), "A|#N/A|2 / B|20|1 / Grand Total|#N/A|#N/A");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__each_value_column_has_its_own_calculation() {
    for (kind, second) in [
        (PivotShowAs::RankDescending, ["3", "2", "1", ""]),
        (PivotShowAs::PercentOfRunningTotal, ["0.125", "0.375", "1", ""]),
        (PivotShowAs::PercentOfParentRow, ["0.125", "0.25", "0.625", "1"]),
        (PivotShowAs::RunningTotal, ["10", "30", "80", ""]),
        (PivotShowAs::PercentOfTotal, ["0.125", "0.25", "0.625", "1"]),
    ] {
        let (mut book, _) = made(ABC, &[0], &[], &[], &["sum", "sum"]);
        let rows = |second: [&str; 4]| {
            ["A|10", "B|20", "C|50", "Grand Total|80"].iter().zip(second).map(|(first, second)| format!("{first}|{second}"))
                .collect::<Vec<_>>().join(" / ")
        };
        show(&mut book, 1, kind, None);
        holds(&mut book, body, &rows(["10", "20", "50", "80"]), &rows(second));
        // The calculation of the first column stays there too.
        let (mut book, _) = made(ABC, &[0], &[], &[], &["sum", "sum"]);
        show(&mut book, 0, kind, None);
        let first = ["A", "B", "C", "Grand Total"].iter().zip(second).zip(["10", "20", "50", "80"])
            .map(|((label, first), second)| format!("{label}|{first}|{second}")).collect::<Vec<_>>().join(" / ");
        assert_eq!(body(&book), first);
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_running_total_follows_its_field_when_the_source_changes() {
    let (mut book, source) = made("RowKey,ColKey,Val A,X,10 A,Y,20 B,X,50 B,Y,70", &[0], &[1], &[], &["sum"]);
    show(&mut book, 0, PivotShowAs::RunningTotal, None);
    let look = |book: &HostSession| body(book).split_once(" / ").unwrap().1.to_owned();
    let expected = "A|10|20|30 / B|60|90|150 / Grand Total|||";
    assert_eq!(look(&book), expected);
    records(&mut book, source, "ColKey,RowKey,Val X,A,10 Y,A,20 X,B,50 Y,B,70");
    refresh(&mut book).unwrap();
    holds(&mut book, look, expected, expected);
    // Without the column of the base field the value is shown as it is again (pivot-edges.tsv).
    enter(&mut book, at(source, 60, 2), "Other");
    refresh(&mut book).unwrap();
    holds(&mut book, body, "Row Labels|X|Y|Grand Total / A|10|20|30 / B|60|90|150 / Grand Total|||", "|X|Y|Grand Total / Sum of Val|60|90|150");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_value_stays_compared_with_its_item() {
    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    show(&mut book, 0, PivotShowAs::Difference, Some(0));
    let sorted = PivotSort::Sorted { descending: true, by: None };
    let edits = prepare_pivot_sort(book.host(), arrow(&book, 0), 0, sorted).unwrap().unwrap();
    commit(&mut book, edits);
    holds(&mut book, body, "A| / B|10 / C|40 / Grand Total|", "C|40 / B|10 / A| / Grand Total|");

    let (mut book, source) = made(ABC, &[0], &[], &[], &["sum"]);
    show(&mut book, 0, PivotShowAs::Difference, Some(1));
    enter(&mut book, at(source, 61, 1), "Z");
    refresh(&mut book).unwrap();
    holds(&mut book, body, "A|-10 / B| / C|30 / Grand Total|", "B| / C|30 / Z|-10 / Grand Total|");

    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    show(&mut book, 0, PivotShowAs::Difference, Some(1));
    rule(&mut book, 0, top("2"));
    holds(&mut book, body, "A|-10 / B| / C|30 / Grand Total|", "B| / C|30 / Grand Total|");
    // Without the filter the item is still the same one.
    let edits = prepare_pivot_rule(book.host(), arrow(&book, 0), 0, None).unwrap().unwrap();
    commit(&mut book, edits);
    assert_eq!(body(&book), "A|-10 / B| / C|30 / Grand Total|");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_filter_counts_two_spellings_as_the_one_item_they_are() {
    let (mut book, _) = made("Key,Val abc,30 ABC,30 DEF,40", &[0], &[], &[], &["sum"]);
    rule(&mut book, 0, top("1"));
    holds(&mut book, body, "abc|60 / DEF|40 / Grand Total|100", "abc|60 / Grand Total|60");
    let value = at(table(&book).area.sheet(), 4, 2);
    assert_eq!(pivot_detail(book.host(), value).unwrap().rows.len(), 2);

    let (mut book, _) = made("Key,Val abc,10 ABC,90 DEF,40", &[0], &[], &[], &["sum"]);
    rule(&mut book, 0, equals("DEF"));
    holds(&mut book, body, "abc|100 / DEF|40 / Grand Total|140", "DEF|40 / Grand Total|40");

    // Under another field, where each spelling has records of its own.
    let (mut book, _) = made("Group,Key,Val X,abc,10 Y,ABC,90 Y,DEF,40", &[0, 1], &[], &[], &["sum"]);
    rule(&mut book, 1, equals("abc"));
    holds(&mut book, body, "X|10 / abc|10 / Y|130 / abc|90 / DEF|40 / Grand Total|140", "X|10 / abc|10 / Y|90 / abc|90 / Grand Total|100");

    // A number and the same number as text are two items.
    let (mut book, _) = made("Key,Val 5,10 '5,20 7,50", &[0], &[], &[], &["sum"]);
    rule(&mut book, 0, top("2"));
    assert_eq!(body(&book), "7|50 / 5|20 / Grand Total|70");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_named_source_keeps_its_own_name() {
    let named = |book: &mut HostSession, scope: NameScope, text: String| {
        commit(book, vec![CellEdit::SetName { name: "Records".into(), scope, formula: Some(text) }]);
    };
    let name_of = |book: &HostSession, sheet: SheetId| book.host().model().sheet_by_id(sheet).unwrap().name().text().to_string_lossy();
    // A name of the output's worksheet for cells of another one.
    let (mut book, source) = made(ABC, &[0], &[], &[], &["sum"]);
    let output = table(&book).area.sheet();
    let (records, own) = (name_of(&book, source), name_of(&book, output));
    named(&mut book, NameScope::Sheet(output), format!("'{records}'!$A$60:$B$61"));
    let wanted = PivotRecords::Named { text: format!("'{own}'!Records"), at: at(source, 60, 1) };
    let edits = prepare_pivot_source(book.host(), table(&book).area.first(), wanted).unwrap();
    commit(&mut book, edits);
    assert_eq!((cache(&book).source_sheet.clone(), cache(&book).source_name.clone()), (Some(own), Some("Records".into())));
    named(&mut book, NameScope::Sheet(output), format!("'{records}'!$A$60:$B$63"));
    refresh(&mut book).unwrap();
    holds(&mut book, body, "A|10 / Grand Total|10", "A|10 / B|20 / C|50 / Grand Total|80");

    // The workbook's name, when the output's worksheet later gets one like it.
    let (mut book, source) = made(ABC, &[0], &[], &[], &["sum"]);
    let output = table(&book).area.sheet();
    named(&mut book, NameScope::Workbook, format!("'{records}'!$A$60:$B$63"));
    let wanted = PivotRecords::Named { text: "Records".into(), at: at(source, 60, 1) };
    let edits = prepare_pivot_source(book.host(), table(&book).area.first(), wanted).unwrap();
    commit(&mut book, edits);
    named(&mut book, NameScope::Sheet(output), format!("'{records}'!$A$60:$B$61"));
    enter(&mut book, at(source, 61, 2), "15");
    refresh(&mut book).unwrap();
    holds(&mut book, body, "A|10 / B|20 / C|50 / Grand Total|80", "A|15 / B|20 / C|50 / Grand Total|85");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__an_error_stands_in_the_same_totals_without_headers() {
    let (mut book, _) = made("Key,Val A,10 A,=NA() B,20", &[0], &[], &[], &["sum", "count", "countNums"]);
    let expected = "A|#N/A|2|1 / B|20|1|1 / Grand Total|#N/A|#N/A|#N/A";
    let mut settings = pivot_settings(&table(&book));
    settings.field_headers = false;
    let edits = prepare_pivot_settings(book.host(), table(&book).area.first(), &settings).unwrap();
    commit(&mut book, edits);
    holds(&mut book, body, expected, expected);
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__getpivotdata_reads_a_date_after_opening() {
    let mut book = open(include_bytes!("fixtures/pivot/filters/mixed-dates-rows.xlsx"));
    refresh(&mut book).unwrap();
    let place = at(table(&book).area.sheet(), 60, 12);
    enter(&mut book, place, "=GETPIVOTDATA(\"Sum of N\",$A$3,\"When\",\"12/18/2026\")");
    assert_eq!(shown(&book, place), "33");
    assert_eq!(shown(&again(&mut book), place), "33");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_text_like_an_escape_survives_saving() {
    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    let label = at(table(&book).area.sheet(), 4, 1);
    enter(&mut book, label, "_x0041_");
    rule(&mut book, 0, equals("_x0041_"));
    let look = |book: &HostSession| format!("{} {}", body(book), table(book).fields[0].items[0].caption.as_deref().unwrap_or_default());
    holds(&mut book, look, "_x0041_|10 / B|20 / C|50 / Grand Total|80 _x0041_", "_x0041_|10 / Grand Total|10 _x0041_");

    let (mut book, source) = made(ABC, &[0], &[], &[], &["sum"]);
    let name = SheetName::new(ExcelText::from_interop_assignment("_x0041_")).unwrap();
    run(&mut book, SkinIntent::Edit { edits: vec![CellEdit::Sheet(SheetEdit::Rename { sheet: source, name })] });
    enter(&mut book, at(source, 61, 2), "100");
    let mut opened = again(&mut book);
    refresh(&mut opened).unwrap();
    assert_eq!(body(&opened), "A|100 / B|20 / C|50 / Grand Total|170");

    // The captions of the options window.
    let mut settings = pivot_settings(&table(&book));
    settings.empty = Some("_x0042_".into());
    let edits = prepare_pivot_settings(book.host(), table(&book).area.first(), &settings).unwrap();
    commit(&mut book, edits);
    assert_eq!(pivot_settings(&table(&again(&mut book))).empty.as_deref(), Some("_x0042_"));
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_report_filter_leaves_nothing_above_a_table_without_room() {
    let (mut book, _) = made(PAGE, &[1], &[], &[0], &["sum"]);
    tick(&mut book, 0, &[1]);
    let look = |book: &HostSession| {
        let sheet = table(book).area.sheet();
        cells(book, GridArea::new(at(sheet, 1, 1), at(sheet, 7, 2)).unwrap())
    };
    let below = at(table(&book).area.sheet(), 6, 1);
    enter(&mut book, below, "mine");
    let chosen = look(&book);
    assert!(chosen.starts_with("Group|Y / | / Row Labels|Sum of Val / B|20 / Grand Total|20 / mine|"), "{chosen}");
    tick(&mut book, 0, &[0, 1]);
    let blocked = "| / | / #SPILL!| / | / | / mine| / |";
    assert_eq!(look(&book), blocked);
    run(&mut book, SkinIntent::Undo);
    assert_eq!(look(&book), chosen);
    run(&mut book, SkinIntent::Redo);
    assert_eq!(look(&book), blocked);
    let mut opened = again(&mut book);
    assert_eq!(look(&opened), blocked);
    for book in [&mut book, &mut opened] {
        let below = at(table(book).area.sheet(), 6, 1);
        enter(book, below, "");
        assert_eq!(look(book), "Group|(All) / | / Row Labels|Sum of Val / A|10 / B|20 / C|50 / Grand Total|80");
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__an_empty_frame_without_room_comes_back_after_opening() {
    let (mut book, _) = made(ABC, &[0], &[], &[], &["sum"]);
    let below = at(table(&book).area.sheet(), 12, 1);
    enter(&mut book, below, "mine");
    set_layout_full(&mut book, vec![], vec![], vec![], Some(vec![])).unwrap();
    let mut opened = again(&mut book);
    for book in [&mut book, &mut opened] {
        let first = table(book).area.first();
        assert_eq!((shown(book, first), table(book).collapsed), ("#SPILL!".into(), true));
        enter(book, at(first.sheet(), 12, 1), "");
        assert_eq!((shown(book, first), table(book).collapsed), (String::new(), false));
        assert_eq!(table(book).area, GridArea::new(first, at(first.sheet(), 20, 3)).unwrap());
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__numbers_with_a_blank_are_numbers() {
    let (mut book, _) = made("Key,Val A,10 B, C,20", &[0], &[], &[], &["sum"]);
    assert!(pivot_field_is_numeric(cache(&book), 1));
    let opened = again(&mut book);
    assert!(pivot_field_is_numeric(cache(&opened), 1));
    let (book, _) = made("Key,Val A,10 B,x C,20", &[0], &[], &[], &["sum"]);
    assert!(!pivot_field_is_numeric(cache(&book), 1));
}

/// The first cell of the PivotTable with this text.
fn find(book: &HostSession, text: &str) -> CellKey {
    let area = table(book).area;
    (area.first().row()..=area.last().row())
        .flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| at(area.sheet(), row, column)))
        .find(|cell| shown(book, *cell) == text).unwrap_or_else(|| panic!("no {text}"))
}

/// A change of the items from the label with this text, over the labels of `areas` besides.
fn change_items(book: &mut HostSession, label: &str, others: &[&str], change: PivotItemEdit) -> Result<bool, String> {
    let label = find(book, label);
    let others: Vec<_> = others.iter().map(|text| GridArea::cell(find(book, text))).collect();
    let edits = prepare_pivot_items(book.host(), label, &others, change)?;
    let changes = edits.is_some();
    if let Some(edits) = edits {
        commit(book, edits);
    }
    Ok(changes)
}

const PLACES: &str = "Region,Product,Val East,Nuts,1 East,Tea,2 North,Nuts,4 West,Milk,8 West,Tea,16";

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__an_item_moves_from_its_label() {
    use PivotItemEdit::Move;
    let (mut book, _) = made(PLACES, &[0], &[], &[], &["sum"]);
    let start = "East|3 / North|4 / West|24 / Grand Total|31";
    assert_eq!(body(&book), start);
    assert!(change_items(&mut book, "West", &[], Move(PivotItemMove::Beginning)).unwrap());
    holds(&mut book, body, start, "West|24 / East|3 / North|4 / Grand Total|31");
    assert!(change_items(&mut book, "West", &[], Move(PivotItemMove::Forward)).unwrap());
    assert_eq!(body(&book), "East|3 / West|24 / North|4 / Grand Total|31");
    // An item that is hidden is no place: West goes past North, which then stands between them.
    assert!(change_items(&mut book, "North", &[], PivotItemEdit::Hide).unwrap());
    assert!(!change_items(&mut book, "West", &[], Move(PivotItemMove::Forward)).unwrap());
    assert!(change_items(&mut book, "West", &[], Move(PivotItemMove::Back)).unwrap());
    assert_eq!(body(&book), "West|24 / East|3 / Grand Total|27");
    let label = |book: &HostSession, text: &str| pivot_item_label(book.host(), find(book, text));
    let east = label(&book, "East").unwrap();
    assert_eq!((east.name.as_str(), east.expanded, east.moves, east.filtered), ("East", None, (true, false), true));
    assert_eq!(label(&book, "Grand Total"), None);
    // Moving ends the sort, which has turned the items round before.
    let edits = prepare_pivot_sort_from(book.host(), find(&book, "East"), true).unwrap().unwrap();
    commit(&mut book, edits);
    assert_eq!(body(&book), "West|24 / East|3 / Grand Total|27");
    assert_eq!(label(&book, "East").unwrap().moves, (true, false));
    assert!(change_items(&mut book, "East", &[], Move(PivotItemMove::Back)).unwrap());
    assert_eq!(body(&book), "East|3 / West|24 / Grand Total|27");
    let field = &table(&book).fields[0];
    assert!(!field.attributes.contains_key("sortType") && field.sort_measure.is_none());
}

/// Up and Down put an item at the place that its shown neighbour has in the order from before the sort: Pears goes to the
/// place of Apples, which was the first (Excel 16.0.20729, 20 cases).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__moving_an_item_ends_a_sort_by_a_value() {
    let (mut book, _) = made("Region,Product,Val East,Apples,2 East,Pears,1 East,Plums,3 North,Apples,1 North,Pears,3 North,Plums,2", &[0, 1], &[], &[], &["sum"]);
    let edits = prepare_pivot_sort_from(book.host(), {
        let label = find(&book, "Apples");
        at(label.sheet(), label.row(), table(&book).area.last().column())
    }, false).unwrap().unwrap();
    commit(&mut book, edits);
    assert_eq!(body(&book), "East|6 / Pears|1 / Apples|2 / Plums|3 / North|6 / Apples|1 / Plums|2 / Pears|3 / Grand Total|12");
    assert_eq!(pivot_item_label(book.host(), find(&book, "Pears")).unwrap().moves, (false, true));
    assert!(change_items(&mut book, "Pears", &[], PivotItemEdit::Move(PivotItemMove::Forward)).unwrap());
    assert_eq!(body(&book), "East|6 / Pears|1 / Apples|2 / Plums|3 / North|6 / Pears|3 / Apples|1 / Plums|2 / Grand Total|12");
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__the_chosen_items_stay_or_go() {
    let (mut book, _) = made(PLACES, &[0, 1], &[], &[], &["sum"]);
    let start = "East|3 / Nuts|1 / Tea|2 / North|4 / Nuts|4 / West|24 / Milk|8 / Tea|16 / Grand Total|31";
    assert_eq!(body(&book), start);
    // Labels of another field among the chosen cells do not count.
    assert!(change_items(&mut book, "East", &["West", "Milk"], PivotItemEdit::Keep).unwrap());
    holds(&mut book, body, start, "East|3 / Nuts|1 / Tea|2 / West|24 / Milk|8 / Tea|16 / Grand Total|27");
    assert!(change_items(&mut book, "Tea", &[], PivotItemEdit::Hide).unwrap());
    assert_eq!(body(&book), "East|1 / Nuts|1 / West|8 / Milk|8 / Grand Total|9");
    // The last ones cannot go.
    assert!(change_items(&mut book, "East", &["West"], PivotItemEdit::Hide).is_err());
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__a_whole_field_collapses() {
    let (mut book, _) = made(PLACES, &[0, 1], &[], &[], &["sum"]);
    let start = "East|3 / Nuts|1 / Tea|2 / North|4 / Nuts|4 / West|24 / Milk|8 / Tea|16 / Grand Total|31";
    assert!(!change_items(&mut book, "North", &[], PivotItemEdit::ExpandField(true)).unwrap());
    assert!(change_items(&mut book, "North", &[], PivotItemEdit::ExpandField(false)).unwrap());
    holds(&mut book, body, start, "East|3 / North|4 / West|24 / Grand Total|31");
    assert!(change_items(&mut book, "West", &[], PivotItemEdit::ExpandField(true)).unwrap());
    assert_eq!(body(&book), start);
    // On an item of the innermost field it takes the field above, and Expand has nothing to show.
    assert!(change_items(&mut book, "Tea", &[], PivotItemEdit::ExpandField(true)).is_err());
    assert!(change_items(&mut book, "Tea", &[], PivotItemEdit::ExpandField(false)).unwrap());
    assert_eq!(body(&book), "East|3 / North|4 / West|24 / Grand Total|31");
}

/// Expand to and Collapse to, in all the cases that Excel 16.0.20729 was asked: three row fields A, B and C, from a label of
/// each, with everything open, with B closed and with A closed.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__items_open_and_close_down_to_a_field() {
    const ALL: &str = "ax bx cx cy by cx cy ay bx cx cy by cx cy";
    const B_CLOSED: &str = "ax bx by ay bx by";
    const A1_CLOSED: &str = "ax ay bx cx cy by cx cy";
    const B1_CLOSED: &str = "ax bx by cx cy ay bx by cx cy";
    // What is closed at the start, the label, and what shows after Collapse Entire Field and after To A, B and C.
    let cases = [
        ("", "ax", ["ax ay", A1_CLOSED, B_CLOSED, ALL]),
        ("", "bx", [B_CLOSED, A1_CLOSED, B1_CLOSED, ALL]),
        ("", "cx", [B_CLOSED, A1_CLOSED, B1_CLOSED, ALL]),
        ("bx", "ax", ["ax ay", "ax ay bx by", B_CLOSED, ALL]),
        ("bx", "bx", [B_CLOSED, "ax ay bx by", B_CLOSED, "ax bx cx cy by ay bx cx cy by"]),
        ("ax", "ax", ["ax ay", "ax ay", "ax bx by ay", "ax bx cx cy by cx cy ay"]),
    ];
    let shown = |book: &HostSession| {
        body(book).split(" / ").map(|line| line.split('|').next().unwrap()).filter(|label| *label != "Grand Total").collect::<Vec<_>>().join(" ")
    };
    let rows: Vec<String> = ["ax", "ay"].iter().flat_map(|a| ["bx", "by"].iter().flat_map(move |b| ["cx", "cy"].map(|c| format!("{a},{b},{c},1")))).collect();
    let source = format!("A,B,C,V {}", rows.join(" "));
    for (closed, label, expected) in cases {
        for (step, expected) in expected.into_iter().enumerate() {
            let (mut book, _) = made(&source, &[0, 1, 2], &[], &[], &["sum"]);
            assert_eq!(shown(&book), ALL);
            if !closed.is_empty() {
                assert!(change_items(&mut book, closed, &[], PivotItemEdit::ExpandField(false)).unwrap());
            }
            let edit = if step == 0 { PivotItemEdit::ExpandField(false) } else { PivotItemEdit::To(step as u32 - 1) };
            let was = shown(&book);
            assert_eq!(change_items(&mut book, label, &[], edit).unwrap(), was != expected, "{closed} {label} {step}");
            assert_eq!(shown(&book), expected, "{closed} {label} {step}");
        }
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__the_name_of_a_value_field_sorts_the_rows() {
    let (mut book, _) = made(PLACES, &[0], &[], &[], &["sum"]);
    let name = find(&book, "Sum of Val");
    let sort = |book: &HostSession, at: CellKey| pivot_cell(book.host(), at).unwrap().sort.map(|sort| (sort.field, sort.content, sort.sorted));
    assert_eq!(sort(&book, name), Some((0, ColumnContent::Number, None)));
    let edits = prepare_pivot_sort_from(book.host(), name, true).unwrap().unwrap();
    commit(&mut book, edits);
    assert_eq!(body(&book), "West|24 / North|4 / East|3 / Grand Total|31");
    assert_eq!(sort(&book, name), Some((0, ColumnContent::Number, Some(true))));
    // With two row fields there is nothing to sort.
    let (book, _) = made(PLACES, &[0, 1], &[], &[], &["sum"]);
    assert_eq!(sort(&book, find(&book, "Sum of Val")), None);
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn dc_2y7n7__the_name_of_one_of_several_value_fields_puts_these_in_order() {
    let (mut book, _) = made(PLACES, &[0], &[], &[], &["sum", "count"]);
    let sum = find(&book, "Sum of Val");
    let cell = pivot_cell(book.host(), sum).unwrap();
    assert_eq!((cell.value, cell.heading, cell.sort.map(|sort| sort.sorted)), (Some(0), true, Some(Some(true))));
    // They stand from Z to A already.
    assert_eq!(prepare_pivot_sort_from(book.host(), sum, true).unwrap(), None);
    let start = "East|3|2 / North|4|1 / West|24|2 / Grand Total|31|5";
    assert_eq!(body(&book), start);
    let edits = prepare_pivot_sort_from(book.host(), sum, false).unwrap().unwrap();
    commit(&mut book, edits);
    holds(&mut book, body, start, "East|2|3 / North|1|4 / West|2|24 / Grand Total|5|31");
    assert!(!table(&book).fields.iter().any(|field| field.attributes.contains_key("sortType")));
}
