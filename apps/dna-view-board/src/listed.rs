//! Which lists the Board finds in a workbook, what it says of them, and when a card can be moved, against the real
//! workbook service. Native-only: they drive the workbook service.

use crate::model::{self, Hold, Kind};
use crate::reviewed::{fill, open, read};
use crate::state::{self, Named, Setting, State};
use crate::{edits, page::Page, reading, sources};
use any_spawner::Executor;
use calc_skin::grid::{Area, Key};
use dna_kit::changes::{enter, submit};
use leptos::prelude::*;

/// The lists by what they are called, with their rows and columns.
fn lists(page: &Page) -> Vec<(String, u32, Vec<String>)> {
    let found = sources::lists(page.session);
    for _ in 0..12 {
        Executor::poll_local();
        let _ = found.get_untracked();
        page.settle();
    }
    found.get_untracked().unwrap().all.into_iter().map(|list| (list.name.clone(), list.rows(), list.columns)).collect()
}

fn put(page: &Page, at: Key, text: &str) {
    submit(page.session, "Put", vec![enter(at, text)], || {}).unwrap();
    page.settle();
}

fn drawn(page: &Page, list: &str, lanes: &str) -> (State, reading::Drawn) {
    let state = State::default();
    state.choose(list.into());
    let setting = Setting { lanes: Some(Named { column: lanes.into(), month: false }), ..Setting::default() };
    state.boards.update(|boards| { boards.insert(list.into(), setting); });
    let drawn = read(page, reading::follow(page.session, state));
    (state, drawn)
}

#[test]
fn a_worksheet_can_have_several_lists_that_are_no_tables() {
    let _ = Executor::init_futures_executor();
    let page = open();
    fill(&page, page.at(2, 2), &[["Job", "Stage", "Value"], ["Roof", "Open", "100"], ["Wall", "Done", "50"], ["Gate", "Open", "30"]]);
    fill(&page, page.at(2, 7), &[["Stage", "Limit"], ["Open", "3"], ["Done", "9"]]);
    fill(&page, page.at(9, 2), &[["Who", "Hours"], ["Ann", "4"], ["Ben", "5"]]);
    let name = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
    let text = |columns: &[&str]| columns.iter().map(|column| (*column).to_owned()).collect::<Vec<_>>();
    assert_eq!(lists(&page), [
        (name.clone(), 3, text(&["Job", "Stage", "Value"])), (format!("{name}!G2"), 2, text(&["Stage", "Limit"])), (format!("{name}!B9"), 2, text(&["Who", "Hours"])),
    ]);
    // One of them as a table: the others are still there, and none has the worksheet's name.
    submit(page.session, "Table", vec![calc_skin::Change::Model(calc_skin::ModelChange::CreateTable { selected: Area(page.at(2, 2), page.at(5, 4)), headers: true, style: None, name: Some("Jobs".into()) })], || {}).unwrap();
    page.settle();
    assert_eq!(lists(&page).into_iter().map(|(name, ..)| name).collect::<Vec<_>>(), ["Jobs".to_owned(), format!("{name}!G2"), format!("{name}!B9")]);
}

#[test]
fn a_list_can_come_from_one_formula_or_from_several_with_a_typed_column() {
    let _ = Executor::init_futures_executor();
    let page = open();
    fill(&page, page.at(1, 1), &[["Job", "Stage"], ["Roof", "Open"], ["Wall", "Done"], ["Gate", "Open"], ["Pump", "Open"]]);
    let name = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
    // One formula makes the headers and the rows.
    put(&page, page.at(1, 5), "=VSTACK(A1:B1,FILTER(A2:B5,B2:B5=\"Open\"))");
    let own = format!("{name}!E1");
    assert!(lists(&page).contains(&(own.clone(), 3, vec!["Job".into(), "Stage".into()])), "{:?}", lists(&page));
    let (_, made) = drawn(&page, &own, "Stage");
    assert_eq!((made.source.kind, made.hold(made.plan.lanes), edits::grows(page.session, &made)), (Kind::Plain, Some(Hold::Spilled), false));
    // Two formulas side by side under typed headers, and a column that a person fills in.
    fill(&page, page.at(1, 9), &[["Name", "Length", "Check"]]);
    put(&page, page.at(2, 9), "=SORT(A2:A5)");
    put(&page, page.at(2, 10), "=LEN(I2#)");
    fill(&page, page.at(2, 11), &[["New"], ["Seen"], ["New"], ["New"]]);
    // It is now the widest list of the worksheet, and so has the worksheet's name.
    let own = name;
    let (state, made) = drawn(&page, &own, "Check");
    assert_eq!((made.source.rows(), made.hold(made.plan.lanes), edits::grows(page.session, &made)), (4, None, false));
    let seen = made.lanes.iter().find(|lane| lane.text == "Seen").unwrap();
    edits::move_card(page.session, state, &made, 2, seen, None);
    page.settle();
    assert_eq!(page.shown(page.at(2, 11)), "Seen");
    let (_, made) = drawn(&page, &own, "Length");
    assert_eq!(made.hold(made.plan.lanes), Some(Hold::Formula));
}

