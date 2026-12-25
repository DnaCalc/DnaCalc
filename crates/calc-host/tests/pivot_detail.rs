//! Show Details against Excel's own sheets (Excel 16.0.20625, region en-ZA, dc-b4k8c). The answers are in
//! `fixtures/pivot/show-details`: the workbook Excel saved after a double-click, and what each action showed.
use calc_host::value::{CellKey, GridArea};
use calc_host::{
    CellInput, DetailRefusal, DetailSheet, HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead,
    PivotButton, PivotDesign, PivotForm, PivotLabel, PivotSettings, SavePolicy, SkinIntent, pivot_button, pivot_detail, pivot_label, pivot_settings, prepare_pivot_design, prepare_pivot_settings, prepare_pivot_expand, prepare_pivot_inner_field,
};
use std::sync::Arc;

const CLICKED: &[u8] = include_bytes!("fixtures/pivot/show-details/double-click.xlsx");
const NO_DATA: &[u8] = include_bytes!("fixtures/pivot/show-details/saved-without-data.xlsx");
const ANSWERS: &str = include_str!("fixtures/pivot/show-details/double-click.json");

fn open(bytes: &[u8]) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn at(book: &HostSession, sheet: &str, row: u32, column: u32) -> CellKey {
    let sheet = book.host().sheets().iter().find(|s| s.name().text().to_string_lossy() == sheet).unwrap().id();
    CellKey::new(sheet, row, column).unwrap()
}

fn tabs(book: &HostSession) -> Vec<String> {
    book.host().sheets().iter().map(|s| s.name().text().to_string_lossy()).collect()
}

fn text(input: Option<&CellInput>) -> String {
    match input {
        None => String::new(),
        Some(CellInput::Number(number)) => number.get().to_string(),
        Some(CellInput::Text(text)) => text.text().to_string_lossy(),
        Some(CellInput::Error(code)) => code.excel_spelling().to_owned(),
        Some(other) => panic!("{other:?}"),
    }
}

