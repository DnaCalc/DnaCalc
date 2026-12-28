//! U2.04 (dc-wunvo): the file commands and the File page, against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use dna_kit::Focus;
use dna_kit::files::{self, Carrier};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;

#[allow(dead_code)]
mod page;
use page::Page;

#[derive(Clone, Default)]
struct Done {
    asked: Rc<RefCell<Vec<String>>>,
    saved: Rc<RefCell<Vec<(String, Vec<u8>)>>>,
}

/// A page whose files go where a browser, or DNA Calc's own window, takes them.
fn start(program: bool) -> (Page, Done) {
    serve(Page::open(), program)
}

fn serve(page: Page, program: bool) -> (Page, Done) {
    let done = Done::default();
    let (asked, chosen, saved) = (done.asked.clone(), done.asked.clone(), done.saved.clone());
    files::serve(page.session, Carrier {
        program: program.then(|| Rc::new(move |name: &str| {
            asked.borrow_mut().push(name.to_owned());
            Ok(())
        }) as Rc<dyn Fn(&str) -> Result<(), String>>),
        read: Rc::new(|_, done| done(Ok(Vec::new()))),
        choose: Rc::new(move || {
            chosen.borrow_mut().push("choose".to_owned());
            Ok(())
        }),
        download: Rc::new(move |name, bytes| {
            saved.borrow_mut().push((name.to_owned(), bytes.to_vec()));
            Ok(())
        }),
    });
    (page, done)
}

fn shown(page: &Page) -> Value {
    dna_shell::workbook::probe(page.session)["file"].clone()
}

fn limit(page: &Page, id: &str) -> Option<String> {
    let shown = shown(page);
    let items = shown["items"].as_array().expect("the File page is open");
    let item = items.iter().find(|item| item["id"] == id).expect("the item is listed");
    item["limit"].as_str().map(str::to_owned)
}

fn name(page: &Page) -> String {
    page.session.summary().unwrap().name
}

fn enter(page: &Page, text: &str) {
    let at = page.at(1, 1);
    page.session.select_cell(at);
    page.settle();
    page.session.begin_edit(at, Some(text.into()));
    page.session.commit_edit();
    page.settle();
}

