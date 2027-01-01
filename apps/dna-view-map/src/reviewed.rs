//! What the reviewer of docs/reviews/codex found wrong on the Model map (paused-recording.md), through the map's own
//! reader and recorder against the real workbook service. Native-only: it drives the workbook service.

use super::{Drawn, Shown, follow};
use crate::{MapState, canvas, page::Page};
use any_spawner::Executor;
use dna_kit::changes::{enter, submit};
use leptos::prelude::*;

#[test]
fn a_number_that_goes_within_a_tick_leaves_a_gap() {
    let _ = Executor::init_futures_executor();
    let page = Page::open();
    page.host.enable_model_clock();
    let session = page.session;
    let at = |column| page.at(1, column);
    let enter_all = |cells: &[(u32, &str)]| {
        let changes = cells.iter().map(|(column, text)| enter(at(*column), *text)).collect();
        untrack(|| submit(session, "Edit", changes, || {})).unwrap();
        page.settle();
    };
    enter_all(&[
        (1, r#"=RTD("DnaCalc.Clock",,"review","tick",B1,C1,D1,E1)"#), (2, "2"), (3, "FALSE"), (4, "0"), (5, "0"),
        (6, "=IF(G1=0,NA(),G1+A1)"), (7, "4"),
    ]);
    let state = MapState::default();
    let shown = follow(session, state);
    let source = Memo::new(move |before: Option<&Option<Drawn>>| shown.with(|shown| match shown {
        Shown::Ready(drawn) => Some(drawn.clone()),
        Shown::Reading => before.cloned().flatten(),
        Shown::Refused(reason) => panic!("{reason}"),
    }));
    let view = canvas::read(session, state, source);
    // What the recording has for a cell, tick by tick, after these entries.
    let recorded = |cells: &[(u32, &str)], column| {
        if !cells.is_empty() {
            enter_all(cells);
        }
        for _ in 0..25 {
            Executor::poll_local();
            let _ = (view.picture.get_untracked(), view.values.get_untracked());
            page.settle();
        }
        let series = state.studio.recording.with_untracked(|recording| recording.now.series[&at(column)].clone());
        series.into_iter().map(|value| (!value.is_nan()).then_some(value)).collect::<Vec<_>>()
    };
    assert_eq!(recorded(&[], 6), [Some(4.)]);
    assert_eq!(recorded(&[(4, "1")], 6), [Some(4.), Some(5.)]);
    assert_eq!(recorded(&[(7, "9")], 6), [Some(4.), Some(10.)]);
    assert_eq!(recorded(&[(7, "0")], 6), [Some(4.), None]);
    assert_eq!(recorded(&[(4, "2")], 6), [Some(4.), None, None]);
    // A cell that is cleared shows no number either.
    assert_eq!(recorded(&[(7, "3")], 7), [Some(4.), Some(0.), Some(3.)]);
    assert_eq!(recorded(&[(7, "")], 7), [Some(4.), Some(0.), None]);
}
