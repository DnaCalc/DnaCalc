//! The figures of a board against the real workbook service: what they show, and that their formulas go where their cells
//! go. Native-only: they drive the workbook service.

use crate::figures::{self, At, Figure};
use crate::reviewed::{fill, open, read};
use crate::state::{self, State};
use crate::{page::Page, reading};
use any_spawner::Executor;
use calc_skin::{Change, ModelChange, NameChange, NameScope, grid::{Area, Key, Sheet}};
use dna_kit::Focus;
use dna_kit::changes::{on_new_sheet, submit};
use leptos::prelude::*;

/// A list Jobs, as a table, a name or plain cells, with Hours on a worksheet after it.
fn workbook(kind: &str) -> (Page, Sheet) {
    let _ = Executor::init_futures_executor();
    let page = open();
    let session = page.session;
    fill(&page, page.at(1, 1), &[["Job", "Stage", "Value"], ["Roof", "Open", "100"], ["Wall", "Done", "50"], ["Gate", "Open", "30"]]);
    on_new_sheet(session, "Hours", "Add sheet", |_, _| vec![], || {}).unwrap();
    page.settle();
    let sheets = untrack(|| session.summary().unwrap().sheets);
    let hours = sheets.iter().find(|sheet| sheet.name == "Hours").unwrap().sheet;
    fill(&page, Key(hours.0, hours.1, 1, 1), &[["Job", "Spent"], ["Roof", "5"], ["Gate", "2"], ["Roof", "4"]]);
    let area = Area(page.at(1, 1), page.at(4, 3));
    let change = match kind {
        "table" => Some(ModelChange::CreateTable { selected: area, headers: true, style: None, name: None }),
        "name" => {
            let formula = format!("='{}'!$A$1:$C$4", sheets[0].name);
            Some(ModelChange::Name { scope: NameScope::Workbook, change: NameChange::Define { name: "Jobs".into(), formula, comment: None } })
        }
        _ => None,
    };
    if let Some(change) = change {
        submit(session, "List", vec![Change::Model(change)], || {}).unwrap();
        page.settle();
    }
    (page, hours)
}

struct Board { page: Page, state: State, reading: reading::Reading, shown: figures::Shown, drawn: reading::Drawn }

impl Board {
    fn open(page: Page) -> Self {
        let state = State::default();
        state::follow(page.session, state);
        let view = reading::follow(page.session, state);
        let shown = figures::follow(page.session, state, view);
        let drawn = read(&page, view);
        Self { page, state, reading: view, shown, drawn }
    }

    fn settle(&mut self) {
        for _ in 0..12 {
            Executor::poll_local();
            untrack(|| { self.shown.lanes.get(); self.shown.cards.get(); });
            self.page.settle();
        }
        self.drawn = read(&self.page, self.reading);
    }

    fn add(&mut self, at: At, formula: &str) {
        untrack(|| figures::change(self.page.session, self.state, self.reading, at, 9, "It".into(), formula.into())).unwrap();
        self.settle();
    }

    fn values(&self, at: At) -> Vec<(String, String)> {
        let answers = untrack(|| match at { At::Lane => self.shown.lanes.get(), _ => self.shown.cards.get() });
        answers[0].1.clone().unwrap().into_iter().collect()
    }

    fn formula(&self, at: At) -> String {
        self.state.boards.with_untracked(|boards| boards.values().next().unwrap().figures.of(at).first().map(Figure::text)).unwrap()
    }
}

fn pairs<const N: usize>(values: [(&str, &str); N]) -> Vec<(String, String)> {
    values.map(|(key, value)| (key.to_owned(), value.to_owned())).to_vec()
}

#[test]
fn a_card_and_a_lane_read_another_worksheet_in_every_kind_of_list() {
    for kind in ["table", "name", "plain"] {
        let (page, _) = workbook(kind);
        let mut board = Board::open(page);
        board.add(At::Card, "=SUMIFS(Hours!B2:B4,Hours!A2:A4,[@Job])");
        assert_eq!(board.values(At::Card), pairs([("2", "9"), ("3", "0"), ("4", "2")]), "{kind}");
        board.add(At::Lane, "=\"lane \"&Lane");
        assert_eq!(board.values(At::Lane), pairs([("Done", "lane Done"), ("Open", "lane Open")]), "{kind}");
    }
}

#[test]
fn a_formula_of_the_board_goes_where_its_cells_go() {
    let (page, hours) = workbook("table");
    let session = page.session;
    let mut board = Board::open(page);
    board.add(At::Card, "=SUMIFS(Hours!B2:B4,Hours!A2:A4,[@Job])");
    let nine = pairs([("2", "9"), ("3", "0"), ("4", "2")]);
    let step = |board: &mut Board, change: ModelChange| {
        submit(session, "Change", vec![Change::Model(change)], || {}).unwrap();
        board.settle();
    };
    step(&mut board, ModelChange::RenameSheet { sheet: hours, name: "Time sheet".into() });
    assert_eq!((board.formula(At::Card).as_str(), board.values(At::Card)), ("=SUMIFS('Time sheet'!B2:B4,'Time sheet'!A2:A4,[@Job])", nine.clone()));
    assert!(board.page.press("Ctrl+z", Focus::Stage));
    board.settle();
    assert_eq!((board.formula(At::Card).as_str(), board.values(At::Card)), ("=SUMIFS(Hours!B2:B4,Hours!A2:A4,[@Job])", nine.clone()));
    step(&mut board, ModelChange::DeleteSheet { sheet: hours, confirmed: true });
    assert_eq!(board.formula(At::Card), "=SUMIFS(#REF!,#REF!,[@Job])");
    assert!(board.page.press("Ctrl+z", Focus::Stage));
    board.settle();
    assert_eq!(board.values(At::Card), nine);
}

/// The lane's value is meant, also in a workbook that has a name Lane. A month is its first day.
#[test]
fn lane_is_the_lanes_value() {
    let (page, _) = workbook("table");
    let sheet = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
    let change = NameChange::Define { name: "Lane".into(), formula: format!("='{sheet}'!$C$2"), comment: None };
    submit(page.session, "Name", vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })], || {}).unwrap();
    page.settle();
    let mut board = Board::open(page);
    let table = board.drawn.source.name.clone();
    board.add(At::Lane, &format!("=AVERAGEIFS({table}[Value],{table}[Stage],lane)"));
    assert_eq!(board.values(At::Lane), pairs([("Done", "50"), ("Open", "65")]));
}
