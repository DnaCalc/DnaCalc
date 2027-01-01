//! U0.24 (dc-u103c): the title bar's menu, and the one answer every way to a view gets, against the real
//! workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{Arrangement, ViewId, ViewRequest};
use calc_skin_host::SkinHost;
use dna_kit::arrange::{self, Startup};
use dna_kit::commands::{CommandId, Invocation};
use dna_kit::session::ViewCause;
use dna_kit::{Focus, Session};
use dna_skin_runtime::workspace::{Deployment, DeploymentSchema};
use serde_json::{Value, json};
use std::sync::Arc;

#[allow(dead_code)]
mod page;
use page::Page;

fn start(arrangement: Option<Arrangement>, locked: bool) -> Page {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    let deployment = arrangement.map(|arrangement| Deployment {
        schema: DeploymentSchema::V1, revision: "1".into(), arrangement: Some(arrangement), locked, bundled_views: Vec::new(), built_in: Vec::new(),
    });
    Page::started(
        book,
        |registry| {
            dna_view_classic::install(registry);
            dna_view_explorer::install_docked(registry);
            dna_view_inspector::install(registry);
            dna_view_notebook::install(registry);
            dna_view_map::install(registry);
            dna_view_app::install(registry);
            dna_view_custom::install(registry);
        },
        Startup { deployment: Ok(deployment), ..Startup::default() },
    )
}

fn id(view: &str) -> ViewId {
    ViewId(view.into())
}

fn chosen(views: &[&str]) -> Arrangement {
    Arrangement::chosen(views.iter().map(|view| id(view)).collect(), id(views[0]))
}

fn menu(session: Session) -> Value {
    dna_shell::workbook::probe(session)["view_menu"].clone()
}

fn entries(session: Session) -> Vec<String> {
    let menu = menu(session);
    let Some(entries) = menu["entries"].as_array() else { return Vec::new() };
    entries.iter().map(|entry| {
        let mark = if entry["on"] == true { "*" } else { "" };
        format!("{mark}{}", entry["label"].as_str().unwrap())
    }).collect()
}

