//! Durable recovery against the real workbook service: a session ends without warning, and the
//! next one restores what it had committed and holds what it had not.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::grid::Area;
use calc_skin::query::Query;
use calc_skin::{SourceRef, WorkbookPort, query};
use dna_kit::dialog::{self, Value};
use dna_kit::recovery;
use dna_skin_runtime::journal::{JournalStore, MemoryStore, Recovery, Slot};
use std::rc::Rc;

mod page;
use page::Page;

fn started(store: &Rc<MemoryStore>) -> Page {
    let page = Page::open();
    recovery::attach(page.session, store.clone());
    page.settle();
    page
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

/// What A2, A3 and A5 of every open workbook show, sorted.
fn contents(page: &Page) -> Vec<[String; 3]> {
    let books = query::OpenWorkbooksOf::decode(
        page.port.ask(query::OpenWorkbooksOf {}.request(), page::BUDGET).unwrap(),
    ).unwrap().body.workbooks;
    let mut contents = Vec::new();
    for book in books {
        page.session.operate(calc_skin::Operation::SwitchWorkbook { to: book.workbook }, None);
        page.settle();
        contents.push([2, 3, 5].map(|row| page.shown(page.at(row, 1))));
    }
    contents.sort();
    contents
}

/// The workbook as a file, which is how two sessions are compared exactly.
fn saved(page: &Page) -> Vec<u8> {
    let mut bytes = Vec::new();
    page.host.with_session(calc_skin::SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    bytes
}

fn history(page: &Page) -> (Vec<String>, Vec<String>) {
    let answer = query::History::decode(page.port.ask(query::History.request(), page::BUDGET).unwrap()).unwrap().body;
    (
        answer.undo.into_iter().map(|entry| entry.label).collect(),
        answer.redo.into_iter().map(|entry| entry.label).collect(),
    )
}

/// A session's work: entries, a dialog commit, a copy and paste, an undo, and one draft.
fn work(page: &Page) {
    let session = page.session;
    enter(page, 2, 2, "1234.5");
    enter(page, 3, 2, "=B2*2");
    select(page, (2, 2), (3, 2));
    session.command(dna_kit::dialogs::format_cells::OPEN).unwrap();
    page.settle();
    dialog::poll(session);
    dialog::change(session, "number.category", Value::Choice(Some("Number".into())));
    dialog::show(session, "font");
    dialog::change(session, "font.style", Value::Text("Bold".into()));
    dialog::accept(session).unwrap();
    page.settle();
    select(page, (3, 2), (3, 2));
    session.command("classic.copy-cells").unwrap();
    page.settle();
    select(page, (5, 4), (5, 4));
    session.command("classic.paste-values").unwrap();
    page.settle();
    enter(page, 6, 1, "gone");
    session.command("edit.undo").unwrap();
    page.settle();
    // Typed and never committed.
    let draft = page.at(8, 3);
    session.select_cell(draft);
    page.settle();
    session.begin_edit(draft, Some("=SUM(B2:".into()));
    page.settle();
}

/// Native-only: links the workbook service to replay a journal over the shell's packet carrier.
#[test]
fn a_new_session_restores_the_committed_steps_exactly_and_holds_the_draft() {
    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    assert_eq!(recovery::offer(first.session), None);
    work(&first);
    let (before, stamp, past) = (saved(&first), first.session.stamp().unwrap(), history(&first));
    assert_eq!(first.shown(first.at(5, 4)), "2469");
    assert_eq!(first.shown(first.at(6, 1)), "");
    // The tab is gone: nothing is saved, nothing is said to the session.
    drop(first);

    let second = started(&store);
    let session = second.session;
    assert_eq!(
        recovery::offer(session).as_deref(),
        Some("Unsaved edits recovered (6 committed changes, 1 held draft)")
    );
    let lines = dna_shell::workbook::probe(session)["recovery"]["lines"].clone();
    assert_eq!(lines[0], "Enter 1234.5 at B2");
    assert_eq!(lines[2], "Format Cells");
    assert_eq!(lines.as_array().unwrap().last().unwrap(), "Draft at C8: =SUM(B2:");
    assert_eq!(second.shown(second.at(2, 2)), "", "nothing is applied before Restore");

    session.command(recovery::RESTORE).unwrap();
    second.settle();
    let probe = dna_shell::workbook::probe(session);
    assert_eq!(probe["recovery"]["outcome"], "Restored 6 committed changes and 1 held draft.");
    assert!(probe["recovery"]["offer"].is_null());
    assert_eq!(saved(&second), before, "the restored workbook is the one that was lost, byte for byte");
    let restored = session.stamp().unwrap();
    assert_eq!((restored.model, restored.view), (stamp.model, stamp.view));
    assert_eq!(history(&second), past, "Undo and Redo hold the same steps");
    assert_eq!(second.shown(second.at(5, 4)), "2469");
    // The draft is held, not applied.
    assert_eq!(session.held_edits(), 1);
    assert_eq!(session.held_edit(second.at(8, 3)).map(|draft| draft.text), Some("=SUM(B2:".into()));
    assert_eq!(second.shown(second.at(8, 3)), "");
    // Redo still redoes the entry that was undone before the exit.
    session.command("edit.redo").unwrap();
    second.settle();
    assert_eq!(second.shown(second.at(6, 1)), "gone");
    // New work continues the same journal: a third session recovers both.
    enter(&second, 9, 1, "after");
    let again = saved(&second);
    drop(second);
    let third = started(&store);
    assert_eq!(
        recovery::offer(third.session).as_deref(),
        Some("Unsaved edits recovered (8 committed changes, 1 held draft)")
    );
    third.session.command(recovery::RESTORE).unwrap();
    third.settle();
    assert_eq!(saved(&third), again);
    assert_eq!(third.shown(third.at(9, 1)), "after");
    // Discard forgets a journal for good.
    drop(third);
    let fourth = started(&store);
    fourth.session.command(recovery::DISCARD).unwrap();
    assert_eq!(recovery::offer(fourth.session), None);
    drop(fourth);
    assert_eq!(recovery::offer(started(&store).session), None);
}

/// Native-only: exercises the recovery journal and Classic's F2 through the workbook carrier.
#[test]
fn classic_can_resume_a_recovered_line_break_and_commit_its_wrap() {
    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    first.session.begin_edit(first.at(1, 1), Some("North".into()));
    assert!(first.press("Alt+Enter", dna_kit::Focus::Editor));
    first.session.edit_text("North\nSouth".into());
    drop(first);

    let second = started(&store);
    let session = second.session;
    let at = second.at(1, 1);
    session.command(recovery::RESTORE).unwrap();
    second.settle();
    assert_eq!(session.held_edits(), 1);
    assert_eq!(second.shown(at), "");
    assert_eq!(session.stamp().unwrap().model.0, 0);
    assert!(second.press("F2", dna_kit::Focus::Stage));
    assert_eq!(session.edit().unwrap().text, "North\nSouth");
    assert_eq!(session.held_edits(), 0);
    assert_eq!(session.stamp().unwrap().model.0, 0);
    assert!(second.press("Enter", dna_kit::Focus::Editor));
    assert_eq!(second.shown(at), "North\nSouth");
    assert_eq!(session.stamp().unwrap().model.0, 1);
    let query = query::CellFormatFor { areas: vec![Area(at, at)], active: at };
    let answer = second.port.ask(query.request(), page::BUDGET).unwrap();
    let facts = query::CellFormatFor::decode(answer).unwrap().body;
    assert_eq!(facts.common.wrap, Some(true));
}

/// Native-only: links the workbook service to replay a journal over the shell's packet carrier.
#[test]
fn a_workbook_file_is_reopened_from_the_kept_bytes_before_its_steps_replay() {
    let store = Rc::new(MemoryStore::default());
    // A file with content of its own: a first session's saved work.
    let author = Page::open();
    enter(&author, 1, 1, "40");
    enter(&author, 1, 2, "=A1+2");
    let file = saved(&author);
    drop(author);

    let first = started(&store);
    first.session.open("Budget.xlsx".into(), file.clone());
    first.settle();
    assert_eq!(first.shown(first.at(1, 2)), "42");
    enter(&first, 1, 1, "50");
    enter(&first, 2, 1, "note");
    let before = saved(&first);
    assert_eq!(store.bases().len(), 1);
    drop(first);

    let second = started(&store);
    assert_eq!(second.shown(second.at(1, 2)), "", "the session starts on a blank workbook");
    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    assert_eq!(
        dna_shell::workbook::probe(second.session)["recovery"]["outcome"],
        "Restored 2 committed changes and 0 held drafts."
    );
    assert_eq!(second.shown(second.at(1, 2)), "52");
    assert_eq!(second.shown(second.at(2, 1)), "note");
    assert_eq!(saved(&second), before);
    assert_eq!(second.session.summary().map(|book| book.name), Some("Budget.xlsx".into()));
}

/// Native-only: the program keeps a copy of what macros changed. No step of the journal makes those changes.
#[test]
fn dc_o1yy3__what_a_macro_changed_comes_back_from_the_kept_copy() {
    let store = Rc::new(MemoryStore::default());
    let author = Page::open();
    enter(&author, 1, 1, "40");
    let file = saved(&author);
    drop(author);

    let first = started(&store);
    first.session.open("Budget.xlsx".into(), file);
    first.settle();
    enter(&first, 1, 2, "typed");
    assert_eq!(first.host.unjournaled(), None, "the journal has it");
    first.host.with_session(calc_skin::SelectionCause::History, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 2, 1).unwrap();
        let input = calc_host::interpret_entry("by a macro").unwrap().unwrap();
        session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Set { at, input }] });
    });
    assert!(first.host.unjournaled().is_some());
    let (name, at, bytes) = first.host.copy_for_recovery().unwrap();
    recovery::kept(first.session, &name, &bytes, at);
    assert_eq!(first.host.unjournaled(), None);
    assert_eq!(store.bases().len(), 1, "the file as it was opened is not needed any more");

    let offered = |edits: &str| Some(format!("Unsaved edits recovered in Budget.xlsx (a copy with the changes until then, {edits}, 0 held drafts)"));
    let lost = Recovery::read(&store.text(Slot::Current).unwrap()).unwrap();
    assert_eq!(Some(lost.summary()), offered("0 committed changes"));
    first.settle();
    enter(&first, 3, 1, "typed after it");
    drop(first);

    let second = started(&store);
    assert_eq!(recovery::offer(second.session), offered("1 committed change"));
    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    assert_eq!(
        dna_shell::workbook::probe(second.session)["recovery"]["outcome"],
        "Restored 1 kept copy, 1 committed change and 0 held drafts."
    );
    assert_eq!(second.shown(second.at(1, 2)), "typed");
    assert_eq!(second.shown(second.at(2, 1)), "by a macro");
    assert_eq!(second.shown(second.at(3, 1)), "typed after it");
    drop(second);
    assert_eq!(recovery::offer(started(&store).session), offered("1 committed change"), "until it is saved");
}

