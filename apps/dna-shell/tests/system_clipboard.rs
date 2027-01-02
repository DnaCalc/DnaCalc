//! Classic's copy and paste with other programs (dc-drsgm), against the real workbook service:
//! Copy and Cut put the cells' shown text on the system clipboard, Ctrl+V is left to the browser's
//! paste event, the workbook's own text pastes its cells, and other text is entered as typed.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::SourceRef;
use calc_skin::grid::Area;
use dna_kit::Focus;
use dna_kit::system_clipboard::{self, Bridge, Input};
use std::cell::RefCell;
use std::rc::Rc;

mod page;
use page::{Page, format_of};

/// The system clipboard as the page sees it through its bridge.
fn clipboard(page: &Page) -> Rc<RefCell<Option<String>>> {
    let held = Rc::new(RefCell::new(None));
    let write = held.clone();
    system_clipboard::attach(page.session, Bridge {
        write: Rc::new(move |output, done| {
            *write.borrow_mut() = Some(output.text);
            done(true);
        }),
        read: None,
    });
    held
}

fn enter(page: &Page, row: u32, column: u32, text: &str) {
    let at = page.at(row, column);
    page.session.select_cell(at);
    page.settle();
    page.session.begin_edit(at, Some(text.into()));
    page.session.commit_edit();
    page.settle();
}

fn select(page: &Page, first: (u32, u32), last: (u32, u32)) {
    let area = Area(page.at(first.0, first.1), page.at(last.0, last.1));
    let mut selection = page.session.selection().expect("a selection");
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![area] };
    selection.active = Some(area.0);
    page.session.select(selection);
    page.settle();
}

/// Ctrl+V on the worksheet, then the paste event the browser raises with the clipboard's text.
fn paste(page: &Page, text: &str) {
    assert!(!page.press("Ctrl+V", Focus::Stage), "Ctrl+V is left to the browser's paste event");
    assert!(system_clipboard::paste_deferred(page.session));
    assert!(system_clipboard::paste_event(page.session, Input::Text(text.into())), "the worksheet takes the paste");
    page.settle();
}

fn selected(page: &Page) -> Vec<Area> {
    match page.session.selection().expect("a selection").target {
        SourceRef::Cells { areas, .. } => areas,
        other => panic!("not cells: {other:?}"),
    }
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn copy_puts_shown_text_on_the_system_clipboard_and_its_paste_keeps_the_formulas() {
    let page = Page::open();
    let held = clipboard(&page);
    enter(&page, 2, 2, "1234.5");
    enter(&page, 3, 2, "=B2*2");
    select(&page, (2, 2), (3, 2));
    assert!(page.press("Ctrl+C", Focus::Stage));
    assert_eq!(held.borrow().as_deref(), Some("1234.5\r\n2469\r\n"), "Excel's text of the copied cells");

    select(&page, (5, 4), (5, 4));
    let text = held.borrow().clone().unwrap();
    paste(&page, &text);
    assert_eq!(page.shown(page.at(5, 4)), "1234.5");
    assert_eq!(page.shown(page.at(6, 4)), "2469");
    // The copied cells, not their text: D6 holds =D5*2.
    enter(&page, 5, 4, "10");
    assert_eq!(page.shown(page.at(6, 4)), "20");
    // Line ends may come back from the clipboard otherwise; still the workbook's own text.
    select(&page, (2, 2), (3, 2));
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (5, 6), (5, 6));
    paste(&page, "1234.5\n2469");
    enter(&page, 5, 6, "3");
    assert_eq!(page.shown(page.at(6, 6)), "6");
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn text_from_another_program_is_entered_as_typed_in_one_edit() {
    let page = Page::open();
    let _held = clipboard(&page);
    enter(&page, 3, 3, "old");
    enter(&page, 1, 1, "7");
    // A copy in the workbook, then another program's text on the clipboard.
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (2, 2), (2, 2));
    paste(&page, "12\t=B2*2\r\nhello\t\r\n");
    assert_eq!(page.shown(page.at(2, 2)), "12");
    assert_eq!(page.shown(page.at(2, 3)), "24", "a field that starts with = is a formula");
    assert_eq!(page.shown(page.at(3, 2)), "hello");
    assert_eq!(page.shown(page.at(3, 3)), "", "an empty field empties its cell");
    assert_eq!(selected(&page), vec![Area(page.at(2, 2), page.at(3, 3))], "the pasted cells are selected");
    // The workbook's copy ended when another program took the clipboard.
    assert_eq!(dna_kit::paste_special::clipboard_outline(page.session), None);

    page.session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!(page.shown(page.at(2, 2)), "");
    assert_eq!(page.shown(page.at(2, 3)), "");
    assert_eq!(page.shown(page.at(3, 3)), "old", "one Undo takes the whole paste back");
}

/// Another program gets the cells that show (Excel for Windows: "When you copy or paste hidden or filtered data to another
/// application or another instance of Excel, only visible cells are copied"), and the workbook its hidden ones too.
/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn hidden_rows_and_columns_stay_out_of_the_text_for_other_programs() {
    let page = Page::open();
    let held = clipboard(&page);
    for (row, fields) in [(1, ["2", "20", "200"]), (2, ["40", "41", "42"]), (3, ["7", "70", "700"])] {
        for (column, text) in (1..).zip(fields) {
            enter(&page, row, column, text);
        }
    }
    let press = |key: &str| {
        assert!(page.press(key, Focus::Stage), "{key}");
        page.settle();
    };
    let copy = |last: (u32, u32)| {
        select(&page, (1, 1), last);
        press("Ctrl+C");
        held.borrow_mut().take().expect("text for other programs")
    };
    assert_eq!(copy((3, 3)), "2\t20\t200\r\n40\t41\t42\r\n7\t70\t700\r\n");
    select(&page, (2, 1), (2, 1));
    press("Ctrl+9");
    assert_eq!(copy((3, 1)), "2\r\n7\r\n");
    assert_eq!(copy((1_048_576, 1)), "2\r\n7\r\n", "a whole column");
    select(&page, (1, 2), (1, 2));
    press("Ctrl+0");
    let text = copy((3, 3));
    assert_eq!(text, "2\t200\r\n7\t700\r\n");
    select(&page, (1, 5), (1, 5));
    paste(&page, &text);
    let pasted = |row, column| page.shown(page.at(row, column));
    assert_eq!([pasted(2, 5), pasted(2, 6), pasted(3, 7)], ["40", "41", "700"], "inside the workbook every cell is pasted");
    // Hidden rows before the first that shows are one empty line, and cells that are all hidden the text of one empty
    // cell (Excel 16.0.20729, 1 January 2027).
    select(&page, (1, 1), (1, 1));
    press("Ctrl+9");
    assert_eq!(copy((3, 3)), "\r\n7\t700\r\n");
    assert_eq!(copy((2, 3)), "\r\n");
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn a_copied_column_holds_its_used_rows_and_cut_cells_move_on_paste() {
    let page = Page::open();
    let held = clipboard(&page);
    enter(&page, 1, 1, "1");
    enter(&page, 2, 1, "two");
    enter(&page, 4, 2, "=A1+1");
    select(&page, (1, 1), (1_048_576, 1));
    assert!(page.press("Ctrl+C", Focus::Stage));
    assert_eq!(held.borrow().as_deref(), Some("1\r\ntwo\r\n\r\n\r\n"), "rows down to the last used row");

    select(&page, (4, 2), (4, 2));
    assert!(page.press("Ctrl+X", Focus::Stage));
    assert_eq!(held.borrow().as_deref(), Some("2\r\n"));
    select(&page, (6, 5), (6, 5));
    paste(&page, "2\r\n");
    assert_eq!(page.shown(page.at(6, 5)), "2");
    assert_eq!(page.shown(page.at(4, 2)), "", "cut cells move");
    select(&page, (7, 5), (7, 5));
    paste(&page, "2\n");
    assert_eq!(page.shown(page.at(7, 5)), "", "a consumed cut must not paste its old text");
    assert_eq!(page.session.last_refusal(), Some(calc_skin::Refusal::Invalid {
        reason: "Copy worksheet cells before pasting.".into(),
    }));
    paste(&page, "7\n");
    assert_eq!(page.shown(page.at(7, 5)), "7", "a different clipboard entry is still accepted");
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn without_a_bridge_or_a_waiting_ctrl_v_paste_stays_inside_the_workbook() {
    let page = Page::open();
    enter(&page, 1, 1, "5");
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (2, 1), (2, 1));
    assert!(page.press("Ctrl+V", Focus::Stage), "no bridge: Ctrl+V runs Paste");
    assert_eq!(page.shown(page.at(2, 1)), "5");
    // A paste event no Ctrl+V of the worksheet waits for belongs to a text field.
    let _held = clipboard(&page);
    assert!(!system_clipboard::paste_event(page.session, Input::Text("x".into())));
    // A Ctrl+V whose paste event never came still pastes the workbook's copy.
    select(&page, (3, 1), (3, 1));
    assert!(!page.press("Ctrl+V", Focus::Stage));
    assert!(system_clipboard::paste_event_missed(page.session));
    page.settle();
    assert_eq!(page.shown(page.at(3, 1)), "5");
}

/// Native-only: hold the entry reply while the browser delivers Ctrl+V's paste event.
#[test]
fn paste_after_enter_and_up_keeps_the_event_text_and_the_reselected_cell() {
    let page = Page::open();
    clipboard(&page);
    let session = page.session;
    let at = page.at(2, 1);
    session.select_cell(at);
    page.settle();
    session.begin_edit(at, Some("11".into()));
    let press = |key: &str, ctrl| session.key_from_editor(&dna_kit::KeyInput {
        key: key.into(), ctrl, alt: false, shift: false, meta: false, alt_graph: false, composing: false,
    }, None, (2, 2), |_| {});
    assert!(press("Enter", false));
    assert!(press("ArrowUp", false));
    assert!(!press("v", true));
    assert!(system_clipboard::paste_event(session, Input::Text("22".into())));
    page.settle();
    assert_eq!(page.shown(at), "22");
    assert_eq!(page.shown(page.at(3, 1)), "");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at), "11");
}

