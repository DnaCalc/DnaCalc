//! What the reviewer of docs/reviews/codex found wrong in What-if (scenario-clear.md, scenario-fifth.md, whatif-label.md),
//! through the view's own reader and edits against the real workbook service. Native-only: they drive the workbook service.

use crate::{asking::number, edits, page::Page, ranges, reading, state::State};
use any_spawner::Executor;
use calc_skin::{Change, ModelChange, grid::{Area, Key}};
use dna_kit::changes::{enter, on_new_sheet, submit};
use leptos::prelude::*;

/// The first cell of a new worksheet.
fn new_sheet(page: &Page, name: &str) -> Key {
    on_new_sheet(page.session, name, "Add sheet", |_, _| vec![], || {}).unwrap();
    page.settle();
    let sheets = untrack(|| page.session.summary().unwrap().sheets);
    let sheet = sheets.iter().find(|own| own.name == name).unwrap().sheet;
    Key(sheet.0, sheet.1, 1, 1)
}

fn fill(page: &Page, cells: &[(Key, &str)]) {
    submit(page.session, "Fill", cells.iter().map(|(at, text)| enter(*at, *text)).collect(), || {}).unwrap();
    page.settle();
}

fn read(page: &Page, view: reading::Reading) -> std::sync::Arc<reading::Drawn> {
    // The view's own tasks and the packets of the workbook take turns.
    for _ in 0..15 {
        Executor::poll_local();
        let _ = view.drawn.get_untracked();
        page.settle();
    }
    assert_eq!(view.refused.get_untracked(), None);
    std::sync::Arc::new(view.drawn.get_untracked().unwrap())
}

#[test]
fn a_value_cleared_in_a_case_is_gone_on_every_worksheet() {
    let _ = Executor::init_futures_executor();
    for split in [false, true] {
        let page = Page::open();
        let session = page.session;
        let (first, total) = (page.at(1, 1), page.at(1, 2));
        let other = if split { new_sheet(&page, "Costs") } else { page.at(2, 1) };
        fill(&page, &[(first, "2"), (other, "7"), (total, if split { "=A1+Costs!A1" } else { "=A1+A2" })]);
        let state = State::default();
        let view = reading::follow(session, state);
        read(&page, view);
        edits::keep(session, state, "Busy", &vec![(first, number(10.)), (other, number(50.))], &[]).unwrap();
        let drawn = read(&page, view);
        assert_eq!(drawn.cases[0].results[0].number, Some(60.));
        let row = drawn.about.inputs.iter().position(|input| input.at == other).unwrap();
        super::of_case(session, state, view, "Busy", other, &drawn.now.cells[row], "").unwrap();
        assert_eq!(read(&page, view).cases[0].results[0].number, Some(17.));
        let case = view.cases.get_untracked()[0].clone();
        assert_eq!(case.values, [(first, number(10.))]);
        edits::enter_case(session, state, view, &case.name, &case.values).unwrap();
        page.settle();
        assert_eq!([page.shown(other), page.shown(total)], ["7", "17"]);
    }
}

#[test]
fn a_case_over_five_worksheets_comes_back_whole() {
    let _ = Executor::init_futures_executor();
    let page = Page::open();
    let session = page.session;
    let (first, total) = (page.at(1, 1), page.at(1, 2));
    let sites = ["Site2", "Site3", "Site4", "Site5"].map(|name| new_sheet(&page, name));
    fill(&page, &[(first, "2"), (sites[0], "3"), (sites[1], "5"), (sites[2], "7"), (sites[3], "11"),
        (total, "=A1+Site2!A1+Site3!A1+Site4!A1+Site5!A1")]);
    let state = State::default();
    let view = reading::follow(session, state);
    assert_eq!(read(&page, view).now.results[0].number, Some(28.));
    state.try_value(first, 10.);
    state.try_value(sites[3], 50.);
    assert_eq!(read(&page, view).trial.as_ref().unwrap().results[0].number, Some(75.));
    let values = state.trial.get_untracked().into_iter().map(|(at, value)| (at, number(value))).collect();
    edits::keep(session, state, "Busy", &values, &[]).unwrap();
    assert_eq!(read(&page, view).cases[0].results[0].number, Some(75.));
    let case = view.cases.get_untracked()[0].clone();
    edits::enter_case(session, state, view, &case.name, &case.values).unwrap();
    page.settle();
    assert_eq!([page.shown(sites[3]), page.shown(total)], ["50", "75"]);
}