#[test]
fn cards_stay_on_a_protected_sheet_and_where_the_person_wants_it() {
    let _ = Executor::init_futures_executor();
    let page = open();
    fill(&page, page.at(1, 1), &[["Job", "Stage"], ["Roof", "Open"], ["Wall", "Done"], ["Gate", "Open"]]);
    let name = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
    let (state, free) = drawn(&page, &name, "Stage");
    assert_eq!((free.hold(free.plan.lanes), edits::grows(page.session, &free)), (None, true));
    state.boards.update(|boards| boards.get_mut(&name).unwrap().fixed = state::Fixed { cards: true, new: true, values: false });
    let fixed = read(&page, reading::follow(page.session, state));
    assert_eq!((fixed.hold(fixed.plan.lanes), edits::grows(page.session, &fixed)), (Some(Hold::Off), false));
    let sheet = untrack(|| page.session.summary().unwrap().sheets[0].sheet);
    let workbook = untrack(|| page.session.stamp().unwrap().workbook);
    page.session.operate(calc_skin::Operation::Protect { workbook, target: calc_skin::ProtectionTarget::Sheet(sheet), allowed: Default::default(), credential: None }, None);
    page.settle();
    assert_eq!(drawn(&page, &name, "Stage").1.hold(model::Axis { column: 1, month: false }), Some(Hold::Locked));
}

#[test]
fn lists_that_belong_to_the_cards_and_to_the_lanes_are_found_by_what_they_hold() {
    let _ = Executor::init_futures_executor();
    let page = open();
    fill(&page, page.at(1, 1), &[["Job", "Stage", "Value"], ["Roof", "Open", "100"], ["Wall", "Done", "50"], ["Gate", "Open", "30"]]);
    fill(&page, page.at(1, 6), &[["What for", "Hours", "Who"], ["Roof", "4", "Ann"], ["Roof", "2", "Ben"], ["Gate", "1", "Ann"]]);
    fill(&page, page.at(8, 6), &[["Step", "Limit"], ["Open", "3"], ["Done", "9"], ["Later", "1"]]);
    fill(&page, page.at(14, 6), &[["City", "People"], ["Oslo", "7"], ["Rome", "8"]]);
    let name = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
    let state = State::default();
    state.choose(format!("{name}!A1"));
    let found = sources::lists(page.session);
    let own = Memo::new(move |_| found.get()?.all.into_iter().find(|list| list.columns[0] == "Job"));
    let all = Memo::new(move |_| found.get().map(|lists| lists.all).unwrap_or_default());
    let rows = crate::links::numbers(page.session, crate::links::of_rows(page.session, all, own));
    let lanes = crate::links::of_lanes(page.session, all, Memo::new(move |_| Some((own.get()?, vec!["\"Open\"".into(), "\"Done\"".into()]))));
    for _ in 0..20 {
        Executor::poll_local();
        let _ = (rows.get_untracked(), lanes.get_untracked());
        page.settle();
    }
    let rows = rows.get_untracked();
    assert_eq!(rows.iter().map(|(link, sums)| (link.list.columns[link.column].as_str(), link.own, sums.clone())).collect::<Vec<_>>(), [("What for", 0, vec![1])]);
    let source = own.get_untracked().unwrap();
    let (label, formula) = crate::links::figure(&source, &rows[0].0, Some(1));
    assert_eq!((label.as_str(), formula.as_str()), ("Hours", format!("=SUM(FILTER('{name}'!$G$2:$G$4,IFERROR('{name}'!$F$2:$F$4=[@Job],FALSE),0))").as_str()));
    let lanes = lanes.get_untracked();
    assert_eq!(lanes.iter().map(|(list, key)| (list.columns[*key].as_str(), list.rows())).collect::<Vec<_>>(), [("Step", 3)]);
}

#[test]
fn a_workbook_says_which_of_its_lists_suit_a_board() {
    let source = |columns: [&str; 3]| model::Source {
        name: "List".into(), kind: Kind::Plain, sheet: "'S'!".into(), area: Area(Key(0, 1, 1, 1), Key(0, 1, 101, 3)), headers: 1, totals: 0,
        columns: columns.map(str::to_owned).to_vec(), calculated: Vec::new(),
    };
    let fact = |different, numbers| model::Fact { different, numbers, rows: 100, ..Default::default() };
    let judged = |columns, facts: [model::Fact; 3]| {
        let source = source(columns);
        let choices = model::choices(&source, &facts);
        (model::fit(&source, &facts, &choices), choices.into_iter().map(|axis| (axis.column, axis.month)).collect::<Vec<_>>())
    };
    assert_eq!(judged(["Order", "Status", "Amount"], [fact(100, 0), fact(4, 0), fact(90, 100)]), (model::Fit::Steps, vec![(1, false)]));
    let dated = model::Fact { date: true, ..fact(80, 100) };
    assert_eq!(judged(["Order", "Region", "Sent"], [fact(100, 0), fact(4, 0), dated.clone()]), (model::Fit::Groups, vec![(1, false), (2, true)]));
    assert_eq!(judged(["Order", "Sent", "Amount"], [fact(100, 0), dated, fact(90, 100)]), (model::Fit::Groups, vec![(1, true)]));
    // The limits of the lanes are no cards.
    let (limits, each) = (source(["Stage", "Limit", "Note"]), model::Fact { different: 4, rows: 4, ..Default::default() });
    let facts = [each.clone(), model::Fact { numbers: 4, ..each.clone() }, each];
    assert!(matches!(model::fit(&limits, &facts, &model::choices(&limits, &facts)), model::Fit::Poor(why) if why.contains("one card")));
    assert!(matches!(judged(["Year", "Price", "Amount"], [fact(100, 100), fact(70, 100), fact(90, 100)]), (model::Fit::Poor(why), _) if why.contains("numbers")));
    assert!(matches!(judged(["Name", "Street", "Town"], [fact(100, 0), fact(99, 0), fact(60, 0)]), (model::Fit::Poor(_), none) if none.is_empty()));
}
