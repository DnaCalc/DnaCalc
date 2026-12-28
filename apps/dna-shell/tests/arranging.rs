//! U0.25 (dc-ukuui): the Arrange views screen, and what a skin may change of Classic, against the real
//! workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{Arrangement, ViewId};
use dna_kit::arrange::editor::{self, Shown};
use dna_kit::arrange::Startup;
use dna_kit::commands::CommandId;
use dna_kit::{Focus, Invocation, Registry, Session};
use dna_skin_runtime::workspace::{Deployment, DeploymentSchema, SettingsStore};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;

#[allow(dead_code)]
mod page;
use page::Page;

const CALM: &str = include_str!("../../../docs/guide/skinning/examples/calm-review.dnaskin.json");

#[derive(Clone, Default)]
struct Store(Rc<RefCell<Option<String>>>);

impl SettingsStore for Store {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, source: &str) -> Result<(), String> {
        self.0.replace(Some(source.into()));
        Ok(())
    }
}

fn views(registry: &mut Registry) {
    dna_view_classic::install(registry);
    dna_view_explorer::install_docked(registry);
    dna_view_inspector::install(registry);
    dna_view_notebook::install(registry);
    dna_view_map::install(registry);
    dna_view_app::install(registry);
    dna_view_custom::install(registry);
}

fn start(deployment: Option<Deployment>, store: &Store) -> Page {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    Page::started(book, views, Startup { deployment: Ok(deployment), settings: Some(Box::new(store.clone())), close: None })
}

fn id(view: &str) -> ViewId {
    ViewId(view.into())
}

fn offered(session: Session) -> Vec<String> {
    session.arrangement().unwrap().resolved.stages().map(|id| id.0.clone()).collect()
}

fn shown(session: Session) -> Shown {
    editor::shown(session).unwrap()
}

fn included(session: Session) -> Vec<String> {
    shown(session).rows.into_iter().filter(|row| row.included).map(|row| row.id.0).collect()
}