fn run(page: &Page, command: &'static str) -> bool {
    let ran = page.session.command(command).is_ok();
    page.settle();
    ran
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_wunvo__new_and_close_ask_first_and_cancel_keeps_the_edits() {
    let (page, _) = start(false);
    let session = page.session;
    enter(&page, "42");
    let before = (name(&page), session.stamp());
    for command in [files::NEW, files::CLOSE] {
        assert!(run(&page, command));
        assert_eq!((name(&page), session.stamp()), before, "{command} waits for the answer");
        assert!(run(&page, "file.keep-open"));
        assert!(!run(&page, "file.replace-workbook"), "the question is gone");
        assert_eq!((name(&page), session.stamp(), page.shown(page.at(1, 1))), (before.0.clone(), before.1, "42".into()));
    }
    assert!(run(&page, files::NEW));
    assert!(run(&page, "file.replace-workbook"));
    let first = name(&page);
    assert!(first.starts_with("Book") && first != before.0, "{first}");
    assert!(!session.summary().unwrap().edited);
    // Excel counts on through one run.
    assert!(run(&page, files::CLOSE));
    assert!(run(&page, "file.replace-workbook"));
    assert_ne!(name(&page), first);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_o1yy3__new_and_open_put_a_workbook_beside_the_others_and_close_takes_one_away() {
    let (page, _) = serve(Page::following(), false);
    let session = page.session;
    let (first, value) = (name(&page), || page.shown(page.at(1, 1)));
    enter(&page, "42");
    assert!(run(&page, files::NEW));
    let second = name(&page);
    assert!(second.starts_with("Book") && second != first, "{second}");
    assert_eq!(value(), "", "nothing is asked, and nothing is lost");
    session.open("Sales.xlsx".into(), calc_host::blank_package());
    page.settle();
    assert_eq!(name(&page), "Sales.xlsx");
    enter(&page, "7");

    // Close asks about the changes of the one that closes, and goes back to the one before it.
    assert!(run(&page, files::CLOSE));
    assert_eq!(name(&page), "Sales.xlsx", "it waits for the answer");
    assert!(run(&page, "file.keep-open"));
    assert_eq!((name(&page), value()), ("Sales.xlsx".into(), "7".into()));
    assert!(run(&page, files::CLOSE));
    assert!(run(&page, "file.replace-workbook"));
    assert_eq!(name(&page), second);
    assert!(run(&page, files::CLOSE));
    assert!(run(&page, "file.replace-workbook"));
    assert_eq!((name(&page), value()), (first.clone(), "42".into()));

    // The last one leaves an empty workbook, and a file takes the place of that.
    assert!(run(&page, files::CLOSE));
    assert!(run(&page, "file.replace-workbook"));
    assert_eq!((name(&page) == first, value()), (false, String::new()));
    session.open("Costs.xlsx".into(), calc_host::blank_package());
    page.settle();
    assert_eq!(page.host.other_files().len(), 0);
    // The same file again is read again; with changes it is not.
    session.open("Costs.xlsx".into(), calc_host::blank_package());
    page.settle();
    assert_eq!((name(&page), page.host.other_files().len()), ("Costs.xlsx".into(), 0));
    enter(&page, "3");
    dna_kit::workbook_open::request(session, "Costs.xlsx".into(), calc_host::blank_package());
    page.settle();
    assert_eq!(value(), "3", "it asks before the changes go");
    assert!(run(&page, "file.replace-workbook"));
    assert_eq!((name(&page), value(), page.host.other_files().len()), ("Costs.xlsx".into(), String::new(), 0));
    // One that is not on show is not read again over its changes.
    enter(&page, "4");
    assert!(run(&page, files::NEW));
    dna_kit::workbook_open::request(session, "Costs.xlsx".into(), calc_host::blank_package());
    page.settle();
    assert!(session.notice().contains("already open and has changes"), "{}", session.notice());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_wunvo__a_browser_page_downloads_a_copy_and_says_that_it_cannot_save() {
    let (page, done) = start(false);
    enter(&page, "7");
    assert!(run(&page, files::PAGE));
    assert!(limit(&page, files::SAVE).unwrap().contains("cannot write"));
    assert_eq!(limit(&page, files::PRINT), None);
    assert!(!run(&page, files::SAVE));
    assert!(page.session.notice().contains("Save As downloads a copy"), "{}", page.session.notice());
    assert!(page.press("Ctrl+S", Focus::Stage), "the browser's own Save must not take the key");
    let before = name(&page);
    assert!(run(&page, files::SAVE_AS));
    assert_eq!(shown(&page), Value::Null, "the page closes for the command");
    let (copy, bytes) = done.saved.borrow_mut().pop().unwrap();
    assert!(page.session.notice().contains(&copy), "{}", page.session.notice());
    // The copy did not take the original's place, and the changes still count as unsaved.
    assert_eq!((name(&page), page.session.summary().unwrap().edited), (before, true));
    page.session.open(copy, bytes);
    page.settle();
    assert_eq!(page.session.entry(), "7");
    assert!(page.press("Ctrl+O", Focus::Stage));
    assert_eq!(done.asked.take(), ["choose"]);
}

/// The "Run a macro" panel stands beside the worksheet, so the keys of the workbook's file work from its field. A dialog
/// keeps them, as Excel's do.
#[test]
fn the_files_keys_work_from_a_field_beside_the_worksheet() {
    let (page, done) = start(true);
    enter(&page, "7");
    let saves = || done.asked.take().into_iter().filter(|asked| *asked == files::SAVE).count();
    assert!(page.press("Ctrl+S", Focus::Stage));
    assert_eq!(saves(), 1);
    for focus in [Focus::ActionField, Focus::Field] {
        assert!(page.press("Ctrl+S", focus));
        assert_eq!(saves(), 1, "{focus:?}");
        for text in ["Ctrl+Z", "Ctrl+V", "Ctrl+A", "s", "Enter"] {
            assert!(!page.press(text, focus), "{text} is the field's");
        }
    }
    assert!(!page.press("Ctrl+S", Focus::Dialog));
    assert_eq!(saves(), 0);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_wunvo__in_the_programs_window_the_program_does_the_file_work() {
    let (page, done) = start(true);
    assert!(run(&page, files::PAGE));
    assert_eq!(limit(&page, files::SAVE), None);
    for command in [files::OPEN, files::SAVE, files::SAVE_AS, files::CLOSE] {
        assert!(run(&page, command));
    }
    assert_eq!(done.asked.take(), ["file.open", "file.save", "file.save-as", "window.close"]);
    assert!(done.saved.borrow().is_empty());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_wunvo__alt_f_opens_the_page_and_the_next_letter_runs_an_item() {
    let (page, done) = start(false);
    let session = page.session;
    let tips = |keys: &[&str]| {
        session.toggle_key_tips();
        for key in keys {
            page.press(key, Focus::Stage);
        }
    };
    tips(&["f"]);
    assert_eq!(shown(&page)["section"], "info");
    page.press("o", Focus::Stage);
    assert_eq!((done.asked.take(), shown(&page)), (vec!["choose".to_owned()], Value::Null));
    tips(&["f", "t"]);
    assert_eq!(shown(&page)["section"], "options");
    assert_eq!(shown(&page)["options"][0], "arrange.open");
    files::show(session, None);
    // A draft stays where it is: no file command runs while a cell is edited.
    session.begin_edit(page.at(1, 1), Some("12".into()));
    assert!(!run(&page, files::NEW) && !run(&page, files::CLOSE) && !run(&page, files::PAGE));
    assert_eq!(session.edit().unwrap().text, "12");
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_wunvo__print_shows_the_pages_or_says_that_the_view_cannot() {
    let (page, _) = start(false);
    enter(&page, "1");
    assert!(run(&page, files::PRINT));
    assert!(dna_grid::printing::is_open(page.session));
    dna_grid::printing::cancel(page.session);
    page.session.show(calc_skin::ViewId(dna_view_map::ID.into()));
    page.settle();
    assert!(run(&page, files::PAGE));
    assert!(limit(&page, files::PRINT).unwrap().contains("cannot print"));
    assert!(!run(&page, files::PRINT));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_c6urd__every_view_saves_and_opens_the_file_page() {
    let (page, done) = start(true);
    for view in ["view.classic", "view.notebook", "view.map"] {
        page.session.command(view).unwrap();
        page.settle();
        assert!(page.press("Ctrl+S", Focus::Stage), "Ctrl+S in {view}");
        assert_eq!(done.asked.take(), [files::SAVE], "{view}");
        assert!(run(&page, files::PAGE), "File in {view}: {}", page.session.notice());
        assert_eq!(limit(&page, files::SAVE), None, "{view}");
        assert!(run(&page, files::PAGE));
    }
}

#[test]
fn alt_f11_asks_the_program_for_the_code_editor_and_debugging_is_not_for_a_browser() {
    let (page, done) = start(true);
    assert!(page.press("Alt+F11", dna_kit::Focus::Stage));
    assert_eq!(done.asked.take(), ["macros.edit"]);
    dna_kit::macro_editor::hear(page.session, r#"{"stopped":true}"#).unwrap();
    assert!(leptos::prelude::untrack(|| dna_kit::macro_editor::stopped(page.session)));

    let (page, done) = start(false);
    assert!(!run(&page, dna_kit::macro_editor::DEBUG));
    assert!(done.asked.take().is_empty());
}