/// Native-only: runs the workbook page and service with a held entry reply.
#[test]
fn a_table_event_queues_the_cells_and_rejects_bad_shapes_atomically() {
    let page = Page::open();
    clipboard(&page);
    let session = page.session;
    let at = page.at(2, 1);
    assert!(!system_clipboard::paste_event(session, table(vec![vec!["unclaimed".into()]])));
    session.select_cell(at);
    page.settle();
    session.begin_edit(at, Some("11".into()));
    let press = |key: &str, ctrl| session.key_from_editor(&dna_kit::KeyInput {
        key: key.into(), ctrl, alt: false, shift: false, meta: false, alt_graph: false, composing: false,
    }, None, (2, 2), |_| {});
    assert!(press("Enter", false));
    assert!(press("ArrowUp", false));
    assert!(!press("v", true));
    let rows = vec![vec!["7".into(), "=A2*2".into()], vec!["x\ny".into(), "next".into()]];
    assert!(system_clipboard::paste_event(session, table(rows)));
    assert!(!system_clipboard::paste_event_missed(session));
    page.settle();
    assert_eq!(page.shown(at), "7");
    assert_eq!(page.shown(page.at(2, 2)), "14");
    assert_eq!(page.shown(page.at(3, 1)), "x\ny");
    assert_eq!(page.shown(page.at(3, 2)), "next");
    assert_eq!(selected(&page), vec![Area(at, page.at(3, 2))]);

    for malformed in [table(vec![vec!["1".into(), "2".into()], vec!["3".into()]]), Input::Rejected("Merged cells".into())] {
        assert!(!page.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(session, malformed));
        assert!(!system_clipboard::paste_event_missed(session));
        page.settle();
        assert_eq!(page.shown(at), "7");
        assert_eq!(page.shown(page.at(3, 2)), "next");
    }
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at), "11");
    assert_eq!(page.shown(page.at(3, 1)), "");
}

/// Native-only: uses the Classic clipboard bridge, workbook service and XLSX codec.
#[test]
fn external_cell_styles_follow_their_entries_through_undo_and_save() {
    use calc_skin::clipboard::CellStyle;
    use calc_skin::{FormatColor, HorizontalAlignment, UnderlineStyle};
    let page = Page::open();
    clipboard(&page);
    enter(&page, 3, 3, "old");
    select(&page, (2, 2), (2, 2));
    let before = page.session.stamp().unwrap().model.0;
    let input = |last| Input::Table {
        rows: vec![vec!["7".into(), "=B2*2".into()], vec!["=TODAY()".into(), String::new()]],
        styles: [
            (0, CellStyle { bold: Some(true), color: Some([17, 34, 102]), ..Default::default() }),
            (1, CellStyle { italic: Some(true), horizontal: Some(HorizontalAlignment::Center), ..Default::default() }),
            (2, CellStyle { underline: Some(true), strike: Some(true), ..Default::default() }),
            (last, CellStyle { background: Some([255, 204, 102]), ..Default::default() }),
        ].into(),
        copy: None,
    };
    let paste = |last| {
        assert!(!page.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(page.session, input(last)));
        page.settle();
    };
    paste(4);
    assert_eq!(page.shown(page.at(3, 3)), "old", "an out-of-range style refuses the whole table");
    assert_eq!(page.session.stamp().unwrap().model.0, before);
    paste(3);
    assert_eq!(page.session.stamp().unwrap().model.0, before + 1);
    let format = |row, col| {
        let at = page.at(row, col);
        format_of(&page, Area(at, at)).common
    };
    let check = || {
        assert_eq!(page.shown(page.at(2, 2)), "7");
        assert_eq!(page.shown(page.at(2, 3)), "14");
        assert_eq!(page.shown(page.at(3, 3)), "");
        let number = format(2, 2);
        assert_eq!(number.bold, Some(true));
        assert_eq!(number.font_color, Some(FormatColor::Rgb([17, 34, 102])));
        let formula = format(2, 3);
        assert_eq!(formula.italic, Some(true));
        assert_eq!(formula.bold, Some(false));
        assert_eq!(formula.horizontal, Some(HorizontalAlignment::Center));
        let date = format(3, 2);
        assert_eq!(date.underline, Some(UnderlineStyle::Single));
        assert_eq!(date.strikethrough, Some(true));
        assert_eq!(date.number_format.as_deref(), Some("m/d/yyyy"));
        assert_eq!(format(3, 3).fill_color, Some(FormatColor::Rgb([255, 204, 102])));
    };
    check();
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(3, 3)), "old");
    assert_eq!(format(3, 3).fill_color, Some(FormatColor::Automatic));
    assert_eq!(format(2, 2).bold, Some(false));
    assert!(page.press("Ctrl+y", Focus::Stage));
    check();
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    page.session.open("Pasted.xlsx".into(), bytes);
    page.settle();
    assert_eq!(page.session.stamp().unwrap().model.0, 0);
    check();
    enter(&page, 2, 2, "10");
    assert_eq!(page.shown(page.at(2, 3)), "20");
}

/// Native-only: uses the Classic clipboard bridge, workbook service and XLSX codec.
#[test]
fn dc_971p_74_number_formats_borders_and_merged_cells_are_pasted_with_the_table() {
    use calc_skin::clipboard::CellStyle;
    use calc_skin::{BorderLine, EdgeStroke, FormatColor, VerticalAlignment};
    let page = Page::from_workbook(calc_host::HostSession::open(
        std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
        &calc_host::OpenPolicy::default(),
        calc_host::HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..Default::default() },
    ).unwrap());
    clipboard(&page);
    let red = Some(EdgeStroke { line: BorderLine::Double, color: FormatColor::Rgb([255, 0, 0]) });
    let format_code = |code: &str| CellStyle { number_format: Some(code.into()), ..Default::default() };
    let input = |title: CellStyle| Input::Table {
        rows: vec![
            vec!["Sales".into(), String::new(), "00123".into()],
            vec!["1,234.50".into(), "5%".into(), "two\nlines".into()],
        ],
        styles: [
            (0, title),
            (2, format_code("@")),
            (3, CellStyle { borders: [red, None, None, None], ..format_code("#,##0.0\" kg\"") }),
            (4, format_code("0.0%")),
            (5, CellStyle {
                wrap: Some(true),
                font_name: Some("Georgia".into()),
                font_size: Some("14".into()),
                vertical: Some(VerticalAlignment::Top),
                ..Default::default()
            }),
        ].into(),
        copy: None,
    };
    let title = CellStyle { bold: Some(true), merge: Some((1, 2)), ..Default::default() };
    let paste = |title| {
        assert!(!page.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(page.session, input(title)));
        page.settle();
    };
    let merged = || page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let host = book.host();
        host.merged_areas(host.sheets()[0].id()).iter()
            .map(|area| (area.first().row(), area.first().column(), area.last().row(), area.last().column()))
            .collect::<Vec<_>>()
    });
    select(&page, (2, 2), (2, 2));
    let before = page.session.stamp().unwrap().model.0;
    paste(CellStyle { merge: Some((9, 9)), ..Default::default() });
    assert_eq!(page.session.stamp().unwrap().model.0, before, "a merged cell larger than the table refuses it");
    paste(title.clone());
    assert_eq!(page.session.stamp().unwrap().model.0, before + 1);
    let format = |row, col| {
        let at = page.at(row, col);
        format_of(&page, Area(at, at)).common
    };
    let check = || {
        assert_eq!(merged(), [(2, 2, 2, 3)]);
        assert_eq!(page.shown(page.at(2, 2)), "Sales");
        assert_eq!(page.shown(page.at(2, 4)), "00123");
        assert_eq!(page.shown(page.at(3, 2)), "1,234.5 kg");
        assert_eq!(page.shown(page.at(3, 3)), "5.0%");
        assert_eq!(format(2, 4).number_format.as_deref(), Some("@"));
        assert_eq!(format(3, 2).borders.top, red);
        let wrapped = format(3, 4);
        assert_eq!(wrapped.wrap, Some(true));
        assert_eq!((wrapped.font_name.as_deref(), wrapped.font_size.as_deref()), (Some("Georgia"), Some("14")));
        assert_eq!(wrapped.vertical, Some(VerticalAlignment::Top));
    };
    check();
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(merged(), []);
    assert_eq!(page.shown(page.at(3, 2)), "");
    assert!(page.press("Ctrl+y", Focus::Stage));
    check();
    // The same table over itself keeps its merged cell.
    select(&page, (2, 2), (2, 2));
    paste(title.clone());
    check();
    let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    page.session.open("Pasted.xlsx".into(), bytes);
    page.settle();
    check();
    let before = page.session.stamp().unwrap().model.0;
    select(&page, (1, 3), (1, 3));
    paste(title);
    assert_eq!(page.session.stamp().unwrap().model.0, before, "part of a merged cell refuses the table");
}

fn table(rows: Vec<Vec<String>>) -> Input {
    Input::Table { styles: Default::default(), rows, copy: None }
}

fn hold_menu_paste(page: &Page) -> Box<dyn FnOnce(Option<Input>)> {
    let session = page.session;
    let pending = Rc::new(RefCell::new(None));
    let reply = pending.clone();
    system_clipboard::attach(session, Bridge {
        write: Rc::new(|_, done| done(true)),
        read: Some(Rc::new(move |done| *reply.borrow_mut() = Some(done))),
    });
    session.command(dna_kit::paste_special::PASTE).unwrap();
    pending.take().expect("Paste requested the clipboard")
}

/// Native-only: withhold the browser's reply to the Paste command while the next key arrives.
#[test]
fn navigation_after_menu_paste_cannot_redirect_the_clipboard_to_another_cell() {
    let page = Page::open();
    let session = page.session;
    enter(&page, 2, 1, "keep");
    select(&page, (1, 1), (1, 1));
    let reply = hold_menu_paste(&page);
    assert!(page.press("ArrowDown", Focus::Stage));
    reply(Some(Input::Text("42".into())));
    page.settle();
    assert_eq!(page.shown(page.at(2, 1)), "keep");
    assert_eq!(page.shown(page.at(1, 1)), "42");
    assert_eq!(session.active(), Some(page.at(2, 1)));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(1, 1)), "");
    assert_eq!(page.shown(page.at(2, 1)), "keep");
}