#[test]
fn an_error_in_the_first_label_leaves_the_other_ranges() {
    let _ = Executor::init_futures_executor();
    let page = Page::open();
    let at = |row, column| page.at(row, column);
    let rows = [["Input", "Now", "Low", "Most likely", "High"], ["Rate", "=H1", "3", "4", "5"], ["Cost", "=H2", "16", "18", "23"]];
    let mut cells = vec![(at(1, 8), "4"), (at(2, 8), "18")];
    cells.extend(rows.iter().zip(1..).flat_map(|(row, line)| row.iter().zip(1..).map(move |(text, column)| (at(line, column), *text))));
    fill(&page, &cells);
    let table = ModelChange::CreateTable { selected: Area(at(1, 1), at(3, 5)), headers: true, style: None, name: Some("Uncertainty".into()) };
    submit(page.session, "Table", vec![Change::Model(table)], || {}).unwrap();
    page.settle();
    let ranges = ranges::follow(page.session);
    fill(&page, &[(at(2, 1), "=NA()")]);
    for _ in 0..4 {
        let _ = ranges.get_untracked();
        page.settle();
    }
    let found = ranges.get_untracked().unwrap();
    assert!(found.sound().any(|row| row.at == at(2, 8) && [row.low, row.likely, row.high] == [16., 18., 23.]), "{found:?}");
}

/// An input of a case became a formula since: entering the case would lose the calculation.
#[test]
fn a_case_never_takes_the_place_of_a_formula() {
    let _ = Executor::init_futures_executor();
    let page = Page::open();
    let session = page.session;
    let (rate, total) = (page.at(1, 1), page.at(1, 2));
    fill(&page, &[(rate, "2"), (page.at(5, 5), "3"), (total, "=A1*10")]);
    let state = State::default();
    let view = reading::follow(session, state);
    read(&page, view);
    edits::keep(session, state, "Busy", &vec![(rate, number(10.))], &[]).unwrap();
    page.settle();
    fill(&page, &[(rate, "=E5+1")]);
    read(&page, view);
    let case = view.cases.get_untracked()[0].clone();
    assert!(edits::enter_case(session, state, view, &case.name, &case.values).is_err());
    page.settle();
    assert_eq!([page.shown(rate), page.shown(total)], ["4", "40"]);
}

/// docs/reviews/findings.tsv, whatif-part-of-case: a worksheet with no input that is looked at kept its part to itself.
#[test]
fn a_case_is_whole_on_worksheets_whose_inputs_are_not_offered() {
    let _ = Executor::init_futures_executor();
    let page = Page::open();
    let session = page.session;
    let site = new_sheet(&page, "Site2");
    let (first, total) = (page.at(1, 1), page.at(1, 2));
    let mut cells: Vec<(Key, String)> = (1..=45).map(|row| (page.at(row, 1), row.to_string())).collect();
    let sum = (1..=45).map(|row| format!("A{row}")).collect::<Vec<_>>().join("+");
    cells.extend([(site, "11".into()), (total, format!("={sum}+Site2!A1"))]);
    fill(&page, &cells.iter().map(|(at, text)| (*at, text.as_str())).collect::<Vec<_>>());
    let state = State::default();
    edits::keep(session, state, "Busy", &vec![(first, number(10.)), (site, number(50.))], &[]).unwrap();
    page.settle();
    let view = reading::follow(session, state);
    let drawn = read(&page, view);
    assert!(!view.offer.get_untracked().unwrap().inputs.iter().any(|input| input.at == site));
    assert_eq!(drawn.now.results[0].number, Some(1046.));
    assert_eq!(drawn.cases[0].results[0].number, Some(1094.));
    assert_eq!(drawn.cases[0].changes.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["A1, Sheet1", "A1, Site2"]);

    let case = view.cases.get_untracked()[0].clone();
    edits::enter_case(session, state, view, &case.name, &case.values).unwrap();
    page.settle();
    assert_eq!([page.shown(site), page.shown(total)], ["50", "1094"]);
    edits::remove(session, state, &case).unwrap();
    read(&page, view);
    assert_eq!(view.cases.get_untracked(), []);
    let left = session.watch(calc_skin::query::ScenarioCasesOf { sheet: calc_skin::grid::Sheet(site.0, site.1) });
    page.settle();
    assert!(matches!(session.read(left), dna_kit::Live::Ready(answer) if answer.body.is_empty()));
}