/// Native-only: links the workbook service to replay a journal over the shell's packet carrier.
#[test]
fn a_session_with_work_of_its_own_or_a_stopped_engine_restarts_and_then_restores() {
    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    enter(&first, 1, 1, "kept");
    let before = saved(&first);
    drop(first);

    // The next session works before deciding: Restore starts the page again.
    let second = started(&store);
    enter(&second, 4, 4, "newer");
    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    assert_eq!(second.shown(second.at(1, 1)), "", "this session is left as it is");
    drop(second);
    let third = started(&store);
    recovery::poll(third.session);
    third.settle();
    assert_eq!(third.shown(third.at(1, 1)), "kept");
    assert_eq!(third.shown(third.at(4, 4)), "", "the restart restores the older work alone");
    assert_eq!(saved(&third), before);

    // The workbook service stops under a live page: the page offers what it had committed.
    enter(&third, 2, 1, "more");
    let with_more = saved(&third);
    recovery::engine_stopped(third.session);
    assert_eq!(
        recovery::offer(third.session).as_deref(),
        Some("The workbook engine stopped. Unsaved edits recovered (2 committed changes, 0 held drafts)")
    );
    third.session.command(recovery::RESTORE).unwrap();
    drop(third);
    let fourth = started(&store);
    recovery::poll(fourth.session);
    fourth.settle();
    assert_eq!(fourth.shown(fourth.at(2, 1)), "more");
    assert_eq!(saved(&fourth), with_more);
}