/// Native-only: a pending browser read cannot carry an edit or queued keys across a view or workbook switch.
#[test]
fn leaving_the_grid_cancels_the_clipboard_read_and_waiting_keys() {
    for open in [false, true] {
        let page = Page::open();
        let session = page.session;
        let reply = hold_menu_paste(&page);
        assert!(page.press("ArrowRight", Focus::Stage));
        if open {
            let previous = session.stamp().unwrap().workbook;
            session.open("Blank.xlsx".into(), calc_host::blank_package());
            page.settle();
            assert_ne!(session.stamp().unwrap().workbook, previous);
        } else {
            let classic = session.view();
            session.show(calc_skin::ViewId("notebook".into()));
            session.show(classic);
        }
        let at = session.active().unwrap();
        assert_eq!((at.2, at.3), (1, 1));
        assert!(page.press("ArrowDown", Focus::Stage));
        let next = session.active().unwrap();
        assert_eq!((next.2, next.3), (2, 1));
        let before = session.stamp().unwrap().model;
        reply(Some(Input::Text("42".into())));
        page.settle();
        assert_eq!(session.stamp().unwrap().model, before);
        assert_eq!(session.active(), Some(next));
        assert_eq!(page.shown(at), "");
        assert_eq!(page.shown(next), "");
    }
}

/// Native-only: another command can change the target directly while the clipboard reader waits.
#[test]
fn a_replaced_paste_target_refuses_the_delayed_read() {
    let page = Page::open();
    let reply = hold_menu_paste(&page);
    select(&page, (2, 1), (2, 1));
    reply(Some(Input::Text("42".into())));
    page.settle();
    assert_eq!(page.session.last_refusal(), Some(calc_skin::Refusal::StaleSelection));
    assert_eq!(page.shown(page.at(1, 1)), "");
    assert_eq!(page.shown(page.at(2, 1)), "");
}

/// Native-only: exercise real snapshot and move operations through the worksheet service.
#[test]
fn the_current_table_reuses_its_formula_and_a_cut_can_only_move_once() {
    let page = Page::open();
    let session = page.session;
    let held = Rc::new(RefCell::new(None));
    let writer = held.clone();
    system_clipboard::attach(session, Bridge {
        write: Rc::new(move |output, done| {
            *writer.borrow_mut() = Some(output);
            done(true);
        }),
        read: None,
    });
    let send = |rows, copy| {
        assert!(!page.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(session, Input::Table { styles: Default::default(), rows, copy }));
        page.settle();
    };
    enter(&page, 1, 1, "7");
    enter(&page, 1, 2, "=A1*2");
    enter(&page, 2, 1, "11");
    select(&page, (1, 2), (1, 2));
    assert!(page.press("Ctrl+C", Focus::Stage));
    let copy = held.take().unwrap();
    assert_eq!(copy.text, "14\r\n");
    assert_eq!(copy.rows, vec![vec!["14"]]);
    select(&page, (2, 2), (2, 2));
    send(copy.rows.clone(), Some(copy.id));
    assert_eq!(page.shown(page.at(2, 2)), "22", "the formula rebased");

    select(&page, (3, 2), (3, 2));
    send(copy.rows, None);
    assert_eq!(page.shown(page.at(3, 2)), "14", "identical text from a different page is a value");
    assert_eq!(dna_kit::paste_special::clipboard_outline(session), None);

    select(&page, (1, 2), (1, 2));
    assert!(page.press("Ctrl+X", Focus::Stage));
    let cut = held.take().unwrap();
    assert_ne!(cut.id, copy.id);
    select(&page, (4, 2), (4, 2));
    send(cut.rows.clone(), Some(cut.id));
    assert_eq!(page.shown(page.at(1, 2)), "");
    assert_eq!(page.shown(page.at(4, 2)), "14");
    select(&page, (5, 2), (5, 2));
    send(cut.rows, Some(cut.id));
    assert_eq!(page.shown(page.at(5, 2)), "");
    assert_eq!(session.last_refusal(), Some(calc_skin::Refusal::Invalid {
        reason: "Copy worksheet cells before pasting.".into(),
    }));
    enter(&page, 6, 2, "clear this");
    select(&page, (5, 2), (5, 2));
    send(vec![vec!["14".into()], vec![String::new()]], Some(cut.id));
    assert_eq!(page.shown(page.at(5, 2)), "14", "a changed shape is a new table");
    assert_eq!(page.shown(page.at(6, 2)), "");
}

/// Native-only: only the line end after the last row may differ. A row more or less is another text (one-price of the
/// reviewer's findings).
#[test]
fn text_with_fewer_or_more_blank_rows_than_the_copy_is_another_programs() {
    for (rows, text, expected) in [
        // Another program's 7 leaves the formula below it alone.
        (3, "7", ["7", "40", "13", "60"]),
        (3, "7\r\n", ["7", "40", "13", "60"]),
        (3, "7\r\n\r\n", ["7", "", "13", "20"]),
        (1, "7\r\n\r\n", ["7", "", "13", "20"]),
        // The copy itself, also without the last line end or with another platform's.
        (3, "7\r\n\r\n\r\n", ["7", "", "", "7"]),
        (3, "7\n\n\n", ["7", "", "", "7"]),
        (1, "7", ["7", "40", "13", "60"]),
    ] {
        let page = Page::open();
        let held = clipboard(&page);
        enter(&page, 1, 1, "7");
        enter(&page, 2, 2, "=8*5");
        enter(&page, 3, 2, "13");
        enter(&page, 5, 2, "=SUM(B1:B4)");
        select(&page, (1, 1), (rows, 1));
        assert!(page.press("Ctrl+C", Focus::Stage));
        assert_eq!(held.borrow().as_deref(), Some(format!("7{}", "\r\n".repeat(rows as usize)).as_str()));
        select(&page, (1, 2), (1, 2));
        paste(&page, text);
        assert_eq!([1, 2, 3, 5].map(|row| page.shown(page.at(row, 2))), expected, "{rows} rows copied, {text:?} pasted");
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!([1, 2, 3, 5].map(|row| page.shown(page.at(row, 2))), ["", "40", "13", "53"]);
    }
}

/// Native-only: a menu read answers through the session's asynchronous clipboard bridge.
#[test]
fn menu_paste_uses_table_boundaries_and_never_retries_a_refusal_as_text() {
    let page = Page::open();
    enter(&page, 1, 2, "keep");
    select(&page, (1, 1), (1, 1));
    let reply = hold_menu_paste(&page);
    reply(Some(table(vec![vec!["top\nbottom".into(), "7".into(), "=B1*2".into()]])));
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "top\nbottom");
    assert_eq!(page.shown(page.at(1, 2)), "7");
    assert_eq!(page.shown(page.at(1, 3)), "14");
    let before = page.session.stamp().unwrap().model;
    hold_menu_paste(&page)(Some(Input::Rejected("Merged table".into())));
    page.settle();
    assert_eq!(page.session.stamp().unwrap().model, before);
    assert_eq!(page.session.last_refusal(), Some(calc_skin::Refusal::Invalid { reason: "Merged table".into() }));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(1, 1)), "");
    assert_eq!(page.shown(page.at(1, 2)), "keep");
    assert_eq!(page.shown(page.at(1, 3)), "");
}

/// Native-only: hold the clipboard acknowledgement through a second Copy, then paste the older browser table.
#[test]
fn rapid_paste_uses_the_latest_copy_while_the_browser_still_reports_the_previous_one() {
    let page = Page::open();
    let session = page.session;
    let pending = Rc::new(RefCell::new(None));
    let writer = pending.clone();
    system_clipboard::attach(session, Bridge {
        write: Rc::new(move |output, done| *writer.borrow_mut() = Some((output, done))),
        read: None,
    });
    enter(&page, 1, 1, "old");
    enter(&page, 2, 1, "new");
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+C", Focus::Stage));
    let (old, written) = pending.take().unwrap();
    written(true);
    select(&page, (2, 1), (2, 1));
    assert!(page.press("Ctrl+C", Focus::Stage));
    let (new, written) = pending.take().unwrap();
    assert_ne!(old.id, new.id);
    select(&page, (3, 1), (3, 1));
    assert!(!page.press("Ctrl+V", Focus::Stage));
    assert!(system_clipboard::paste_event(session, Input::Table { styles: Default::default(), rows: old.rows, copy: Some(old.id) }));
    page.settle();
    written(true);
    assert_eq!(page.shown(page.at(3, 1)), "new");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(3, 1)), "");
}

/// Native-only: compare the system output with the workbook's own packed CopyAreas snapshot.
#[test]
fn aligned_areas_publish_one_rectangle_and_a_diagonal_refusal_retains_it() {
    let page = Page::open();
    let session = page.session;
    let held = clipboard(&page);
    enter(&page, 2, 2, "11");
    enter(&page, 2, 4, "12");
    enter(&page, 4, 2, "21");
    enter(&page, 4, 4, "=D$1+22");
    let copy = |addresses: &[(u32, u32)]| {
        let mut selection = session.selection().unwrap();
        let areas = addresses.iter().map(|&(row, column)| {
            let at = page.at(row, column);
            Area(at, at)
        }).collect();
        selection.target = SourceRef::Cells { sheet: page.sheet, areas };
        selection.active = Some(page.at(4, 4));
        session.select(selection);
        page.settle();
        assert!(page.press("Ctrl+C", Focus::Stage));
    };
    copy(&[(4, 4), (2, 2), (2, 4), (4, 2)]);
    let expected = "11\t12\r\n21\t22\r\n";
    assert_eq!(held.borrow().as_deref(), Some(expected));
    copy(&[(4, 4), (2, 2)]);
    assert!(session.last_refusal().is_some());
    assert_eq!(held.borrow().as_deref(), Some(expected));
    select(&page, (2, 6), (2, 6));
    paste(&page, expected);
    assert_eq!(page.shown(page.at(3, 7)), "22");
    // Cells with gaps between them bring their values, and Paste Formulas the formulas (Excel 16.0.20729.20116, set 35).
    enter(&page, 1, 7, "8");
    assert_eq!(page.shown(page.at(3, 7)), "22");
    copy(&[(4, 4), (2, 2), (2, 4), (4, 2)]);
    select(&page, (2, 6), (2, 6));
    session.command("classic.paste-formulas").unwrap();
    page.settle();
    assert_eq!(page.shown(page.at(3, 7)), "30");
}

