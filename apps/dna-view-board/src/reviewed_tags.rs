//! What the reviewer of docs/reviews/codex found wrong in card-tags.md. A child of the figures, so that To table is the
//! button's own handler.

use crate::{figures::{self, At}, links, reading, reviewed::{fill, open, read}, state::{self, State}};
use any_spawner::Executor;
use calc_skin::{Change, Interest, ModelChange, Operation, Provenance, SelectionCause, WorkbookPort,
    grid::Area, query::{Cells, Query}};
use dna_kit::changes::{enter, submit};
use leptos::prelude::*;

#[test]
fn a_card_counts_only_its_own_rows() {
    let _ = Executor::init_futures_executor();
    let mut wrong = Vec::new();
    for (tags, counts, change) in [
        (["FinchB", "FinchA", "Owl"], [11, 29, 7], 1),
        (["Finch?", "FinchA", "Owl"], [11, 29, 7], 1),
        (["Finch?", "Finch~?", "Owl"], [11, 11, 11], 0),
        (["Finch~?", "Finch*", "Owl"], [11, 11, 11], 0),
    ] {
        for sum in [true, false] {
            let page = open();
            let s = page.session;
            let at = |r, c| page.at(r, c);
            fill(&page, at(1, 1), &[["Tag", "Stage"], [tags[0], "New"], [tags[1], "Seen"], [tags[2], "Seen"]]);
            let n = counts.map(|x| x.to_string());
            fill(&page, at(7, 1), &[["Tag", "Birds"], [tags[0], &n[0]], [tags[1], &n[1]], [tags[2], &n[2]]]);
            for (name, row) in [("Tags", 1), ("Visits", 7)] {
                let table = ModelChange::CreateTable {
                    selected: Area(at(row, 1), at(row + 3, 2)), headers: true, style: None, name: Some(name.into()),
                };
                submit(s, "Table", vec![Change::Model(table)], || {}).unwrap();
                page.settle();
            }
            let state = State::default();
            state::follow(s, state);
            state.choose("Tags".into());
            let view = reading::follow(s, state);
            let shown = figures::follow(s, state, view);
            let source = read(&page, view).source;
            assert_eq!(source.name, "Tags");
            let own = Memo::new(move |_| view.read.with(|read| read.as_ref().map(|r| r.source.clone())));
            let offer = links::numbers(s, links::of_rows(s, links::known(view), own));
            for _ in 0..20 {
                Executor::poll_local();
                let _ = offer.get_untracked();
                page.settle();
            }
            let offers = offer.get_untracked();
            assert_eq!(offers.len(), 1);
            let (link, columns) = &offers[0];
            assert_eq!((link.list.name.as_str(), link.column, link.own, columns.as_slice()), ("Visits", 0, 0, &[1][..]));
            let (label, formula) = links::figure(&source, link, sum.then_some(1));
            println!("{tags:?} {label}: {formula}");
            figures::change(s, state, view, At::Card, super::MOST, label, formula).unwrap();
            for _ in 0..20 {
                Executor::poll_local();
                let _ = shown.cards.get_untracked();
                page.settle();
            }
            let answers = shown.cards.get_untracked();
            let values = answers[0].1.as_ref().unwrap();
            let cards = ["2", "3", "4"].map(|row| values[row].parse::<u32>().unwrap());
            super::to_column(s, state, view, 0).unwrap();
            for _ in 0..20 {
                Executor::poll_local();
                let _ = shown.cards.get_untracked();
                page.settle();
            }
            let results = || {
                let q = Cells { interest: Interest::Area(Area(at(2, 3), at(4, 3))) };
                let cells = Cells::decode(page.port.ask(q.request(), crate::page::BUDGET).unwrap()).unwrap().body.cells;
                [2, 3, 4].map(|row| {
                    let cell = cells.iter().find(|c| c.at == at(row, 3)).unwrap();
                    assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                    cell.shown.value.display().parse::<u32>().unwrap()
                })
            };
            assert_eq!(results(), cards);
            let bytes = page.host.with_session(SelectionCause::Open, |book| {
                let mut bytes = Vec::new();
                book.save_copy(&Default::default(), &mut bytes).unwrap();
                bytes
            });
            s.open("Survey.xlsx".into(), bytes);
            page.settle();
            page.port.run(Operation::CalculateFull).unwrap();
            page.settle();
            assert_eq!(results(), cards);
            submit(s, "Change one count", vec![enter(at(8 + change as u32, 2), "47")], || {}).unwrap();
            page.settle();
            let edited = results();
            println!("{cards:?} then {edited:?}");
            let mut expected = counts;
            expected[change] = 47;
            let intended = if sum { (counts, expected) } else { ([1; 3], [1; 3]) };
            if (cards, edited) != intended {
                wrong.push((tags, sum));
            }
        }
    }
    assert!(wrong.is_empty(), "Board assigned visits to the wrong card (tags, sum): {wrong:?}");
}