/// Native-only: links the workbook service to replay a journal over the shell's packet carrier.
#[test]
fn a_replay_that_cannot_continue_stops_and_says_how_far_it_got() {
    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    enter(&first, 1, 1, "one");
    enter(&first, 2, 1, "two");
    enter(&first, 3, 1, "three");
    let first_sheet = first.sheet;
    drop(first);
    // The journal's second step is made to enter into a worksheet the workbook does not have.
    let sheet = first_sheet;
    let text = store.text(Slot::Current).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let step = lines.iter().position(|line| line.contains("\"Entry\"") && line.contains("\"two\"")).unwrap();
    let entered = format!("\"Enter\":{{\"at\":[{},{},2,1]", sheet.0, sheet.1);
    assert!(lines[step].contains(&entered), "{}", lines[step]);
    lines[step] = lines[step].replace(&entered, "\"Enter\":{\"at\":[77,1,2,1]");
    assert!(Recovery::read(&lines.join("\n")).is_some());
    store.set_text(Slot::Current, Some(&format!("{}\n", lines.join("\n")))).unwrap();

    let second = started(&store);
    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    let outcome = dna_shell::workbook::probe(second.session)["recovery"]["outcome"].as_str().unwrap().to_owned();
    assert!(outcome.starts_with("Restored 1 of 3 recorded steps, then stopped:"), "{outcome}");
    assert_eq!(second.shown(second.at(1, 1)), "one");
    assert_eq!(second.shown(second.at(2, 1)), "");
    assert_eq!(second.shown(second.at(3, 1)), "");
    // What was restored is this session's journal now.
    assert_eq!(Recovery::read(&store.text(Slot::Current).unwrap()).unwrap().books[0].entries.len(), 1);
    assert_eq!(store.text(Slot::Recovered), None);
}

