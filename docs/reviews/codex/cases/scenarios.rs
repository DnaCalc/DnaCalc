use crate::{asking::number, edits, model::Shown, page::Page, reading, state::State};
use any_spawner::Executor;
use calc_skin::{WorkbookPort, grid::Key, query, query::Query};
use dna_kit::changes::{enter, on_new_sheet, submit};
use leptos::prelude::*;

fn new_input(page: &Page, name: &str) -> Key {
    on_new_sheet(page.session, name, "Add sheet", |_, _| vec![], || {}).unwrap();
    page.settle();
    let sheets = page.session.summary().unwrap().sheets;
    let sheet = sheets.iter().find(|own| own.name == name).unwrap().sheet;
    Key(sheet.0, sheet.1, 1, 1)
}

fn read(page: &Page, view: reading::Reading) -> reading::Drawn {
    // Alternate the view's local tasks and the workbook's packet queue.
    for _ in 0..15 {
        Executor::poll_local();
        let _ = view.drawn.get_untracked();
        page.settle();
    }
    assert_eq!(view.refused.get_untracked(), None);
    view.drawn.get_untracked().unwrap()
}

fn stored(page: &Page) -> Vec<(Key, calc_skin::RawValue)> {
    let mut values = vec![];
    for sheet in page.session.summary().unwrap().sheets {
        let q = query::ScenarioCasesOf { sheet: sheet.sheet };
        let reply = page.port.ask(q.request(), crate::page::BUDGET).unwrap();
        for case in query::ScenarioCasesOf::decode(reply).unwrap().body {
            assert_eq!(case.scenario.name, "Busy");
            values.extend(case.values);
        }
    }
    values
}

#[test]
fn clear() {
    Executor::init_futures_executor().unwrap();
    for split in [false, true] {
        let page = Page::open();
        let session = page.session;
        let first = page.at(1, 1);
        let total = page.at(1, 2);
        let other = if split { new_input(&page, "Costs") } else { page.at(2, 1) };
        let formula = if split { "=A1+Costs!A1" } else { "=A1+A2" };
        let data = vec![enter(first, "2"), enter(other, "7"), enter(total, formula)];
        submit(session, "Data", data, || {}).unwrap();
        page.settle();
        let state = State::default();
        let view = reading::follow(session, state);
        assert_eq!(read(&page, view).now.results[0].number, Some(9.0));
        edits::keep(session, state, "Busy", &vec![(first, number(10.)), (other, number(50.))], &[]).unwrap();
        let before = read(&page, view);
        assert_eq!(before.cases[0].results[0].number, Some(60.0));
        let row = before.about.inputs.iter().position(|input| input.at == other).unwrap();
        let now: &Shown = &before.now.cells[row];
        assert_eq!(now.number, Some(7.0));
        super::of_case(session, state, view, "Busy", other, now, "").unwrap();
        let after = read(&page, view);
        let saved = stored(&page);
        let case = &view.cases.get_untracked()[0];
        assert_eq!(page.shown(total), "9");
        edits::enter_case(session, state, &case.name, &case.values).unwrap();
        page.settle();
        let entered = (page.shown(other), page.shown(total));
        println!("{formula}: after clearing, saved={saved:?}, result={:?}, entered={entered:?}", after.cases[0].results[0]);
        assert_eq!(saved, [(first, number(10.))]);
        assert_eq!(after.cases[0].results[0].number, Some(17.0));
        assert_eq!(entered, ("7".into(), "17".into()));
    }
}

#[test]
fn fifth() {
    Executor::init_futures_executor().unwrap();
    for split in [false, true] {
        let page = Page::open();
        let session = page.session;
        let first = page.at(1, 1);
        let total = page.at(1, 2);
        let mut data = vec![enter(first, "2")];
        for (name, value) in [("Site2", "3"), ("Site3", "5"), ("Site4", "7")] {
            data.push(enter(new_input(&page, name), value));
        }
        let last = if split { new_input(&page, "Site5") } else { page.at(2, 1) };
        let end = if split { "Site5!A1" } else { "A2" };
        data.push(enter(last, "11"));
        data.push(enter(total, format!("=A1+Site2!A1+Site3!A1+Site4!A1+{end}")));
        submit(session, "Data", data, || {}).unwrap();
        page.settle();
        let state = State::default();
        let view = reading::follow(session, state);
        let before = read(&page, view);
        assert_eq!(before.about.inputs.len(), 5);
        assert_eq!(before.now.results[0].number, Some(28.0));
        state.try_value(first, 10.0);
        state.try_value(last, 50.0);
        let trial = read(&page, view).trial.unwrap();
        assert_eq!(trial.results[0].number, Some(75.0));
        let values = state.trial.get_untracked().into_iter().map(|(k, v)| (k, number(v))).collect();
        edits::keep(session, state, "Busy", &values, &[]).unwrap();
        let kept = read(&page, view);
        let saved = stored(&page);
        assert_eq!(saved.len(), 2);
        assert!(values.iter().all(|pair| saved.contains(pair)));
        let case = &view.cases.get_untracked()[0];
        assert_eq!(page.shown(total), "28");
        edits::enter_case(session, state, &case.name, &case.values).unwrap();
        page.settle();
        let entered = (page.shown(last), page.shown(total));
        println!("{end}: saved 2, read {}, trial 75, kept {:?}, entered {entered:?}", case.values.len(), kept.cases[0].results[0]);
        assert_eq!(kept.cases[0].results[0].number, Some(75.0));
        assert_eq!(entered, ("50".into(), "75".into()));
    }
}
