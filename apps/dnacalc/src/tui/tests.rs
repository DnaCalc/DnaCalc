//! The terminal window over a real workbook, on a screen of 80 by 24 characters.

use super::{full, open};
use dna_terminal::Window;
use std::path::PathBuf;

fn window() -> Window {
    open(None, Some("en-US")).unwrap()
}

fn press(window: &Window, chords: &str) {
    for chord in chords.split_whitespace() {
        window.press(chord).unwrap();
    }
    settle(window);
}

/// Types an entry and Enter.
fn enter(window: &Window, entries: &[&str]) {
    for entry in entries {
        window.type_keys(entry);
        press(window, "Enter");
    }
}

/// Lets the calculation finish.
fn settle(window: &Window) {
    window.tick(std::time::Duration::ZERO);
    while window.calculating() {
        window.tick(std::time::Duration::ZERO);
    }
}

fn line(window: &Window, y: usize) -> String {
    window.screen().lines().nth(y).unwrap_or_default().to_owned()
}

/// The words of worksheet row `row` on an unscrolled sheet.
fn row(window: &Window, row: usize) -> Vec<String> {
    line(window, row + 1).split_whitespace().skip(1).map(str::to_owned).collect()
}

fn status(window: &Window) -> String {
    line(window, 23)
}

/// The active cell's address and entry, from the formula bar.
fn at(window: &Window) -> (String, String) {
    let bar = line(window, 0);
    let (name, entry) = bar.split_once('│').unwrap();
    (name.trim().to_owned(), entry.trim().to_owned())
}

/// A folder of this test's own.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dnacalc-tui-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_new_file_is_filled_saved_and_opened_again() {
    let folder = folder("save");
    let path = folder.join("sums.xlsx").to_string_lossy().into_owned();
    let window = open(Some(&path), Some("en-US")).unwrap();
    enter(&window, &["12", "30.5", "=SUM(A1:A2)*2"]);
    assert_eq!((row(&window, 1), row(&window, 2), row(&window, 3)), (vec!["12".into()], vec!["30.5".into()], vec!["85".into()]));
    press(&window, "Ctrl+S");
    assert!(window.screen().contains("sums.xlsx"), "{}", window.screen());
    press(&window, "Enter");
    assert!(status(&window).contains("Saved"), "{}", status(&window));

    // Saved is unchanged: closing asks nothing. A change asks.
    let again = open(Some(&path), Some("en-US")).unwrap();
    press(&again, "ArrowDown ArrowDown");
    assert_eq!(at(&again), ("A3".into(), "=SUM(A1:A2)*2".into()));
    assert_eq!(row(&again, 3), ["85"]);
    press(&again, "ArrowUp");
    enter(&again, &["1"]);
    assert_eq!(row(&again, 3), ["26"]);
    press(&again, "Ctrl+Q");
    assert!(again.screen().contains("Save the changes") && !again.quits());
    press(&again, "Enter");
    assert!(again.quits(), "{}", again.screen());
    let third = open(Some(&path), Some("en-US")).unwrap();
    assert_eq!(row(&third, 3), ["26"]);
    press(&third, "Ctrl+W");
    assert!(third.quits());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn saving_over_another_file_asks_and_a_refusal_is_told() {
    let folder = folder("over");
    std::fs::write(folder.join("other.xlsx"), "kept").unwrap();
    let window = window();
    enter(&window, &["1"]);
    let save = |name: &str| {
        press(&window, "F12");
        for _ in 0..40 {
            window.press("Backspace").unwrap();
        }
        window.type_keys(&folder.join(name).to_string_lossy());
        press(&window, "Enter");
    };
    save("other.xlsx");
    assert!(window.screen().contains("Replace it?"), "{}", window.screen());
    press(&window, "Enter");
    assert_eq!(std::fs::read(folder.join("other.xlsx")).unwrap(), b"kept");
    save("report.pdf");
    assert!(status(&window).contains("DNA Calc saves .xlsx"), "{}", status(&window));
    save("other.xlsx");
    press(&window, "R");
    assert!(std::fs::read(folder.join("other.xlsx")).unwrap().starts_with(b"PK"));
    assert!(open(Some(&folder.to_string_lossy()), None).is_err(), "a folder is no workbook");
    std::fs::remove_dir_all(folder).unwrap();
}