/// The heading and the rows Excel showed, the date in the last column as its number.
fn excel(case: &str) -> (String, Vec<Vec<String>>) {
    let answers: serde_json::Value = serde_json::from_str(ANSWERS).unwrap();
    let case = answers["cases"].as_array().unwrap().iter().find(|held| held["case"] == case).unwrap();
    let lines: Vec<&str> = case["after"]["rows"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
    let rows = lines[3..].iter().map(|line| {
        let mut row: Vec<String> = line.split(" | ").map(str::to_owned).collect();
        let day: Vec<i64> = row[4].split('/').map(|part| part.parse().unwrap()).collect();
        // 2026/01/01 is 46023; the source has no later year.
        let before = [0, 31, 59, 90, 120][day[1] as usize - 1];
        row[4] = (46022 + before + day[2]).to_string();
        row
    }).collect();
    (lines[0].split(" | ").next().unwrap().to_owned(), rows)
}

#[test]
/// Native-only: opens the workbook file Excel saved.
fn dc_b4k8c_the_rows_behind_a_value_are_those_excel_shows() {
    let book = open(CLICKED);
    // The PivotTable is in B4:F8 of Out: East and West on the rows, =x, Q1 and Q2 on the columns.
    for (case, row, column) in [("1", 6, 4), ("2", 6, 6), ("3", 8, 6), ("3b West column total Q2", 8, 5), ("4", 7, 3)] {
        let detail = pivot_detail(book.host(), at(&book, "Out", row, column)).unwrap();
        let (heading, mut want) = excel(case);
        let mut rows: Vec<Vec<String>> = detail.rows.iter()
            .map(|row| row.iter().map(|input| text(input.as_ref())).collect())
            .collect();
        assert_eq!(detail.heading, heading, "{case}");
        assert_eq!(detail.columns, ["Region", "Quarter", "Units", "Amount", "Day"]);
        assert_eq!(detail.dates, [false, false, false, false, true]);
        // The groups follow each other as in Excel. Inside a group Excel's order has no known rule (dc-b4k8c).
        let groups = |rows: &[Vec<String>]| rows.iter().map(|row| row[..2].to_vec()).collect::<Vec<_>>();
        assert_eq!(groups(&rows), groups(&want), "{case}");
        rows.sort();
        want.sort();
        assert_eq!(rows, want, "{case}");
    }
    // The East row has no =x: an empty list of rows.
    assert_eq!(pivot_detail(book.host(), at(&book, "Out", 6, 3)).unwrap().rows, Vec::<Vec<_>>::new());
    // Labels ask for a field; the corner, the headings, the total's label and the cells around the table do nothing.
    for (row, column) in [(6, 2), (7, 2), (5, 3), (5, 5)] {
        assert_eq!(pivot_detail(book.host(), at(&book, "Out", row, column)), Err(DetailRefusal::Label), "{row} {column}");
    }
    for (row, column) in [(4, 2), (5, 2), (4, 3), (8, 2), (5, 6), (4, 4), (9, 2), (1, 1)] {
        assert_eq!(pivot_detail(book.host(), at(&book, "Out", row, column)), Err(DetailRefusal::NoValue), "{row} {column}");
    }
}

#[test]
/// Native-only: opens the workbook file Excel saved.
fn dc_b4k8c_the_rows_are_a_table_on_a_new_sheet_like_excels() {
    let mut book = open(CLICKED);
    assert_eq!(tabs(&book), ["Src", "Detail1", "Out"]);
    let value = at(&book, "Out", 6, 4);
    let widths = [67., 71., 65., 72., 73.].map(|pixels| (pixels - 5.) / 7.);
    let plan = book.prepare_pivot_detail(value, DetailSheet::Person, &widths).unwrap();
    assert_eq!(plan.name, "Detail2");
    assert!(book.dispatch(SkinIntent::Edit { edits: plan.edits.clone() }).accepted());
    assert_eq!(tabs(&book), ["Src", "Detail1", "Detail2", "Out"]);
    let same = |book: &HostSession| {
        for row in 1..=6 {
            for column in 1..=6 {
                let (ours, excels) = (at(book, "Detail2", row, column), at(book, "Detail1", row, column));
                assert_eq!(book.host().model().cell(ours), book.host().model().cell(excels), "{row} {column}");
                assert_eq!(book.host().number_format(ours), book.host().number_format(excels), "{row} {column}");
            }
        }
        let table = |name: &str| {
            let sheet = at(book, name, 1, 1).sheet();
            book.host().model().definitions().tables().iter().find(|table| table.sheet == sheet).unwrap().clone()
        };
        let (ours, excels) = (table("Detail2"), table("Detail1"));
        assert_eq!((ours.name.as_str(), excels.name.as_str()), ("Table2", "Table1"));
        assert_eq!((&ours.columns, &ours.style, ours.totals_rows), (&excels.columns, &excels.style, 0));
        assert_eq!(ours.area.first().row(), 3);
        assert_eq!(ours.area.last().row(), excels.area.last().row());
        assert!(ours.filter.is_some());
        let width = |name: &str, column| {
            let sheet = at(book, name, 1, 1).sheet();
            book.host().model().definitions().axis_layouts().get(sheet, calc_host::Axis::Columns, column).size()
        };
        for column in 1..=6 {
            assert_eq!(width("Detail2", column), width("Detail1", column), "column {column}");
        }
    };
    same(&book);
    assert_eq!(plan.selection.areas, [GridArea::new(at(&book, "Detail2", 3, 1), at(&book, "Detail2", 5, 5)).unwrap()]);
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    same(&open(&bytes));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(tabs(&book), ["Src", "Detail1", "Out"]);

    // A macro's sheet has no heading, and a value without source rows one empty row.
    let empty = at(&book, "Out", 6, 3);
    let plan = book.prepare_pivot_detail(empty, DetailSheet::Macro, &[]).unwrap();
    assert_eq!(plan.name, "Sheet1");
    assert!(book.dispatch(SkinIntent::Edit { edits: plan.edits }).accepted());
    assert_eq!(text(book.host().model().cell(at(&book, "Sheet1", 1, 1))), "Region");
    let table = book.host().model().definitions().tables().last().unwrap().clone();
    assert_eq!(table.area, GridArea::new(at(&book, "Sheet1", 1, 1), at(&book, "Sheet1", 2, 5)).unwrap());
}

#[test]
/// Native-only: opens the workbook file Excel saved.
fn dc_b4k8c_a_pivot_table_saved_without_its_rows_says_so() {
    let book = open(NO_DATA);
    let refused = pivot_detail(book.host(), at(&book, "Out", 6, 4));
    let message = "The PivotTable report was saved without the underlying data. Use the Refresh Data command to update the report.";
    assert_eq!(refused, Err(DetailRefusal::Refused(message.into())));
}

/// The table on `Out` as the recordings write it: the cells of a row joined by ` | `, the rows by ` // `.
fn table_text(book: &HostSession) -> String {
    let sheet = at(book, "Out", 1, 1).sheet();
    let area = book.host().model().definitions().pivots().sheet(sheet).unwrap().tables[0].area;
    let (first, last) = (area.first(), area.last());
    let cells = (first.row()..=last.row())
        .flat_map(|row| (first.column()..=last.column()).map(move |column| CellKey::new(sheet, row, column).unwrap()))
        .collect::<Vec<_>>();
    let shown = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells }).unwrap();
    let text = |cell: &calc_host::ProjectedCell| match cell.value().shown() {
        Some(value) => match value.core_ref() {
            calc_host::value::CoreRef::Number(number) => number.to_string(),
            calc_host::value::CoreRef::Text(text) => text.to_string_lossy(),
            _ => String::new(),
        },
        None => String::new(),
    };
    let texts: Vec<String> = shown.cells().iter().map(text).collect();
    let width = (last.column() - first.column() + 1) as usize;
    let letter = |column: u32| char::from(b'A' + column as u8 - 1);
    let corner = format!("{}{}", letter(first.column()), first.row());
    let end = format!("{}{}", letter(last.column()), last.row());
    format!("{} at {corner}:{end}", texts.chunks(width).map(|row| row.join(" | ")).collect::<Vec<_>>().join(" // "))
}

