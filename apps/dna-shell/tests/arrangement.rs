//! U0.22 (dc-95izh): what a window offers under an installation's deployment and the person's own settings,
//! against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{Arrangement, ViewId};
use dna_kit::arrange::{self, Startup};
use dna_kit::commands::CommandId;
use dna_kit::{Focus, Registry, Session};
use dna_skin_runtime::workspace::{Condition, Deployment, DeploymentSchema, SettingsStore, Workspace};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;

#[allow(dead_code)]
mod page;
use page::Page;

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

fn start(deployment: Result<Option<Deployment>, String>, store: &Store) -> Page {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    Page::started(book, views, Startup { deployment, settings: Some(Box::new(store.clone())), close: None })
}

fn deployment(arrangement: Arrangement, locked: bool) -> Result<Option<Deployment>, String> {
    Ok(Some(Deployment {
        schema: DeploymentSchema::V1,
        revision: "1".into(),
        arrangement: Some(arrangement),
        locked,
        bundled_views: Vec::new(), built_in: Vec::new(),
    }))
}

fn chosen(views: &[&str]) -> Arrangement {
    let views: Vec<ViewId> = views.iter().map(|id| ViewId((*id).into())).collect();
    let first = views[0].clone();
    Arrangement::chosen(views, first)
}

fn offered(session: Session) -> Vec<String> {
    session.arrangement().unwrap().resolved.stages().map(|id| id.0.clone()).collect()
}

