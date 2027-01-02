//! Changes of tables that lost data, or left a workbook that could not be saved (a review of 25 December 2026, epic
//! dc-p1ef1). Each is looked at after the change, undone, redone, and saved and opened again.

use super::*;
use calc_host::TableChange as Change;

fn area(sheet: SheetId, first: &str, last: &str) -> GridArea {
    GridArea::new(at(sheet, first), at(sheet, last)).unwrap()
}

fn done(receipt: IntentReceipt) {
    assert!(receipt.accepted(), "{:?}", receipt.error);
}

/// A1:B3 is the table Sales: Item with x and y, Amount with 5 and 9. With its sheet and its part.
fn sales() -> (HostSession, SheetId, String) {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    for (cell, text) in [("A1", "Item"), ("B1", "Amount"), ("A2", "x"), ("B2", "5"), ("A3", "y"), ("B3", "9")] {
        enter(&mut book, at(sheet, cell), text);
    }
    done(table_action(&mut book, Change::Create { area: area(sheet, "A1", "B3"), name: "Sales".into() }));
    let part = book.host().model().definitions().tables()[0].part.clone();
    (book, sheet, part)
}

fn options(part: &str, headers: bool, totals: bool) -> Change {
    Change::Options {
        part: part.into(),
        headers,
        totals,
        style: "TableStyleMedium2".into(),
        row_stripes: true,
        column_stripes: false,
        first_column: false,
        last_column: false,
    }
}

fn shift(part: &str, cells: GridArea, insert: bool) -> Change {
    Change::ShiftRow { part: part.into(), cells, insert }
}

fn resize(part: &str, area: GridArea) -> Change {
    Change::Resize { part: part.into(), area }
}

fn axis(book: &mut HostSession, sheet: SheetId, axis: Axis, change: AxisChange, first: u32) -> IntentReceipt {
    book.dispatch(SkinIntent::EditAxis(AxisEdit::new(sheet, axis, change, first, 1).unwrap()))
}

fn filter(book: &mut HostSession, sheet: SheetId, part: &str, column: u32, value: &str) {
    let revision = book.host().revision().get();
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::TableFilter {
        sheet,
        revision,
        part: part.into(),
        change: calc_host::FilterChange::Column {
            column,
            criteria: Some(calc_doc_model::FilterCriteria::Values { values: vec![value.into()], blank: false }),
        },
    })));
}

fn saved(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    bytes
}

fn reopened(book: &mut HostSession) -> HostSession {
    let mut again = session(&saved(book));
    done(again.dispatch(SkinIntent::Recalculate));
    again
}

/// What `cells` hold, and the number that a formula among them gives.
fn cells(book: &HostSession, cells: &[&str]) -> Vec<String> {
    let host = book.host();
    let sheet = host.sheets()[0].id();
    cells.iter().map(|cell| {
        let cell = at(sheet, cell);
        let text = calc_host::search::entry_text(host.model().cell(cell));
        match calculated(host, cell).and_then(|value| value.as_number()) {
            Some(number) if text.starts_with('=') => format!("{text} is {number}"),
            _ => text,
        }
    }).collect()
}

