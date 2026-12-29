use crate::{edits, model, page::Page, reading, sources::Asked, state::State};
use any_spawner::Executor;
use calc_host::{FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, blank_package};
use calc_skin::{Change, ModelChange, NameChange, NameScope, SelectionCause, grid::Key};
use dna_kit::{Focus, Live, changes::{enter, on_new_sheet, submit}};
use leptos::prelude::*;
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> Page {
    let options = HostOptions { locale: FormatProfile::for_culture("en-US"), ..Default::default() };
    let source = Arc::new(MemorySource::new(bytes));
    Page::from_workbook(HostSession::open(source, &OpenPolicy::default(), options).unwrap())
}

fn read(page: &Page, view: reading::Reading) -> reading::Drawn {
    for _ in 0..20 {
        Executor::poll_local();
        let _ = view.drawn.get_untracked();
        page.settle();
    }
    assert_eq!(view.refused.get_untracked(), None);
    view.drawn.get_untracked().unwrap()
}

fn sales(page: &Page, row: u32, column: u32) -> Key {
    let sheets = untrack(|| page.session.summary().unwrap().sheets);
    let sheet = sheets.iter().find(|s| s.name == "Sales").unwrap().sheet;
    Key(sheet.0, sheet.1, row, column)
}

#[test]
fn headers() {
    Executor::init_futures_executor().unwrap();
    for top in [2, 1] {
        let page = open(blank_package());
        let session = page.session;
        let first = untrack(|| session.summary().unwrap().sheets[0].name.clone());
        on_new_sheet(session, "Sales", "Add sheet", |_, _| vec![], || {}).unwrap();
        page.settle();
        for (name, tab, start, data) in [
            ("Jobs", first.as_str(), 1, [["Item", "Status", "Previous"], ["A", "Open", "Open"], ["B", "Done", "Open"]]),
            ("Orders", "Sales", top, [["Item", "Previous", "Status"], ["Car", "New", "New"], ["Van", "Sent", "Sent"]]),
        ] {
            let mut changes = Vec::new();
            for (i, row) in data.into_iter().enumerate() {
                for (j, text) in row.into_iter().enumerate() {
                    let (r, c) = (start + i as u32, j as u32 + 1);
                    changes.push(enter(if tab == "Sales" { sales(&page, r, c) } else { page.at(r, c) }, text));
                }
            }
            let formula = format!("='{tab}'!$A${start}:$C${}", start + 2);
            let change = NameChange::Define { name: name.into(), formula, comment: None };
            changes.push(Change::Model(ModelChange::Name { scope: NameScope::Workbook, change }));
            submit(session, "Named list", changes, || {}).unwrap();
            page.settle();
        }
        let fields = |p: &Page, row| [2, 3].map(|c| p.shown(sales(p, row, c)));
        assert_eq!(fields(&page, top), ["Previous", "Status"]);
        assert_eq!(fields(&page, top + 1), ["New", "New"]);
        let state = State::default();
        state.choose("Orders".into());
        let view = reading::follow(session, state);
        let drawn = read(&page, view);
        assert_eq!(drawn.source.name, "Orders");
        assert_eq!(drawn.source.columns[drawn.plan.lanes.column], "Status");
        assert_eq!(drawn.lanes.iter().map(|g| g.text.as_str()).collect::<Vec<_>>(), ["New", "Sent"]);
        assert_eq!(drawn.places[0][0].rows, [top + 1]);
        edits::move_card(session, state, &drawn, top + 1, &drawn.lanes[1], None);
        page.settle();
        let moved = fields(&page, top + 1);
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(fields(&page, top + 1), ["New", "New"]);
        assert!(page.press("Ctrl+y", Focus::Stage));
        assert_eq!(fields(&page, top + 1), moved);
        let mut bytes = vec![];
        page.host.with_session(SelectionCause::History, |book| book.save(&SavePolicy::default(), &mut bytes).unwrap());
        let reopened = open(bytes);
        assert_eq!(fields(&reopened, top + 1), moved);
        assert_eq!(fields(&reopened, top + 2), ["Sent", "Sent"]);
        println!("Sales header row {top}: Board {:?}, Previous and Status after move, Redo and reopen: {moved:?}", drawn.source.columns);
        assert_eq!(moved, ["New", "Sent"], "a Status move must preserve Previous");
    }
}

