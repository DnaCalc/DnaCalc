use super::{Drawn, Shown, follow};
use crate::{MapState, canvas, keep, page::Page};
use any_spawner::Executor;
use calc_host::{HostSession, MemorySource};
use calc_skin::{Provenance, RawValue, SelectionCause, grid::Key};
use dna_kit::changes::{enter, submit};
use leptos::prelude::*;
use std::sync::Arc;

#[test]
fn paused_recording() {
    Executor::init_futures_executor().unwrap();
    let page = Page::open();
    page.host.enable_model_clock();
    let session = page.session;
    let at = |c| page.at(1, c);
    let cells = [
        r#"=RTD("DnaCalc.Clock",,"review","tick",B1,C1,D1,E1)"#,
        "2", "FALSE", "0", "0", "=IF(G1=0,NA(),G1+A1)", "4",
    ];
    let changes = cells.iter().enumerate().map(|(i, text)| enter(at(i as u32 + 1), *text)).collect();
    untrack(|| submit(session, "Paused clock", changes, || {})).unwrap();
    page.settle();

    let state = MapState::default();
    let shown = follow(session, state);
    let source = Memo::new(move |previous: Option<&Option<Drawn>>| shown.with(|shown| match shown {
        Shown::Ready(drawn) => Some(drawn.clone()),
        Shown::Reading => previous.cloned().flatten(),
        Shown::Refused(reason) => panic!("{reason}"),
    }));
    let view = canvas::read(session, state, source);
    let settle = || {
        for _ in 0..25 {
            Executor::poll_local();
            let _ = view.picture.get_untracked();
            let _ = view.values.get_untracked();
            page.settle();
        }
    };
    settle();
    assert_eq!(state.studio.picture().unwrap().clock.unwrap().tick, at(1));
    state.studio.probes.set(vec![at(6)]);
    let number = |n: f64| RawValue::Number { bits: n.to_bits() };
    let step = |column, text: &str, tick: f64, expected: RawValue| {
        untrack(|| submit(session, "Edit", vec![enter(at(column), text)], || {})).unwrap();
        settle();
        let values = view.values.get_untracked();
        assert_eq!(values[&at(1)].shown.value, number(tick));
        assert!(matches!(values[&at(6)].shown.provenance, Provenance::Calculated { .. }));
        assert_eq!(values[&at(6)].shown.value, expected);
        let recording = state.studio.recording.get_untracked();
        assert_eq!(recording.now.ticks.last(), Some(&tick));
        println!("Tick {tick}: F1 = {}, recorded {:?}", expected.display(), recording.now.series[&at(6)]);
        *recording.now.series[&at(6)].last().unwrap()
    };
    assert_eq!(step(4, "1", 1.0, number(5.0)), 5.0);
    assert_eq!(step(7, "9", 1.0, number(10.0)), 10.0);
    let same_tick = step(7, "0", 1.0, RawValue::Error("#N/A".into()));
    assert!(step(4, "2", 2.0, RawValue::Error("#N/A".into())).is_nan());

    untrack(|| keep::keep(session, state.studio)).unwrap();
    settle();
    let read = |p: &Page| untrack(|| {
        let sheet = p.session.summary().unwrap().sheets.into_iter().find(|s| s.name == "Recording").unwrap().sheet;
        let column = |c| [2, 3, 4].map(|r| p.shown(Key(sheet.0, sheet.1, r, c)));
        assert_eq!(column(1), ["0", "1", "2"]);
        column(2)
    });
    let saved = read(&page);
    let mut bytes = Vec::new();
    page.host.with_session(SelectionCause::History, |book| book.save_copy(&Default::default(), &mut bytes).unwrap());
    let source = Arc::new(MemorySource::new(bytes));
    let again = Page::from_workbook(HostSession::open(source, &Default::default(), Default::default()).unwrap());
    let reopened = read(&again);
    println!("Recording!B2:B4 before save: {saved:?}, reopened: {reopened:?}");
    assert_eq!(saved, reopened);
    assert_eq!(saved, ["4", "", ""], "both #N/A readings must leave gaps");
    assert!(same_tick.is_nan());
}
