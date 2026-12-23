//! Show Details against Excel's own sheets (Excel 16.0.20625, region en-ZA, dc-b4k8c). The answers are in
//! `fixtures/pivot/show-details`: the workbook Excel saved after a double-click, and what each action showed.
use calc_host::value::{CellKey, GridArea};
use calc_host::{
    CellInput, DetailRefusal, DetailSheet, HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead,
    SavePolicy, SkinIntent, pivot_detail,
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
