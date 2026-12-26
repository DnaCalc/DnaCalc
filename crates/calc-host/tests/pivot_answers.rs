//! PivotTables beside Excel 16.0.20625's own steps (dc-2y7n7): `fixtures/pivot/move/dc-2y7n7-seven.tsv` holds, for each
//! step, the cells around the table as `cell=text` or `cell=formula>text`. Every test starts from Excel's `P_q1sort`.

use super::pivot_filters::{cell, open};
use super::pivot_m5::saved;
use calc_host::value::{CellKey, CoreRef, GridArea, SheetId};
use calc_host::{
    CellEdit, CellInput, HostSession, PivotRule, PivotSort, PivotValueField, ProjectedValue, ProjectionRequest, SkinIntent,
    WorkbookCommand, project,
};

const NAME: &str = "P_q1sort";

fn table(book: &HostSession) -> calc_doc_model::pivot::PivotTable {
    book.host().model().definitions().pivots().tables().find(|table| table.name == NAME).unwrap().clone()
}

fn named(at: CellKey) -> String {
    format!("{}{}", char::from(b'A' + (at.column() - 1) as u8), at.row())
}

fn at(sheet: SheetId, name: &str) -> CellKey {
    CellKey::new(sheet, name[1..].parse().unwrap(), u32::from(name.as_bytes()[0] - b'A') + 1).unwrap()
}

fn area(sheet: SheetId, first: &str, last: &str) -> GridArea {
    GridArea::new(at(sheet, first), at(sheet, last)).unwrap()
}

/// The table's range when it stands on `sheet`, and the cells of A1:H30 there, in the form of the table of answers.
fn cells(book: &HostSession, sheet: SheetId) -> Vec<String> {
    let mut shown: Vec<String> = (1..=30).flat_map(|row| (1..=8).map(move |column| CellKey::new(sheet, row, column).unwrap()))
        .filter_map(|at| {
            let value = match project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap().cells()[0].value() {
                ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => match value.core_ref() {
                    CoreRef::Error(error) => error.excel_spelling().to_string(),
                    _ => cell(book, at),
                },
                _ => cell(book, at),
            };
            let formula = match book.host().model().cell(at) {
                Some(CellInput::Formula(formula)) => format!("={}>", formula.text().to_string_lossy().trim_start_matches('=').replace("_xlfn.", "")),
                _ => String::new(),
            };
            (!value.is_empty() || !formula.is_empty()).then(|| format!("{}={formula}{value}", named(at)))
        }).collect();
    shown.sort();
    let place = table(book).area;
    if place.sheet() == sheet {
        let range = if place.cell_count() == 1 { named(place.first()) } else { format!("{}:{}", named(place.first()), named(place.last())) };
        shown.insert(0, range);
    }
    shown
}

/// Excel's cells after `step` of `case`, after the table's range when Excel's answer has it.
fn excel(case: &str, step: &str) -> Vec<String> {
    let line = include_str!("fixtures/pivot/move/dc-2y7n7-seven.tsv").lines()
        .map(|line| line.split('\t').collect::<Vec<_>>()).find(|line| line[0] == case && line[1] == step).unwrap();
    let mut cells: Vec<String> = line[6].split(" | ").map(str::to_owned).collect();
    cells.sort();
    if line[3].starts_with(char::is_uppercase) {
        cells.insert(0, line[3].to_owned());
    }
    cells
}

/// A workbook with Excel's table of Sum of Amount by Region from A5.
fn start() -> (HostSession, SheetId) {
    let book = open(include_bytes!("fixtures/pivot/move/dc-2y7n7-sort-filter.xlsx"));
    let sheet = table(&book).area.sheet();
    (book, sheet)
}