/// Native-only: uses the workbook service to inspect each sheet after the same clipboard event.
#[test]
fn grouped_paste_writes_the_table_once_and_undo_restores_each_sheets_cells() {
    use calc_skin::clipboard::CellStyle;
    use calc_skin::grid::{Key, Sheet};
    use calc_skin::FormatColor;

    let page = Page::open();
    let session = page.session;
    clipboard(&page);
    enter(&page, 1, 1, "10");
    enter(&page, 3, 3, "old");
    select(&page, (2, 2), (2, 2));
    assert!(page.press("Ctrl+i", Focus::Stage));
    assert!(page.press("Shift+F11", Focus::Stage));
    assert!(page.press("Shift+F11", Focus::Stage));
    let sheets = session.summary().unwrap().sheets;
    let (active, other, original) = (sheets[0].sheet, sheets[1].sheet, page.sheet);
    let at = |sheet: Sheet, row, col| Key(sheet.0, sheet.1, row, col);
    let format = |key| format_of(&page, Area(key, key)).common;
    let members = [active, original];
    let start = at(active, 2, 2);
    session.select_cell(start);
    page.settle();
    session.group_worksheets(members.to_vec());
    page.settle();
    assert_eq!(session.selection().unwrap().grouped, members);
    let before = session.stamp().unwrap().model.0;
    paste(&page, "7\t=B2+A1\r\nhello\t\r\n");
    assert_eq!(session.stamp().unwrap().model.0, before + 1);
    assert_eq!(selected(&page), [Area(start, at(active, 3, 3))]);
    assert_eq!(session.selection().unwrap().grouped, members);
    for sheet in members {
        assert_eq!(page.shown(at(sheet, 2, 2)), "7");
        assert_eq!(page.shown(at(sheet, 2, 3)), if sheet == original { "17" } else { "7" });
        assert_eq!(page.shown(at(sheet, 3, 2)), "hello");
        assert_eq!(page.shown(at(sheet, 3, 3)), "");
        assert_eq!(format(at(sheet, 2, 2)).italic, Some(sheet == original));
    }
    assert_eq!(page.shown(at(other, 2, 2)), "");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(3, 3)), "old");
    for sheet in members {
        assert_eq!(page.shown(at(sheet, 2, 2)), "");
        assert_eq!(page.shown(at(sheet, 2, 3)), "");
        assert_eq!(page.shown(at(sheet, 3, 2)), "");
    }

    session.select_cell(start);
    session.group_worksheets(members.to_vec());
    page.settle();
    let before = session.stamp().unwrap().model.0;
    let reply = hold_menu_paste(&page);
    reply(Some(Input::Table {
        rows: vec![vec!["5".into(), "=B2+A1".into()], vec!["hello".into(), String::new()]],
        styles: [
            (0, CellStyle { bold: Some(true), ..Default::default() }),
            (3, CellStyle { background: Some([255, 204, 102]), ..Default::default() }),
        ].into(),
        copy: None,
    }));
    page.settle();
    assert_eq!(session.stamp().unwrap().model.0, before + 1);
    assert_eq!(session.selection().unwrap().grouped, members);
    for sheet in members {
        assert_eq!(page.shown(at(sheet, 2, 3)), if sheet == original { "15" } else { "5" });
        assert_eq!(page.shown(at(sheet, 3, 3)), "");
        assert_eq!(format(at(sheet, 2, 2)).bold, Some(true));
        assert_eq!(format(at(sheet, 2, 2)).italic, Some(sheet == original));
        assert_eq!(format(at(sheet, 3, 3)).fill_color, Some(FormatColor::Rgb([255, 204, 102])));
    }
    assert_eq!(page.shown(at(other, 2, 2)), "");
    assert_eq!(format(at(other, 2, 2)).bold, Some(false));
    assert_eq!(format(at(other, 3, 3)).fill_color, Some(FormatColor::Automatic));
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(page.at(3, 3)), "old");
    for sheet in members {
        assert_eq!(page.shown(at(sheet, 2, 2)), "");
        assert_eq!(format(at(sheet, 2, 2)).bold, Some(false));
        assert_eq!(format(at(sheet, 2, 2)).italic, Some(sheet == original));
        assert_eq!(format(at(sheet, 3, 3)).fill_color, Some(FormatColor::Automatic));
    }
}

/// Native-only: change just the tab group while a menu Paste waits for the browser.
#[test]
fn grouped_paste_cannot_change_members_while_the_clipboard_is_pending() {
    let page = Page::open();
    let session = page.session;
    assert!(page.press("Shift+F11", Focus::Stage));
    let new = session.summary().unwrap().sheets[0].sheet;
    let start = calc_skin::grid::Key(new.0, new.1, 1, 1);
    session.select_cell(start);
    session.group_worksheets(vec![new, page.sheet]);
    page.settle();
    assert_eq!(session.selection().unwrap().grouped, [new, page.sheet]);
    let before = session.stamp().unwrap().model;
    let reply = hold_menu_paste(&page);
    session.group_worksheets(Vec::new());
    page.settle();
    assert_eq!(session.active(), Some(start));
    assert!(session.selection().unwrap().grouped.is_empty());
    reply(Some(Input::Text("42".into())));
    page.settle();
    assert_eq!(session.last_refusal(), Some(calc_skin::Refusal::StaleSelection));
    assert_eq!(session.stamp().unwrap().model, before);
    assert_eq!(page.shown(start), "");
    assert_eq!(page.shown(page.at(1, 1)), "");
}

/// Native-only: sends Classic clipboard commands through the in-process workbook service.
#[test]
fn grouped_copy_keeps_each_sheets_source_and_undo_restores_both_destinations() {
    use calc_skin::grid::{Key, Sheet};

    let page = Page::open();
    let session = page.session;
    let held = clipboard(&page);
    enter(&page, 1, 1, "10");
    enter(&page, 1, 2, "=A1+1");
    enter(&page, 3, 3, "old");
    select(&page, (1, 1), (1, 1));
    assert!(page.press("Ctrl+i", Focus::Stage));
    assert!(page.press("Shift+F11", Focus::Stage));
    assert!(page.press("Shift+F11", Focus::Stage));
    let sheets = session.summary().unwrap().sheets;
    let (active, gap, original) = (sheets[0].sheet, sheets[1].sheet, page.sheet);
    let at = |sheet: Sheet, row, col| Key(sheet.0, sheet.1, row, col);
    let format = |key| format_of(&page, Area(key, key)).common;
    let members = [active, original];
    session.select_cell(at(active, 1, 1));
    page.settle();
    paste(&page, "20\t=A1*3");
    session.select_cell(at(active, 1, 1));
    page.settle();
    assert!(page.press("Ctrl+b", Focus::Stage));
    let select_source = || {
        let mut selection = session.selection().unwrap();
        selection.target = SourceRef::Cells { sheet: active, areas: vec![Area(at(active, 1, 1), at(active, 1, 2))] };
        session.select(selection);
        page.settle();
    };
    select_source();

    // Copy before grouping. Both sheets receive the one source.
    assert!(page.press("Ctrl+C", Focus::Stage));
    let text = held.borrow().clone().unwrap();
    assert_eq!(text, "20\t60\r\n");
    session.group_worksheets(members.to_vec());
    session.select_cell(at(active, 3, 3));
    page.settle();
    assert_eq!(session.selection().unwrap().grouped, members);
    paste(&page, &text);
    for sheet in members {
        assert_eq!(page.shown(at(sheet, 3, 3)), "20", "{:?}", session.last_refusal());
        assert_eq!(page.shown(at(sheet, 3, 4)), "60");
        assert_eq!(format(at(sheet, 3, 3)).bold, Some(true));
    }
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at(original, 3, 3)), "old");

    // Group before copying. The system text still describes only the active sheet.
    session.select_cell(at(active, 1, 1));
    session.group_worksheets(members.to_vec());
    page.settle();
    select_source();
    assert!(page.press("Ctrl+C", Focus::Stage));
    assert_eq!(held.borrow().as_ref(), Some(&text));
    // Of copied worksheets with another between them, the first goes to every selected one (Excel 16.0.20729).
    session.group_worksheets(vec![active, gap]);
    session.select_cell(at(active, 3, 3));
    page.settle();
    paste(&page, &text);
    for sheet in [active, gap] {
        assert_eq!((page.shown(at(sheet, 3, 3)), page.shown(at(sheet, 3, 4))), ("20".into(), "60".into()), "{:?}", session.last_refusal());
    }
    assert_eq!(page.shown(at(original, 3, 3)), "old");
    assert!(page.press("Ctrl+z", Focus::Stage));
    for sheet in [active, gap] {
        assert_eq!(page.shown(at(sheet, 3, 3)), "");
    }
    session.group_worksheets(members.to_vec());
    page.settle();
    let before = session.stamp().unwrap().model.0;
    paste(&page, &text);
    assert_eq!(session.stamp().unwrap().model.0, before + 1, "{:?}", session.last_refusal());
    assert_eq!(session.selection().unwrap().grouped, members);
    assert_eq!(page.shown(at(active, 3, 3)), "20");
    assert_eq!(page.shown(at(active, 3, 4)), "60");
    assert_eq!(page.shown(at(original, 3, 3)), "10");
    assert_eq!(page.shown(at(original, 3, 4)), "11");
    assert_eq!(page.shown(at(gap, 3, 3)), "");
    for sheet in members {
        assert_eq!(format(at(sheet, 3, 3)).italic, Some(sheet == original));
        assert_eq!(format(at(sheet, 3, 3)).bold, Some(sheet == active));
    }
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(page.shown(at(original, 3, 3)), "old");
    assert_eq!(page.shown(at(active, 3, 3)), "");
    for sheet in members {
        assert_eq!(page.shown(at(sheet, 3, 4)), "");
        assert_eq!(format(at(sheet, 3, 3)).italic, Some(false));
        assert_eq!(format(at(sheet, 3, 3)).bold, Some(false));
    }
}

/// Native-only: checks the workbook revision and source after a real Classic Copy.
#[test]
fn grouped_copy_cannot_paste_just_the_active_sheet_after_ungrouping() {
    check_ungrouped_paste("Ctrl+C");
}

