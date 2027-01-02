//! What the reviewer of docs/reviews/codex found wrong in card-column.md: one of two equal figures becomes a column, and
//! the other stays on the Board to compare with.

use crate::{figures::{self, At}, reading, reviewed::{fill, open, read}, state::{self, State}};
use any_spawner::Executor;
use calc_skin::{Change, Interest, ModelChange, Operation, Provenance, SelectionCause, WorkbookPort,
    grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, changes::submit};
use leptos::prelude::*;

#[test]
fn a_figure_in_a_column_reads_the_cells_it_read() {
    let _ = Executor::init_futures_executor();
    let mut wrong = Vec::new();
    for (top, input, edit) in [(7, "3", 2), (7, "$F$1", 1), (7, "$F$1", 2), (1, "$F$1", 1)] {
        let p = open();
        let s = p.session;
        let at = |r, c| p.at(r, c);
        fill(&p, at(top, 1), &[["Tag", "Stage", "Birds"], ["Finch", "Seen", "11"],
                                ["Owl", "New", "29"], ["Gull", "Seen", "47"]]);
        let table = ModelChange::CreateTable {
            selected: Area(at(top, 1), at(top + 3, 3)), headers: true, style: None, name: Some("Tags".into()),
        };
        submit(s, "Table", vec![Change::Model(table)], || {}).unwrap();
        p.settle();
        fill(&p, at(1, 6), &[["3"], ["3"], ["3"]]);
        let state = State::default();
        state::follow(s, state);
        state.choose("Tags".into());
        let view = reading::follow(s, state);
        let shown = figures::follow(s, state, view);
        assert_eq!(read(&p, view).source.name, "Tags");
        let rows = [top + 1, top + 2, top + 3];
        let cards = || {
            for _ in 0..20 {
                Executor::poll_local();
                let _ = shown.cards.get_untracked();
                p.settle();
            }
            shown.cards.get_untracked().iter().map(|(_, answer)| {
                let values = answer.as_ref().unwrap();
                rows.map(|r| values[&r.to_string()].parse::<u32>().unwrap())
            }).collect::<Vec<_>>()
        };
        for title in ["Adjusted", "Check"] {
            untrack(|| figures::change(s, state, view, At::Card, super::MOST, title.into(), format!("=[@Birds]+{input}"))).unwrap();
            p.settle();
        }
        let initial = [14, 32, 50];
        assert_eq!(cards(), [initial, initial]);
        untrack(|| super::to_column(s, state, view, 0)).unwrap();
        let source = if top == 1 { 7 } else { 6 };
        let mut check = |stage: &str, first: u32| {
            let expect = [11, 29, 47].map(|n| n + first);
            let control = cards();
            let q = Cells { interest: Interest::Area(Area(at(1, 1), at(top + 3, 7))) };
            let cells = Cells::decode(p.port.ask(q.request(), crate::page::BUDGET).unwrap()).unwrap().body.cells;
            let cell = |r, c| cells.iter().find(|x| x.at == at(r, c)).unwrap();
            assert_eq!(cell(1, source).shown.value.display(), first.to_string());
            let values = rows.map(|r| {
                let shown = &cell(r, 4).shown;
                assert!(matches!(shown.provenance, Provenance::Calculated { .. }));
                shown.value.display().parse::<u32>().unwrap()
            });
            println!("A{top}, {input}, edit row {edit}, {stage}: cards {control:?}, table {values:?}, {:?}",
                     rows.map(|r| &cell(r, 4).input));
            if control != [expect] || values != expect {
                wrong.push((top, input, edit, stage.to_owned()));
            }
        };
        check("convert", 3);
        fill(&p, at(edit, source), &[["7"]]);
        let updated = if edit == 1 { 7 } else { 3 };
        check("edit", updated);
        assert!(p.press("Ctrl+z", Focus::Stage));
        check("undo", 3);
        assert!(p.press("Ctrl+y", Focus::Stage));
        check("redo", updated);
        let bytes = p.host.with_session(SelectionCause::Open, |book| {
            let mut bytes = Vec::new();
            book.save_copy(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        s.open("Survey.xlsx".into(), bytes);
        p.settle();
        p.port.run(Operation::CalculateFull).unwrap();
        p.settle();
        check("reopen", updated);
    }
    assert!(wrong.is_empty(), "To table changed a figure's inputs: {wrong:?}");
}