/// Macros are left out of a file only when the person says so, and leaving waits for the answer.
#[test]
fn dc_0wff5__saving_without_macros_is_asked_about() {
    let folder = folder("macros");
    let module = calc_doc::SourceModule { name: "M", kind: calc_doc::SourceModuleKind::Standard, source: "Sub A()\r\nEnd Sub\r\n" };
    let book = folder.join("b.xlsm");
    std::fs::write(&book, calc_doc::source_vba_package(&[module]).unwrap()).unwrap();
    let window = open(Some(&book.to_string_lossy()), None).unwrap();
    let plain = folder.join("b.xlsx");
    let save = || {
        press(&window, "F12");
        for _ in 0..200 {
            window.press("Backspace").unwrap();
        }
        window.type_keys(&plain.to_string_lossy());
        press(&window, "Enter");
        assert!(window.screen().contains("Save without them?"), "{}", window.screen());
    };
    save();
    press(&window, "Enter");
    assert!(!plain.exists(), "going back is the first choice");
    press(&window, "Escape");
    save();
    press(&window, "S");
    assert!(plain.exists(), "{}", window.screen());
    enter(&window, &["1"]);
    press(&window, "Ctrl+Q");
    press(&window, "Enter");
    assert!(!window.quits() && window.screen().contains("Save without them?"), "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn arrow_keys_point_at_cells_in_a_formula() {
    let window = window();
    enter(&window, &["5", "6", "7"]);
    window.type_keys("=SUM(");
    press(&window, "ArrowUp Shift+ArrowUp Shift+ArrowUp");
    assert_eq!(at(&window), ("A4".into(), "=SUM(A1:A3".into()));
    assert!(status(&window).contains("Point"));
    window.type_keys(")*");
    press(&window, "ArrowUp F4");
    assert_eq!(at(&window).1, "=SUM(A1:A3)*$A$3");
    press(&window, "Enter");
    assert_eq!(row(&window, 4), ["126"]);

    // In an entry that takes no reference an arrow key ends it, and in Edit mode it moves the caret.
    window.type_keys("ab");
    press(&window, "ArrowRight");
    assert_eq!((at(&window).0.as_str(), row(&window, 5)), ("B5", vec!["ab".into()]));
    press(&window, "ArrowLeft F2 ArrowLeft");
    window.type_keys("X");
    press(&window, "Home");
    window.type_keys("Y");
    press(&window, "Delete End Backspace");
    assert_eq!(at(&window), ("A5".into(), "YX".into()));
    press(&window, "Escape");
    assert_eq!(at(&window).1, "ab");
}

#[test]
fn a_selection_grows_fills_sums_and_undoes() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home Shift+ArrowDown Shift+ArrowDown");
    assert!(status(&window).ends_with("Average: 2  Count: 3  Sum: 6"), "{}", status(&window));
    press(&window, "ArrowRight");
    window.type_keys("=A1*10");
    press(&window, "Enter ArrowUp Shift+ArrowDown Shift+ArrowDown Ctrl+D");
    assert_eq!((row(&window, 1), row(&window, 3)), (vec!["1".into(), "10".into()], vec!["3".into(), "30".into()]));
    press(&window, "Ctrl+Z");
    assert_eq!(row(&window, 3), ["3"]);
    press(&window, "Ctrl+Y");
    assert_eq!(row(&window, 3), ["3", "30"]);
    press(&window, "Ctrl+Home Ctrl+ArrowDown ArrowDown Alt+=");
    assert_eq!(at(&window), ("A4".into(), "=SUM(A1:A3)".into()));
    press(&window, "Tab");
    assert_eq!((row(&window, 4), at(&window).0), (vec!["6".into()], "B4".into()));
    // Enter after Tab goes back under the column the run began in.
    window.type_keys("9");
    press(&window, "Tab");
    window.type_keys("8");
    press(&window, "Enter");
    assert_eq!(at(&window).0, "A5");
    press(&window, "Ctrl+Home Ctrl+Shift+End Delete");
    assert_eq!(row(&window, 1), Vec::<String>::new());
}

#[test]
fn cells_are_copied_cut_and_pasted() {
    let window = window();
    enter(&window, &["4", "=A1+1"]);
    press(&window, "ArrowUp Ctrl+C ArrowRight Enter");
    assert_eq!((at(&window), row(&window, 2)), (("B2".into(), "=B1+1".into()), vec!["5".into(), "1".into()]));
    press(&window, "Ctrl+C ArrowDown Ctrl+Shift+V");
    assert_eq!(at(&window), ("B3".into(), "1".into()));
    press(&window, "Ctrl+X ArrowDown Ctrl+V");
    assert_eq!((row(&window, 3), row(&window, 4)), (vec![], vec!["1".into()]));
    // The terminal's own paste brings text from other programs.
    press(&window, "Ctrl+Home Escape");
    window.paste("7\t=A1*2\nnine\t2027-03-04\n");
    settle(&window);
    assert_eq!((row(&window, 1), row(&window, 2)), (vec!["7".into(), "14".into()], vec!["nine".into(), "3/4/2027".into()]));
}

/// Excel 16.0.20729, 1 January 2027.
#[test]
fn typing_an_entry_ends_a_copy() {
    for keys in ["Enter", "Escape"] {
        for copy in ["Ctrl+C", "Ctrl+X"] {
            let window = window();
            enter(&window, &["4"]);
            press(&window, &format!("Ctrl+Home {copy}"));
            let text = window.copied_text().expect("the text of A1");
            press(&window, "ArrowRight F2 Escape ArrowDown ArrowDown");
            window.type_keys("77");
            press(&window, &format!("{keys} Ctrl+Home ArrowRight Ctrl+V"));
            assert_eq!(row(&window, 1), vec!["4"], "{copy}, {keys}");
            window.paste(&text);
            settle(&window);
            assert_eq!(row(&window, 1), vec!["4"], "{copy}, {keys}: as text");
            press(&window, "Ctrl+Home Ctrl+C ArrowRight Ctrl+V");
            assert_eq!(row(&window, 1), vec!["4", "4"], "{copy}, {keys}: copied again");
        }
    }
}