/// Native-only: replays the worksheet's display change through the shell journal.
#[test]
fn classic_recovers_show_formulas_with_the_worksheet() {
    let store = Rc::new(MemoryStore::default());
    let original = started(&store);
    enter(&original, 2, 2, "=1+2");
    let before = original.session.stamp().unwrap();

    assert!(original.press("Ctrl+`", dna_kit::Focus::Stage));
    let after = original.session.stamp().unwrap();
    assert_eq!(after.model, before.model);
    assert_ne!(after.view, before.view);
    let bytes = saved(&original);
    drop(original);

    let restored = started(&store);
    restored.session.command(recovery::RESTORE).unwrap();
    restored.settle();
    assert_eq!(saved(&restored), bytes);
    assert_eq!(restored.shown(restored.at(2, 2)), "3");
    let stamp = restored.session.stamp().unwrap();
    assert_eq!((stamp.model, stamp.view), (after.model, after.view));
}

/// Native-only: reopens a Classic session and replays its journal through the workbook carrier.
#[test]
fn classic_grouped_format_replays_on_both_sheets_without_a_live_group() {
    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    assert!(first.press("Shift+F11", dna_kit::Focus::Stage));
    let new = first.session.summary().unwrap().sheets[0].sheet;
    first.session.select_cell(calc_skin::grid::Key(new.0, new.1, 2, 2));
    first.session.group_worksheets(vec![new, first.sheet]);
    first.settle();
    assert!(first.press("Ctrl+b", dna_kit::Focus::Stage));
    assert_eq!(first.session.stamp().unwrap().model.0, 2);
    let past = history(&first);
    drop(first);

    let restored = started(&store);
    restored.session.command(recovery::RESTORE).unwrap();
    restored.settle();
    assert_eq!(past, history(&restored));
    assert!(restored.session.selection().unwrap().grouped.is_empty());
    let tabs = restored.session.summary().unwrap().sheets;
    assert_eq!(tabs.len(), 2);
    for bold in [true, false] {
        if !bold {
            assert!(restored.press("Ctrl+z", dna_kit::Focus::Stage));
        }
        for tab in &tabs {
            let at = calc_skin::grid::Key(tab.sheet.0, tab.sheet.1, 2, 2);
            assert_eq!(page::format_of(&restored, Area(at, at)).common.bold, Some(bold));
        }
    }
}