/// `seen` gives `after` now, once redone, and in the saved file; undone, it gives `before`.
fn stays<T: PartialEq + std::fmt::Debug>(book: &mut HostSession, before: T, after: T, seen: impl Fn(&HostSession) -> T) {
    assert_eq!(seen(book), after, "after the change");
    done(book.dispatch(SkinIntent::Undo));
    assert_eq!(seen(book), before, "undone");
    done(book.dispatch(SkinIntent::Redo));
    assert_eq!(seen(book), after, "redone");
    assert_eq!(seen(&reopened(book)), after, "saved and opened again");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_column_that_leaves_a_longer_table_keeps_its_total_row_cell() {
    let (mut book, sheet, part) = sales();
    done(table_action(&mut book, options(&part, true, true)));
    enter(&mut book, at(sheet, "A4"), "archive");
    let seen = |book: &HostSession| cells(book, &["A4", "B4", "B5"]);
    let before = seen(&book);
    done(table_action(&mut book, resize(&part, area(sheet, "B1", "B5"))));
    stays(&mut book, before, ["archive", "", "=SUBTOTAL(109,Sales[Amount]) is 14"].map(str::to_owned).to_vec(), seen);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_total_moves_down_as_it_reads_after_a_row_was_inserted() {
    let (mut book, sheet, part) = sales();
    done(table_action(&mut book, options(&part, true, true)));
    enter(&mut book, at(sheet, "B4"), "=SUM(B2:B3)");
    done(table_action(&mut book, shift(&part, area(sheet, "A3", "B3"), true)));
    let again = reopened(&mut book);
    for mut book in [book, again] {
        done(table_action(&mut book, resize(&part, area(sheet, "A1", "B6"))));
        stays(&mut book, vec!["=SUM(B2:B4) is 14".to_owned(), String::new()], vec![String::new(), "=SUM(B2:B4) is 14".to_owned()],
            |book| cells(book, &["B5", "B6"]));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_hidden_total_follows_its_cells_when_the_last_data_row_goes() {
    let (mut book, sheet, part) = sales();
    done(table_action(&mut book, options(&part, true, true)));
    enter(&mut book, at(sheet, "B4"), "=B6");
    enter(&mut book, at(sheet, "B6"), "87");
    done(table_action(&mut book, options(&part, true, false)));
    done(axis(&mut book, sheet, Axis::Rows, AxisChange::Delete, 3));
    done(table_action(&mut book, options(&part, true, true)));
    // What the total reads went up with the row and comes down again with it.
    stays(&mut book, vec![String::new(), "87".into(), String::new()], vec!["=B5 is 87".into(), String::new(), "87".into()], |book| cells(book, &["B3", "B4", "B5"]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__several_rows_go_into_a_table_without_data() {
    let (mut book, sheet, part) = sales();
    enter(&mut book, at(sheet, "A5"), "below");
    done(table_action(&mut book, shift(&part, area(sheet, "A2", "B3"), false)));
    done(table_action(&mut book, shift(&part, area(sheet, "A2", "B4"), true)));
    stays(&mut book, (2, "below".to_owned(), String::new()), (4, String::new(), "below".to_owned()), |book| {
        let shown = cells(book, &["A4", "A6"]);
        (book.host().model().definitions().tables()[0].area.last().row(), shown[0].clone(), shown[1].clone())
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_column_name_with_an_exclamation_mark_is_no_sheet() {
    let (mut book, sheet, _) = sales();
    enter(&mut book, at(sheet, "B1"), "Sales!");
    enter(&mut book, at(sheet, "F1"), "=SUM(Sales[Sales!])");
    enter(&mut book, at(sheet, "F2"), "=Sales[@Sales!]*2");
    // A copy names the column too.
    let copied = calc_host::CopySnapshot::capture(book.host(), area(sheet, "F2", "F2")).unwrap();
    let plan = book.host().prepare_range_transfer(&copied, area(sheet, "F3", "F3"), false, false, calc_host::PasteMode::All).unwrap();
    let edits = plan.into_edits(book.host()).unwrap();
    done(book.dispatch(SkinIntent::Edit { edits }));
    assert_eq!(cells(&book, &["F1", "F3"]), ["=SUM(Sales[Sales!]) is 14", "=Sales[[#This Row],[Sales!]]*2 is 18"]);
    done(axis(&mut book, sheet, Axis::Columns, AxisChange::Delete, 2));
    stays(&mut book, "=SUM(Sales[Sales!]) is 14".to_owned(), "=SUM(#REF!)".to_owned(), |book| {
        let at = if book.host().model().definitions().tables()[0].columns.len() == 2 { "F1" } else { "E1" };
        cells(book, &[at])[0].clone()
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_new_column_does_not_take_the_binding_of_a_deleted_one() {
    let (mut book, sheet, part) = sales();
    let bytes = package_with_part_from(&saved(&mut book), &part, |xml| {
        xml.replacen("<table ", "<table tableType=\"xml\" ", 1)
            .replace("name=\"Amount\"/>", r#"name="Amount"><xmlColumnPr mapId="1" xpath="/root/record/amount" xmlDataType="double"/></tableColumn>"#)
    });
    assert!(part_text(&bytes, &part).contains("xmlColumnPr"));
    let mut book = session(&bytes);
    let cells = area(sheet, "B1", "B3");
    done(table_action(&mut book, Change::DeleteColumn { part: part.clone(), cells }));
    done(table_action(&mut book, Change::InsertColumn { part: part.clone(), cells }));
    enter(&mut book, at(sheet, "B1"), "Amount");
    let xml = part_text(&saved(&mut book), &part);
    assert!(!xml.contains("xmlColumnPr") && xml.contains("id=\"3\""), "{xml}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_new_column_of_a_query_table_is_a_field_without_data() {
    const QUERY: &str = "xl/queryTables/queryTable1.xml";
    let (bytes, part, names) = query_table_package();
    let mut book = session(&bytes);
    let sheet = book.host().sheets()[0].id();
    let cells = area(sheet, "B1", "B3");
    done(table_action(&mut book, Change::DeleteColumn { part: part.clone(), cells }));
    done(table_action(&mut book, Change::InsertColumn { part: part.clone(), cells }));
    // It is called as the query's own column was.
    enter(&mut book, at(sheet, "B1"), &names[1]);
    let written = saved(&mut book);
    let (table, query) = (part_text(&written, &part), part_text(&written, QUERY));
    assert!(table.contains("uniqueName=\"3\" queryTableFieldId=\"3\""), "{table}");
    assert!(query.contains("id=\"3\" dataBound=\"0\" tableColumnId=\"3\""), "{query}");
    assert!(query.contains(&format!("name=\"{}\"/></queryTableDeletedFields>", names[1])), "{query}");

    // The highest number of a field is taken: the new ones take that and a free one.
    let full = package_with_part_from(&bytes, QUERY, |xml| xml.replace("nextId=\"3\"", "nextId=\"4294967295\""));
    let mut book = session(&full);
    done(table_action(&mut book, resize(&part, area(sheet, "A1", "D3"))));
    let query = part_text(&saved(&mut book), QUERY);
    for wanted in ["id=\"4294967295\" dataBound=\"0\"", "id=\"3\" dataBound=\"0\"", "nextId=\"4294967295\""] {
        assert!(query.contains(wanted), "{wanted}: {query}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_table_is_not_pushed_past_the_edge_of_the_sheet() {
    let refused = |book: &mut HostSession, sheet, of, first| {
        let receipt = axis(book, sheet, of, AxisChange::Insert, first);
        assert!(!receipt.accepted(), "{of:?} {first}");
    };
    // The only data row, which is empty.
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    enter(&mut book, at(sheet, "A1048575"), "Qty");
    done(table_action(&mut book, Change::Create { area: area(sheet, "A1048575", "A1048576"), name: "Sales".into() }));
    refused(&mut book, sheet, Axis::Rows, 1);
    assert_eq!(book.host().model().definitions().tables()[0].area.row_count(), 2);
    // A last column without cells, with the header row off.
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    for (cell, text) in [("XFC1", "Left"), ("XFD1", "Right"), ("XFC2", "5"), ("XFC3", "9")] {
        enter(&mut book, at(sheet, cell), text);
    }
    done(table_action(&mut book, Change::Create { area: area(sheet, "XFC1", "XFD3"), name: "Sales".into() }));
    let part = book.host().model().definitions().tables()[0].part.clone();
    done(table_action(&mut book, options(&part, false, false)));
    for first in [1, 16_384] {
        refused(&mut book, sheet, Axis::Columns, first);
    }
    let table = &book.host().model().definitions().tables()[0];
    assert_eq!((table.area.column_count(), table.columns.len()), (2, 2));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_note_or_a_link_is_not_pushed_past_the_edge_of_the_sheet() {
    let (mut book, sheet, part) = sales();
    let note = calc_host::ReviewAction::Create {
        parent: None,
        threaded: false,
        author: "Local".into(),
        text: "important".into(),
        timestamp: String::new(),
    };
    done(review_action(&mut book, at(sheet, "A1048576"), note));
    let link = calc_doc_model::ReviewLink {
        area: GridArea::cell(at(sheet, "XFD2")),
        source: None,
        target: Some("https://example.com".into()),
        location: None,
        display: None,
        tooltip: None,
    };
    done(book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::ReviewLinks { sheet, links: vec![link] }] }));
    let opened = reopened(&mut book);
    for mut book in [book, opened] {
        for change in [shift(&part, area(sheet, "A3", "B3"), true), Change::InsertColumn { part: part.clone(), cells: area(sheet, "B1", "B3") }] {
            let receipt = table_action(&mut book, change);
            assert!(format!("{:?}", receipt.error).contains("off the end of the worksheet"), "{:?}", receipt.error);
        }
        let definitions = book.host().model().definitions();
        assert_eq!((definitions.review_notes(sheet).len(), definitions.review_links(sheet).len()), (1, 1));
        // Deleting rows leaves both where they belong.
        done(table_action(&mut book, shift(&part, area(sheet, "A3", "B3"), false)));
        assert_eq!(book.host().model().definitions().review_notes(sheet)[0].at, at(sheet, "A1048575"));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_chart_of_the_file_never_loses_a_row_of_the_table() {
    let (mut book, sheet, part) = sales();
    let revision = book.host().revision().get();
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::ChartCreate {
        revision,
        area: area(sheet, "A1", "B3"),
        kind: "column".into(),
        rows: false,
        headers: true,
        categories: true,
    })));
    let mut book = reopened(&mut book);
    done(axis(&mut book, sheet, Axis::Rows, AxisChange::Insert, 1));
    let mut again = reopened(&mut book);
    let change = || shift(&part, area(sheet, "A4", "B4"), true);
    // The same with the insertion still unsaved.
    done(table_action(&mut book, change()));
    done(table_action(&mut again, change()));
    let series = |book: &HostSession| {
        let host = book.host();
        let mut chart = host.current_chart(sheet, &host.model().definitions().charts(sheet)[0]).into_owned();
        chart.formulas_mut().map(|text| text.clone()).collect::<Vec<_>>()
    };
    let texts = |last: u32| vec!["Sheet1!$B$2".to_owned(), format!("Sheet1!$A$3:$A${last}"), format!("Sheet1!$B$3:$B${last}")];
    stays(&mut book, texts(4), texts(5), series);
    stays(&mut again, texts(4), texts(5), series);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_of_the_file_follows_its_table_after_rows_or_columns_moved() {
    let (mut book, sheet, _) = sales();
    let revision = book.host().revision().get();
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::ChartCreate {
        revision,
        area: area(sheet, "A1", "B3"),
        kind: "column".into(),
        rows: false,
        headers: true,
        categories: true,
    })));
    let bytes = saved(&mut book);
    let open = || {
        let mut book = session(&bytes);
        done(book.dispatch(SkinIntent::Recalculate));
        book
    };
    let series = |book: &HostSession| {
        let host = book.host();
        let mut chart = host.current_chart(sheet, &host.model().definitions().charts(sheet)[0]).into_owned();
        chart.formulas_mut().map(|text| text.clone()).collect::<Vec<_>>()
    };
    let texts = |columns: [&str; 2], top: u32, last: u32| {
        let [items, amounts] = columns;
        vec![format!("Sheet1!${amounts}${top}"), format!("Sheet1!${items}${}:${items}${last}", top + 1), format!("Sheet1!${amounts}${}:${amounts}${last}", top + 1)]
    };
    let ab = ["A", "B"];
    // What was inserted or deleted, where the chart's cells are then, and what is typed under the table.
    for (edits, columns, top, under) in [
        (vec![(Axis::Rows, AxisChange::Insert, 50)], ab, 1, "B4"),
        (vec![(Axis::Columns, AxisChange::Delete, 9)], ab, 1, "B4"),
        (vec![(Axis::Rows, AxisChange::Insert, 1)], ab, 2, "B5"),
        (vec![(Axis::Columns, AxisChange::Insert, 1)], ["B", "C"], 1, "C4"),
        // The row under the table is a new one, which the file has no name for.
        (vec![(Axis::Rows, AxisChange::Insert, 4)], ab, 1, "B4"),
        (vec![(Axis::Rows, AxisChange::Insert, 4), (Axis::Rows, AxisChange::Insert, 1)], ab, 2, "B5"),
    ] {
        let mut book = open();
        for (on, change, first) in &edits {
            done(axis(&mut book, sheet, *on, *change, *first));
        }
        let before = texts(columns, top, top + 2);
        assert_eq!(series(&book), before, "{edits:?}");
        enter(&mut book, at(sheet, under), "43");
        stays(&mut book, before, texts(columns, top, top + 3), series);
        // What moves later moves the longer range, and the table can let the row go again.
        done(axis(&mut book, sheet, Axis::Rows, AxisChange::Insert, 1));
        assert_eq!(series(&book), texts(columns, top + 1, top + 4), "{edits:?}");
        let table = book.host().model().definitions().tables()[0].clone();
        let shorter = GridArea::new(table.area.first(), CellKey::new(sheet, top + 3, table.area.last().column()).unwrap()).unwrap();
        done(table_action(&mut book, resize(&table.part, shorter)));
        stays(&mut book, texts(columns, top + 1, top + 4), texts(columns, top + 1, top + 3), series);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__rows_come_back_when_the_filtered_column_of_the_sheet_is_deleted() {
    for (also, shown) in [(None, 2.0), (Some("y"), 1.0)] {
        let (mut book, sheet, part) = sales();
        enter(&mut book, at(sheet, "F1"), "=SUBTOTAL(3,Sales[Item])");
        filter(&mut book, sheet, &part, 2, if also.is_some() { "5" } else { "9" });
        if let Some(item) = also {
            filter(&mut book, sheet, &part, 1, item);
        }
        let seen = |book: &HostSession| {
            let host = book.host();
            let table = &host.model().definitions().tables()[0];
            let at = at(sheet, if table.columns.len() == 2 { "F1" } else { "E1" });
            let filter = table.filter.as_ref().unwrap();
            (calculated(host, at).and_then(|value| value.as_number()), filter.columns.len(), filter.filtered_rows.len())
        };
        let before = seen(&book);
        done(axis(&mut book, sheet, Axis::Columns, AxisChange::Delete, 2));
        stays(&mut book, before, (Some(shown), usize::from(also.is_some()), if also.is_some() { 1 } else { 0 }), seen);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_rule_beside_a_table_stays_one_when_rows_come_or_go() {
    let ranges = |book: &HostSession| {
        let sheet = book.host().sheets()[0].id();
        let definitions = book.host().model().definitions();
        let name = |area: &GridArea| [area.first(), area.last()].map(|at| format!("{}{}", char::from(b'A' + at.column() as u8 - 1), at.row())).join(":");
        let mut formats: Vec<String> = definitions.conditional_rules(sheet).iter()
            .map(|rule| format!("{} {}", rule.areas.iter().map(name).collect::<Vec<_>>().join(","), rule.formulas[0])).collect();
        let mut checks: Vec<String> = definitions.validations(sheet).iter()
            .map(|rule| format!("{} {}", rule.areas.iter().map(|&(top, left, bottom, right)| {
                name(&GridArea::new(CellKey::new(sheet, top, left).unwrap(), CellKey::new(sheet, bottom, right).unwrap()).unwrap())
            }).collect::<Vec<_>>().join(","), rule.formula1.as_deref().unwrap())).collect();
        formats.sort();
        checks.sort();
        assert_eq!(formats, checks);
        formats
    };
    // (the rule's cells and test before, the inserted or deleted rows, and the rules after)
    for (cells, test, rows, insert, after) in [
        // Beside the table the rule stays one and reads as its first cell does (Excel 16.0.20625, 25 December 2026).
        ("E2:E3", "B2&gt;7", ("A3", "B3"), true, vec!["E2:E3 B2>7"]),
        ("E2:F3", "B2&gt;7", ("A3", "B3"), true, vec!["E2:F3 B2>7"]),
        ("E2:E3", "$B$3&gt;7", ("A3", "B3"), true, vec!["E2:E3 $B$4>7"]),
        ("E2:E3", "D2&gt;7", ("A3", "B3"), true, vec!["E2:E3 D2>7"]),
        ("E3:E6", "B2&gt;7", ("A3", "B3"), true, vec!["E3:E6 B2>7"]),
        ("E3:E6", "B2&gt;7", ("A2", "B2"), false, vec!["E3:E6 #REF!>7"]),
        // In the table: a cell that goes down tests the cell beside the table where it was.
        ("B2:B3", "$E2&gt;7", ("A3", "B3"), true, vec!["B2:B3 $E2>7", "B4:B4 $E3>7"]),
        ("B2:B3", "A2&gt;7", ("A3", "B3"), true, vec!["B2:B4 A2>7"]),
    ] {
        let (mut book, sheet, part) = sales();
        let bytes = package_with_part_from(&saved(&mut book), "xl/worksheets/sheet1.xml", |xml| {
            xml.replace("</sheetData>", &format!(r#"</sheetData><conditionalFormatting sqref="{cells}"><cfRule type="expression" priority="1"><formula>{test}</formula></cfRule></conditionalFormatting><dataValidations count="1"><dataValidation type="custom" sqref="{cells}"><formula1>{test}</formula1></dataValidation></dataValidations>"#))
        });
        let mut book = session(&bytes);
        let before = ranges(&book);
        done(table_action(&mut book, shift(&part, area(sheet, rows.0, rows.1), insert)));
        stays(&mut book, before, after.into_iter().map(str::to_owned).collect(), ranges);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_sort_that_the_model_does_not_hold_stays_with_its_column() {
    let (mut book, sheet, part) = sales();
    let bytes = package_with_part_from(&saved(&mut book), &part, |xml| {
        xml.replace("<tableColumns ", r#"<sortState ref="A2:B3"><sortCondition sortBy="cellColor" ref="B2:B3" dxfId="99"/></sortState><tableColumns "#)
    });
    let sort = |book: &mut HostSession| {
        let xml = part_text(&saved(book), &part).replace(" xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"", "");
        xml.find("<sortState").map(|from| xml[from..xml.find("</sortState>").unwrap()].to_owned())
    };
    let state = |body: &str, key: &str| Some(format!(r#"<sortState ref="{body}"><sortCondition sortBy="cellColor" ref="{key}" dxfId="99"/>"#));
    let mut book = session(&bytes);
    done(table_action(&mut book, resize(&part, area(sheet, "A1", "B4"))));
    assert_eq!(sort(&mut book), state("A2:B4", "B2:B4"));
    done(book.dispatch(SkinIntent::Undo));
    assert_eq!(sort(&mut book), state("A2:B3", "B2:B3"));
    done(table_action(&mut book, Change::InsertColumn { part: part.clone(), cells: area(sheet, "B1", "B3") }));
    assert_eq!(sort(&mut book), state("A2:C3", "C2:C3"));
    assert_eq!(sort(&mut reopened(&mut book)), state("A2:C3", "C2:C3"));
    done(table_action(&mut book, Change::DeleteColumn { part: part.clone(), cells: area(sheet, "C1", "C3") }));
    assert_eq!(sort(&mut book), None);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_table_as_wide_as_the_sheet_names_its_blank_headers() {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    enter(&mut book, at(sheet, "C1"), "column2");
    let started = std::time::Instant::now();
    done(table_action(&mut book, Change::Create { area: area(sheet, "A1", "XFD2"), name: "Wide".into() }));
    let columns = &book.host().model().definitions().tables()[0].columns;
    assert_eq!((columns[1].as_str(), columns[2].as_str(), columns[16_383].as_str()), ("Column3", "column2", "Column16384"));
    eprintln!("a table of 16,384 columns: {:?}", started.elapsed());
}

/// A table at B1:D4 resized to other columns, with a name of its own in the cell beside it or not, with and without a total
/// row: names, formulas, totals and the cells of the columns that leave are Excel's (16.0.20625).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1_7__a_table_resized_to_other_columns_is_excels() {
    let answers: std::collections::BTreeMap<(&str, &str), &str> = include_str!("fixtures/tables/names.tsv").lines()
        .filter_map(|line| line.split_once('\t').and_then(|(label, rest)| rest.split_once('\t').map(|(what, answer)| ((label, what), answer))))
        .collect();
    let mut wrong = Vec::new();
    for head in ["Qty", "Left", ""] {
        for to in ["A1:D4", "A1:C4", "C1:D4", "C1:E5", "A1:D6"] {
            for totals in [false, true] {
                let label = format!("B head '{head}' to {to} totals {}", if totals { "True" } else { "False" });
                let mut book = session(&calc_host::blank_package());
                let sheet = book.host().sheets()[0].id();
                for (cell, text) in [("A1", head), ("B1", "Item"), ("C1", "Qty"), ("D1", "Twice"), ("A2", "l2"), ("B2", "a"), ("C2", "1"),
                    ("A3", "l3"), ("B3", "b"), ("C3", "2"), ("A4", "l4"), ("B4", "c"), ("C4", "3")]
                {
                    if !text.is_empty() {
                        enter(&mut book, at(sheet, cell), text);
                    }
                }
                done(table_action(&mut book, Change::Create { area: area(sheet, "B1", "D4"), name: "T".into() }));
                let table = book.host().model().definitions().tables()[0].clone();
                enter(&mut book, at(sheet, "D2"), "=[@Qty]*2");
                if totals {
                    done(table_action(&mut book, options(&table.part, true, true)));
                    enter(&mut book, at(sheet, "C5"), "=SUBTOTAL(109,[Qty])");
                    enter(&mut book, at(sheet, "A5"), "beside");
                }
                enter(&mut book, at(sheet, "H1"), "=SUM(T[Twice])");
                enter(&mut book, at(sheet, "H2"), "=COUNTA(T[Item])");
                let (first, last) = to.split_once(':').unwrap();
                // Excel's Resize from a program names the rows without the total row, unless they reach past it.
                let last = answers[&(label.as_str(), "resize")].split_once(':').map_or(last, |(_, last)| last);
                done(table_action(&mut book, resize(&table.part, area(sheet, first, last))));
                let seen = |book: &HostSession| {
                    let host = book.host();
                    let table = &host.model().definitions().tables()[0];
                    let names: Vec<_> = table.columns.iter().map(|column| column.as_str()).collect();
                    let mut cells = Vec::new();
                    for column in 1..=8 {
                        for row in 1..=9 {
                            let cell = CellKey::new(sheet, row, column).unwrap();
                            let text = calc_host::shown_formula(host.model(), cell).unwrap_or_else(|| calc_host::search::entry_text(host.model().cell(cell)));
                            if text.is_empty() {
                                continue;
                            }
                            let shown = match calculated(host, cell) {
                                Some(value) if text.starts_with('=') => value.as_number().map_or_else(|| "#REF!".to_owned(), |number| number.to_string()),
                                _ => text.clone(),
                            };
                            cells.push(format!("{}{row} {} -> {shown}", char::from(b'A' + column as u8 - 1), text));
                        }
                    }
                    cells.sort();
                    (names.join(" | "), cells)
                };
                let mut cells: Vec<_> = answers[&(label.as_str(), "cells")].trim_start_matches("String ").split(" ; ").map(str::to_owned).collect();
                cells.sort();
                let expected = (answers[&(label.as_str(), "names")].trim_start_matches("String ").to_owned(), cells);
                for (when, found) in [("now", seen(&book)), ("opened again", seen(&reopened(&mut book)))] {
                    if found != expected {
                        let only = |one: &[String], other: &[String]| one.iter().filter(|cell| !other.contains(cell)).cloned().collect::<Vec<_>>();
                        wrong.push(format!("{label} {when}: {} for {}, {:?} for {:?}", found.0, expected.0, only(&found.1, &expected.1), only(&expected.1, &found.1)));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Where a resized table may stand.
    for (to, allowed) in [(("B2", "D5"), false), (("F1", "G4"), false), (("D1", "F4"), true), (("A1", "B4"), true)] {
        let mut book = session(&calc_host::blank_package());
        let sheet = book.host().sheets()[0].id();
        for (cell, text) in [("B1", "Item"), ("C1", "Qty"), ("D1", "Twice"), ("B2", "a"), ("C2", "1"), ("D2", "2")] {
            enter(&mut book, at(sheet, cell), text);
        }
        done(table_action(&mut book, Change::Create { area: area(sheet, "B1", "D4"), name: "T".into() }));
        let part = book.host().model().definitions().tables()[0].part.clone();
        assert_eq!(table_action(&mut book, resize(&part, area(sheet, to.0, to.1))).accepted(), allowed, "{to:?}");
    }
}

/// The tables with where they are and their column formulas, then what the cells of `sheet` hold.
fn tables_and(book: &HostSession, sheet: usize, names: &[&str]) -> Vec<String> {
    let host = book.host();
    let tables = host.model().definitions().tables().iter().map(|table| {
        let columns = table.columns.join(",");
        let on = host.sheets().iter().position(|sheet| sheet.id() == table.area.first().sheet()).unwrap();
        let (first, last) = (table.area.first(), table.area.last());
        format!("{} on {on}: {},{} to {},{} [{columns}]", table.display_name, first.row(), first.column(), last.row(), last.column())
    });
    let id = host.sheets()[sheet].id();
    let cells = names.iter().map(|name| {
        let cell = at(id, name);
        let text = calc_host::search::entry_text(host.model().cell(cell));
        let number = calculated(host, cell).and_then(|value| value.as_number());
        number.map_or(text.clone(), |number| format!("{text} is {number}"))
    });
    tables.chain(cells).collect()
}

fn transfer(book: &mut HostSession, from: GridArea, to: CellKey, cut: bool) {
    let snapshot = calc_host::CopySnapshot::capture_areas(book.host(), &[from]).unwrap();
    let to = GridArea::new(to, to).unwrap();
    let plan = book.host().prepare_range_transfer(&snapshot, to, cut, false, calc_host::PasteMode::All).unwrap();
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Paste(plan))));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mlgfi__a_copied_table_and_a_cut_one_stay_tables_in_the_saved_file() {
    let (mut book, sheet, _) = sales();
    enter(&mut book, at(sheet, "C1"), "Double");
    enter(&mut book, at(sheet, "C2"), "=[@Amount]*2");
    enter(&mut book, at(sheet, "H1"), "=SUM(Sales[Double])");
    let change = calc_host::SheetChange::Add { name: "Other".into() };
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet { sheet: None, change })));
    let other = book.host().sheets()[1].id();

    let seen = |book: &HostSession| tables_and(book, 1, &["B2", "C2", "D4"]);
    let before = seen(&book);
    transfer(&mut book, area(sheet, "A1", "C3"), at(other, "B2"), false);
    let after = seen(&book);
    assert_eq!(after, [
        "Sales on 0: 1,1 to 3,3 [Item,Amount,Double]",
        "Sales3 on 1: 2,2 to 4,4 [Item,Amount,Double]",
        "Item",
        "Amount",
        "=Sales3[[#This Row],[Amount]]*2 is 18",
    ]);
    stays(&mut book, before, after, seen);

    let seen = |book: &HostSession| tables_and(book, 0, &["A1", "H1"]);
    let before = seen(&book);
    transfer(&mut book, area(sheet, "A1", "C3"), at(other, "B10"), true);
    let after = seen(&book);
    assert_eq!(after[after.len() - 2..], ["", "=SUM(Sales[Double]) is 28"]);
    assert!(after.contains(&"Sales on 1: 10,2 to 12,4 [Item,Amount,Double]".to_owned()), "{after:?}");
    stays(&mut book, before, after, seen);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__a_table_takes_the_place_of_the_filter_buttons_of_its_range() {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    for (cell, text) in [("A1", "Item"), ("B1", "Amount"), ("A2", "x"), ("B2", "5"), ("A3", "y"), ("B3", "9")] {
        enter(&mut book, at(sheet, cell), text);
    }
    let whole = area(sheet, "A1", "B3");
    let filter = calc_doc_model::AutoFilter::new(whole);
    done(book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::AutoFilter { sheet, filter: Some(filter) }] }));
    let seen = |book: &HostSession| {
        let definitions = book.host().model().definitions();
        (definitions.auto_filter(book.host().sheets()[0].id()).is_some(), definitions.tables().iter().map(|table| table.filter.is_some()).collect::<Vec<_>>())
    };
    let create = |area| Change::Create { area, name: "Sales".into() };
    // A table over a part of the list would leave the filter half covered.
    assert!(!table_action(&mut book, create(area(sheet, "A1", "A3"))).accepted());
    let before = seen(&book);
    assert_eq!(before, (true, vec![]));
    done(table_action(&mut book, create(whole)));
    stays(&mut book, before, (false, vec![true]), seen);
}

/// A filter that leaves out one of very many values keeps all the others by name.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__a_filter_keeps_more_than_ten_thousand_values() {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    enter(&mut book, at(sheet, "A1"), "Number");
    enter(&mut book, at(sheet, "A2"), "7");
    let mut filter = calc_doc_model::AutoFilter::new(area(sheet, "A1", "A2"));
    let values: Vec<String> = (1..=12_000).map(|value| value.to_string()).collect();
    filter.columns.insert(1, calc_doc_model::FilterCriteria::Values { values, blank: false });
    done(book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::AutoFilter { sheet, filter: Some(filter.clone()) }] }));
    let again = reopened(&mut book);
    assert_eq!(again.host().model().definitions().auto_filter(again.host().sheets()[0].id()).map(|filter| &filter.columns), Some(&filter.columns));
}

/// A table that got a row and lost another stands where the file had it, and so do its data validation and a merged area.
/// The saved file must not have them a row higher (docs/reviews/codex, short-trip.md).
#[test]
fn what_is_back_where_the_file_had_it_after_rows_came_and_went_is_saved_there() {
    let (mut book, sheet, _) = sales();
    let rule = calc_doc_model::Validation {
        areas: vec![(2, 1, 3, 1)], kind: "textLength".into(), operator: "lessThan".into(), formula1: Some("9".into()), formula2: None,
        authored_copy: false, source: None, allow_blank: true, show_input: true, show_error: true, in_cell_dropdown: true,
        error_style: "stop".into(), error_title: None, error: None, prompt_title: None, prompt: None, ime_mode: None,
    };
    done(book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::Validations { sheet, rules: vec![rule] }] }));
    let mut book = session(&saved(&mut book));
    let sheet = book.host().sheets()[0].id();
    let part = book.host().model().definitions().tables()[0].part.clone();
    enter(&mut book, at(sheet, "A4"), "z");
    done(table_action(&mut book, resize(&part, area(sheet, "A1", "B4"))));
    done(axis(&mut book, sheet, Axis::Rows, AxisChange::Delete, 2));
    let seen = |book: &HostSession| {
        let definitions = book.host().model().definitions();
        (definitions.tables()[0].area, definitions.validations(sheet).iter().map(|rule| rule.areas.clone()).collect::<Vec<_>>())
    };
    let before = seen(&book);
    assert_eq!(before.0, area(sheet, "A1", "B3"));
    assert_eq!(seen(&reopened(&mut book)), before);
}

fn number(book: &HostSession, cell: &str) -> Option<f64> {
    let host = book.host();
    calculated(host, at(host.sheets()[0].id(), cell)).and_then(|value| value.as_number())
}

/// The rows of the first sheet that do not show.
fn hidden(book: &HostSession) -> Vec<u32> {
    let host = book.host();
    host.model().definitions().hidden_rows(host.sheets()[0].id(), 1, 20).map(|(row, _)| row).collect()
}

fn sheet_filter(book: &mut HostSession, sheet: SheetId, change: calc_host::FilterChange) {
    let revision = book.host().revision().get();
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::AutoFilter { sheet, revision, change })));
}

fn sheet_filter_for(book: &mut HostSession, area: GridArea, value: &str) {
    sheet_filter(book, area.sheet(), calc_host::FilterChange::EnableColumn {
        area,
        column: area.first().column(),
        criteria: Some(calc_doc_model::FilterCriteria::Values { values: vec![value.into()], blank: false }),
    });
}

fn calculate_all(book: &mut HostSession) {
    let scope = calc_host::CalcScope::Workbook;
    done(book.dispatch(SkinIntent::Calculate { scope, selection: calc_host::EvalSelection::ForceAll }));
}

fn hide(book: &mut HostSession, sheet: SheetId, row: u32, hide: bool) {
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::AxisFormat {
        sheet,
        rows: true,
        first: row,
        count: 1,
        size_bits: None,
        hidden: Some(hide),
    })));
}

/// Excel 16.0.20729, engine cases ms-sortkeys-adjacent, -besidetable, -gone and -show: of lists side by side the one
/// filtered last decides which of its rows show, also where another one's condition hides them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h97ny__the_last_filter_of_lists_side_by_side_decides_about_their_rows() {
    let (mut book, sheet, part) = sales();
    for (cell, text) in [("D1", "Name"), ("D2", "p"), ("D3", "q"), ("D4", "p")] {
        enter(&mut book, at(sheet, cell), text);
    }
    enter(&mut book, at(sheet, "F1"), "=SUBTOTAL(109,B2:B3)");
    filter(&mut book, sheet, &part, 1, "y");
    assert_eq!((hidden(&book), number(&book, "F1")), (vec![2], Some(9.0)));
    let seen = |book: &HostSession| (hidden(book), number(book, "F1"));
    let before = seen(&book);
    sheet_filter_for(&mut book, area(sheet, "D1", "D4"), "p");
    stays(&mut book, before, (vec![3], Some(5.0)), seen);
    // The table's own filter again, and it decides again about its rows, not about the one below.
    filter(&mut book, sheet, &part, 1, "y");
    assert_eq!(seen(&book), (vec![2], Some(9.0)));
}

/// Excel 16.0.20729, engine cases ms-fitpaths-dfhidden and -dfreverse: a filter leaves the blank rows below what the
/// sheet uses, and a row hidden there by hand stays hidden when the filter goes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h97ny__a_filter_leaves_the_rows_below_what_the_sheet_uses() {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    for (cell, text) in [("A1", "K"), ("E1", "K"), ("B1", "Flag"), ("B2", "yes"), ("B4", "no"), ("A2", "1"), ("F1", "=DCOUNT(A1:A10,,E1:E2)")] {
        enter(&mut book, at(sheet, cell), text);
    }
    sheet_filter_for(&mut book, area(sheet, "B1", "B10"), "yes");
    assert_eq!(hidden(&book), [3, 4]);
    hide(&mut book, sheet, 10, true);
    assert_eq!((hidden(&book), number(&book, "F1")), (vec![3, 4, 10], Some(9.0)));
    sheet_filter(&mut book, sheet, calc_host::FilterChange::Remove);
    assert_eq!(hidden(&book), [10]);
    // The row counts for the calculation that showing it starts, and not for a later one.
    hide(&mut book, sheet, 10, false);
    assert_eq!((hidden(&book), number(&book, "F1")), (vec![], Some(9.0)));
    calculate_all(&mut book);
    assert_eq!(number(&book, "F1"), Some(3.0));
}

/// Excel 16.0.20729, engine cases ms-filterresize-shrink and filterhide-shrink: a table that gets smaller shows the rows
/// that leave it, and only the formulas that name the table are calculated.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h97ny__a_smaller_table_calculates_only_what_names_it() {
    let (mut book, sheet, part) = sales();
    for (cell, text) in [("F1", "=SUBTOTAL(109,B3)"), ("G1", "=SUM(Sales[Amount])")] {
        enter(&mut book, at(sheet, cell), text);
    }
    filter(&mut book, sheet, &part, 1, "x");
    assert_eq!((hidden(&book), number(&book, "F1"), number(&book, "G1")), (vec![3], Some(0.0), Some(14.0)));
    done(table_action(&mut book, resize(&part, area(sheet, "A1", "B2"))));
    assert_eq!((hidden(&book), number(&book, "F1"), number(&book, "G1")), (vec![], Some(0.0), Some(5.0)));
    calculate_all(&mut book);
    assert_eq!(number(&book, "F1"), Some(9.0));
}

/// Excel 16.0.20729, engine case cw-filtervolatile-sumif: SUMIF with a sum range smaller than its range makes its formula
/// one that every calculation calculates.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h97ny__sumif_with_a_smaller_sum_range_is_calculated_every_time() {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    let filled = [("A1", "Amount"), ("A2", "2"), ("A3", "4"), ("D4", "8"), ("H8", "1"), ("H9", "2"), ("I8", "1"), ("I9", "-1")];
    for (cell, text) in filled {
        enter(&mut book, at(sheet, cell), text);
    }
    for (cell, sums) in [("F1", "I8"), ("F2", "I8:I9")] {
        enter(&mut book, at(sheet, cell), &format!("=SUBTOTAL(9,D4)+SUMIF(H8:H9,\">0\",{sums})"));
    }
    hide(&mut book, sheet, 4, true);
    sheet_filter_for(&mut book, area(sheet, "A1", "A3"), "2");
    assert_eq!([number(&book, "F1"), number(&book, "F2")], [Some(0.0), Some(8.0)]);
}

/// Excel 16.0.20729, engine case ms-dbedit-frommany: a spill that got shorter since the file was saved ends where it ends
/// now, for DCOUNT as for Ctrl+End.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h97ny__the_used_rows_end_with_a_spill_that_got_shorter() {
    let mut book = session(&calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    for (cell, text) in [("A1", "K"), ("A2", "1"), ("E1", "K"), ("J1", "7"), ("H2", "=SEQUENCE(J1)"), ("K1", "=DCOUNT(A1:B20,,E1:E2)")] {
        enter(&mut book, at(sheet, cell), text);
    }
    let mut book = reopened(&mut book);
    let sheet = book.host().sheets()[0].id();
    calculate_all(&mut book);
    assert_eq!((number(&book, "K1"), book.host().used_end(sheet).map(|at| at.row())), (Some(7.0), Some(8)));
    enter(&mut book, at(sheet, "J1"), "2");
    calculate_all(&mut book);
    assert_eq!((number(&book, "K1"), book.host().used_end(sheet).map(|at| at.row())), (Some(2.0), Some(3)));
}

/// Excel 16.0.20729, engine cases ms-fitpaths-dname and -dplace: the blank input cell of a what-if table is in use while
/// the table is there, if a formula reads it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h97ny__the_blank_input_of_a_what_if_table_is_in_use_when_read() {
    for (read, counted) in [("+0*B10", 9.0), ("", 2.0)] {
        let mut book = session(&calc_host::blank_package());
        let sheet = book.host().sheets()[0].id();
        for (cell, text) in [("A1", "K"), ("A2", "1"), ("E1", "K"), ("C2", "5"), ("C3", "8")] {
            enter(&mut book, at(sheet, cell), text);
        }
        enter(&mut book, at(sheet, "D1"), &format!("=DCOUNT(A1:A12,,E1:E2){read}"));
        let input = calc_doc_model::DataTableInputs::Column(at(sheet, "B10"));
        let table = calc_doc_model::DataTable::new(area(sheet, "D2", "D3"), input).unwrap();
        done(book.dispatch(SkinIntent::Edit { edits: vec![CellEdit::SetDataTable(table)] }));
        assert_eq!([number(&book, "D1"), number(&book, "D2")], [Some(counted); 2], "{read}");
    }
}

/// Excel 16.0.20729.20116, 1 January 2027, `TotalsRowFormats` in bundle 3: a new total row shows only its totals as their
/// columns do. A total chosen later is shown so too, but a count as a plain number.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__only_the_totals_of_a_new_total_row_get_a_number_format() {
    let (mut book, sheet, part) = sales();
    let patch = calc_host::FormatPatch { number_format: Some("0.00".into()), ..Default::default() };
    let areas = vec![area(sheet, "A2", "B3")];
    done(book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::FormatCells { areas, patch })));
    done(table_action(&mut book, options(&part, true, true)));
    let seen = |book: &HostSession| ["A4", "B4"].map(|cell| book.host().number_format(at(book.host().sheets()[0].id(), cell)).unwrap_or("General").to_owned());
    assert_eq!(seen(&book), ["General", "0.00"]);
    done(table_action(&mut book, Change::Total { part: part.clone(), column: 1, function: "max".into() }));
    stays(&mut book, ["General", "0.00"].map(str::to_owned), ["0.00", "0.00"].map(str::to_owned), seen);
    // A count is a plain number, until the cell sums again.
    for (function, shown) in [("count", "General"), ("sum", "0.00")] {
        done(table_action(&mut book, Change::Total { part: part.clone(), column: 2, function: function.into() }));
        assert_eq!(seen(&book)[1], shown, "{function}");
    }
}