#[test]
fn sheets_are_added_renamed_changed_and_deleted() {
    let window = window();
    enter(&window, &["1"]);
    press(&window, "ArrowUp Shift+F11");
    assert!(line(&window, 22).contains("Sheet2"), "{}", line(&window, 22));
    palette(&window, "rename sheet");
    for _ in 0..8 {
        window.press("Backspace").unwrap();
    }
    window.type_keys("Plan");
    press(&window, "Enter Ctrl+PageDown");
    assert!(line(&window, 22).contains("Plan   Sheet1"), "{}", line(&window, 22));
    assert_eq!(at(&window).1, "1");
    press(&window, "Ctrl+PageUp");
    palette(&window, "delete sheet");
    press(&window, "D");
    assert!(!line(&window, 22).contains("Plan"), "{}", line(&window, 22));
}

/// Runs the first command the palette finds for `words`.
fn palette(window: &Window, words: &str) {
    press(window, "/");
    window.type_keys(words);
    press(window, "Enter");
}

#[test]
fn rows_and_columns_are_selected_inserted_and_deleted() {
    let window = window();
    enter(&window, &["1", "2"]);
    press(&window, "ArrowUp Shift+Space Ctrl+Shift+=");
    assert_eq!((row(&window, 2), row(&window, 3)), (vec![], vec!["2".into()]));
    press(&window, "Ctrl+-");
    assert_eq!(row(&window, 2), ["2"]);
    // A cell asks which way to shift.
    press(&window, "Ctrl+Home Ctrl+-");
    assert!(window.screen().contains("Shift cells up"));
    press(&window, "Enter");
    assert_eq!(row(&window, 1), ["2"]);
}

#[test]
fn formats_come_from_the_workbook() {
    let window = window();
    enter(&window, &["1234.5", "0.25", "4 Mar 2027", "=1/0", "TRUE"]);
    press(&window, "Ctrl+Home Ctrl+Shift+!");
    assert_eq!(row(&window, 1), ["1,234.50"]);
    press(&window, "ArrowDown Ctrl+Shift+%");
    assert_eq!((row(&window, 2), row(&window, 3), row(&window, 4)), (vec!["25%".into()], vec!["4-Mar-27".into()], vec!["#DIV/0!".into()]));
    press(&window, "Ctrl+Home");
    enter(&window, &["12345678901"]);
    // As in Excel, a column widens for a number typed into it. One that a person made narrow shows number signs.
    assert_eq!(row(&window, 1), ["12,345,678,901.00"]);
    palette(&window, "column width");
    press(&window, "Backspace Backspace");
    window.type_keys("6");
    press(&window, "Enter");
    assert_eq!(row(&window, 1), ["######"]);
    enter(&window, &["A sentence that is longer than its column"]);
    assert!(line(&window, 3).contains("A sentence that is longer than its column"));
}

#[test]
fn the_commands_shared_with_the_page_work_here() {
    let window = window();
    enter(&window, &["1", "2"]);
    press(&window, "Ctrl+Home ArrowRight");
    enter(&window, &["10", "20"]);
    // A total for each cell of a selected line.
    press(&window, "ArrowLeft Shift+ArrowRight Alt+=");
    assert_eq!(row(&window, 3), ["3", "30"], "{}", window.screen());
    palette(&window, "increase decimal");
    assert_eq!(row(&window, 3), ["3.0", "30.0"], "{}", window.screen());
    // The cells are no longer blank.
    press(&window, "Alt+=");
    assert!(status(&window).contains("already have contents"), "{}", status(&window));
    press(&window, "Ctrl+9");
    assert!(!window.screen().contains("3.0"), "{}", window.screen());
    press(&window, "Ctrl+Z");
    assert_eq!(row(&window, 3), ["3.0", "30.0"]);
}

#[test]
fn a_command_asks_for_the_value_or_the_choice_it_needs() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home Shift+ArrowDown Shift+ArrowDown");
    // A value on one line, and its limits.
    palette(&window, "number format");
    window.type_keys("0.00");
    press(&window, "Enter");
    assert_eq!(row(&window, 2), ["2.00"], "{}", window.screen());
    palette(&window, "font size");
    window.type_keys("999");
    press(&window, "Enter");
    assert!(status(&window).contains("between 1 and 409"), "{}", status(&window));
    // One of a list.
    palette(&window, "data bars");
    assert!(window.screen().contains("green-gradient"), "{}", window.screen());
    press(&window, "ArrowDown Enter Ctrl+Z");
    // What a terminal does not draw says where it shows.
    palette(&window, "toggle gridlines");
    assert!(status(&window).contains("not in the terminal"), "{}", status(&window));
    palette(&window, "paper size");
    assert!(window.screen().contains("A4"), "{}", window.screen());
    press(&window, "A Enter");
    assert!(status(&window).contains("printed"), "{}", status(&window));
}