/// Native-only: replays a grouped clipboard capture against a fresh workbook service.
#[test]
fn classic_grouped_copy_replays_the_two_sources_without_a_live_group() {
    use calc_skin::grid::Key;
    use dna_kit::Focus;

    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    enter(&first, 1, 1, "=B1+7");
    assert!(first.press("Shift+F11", Focus::Stage));
    let new = first.session.summary().unwrap().sheets[0].sheet;
    let source = Key(new.0, new.1, 1, 1);
    first.session.select_cell(source);
    first.settle();
    first.session.begin_edit(source, Some("=B1+9".into()));
    first.session.commit_edit();
    first.settle();
    first.session.select_cell(source);
    first.session.group_worksheets(vec![new, first.sheet]);
    first.settle();
    assert!(first.press("Ctrl+C", Focus::Stage));
    first.session.select_cell(Key(new.0, new.1, 3, 3));
    first.settle();
    assert!(first.press("Ctrl+V", Focus::Stage));
    assert_eq!(first.session.stamp().unwrap().model.0, 4);
    let past = history(&first);
    drop(first);

    let restored = started(&store);
    restored.session.command(recovery::RESTORE).unwrap();
    restored.settle();
    assert_eq!(past, history(&restored));
    assert!(restored.session.selection().unwrap().grouped.is_empty());
    let tabs = restored.session.summary().unwrap().sheets;
    assert_eq!(tabs.len(), 2);
    for (tab, value) in tabs.iter().zip(["9", "7"]) {
        assert_eq!(restored.shown(Key(tab.sheet.0, tab.sheet.1, 3, 3)), value);
    }
    assert!(restored.press("Ctrl+z", Focus::Stage));
    for tab in tabs {
        assert_eq!(restored.shown(Key(tab.sheet.0, tab.sheet.1, 3, 3)), "");
    }
}

/// Native-only: replays the journal of several open workbooks through the shell's packet carrier.
#[test]
#[allow(non_snake_case)]
fn dc_o1yy3__every_open_workbook_that_changed_comes_back() {
    let store = Rc::new(MemoryStore::default());
    let following = || {
        let page = Page::following();
        recovery::attach(page.session, store.clone());
        page.settle();
        page
    };
    let books = |page: &Page| {
        let answer = page.port.ask(query::OpenWorkbooksOf {}.request(), page::BUDGET).unwrap();
        query::OpenWorkbooksOf::decode(answer).unwrap().body.workbooks
    };
    let show = |page: &Page, name: &str| {
        let to = books(page).into_iter().find(|book| book.name == name).unwrap().workbook;
        page.session.operate(calc_skin::Operation::SwitchWorkbook { to }, None);
        page.settle();
    };
    let open = |page: &Page, name: &str| {
        page.session.open(name.into(), calc_host::blank_package());
        page.settle();
    };
    let name = |page: &Page| page.session.summary().unwrap().name;
    let first = following();
    enter(&first, 1, 1, "blank");
    open(&first, "Sales.xlsx");
    enter(&first, 1, 1, "sales");
    let draft = first.at(3, 3);
    first.session.select_cell(draft);
    first.settle();
    first.session.begin_edit(draft, Some("=SUM(".into()));
    first.settle();
    // A macro or an add-in goes to another workbook while the person types.
    let blank = first.host.other_files()[0].0;
    first.host.runtime().switch_workbook(blank);
    first.settle();
    assert_eq!((name(&first).as_str(), first.session.held_edits()), ("Book1", 0));
    open(&first, "Gone.xlsx");
    enter(&first, 1, 1, "gone");
    let workbook = first.session.stamp().unwrap().workbook;
    first.session.operate(calc_skin::Operation::CloseWorkbook { workbook }, None);
    first.settle();
    assert_eq!(name(&first), "Book1");
    show(&first, "Sales.xlsx");
    assert_eq!(first.session.held_edits(), 1, "what was typed waited while another workbook was on show");
    open(&first, "Untouched.xlsx");
    show(&first, "Book1");
    enter(&first, 2, 1, "again");
    drop(first);

    let second = following();
    let session = second.session;
    let offered = "Unsaved edits recovered in 2 workbooks (3 committed changes, 1 held draft)";
    assert_eq!(recovery::offer(session).as_deref(), Some(offered));
    session.command(recovery::RESTORE).unwrap();
    second.settle();
    let probe = dna_shell::workbook::probe(session);
    assert_eq!(probe["recovery"]["outcome"], "Restored 3 committed changes and 1 held draft.");
    let mut names: Vec<_> = books(&second).into_iter().map(|book| book.name).collect();
    names.sort();
    assert_eq!(names, ["Book1", "Sales.xlsx"]);
    assert_eq!(name(&second), "Book1", "the one that was worked on last");
    assert_eq!((second.shown(second.at(1, 1)), second.shown(second.at(2, 1))), ("blank".into(), "again".into()));
    show(&second, "Sales.xlsx");
    assert_eq!(second.shown(second.at(1, 1)), "sales");
    assert_eq!(session.held_edit(second.at(3, 3)).map(|draft| draft.text), Some("=SUM(".into()));
    // New work goes on in the same journal.
    enter(&second, 4, 1, "more");
    drop(second);
    let third = following();
    let offered = "Unsaved edits recovered in 2 workbooks (4 committed changes, 1 held draft)";
    assert_eq!(recovery::offer(third.session).as_deref(), Some(offered));
}