/// Excel 16.0.20729, engine case list-rows-all-deleted: all rows but one go, and what reads the table still shows that one
/// after it is emptied, until the next calculation. Undo and Redo take it as one step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_table_that_loses_all_its_rows_shows_the_one_that_stays_until_the_next_calculation() {
    let (mut book, sheet, _) = sales();
    enter(&mut book, at(sheet, "D1"), "=SUM(Sales[Amount])");
    enter(&mut book, at(sheet, "A6"), "below");
    let seen = |book: &HostSession| {
        let shown = value(book.host(), at(sheet, "D1")).shown().and_then(|value| value.as_number());
        (shown, cells(book, &["A2", "B2", "A4", "A5", "A6"]))
    };
    let held = |cells: [&str; 5]| cells.map(str::to_owned).to_vec();
    let before = (Some(14.0), held(["x", "5", "", "", "below"]));
    assert_eq!(seen(&book), before);
    done(book.dispatch(SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Delete, 2, 2).unwrap())));
    assert_eq!(seen(&book), (Some(5.0), held(["", "", "", "below", ""])), "the row that stays is empty, the sum not calculated");
    assert_eq!(book.host().calculation_state(), 2);
    done(book.dispatch(SkinIntent::Undo));
    assert_eq!(seen(&book), before, "undone in one step");
    done(book.dispatch(SkinIntent::Redo));
    done(book.dispatch(SkinIntent::Recalculate));
    assert_eq!(seen(&book), (Some(0.0), held(["", "", "", "below", ""])), "calculated");
    assert_eq!(book.host().calculation_state(), 0);

    // With formulas in its rows, what reads it is calculated at once.
    done(book.dispatch(SkinIntent::Undo));
    enter(&mut book, at(sheet, "B2"), "=2+3");
    done(book.dispatch(SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Delete, 2, 2).unwrap())));
    assert_eq!(seen(&book).0, Some(0.0));
    assert_eq!(book.host().calculation_state(), 0);
}