/// Native-only: checks the workbook revision and source after a real Classic Cut.
#[test]
fn grouped_cut_cannot_move_just_the_active_sheet_after_ungrouping() {
    check_ungrouped_paste("Ctrl+X");
}

fn check_ungrouped_paste(shortcut: &str) {
    let page = Page::open();
    let session = page.session;
    let held = clipboard(&page);
    enter(&page, 1, 1, "7");
    assert!(page.press("Shift+F11", Focus::Stage));
    let new = session.summary().unwrap().sheets[0].sheet;
    session.select_cell(page.at(1, 1));
    page.settle();
    session.group_worksheets(vec![new, page.sheet]);
    page.settle();
    assert_eq!(session.selection().unwrap().grouped.len(), 2);
    assert!(page.press(shortcut, Focus::Stage));
    let text = held.borrow().clone().unwrap();
    session.group_worksheets(Vec::new());
    page.settle();
    select(&page, (3, 3), (3, 3));
    let before = session.stamp().unwrap().model;
    paste(&page, &text);
    assert_eq!(session.stamp().unwrap().model, before, "{shortcut}");
    assert!(matches!(session.last_refusal(), Some(calc_skin::Refusal::Excel { reason }) if reason.contains("single sheet")), "{shortcut}");
    assert_eq!(page.shown(page.at(1, 1)), "7");
    assert_eq!(page.shown(page.at(3, 3)), "");
}

/// Typing an entry ends a copy and a cut, also with Esc, in another cell or the copied one, and nothing is left to paste
/// (Excel 16.0.20729, 1 January 2027). Opening an entry without typing leaves it. Native-only, as above.
#[test]
fn typing_an_entry_ends_a_copy_or_cut() {
    for (chord, mark) in [("Ctrl+C", false), ("Ctrl+X", false), ("Ctrl+C", true), ("Ctrl+X", true)] {
        for (typed_in, kept) in [((4, 1), true), ((4, 1), false), ((1, 1), true), ((1, 1), false)] {
            let case = format!("{chord}, by a macro {mark}, typed in {typed_in:?}, entered {kept}");
            let page = Page::open();
            let held = clipboard(&page);
            enter(&page, 1, 1, "17");
            let source = Area(page.at(1, 1), page.at(1, 1));
            if mark {
                mark_elsewhere(&page, source, chord == "Ctrl+X");
                page.settle();
            } else {
                select(&page, (1, 1), (1, 1));
                assert!(page.press(chord, Focus::Stage));
                page.settle();
            }
            assert_eq!(outline(&page), Some(vec![source]), "{case}");
            let text = held.borrow().clone().unwrap();
            let at = page.at(typed_in.0, typed_in.1);
            page.session.select_cell(at);
            page.settle();
            page.session.begin_edit(at, None);
            page.settle();
            page.session.cancel();
            page.settle();
            assert_eq!(outline(&page), Some(vec![source]), "{case}: nothing was typed");
            page.session.begin_edit(at, Some("7".into()));
            page.session.edit_text("77".into());
            if kept { page.session.commit_edit() } else { page.session.cancel() }
            page.settle();
            assert_eq!((outline(&page), page.session.copy_mark()), (None, None), "{case}");
            assert!(page.host.runtime().marked_copy().is_none(), "{case}");
            assert!(!dna_kit::paste_special::can_paste(page.session, false), "{case}");
            select(&page, (6, 2), (6, 2));
            paste(&page, &text);
            assert_eq!(page.shown(page.at(6, 2)), "", "{case}");
            assert_eq!(page.shown(page.at(1, 1)), if kept && typed_in == (1, 1) { "77" } else { "17" }, "{case}");
            // Another program's text is pasted, and a new copy works.
            paste(&page, "other");
            assert_eq!(page.shown(page.at(6, 2)), "other", "{case}");
            select(&page, (1, 1), (1, 1));
            assert!(page.press("Ctrl+C", Focus::Stage));
            let text = held.borrow().clone().unwrap();
            select(&page, (7, 2), (7, 2));
            paste(&page, &text);
            assert_eq!(page.shown(page.at(7, 2)), page.shown(page.at(1, 1)), "{case}");
        }
    }
}

/// Native-only: what one window copied is over in every window once somebody types in any of them.
#[test]
fn typing_in_one_window_ends_the_copy_of_another() {
    for chord in ["Ctrl+C", "Ctrl+X"] {
        for as_table in [true, false] {
            for own in [true, false] {
                let case = format!("{chord}, table {as_table}, typed where it was copied {own}");
                let [first, second, third] = price_windows();
                let output = take_prices(&first, 1, chord, &[&second, &third]);
                enter(if own { &first } else { &second }, 9, 5, "1");
                for (name, page) in [("first", &first), ("second", &second), ("third", &third)] {
                    page.settle();
                    assert_eq!(page.session.copy_mark(), None, "{case}, {name}");
                    let before = prices(page);
                    paste_at_b(page, 2, read_back(&output, as_table), false);
                    assert_eq!(prices(page), before, "{case}, {name}");
                }
            }
        }
    }
}

/// What a macro or a COM client of the page's application marks, in the page's workbook.
fn mark_elsewhere(page: &Page, area: Area, cut: bool) {
    use calc_host::automation::{Actor, AppCommand, MarkedCopy, PageCopy};
    let runtime = page.host.runtime();
    let snapshot = page.host.with_session(calc_skin::SelectionCause::Open, |session| {
        calc_host::CopySnapshot::capture(session.host(), area.area().unwrap()).unwrap()
    });
    let token = PageCopy { workbook: 0, id: 0, areas: Vec::new() };
    let mark = MarkedCopy::from_page(1, vec![snapshot], token, cut).unwrap();
    runtime.execute_app(Actor::Macro, AppCommand::MarkCopy(mark)).unwrap();
}

fn outline(page: &Page) -> Option<Vec<Area>> {
    dna_kit::paste_special::clipboard_outline(page.session).map(|areas| areas.to_vec())
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn dc_20efh_the_outline_follows_whoever_copied_last() {
    use calc_host::automation::{Actor, AppCommand};
    let page = Page::open();
    let runtime = page.host.runtime();
    enter(&page, 2, 2, "5");
    let own = Area(page.at(2, 2), page.at(2, 2));
    let theirs = Area(page.at(4, 3), page.at(6, 4));

    // A macro's copy is outlined, and Esc ends it for the application.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    assert_eq!(outline(&page), Some(vec![theirs]));
    assert!(dna_kit::paste_special::cancel_clipboard(page.session));
    page.settle();
    assert_eq!((outline(&page), runtime.marked_copy()), (None, None));
    assert!(!dna_kit::paste_special::cancel_clipboard(page.session), "nothing is left to cancel");

    // The page's own copy takes over from a macro's, and a macro's from the page's.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    select(&page, (2, 2), (2, 2));
    assert!(page.press("Ctrl+C", Focus::Stage));
    assert_eq!(outline(&page), Some(vec![own]));
    assert_eq!(runtime.marked_copy().map(|mark| (mark.top, mark.cut)), Some((2, false)));
    mark_elsewhere(&page, theirs, true);
    page.settle();
    assert_eq!(outline(&page), Some(vec![theirs]));

    // `CutCopyMode = False` ends the page's copy and its cut.
    for (chord, cut) in [("Ctrl+C", false), ("Ctrl+X", true)] {
        assert!(page.press(chord, Focus::Stage));
        assert_eq!(outline(&page), Some(vec![own]), "{chord}");
        assert_eq!(runtime.marked_copy().map(|mark| mark.cut), Some(cut), "{chord}");
        runtime.execute_app(Actor::Macro, AppCommand::ClearMark).unwrap();
        page.settle();
        assert_eq!(outline(&page), None, "{chord}");
    }

    // A pasted cut and an Enter-pasted copy leave nothing marked.
    assert!(page.press("Ctrl+X", Focus::Stage));
    select(&page, (8, 2), (8, 2));
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!((page.shown(page.at(8, 2)), page.shown(page.at(2, 2))), ("5".into(), String::new()));
    assert_eq!((outline(&page), runtime.marked_copy()), (None, None));
    assert!(page.press("Ctrl+C", Focus::Stage));
    select(&page, (9, 2), (9, 2));
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(page.shown(page.at(9, 2)), "5");
    assert_eq!((outline(&page), runtime.marked_copy()), (None, None));
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn dc_rp33q_the_page_pastes_what_a_macro_marked() {
    let page = Page::open();
    let runtime = page.host.runtime();
    let held = clipboard(&page);
    enter(&page, 2, 2, "5");
    enter(&page, 2, 3, "=B2*2");
    let theirs = Area(page.at(2, 2), page.at(2, 3));
    let cells = |row, column| (page.shown(page.at(row, column)), page.shown(page.at(row, column + 1)));
    let pasted = ("5".to_string(), "10".to_string());

    // The marked cells are on the system clipboard as after a copy made here. Ctrl+V keeps the mark.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    let text = held.borrow().clone().unwrap();
    assert_eq!(text, "5\t10\r\n");
    for row in [4, 5] {
        select(&page, (row, 2), (row, 2));
        paste(&page, &text);
        assert_eq!(cells(row, 2), pasted, "row {row}: {:?}", page.session.last_refusal());
        assert_eq!(outline(&page), Some(vec![theirs]));
        assert_eq!(runtime.marked_copy().map(|mark| mark.cut), Some(false));
    }
    assert!(page.press("Ctrl+Z", Focus::Stage));
    assert_eq!(cells(5, 2), Default::default(), "one step");

    // Enter pastes a new mark once and ends it.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    select(&page, (6, 2), (6, 2));
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(cells(6, 2), pasted, "{:?}", page.session.last_refusal());
    assert_eq!((outline(&page), runtime.marked_copy()), (None, None));

    // It pastes the marked cells as they are then (Excel 16.0.20729), and Paste Special takes them too.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    page.host.with_session(calc_skin::SelectionCause::Open, |session| {
        let at = page.at(2, 2).cell().unwrap();
        let input = calc_host::CellInput::Number(calc_host::FiniteNumber::new(7.0).unwrap());
        let edits = vec![calc_host::CellEdit::Set { at, input }];
        session.dispatch_from(calc_host::CommandIngress::Automation, calc_host::SkinIntent::Edit { edits });
    });
    page.settle();
    select(&page, (7, 2), (7, 2));
    page.session.command("classic.paste-values").unwrap();
    page.settle();
    assert_eq!(cells(7, 2), ("7".into(), "14".into()));

    // Another program's text is pasted as text, and ends the mark.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    select(&page, (8, 2), (8, 2));
    paste(&page, "other");
    assert_eq!(page.shown(page.at(8, 2)), "other");
    assert_eq!((outline(&page), runtime.marked_copy()), (None, None));

    // Esc leaves nothing to paste.
    mark_elsewhere(&page, theirs, false);
    page.settle();
    assert!(dna_kit::paste_special::can_paste(page.session, true));
    assert!(dna_kit::paste_special::cancel_clipboard(page.session));
    page.settle();
    assert!(!dna_kit::paste_special::can_paste(page.session, false));

    // A cut moves the cells once.
    mark_elsewhere(&page, theirs, true);
    page.settle();
    assert!(!dna_kit::paste_special::can_paste(page.session, true), "a cut is only moved");
    select(&page, (12, 5), (12, 5));
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(cells(12, 5), ("7".into(), "14".into()), "{:?}", page.session.last_refusal());
    assert_eq!(cells(2, 2), Default::default());
    assert_eq!((outline(&page), runtime.marked_copy()), (None, None));
}