#[test]
fn a_merge_that_loses_values_asks_and_an_outline_asks_for_rows_or_columns() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home Shift+ArrowDown");
    palette(&window, "merge cells");
    assert!(window.screen().contains("Discard the other values?"), "{}", window.screen());
    press(&window, "Escape");
    assert_eq!(row(&window, 2), ["2"]);
    palette(&window, "merge cells");
    press(&window, "ArrowDown Enter");
    assert!(row(&window, 2).is_empty(), "{}", window.screen());
    press(&window, "Ctrl+Z");
    assert_eq!(row(&window, 2), ["2"]);
    press(&window, "Alt+Shift+ArrowRight");
    assert!(window.screen().contains("Columns"), "{}", window.screen());
    press(&window, "Enter");
    palette(&window, "hide detail");
    press(&window, "Enter");
    assert!(!window.screen().lines().any(|line| line.trim_start().starts_with("2 ")), "{}", window.screen());
}

#[test]
fn a_small_or_scrolled_screen_keeps_the_active_cell_on_it() {
    let window = window();
    press(&window, "PageDown PageDown ArrowDown");
    let (name, _) = at(&window);
    assert_eq!(name, "A42");
    assert!(window.screen().lines().any(|line| line.trim_start().starts_with("42")), "{}", window.screen());
    window.resize(30, 8);
    assert!(window.screen().lines().any(|line| line.trim_start().starts_with("42")), "{}", window.screen());
    window.resize(10, 3);
    assert!(window.screen().contains("Make this"));
    window.resize(80, 24);
    press(&window, "Ctrl+ArrowRight Ctrl+ArrowDown");
    assert_eq!(at(&window).0, "XFD1048576");
    assert!(line(&window, 1).contains("XFD"), "{}", window.screen());
}

#[test]
fn go_to_and_find_reach_a_cell() {
    let window = window();
    press(&window, "F5");
    window.type_keys("d200");
    press(&window, "Enter");
    assert_eq!(at(&window).0, "D200");
    enter(&window, &["needle"]);
    press(&window, "Ctrl+Home Ctrl+F");
    window.type_keys("needle");
    press(&window, "Enter");
    assert_eq!(at(&window), ("D200".into(), "needle".into()));
    press(&window, "Ctrl+F");
    for _ in 0..6 {
        window.press("Backspace").unwrap();
    }
    window.type_keys("hay");
    press(&window, "Enter");
    assert!(status(&window).contains("is not on this sheet"), "{}", status(&window));
}

#[test]
fn a_command_of_the_page_says_that_it_is_not_here() {
    let window = window();
    press(&window, "Ctrl+1");
    assert!(status(&window).contains("is not in the terminal yet"), "{}", status(&window));
    press(&window, "F1");
    assert!(window.screen().contains("Every command, by name"));
    press(&window, "Escape");
    assert!(!window.screen().contains("Every command"));
}

#[test]
fn a_path_from_the_home_folder_is_whole() {
    assert!(full("~/a.xlsx").is_absolute() && !full("~/a.xlsx").to_string_lossy().contains('~'));
    assert!(full("a.xlsx").is_absolute());
}

/// The guide's loan workbook with an App made of its cells, saved in `folder`.
fn loan_app(folder: &std::path::Path, input: &str) -> String {
    loan_app_with(folder, input, |_| Vec::new())
}

/// The same with changes of a test's own in the workbook.
fn loan_app_with(folder: &std::path::Path, input: &str, more: impl Fn(calc_skin::grid::Sheet) -> Vec<calc_skin::ModelChange>) -> String {
    use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Batch, CellFormatting, Change, DocId, ModelChange, Origin, PresentationChange, ViewId, WorkbookPort, WritePolicy};

    let bytes = include_bytes!("../../../../docs/guide/skinning/examples/Loan.xlsx").to_vec();
    let session = HostSession::open(std::sync::Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    let cell = |row, column| Key(sheet.0, sheet.1, row, column);
    let format = |first: (u32, u32), last: (u32, u32), code: &str| Change::Model(ModelChange::FormatCells {
        areas: vec![Area(cell(first.0, first.1), cell(last.0, last.1))],
        format: Box::new(CellFormatting { number_format: Some(code.into()), ..Default::default() }),
    });
    let part = |id: &str, component: &str, label: &str, slot: &str, anchor: u32, address: &str| serde_json::json!({
        "kind": "part", "id": id, "component": component, "props": { "label": label },
        "bind": { slot: { "anchor": format!("00000000-0000-0000-0000-{anchor:012}"), "address": address } },
    });
    let prose = serde_json::json!({
        "kind": "part", "id": "words", "component": "rich-prose",
        "props": { "text": "Over {=years} years this loan costs {=total} in all. Change an assumption and every figure follows it." },
        "bind": {
            "years": { "anchor": "00000000-0000-0000-0000-000000000003", "address": "Loan!B3" },
            "total": { "anchor": "00000000-0000-0000-0000-000000000006", "address": "Loan!B5" },
        },
    });
    let body = serde_json::json!({ "schema": "dna.page/1", "title": "Loan calculator", "input": input, "root": { "kind": "stack", "children": [
        { "kind": "grid", "columns": 2, "children": [
            { "kind": "section", "title": "Assumptions", "children": [
                part("principal", "input", "Principal", "value", 1, "Loan!B1"),
                part("rate", "input", "Annual rate", "value", 2, "Loan!B2"),
                part("years", "input", "Years", "value", 3, "Loan!B3"),
            ] },
            { "kind": "section", "title": "Repayment", "children": [
                part("payment", "value", "Monthly payment", "value", 4, "Loan!B4"),
                part("total", "value", "Total paid", "value", 6, "Loan!B5"),
            ] },
        ] },
        prose,
        part("schedule", "data-frame", "The first months", "rows", 5, "Loan!A9:D20"),
    ] } });
    let host = calc_skin_host::SkinHost::with_read_only(session, false);
    let port = host.connect(Origin::Automation, WritePolicy::Commit);
    let commit = |id: u32, changes| {
        let budget = dna_skin_runtime::client::PAGE_BUDGET;
        let base = Some(port.ask(calc_skin::query::Query::request(&calc_skin::query::ViewPartOf), budget).unwrap().stamp.model);
        port.commit(Batch { id: id.to_string(), workbook: None, base, expects: Vec::new(), selection_seq: None, label: None, changes }).unwrap();
    };
    commit(1, vec![format((1, 2), (1, 2), "#,##0")]);
    commit(2, vec![format((2, 2), (2, 2), "0.00%")]);
    commit(3, vec![format((4, 2), (5, 2), "#,##0.00")]);
    commit(4, vec![format((10, 2), (20, 4), "#,##0.00")]);
    commit(5, vec![Change::Presentation(PresentationChange::CreateDoc {
        doc: DocId(0x4150_5001.try_into().unwrap()), expect_view_rev: None, view: ViewId("app".into()), sheet: None, schema: 1, body,
    })]);
    for (id, change) in (6..).zip(more(sheet)) {
        commit(id, vec![Change::Model(change)]);
    }
    let path = folder.join("Loan calculator.xlsx").to_string_lossy().into_owned();
    host.with_session(calc_skin::SelectionCause::Open, |session| crate::session::saved(session, "Loan.xlsx", &path)).unwrap_or_else(|_| panic!("saved"));
    path
}