#[test]
/// Native-only: opens the workbook file Excel saved.
fn dc_b4k8c_a_field_goes_under_a_label_and_the_labels_open_and_close_like_excels() {
    let quarter: serde_json::Value = serde_json::from_str(include_str!("fixtures/pivot/show-details/label-quarter.json")).unwrap();
    let units: serde_json::Value = serde_json::from_str(include_str!("fixtures/pivot/show-details/label.json")).unwrap();
    let excel = |answers: &serde_json::Value, case: &str, step: &str| {
        let case = answers["cases"].as_array().unwrap().iter().find(|held| held["case"] == case).unwrap();
        case[step]["table"].as_str().unwrap().to_owned()
    };
    let edit = |book: &mut HostSession, edits: Result<Vec<calc_host::CellEdit>, String>| {
        let receipt = book.dispatch(SkinIntent::Edit { edits: edits.unwrap() });
        assert!(receipt.accepted(), "{receipt:?}");
    };
    let mut book = open(CLICKED);
    let label = |book: &HostSession, row| pivot_label(book.host(), at(book, "Out", row, 2));
    let turn = |book: &mut HostSession, row| {
        let cell = at(book, "Out", row, 2);
        let expanded = pivot_label(book.host(), cell).unwrap().expanded.unwrap();
        edit(book, prepare_pivot_expand(book.host(), cell, !expanded));
    };
    let steps = |step: &str| excel(&quarter, "Quarter then Units", step);
    assert_eq!(table_text(&book), steps("before"));
    let east = label(&book, 6).unwrap();
    assert_eq!(east.expanded, None);
    let names = |label: &PivotLabel| label.fields.iter().map(|field| field.1.clone()).collect::<Vec<_>>();
    assert_eq!(names(&east), ["Quarter", "Units", "Amount", "Day"]);
    assert_eq!(label(&book, 5), None);
    assert_eq!(label(&book, 8), None, "the grand total");
    let cell = at(&book, "Out", 6, 2);
    assert!(prepare_pivot_expand(book.host(), cell, true).is_err());
    let edits = prepare_pivot_inner_field(book.host(), cell, 1);
    edit(&mut book, edits);
    assert_eq!(table_text(&book), steps("after1 Quarter"));
    // East shows its rows, which have no button but its room, and West hides them.
    let buttons = |book: &HostSession| (4..11).map(|row| pivot_button(book.host(), at(book, "Out", row, 2))).collect::<Vec<_>>();
    use PivotButton::{Collapsed, Expanded, Room};
    let shown = [None, Some(Expanded), Some(Room), Some(Room), Some(Collapsed), None, None];
    assert_eq!(buttons(&book), shown);
    let wanted = |book: &HostSession, buttons| {
        let sheet = at(book, "Out", 1, 1).sheet();
        PivotSettings { buttons, ..pivot_settings(&book.host().model().definitions().pivots().sheet(sheet).unwrap().tables[0]) }
    };
    let edits = prepare_pivot_settings(book.host(), cell, &wanted(&book, false));
    edit(&mut book, edits);
    assert_eq!(buttons(&book), [None; 7]);
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    assert_eq!(buttons(&open(&bytes)), [None; 7]);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(buttons(&book), shown);
    // With a column for each field the inner labels need no room, and an outer item is still turned at its label.
    for form in [PivotForm::Outline, PivotForm::Tabular] {
        let edits = prepare_pivot_design(book.host(), cell, &PivotDesign::Form(form));
        edit(&mut book, edits);
        assert_eq!(buttons(&book), [None, Some(Expanded), None, None, Some(Collapsed), None, None]);
        assert_eq!(pivot_button(book.host(), at(&book, "Out", 5, 3)), None);
        assert_eq!(label(&book, 5).unwrap().expanded, Some(true));
        turn(&mut book, 5);
        assert_eq!(buttons(&book), [None, Some(Collapsed), Some(Collapsed), None, None, None, None]);
        let closed = "Region | Quarter | Sum of Units // East |  | 14 // West |  | 10 // Grand Total |  | 24 at B4:D7";
        assert_eq!(table_text(&book), closed);
        for _ in 0..2 {
            assert!(book.dispatch(SkinIntent::Undo).accepted());
        }
    }
    assert_eq!(names(&label(&book, 6).unwrap()), ["Units", "Amount", "Day"]);
    turn(&mut book, 5);
    assert_eq!(table_text(&book), steps("after2 second double-click"));
    turn(&mut book, 5);
    assert_eq!(table_text(&book), steps("after3 third double-click"));
    turn(&mut book, 8);
    assert_eq!(table_text(&book), steps("after4 West"));
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(table_text(&book), steps("after undo"));

    // The file says which items are closed, and a refresh keeps them so.
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    let mut book = open(&bytes);
    assert_eq!(table_text(&book), steps("after3 third double-click"));
    assert_eq!([5, 8].map(|row| label(&book, row).unwrap().expanded), [Some(true), Some(false)]);
    let sheet = at(&book, "Out", 1, 1).sheet();
    let part = book.host().model().definitions().pivots().sheet(sheet).unwrap().tables[0].part.clone();
    let edits = book.prepare_pivot_refresh(sheet, &part).map_err(|error| error.to_string());
    edit(&mut book, edits);
    assert_eq!(table_text(&book), steps("after3 third double-click"));
    // West's rows are behind its closed row.
    assert_eq!(pivot_detail(book.host(), at(&book, "Out", 8, 3)).unwrap().rows.len(), 3);

    let mut book = open(CLICKED);
    let edits = prepare_pivot_inner_field(book.host(), at(&book, "Out", 6, 2), 2);
    edit(&mut book, edits);
    assert_eq!(table_text(&book), excel(&units, "Units", "after1 Units"));
    turn(&mut book, 6);
    assert_eq!(table_text(&book), excel(&units, "Units", "after2"));
}