/// Native-only: links the workbook service and drives the page core through its packets.
#[test]
fn dc_20efh_the_status_bar_text_reaches_the_page_and_clears() {
    use calc_host::automation::{Actor, AppCommand};
    let page = Page::open();
    let runtime = page.host.runtime();
    let say = |text: Option<&str>| {
        runtime.execute_app(Actor::Macro, AppCommand::SetStatusBar(text.map(str::to_owned))).unwrap();
        page.settle();
        page.session.application_status()
    };
    assert_eq!(page.session.application_status(), None);
    runtime.execute_app(Actor::Macro, AppCommand::SetScreenUpdating(false)).unwrap();
    assert_eq!(say(Some("Working")), Some("Working".into()));
    assert_eq!(say(None), None);
    assert_eq!(say(Some("Still working")), Some("Still working".into()));
    runtime.execute_app(Actor::Macro, AppCommand::SetScreenUpdating(true)).unwrap();
    assert_eq!(say(Some("Done")), Some("Done".into()));
    assert_eq!(page.session.notice(), "", "the status is not the page's own notice");
    assert_eq!(say(None), None);
}

type Written = Rc<RefCell<Option<system_clipboard::Output>>>;

/// Classic windows on workbooks of one application, each with its own copy numbers as the page gives them. The first
/// holds 17 and 29 in A1:A2. The others hold `=8*5` in B2 and `=SUM(B1:B3)` in B4.
fn price_windows<const N: usize>() -> [Page; N] {
    let first = Page::open();
    first.host.keep_to_own_window(&Default::default());
    enter(&first, 1, 1, "17");
    enter(&first, 2, 1, "29");
    system_clipboard::number_copies_from(first.session, 1000);
    let mut pages = vec![first];
    while pages.len() < N {
        let page = price_window_beside(&pages[0], 1000 * (pages.len() as u64 + 1));
        pages.push(page);
    }
    pages.try_into().ok().expect("as many windows as asked for")
}

fn price_window_beside(first: &Page, numbered_from: u64) -> Page {
    let other = first.host.make_empty_beside().unwrap();
    let page = Page::on(first.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
    system_clipboard::number_copies_from(page.session, numbered_from);
    enter(&page, 2, 2, "=8*5");
    enter(&page, 4, 2, "=SUM(B1:B3)");
    page
}

/// What the page puts on the system clipboard, taken at once.
fn written_by(page: &Page) -> Written {
    let held = Written::default();
    let write = held.clone();
    system_clipboard::attach(page.session, Bridge {
        write: Rc::new(move |output, done| {
            write.replace(Some(output));
            done(true);
        }),
        read: None,
    });
    held
}

/// Copy or cut the prices from A1 down to `last` in the first window, and let the other windows hear of it.
fn take_prices(first: &Page, last: u32, chord: &str, others: &[&Page]) -> system_clipboard::Output {
    let held = written_by(first);
    select(first, (1, 1), (last, 1));
    assert!(first.press(chord, Focus::Stage));
    first.settle();
    others.iter().for_each(|page| page.settle());
    held.take().expect("the prices are on the system clipboard")
}

fn paste_at_b(page: &Page, row: u32, input: Input, menu: bool) {
    select(page, (row, 2), (row, 2));
    if menu {
        let held = Rc::new(RefCell::new(Some(input)));
        system_clipboard::attach(page.session, Bridge {
            write: Rc::new(|_, done| done(true)),
            read: Some(Rc::new(move |done| done(held.take()))),
        });
        page.session.command(dna_kit::paste_special::PASTE).unwrap();
    } else {
        written_by(page);
        assert!(!page.press("Ctrl+V", Focus::Stage));
        assert!(system_clipboard::paste_event(page.session, input));
    }
    page.settle();
}

/// The clipboard as another window reads it: the table with the number of the copy, or the text alone.
fn read_back(output: &system_clipboard::Output, as_table: bool) -> Input {
    if as_table {
        Input::Table { styles: Default::default(), rows: output.rows.clone(), copy: Some(output.id) }
    } else {
        Input::Text(output.text.clone())
    }
}

/// B1, B2 and B4.
fn prices(page: &Page) -> [String; 3] {
    [1, 2, 4].map(|row| page.shown(page.at(row, 2)))
}

/// Native-only: two windows on workbooks of one application (old-cut, menu-price of the reviewer's findings).
#[test]
fn what_another_program_copied_last_is_pasted_and_not_what_another_window_marked() {
    for chord in ["Ctrl+C", "Ctrl+X"] {
        for (menu, as_table) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!("{chord}, menu {menu}, table {as_table}");
            let [first, second] = price_windows();
            take_prices(&first, 2, chord, &[&second]);
            assert!(second.session.copy_mark().is_some_and(|mark| mark.elsewhere), "{case}");
            let input = if as_table { table(vec![vec!["7".into()]]) } else { Input::Text("7".into()) };
            paste_at_b(&second, 1, input, menu);
            first.settle();
            assert_eq!(prices(&second), ["7", "40", "47"], "{case}");
            assert_eq!([1, 2].map(|row| first.shown(first.at(row, 1))), ["17", "29"], "{case}");
            assert_eq!(first.session.copy_mark(), None, "{case}: the mark is over");
        }
    }
}

/// Native-only: the text and the table of a copy or cut still bring its cells to another window.
#[test]
fn another_windows_copy_and_cut_are_pasted_from_the_table_the_text_and_the_menu() {
    for chord in ["Ctrl+C", "Ctrl+X"] {
        for (menu, as_table) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!("{chord}, menu {menu}, table {as_table}");
            let [first, second] = price_windows();
            enter(&first, 2, 1, "=A1+12");
            let output = take_prices(&first, 2, chord, &[&second]);
            assert_eq!(output.text, "17\r\n29\r\n");
            paste_at_b(&second, 1, read_back(&output, as_table), menu);
            first.settle();
            assert_eq!(prices(&second), ["17", "29", "46"], "{case}");
            enter(&second, 1, 2, "18");
            assert_eq!(prices(&second), ["18", "30", "48"], "{case}: the formula came");
            let left = if chord == "Ctrl+X" { ["", ""] } else { ["17", "29"] };
            assert_eq!([1, 2].map(|row| first.shown(first.at(row, 1))), left, "{case}");
        }
    }
}

/// Native-only: a cut moves once, whichever window pastes the clipboard again (spent-cut of the reviewer's findings).
#[test]
fn a_cut_pasted_in_one_window_is_not_entered_again_in_another() {
    for as_table in [true, false] {
        for menu in [true, false] {
            let case = format!("table {as_table}, menu {menu}");
            let [first, second, told, late] = price_windows();
            let output = take_prices(&first, 1, "Ctrl+X", &[&second, &told]);
            paste_at_b(&second, 1, read_back(&output, as_table), false);
            first.settle();
            assert_eq!(prices(&second), ["17", "40", "57"], "{case}");
            // The window that moved the cells, one that heard of the cut, one that hears of it now, and a new one.
            let opened = price_window_beside(&first, 9000);
            for (name, page) in [("second", &second), ("told", &told), ("late", &late), ("opened", &opened)] {
                page.settle();
                assert_eq!(page.session.copy_mark(), None);
                let before = prices(page);
                paste_at_b(page, 2, read_back(&output, as_table), menu);
                assert_eq!(prices(page), before, "{case}, {name}");
                assert_eq!(page.session.last_refusal(), Some(calc_skin::Refusal::Invalid {
                    reason: "Copy worksheet cells before pasting.".into(),
                }), "{case}, {name}");
            }
            // The same price copied again is a new copy, and other text is another program's.
            enter(&first, 1, 1, "17");
            let again = take_prices(&first, 1, "Ctrl+C", &[&late]);
            assert_eq!(again.text, output.text);
            paste_at_b(&late, 2, read_back(&again, as_table), menu);
            assert_eq!(prices(&late), ["", "17", "17"], "{case}");
            paste_at_b(&opened, 2, Input::Text("7".into()), menu);
            assert_eq!(prices(&opened), ["", "7", "7"], "{case}");
        }
    }
}

/// Native-only: hold the acknowledgement of the second Copy, then paste while the clipboard still has the first, made in
/// another window (quick-copy of the reviewer's findings).
#[test]
fn rapid_paste_uses_the_latest_copy_whichever_window_opened_first() {
    for as_table in [true, false] {
        for later_window_copies_first in [true, false] {
            let case = format!("table {as_table}, later window first {later_window_copies_first}");
            let [first, second] = price_windows();
            for (row, price) in [(1, "17"), (2, "29")] {
                enter(&second, row, 1, price);
            }
            enter(&first, 2, 2, "=8*5");
            enter(&first, 4, 2, "=SUM(B1:B3)");
            let (source, dest) = if later_window_copies_first { (&second, &first) } else { (&first, &second) };
            enter(dest, 1, 4, "7");
            let old = take_prices(source, 2, "Ctrl+C", &[dest]);
            let pending = Rc::new(RefCell::new(None));
            let write = pending.clone();
            system_clipboard::attach(dest.session, Bridge {
                write: Rc::new(move |output, done| *write.borrow_mut() = Some((output, done))),
                read: None,
            });
            select(dest, (1, 4), (1, 4));
            assert!(dest.press("Ctrl+C", Focus::Stage));
            let (new, written) = pending.take().unwrap();
            assert_eq!(old.id > new.id, later_window_copies_first, "{case}");
            select(dest, (1, 2), (1, 2));
            assert!(!dest.press("Ctrl+V", Focus::Stage));
            assert!(system_clipboard::paste_event(dest.session, read_back(&old, as_table)));
            dest.settle();
            written(true);
            assert_eq!(prices(dest), ["7", "40", "47"], "{case}");
        }
    }
}

