use crate::{edits, page::Page, reading, state::State};
use any_spawner::Executor;
use calc_host::{FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, blank_package};
use calc_skin::{Change, ModelChange, NameChange, NameScope, SelectionCause, grid::Key};
use dna_kit::{Focus, changes::{enter, on_new_sheet, submit}};
use leptos::prelude::*;
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> Page {
    let options = HostOptions { locale: FormatProfile::for_culture("en-US"), ..Default::default() };
    let source = Arc::new(MemorySource::new(bytes));
    Page::from_workbook(HostSession::open(source, &OpenPolicy::default(), options).unwrap())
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
        for _ in 0..20 {
            Executor::poll_local();
            let _ = view.drawn.get_untracked();
            page.settle();
        }
        assert_eq!(view.refused.get_untracked(), None);
        let drawn = view.drawn.get_untracked().unwrap();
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