#[test]
/// Native-only: opens the workbook files Excel saved.
fn dc_b4k8c_a_field_goes_under_a_column_label_like_excels() {
    let table = |book: &HostSession| {
        let sheet = at(book, "Out", 1, 1).sheet();
        let table = &book.host().model().definitions().pivots().sheet(sheet).unwrap().tables[0];
        let fields: Vec<_> = table.fields.iter().map(|field| (field.attributes.get("axis").cloned(), field.items.clone())).collect();
        let axes = (table.row_fields.clone(), table.column_fields.clone());
        // `table_text` compares the area, and the file's text of it is written from the model's.
        let mut location = table.location.clone();
        location.remove("ref");
        (axes, fields, table.row_items.clone(), table.col_items.clone(), location)
    };
    let saved = |book: &HostSession| {
        let mut bytes = Vec::new();
        book.prepare_save(&SavePolicy::default()).unwrap().write(&mut bytes).unwrap();
        open(&bytes)
    };
    let edit = |book: &mut HostSession, edits: Result<Vec<calc_host::CellEdit>, String>| {
        let receipt = book.dispatch(SkinIntent::Edit { edits: edits.unwrap() });
        assert!(receipt.accepted(), "{receipt:?}");
    };
    let expanded = |book: &HostSession, column| pivot_label(book.host(), at(book, "Out", 5, column)).map(|label| label.expanded);
    let mut book = open(CLICKED);
    let q1 = at(&book, "Out", 5, 4);
    let label = pivot_label(book.host(), q1).unwrap();
    assert_eq!(label.expanded, None);
    let names: Vec<_> = label.fields.iter().map(|field| field.1.as_str()).collect();
    assert_eq!(names, ["Region", "Units", "Amount", "Day"]);
    assert_eq!(expanded(&book, 6), None, "the grand total");
    let edits = prepare_pivot_inner_field(book.host(), q1, 0);
    edit(&mut book, edits);
    for (excel, turned, open_items) in [
        (&include_bytes!("fixtures/pivot/show-details/column-label-region.xlsx")[..], None, [false, true, false]),
        (include_bytes!("fixtures/pivot/show-details/column-label-region-q1-closed.xlsx"), Some(4), [false; 3]),
        (include_bytes!("fixtures/pivot/show-details/column-label-region-q2-open.xlsx"), Some(5), [false, false, true]),
    ] {
        if let Some(column) = turned {
            let cell = at(&book, "Out", 5, column);
            let was_open = expanded(&book, column).unwrap().unwrap();
            let edits = prepare_pivot_expand(book.host(), cell, !was_open);
            edit(&mut book, edits);
        }
        let excel = open(excel);
        let columns: Vec<_> = (3..9).filter_map(|column| expanded(&book, column)).collect();
        assert_eq!(columns, open_items.map(Some));
        let buttons: Vec<_> = (3..9).filter_map(|column| pivot_button(book.host(), at(&book, "Out", 5, column))).collect();
        assert_eq!(buttons, open_items.map(|open| if open { PivotButton::Expanded } else { PivotButton::Collapsed }));
        assert_eq!(pivot_button(book.host(), at(&book, "Out", 6, 4)), None);
        for book in [&book, &saved(&book)] {
            assert_eq!(table_text(book), table_text(&excel));
            assert_eq!(table(book), table(&excel));
        }
    }
    // Q1 is one closed column again: both of its regions are behind its total.
    assert_eq!(pivot_detail(book.host(), at(&book, "Out", 7, 4)).unwrap().rows.len(), 3);
    let west = pivot_label(book.host(), at(&book, "Out", 6, 6)).unwrap();
    assert_eq!((west.expanded, west.fields.len()), (None, 3));
}
