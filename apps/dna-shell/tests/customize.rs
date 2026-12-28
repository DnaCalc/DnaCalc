//! The Customize panel: what it offers in each view, and that every change is there at once and can be taken back.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{Arrangement, ViewId};
use dna_kit::Session;
use dna_kit::arrange::{self, Startup, qat, ribbon};
use dna_kit::commands::{CommandId, Invocation};
use dna_skin_runtime::workspace::{Deployment, DeploymentSchema};
use serde_json::{Value, json};
use std::sync::Arc;

#[allow(dead_code)]
mod page;
use page::Page;

fn start(arrangement: Option<Arrangement>, locked: bool) -> Page {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let deployment = arrangement.map(|arrangement| Deployment {
        schema: DeploymentSchema::V1, revision: "1".into(), arrangement: Some(arrangement), locked, bundled_views: Vec::new(), built_in: Vec::new(),
    });
    Page::started(
        book,
        |registry| {
            dna_view_classic::install(registry);
            dna_view_explorer::install_docked(registry);
            dna_view_inspector::install(registry);
            dna_view_map::install(registry);
            dna_view_app::install(registry);
            dna_view_custom::install(registry);
        },
        Startup { deployment: Ok(deployment), ..Startup::default() },
    )
}

fn run(session: Session, command: &str, args: Value) -> Result<(), String> {
    session.run(&Invocation { command: CommandId::from(command), args }).map_err(|_| session.notice())
}

fn controls(session: Session) -> Vec<Value> {
    dna_shell::workbook::probe(session)["customize"].as_array().cloned().unwrap_or_default()
}

/// Whether a box or option is on. `None` where the panel does not have it.
fn on(session: Session, id: &str) -> Option<bool> {
    controls(session).iter().find(|control| control["id"] == id)?["on"].as_bool()
}

fn enabled(session: Session, id: &str) -> Option<bool> {
    controls(session).iter().find(|control| control["id"] == id)?["enabled"].as_bool()
}

const UNDO: &str = "customize-run-customize.undo";

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn every_change_shows_at_once_and_undo_takes_all_of_it_back() {
    let page = start(None, false);
    let session = page.session;
    assert!(controls(session).is_empty());
    session.command("customize.open").unwrap();
    assert_eq!((on(session, "customize-color-"), enabled(session, UNDO)), (Some(true), Some(false)));

    run(session, "customize.colors", json!("cockpit-dark")).unwrap();
    assert_eq!((on(session, "customize-color-"), on(session, "customize-color-cockpit-dark")), (Some(false), Some(true)));
    assert!(run(session, "customize.colors", json!("purple")).is_err());

    // Every tab of the ribbon has a box, and the ribbon follows it.
    let tabs: Vec<String> = controls(session).iter().filter_map(|control| control["id"].as_str()?.strip_prefix("customize-tab-").map(str::to_owned)).collect();
    assert!(tabs.len() > 8, "{tabs:?}");
    let last = tabs.last().unwrap();
    let was = on(session, &format!("customize-tab-{last}")).unwrap();
    run(session, "customize.ribbon-tab", json!(last)).unwrap();
    assert_eq!(on(session, &format!("customize-tab-{last}")), Some(!was));
    assert!(ribbon::layer(session).is_some());
    assert!(run(session, "customize.ribbon-tab", json!("nothing")).is_err());

    assert_eq!(on(session, "customize-quick-file.save"), Some(true));
    run(session, "qat.toggle", json!({ "command": "file.save" })).unwrap();
    assert_eq!(on(session, "customize-quick-file.save"), Some(false));

    session.command("customize.undo").unwrap();
    assert_eq!((ribbon::layer(session), qat::own(session)), (None, None));
    assert_eq!((on(session, "customize-color-"), on(session, "customize-quick-file.save"), enabled(session, UNDO)), (Some(true), Some(true), Some(false)));
    assert!(session.command("customize.undo").is_err());

    // One click is easily made, so what it took away can come back while the panel is open.
    session.command("customize.bring-back").unwrap();
    assert_eq!(on(session, "customize-color-cockpit-dark"), Some(true));
    assert_eq!(on(session, &format!("customize-tab-{last}")), Some(!was));
    assert_eq!(on(session, "customize-quick-file.save"), Some(false));
    session.command("customize.undo").unwrap();
    session.command("customize.close").unwrap();
    session.command("customize.open").unwrap();
    assert!(session.command("customize.bring-back").is_err());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn a_view_of_your_own_starts_as_the_grid_is_now() {
    let page = start(None, false);
    let session = page.session;
    session.command("customize.open").unwrap();
    let tab = controls(session).iter().find_map(|control| control["id"].as_str()?.strip_prefix("customize-tab-").map(str::to_owned).filter(|_| control["on"] == true)).unwrap();
    run(session, "customize.ribbon-tab", json!(tab)).unwrap();
    assert!(run(session, "customize.make-view", json!("  ")).is_err());
    run(session, "customize.make-view", json!("My desk")).unwrap();
    page.settle();
    assert_eq!((session.view().0.as_str(), session.view_name(&session.view()).as_str()), ("custom.my-desk", "My desk"));
    let own = session.document().unwrap().source.chrome.ribbon.clone().unwrap();
    assert!(own.tabs.iter().all(|shown| shown.id != tab), "the hidden tab is not in the new view");
    // What belongs to the grid is not offered here, and its bars are.
    assert!(controls(session).iter().all(|control| !control["id"].as_str().unwrap().starts_with("customize-tab-")));
    assert_eq!(on(session, "customize-bar-status-bar"), Some(true));
    run(session, "shell.toggle-bar", json!("status-bar")).unwrap();
    assert_eq!(on(session, "customize-bar-status-bar"), Some(false));

    // A second one with the same name is another view.
    run(session, "customize.make-view", json!("My desk")).unwrap();
    page.settle();
    assert_eq!(session.view().0, "custom.my-desk-2");
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn undo_puts_a_changed_view_back_and_a_locked_window_has_no_panel() {
    let page = start(None, false);
    let session = page.session;
    let map = ViewId("map".into());
    run(session, "view.map", Value::Null).unwrap();
    session.command("customize.open").unwrap();
    assert_eq!(enabled(session, UNDO), Some(false));
    let mut mine = arrange::as_it_came(session, &map).unwrap();
    // The Model map comes without a toolbar, so one is the change.
    mine.chrome.toolbars = serde_json::from_value(json!([{ "id": "tools", "label": "Model map", "items": [
        { "id": "in", "kind": "button", "label": "One level in", "command": "map.drill" },
    ] }])).unwrap();
    arrange::install_view(session, mine.clone()).unwrap();
    assert_eq!(enabled(session, UNDO), Some(true));
    session.command("customize.undo").unwrap();
    assert!(!arrange::is_customized(session, &map));
    session.command("customize.bring-back").unwrap();
    assert_eq!(session.document().unwrap().source, mine);
    // A text to edit takes the panel's place, and keeps its own.
    session.command("studio.open").unwrap();
    page.settle();
    session.command("customize.open").unwrap();
    page.settle();
    assert!(!controls(session).is_empty());

    let locked = start(Some(Arrangement::classic_only()), true).session;
    assert_eq!(dna_shell::workbook::probe(locked)["view_menu"], Value::Null);
    assert!(locked.command("customize.open").is_err());
}
