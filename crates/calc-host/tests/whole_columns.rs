//! Whole columns and rows copied, cut and painted, and long lists: what a person does with a list of any length
//! (dc-2y7n7). A whole column has more cells than one paste writes, so only the used rows go through cell by cell.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef, GridArea, SheetId};
use calc_host::*;

const LAST_ROW: u32 = 1_048_576;
const LAST_COLUMN: u32 = 16_384;

fn book() -> HostSession {
    let source: std::sync::Arc<dyn PackageRead> = std::sync::Arc::new(MemorySource::new(blank_package()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).expect("it opens")
}
fn sheet(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}
fn cell(book: &HostSession, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet(book), row, column).unwrap()
}
fn block(book: &HostSession, first: (u32, u32), last: (u32, u32)) -> GridArea {
    GridArea::new(cell(book, first.0, first.1), cell(book, last.0, last.1)).unwrap()
}
fn columns(book: &HostSession, first: u32, last: u32) -> GridArea {
    block(book, (1, first), (LAST_ROW, last))
}
fn go(book: &mut HostSession, intent: SkinIntent) {
    let done = book.dispatch(intent);
    assert!(done.accepted(), "{:?}", done.error);
}
fn put(book: &mut HostSession, cells: &[(u32, u32, &str)]) {
    for (row, column, text) in cells {
        let at = cell(book, *row, *column);
        go(book, SkinIntent::EnterCell { at, text: (*text).into() });
    }
}
fn shown(book: &HostSession, cells: &[(u32, u32)]) -> String {
    let cells = cells.iter().map(|(row, column)| cell(book, *row, *column)).collect();
    let page = project(book.host(), &ProjectionRequest { cells }).unwrap();
    page.cells().iter().map(|cell| match cell.value().shown().as_ref().map(|value| value.core_ref()) {
        Some(CoreRef::Number(number)) => number.to_string(),
        Some(CoreRef::Text(text)) => text.to_string_lossy(),
        None => "-".into(),
        other => format!("{other:?}"),
    }).collect::<Vec<_>>().join(" ")
}
fn paste(book: &mut HostSession, from: &[GridArea], to: GridArea, cut: bool, mode: PasteMode) -> Result<PastePlan, String> {
    let snapshot = CopySnapshot::capture_areas(book.host(), from).map_err(|why| why.to_string())?;
    let plan = book.host().prepare_range_transfer(&snapshot, to, cut, false, mode)?;
    go(book, SkinIntent::Command(WorkbookCommand::Paste(plan.clone())));
    Ok(plan)
}
fn color(book: &mut HostSession, area: GridArea, fill: &str) {
    let patch = FormatPatch { fill: Some(fill.into()), ..Default::default() };
    go(book, SkinIntent::Command(WorkbookCommand::FormatCells { areas: vec![area], patch }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__whole_columns_are_copied() {
    let mut book = book();
    put(&mut book, &[(1, 1, "Name"), (2, 1, "3"), (3, 1, "=A2*2"), (2, 2, "5"), (9, 5, "old"), (2, 8, "=SUM(E:E)")]);
    let first = columns(&book, 1, 1);
    color(&mut book, first, "#ff0000");
    // Onto one cell, and what stood in the column goes.
    let to = block(&book, (1, 5), (1, 5));
    paste(&mut book, &[first], to, false, PasteMode::All).unwrap();
    assert_eq!(shown(&book, &[(1, 5), (2, 5), (3, 5), (9, 5), (2, 8)]), "Name 3 6 - 9");
    let style = |book: &HostSession, row, column| book.host().cell_style(cell(book, row, column));
    assert_eq!(style(&book, 500_000, 5), style(&book, 500_000, 1), "the column's own format");
    assert_ne!(style(&book, 500_000, 5), style(&book, 500_000, 6));
    go(&mut book, SkinIntent::Undo);
    assert_eq!(shown(&book, &[(1, 5), (3, 5), (9, 5), (2, 8)]), "- - old 0");
    assert_eq!(style(&book, 500_000, 5), style(&book, 500_000, 6));

    // Two columns on two columns, and columns apart side by side.
    let (from, to) = (columns(&book, 1, 2), columns(&book, 10, 11));
    paste(&mut book, &[from], to, false, PasteMode::Values).unwrap();
    assert_eq!(shown(&book, &[(3, 10), (2, 11)]), "6 5");
    let (apart, to) = ([columns(&book, 2, 2), columns(&book, 8, 8)], block(&book, (1, 13), (1, 13)));
    paste(&mut book, &apart, to, false, PasteMode::Values).unwrap();
    assert_eq!(shown(&book, &[(2, 13), (2, 14)]), "5 0");

    // A whole column fits only from the first row on.
    let to = block(&book, (2, 5), (2, 5));
    assert!(paste(&mut book, &[first], to, false, PasteMode::All).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__many_whole_rows_and_the_whole_sheet_are_copied() {
    let mut book = book();
    put(&mut book, &[(1, 1, "1"), (100, 3, "=A1+6"), (150, 2, "old")]);
    let (from, to) = (block(&book, (1, 1), (100, LAST_COLUMN)), block(&book, (101, 1), (101, 1)));
    paste(&mut book, &[from], to, false, PasteMode::All).unwrap();
    assert_eq!(shown(&book, &[(101, 1), (200, 3), (150, 2)]), "1 7 -");
    let whole = GridArea::full_sheet(sheet(&book));
    let snapshot = CopySnapshot::capture(book.host(), whole).unwrap();
    assert_eq!(snapshot.target(whole).unwrap(), block(&book, (1, 1), (200, 3)));

    // Colored columns up to the edge go as columns, and a colored row crosses them.
    let (far, last) = (columns(&book, 9_000, 16_380), columns(&book, 16_381, LAST_COLUMN));
    color(&mut book, far, "#ff0000");
    color(&mut book, last, "#00ff00");
    let row = block(&book, (7, 1), (7, LAST_COLUMN));
    color(&mut book, row, "#0000ff");
    go(&mut book, SkinIntent::Edit { edits: vec![CellEdit::Sheet(calc_doc_model::SheetEdit::Insert {
        key: calc_doc_model::SheetKey::new(2),
        name: calc_doc_model::SheetName::new(calc_value::ExcelText::from_interop_assignment("Copy")).unwrap(),
        position: std::num::NonZeroU32::new(2).unwrap(),
    })] });
    let copy = book.host().sheets().last().unwrap().id();
    assert_ne!(copy, whole.sheet());
    paste(&mut book, &[whole], GridArea::full_sheet(copy), false, PasteMode::All).unwrap();
    for (row, column) in [(1, 1), (7, 1), (7, 9_000), (7, LAST_COLUMN), (100, 8_999), (100, 9_000), (500_000, 16_380), (500_000, 16_381), (LAST_ROW, LAST_COLUMN)] {
        let style = |sheet| book.host().cell_style(CellKey::new(sheet, row, column).unwrap());
        assert_eq!(style(copy), style(whole.sheet()), "{row} {column}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__references_follow_a_whole_column_that_is_cut() {
    let mut book = book();
    put(&mut book, &[(1, 1, "3"), (2, 1, "=A1*2"), (1, 8, "=SUM(A:A)"), (2, 8, "=SUM(A1:A5000)")]);
    let from = columns(&book, 1, 1);
    color(&mut book, from, "#ff0000");
    let to = columns(&book, 5, 5);
    let plan = paste(&mut book, &[from], to, true, PasteMode::All).unwrap().with_target_selection();
    assert_eq!(shown(&book, &[(1, 1), (1, 5), (2, 5), (1, 8), (2, 8)]), "- 3 6 9 9");
    let text = |row, column| book.host().formula_r1c1(cell(&book, row, column)).unwrap_or_default();
    assert_eq!((text(1, 8).as_str(), text(2, 8).as_str()), ("=SUM(C[-3])", "=SUM(R[-1]C[-3]:R[4998]C[-3])"));
    let style = |row, column| book.host().cell_style(cell(&book, row, column));
    assert_eq!(style(500_000, 1), style(500_000, 2));
    assert_ne!(style(500_000, 5), style(500_000, 2));
    drop(plan);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__one_cells_formats_go_on_whole_columns() {
    let mut book = book();
    put(&mut book, &[(1, 1, "3"), (40, 5, "x")]);
    let from = block(&book, (1, 1), (1, 1));
    color(&mut book, from, "#ff0000");
    let to = columns(&book, 4, 5);
    paste(&mut book, &[from], to, false, PasteMode::Formats).unwrap();
    let style = |row, column| book.host().cell_style(cell(&book, row, column));
    for (row, column) in [(1, 4), (40, 5), (41, 4), (LAST_ROW, 5)] {
        assert_eq!(style(row, column), style(1, 1), "{row} {column}");
    }
    assert_ne!(style(40, 6), style(1, 1));
    assert_eq!(shown(&book, &[(40, 5)]), "x");
}

/// The block around a cell is found by reading each cell beside it once, so that a long list is no slower than a table
/// of the same size.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__the_block_around_a_cell_of_a_long_list_is_found_at_once() {
    let mut book = book();
    let rows: Vec<Vec<String>> = (1..=60_000).map(|row| vec![format!("{row}"), format!("name {row}")]).collect();
    let to = block(&book, (1, 2), (1, 2));
    let plan = prepare_paste(book.host(), PasteSource::External(rows), to, PasteMode::All).unwrap();
    go(&mut book, SkinIntent::Command(WorkbookCommand::Paste(plan)));
    // A step down at the end, a cell that touches the block at a corner, and one apart.
    put(&mut book, &[(60_001, 4, "1"), (60_002, 5, "1"), (60_004, 5, "1"), (30_000, 7, "1")]);
    let found = current_region(book.host().model(), cell(&book, 30_000, 3));
    assert_eq!(found, block(&book, (1, 2), (60_002, 5)));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__most_rows_of_a_long_list_are_hidden_grouped_and_moved_at_once() {
    const LAST: u32 = 20_000;
    let mut book = book();
    put(&mut book, &[(1, 1, "=ROW()"), (LAST + 1, 2, "below")]);
    let first = block(&book, (1, 1), (1, 1));
    let list = block(&book, (2, 1), (LAST, 1));
    paste(&mut book, &[first], list, false, PasteMode::All).unwrap();
    let sheet = sheet(&book);
    let hidden = |book: &HostSession, rows: &[u32]| {
        let definitions = book.host().model().definitions();
        rows.iter().map(|row| definitions.axis_layouts().get(sheet, Axis::Rows, *row).hidden()).collect::<Vec<_>>()
    };
    let hide = |first: u32, last: u32| SkinIntent::Command(WorkbookCommand::AxisFormat {
        sheet, rows: true, first, count: last - first + 1, size_bits: None, hidden: Some(true),
    });

    go(&mut book, hide(2, LAST - 1));
    assert_eq!(hidden(&book, &[1, 2, LAST - 1, LAST]), [false, true, true, false]);
    go(&mut book, SkinIntent::Undo);
    assert_eq!(hidden(&book, &[1, 2, LAST - 1, LAST]), [false; 4]);
    // The rows under the list, to the end of the sheet.
    go(&mut book, hide(LAST + 2, LAST_ROW));
    assert_eq!(hidden(&book, &[1, LAST + 1, LAST + 2, LAST_ROW]), [false, false, true, true]);
    go(&mut book, SkinIntent::Undo);

    let revision = book.host().revision().get();
    let change = OutlineChange::Group { first: 2, last: LAST };
    go(&mut book, SkinIntent::Command(WorkbookCommand::Outline { sheet, rows: true, revision, change }));
    let level = |row| book.host().model().definitions().axis_layouts().get(sheet, Axis::Rows, row).outline_level();
    assert_eq!([1, 2, LAST, LAST + 1].map(level), [0, 1, 1, 0]);

    // Cells go in above the whole list, and out again.
    let area = block(&book, (1, 1), (12_000, 1));
    go(&mut book, SkinIntent::Command(WorkbookCommand::ShiftCells { area, down: true, insert: true, from_after: false }));
    assert_eq!(shown(&book, &[(12_000, 1), (12_001, 1), (LAST + 12_000, 1), (LAST + 1, 2)]), "- 12001 32000 below");
    go(&mut book, SkinIntent::Command(WorkbookCommand::ShiftCells { area, down: true, insert: false, from_after: false }));
    assert_eq!(shown(&book, &[(1, 1), (LAST, 1), (LAST + 1, 1), (LAST + 1, 2)]), "1 20000 - below");
}

/// A copy among many reads as the same copy alone: each kind of formula is worked out in full once only.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7_2__a_copy_among_many_is_the_copy_alone() {
    let formulas = [
        "=A1*2", "=SUM($A$20:A18)", "=SUM(A1:B2)+$B$1", "=LET(A1,2,A1+B3)", "=A1048560", "=\"A1\"&A1", "=A1:A3", "=SEQUENCE(1)+A1",
        "=SUM(A:A)+A2", "=IF(A1>B$20,A$25:A26,1)", "=LOG10(A5)", "=INDEX(A1:A30,ROW())", "=A19#", "=SUM(A1:.B30)", "=@A1:A3", "=XFB1",
    ];
    for formula in formulas {
        let stored = |together: bool| {
            let mut book = book();
            put(&mut book, &[(1, 4, formula)]);
            let from = [block(&book, (1, 4), (1, 4))];
            if together {
                let to = block(&book, (2, 5), (30, 7));
                paste(&mut book, &from, to, false, PasteMode::Formulas).unwrap();
            } else {
                for (row, column) in (2..=30).flat_map(|row| (5..=7).map(move |column| (row, column))) {
                    let to = block(&book, (row, column), (row, column));
                    paste(&mut book, &from, to, false, PasteMode::Formulas).unwrap();
                }
            }
            let model = book.host().model();
            (2..=30).flat_map(|row| (5..=7).map(move |column| (row, column))).map(|(row, column)| {
                let at = cell(&book, row, column);
                (format!("{:?}", model.cell(at)), model.array_containing(at).map(|array| array.kind()), shown_formula(model, at))
            }).collect::<Vec<_>>()
        };
        let (many, alone) = (stored(true), stored(false));
        assert_eq!(many, alone, "{formula}");
        assert!(many.iter().all(|cell| cell.2.is_some()), "{formula}");
    }
}

/// Ctrl+Shift+Down under a list goes to the last row, and what is copied so holds only the used cells, also when the rows
/// at the end of a sheet are hidden.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3zb90__a_block_down_to_hidden_last_rows_is_copied() {
    let mut book = book();
    put(&mut book, &[(1, 1, "3"), (2, 2, "=A1*2"), (9, 8, "old")]);
    let sheet = sheet(&book);
    go(&mut book, SkinIntent::Command(WorkbookCommand::AxisFormat {
        sheet, rows: true, first: LAST_ROW - 3, count: 4, size_bits: None, hidden: Some(true),
    }));
    let from = block(&book, (1, 1), (LAST_ROW, 5));
    let to = block(&book, (1, 7), (1, 7));
    paste(&mut book, &[from], to, false, PasteMode::All).unwrap();
    assert_eq!(shown(&book, &[(1, 7), (2, 8), (9, 8)]), "3 6 -");
}