/// Fields: 0 Region, 1 Product, 2 Quarter, 3 Amount, 4 Qty; -2 is Values.
fn lay(book: &mut HostSession, rows: &[i32], columns: &[i32], values: &[(Option<u32>, u32)], pages: &[u32]) {
    let table = table(book);
    run(book, SkinIntent::Command(WorkbookCommand::PivotSetLayout {
        sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part,
        rows: rows.to_vec(), columns: columns.to_vec(), pages: pages.to_vec(),
        values: Some(values.iter().map(|&(existing, field)| PivotValueField {
            existing, field, subtotal: "sum".into(), caption: String::new(),
        }).collect()),
    }));
}

fn run(book: &mut HostSession, intent: SkinIntent) {
    let receipt = book.dispatch(intent);
    assert!(receipt.accepted(), "{receipt:?}");
}

fn enter(book: &mut HostSession, sheet: SheetId, cell: &str, text: &str) {
    run(book, SkinIntent::EnterCell { at: at(sheet, cell), text: text.into() });
}

fn location(book: &mut HostSession, destination: &str) {
    let table = table(book);
    run(book, SkinIntent::Command(WorkbookCommand::PivotMove {
        sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part, destination: destination.into(),
    }));
}

fn sort(book: &mut HostSession, field: usize, descending: bool, by: u32) {
    let host = book.host();
    let arrow = calc_host::pivot_arrows(host, table(book).area.sheet()).into_iter().find(|arrow| arrow.fields.contains(&field)).unwrap();
    let edits = calc_host::prepare_pivot_sort(host, arrow.at, field, PivotSort::Sorted { descending, by: Some(by) }).unwrap().unwrap();
    run(book, SkinIntent::Edit { edits });
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__a_value_field_taken_off_takes_its_sorts_and_filters_along() {
    use calc_doc_model::pivot::{PivotCondition, PivotTest, PivotTop};
    for (case, two) in ["q1sort", "q1value", "q1top", "q1sort2", "q1value2", "q1top2"].map(|case| (case, case.ends_with('2'))) {
        let (mut book, sheet) = start();
        let (both, left, again): (&[i32], &[(Option<u32>, u32)], &[(Option<u32>, u32)]) =
            if two { (&[-2], &[(Some(1), 4)], &[(Some(0), 4), (None, 3)]) } else { (&[], &[], &[(None, 3)]) };
        if two {
            lay(&mut book, &[0], both, &[(Some(0), 3), (None, 4)], &[]);
        }
        if case.contains("sort") {
            sort(&mut book, 0, true, 0);
        } else {
            let rule = if case.contains("top") {
                PivotRule::Top { measure: 0, by: PivotTop::Items, smallest: false, amount: "2".into() }
            } else {
                PivotRule::Value { measure: 0, condition: PivotCondition { test: PivotTest::Greater, operand: "50".into(), upper: None, whole_days: false } }
            };
            let host = book.host();
            let arrow = calc_host::pivot_arrows(host, sheet)[0].at;
            let edits = calc_host::prepare_pivot_rule(host, arrow, 0, Some(rule)).unwrap().unwrap();
            run(&mut book, SkinIntent::Edit { edits });
        }
        assert_eq!(cells(&book, sheet), excel(case, "set"), "{case}");
        lay(&mut book, &[0], &[], left, &[]);
        for book in [&open(&saved(&mut book)), &book] {
            assert_eq!(cells(book, table(book).area.sheet()), excel(case, "Sum of Amount off"), "{case}");
        }
        lay(&mut book, &[0], both, again, &[]);
        assert_eq!(cells(&book, sheet), excel(case, "Sum of Amount on again"), "{case}");
    }
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__an_inner_field_is_sorted_by_the_second_value_field() {
    let (mut book, sheet) = start();
    lay(&mut book, &[0, 1], &[-2], &[(Some(0), 3), (None, 4)], &[]);
    sort(&mut book, 1, true, 1);
    assert_eq!(cells(&book, sheet), excel("q2", "inner by Qty, falling"));
    lay(&mut book, &[0, 1], &[-2, 2], &[(Some(0), 3), (Some(1), 4)], &[]);
    for book in [&open(&saved(&mut book)), &book] {
        assert_eq!(cells(book, table(book).area.sheet()), excel("q2", "Quarter on the columns"));
    }
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__a_pivot_table_moves_to_another_worksheet_and_its_formulas_follow() {
    for (case, pages) in [("Location1", &[1u32][..]), ("Cut1", &[1]), ("Cut2", &[2, 1])] {
        let (mut book, sheet) = start();
        lay(&mut book, &[0], &[], &[(Some(0), 3)], pages);
        for (cell, formula) in [("H1", "=B6"), ("H2", "=SUM(B6:B9)"), ("H3", "=GETPIVOTDATA(\"Amount\",$A$5,\"Region\",\"West\")")] {
            enter(&mut book, sheet, cell, formula);
        }
        let excel_case = format!("q3{case}");
        assert_eq!(cells(&book, sheet), excel(&excel_case, "before"), "{case}");
        let (other, insert) = book.prepare_worksheet_insert(format!("o{case}")).unwrap();
        run(&mut book, SkinIntent::Edit { edits: vec![insert] });
        enter(&mut book, other, "H1", "=q1sort!B7");
        if case == "Location1" {
            location(&mut book, "oLocation1!$D$10");
        } else {
            let top = if pages.len() == 1 { "A3" } else { "A2" };
            run(&mut book, SkinIntent::Copy { from: area(sheet, top, "B10"), to: GridArea::cell(at(other, "D10")), cut: true });
        }
        assert_eq!(cells(&book, sheet), excel(&excel_case, "after, old sheet"), "{case}");
        // Excel's answer states no range for the table on the other worksheet.
        assert_eq!(cells(&book, other)[1..], excel(&excel_case, "after, other sheet"), "{case}");
        let mut again = open(&saved(&mut book));
        for book in [&mut again, &mut book] {
            let table = table(book);
            run(book, SkinIntent::Command(WorkbookCommand::PivotRefresh {
                sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part.clone(),
            }));
            run(book, SkinIntent::Recalculate);
            assert_eq!(cells(book, table.area.sheet())[1..], excel(&excel_case, "after, other sheet"), "{case} refreshed");
        }
        // Undo the refresh and the move.
        run(&mut book, SkinIntent::Undo);
        run(&mut book, SkinIntent::Undo);
        assert_eq!(cells(&book, sheet), excel(&excel_case, "before"), "{case} undone");
        run(&mut book, SkinIntent::Redo);
        assert_eq!(cells(&book, sheet), excel(&excel_case, "after, old sheet"), "{case} redone");
    }
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__a_cut_replaces_texts_and_takes_the_cells_beside_the_table_along() {
    let (mut book, sheet) = start();
    let before = cells(&book, sheet);
    for cell in ["D10", "E12", "D15"] {
        enter(&mut book, sheet, cell, "in the way");
    }
    run(&mut book, SkinIntent::Copy { from: area(sheet, "A5", "B10"), to: GridArea::cell(at(sheet, "D10")), cut: true });
    for book in [&open(&saved(&mut book)), &book] {
        assert_eq!(cells(book, table(book).area.sheet()), excel("q4", "cut onto texts, alerts off"));
    }
    for _ in 0..4 {
        run(&mut book, SkinIntent::Undo);
    }
    assert_eq!(cells(&book, sheet), before);
    enter(&mut book, sheet, "C7", "beside");
    run(&mut book, SkinIntent::Copy { from: area(sheet, "A5", "C10"), to: GridArea::cell(at(sheet, "E12")), cut: true });
    for book in [&open(&saved(&mut book)), &book] {
        assert_eq!(cells(book, table(book).area.sheet()), excel("q5", "cut A5:C10 to E12"));
    }
    // One column on, over its own old place.
    let moved = cells(&book, sheet);
    run(&mut book, SkinIntent::Copy { from: area(sheet, "E12", "G17"), to: GridArea::cell(at(sheet, "D12")), cut: true });
    assert_eq!(table(&book).area, area(sheet, "D12", "E17"));
    assert_eq!((cell(&book, at(sheet, "F14")), cell(&book, at(sheet, "G14"))), ("beside".into(), String::new()));
    run(&mut book, SkinIntent::Undo);
    assert_eq!(cells(&book, sheet), moved);
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__texts_merged_cells_and_spilled_arrays_leave_no_room() {
    let grow = |book: &mut HostSession| lay(book, &[0, 1], &[], &[(Some(0), 3)], &[]);
    let clear = |sheet| SkinIntent::Edit { edits: vec![CellEdit::Clear { area: GridArea::cell(at(sheet, "A12")) }] };
    let (mut book, sheet) = start();
    enter(&mut book, sheet, "A12", "text in A12");
    grow(&mut book);
    assert_eq!(cells(&book, sheet), excel("q6", "grown over A12"));
    run(&mut book, clear(sheet));
    assert_eq!(cells(&book, sheet), excel("q6", "A12 cleared by the command"));
    run(&mut book, SkinIntent::Undo);
    assert_eq!(cells(&book, sheet), excel("q6", "undo 1"));

    let (mut book, sheet) = start();
    let merge = |areas| SkinIntent::Edit { edits: vec![CellEdit::Merges { sheet, areas }] };
    run(&mut book, merge(vec![area(sheet, "A12", "B12")]));
    grow(&mut book);
    assert_eq!(cells(&book, sheet), excel("q7merge", "grown over merged empty cells"));
    run(&mut book, merge(Vec::new()));
    assert_eq!(cells(&book, sheet), excel("q7merge", "merge taken away"));
    let part = table(&book).part;
    let revision = book.host().revision().get();
    run(&mut book, SkinIntent::Command(WorkbookCommand::PivotRefresh { sheet, revision, part }));
    assert_eq!(cells(&book, sheet), excel("q7merge", "refreshed"));

    let (mut book, sheet) = start();
    enter(&mut book, sheet, "A12", "=SEQUENCE(3,2)");
    grow(&mut book);
    assert_eq!(cells(&book, sheet), excel("q7array", "grown over a spilled array"));
    run(&mut book, clear(sheet));
    assert_eq!(cells(&book, sheet), excel("q7array", "array taken away"));
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__a_field_is_sorted_by_the_values_of_one_column() {
    const SCOPE: &str = "<reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"0\"/></reference><reference field=\"2\" count=\"1\" selected=\"0\"><x v=\"0\"/></reference>";
    let named = |book: &HostSession| book.host().model().definitions().pivots().tables().find(|table| table.name == "P_q2").unwrap().clone();
    let refresh = |book: &mut HostSession| {
        let (table, revision) = (named(book), book.host().revision().get());
        book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh { sheet: table.area.sheet(), revision, part: table.part }))
    };
    let labels = |book: &HostSession, rows: std::ops::RangeInclusive<u32>| -> Vec<String> {
        rows.map(|row| cell(book, CellKey::new(named(book).area.sheet(), row, 1).unwrap())).collect()
    };
    let part = |file: &[u8]| super::pivot_m5::package_part(file, "xl/pivotTables/pivotTable7.xml");
    let excel = excel("q2", "inner by Amount in the first column line, rising")[1..].to_vec();

    // Excel's order, also after a refresh here, and in the file that is written then.
    let mut book = open(include_bytes!("fixtures/pivot/move/dc-2y7n7-sort-filter.xlsx"));
    let sheet = named(&book).area.sheet();
    let (before, source) = (named(&book), book.host().sheets()[0].id());
    assert!(refresh(&mut book).accepted());
    let after = named(&book);
    assert_eq!(cells(&book, sheet), excel);
    assert_eq!((after.area, &after.row_items, &after.fields[1].items), (before.area, &before.row_items, &before.fields[1].items));

    // Another amount of the first quarter gives its item another place: East's Pen now stands before Cap.
    let amount = at(source, "D2");
    run(&mut book, SkinIntent::EnterCell { at: amount, text: "3".into() });
    assert!(refresh(&mut book).accepted());
    assert_eq!(labels(&book, 8..=11), ["East", "Ink", "Pen", "Cap"]);
    let file = saved(&mut book);
    assert!(part(&file).contains(SCOPE), "{}", part(&file));
    let mut book = open(&file);
    assert_eq!(named(&book).fields[1].sort_at, [(2, 0)]);
    assert!(refresh(&mut book).accepted());
    assert_eq!(labels(&book, 8..=11), ["East", "Ink", "Pen", "Cap"]);

    // Ink is empty in that column and counts as zero, between the negative amount and Cap's 5.
    run(&mut book, SkinIntent::EnterCell { at: amount, text: "-3".into() });
    assert!(refresh(&mut book).accepted());
    assert_eq!(labels(&book, 8..=11), ["East", "Pen", "Ink", "Cap"]);
    run(&mut book, SkinIntent::Undo);
    run(&mut book, SkinIntent::Undo);

    // By the whole value field again; the file names no column then.
    let arrow = calc_host::pivot_arrows(book.host(), sheet).into_iter().find(|arrow| arrow.fields.contains(&1)).unwrap();
    let by_total = PivotSort::Sorted { descending: false, by: Some(0) };
    let edits = calc_host::prepare_pivot_sort(book.host(), arrow.at, 1, by_total).unwrap().unwrap();
    run(&mut book, SkinIntent::Edit { edits });
    assert_eq!(labels(&book, 8..=11), ["East", "Pen", "Cap", "Ink"]);
    assert_eq!(calc_host::prepare_pivot_sort(book.host(), arrow.at, 1, by_total).unwrap(), None);
    assert!(part(&saved(&mut book)).contains("<references count=\"1\">"));

    // The sort by a column goes with the column's field.
    run(&mut book, SkinIntent::Undo);
    let (table, revision) = (named(&book), book.host().revision().get());
    run(&mut book, SkinIntent::Command(WorkbookCommand::PivotSetLayout {
        sheet, revision, part: table.part, rows: vec![0, 1], columns: vec![-2], pages: Vec::new(), values: None,
    }));
    let field = &named(&book).fields[1];
    assert_eq!((field.sort_measure, field.sort_at.len(), field.attributes.get("sortType")), (None, 0, None));
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__empty_cells_count_as_zero_in_a_sort_by_one_row_or_column() {
    // Excel's own tables (16.0.20625): empty cells and a record without an amount among zeros and negative amounts, rows
    // by one column and columns by one row. A refresh here must leave every cell and item where Excel put it.
    let mut book = open(include_bytes!("fixtures/pivot/move/dc-2y7n7-sort-by-line.xlsx"));
    for name in ["P_plain", "P_rising", "P_falling", "P_risingY", "P_fallingY", "P_risingTotal", "P_off", "P_offback", "P_torow", "P_colByEve", "P_colByEveFalling", "P_colByGus"] {
        let named = |book: &HostSession| book.host().model().definitions().pivots().tables().find(|table| table.name == name).unwrap().clone();
        let before = named(&book);
        let sheet = before.area.sheet();
        let shown = |book: &HostSession| -> Vec<String> {
            (1..=30).flat_map(|row| (1..=5).map(move |column| CellKey::new(sheet, row, column).unwrap())).map(|at| cell(book, at)).collect()
        };
        let excel = shown(&book);
        let revision = book.host().revision().get();
        let answer = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh { sheet, revision, part: before.part.clone() }));
        assert!(answer.accepted(), "{name}: {answer:?}");
        let after = named(&book);
        assert_eq!(shown(&book), excel, "{name}");
        assert_eq!((after.area, &after.row_items, &after.col_items), (before.area, &before.row_items, &before.col_items), "{name}");
        assert_eq!(after.fields.iter().map(|field| &field.items).collect::<Vec<_>>(), before.fields.iter().map(|field| &field.items).collect::<Vec<_>>(), "{name}");
    }
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__sort_from_a_cell_orders_its_row_by_the_values_of_its_column() {
    let from = |book: &mut HostSession, cell: &str, descending: bool| {
        let place = at(table(book).area.sheet(), cell);
        let edits = calc_host::prepare_pivot_sort_from(book.host(), place, descending).unwrap().unwrap();
        run(book, SkinIntent::Edit { edits });
        assert_eq!(calc_host::prepare_pivot_sort_from(book.host(), place, descending).unwrap(), None);
        calc_host::pivot_cell(book.host(), place).unwrap()
    };
    let numbers = |field, descending| Some(calc_host::PivotCellSort { field, content: calc_host::ColumnContent::Number, sorted: Some(descending) });

    // Excel's steps with AutoSort: the products by Sum of Qty from the largest, then by the first quarter's amounts.
    let (mut book, sheet) = start();
    lay(&mut book, &[0, 1], &[-2], &[(Some(0), 3), (None, 4)], &[]);
    let cell = from(&mut book, "C7", true);
    assert_eq!((cell.value, cell.sort), (Some(1), numbers(1, true)));
    assert_eq!(cells(&book, sheet), excel("q2", "inner by Qty, falling"));
    lay(&mut book, &[0, 1], &[-2, 2], &[(Some(0), 3), (Some(1), 4)], &[]);
    let cell = from(&mut book, "B9", false);
    assert_eq!((cell.value, cell.sort), (Some(0), numbers(1, false)));
    assert_eq!(cells(&book, sheet), excel("q2", "inner by Amount in the first column line, rising"));
    assert_eq!(table(&book).fields[1].sort_at, [(2, 0)]);

    // Sort By Value names both directions of a total, and Left to Right orders the quarters by the values of this row.
    let ways = |book: &HostSession, name: &str| {
        calc_host::pivot_value_sorts(book.host(), at(sheet, name)).into_iter().map(|way| (way.across, way.field, way.sorted, way.items.join("/"))).collect::<Vec<_>>()
    };
    assert_eq!(ways(&book, "B9"), [(false, 1, Some(false), "Q1".to_owned()), (true, 2, None, "East/Ink".to_owned())]);
    // The column of the totals stands under no quarter, and names and labels have nothing.
    assert_eq!(ways(&book, "F9"), [(false, 1, None, String::new())]);
    assert_eq!((ways(&book, "C7"), ways(&book, "A9")), (Vec::new(), Vec::new()));

    // A row of an outer item orders the outer field, the column of totals names no quarter, and the grand total row
    // orders the quarters.
    let cell = from(&mut book, "F8", true);
    assert_eq!((cell.value, cell.sort), (Some(0), numbers(0, true)));
    assert!(table(&book).fields[0].sort_at.is_empty());
    assert_eq!(super::pivot_filters::cell(&book, at(sheet, "A8")), "West");
    lay(&mut book, &[0], &[2], &[(Some(0), 3)], &[]);
    let last = named(CellKey::new(sheet, table(&book).area.last().row(), 2).unwrap());
    assert_eq!(from(&mut book, &last, true).sort, numbers(2, true));
    assert_eq!(["B6", "C6"].map(|name| super::pivot_filters::cell(&book, at(sheet, name))), ["Q2", "Q1"]);

    // Left to Right: the quarters by the values of one row.
    let quarters = |book: &HostSession| ["B6", "C6"].map(|name| super::pivot_filters::cell(book, at(sheet, name)));
    for (descending, first) in [(false, "Q1"), (true, "Q2")] {
        let edits = calc_host::prepare_pivot_sort_across(book.host(), at(sheet, "B7"), descending).unwrap().unwrap();
        run(&mut book, SkinIntent::Edit { edits });
        let own: Vec<f64> = ["B7", "C7"].iter().map(|name| super::pivot_filters::cell(&book, at(sheet, name)).parse().unwrap()).collect();
        assert!(own[0] < own[1] || descending && own[0] > own[1], "{own:?}");
        assert_eq!(quarters(&book)[0], first);
        assert_eq!(ways(&book, "B7")[1].2, Some(descending));
    }

    // A label orders its own field by the labels; a total's caption and the headers order nothing.
    let label = from(&mut book, "A7", false);
    assert_eq!(label, calc_host::PivotCell { value: None, heading: false, label: Some(0), sort: Some(calc_host::PivotCellSort {
        field: 0, content: calc_host::ColumnContent::Text, sorted: Some(false),
    }) });
    assert_eq!(super::pivot_filters::cell(&book, at(sheet, "A7")), "East");
    assert_eq!(calc_host::pivot_cell(book.host(), at(sheet, "C6")).unwrap().sort.unwrap().field, 2);
    let name = calc_host::pivot_cell(book.host(), at(sheet, "A5")).unwrap();
    assert_eq!((name.value, name.heading, name.sort), (Some(0), true, None));
    for none in ["A6", &format!("A{}", table(&book).area.last().row())] {
        assert_eq!(calc_host::pivot_cell(book.host(), at(sheet, none)), Some(calc_host::PivotCell { value: None, heading: false, label: None, sort: None }), "{none}");
    }
    assert_eq!(calc_host::pivot_cell(book.host(), at(sheet, "J40")), None);
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7__the_window_for_calculated_fields_shows_each_new_one() {
    let (mut book, _) = start();
    lay(&mut book, &[0], &[], &[(None, 3)], &[]);
    let field = |name: &str, formula: Option<&str>| calc_host::PivotCalculatedField { name: name.into(), formula: formula.map(str::to_owned) };
    let mut change = |fields: &[calc_host::PivotCalculatedField]| -> Result<Vec<String>, String> {
        let edits = calc_host::prepare_pivot_calculated_fields(book.host(), &table(&book), fields)?;
        run(&mut book, SkinIntent::Edit { edits });
        Ok(table(&book).data_fields.iter().map(|data| data.name.clone().unwrap()).collect())
    };
    assert!(change(&[field("Good", Some("=Amount")), field("Wrong", Some("=Amount+"))]).is_err());
    assert_eq!(change(&[field("Double", Some("=Amount*2")), field("Four", Some("=Double*2"))]).unwrap(), ["Sum of Amount", "Sum of Double", "Sum of Four"]);
    assert_eq!(change(&[field("double", Some("=Amount*3")), field("Four", None)]).unwrap(), ["Sum of Amount", "Sum of Double"]);
    assert!(change(&[field("Four", None)]).is_err());
    let table = table(&book);
    let numbers = |column: u32| (table.area.first().row()..=table.area.last().row())
        .filter_map(|row| super::pivot_filters::cell(&book, CellKey::new(table.area.sheet(), row, column).unwrap()).parse::<f64>().ok()).collect::<Vec<_>>();
    let first = table.area.first().column();
    assert!(numbers(first + 1).len() > 2);
    assert_eq!(numbers(first + 1).iter().map(|sum| sum * 3.).collect::<Vec<_>>(), numbers(first + 2));
}

#[test]
/// Native-only: opens a workbook that Excel saved.
fn dc_2y7n7_1__a_calculated_field_stands_where_a_value_field_can_and_is_saved() {
    // `=Amount*1` shows in every layout what Amount shows, and zero where no record falls.
    let (mut book, sheet) = start();
    let table_before = table(&book);
    let edit = |book: &mut HostSession, edit: calc_host::PivotCalculatedEdit| {
        let table = table(book);
        let edits = calc_host::prepare_pivot_calculated(book.host(), &table, &edit)?;
        run(book, SkinIntent::Edit { edits });
        Ok::<_, String>(())
    };
    let add = |name: &str, formula: &str| calc_host::PivotCalculatedEdit::Add { name: name.into(), formula: formula.into() };
    edit(&mut book, add("Same", "=amount * 1")).unwrap();
    assert_eq!(cells(&book, sheet).len(), { let (book, sheet) = start(); cells(&book, sheet).len() });
    let same = table_before.fields.len() as u32;
    let without = |cells: Vec<String>| cells.into_iter().filter(|cell| !cell.contains("Same") && !cell.contains("Amount") && !cell.ends_with("=0")).collect::<Vec<_>>();
    for (rows, columns, pages) in [(&[0, 1][..], &[2][..], &[][..]), (&[0], &[], &[2]), (&[1], &[2, 0], &[]), (&[2, 1, 0], &[], &[])] {
        lay(&mut book, rows, columns, &[(None, 3)], pages);
        let amount = without(cells(&book, sheet));
        assert!(amount.len() > 8, "{amount:?}");
        lay(&mut book, rows, columns, &[(None, same)], pages);
        assert_eq!(without(cells(&book, sheet)), amount, "{rows:?} {columns:?}");
    }
    // Sorts and value filters use its totals.
    let mut shown = Vec::new();
    for field in [3, same] {
        lay(&mut book, &[0, 1], &[], &[(None, field)], &[]);
        sort(&mut book, 0, true, 0);
        sort(&mut book, 1, false, 0);
        let arrow = table(&book).area.first();
        let condition = calc_doc_model::pivot::PivotCondition { test: calc_doc_model::pivot::PivotTest::Greater, operand: "20".into(), upper: None, whole_days: false };
        let edits = calc_host::prepare_pivot_rule(book.host(), arrow, 1, Some(PivotRule::Value { measure: 0, condition })).unwrap().unwrap();
        run(&mut book, SkinIntent::Edit { edits });
        shown.push(without(cells(&book, sheet)));
        let edits = calc_host::prepare_pivot_rule(book.host(), arrow, 1, None).unwrap().unwrap();
        run(&mut book, SkinIntent::Edit { edits });
    }
    assert!(shown[0].len() > 6 && shown[0] == shown[1], "{shown:?}");

    // One field uses another; circles, unknown names and names in use refuse.
    edit(&mut book, add("Unit cost", "='Same'/(Qty+1)")).unwrap();
    for refused in [add("same", "=1"), add("Region", "=1"), add("X", "=Nowhere"), add("X", "=A1"), add("X", "=(Qty"), add("X", "")] {
        assert!(edit(&mut book, refused.clone()).is_err(), "{refused:?}");
    }
    let same = same as usize;
    assert!(edit(&mut book, calc_host::PivotCalculatedEdit::Formula { field: same, formula: "='Unit cost'".into() }).is_err());
    assert!(edit(&mut book, calc_host::PivotCalculatedEdit::Delete { field: 3 }).is_err());
    lay(&mut book, &[0], &[2], &[(None, same as u32 + 1)], &[]);
    let before = cells(&book, sheet);
    let again = open(&saved(&mut book));
    assert_eq!(cells(&again, sheet), before);
    let formula = |book: &HostSession, field: usize| {
        let pivots = book.host().model().definitions().pivots().clone();
        pivots.caches.caches[&table(book).cache_id].fields.get(field).and_then(|field| field.attributes.get("formula").cloned())
    };
    assert_eq!((formula(&again, same).as_deref(), formula(&again, same + 1).as_deref()), (Some("Amount* 1"), Some("Same/(Qty+1)")));
    // A refresh of the saved file reads the records again.
    let mut again = again;
    let part = table(&again).part;
    let revision = again.host().revision().get();
    run(&mut again, SkinIntent::Command(WorkbookCommand::PivotRefresh { sheet, revision, part }));
    assert_eq!(cells(&again, sheet), before);
    edit(&mut again, calc_host::PivotCalculatedEdit::Delete { field: same + 1 }).unwrap();
    assert!(table(&again).data_fields.is_empty() && formula(&again, same + 1).is_none());
}