/// The entries of one of the menu's short lists.
fn within(session: Session, list: &str) -> Vec<String> {
    let menu = menu(session);
    let lists = menu["entries"].as_array().unwrap();
    let Some(found) = lists.iter().find(|entry| entry["id"] == list) else { return Vec::new() };
    found["entries"].as_array().unwrap().iter().map(|entry| {
        let mark = if entry["on"] == true { "*" } else { "" };
        format!("{mark}{}", entry["label"].as_str().unwrap())
    }).collect()
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_u103c__the_menu_follows_the_arrangement_and_marks_what_is_shown() {
    let page = start(None, false);
    let session = page.session;
    assert_eq!(menu(session)["label"], "Grid");
    // The views, what belongs to the workbook, what stands beside a view, and what can be changed, with a line
    // between them and no headings. This workbook has no App, so only the builder is listed.
    assert_eq!(entries(session), ["*Grid", "Notebook", "Model map", "Retro", "App builder", "Side by side with", "Panels", "Customize…"]);
    // The help page for people who know Excel names each view as the menu does.
    let help = std::str::from_utf8(include_bytes!("../../../docs/user/README.md")).unwrap();
    for view in entries(session).iter().map(|entry| entry.trim_start_matches('*')).take_while(|entry| *entry != "Retro") {
        assert!(help.contains(&format!("| **{view}** |")), "docs/user/README.md has no row for the view {view}");
    }
    assert_eq!(menu(session)["lines"], 4);
    assert_eq!(within(session, "views.panels"), ["Explore formula", "Inspector"]);
    // An open panel has its tick in the short list.
    session.command("inspector.dock").unwrap();
    assert_eq!(within(session, "views.panels"), ["Explore formula", "*Inspector"]);
    session.command("inspector.dock").unwrap();
    session.command("view.map").unwrap();
    assert_eq!((menu(session)["label"].as_str().unwrap().to_owned(), entries(session)[2].clone()), ("Model map".into(), "*Model map".into()));
    let ledger = serde_json::from_value(json!({
        "schema": "dna.view/1", "id": "custom.ledger", "name": "Ledger", "stage": { "id": "main", "block": "grid" },
    })).unwrap();
    arrange::install_view(session, ledger).unwrap();
    session.run(&Invocation { command: CommandId::new("view.show"), args: json!({ "id": "custom.ledger" }) }).unwrap();
    assert_eq!(menu(session)["label"], "Ledger");
    // The person's own order. One view alone is no list, and what the person can do stays.
    arrange::choose(session, Some(chosen(&["app", "classic"]))).unwrap();
    assert_eq!(entries(session), ["Grid", "*App", "Side by side with", "Customize…"]);
    arrange::choose(session, Some(chosen(&["app"]))).unwrap();
    assert_eq!(entries(session), ["Customize…"]);
    session.command("studio.new-view").unwrap();
    // A locked window has nothing to choose, and so no menu.
    assert_eq!(menu(start(Some(Arrangement::app_only()), true).session), Value::Null);
}

/// Native-only: mounts the shell on the real workbook service. Found in Firefox on Windows, where the menu is there
/// 0.3 seconds before the workbook.
#[test]
fn a_view_chosen_before_the_workbook_is_there_stays() {
    let starting = |choose: &str| {
        let blank = Arc::new(MemorySource::new(blank_package()));
        let host = SkinHost::new(HostSession::open(blank, &OpenPolicy::default(), HostOptions::default()).unwrap());
        let install = |registry: &mut dna_kit::Registry| {
            dna_view_classic::install(registry);
            dna_view_map::install(registry);
        };
        let page = Page::starting(host, install, Startup::default());
        assert!(page.session.stamp().is_none());
        if !choose.is_empty() {
            page.session.run(&Invocation { command: CommandId::from(choose), args: Value::Null }).unwrap();
        }
        page.settle();
        assert!(page.session.stamp().is_some());
        page.session.view()
    };
    assert_eq!(starting(""), id("classic"));
    assert_eq!(starting("view.map"), id("map"));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_u103c__the_grid_is_one_view_with_a_switch_for_its_menus() {
    let page = start(None, false);
    let session = page.session;
    let switch = "Retro";
    assert!(entries(session).contains(&switch.to_owned()));
    session.command("view.grid-menus").unwrap();
    assert_eq!((session.view(), menu(session)["label"].as_str()), (id("custom.retro"), Some("Grid")));
    assert_eq!(entries(session).iter().filter(|entry| entry.contains("Grid")).collect::<Vec<_>>(), ["*Grid"]);
    assert!(entries(session).contains(&format!("*{switch}")));
    // It is not offered beside itself.
    assert!(!within(session, "views.beside").iter().any(|entry| entry.contains("Grid")));
    // Another view has no such switch. The way back goes to the look the Grid had.
    session.command("view.map").unwrap();
    assert!(!entries(session).iter().any(|entry| entry.contains(switch)));
    assert!(session.command("view.grid-menus").is_err());
    assert!(within(session, "views.beside").contains(&"Grid".to_owned()));
    for back in ["view.back-to-grid", "view.classic"] {
        session.command(back).unwrap();
        assert_eq!(session.view(), id("custom.retro"));
        session.command("view.map").unwrap();
    }
    page.press("Alt+Shift+1", Focus::Stage);
    assert_eq!(session.view(), id("custom.retro"));
    // A window that opens on the Grid opens on that look from now on, and the arrangement is still Default.
    let now = session.arrangement().unwrap();
    assert_eq!((now.resolved.first, now.source), (Some(id("custom.retro")), dna_skin_runtime::workspace::Source::Default));
    session.command("view.grid-menus").unwrap();
    assert_eq!((session.view(), session.arrangement().unwrap().resolved.first), (id("classic"), Some(id("classic"))));
    // A window with one of the two looks only has the Grid by its own name and no switch.
    arrange::choose(session, Some(chosen(&["classic", "map"]))).unwrap();
    assert!(!entries(session).iter().any(|entry| entry.contains(switch)));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_u103c__every_way_to_a_view_gets_the_same_answer() {
    let presets = [
        (None, false),
        (Some(Arrangement::classic_only()), false),
        (Some(Arrangement::classic_only()), true),
        (Some(Arrangement::app_only()), true),
        (Some(chosen(&["notebook", "app"])), true),
        (Some(chosen(&["map", "classic"])), false),
    ];
    for (arrangement, locked) in presets {
        let page = start(arrangement, locked);
        let session = page.session;
        let first = session.view();
        for (view, key) in [("classic", "Alt+Shift+1"), ("inspector", ""), ("notebook", ""), ("map", ""), ("app", ""), ("forms", "")] {
            let offered = session.offers(&id(view));
            let back = || session.request_view(first.clone(), ViewCause::Person).unwrap();
            let command = format!("view.{view}");
            let menu = menu(session)["entries"].as_array().is_some_and(|entries| entries.iter().any(|entry| entry["id"] == format!("views.{view}")));
            // The blank workbook has no App, so the App is listed only while the window stands on it.
            let listed = offered && (view != "app" || first == id("app"));
            assert_eq!(menu, listed && session.arrangement().unwrap().resolved.stages().count() > 1, "{view} in the menu");
            // Only the way back to the grid has keys. The digits the other views had do nothing.
            for old in ["Ctrl+Alt+3", "Alt+Shift+4", "Alt+Shift+5"] {
                page.press(old, Focus::Stage);
                assert_eq!(session.view(), first, "{old}");
            }
            assert_eq!(session.search("").iter().any(|spec| spec.id.as_str() == command), offered, "{view} in the search");
            let arrived = |by: &str| assert_eq!(session.view() == id(view), offered, "{view} by {by}");
            let _ = session.run(&Invocation::of(CommandId::from(command.as_str())));
            arrived("its command");
            back();
            let _ = session.run(&Invocation { command: CommandId::new("view.show"), args: json!({ "id": view }) });
            arrived("name");
            back();
            if !key.is_empty() {
                page.press(key, Focus::Stage);
                arrived("key");
                back();
            }
            session.follow_macro(ViewRequest::Switch { view: id(view), sheet: None });
            arrived("a macro");
            back();
            assert_eq!(session.request_view(id(view), ViewCause::Macro).is_ok(), offered, "{view}");
            back();
        }
    }
}

/// Native-only: selects through the real workbook service.
#[test]
fn dc_u103c__a_forbidden_macro_switch_leaves_the_selection_alone() {
    let page = start(Some(Arrangement::classic_only()), true);
    let session = page.session;
    let at = page.at(4, 3);
    session.select_cell(at);
    page.settle();
    session.command("grid.insert-worksheet").unwrap();
    page.settle();
    session.select_cell(at);
    page.settle();
    let before = (session.view(), session.active(), session.stamp());
    let other = session.summary().unwrap().sheets.iter().map(|sheet| sheet.name.clone()).find(|name| name != "Sheet1").unwrap();
    session.follow_macro(ViewRequest::Switch { view: id("notebook"), sheet: Some(other.clone()) });
    page.settle();
    assert_eq!((session.view(), session.active(), session.stamp()), before);
    assert!(session.notice().contains("notebook"), "{}", session.notice());
    // The same request for a view the window has moves to the sheet.
    session.follow_macro(ViewRequest::Switch { view: id("classic"), sheet: Some(other) });
    page.settle();
    assert_ne!(session.active(), before.1);
}

/// Native-only: types and opens a dialog through the real workbook service.
#[test]
fn dc_u103c__a_switch_keeps_the_entry_and_a_macro_does_not_close_a_dialog() {
    let page = start(None, false);
    let session = page.session;
    page.press("7", Focus::Stage);
    session.command("view.map").unwrap();
    session.command("view.classic").unwrap();
    assert_eq!(session.edit().map(|draft| draft.text), Some("7".into()));
    let history = page.shown(page.at(1, 1));
    page.press("Escape", Focus::Editor);
    assert_eq!(page.shown(page.at(1, 1)), history);
    assert!(page.press("Ctrl+1", Focus::Stage));
    assert!(dna_kit::dialog::open(session).is_some());
    session.follow_macro(ViewRequest::Switch { view: id("map"), sheet: None });
    assert_eq!(session.view(), id("classic"));
    assert!(dna_kit::dialog::open(session).is_some());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_u103c__a_page_leads_back_to_a_view_the_window_has() {
    let back = |arrangement: Option<Arrangement>, through: &str| {
        let session = start(arrangement, false).session;
        session.request_view(id(through), ViewCause::Person).unwrap();
        session.request_view(id("app"), ViewCause::Person).unwrap();
        session.way_back().map(|view| view.0)
    };
    assert_eq!(back(None, "map"), Some("classic".into()));
    assert_eq!(back(Some(chosen(&["notebook", "map", "app"])), "map"), Some("map".into()));
    assert_eq!(back(Some(chosen(&["app"])), "app"), None);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_v2ef8__a_cell_picked_in_the_map_is_selected_and_the_map_stays_where_it_is_the_only_view() {
    for (arrangement, classic) in [(None, true), (Some(chosen(&["map"])), false)] {
        let page = start(arrangement, !classic);
        let session = page.session;
        session.command("view.map").unwrap();
        let at = page.at(3, 1);
        let pick = Invocation { command: CommandId::new("map.select"), args: json!(at) };
        session.run(&pick).unwrap();
        page.settle();
        assert_eq!((session.view(), session.active()), (id("map"), Some(at)));
        assert_eq!(session.offers_command("view.classic"), classic);
        assert_eq!(session.command("view.classic").is_ok(), classic);
        assert_eq!(session.active(), Some(at));
        assert_eq!(session.view(), id(if classic { "classic" } else { "map" }));
    }
}