/// Native-only: two windows on the real workbook service. Two DNA Calcs, or a file that was opened again after a crash, can
/// have a workbook of the same name.
#[test]
#[allow(non_snake_case)]
fn dc_iqu0m__steps_never_go_to_an_empty_workbook_when_their_file_is_open_in_another_window() {
    let store = Rc::new(MemoryStore::default());
    let author = Page::open();
    enter(&author, 1, 1, "40");
    let file = saved(&author);
    drop(author);
    let lost = started(&store);
    lost.session.open("Sales.xlsx".into(), file.clone());
    lost.settle();
    enter(&lost, 2, 1, "mine");
    drop(lost);

    let on = |host| Page::on(host, |_| {}, dna_kit::arrange::Startup::default());
    let blank = std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package()));
    let blank = calc_host::HostSession::open(blank, &calc_host::OpenPolicy::default(), calc_host::HostOptions::default());
    let host = calc_skin_host::SkinHost::new(blank.unwrap());
    host.keep_to_own_window(&Default::default());
    let first = on(host);
    first.settle();
    first.session.open("Sales.xlsx".into(), file);
    first.settle();
    let empty = first.host.make_empty_beside().unwrap();
    let second = on(first.host.beside(empty).unwrap());
    recovery::attach(second.session, store);
    second.settle();

    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    let outcome = || dna_shell::workbook::probe(second.session)["recovery"]["outcome"].as_str().unwrap().to_owned();
    assert_eq!(
        outcome(),
        "Restored 0 of 1 recorded steps, then stopped: another workbook with the name Sales.xlsx is open. Close it, then choose Restore again"
    );
    assert_eq!((second.shown(second.at(2, 1)), first.shown(first.at(2, 1))), (String::new(), String::new()));
    assert!(recovery::offer(second.session).is_some(), "the changes are still offered");

    first.host.close_with_window().unwrap();
    drop(first);
    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    assert_eq!(outcome(), "Restored 1 committed change and 0 held drafts.");
    assert_eq!((second.shown(second.at(1, 1)), second.shown(second.at(2, 1))), ("40".into(), "mine".into()));
    assert_eq!(recovery::offer(second.session), None);
}

