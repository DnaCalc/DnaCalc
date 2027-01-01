//! What the reviewer of docs/reviews/codex found wrong on the Board (board-header.md, board-month.md, board-filter.md),
//! through the Board's own reader and edits against the real workbook service. Native-only: they drive the workbook service.

use crate::{edits, model, page::Page, reading, sources::Asked, state::{Named, Setting, State}};
use any_spawner::Executor;
use calc_skin::{Change, ModelChange, NameChange, NameScope, grid::Key};
use calc_host::{FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use dna_kit::{Focus, Live, changes::{enter, on_new_sheet, submit}};
use leptos::prelude::*;

/// A blank workbook in a region: the Board's formulas write dates and numbers as text.
fn open() -> Page {
    let options = HostOptions { locale: FormatProfile::for_culture("en-US"), ..Default::default() };
    Page::from_workbook(HostSession::open(std::sync::Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), options).unwrap())
}

fn read(page: &Page, view: reading::Reading) -> reading::Drawn {
    // The view's own tasks and the packets of the workbook take turns.
    for _ in 0..20 {
        Executor::poll_local();
        let _ = view.drawn.get_untracked();
        page.settle();
    }
    assert_eq!(view.refused.get_untracked(), None);
    view.drawn.get_untracked().unwrap()
}

fn fill<const N: usize>(page: &Page, first: Key, rows: &[[&str; N]]) {
    let at = |row, column| Key(first.0, first.1, first.2 + row as u32, first.3 + column as u32);
    let changes = rows.iter().enumerate()
        .flat_map(|(row, cells)| cells.iter().enumerate().map(move |(column, text)| enter(at(row, column), *text))).collect();
    submit(page.session, "Fill", changes, || {}).unwrap();
    page.settle();
}

#[test]
fn a_named_list_has_the_headers_of_its_own_worksheet() {
    let _ = Executor::init_futures_executor();
    let page = open();
    let session = page.session;
    on_new_sheet(session, "Sales", "Add sheet", |_, _| vec![], || {}).unwrap();
    page.settle();
    let sheets = untrack(|| session.summary().unwrap().sheets);
    let sales = sheets.iter().find(|sheet| sheet.name == "Sales").unwrap().sheet;
    let at = |row, column| Key(sales.0, sales.1, row, column);
    fill(&page, page.at(1, 1), &[["Item", "Status", "Previous"], ["A", "Open", "Open"], ["B", "Done", "Open"]]);
    fill(&page, at(1, 1), &[["Item", "Previous", "Status"], ["Car", "New", "New"], ["Van", "Sent", "Sent"]]);
    for (name, sheet) in [("Jobs", &sheets[0].name), ("Orders", &"Sales".to_owned())] {
        let change = NameChange::Define { name: name.into(), formula: format!("='{sheet}'!$A$1:$C$3"), comment: None };
        submit(session, "Name", vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })], || {}).unwrap();
        page.settle();
    }
    let state = State::default();
    state.choose("Orders".into());
    let drawn = read(&page, reading::follow(session, state));
    assert_eq!(drawn.source.columns, ["Item", "Previous", "Status"]);
    edits::move_card(session, state, &drawn, 2, &drawn.lanes[1], None);
    page.settle();
    let car = || [2, 3].map(|column| page.shown(at(2, column)));
    assert_eq!(car(), ["New", "Sent"], "Status changes, and Previous stays");
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(car(), ["New", "New"]);
}

#[test]
fn a_month_has_the_rows_of_every_time_of_day() {
    let _ = Executor::init_futures_executor();
    for (first, second, lanes) in [
        ("1/9/2026 12:00", "1/22/2026 18:00", vec![("Jan 2026", 2, "11")]),
        ("1/9/2026 12:00", "2/22/2026 18:00", vec![("Jan 2026", 1, "4"), ("Feb 2026", 1, "7")]),
    ] {
        let page = open();
        fill(&page, page.at(1, 1), &[["Task", "Start", "Hours"], ["Car", first, "4"], ["Van", second, "7"]]);
        let state = State::default();
        let sheet = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
        let setting = Setting { lanes: Some(Named { column: "Start".into(), month: true }), total: Some("Hours".into()), ..Default::default() };
        state.boards.update(|boards| { boards.insert(sheet, setting); });
        let drawn = read(&page, reading::follow(page.session, state));
        let shown: Vec<_> = drawn.lanes.iter().zip(&drawn.places)
            .map(|(lane, places)| (lane.text.as_str(), places[0].count, places[0].total.as_str())).collect();
        assert_eq!(shown, lanes, "{first} and {second}");
    }
}

#[test]
fn a_text_of_digits_in_the_overview_chooses_its_own_rows() {
    let _ = Executor::init_futures_executor();
    for (code, other) in [("AA", "7"), ("7", "'7"), ("'007", "8"), ("'007", "7"), ("'TRUE", "TRUE")] {
        let page = open();
        fill(&page, page.at(1, 1), &[["Task", "Status", "Code"], ["Car", "Open", code], ["Van", "Done", other], ["Box", "Done", code]]);
        let state = State::default();
        let view = reading::follow(page.session, state);
        assert_eq!(read(&page, view).rows(), 3);
        let list = view.read.get_untracked().unwrap();
        let asked = Asked::new(page.session);
        let query = Some((list.source.body().unwrap().0, model::largest_of(&list.source, &list.facts).unwrap()));
        untrack(|| asked.at(query.clone()));
        page.settle();
        let Live::Ready(answer) = untrack(|| asked.at(query)) else { panic!("no overview") };
        let choice = &model::largest(&answer)[2][0];
        assert_eq!((choice.count, &choice.text), (2, &page.shown(page.at(2, 3))));
        state.only.set(model::Only { value: Some((2, choice.entry.clone())), ..Default::default() });
        assert_eq!(read(&page, view).cards.keys().copied().collect::<Vec<_>>(), [2, 4], "{code} beside {other}");
    }
}