/// A workbook that asks for App and has a page for it.
fn wants_app() -> Vec<u8> {
    let ns = "urn:dnacalc:views:v1";
    let page = r#"<decl id="00000000-0000-0000-0000-000000000001" view="app" schema="1"><![CDATA[{"schema":"dna.page/1","title":"Planner","root":{"kind":"Stack","children":[]}}]]></decl>"#;
    let content = format!(r#"<dnaViews xmlns="{ns}" version="1"><prefs preferred="app"/><decls>{page}</decls></dnaViews>"#);
    calc_doc::write_session(&calc_doc::SessionFile {
        sheet: "Loan".into(),
        formula: None,
        constants: Vec::new(),
        custom: Some(calc_doc::CustomXmlItem { namespace: ns.into(), content: content.into_bytes() }),
        date_1904: false,
        cached: None,
        vba: None,
        look: None,
    })
    .unwrap()
}

/// Native-only: opens a workbook through the real workbook service.
#[test]
fn dc_95izh__a_locked_app_window_offers_nothing_else() {
    let store = Store::default();
    let page = start(deployment(Arrangement::app_only(), true), &store);
    let session = page.session;
    assert_eq!((session.view().0.as_str(), offered(session)), ("app", vec!["app".to_owned()]));
    // Every way to a view that is not offered ends in the same refusal: a command, a key, a page's own link.
    for command in ["view.classic", "view.forms", "explorer.dock", "inspector.dock"] {
        assert!(session.command(command).is_err(), "{command}");
        let state = session.command_state(&CommandId::new(command)).unwrap();
        assert!(!state.enabled && state.reason.is_some(), "{command}");
        assert!(session.search("").iter().all(|spec| spec.id.as_str() != command), "{command}");
    }
    // Forms maker's own commands have gone with it, so no page is made from here.
    assert!(!session.offers_command("view.forms"));
    let before = session.stamp();
    assert!(session.command("forms.create").is_err());
    page.settle();
    assert_eq!(session.stamp(), before);
    page.press("Alt+Shift+1", Focus::Stage);
    session.show(ViewId("classic".into()));
    assert_eq!(session.view().0, "app");
    session.command("studio.restore-classic").unwrap();
    assert_eq!(session.view().0, "app");
    // It cannot be arranged, and nothing is written for the person.
    assert!(arrange::choose(session, Some(chosen(&["classic"]))).is_err());
    assert_eq!(*store.0.borrow(), None);
}

/// Native-only: opens workbooks through the real workbook service.
#[test]
fn dc_95izh__a_workbook_cannot_widen_or_overrule_what_was_chosen() {
    let mine = Workspace { revision: 1, arrangement: Some(chosen(&["map", "app"])), ..Workspace::default() };
    let personal = Store(Rc::new(RefCell::new(Some(mine.source()))));
    let none = Store::default();
    for (deployment, store, view) in [
        (Ok(None), &none, "classic"),
        (Ok(None), &personal, "map"),
        (deployment(Arrangement::classic_only(), true), &personal, "classic"),
        (deployment(chosen(&["notebook", "app"]), true), &personal, "notebook"),
        (deployment(chosen(&["notebook", "app"]), false), &personal, "notebook"),
        (Err("line 1".into()), &personal, ""),
    ] {
        let page = start(deployment, store);
        let before = (offered(page.session), store.0.borrow().clone());
        page.session.open("Planner.xlsx".into(), wants_app());
        page.settle();
        assert_eq!(page.session.view().0, view);
        assert_eq!((offered(page.session), store.0.borrow().clone()), before, "a workbook changes no settings");
    }
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_95izh__a_choice_is_kept_and_removed_views_leave_the_stage() {
    let store = Store::default();
    let page = start(Ok(None), &store);
    let session = page.session;
    // Retro comes with DNA Calc and stands directly after the grid.
    assert_eq!(offered(session), ["classic", "custom.retro", "notebook", "map", "app", "forms"]);
    // Inspector is a panel only: no view of that name is offered, and its panel is, beside any view.
    assert!(session.command("view.inspector").is_err());
    session.command("view.notebook").unwrap();
    assert!(session.offers_command("explorer.dock") && session.offers_command("inspector.dock"));
    arrange::choose(session, Some(chosen(&["map", "classic"]))).unwrap();
    assert_eq!(session.view().0, "map", "the view on stage is gone, so the first one opens");
    assert!(!session.offers_command("explorer.dock") && !session.offers_command("inspector.dock"));
    assert_eq!(arrange::condition(session), (Condition::Saved, false));
    let refused = arrange::choose(session, Some(chosen(&["classic", "custom.gone"]))).unwrap_err();
    assert!(refused.contains("custom.gone"), "{refused}");
    // The next start opens the same way.
    let next = start(Ok(None), &store);
    assert_eq!((next.session.view().0, offered(next.session)), ("map".into(), vec!["map".to_owned(), "classic".into()]));
    // The first window takes the change of the second and stays where it still may.
    session.command("view.classic").unwrap();
    arrange::choose(next.session, Some(chosen(&["classic", "app"]))).unwrap();
    arrange::changed_elsewhere(session);
    assert_eq!((session.view().0, offered(session)), ("classic".into(), vec!["classic".to_owned(), "app".into()]));
    // And back to Default.
    arrange::choose(session, None).unwrap();
    assert_eq!(offered(session), ["classic", "custom.retro", "notebook", "map", "app", "forms"]);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_95izh__an_installations_arrangement_is_amended_only_for_its_revision() {
    let store = Store::default();
    let given = || deployment(chosen(&["map", "classic"]), false);
    let page = start(given(), &store);
    arrange::choose(page.session, Some(chosen(&["classic"]))).unwrap();
    assert_eq!(offered(start(given(), &store).session), ["classic"]);
    let mut later = given().unwrap().unwrap();
    later.revision = "2".into();
    assert_eq!(offered(start(Ok(Some(later)), &store).session), ["map", "classic"]);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_95izh__a_window_with_nothing_to_open_says_so() {
    let page = start(Err("revision · A deployment needs a revision".into()), &Store::default());
    let session = page.session;
    assert_eq!(session.view().0, "");
    let probe = dna_shell::workbook::probe(session)["arrangement"].clone();
    assert_eq!(probe["locked"], true);
    assert_eq!(probe["notes"][0], "revision · A deployment needs a revision");
    assert!(session.command("view.classic").is_err());
    session.command("arrange.retry").unwrap();
    assert_eq!(session.command("arrange.close-window").is_err(), true);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_95izh__settings_that_cannot_be_read_open_default_and_can_be_reset() {
    let store = Store(Rc::new(RefCell::new(Some("{".into()))));
    let page = start(Ok(None), &store);
    assert_eq!((page.session.view().0, offered(page.session).len()), ("classic".into(), 6));
    assert!(matches!(arrange::condition(page.session), (Condition::Unreadable(_), false)));
    assert!(page.session.command("arrange.repair-settings").is_err());
    page.session.command("arrange.reset-settings").unwrap();
    assert_eq!(arrange::condition(page.session), (Condition::Saved, false));
}