/// Native-only: the clipboard still has the table of a page that is closed, which this page never heard of, while the
/// browser is accepting the next Copy.
#[test]
fn rapid_paste_uses_the_new_copy_and_not_the_table_of_a_closed_page() {
    for left_behind in [5, 5_000] {
        let [page] = price_windows();
        let pending = Rc::new(RefCell::new(None));
        let write = pending.clone();
        system_clipboard::attach(page.session, Bridge {
            write: Rc::new(move |output, done| *write.borrow_mut() = Some((output, done))),
            read: None,
        });
        select(&page, (1, 1), (2, 1));
        assert!(page.press("Ctrl+C", Focus::Stage));
        let (_, written) = pending.take().unwrap();
        select(&page, (1, 2), (1, 2));
        assert!(!page.press("Ctrl+V", Focus::Stage));
        let old = Input::Table { styles: Default::default(), rows: vec![vec!["7".into()]], copy: Some(left_behind) };
        assert!(system_clipboard::paste_event(page.session, old));
        page.settle();
        written(true);
        assert_eq!(prices(&page)[..2], ["17", "29"], "number {left_behind}");
    }
}

/// docs/reviews/codex, filtered-rules.md.
#[test]
fn filtered_rules() {
    use calc_skin::{Change, ConditionalTest, Interest, ModelChange, NewConditionalRule,
        Refusal, ReviewChange, SelectionCause, ValidationAlert, ValidationAllow,
        ValidationRule, WorkbookPort, query::{Cells, Query}};

    let mut differences = Vec::new();
    // No source rule in the note-only case. Neither rule case has a note.
    for limit in [None, Some(50), Some(20)] {
        for method in ["separate", "fill", "paste"] {
            let p = Page::open();
            let held = clipboard(&p);
            let k = |r| p.at(r, 2);
            let change = |op| {
                dna_kit::changes::submit(p.session, "Bird survey", vec![Change::Model(op)], || {}).unwrap();
                p.settle();
            };
            let press = |key| {
                assert!(p.press(key, Focus::Stage));
                p.settle();
            };
            for (i, (site, count)) in [("Site", "Count"), ("Lake", "11"), ("Lake", "13"),
                ("Grove", "29"), ("Lake", "17")].into_iter().enumerate() {
                enter(&p, i as u32 + 1, 1, site);
                enter(&p, i as u32 + 1, 2, count);
            }
            if let Some(max) = limit {
                for (first, last, n) in [(2, 2, max), (3, 5, 30)] {
                    let selected = Area(k(first), k(last));
                    let test = format!("=B{first}<={n}");
                    change(ModelChange::SetValidationRule { selected, rule: Box::new(ValidationRule {
                        allow: ValidationAllow::Custom, first: test.clone(), error_style: ValidationAlert::Stop,
                        ..Default::default()
                    }) });
                    change(ModelChange::AddConditionalRule { sheet: p.sheet, rule: Box::new(NewConditionalRule {
                        areas: vec![selected], test: ConditionalTest::Formula(test),
                        fill_rgb: Some("FFC7CE".into()), look: Default::default(), stop_if_true: false,
                    }) });
                }
            } else {
                change(ModelChange::ReviewCell { at: k(4), change: ReviewChange::NewNote {
                    author: "Lee".into(), text: "Grove count".into(), shown: false,
                } });
            }
            change(ModelChange::ToggleAutoFilter { selected: Area(p.at(1, 1), k(5)) });
            let filter = |clear| change(ModelChange::SetColumnFilter {
                at: p.at(1, 1), values: if clear { vec![] } else { vec!["Lake".into()] }, blank: false, clear,
            });
            filter(false);
            let read = |hidden, expected: [&str; 3]| {
                let query = Cells { interest: Interest::Area(Area(k(3), k(5))) };
                let cells = Cells::decode(p.port.ask(query.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                let cell = |r| cells.iter().find(|c| c.at == k(r)).unwrap();
                assert_eq!([3, 4, 5].map(|r| cell(r).shown.value.display().to_string()), expected);
                let at = k(4).cell().unwrap();
                let status = p.host.read_session(|s| {
                    let geometry = s.host().sheet_geometry(at.sheet()).unwrap();
                    assert_eq!([3, 4, 5].map(|r| geometry.row_hidden(r)), [false, hidden, false]);
                    s.host().validation_status(at)
                }).unwrap();
                let note = cell(4).review.as_ref().map(|n| n.messages[0].text.clone());
                (note, cell(4).conditional_fill, status)
            };
            let before = read(true, ["13", "29", "17"]);
            if limit.is_some() {
                assert_eq!(before, (None, Some([255, 199, 206]), Some(calc_host::ValidationStatus::Valid)));
            } else {
                assert_eq!(before, (Some("Grove count".into()), None, None));
            }
            if method == "fill" {
                select(&p, (2, 2), (5, 2));
                press("Ctrl+d");
            } else {
                let transfer = |r| {
                    select(&p, (2, 2), (2, 2));
                    press("Ctrl+C");
                    let text = held.borrow().clone().unwrap();
                    assert_eq!(text, "11\r\n");
                    select(&p, (r, 2), (r, 2));
                    if method == "paste" {
                        press("Shift+ArrowDown");
                        assert_eq!(selected(&p), [Area(k(3), k(5))]);
                    }
                    paste(&p, &text);
                };
                transfer(3);
                if method == "separate" { transfer(5); }
            }
            let counts = ["11", "29", "11"];
            let after = read(true, counts);
            let steps = if method == "separate" { 2 } else { 1 };
            for _ in 0..steps { press("Ctrl+z"); }
            assert_eq!(read(true, ["13", "29", "17"]), before);
            for _ in 0..steps { press("Ctrl+y"); }
            assert_eq!(read(true, counts), after);
            let file = p.host.with_session(SelectionCause::Open, |s| {
                let mut bytes = vec![];
                s.save_copy(&Default::default(), &mut bytes).unwrap();
                bytes
            });
            p.session.open("Birds.xlsx".into(), file);
            p.settle();
            assert_eq!(read(true, counts), after);
            filter(true);
            assert_eq!(read(false, counts), after);
            let refused = if limit.is_some() {
                enter(&p, 4, 2, "47");
                let refused = match p.session.last_refusal() {
                    Some(Refusal::Validation { .. }) => true,
                    None => false,
                    other => panic!("Unexpected reply: {other:?}"),
                };
                read(false, ["11", if refused { "29" } else { "47" }, "11"]);
                Some(refused)
            } else { None };
            println!("{method} source limit {limit:?}: B4 {before:?} -> {after:?}, refused 47: {refused:?}");
            if before != after || refused == Some(false) { differences.push((method, limit)); }
        }
    }
    assert!(differences.is_empty(), "A skipped row changed: {differences:?}");
}

/// docs/reviews/codex, pending-copy.md.
#[test]
fn pending_copy() {
    use calc_skin::{CalculationMode, Change, Interest, IterationChoice, ModelChange,
        Operation, Provenance, SelectionCause, WorkbookPort, query::{Cells, Query}};

    let mut differences = Vec::new();
    // An ordinary paste of cells with a gap between them brings their values, Paste Formulas the formulas
    // (Excel 16.0.20729.20116, set 35).
    for (middle, pairs, iteration, formulas) in [
        (29, 1, false), (53, 1, false), (47, 1, false), (47, 2, false),
        (29, 1, true), (53, 1, true), (47, 1, true),
    ].into_iter().flat_map(|(middle, pairs, iteration)| [true, false].map(|formulas| (middle, pairs, iteration, formulas))) {
        let p = Page::open();
        let held = clipboard(&p);
        let press = |key| {
            assert!(p.press(key, Focus::Stage));
            p.settle();
        };
        if iteration {
            let choice = IterationChoice {
                enabled: true, max_iterations: 100, max_change_bits: 0.001f64.to_bits(),
            };
            dna_kit::changes::submit(p.session, "Iteration",
                vec![Change::Model(ModelChange::Iteration(choice))], || {}).unwrap();
            p.settle();
        }
        enter(&p, 1, 1, "=11");
        enter(&p, 1, 2, &format!("={middle}"));
        enter(&p, 1, 3, if iteration { "=IF(C1=0,47,C1)" } else { "=47" });
        select(&p, (1, 2), (1, 2));
        press("Ctrl+0");
        if !iteration {
            p.port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
            p.settle();
        }
        select(&p, (1, 1), (1, 3));
        press("Alt+;");
        assert_eq!(selected(&p), [1, 3].map(|c| Area(p.at(1, c), p.at(1, c))));
        press("Ctrl+C");
        let text = held.borrow_mut().take().unwrap();
        assert_eq!(text, "11\t47\r\n");
        let last = 4 + 2 * pairs;
        select(&p, (4, 5), (4, last));
        if formulas {
            p.session.command("classic.paste-formulas").unwrap();
            p.settle();
        } else {
            paste(&p, &text);
        }

        let read = |row, calculated| {
            let q = Cells { interest: Interest::Area(Area(p.at(row, 5), p.at(row, last))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            (5..=last).map(|col| {
                let cell = cells.iter().find(|x| x.at == p.at(row, col)).unwrap();
                if row == 4 && !formulas {
                    assert_eq!(cell.input, if col % 2 == 1 { "11" } else { "47" });
                    assert!(matches!(cell.shown.provenance, Provenance::Literal));
                } else if row == 4 {
                    let second = if iteration { "=IF(F4=0,47,F4)" } else { "=47" };
                    assert_eq!(cell.input, if col % 2 == 1 { "=11" } else { second });
                    if calculated {
                        assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                    }
                } else {
                    assert!(matches!(cell.shown.provenance, Provenance::Literal));
                }
                cell.shown.value.display().parse::<u32>().unwrap()
            }).collect::<Vec<_>>()
        };
        let before = read(4, iteration);
        if !iteration {
            select(&p, (4, 5), (4, last));
            press("Ctrl+C");
            let copied = held.borrow_mut().take().unwrap();
            assert_eq!(copied, before.iter().map(ToString::to_string).collect::<Vec<_>>().join("\t") + "\r\n");
            select(&p, (8, 5), (8, 5));
            p.session.command("classic.paste-values").unwrap();
            p.settle();
        }
        press("F9");
        let after = read(4, true);
        let expected = [11, 47].repeat(pairs as usize);
        if iteration {
            p.port.run(Operation::CalculateFull).unwrap();
            p.settle();
            assert_eq!(read(4, true), after);
        } else {
            assert_eq!(after, expected);
        }
        let bytes = p.host.with_session(SelectionCause::Open, |book| {
            assert_eq!(book.calc_mode() == calc_host::CalcMode::Automatic, iteration);
            let mut bytes = Vec::new();
            book.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        p.session.open("Birds.xlsx".into(), bytes);
        p.settle();
        let saved = read(if iteration { 4 } else { 8 }, false);
        println!("Iteration {iteration}, skipped {middle}: before {before:?}, F9 {after:?}, reopened {saved:?}");
        if before != expected || after != expected || saved != expected {
            differences.push((iteration, formulas, middle, pairs, before, saved));
        }
    }
    assert!(differences.is_empty(), "A skipped column supplied a result: {differences:?}");
}

/// The review's filter-line.md.
#[test]
fn fill_right_leaves_the_sparklines_of_filtered_rows() {
    use calc_skin::{Change, Interest, ModelChange, Provenance, SelectionCause, SparklineKind,
        WorkbookPort, query::{Cells, Query}};

    let mut differences = vec![];
    for source in [false, true] {
        for separate in [true, false] {
            let p = Page::open();
            let k = |r, c| p.at(r, c);
            let change = |op| {
                dna_kit::changes::submit(p.session, "Bird survey", vec![Change::Model(op)], || {}).unwrap();
                p.settle();
            };
            let press = |key| {
                assert!(p.press(key, Focus::Stage));
                p.settle();
                assert!(p.session.last_refusal().is_none(), "{key}: {:?}", p.session.last_refusal());
            };
            for (row, values) in [(1, ["Site", "Before", "After"]), (2, ["Lake", "11", "11"]),
                (3, ["Hill", "22", "22"]), (4, ["Lake", "13", "13"])] {
                for (i, v) in values.into_iter().enumerate() { enter(&p, row, 1 + i as u32, v); }
            }
            enter(&p, 1, 4, "=SUM(C2:C4)");
            for c in [5, 6, 7, 8, 10, 11, 12] {
                enter(&p, 9, c, if c == 8 || c == 12 { "47" } else { "29" });
            }
            let insert = |c, first| change(ModelChange::InsertSparklines {
                data: Area(k(9, first), k(9, first + 2)), cells: Area(k(3, c), k(3, c)), kind: SparklineKind::Line,
            });
            if source { insert(2, 5); }
            insert(3, 10);
            change(ModelChange::ToggleAutoFilter { selected: Area(k(1, 1), k(4, 3)) });
            let filter = |clear| change(ModelChange::SetColumnFilter {
                at: k(1, 1), values: if clear { vec![] } else { vec!["Lake".into()] }, blank: false, clear,
            });
            filter(false);
            let read = |hidden| {
                p.host.read_session(|s| {
                    let geometry = s.host().sheet_geometry(k(3, 3).cell().unwrap().sheet()).unwrap();
                    assert_eq!([2, 3, 4].map(|r| geometry.row_hidden(r)), [false, hidden, false]);
                }).unwrap();
                let q = Cells { interest: Interest::Area(Area(k(1, 1), k(4, 4))) };
                let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                let at = |r, c| cells.iter().find(|x| x.at == k(r, c)).unwrap();
                for c in [2, 3] {
                    assert_eq!([2, 3, 4].map(|r| at(r, c).shown.value.display().to_string()), ["11", "22", "13"]);
                }
                assert!(matches!(at(1, 4).shown.provenance, Provenance::Calculated { .. }));
                assert_eq!(at(1, 4).shown.value.display(), "46");
                at(3, 3).mark.as_ref().and_then(|m| m.sparkline.as_ref()).map(|s| s.values.clone())
            };
            let reopen = || {
                let mut file = vec![];
                p.host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut file).unwrap());
                p.session.open("Birds.xlsx".into(), file);
                p.settle();
            };
            let before = read(true);
            assert_eq!(before, Some(vec![Some(29.), Some(29.), Some(47.)]));
            if separate {
                for r in [2, 4] {
                    select(&p, (r, 2), (r, 3));
                    press("Ctrl+r");
                }
            } else {
                select(&p, (2, 2), (2, 2));
                press("Shift+ArrowRight");
                press("Shift+ArrowDown");
                assert_eq!(selected(&p), [Area(k(2, 2), k(4, 3))]);
                let revision = p.session.stamp().unwrap().model;
                press("Ctrl+r");
                if revision != p.session.stamp().unwrap().model {
                    let after = read(true);
                    press("Ctrl+z");
                    assert_eq!(read(true), before);
                    press("Ctrl+y");
                    assert_eq!(read(true), after);
                }
            }
            let after = read(true);
            reopen();
            assert_eq!(read(true), after);
            filter(true);
            assert_eq!(read(false), after);
            enter(&p, 9, 12, "11");
            let final_line = read(false);
            reopen();
            assert_eq!(read(false), final_line);
            println!("B3 line: {source}, separate: {separate}. C3: {after:?}, after L9 changes: {final_line:?}");
            if after != before || final_line != Some(vec![Some(29.), Some(29.), Some(11.)]) {
                differences.push((source, separate));
            }
        }
    }
    assert!(differences.is_empty(), "Fill Right changed the skipped chart: {differences:?}");
}

/// The review's link-copies.md, as Excel does it.
#[test]
fn one_paste_makes_one_link() {
    use calc_skin::{Change, HyperlinkTarget, Interest, ModelChange, SelectionCause,
        WorkbookPort, query::{Cells, Query}};
    let linked = || {
        let p = Page::open();
        enter(&p, 1, 1, "11");
        enter(&p, 1, 4, "Lake notes");
        let link = ModelChange::SetCellHyperlink {
            at: p.at(1, 1), target: HyperlinkTarget::Internal("D1".into()), display: None, tooltip: None,
        };
        dna_kit::changes::submit(p.session, "Lake", vec![Change::Model(link)], || {}).unwrap();
        p.settle();
        p
    };
    let reopen = |p: &Page| {
        let mut bytes = Vec::new();
        p.host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
        p.session.open("Birds.xlsx".into(), bytes);
        p.settle();
    };
    let both = [1, 2].map(|_| Some(HyperlinkTarget::Internal("Sheet1!D1".into())));
    let mut seen = Vec::new();
    for split in [true, false] {
        let p = linked();
        let held = clipboard(&p);
        enter(&p, 1, 3, "=SUM(B1:B2)");
        let copy = |first, last| {
            select(&p, (1, 1), (1, 1));
            assert!(p.press("Ctrl+C", Focus::Stage));
            p.settle();
            let text = held.borrow().clone().unwrap();
            assert_eq!(text, "11\r\n");
            select(&p, (first, 2), (last, 2));
            let revision = p.session.stamp().unwrap().model.0;
            paste(&p, &text);
            assert_eq!(p.session.stamp().unwrap().model.0, revision + 1, "{:?}", p.session.last_refusal());
        };
        let read = || {
            let q = Cells { interest: Interest::Area(Area(p.at(1, 2), p.at(2, 3))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            let cell = |r, c| cells.iter().find(|x| x.at == p.at(r, c)).unwrap();
            assert_eq!(cell(1, 3).shown.value.display(), "22");
            [1, 2].map(|r| {
                let c = cell(r, 2);
                assert_eq!(c.shown.value.display(), "11");
                c.hyperlink.as_ref().map(|h| h.target.clone())
            })
        };
        if split { copy(1, 1); copy(2, 2); } else { copy(1, 2); }
        assert_eq!(read(), both);
        reopen(&p);
        assert_eq!(read(), both);
        copy(1, 1);
        let links = read();
        assert!(p.press("Ctrl+z", Focus::Stage));
        p.settle();
        assert_eq!(read(), both);
        assert!(p.press("Ctrl+y", Focus::Stage));
        p.settle();
        assert_eq!(read(), links);
        reopen(&p);
        assert_eq!(read(), links);
        println!("Separate first copies: {split}. After repeating just B1, links: {links:?}");
        seen.push(links);
    }
    // The second fill writes C1 only. B1 is its source.
    for split in [true, false] {
        let p = linked();
        let fill = |left, right| {
            select(&p, (1, left), (1, right));
            assert!(p.press("Ctrl+r", Focus::Stage));
            p.settle();
            assert!(p.session.last_refusal().is_none());
        };
        let read = || {
            let q = Cells { interest: Interest::Area(Area(p.at(1, 1), p.at(1, 3))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            let links = [1, 2, 3].map(|col| {
                let c = cells.iter().find(|x| x.at == p.at(1, col)).unwrap();
                assert_eq!(c.shown.value.display(), "11");
                c.hyperlink.as_ref().map(|h| h.target.clone())
            });
            let [a, b, c] = links;
            assert_eq!(a, Some(HyperlinkTarget::Internal("Sheet1!D1".into())));
            [b, c]
        };
        if split { fill(1, 2); fill(2, 3); } else { fill(1, 3); }
        assert_eq!(read(), both);
        fill(2, 3);
        let links = read();
        reopen(&p);
        assert_eq!(read(), links);
        println!("Separate first fills: {split}. After filling C1 from B1, links: {links:?}");
        seen.push(links);
    }
    // One paste over several cells makes one link, and that is gone when a part of it is pasted over (Excel 16.0.20729,
    // set 37). Links from separate pastes go alone.
    let [one, _] = both.clone();
    assert_eq!(seen, vec![both.clone(), [one, None], both, [None, None]]);
}