/// The window went to another workbook while the Board wasn't shown: its lanes stay with the first workbook.
#[test]
fn another_workbook_never_gets_the_lanes_of_the_one_before() {
    let _ = Executor::init_futures_executor();
    let state = State::default();
    let setting = Setting { lanes: Some(Named { column: "Status".into(), month: false }), ..Default::default() };
    let page = open();
    let owner = Owner::new();
    owner.with(|| crate::state::follow(page.session, state));
    Executor::poll_local();
    state.boards.update(|boards| { boards.insert("Sheet1".into(), setting.clone()); });
    owner.cleanup();
    // The same workbook is shown again.
    let owner = Owner::new();
    owner.with(|| crate::state::follow(page.session, state));
    Executor::poll_local();
    assert_eq!(state.boards.get_untracked().len(), 1);
    owner.cleanup();
    state.of.set(Some(calc_skin::WorkbookId(99)));
    let owner = Owner::new();
    owner.with(|| crate::state::follow(page.session, state));
    Executor::poll_local();
    assert!(state.boards.get_untracked().is_empty());
    owner.cleanup();
}

/// A card in a lane that the list's rule refuses is not added.
#[test]
fn a_card_in_a_lane_that_the_rule_refuses_is_not_added() {
    let _ = Executor::init_futures_executor();
    let page = open();
    let session = page.session;
    fill(&page, page.at(1, 1), &[["Pupil", "Mark"], ["S-01", "45"], ["S-02", "70"]]);
    let rule = calc_skin::ValidationRule {
        allow: calc_skin::ValidationAllow::WholeNumber, operator: calc_skin::ValidationOperator::Between,
        first: "0".into(), second: "100".into(), ..Default::default()
    };
    let selected = calc_skin::grid::Area(page.at(2, 2), page.at(4, 2));
    submit(session, "Rule", vec![Change::Model(ModelChange::SetValidationRule { selected, rule: Box::new(rule) })], || {}).unwrap();
    page.settle();
    let state = State::default();
    let sheet = untrack(|| session.summary().unwrap().sheets[0].name.clone());
    let setting = Setting { lanes: Some(Named { column: "Mark".into(), month: false }), ..Default::default() };
    state.boards.update(|boards| { boards.insert(sheet, setting); });
    let drawn = read(&page, reading::follow(session, state));
    let mut lane = drawn.lanes[0].clone();
    (lane.text, lane.entry) = ("105".into(), "105".into());
    let _ = edits::add_card(session, state, &drawn, "S-05", &lane, None);
    page.settle();
    assert_eq!([1, 2].map(|column| page.shown(page.at(4, column))), ["", ""]);
}

/// The text 007 and the number 7 are two lanes, and a card goes to the one it is added to. A card that empties its lane
/// doesn't change what the lanes are made of.
#[test]
fn a_text_of_digits_and_its_number_are_two_lanes_that_stay() {
    let _ = Executor::init_futures_executor();
    let page = open();
    let session = page.session;
    fill(&page, page.at(1, 1), &[["Order", "Depot"], ["Paint", "'7"], ["Brush", "7"], ["Tape", "7"]]);
    let state = State::default();
    let sheet = untrack(|| session.summary().unwrap().sheets[0].name.clone());
    let setting = Setting { lanes: Some(Named { column: "Depot".into(), month: false }), ..Default::default() };
    state.boards.update(|boards| { boards.insert(sheet, setting); });
    let view = reading::follow(session, state);
    let drawn = read(&page, view);
    let mut counts: Vec<_> = drawn.places.iter().map(|bands| bands[0].count).collect();
    counts.sort_unstable();
    assert_eq!(counts, [1, 2]);
    let text = drawn.lanes.iter().find(|lane| lane.entry.starts_with('\'')).unwrap().clone();
    edits::add_card(session, state, &drawn, "Tiles", &text, None).unwrap();
    let drawn = read(&page, view);
    assert!(drawn.places.iter().all(|bands| bands[0].count == 2), "{:?}", drawn.places.iter().map(|bands| bands[0].count).collect::<Vec<_>>());
}

/// A total that leaves an error out says so.
#[test]
fn a_total_that_leaves_an_error_out_says_so() {
    let _ = Executor::init_futures_executor();
    let page = open();
    fill(&page, page.at(1, 1), &[["Job", "Status", "Share"], ["Venue", "Open", "200"], ["Lunch", "Open", "=1/0"], ["Band", "Done", "70"]]);
    let state = State::default();
    let sheet = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
    let setting = Setting {
        lanes: Some(Named { column: "Status".into(), month: false }), total: Some("Share".into()), ..Default::default()
    };
    state.boards.update(|boards| { boards.insert(sheet, setting); });
    let drawn = read(&page, reading::follow(page.session, state));
    let totals: Vec<_> = drawn.lanes.iter().zip(&drawn.places).map(|(lane, places)| (lane.text.as_str(), places[0].total.as_str())).collect();
    assert_eq!(totals, [("Open", "200 without 1 error"), ("Done", "70")]);
}