/// Native-only: the copy of one workbook cannot be read the first time (docs/reviews/codex, recovery-retry.md).
#[test]
fn what_a_first_restore_brought_back_comes_back_with_the_rest() {
    for blocked in [false, true] {
        let store = Rc::new(MemoryStore::default());
        let start = || {
            let page = Page::following();
            recovery::attach(page.session, store.clone());
            page.settle();
            page
        };
        let journal = |slot| store.text(slot).and_then(|text| Recovery::read(&text));
        let file = calc_host::blank_package();
        let lost = start();
        enter(&lost, 2, 1, "first");
        lost.session.open("Sales.xlsx".into(), file.clone());
        lost.settle();
        enter(&lost, 3, 1, "second");
        assert_eq!(journal(Slot::Current).unwrap().books.len(), 2);
        drop(lost);

        let page = start();
        assert_eq!(journal(Slot::Recovered).unwrap().books.len(), 2);
        let restore = || {
            page.session.command(recovery::RESTORE).unwrap();
            page.settle();
        };
        if blocked {
            // Simulate one unavailable read of the file copy. Neither journal is changed by the test.
            let key = store.bases().pop().unwrap();
            store.drop_base(&key);
            restore();
            assert_eq!(page.shown(page.at(2, 1)), "first");
            assert_eq!(journal(Slot::Current).unwrap().books[0].name(), "Book1");
            assert_eq!(journal(Slot::Recovered).unwrap().books[0].name(), "Sales.xlsx");
            assert!(recovery::offer(page.session).is_some());
            store.keep_base(&key, &file).unwrap();
        }
        // Work on the workbook that came back, before Restore is chosen again.
        if blocked {
            enter(&page, 5, 1, "newer");
        }
        restore();
        drop(page);

        // Honor the requested reload. In the control, recover the session once more by hand.
        let next = start();
        recovery::poll(next.session);
        next.settle();
        if recovery::offer(next.session).is_some() {
            next.session.command(recovery::RESTORE).unwrap();
            next.settle();
        }
        assert_eq!(contents(&next), [["", "second", ""], ["first", "", if blocked { "newer" } else { "" }]]);
    }
}

/// A Notebook works on a hidden worksheet. Restore never leaves a person there, where no tab tells them.
#[test]
fn restored_work_on_a_hidden_worksheet_is_not_what_grid_opens_at() {
    use calc_skin::{Change, ModelChange, grid::{Key, Sheet}};
    use dna_kit::changes::{on_new_sheet, submit};
    let store = Rc::new(MemoryStore::default());
    let first = started(&store);
    let session = first.session;
    on_new_sheet(session, "Notes", "Add sheet", |_, _| vec![], || {}).unwrap();
    first.settle();
    let notes = leptos::prelude::untrack(|| session.summary().unwrap().sheets).iter().find(|sheet| sheet.name == "Notes").unwrap().sheet;
    submit(session, "Hide", vec![Change::Model(ModelChange::SetSheetHidden { sheet: notes, hidden: true })], || {}).unwrap();
    first.settle();
    let at = Key(notes.0, notes.1, 2, 2);
    session.select_cell(at);
    first.settle();
    session.begin_edit(at, Some("=16*150".into()));
    session.commit_edit();
    first.settle();
    assert_eq!(first.shown(at), "2400");
    drop(first);

    let second = started(&store);
    second.session.command(recovery::RESTORE).unwrap();
    second.settle();
    assert_eq!(second.shown(at), "2400");
    let active = second.session.active().unwrap();
    assert_eq!(Sheet(active.0, active.1), second.sheet);
}

/// A restore brought one of two workbooks back. Whatever ends the session then, a crash or a stopped workbook service, the
/// other one still waits, with its file, and each comes back once.
#[test]
fn a_workbook_that_still_waits_is_kept_when_the_session_ends() {
    for stopped in [false, true] {
        let store = Rc::new(MemoryStore::default());
        let start = || {
            let page = Page::following();
            recovery::attach(page.session, store.clone());
            page.settle();
            page
        };
        let file = calc_host::blank_package();
        let lost = start();
        enter(&lost, 2, 1, "first");
        lost.session.open("Sales.xlsx".into(), file.clone());
        lost.settle();
        enter(&lost, 3, 1, "second");
        drop(lost);

        let page = start();
        let key = store.bases().pop().unwrap();
        store.drop_base(&key);
        page.session.command(recovery::RESTORE).unwrap();
        page.settle();
        assert_eq!(page.shown(page.at(2, 1)), "first");
        store.keep_base(&key, &file).unwrap();
        enter(&page, 5, 1, "newer");
        if stopped {
            recovery::engine_stopped(page.session);
            let _ = page.session.command(recovery::RESTORE);
        }
        drop(page);

        let next = start();
        recovery::poll(next.session);
        next.settle();
        assert_eq!(store.bases(), [key]);
        if recovery::offer(next.session).is_some() {
            next.session.command(recovery::RESTORE).unwrap();
            next.settle();
        }
        assert_eq!(contents(&next), [["", "second", ""], ["first", "", "newer"]], "stopped: {stopped}");
    }
}