fn plain<const N: usize>(rows: &[[&str; N]]) -> Page {
    let page = open(blank_package());
    let mut changes = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            changes.push(enter(page.at(r as u32 + 1, c as u32 + 1), *value));
        }
    }
    submit(page.session, "Fill", changes, || {}).unwrap();
    page.settle();
    page
}

#[test]
fn filter() {
    Executor::init_futures_executor().unwrap();
    let mut differences = Vec::new();
    for (code, other) in [("AA", "7"), ("7", "8"), ("'007", "8"), ("'007", "7")] {
        let page = plain(&[
            ["Task", "Status", "Code"], ["Car", "Open", code], ["Van", "Done", other], ["Box", "Done", code],
        ]);
        let session = page.session;
        let state = State::default();
        let view = reading::follow(session, state);
        assert_eq!(read(&page, view).rows(), 3);
        let list = view.read.get_untracked().unwrap();
        state.overview.set(true);
        let ask = Asked::new(session);
        let formula = model::largest_of(&list.source, &list.facts).unwrap();
        let query = Some((list.source.body().unwrap().0, formula));
        untrack(|| ask.at(query.clone()));
        page.settle();
        let Live::Ready(answer) = untrack(|| ask.at(query)) else { panic!("no overview") };
        let groups = model::largest(&answer);
        let choice = &groups[2][0];
        assert_eq!(choice.count, 2);
        assert_eq!(choice.text, page.shown(page.at(2, 3)));
        assert_eq!(choice.text, page.shown(page.at(4, 3)));
        assert_ne!(choice.text, page.shown(page.at(3, 3)));
        // The value passed by the overview's button, including its spelling and type marker.
        state.only.set(model::Only { value: Some((2, choice.entry.clone())), ..Default::default() });
        state.overview.set(false);
        let drawn = read(&page, view);
        let rows = drawn.cards.keys().copied().collect::<Vec<_>>();
        println!("Code {code}, other {other}: {choice:?} -> rows {rows:?}");
        if rows != [2, 4] || drawn.rows() != 2 {
            differences.push((code, other, rows));
        }
        state.only.set(model::Only::default());
        assert_eq!(read(&page, view).rows(), 3);
    }
    assert!(differences.is_empty(), "expected rows 2 and 4: {differences:?}");
}

#[test]
fn month() {
    use crate::state::{Named, Setting};
    Executor::init_futures_executor().unwrap();
    for (first, second, months) in [
        ("1/9/2026", "1/22/2026", 1),
        ("1/9/2026 12:00", "1/22/2026 12:00", 1),
        ("1/9/2026 12:00", "2/22/2026 18:00", 2),
        ("1/9/2026 12:00", "1/22/2026 18:00", 1),
    ] {
        let page = plain(&[["Task", "Start", "Hours"], ["Car", first, "4"], ["Van", second, "7"]]);
        let state = State::default();
        let name = untrack(|| page.session.summary().unwrap().sheets[0].name.clone());
        let setting = Setting {
            lanes: Some(Named { column: "Start".into(), month: true }),
            total: Some("Hours".into()),
            ..Default::default()
        };
        state.boards.update(|boards| { boards.insert(name, setting); });
        let drawn = read(&page, reading::follow(page.session, state));
        assert!(drawn.plan.lanes.month);
        assert_eq!(drawn.plan.lanes.column, 1);
        assert_eq!(drawn.rows(), 2);
        let groups: Vec<_> = drawn.lanes.iter().zip(&drawn.places).map(|(lane, places)| {
            (lane.text.as_str(), places[0].count, places[0].total.as_str())
        }).collect();
        println!("Start {first} and {second}: {groups:?}");
        if months == 2 {
            assert_eq!(groups, [("Jan 2026", 1, "4"), ("Feb 2026", 1, "7")]);
        } else {
            assert_eq!(groups, [("Jan 2026", 2, "11")]);
        }
    }
}