#[test]
fn an_app_takes_its_inputs_and_shows_its_results() {
    let folder = folder("app");
    let window = open(Some(&loan_app(&folder, "live")), Some("en-US")).unwrap();
    window.open_app(true).unwrap();
    settle(&window);
    let shown = window.screen();
    for text in ["Loan calculator", "▾ Assumptions", "200,000", "5.00%", "Monthly payment", "1,073.64", "costs 386,511.57 in all", "Balance", "199,759.69"] {
        assert!(shown.contains(text), "{text}\n{shown}");
    }
    // The first input is below its section's title.
    press(&window, "Tab");
    window.type_keys("300000");
    assert!(window.screen().contains("300000"), "{}", window.screen());
    press(&window, "Tab");
    assert!(window.screen().contains("300,000") && window.screen().contains("1,610.46"), "{}", window.screen());
    // Undo takes back what is being typed and never the amount that was entered before it.
    window.type_keys("0.085");
    press(&window, "Ctrl+Z");
    assert!(window.screen().contains("0.08 ") && window.screen().contains("300,000"), "{}", window.screen());
    press(&window, "Ctrl+Z Ctrl+Z Ctrl+Z Ctrl+Z Ctrl+Z Ctrl+Z Ctrl+Y");
    assert!(window.screen().contains("300,000"), "{}", window.screen());
    press(&window, "Escape");
    // Enter edits what is there, Esc leaves it as it was, and Esc does not leave an App that stands alone.
    press(&window, "Enter Backspace Escape Escape");
    assert!(window.screen().contains("5.00%") && window.screen().contains("Loan calculator"), "{}", window.screen());
    press(&window, "Ctrl+Z");
    assert!(window.screen().contains("1,073.64"), "{}", window.screen());
    // A folded section takes no room.
    press(&window, "Home Enter");
    assert!(window.screen().contains("▸ Assumptions") && !window.screen().contains("Principal"), "{}", window.screen());
    // The sheet has the same values.
    palette(&window, "show grid");
    assert_eq!(row(&window, 1), ["Principa", "200,000"], "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_app_that_waits_enters_all_its_inputs_at_once() {
    let folder = folder("app-waits");
    let window = open(Some(&loan_app(&folder, "batched")), Some("en-US")).unwrap();
    palette(&window, "show app");
    press(&window, "Tab");
    window.type_keys("300000");
    press(&window, "ArrowDown ArrowDown");
    window.type_keys("15");
    press(&window, "Enter");
    assert!(window.screen().contains("300000 *") && window.screen().contains("1,073.64"), "{}", window.screen());
    press(&window, "End Shift+Tab Enter PageUp");
    assert!(window.screen().contains("300,000") && window.screen().contains("2,372.38"), "{}", window.screen());
    press(&window, "Ctrl+Z");
    assert!(window.screen().contains("200,000") && window.screen().contains("1,073.64"), "{}", window.screen());
    // Narrow, the two sections stand one below the other, and the page scrolls.
    window.resize(40, 12);
    press(&window, "End");
    assert!(window.screen().contains("[ Discard ]"), "{}", window.screen());
    press(&window, "Escape");
    assert!(window.screen().contains("│"), "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_workbook_without_an_app_says_so() {
    let window = window();
    assert_eq!(window.open_app(true).unwrap_err(), "This workbook has no App.");
    palette(&window, "show app");
    assert!(status(&window).contains("has no App"), "{}", status(&window));
}

/// A binary workbook is saved as one, and keeps its name.
#[test]
fn a_binary_workbook_is_saved_in_place() {
    let folder = folder("binary");
    let book = folder.join("b.xlsb");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsb"), &book).unwrap();
    let path = book.to_string_lossy().into_owned();
    let window = open(Some(&path), Some("en-US")).unwrap();
    press(&window, "Ctrl+Home");
    enter(&window, &["1250"]);
    press(&window, "Ctrl+S");
    assert!(status(&window).contains("Saved"), "{}", window.screen());
    let again = open(Some(&path), Some("en-US")).unwrap();
    press(&again, "Ctrl+Home");
    // The first cell that is not frozen.
    assert_eq!(at(&again), ("B2".into(), "1250".into()));
    std::fs::remove_dir_all(folder).unwrap();
}

/// Two windows on one file: the older one does not write over what the newer one saved without asking.
#[test]
fn a_file_that_another_program_changed_is_not_overwritten_unasked() {
    let folder = folder("two");
    let path = folder.join("bill.xlsx").to_string_lossy().into_owned();
    let first = window();
    enter(&first, &["1"]);
    press(&first, "F12");
    for _ in 0..80 {
        first.press("Backspace").unwrap();
    }
    first.type_keys(&path);
    press(&first, "Enter");
    assert!(status(&first).contains("Saved"), "{}", first.screen());
    let second = open(Some(&path), Some("en-US")).unwrap();
    let held = || std::fs::read(&path).unwrap();
    press(&second, "Ctrl+Home");
    enter(&second, &["2"]);
    press(&second, "Ctrl+S");
    // Its own save is no change by another.
    enter(&second, &["3"]);
    press(&second, "Ctrl+S");
    assert!(status(&second).contains("Saved"), "{}", second.screen());
    let newer = held();

    press(&first, "Ctrl+S");
    assert!(first.screen().contains("was changed by another program"), "{}", first.screen());
    press(&first, "Enter");
    assert_eq!(held(), newer, "Cancel is the first choice");
    // Also on the way out: the window stays until the person has chosen.
    enter(&first, &["4"]);
    press(&first, "Ctrl+Q");
    press(&first, "Enter");
    assert!(!first.quits() && first.screen().contains("was changed by another program"), "{}", first.screen());
    press(&first, "R");
    assert!(first.quits() && held() != newer, "{}", first.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

/// A rule for the years of the loan, which are in `Loan!B3`.
fn rule_for_years(sheet: calc_skin::grid::Sheet, rule: calc_skin::ValidationRule) -> Vec<calc_skin::ModelChange> {
    let cell = calc_skin::grid::Key(sheet.0, sheet.1, 3, 2);
    vec![calc_skin::ModelChange::SetValidationRule { selected: calc_skin::grid::Area(cell, cell), rule: Box::new(rule) }]
}

/// What was typed in the App survives a look at the sheet, and every way out asks about it or takes it along.
#[test]
fn an_app_keeps_what_was_typed() {
    let folder = folder("app-keeps");
    let path = loan_app(&folder, "batched");
    let window = open(Some(&path), Some("en-US")).unwrap();
    palette(&window, "show app");
    press(&window, "Tab");
    window.type_keys("300000");
    press(&window, "Enter Escape");
    assert!(status(&window).contains("waits there") && row(&window, 1)[1] == "200,000", "{}", window.screen());
    press(&window, "Ctrl+Q");
    assert!(!window.quits() && window.screen().contains("Apply"), "{}", window.screen());
    press(&window, "Escape");
    palette(&window, "show app");
    assert!(window.screen().contains("300000 *"), "{}", window.screen());

    // A page that takes each entry at once: saving takes the field that is still open.
    let path = loan_app(&folder, "live");
    let window = open(Some(&path), Some("en-US")).unwrap();
    window.open_app(true).unwrap();
    settle(&window);
    press(&window, "Tab");
    window.type_keys("300000");
    press(&window, "Ctrl+S");
    assert!(status(&window).contains("Saved"), "{}", window.screen());
    let again = open(Some(&path), Some("en-US")).unwrap();
    again.open_app(true).unwrap();
    settle(&again);
    assert!(again.screen().contains("1,610.46"), "{}", again.screen());
    // A field that is opened and left as it was writes nothing, so there is nothing to undo.
    press(&again, "Tab Enter Enter Ctrl+Z");
    assert!(again.screen().contains("1,610.46") && !status(&again).contains("Undid"), "{}", again.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_app_asks_before_it_takes_what_a_rule_warns_about() {
    use calc_skin::{ValidationAlert, ValidationAllow, ValidationRule};
    let folder = folder("app-warns");
    let path = loan_app_with(&folder, "live", |sheet| rule_for_years(sheet, ValidationRule {
        allow: ValidationAllow::WholeNumber, first: "1".into(), second: "30".into(),
        error_style: ValidationAlert::Warning, error_message: "Longer than thirty years".into(), ..ValidationRule::default()
    }));
    let window = open(Some(&path), Some("en-US")).unwrap();
    window.open_app(true).unwrap();
    settle(&window);
    press(&window, "Tab ArrowDown ArrowDown");
    window.type_keys("40");
    press(&window, "Enter");
    assert!(window.screen().contains("Longer than thirty years") && window.screen().contains("1,073.64"), "{}", window.screen());
    press(&window, "Escape");
    assert!(window.screen().contains("1,073.64"), "{}", window.screen());
    press(&window, "Home Tab ArrowDown ArrowDown");
    window.type_keys("40");
    press(&window, "Enter Enter");
    assert!(window.screen().contains("964.39"), "{}", window.screen());
    // On the sheet the same rule asks the same way.
    palette(&window, "show grid");
    press(&window, "Ctrl+Home ArrowRight ArrowDown ArrowDown");
    enter(&window, &["50"]);
    assert!(window.screen().contains("Longer than thirty years") && window.screen().contains("964.39"), "{}", window.screen());
    press(&window, "Enter");
    assert!(row(&window, 3)[1] == "50" && !window.screen().contains("964.39"), "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

/// The cell's list opens on what the cell holds, in any case, and letters lead to an item without taking it.
#[test]
fn an_app_offers_the_list_of_its_cell() {
    use calc_skin::{ValidationAllow, ValidationRule};
    let folder = folder("app-list");
    let path = loan_app_with(&folder, "live", |sheet| rule_for_years(sheet, ValidationRule {
        allow: ValidationAllow::List, first: "15,30,Long,Short".into(), ..ValidationRule::default()
    }));
    let window = open(Some(&path), Some("en-US")).unwrap();
    window.open_app(true).unwrap();
    settle(&window);
    press(&window, "Tab ArrowDown ArrowDown");
    window.type_keys("s");
    assert!(window.screen().contains("Enter takes it") && window.screen().contains("1,073.64"), "{}", window.screen());
    press(&window, "ArrowUp ArrowUp ArrowUp Enter");
    assert!(window.screen().contains("1,581.59"), "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

/// A number that does not fit is number signs, and a long table can be read to its end.
#[test]
fn an_app_shows_no_part_of_a_number_and_all_of_a_table() {
    let folder = folder("app-long");
    let path = loan_app_with(&folder, "live", |sheet| {
        let cell = |row, column| calc_skin::grid::Key(sheet.0, sheet.1, row, column);
        vec![calc_skin::ModelChange::InsertCells {
            selected: calc_skin::grid::Area(cell(12, 1), cell(311, 4)), shift: calc_skin::InsertShift::EntireRow,
        }, calc_skin::ModelChange::SetRowsHidden { sheet, bands: vec![(11, 11)], hidden: true }]
    });
    let window = open(Some(&path), Some("en-US")).unwrap();
    window.open_app(true).unwrap();
    settle(&window);
    press(&window, "End");
    assert!(window.screen().contains("Rows in gray (1) are hidden on the sheet"), "{}", window.screen());
    assert!(window.screen().contains("more rows: Enter shows more"), "{}", window.screen());
    press(&window, "Enter End");
    assert!(!window.screen().contains("more rows") && window.screen().contains("11"), "{}", window.screen());
    press(&window, "Home Tab");
    window.type_keys("1E+35");
    press(&window, "Enter Home");
    assert!(window.screen().contains("################") && !window.screen().contains("100,000,000"), "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_input_takes_one_pasted_cell_whole() {
    let folder = folder("app-paste");
    let window = open(Some(&loan_app(&folder, "batched")), Some("en-US")).unwrap();
    window.open_app(true).unwrap();
    settle(&window);
    press(&window, "Tab");
    window.paste("\"first \"\"line\"\"\nsecond\"\n");
    press(&window, "Enter");
    assert!(window.screen().contains("first \"line\" se… *"), "{}", window.screen());
    window.paste("1\t2\n");
    assert!(status(&window).contains("has several"), "{}", window.screen());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Without the hidden rows, in the workbook as on the terminal's own clipboard.
#[test]
fn a_copy_of_the_visible_cells_leaves_out_the_hidden_ones() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home ArrowDown Ctrl+9 Ctrl+Home Shift+ArrowDown Shift+ArrowDown Alt+; Ctrl+C");
    assert_eq!(window.copied_text().as_deref().map(str::trim_end), Some("1\r\n3"), "{}", window.screen());
    // Going to a hidden cell says so.
    press(&window, "Ctrl+G");
    enter(&window, &["A2"]);
    assert!(status(&window).contains("hidden"), "{}", status(&window));
}

/// Excel 16.0.20729: Enter in a selection and the arrow keys in a formula pass hidden rows and columns.
#[test]
fn enter_and_pointing_pass_hidden_cells() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home ArrowDown Ctrl+9 Ctrl+Home Shift+ArrowDown Enter");
    assert_eq!(at(&window).0, "A3", "{}", window.screen());
    press(&window, "Enter");
    assert_eq!(at(&window).0, "A1");
    press(&window, "Shift+Enter");
    assert_eq!(at(&window).0, "A3");
    press(&window, "ArrowDown");
    window.type_keys("=");
    press(&window, "ArrowUp ArrowUp");
    assert_eq!(at(&window).1, "=A1");
    press(&window, "Escape Ctrl+Home ArrowRight Ctrl+0 ArrowRight");
    window.type_keys("=");
    press(&window, "ArrowLeft");
    assert_eq!(at(&window).1, "=A1", "{}", window.screen());
}

/// Excel 16.0.20729: totals of one line take the same cells, over a gap too, and stop at a hidden column.
#[test]
fn totals_of_a_line_take_the_same_cells() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home ArrowRight");
    enter(&window, &["4"]);
    press(&window, "ArrowDown");
    enter(&window, &["6"]);
    press(&window, "ArrowLeft Shift+ArrowRight Alt+=");
    assert_eq!(row(&window, 4), ["6", "10"], "{}", window.screen());
    press(&window, "Ctrl+Home ArrowDown ArrowRight");
    assert_eq!(at(&window).1, "");
    enter(&window, &["5"]);
    assert_eq!(row(&window, 4), ["6", "15"]);
    // With column A hidden, Ctrl+Home goes to B1.
    press(&window, "Ctrl+Home Ctrl+0 Ctrl+Home ArrowRight Shift+ArrowDown Shift+ArrowDown Alt+= Ctrl+Home ArrowRight");
    assert_eq!(at(&window), ("C1".into(), "=SUM(B1)".into()), "{}", window.screen());
}

/// Excel 16.0.20729: a name on a hidden sheet leads nowhere.
#[test]
fn go_to_stays_where_it_is_when_the_sheet_is_hidden() {
    let window = window();
    press(&window, "Shift+F11");
    assert!(line(&window, 22).contains("Sheet2"), "{}", line(&window, 22));
    palette(&window, "hide sheet");
    press(&window, "Ctrl+G");
    enter(&window, &["Sheet2!C4"]);
    assert!(status(&window).contains("hidden sheet Sheet2"), "{}", status(&window));
    assert_eq!(at(&window).0, "A1");
}

#[test]
fn a_range_that_was_pointed_at_is_fixed_at_both_ends() {
    let window = window();
    enter(&window, &["1", "2", "3"]);
    press(&window, "Ctrl+Home ArrowRight");
    window.type_keys("=SUM(");
    press(&window, "ArrowLeft Shift+ArrowDown Shift+ArrowDown F4");
    assert!(line(&window, 0).contains("=SUM($A$1:$A$3"), "{}", line(&window, 0));
    press(&window, "F4");
    assert!(line(&window, 0).contains("=SUM(A$1:A$3"), "{}", line(&window, 0));
}

/// What cannot be shown or done is said, and not passed over.
#[test]
fn what_is_missing_is_named() {
    let window = window();
    enter(&window, &["=STOCKHISTORY(\"MSFT\",1)"]);
    press(&window, "Ctrl+Home");
    assert!(row(&window, 1) == ["refused"] && status(&window).contains("A1: DNA Calc does not have a function"), "{}", window.screen());
    press(&window, "/");
    window.type_keys("goal seek");
    assert!(window.screen().contains("not in the terminal yet"), "{}", window.screen());
}

#[test]
fn cells_of_one_kind_are_selected_and_values_are_added() {
    let window = window();
    enter(&window, &["1", "=A1+1", "text"]);
    press(&window, "Ctrl+Home");
    palette(&window, "go to special");
    window.type_keys("formulas");
    press(&window, "Enter");
    assert_eq!(at(&window).0, "A2", "{}", window.screen());
    press(&window, "Ctrl+C Ctrl+Home");
    palette(&window, "paste special");
    press(&window, "ArrowUp ArrowUp ArrowUp ArrowUp ArrowUp");
    press(&window, "Enter");
    assert_eq!(row(&window, 1), ["3"], "{}", window.screen());
    // A checkbox is ticked with the page's own command.
    press(&window, "ArrowRight");
    palette(&window, "insert checkbox");
    palette(&window, "tick or clear");
    assert_eq!(at(&window).1, "TRUE", "{}", window.screen());
}

/// As in Excel, a workbook opens on the sheet that was shown when it was saved.
#[test]
fn a_workbook_opens_on_the_sheet_it_was_saved_on() {
    let folder = folder("open-on");
    let path = folder.join("rates.xlsx").to_string_lossy().into_owned();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/manual-rates.xlsx"), &path).unwrap();
    let opened = || {
        let window = open(Some(&path), Some("en-US")).unwrap();
        settle(&window);
        let rate = row(&window, 1).swap_remove(0);
        (window, rate)
    };
    let (_, north) = opened();
    for keys in ["Ctrl+PageDown", "Ctrl+PageUp"] {
        let (window, _) = opened();
        press(&window, keys);
        press(&window, "Ctrl+s");
        settle(&window);
        assert!(window.screen().contains("Saved"), "{}", window.screen());
        let (again, rate) = opened();
        assert_eq!(rate == north, keys == "Ctrl+PageUp", "{keys}: {}", again.screen());
    }
    std::fs::remove_dir_all(folder).unwrap();
}