fn ledger(name: &str) -> String {
    serde_json::json!({
        "schema": "dna.view/1", "id": "custom.ledger", "name": name,
        "stage": { "id": "main", "block": "grid" },
        "chrome": { "sheet_tabs": true },
    })
    .to_string()
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_ukuui__a_window_restarts_into_what_was_applied_and_a_cancelled_change_is_forgotten() {
    let store = Store::default();
    let page = start(None, &store);
    let all = offered(page.session);
    for (preset, view, menu) in [
        (Some(Arrangement::classic_only()), "classic", vec!["classic".to_owned()]),
        (Some(Arrangement::app_only()), "app", vec!["app".to_owned()]),
        (Some(Arrangement::default_preset()), "classic", all.clone()),
        (None, "classic", all.clone()),
    ] {
        let page = start(None, &store);
        let session = page.session;
        let before = offered(session);
        session.command("arrange.open").unwrap();
        editor::follow(session, preset.clone()).unwrap();
        // The screen shows what would be, and the window is as it was until it is applied.
        assert_eq!(shown(session).would.resolved.stages().map(|id| id.0.clone()).collect::<Vec<_>>(), menu);
        assert_eq!(offered(session), before);
        session.command("arrange.apply").unwrap();
        page.settle();
        assert!(!editor::is_open(session));
        // The view that is open stays open where it is still offered.
        assert_eq!(offered(session), menu, "{preset:?}");
        let again = start(None, &store).session;
        assert_eq!((again.view().0.as_str(), offered(again)), (view, menu), "{preset:?}");
        // Whatever the preset says, the person can arrange the window again.
        again.command("arrange.open").unwrap();
        assert!(shown(again).open);
    }

    let saved = store.0.borrow().clone();
    let session = page.session;
    dna_kit::arrange::reload(session).unwrap();
    session.command("arrange.open").unwrap();
    editor::drop_view(session, &id("map"), false).unwrap();
    editor::edit(session, |draft, now| draft.shift(now, &id("notebook"), true)).unwrap();
    assert!(shown(session).changed);
    assert!(page.press("Escape", Focus::Stage));
    assert!(!editor::is_open(session));
    assert_eq!((offered(session), store.0.borrow().clone()), (all, saved));
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_ukuui__order_first_tools_and_switching_are_applied_together() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    session.command("arrange.open").unwrap();
    let step = |change: &dyn Fn(&mut dna_skin_runtime::draft::Draft, &dna_skin_runtime::workspace::WindowArrangement)| {
        editor::edit(session, |draft, now| change(draft, now)).unwrap();
    };
    step(&|draft, now| draft.open_first(now, &id("notebook")));
    editor::drop_view(session, &id("map"), false).unwrap();
    step(&|draft, now| draft.shift(now, &id("notebook"), true));
    step(&|draft, now| draft.offer_tool(now, Arrangement::EXPLORER_TOOL, false));
    step(&|draft, now| draft.offer_tool(now, "inspector.dock", false));
    assert_eq!(included(session)[..4], ["notebook", "classic", "custom.retro", "app"]);
    session.command("arrange.apply").unwrap();
    page.settle();
    let again = start(None, &store).session;
    let now = again.arrangement().unwrap();
    assert_eq!((again.view().0.as_str(), now.resolved.tools.is_empty()), ("notebook", true));
    assert!(!offered(again).contains(&"map".to_owned()) && again.command("view.map").is_err());

    // Without switching the window stays on the first view.
    again.command("arrange.open").unwrap();
    editor::edit(again, |draft, now| draft.let_switch(now, false)).unwrap();
    again.command("arrange.apply").unwrap();
    assert_eq!(offered(again), ["notebook"]);
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_ukuui__the_grid_and_its_other_look_are_one_line() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    session.command("view.grid-menus").unwrap();
    session.command("arrange.open").unwrap();
    let grid = |session| shown(session).rows.into_iter().filter(|row| row.name.contains("Grid")).collect::<Vec<_>>();
    let rows = grid(session);
    assert_eq!((rows.len(), rows[0].id.clone(), rows[0].first, rows[0].looks), (1, id("classic"), true, true));
    // It goes as one, after another view is chosen to open first, and new views are still offered by themselves.
    editor::drop_view(session, &id("classic"), false).unwrap();
    assert!(shown(session).asks.unwrap().instead.iter().all(|row| !row.name.contains("Grid")));
    editor::replace_with(session, &id("map")).unwrap();
    assert!(shown(session).would.arrangement.include_installed);
    assert!(!included(session).iter().any(|view| view == "classic" || view == "custom.retro"));
    session.command("arrange.apply").unwrap();
    page.settle();
    assert_eq!(session.view(), id("map"));
    // The next window keeps the look the person chose, for when the Grid is offered again.
    let again = start(None, &store).session;
    again.command("arrange.open").unwrap();
    editor::follow(again, None).unwrap();
    assert_eq!(shown(again).would.resolved.first, Some(id("classic")), "Reset is as it came");
    again.command("arrange.cancel").unwrap();
    assert!(again.arrangement().unwrap().menus);
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_ukuui__a_view_that_opens_first_goes_only_after_another_is_chosen() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    session.command("arrange.open").unwrap();
    editor::import(session, &ledger("Ledger")).unwrap();
    // Another view with the same ID gets one of its own, and the same view is not added twice.
    editor::import(session, &ledger("Ledger")).unwrap();
    assert_eq!(shown(session).said, ["Ledger is there already."]);
    editor::import(session, &ledger("Other ledger")).unwrap();
    editor::duplicate(session, &id("custom.ledger")).unwrap();
    editor::rename(session, &id("custom.ledger-3"), " Third ").unwrap();
    assert!(editor::rename(session, &id("custom.ledger-3"), " ").is_err());
    // The grid with its ribbon has no document to copy here: its copy is the Excel Ribbon starting point.
    assert!(editor::duplicate(session, &id("classic")).is_err());
    // A file under the bare ID of one of DNA Calc's own views does not come in as a view of the person's own.
    assert!(editor::import(session, &ledger("Mine").replace("custom.ledger", "map")).is_err());
    let own = |session| shown(session).rows.into_iter().filter(|row| row.id.0.starts_with("custom.")).map(|row| row.name).collect::<Vec<_>>();
    assert_eq!(own(session), ["Ledger", "Other ledger", "Third"]);
    let text = editor::export(session, Some(&id("custom.ledger-3"))).unwrap();
    assert!(text.contains(r#""name": "Third""#), "{text}");

    editor::follow(session, Some(Arrangement::chosen(vec![id("custom.ledger")], id("custom.ledger")))).unwrap();
    session.command("arrange.apply").unwrap();
    page.settle();
    assert_eq!((session.view(), offered(session)), (id("custom.ledger"), vec!["custom.ledger".to_owned()]));

    // To remove it, another view has to be chosen. Cancelling leaves the window and the settings alone.
    let saved = store.0.borrow().clone();
    session.command("arrange.open").unwrap();
    editor::drop_view(session, &id("custom.ledger"), true).unwrap();
    let asks = shown(session).asks.unwrap();
    assert!(asks.remove && asks.instead.iter().any(|row| row.id == id("custom.ledger-2")));
    assert_eq!(included(session), ["custom.ledger"]);
    assert!(page.press("Escape", Focus::Stage));
    assert!(shown(session).asks.is_none());
    session.command("arrange.cancel").unwrap();
    assert_eq!((session.view(), store.0.borrow().clone()), (id("custom.ledger"), saved));

    session.command("arrange.open").unwrap();
    editor::drop_view(session, &id("custom.ledger"), true).unwrap();
    editor::replace_with(session, &id("custom.ledger-2")).unwrap();
    session.command("arrange.apply").unwrap();
    page.settle();
    assert_eq!((session.view(), offered(session)), (id("custom.ledger-2"), vec!["custom.ledger-2".to_owned()]));
    session.command("arrange.open").unwrap();
    assert_eq!(own(session), ["Other ledger", "Third"]);
    // A view that Default takes in by itself goes without a trace in the arrangement.
    editor::follow(session, None).unwrap();
    editor::drop_view(session, &id("custom.ledger-3"), true).unwrap();
    assert!(shown(session).draft.arrangement.is_none());
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_ukuui__the_screen_says_who_holds_the_arrangement_and_what_it_lacks() {
    let store = Store::default();
    let given = |locked| Some(Deployment {
        schema: DeploymentSchema::V1,
        revision: "1".into(),
        arrangement: Some(Arrangement::chosen(vec![id("classic"), id("custom.gone")], id("classic"))),
        locked,
        bundled_views: Vec::new(), built_in: Vec::new(),
    });
    let locked = start(given(true), &store).session;
    locked.command("arrange.open").unwrap();
    assert!(!shown(locked).open);
    assert!(editor::follow(locked, None).is_err());
    assert_eq!(*store.0.borrow(), None);

    let session = start(given(false), &store).session;
    session.command("arrange.open").unwrap();
    let gone = shown(session).rows.into_iter().find(|row| row.id == id("custom.gone")).unwrap();
    assert!(gone.included && gone.origin.is_none() && gone.problem.is_some());
    // A reference to nothing is refused until the person takes it out.
    editor::edit(session, |draft, now| draft.include(now, &id("map"))).unwrap();
    assert!(session.command("arrange.apply").is_err());
    assert!(editor::is_open(session) && !shown(session).said.is_empty());
    editor::drop_view(session, &id("custom.gone"), false).unwrap();
    session.command("arrange.apply").unwrap();
    assert_eq!(offered(session), ["classic", "map"]);
    // The person's choice stands for this revision of the installation's.
    assert_eq!(offered(start(given(false), &store).session), ["classic", "map"]);

    // Another window saved in the meantime: this draft would undo that.
    session.command("arrange.open").unwrap();
    editor::follow(session, None).unwrap();
    dna_kit::arrange::choose(session, Some(Arrangement::chosen(vec![id("map")], id("map")))).unwrap();
    assert!(session.command("arrange.apply").is_err());
    assert_eq!(offered(session), ["map"]);
}

/// Native-only: opens a workbook through the real workbook service.
#[test]
fn dc_ukuui__classic_takes_only_the_look_of_calm_review_and_a_copy_takes_the_rest() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    let before = session.stamp();
    session.run(&Invocation { command: CommandId::new("studio.try-on"), args: serde_json::from_str(CALM).unwrap() }).unwrap();
    page.settle();
    let classic = |page: &Page| {
        let session = page.session;
        assert_eq!(session.view(), id("classic"));
        assert!(session.skin_pages().is_empty() && session.view_setting("classic", "provenance_tints").is_none());
        assert!(!page.press("Ctrl+Shift+e", Focus::Stage));
        assert!(page.press("F2", Focus::Stage));
        assert!(page.press("Escape", Focus::Editor));
    };
    classic(&page);
    session.command("studio.discard").unwrap();

    session.command("arrange.open").unwrap();
    editor::import(session, CALM).unwrap();
    let said = shown(session).said;
    assert!(said[0].contains("is a skin") && said.len() > 1, "{said:?}");
    session.command("arrange.apply").unwrap();
    page.settle();
    let copy = offered(session).into_iter().find(|view| view.starts_with("custom.") && view != "custom.retro").unwrap();
    classic(&page);
    session.show(id(&copy));
    page.settle();
    assert_eq!(session.view().0, copy);
    let skin: calc_skin::SkinManifest = serde_json::from_str(CALM).unwrap();
    let chord = skin.keymap.unwrap().bindings[0].chord.clone();
    assert!(page.press(&chord, Focus::Stage), "{chord}");
    if session.mode().editing() {
        assert!(page.press("Escape", Focus::Editor));
    }
    session.show(id("classic"));
    page.settle();
    classic(&page);
    assert_eq!(session.stamp(), before);
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_1vsn6_7__an_arrangement_from_a_file_opens_its_first_view_at_apply_and_a_change_by_hand_does_not() {
    let store = Store::default();
    let page = start(None, &store);
    let session = page.session;
    assert_eq!(session.view(), id("classic"));
    session.command("arrange.open").unwrap();
    let file = serde_json::json!({
        "schema": "dna.arrangement/1", "id": "notes-first", "name": "Notebook first",
        "views": ["classic", "notebook"], "first": "notebook", "switch": true, "configure": true,
    });
    editor::import(session, &file.to_string()).unwrap();
    // Nothing moves before Apply.
    assert_eq!(session.view(), id("classic"));
    session.command("arrange.apply").unwrap();
    page.settle();
    assert_eq!(session.view(), id("notebook"));
    assert_eq!(offered(session), ["classic", "notebook"]);

    // The person marks another view to open first: the window stays where they work.
    session.command("arrange.open").unwrap();
    editor::edit(session, |draft, now| draft.open_first(now, &id("classic"))).unwrap();
    session.command("arrange.apply").unwrap();
    page.settle();
    assert_eq!(session.view(), id("notebook"));
    assert_eq!(session.arrangement().unwrap().resolved.first, Some(id("classic")));

    // A file's arrangement that is cancelled moves nothing, and the next Apply is an ordinary one.
    session.show(id("classic"));
    page.settle();
    session.command("arrange.open").unwrap();
    editor::import(session, &file.to_string()).unwrap();
    session.command("arrange.cancel").unwrap();
    session.command("arrange.open").unwrap();
    editor::edit(session, |draft, now| draft.open_first(now, &id("notebook"))).unwrap();
    session.command("arrange.apply").unwrap();
    page.settle();
    assert_eq!(session.view(), id("classic"));
    assert_eq!(session.arrangement().unwrap().resolved.first, Some(id("notebook")));
}
