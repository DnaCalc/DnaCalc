//! U0.20 (dc-z6mj9): a person's own view documents in a window, two at a time, against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{ViewId, ViewManifest};
use dna_kit::arrange::{self, Startup};
use dna_kit::commands::{CommandId, Invocation};
use dna_kit::{Focus, Session, Slot};
use dna_skin_runtime::workspace::{SettingsStore, Workspace};
use leptos::prelude::*;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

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

fn blank() -> HostSession {
    HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default()).unwrap()
}

fn open(store: &Store) -> Page {
    Page::started(
        blank(),
        |registry| {
            dna_view_classic::install(registry);
            dna_view_notebook::install(registry);
            dna_view_custom::install(registry);
        },
        Startup { settings: Some(Box::new(store.clone())), ..Startup::default() },
    )
}

/// Two of these differ in what the same key and the same local names do, and in their look.
fn sheet(id: &str, name: &str, runs: &str, base: &str) -> ViewManifest {
    serde_json::from_value(json!({
        "schema": "dna.view/1", "id": id, "name": name,
        "stage": { "id": "main", "block": "grid" },
        "chrome": {
            "toolbars": [{ "id": "bar", "label": "Bar", "items": [
                { "id": "go", "kind": "button", "label": "Go", "command": "skin.go" },
            ] }],
            "bridge": ["formula-bar"], "status": ["mode"],
        },
        "keymap": { "profile": "excel-365-win-en-us", "bindings": [
            { "chord": "Ctrl+J", "when": "mode:ready", "command": "skin.go" },
        ] },
        "theme": { "base": base, "density": "working" },
        "commands": [{ "id": "skin.go", "label": "Go", "steps": [[runs, null]] }],
    }))
    .unwrap()
}

fn id(view: &str) -> ViewId {
    ViewId(view.into())
}

fn show(session: Session, view: &str) -> bool {
    session.run(&Invocation { command: CommandId::new("view.show"), args: json!({ "id": view }) }).is_ok()
}

fn own_commands(session: Session) -> Vec<String> {
    session.command_descriptors().into_iter().map(|command| command.id).filter(|id| id.contains('/')).collect()
}

fn look(page: &Page) -> (bool, bool) {
    let at = page.at(1, 1);
    let format = page::format_of(page, calc_skin::grid::Area(at, at)).common;
    (format.bold == Some(true), format.italic == Some(true))
}

/// The exit of U0.20.
/// Native-only: edits through the real workbook service.
#[test]
fn dc_z6mj9__two_views_with_the_same_names_stand_side_by_side_and_stay_apart() {
    let store = Store::default();
    let page = open(&store);
    let session = page.session;
    let watches = session.open_watches();
    arrange::install_view(session, sheet("custom.one", "One", "grid.bold", "cockpit-light")).unwrap();
    arrange::install_view(session, sheet("custom.two", "Two", "grid.italic", "cockpit-dark")).unwrap();
    assert!(show(session, "custom.one"));
    session.open_companion(id("custom.two")).unwrap();
    assert_eq!((session.staged(Slot::Stage), session.staged(Slot::Companion)), (Some(id("custom.one")), Some(id("custom.two"))));
    assert_ne!(session.view_look(&id("custom.one")), session.view_look(&id("custom.two")));

    // The same key, and only the view with the focus answers it.
    assert_eq!(session.view(), id("custom.two"));
    assert!(page.press("Ctrl+J", Focus::Stage));
    assert_eq!(look(&page), (false, true));
    assert!(session.run(&Invocation::of("custom.one/skin.go".into())).is_err());
    session.focus_slot(Slot::Stage);
    assert!(page.press("Ctrl+J", Focus::Stage));
    assert_eq!(look(&page), (true, true));

    // One selection, one draft and one history: typed in one, entered and undone in the other.
    page.press("7", Focus::Stage);
    session.focus_slot(Slot::Companion);
    assert_eq!(session.edit().map(|draft| draft.text), Some("7".into()));
    page.press("Enter", Focus::Editor);
    assert_eq!(page.shown(page.at(1, 1)), "7");
    session.focus_slot(Slot::Stage);
    page.press("Ctrl+Z", Focus::Stage);
    assert_eq!(page.shown(page.at(1, 1)), "");

    // A press in the other view enters what was typed first.
    page.press("8", Focus::Stage);
    session.take_focus(Slot::Companion);
    page.settle();
    assert_eq!((page.shown(page.at(1, 1)), session.view()), ("8".into(), id("custom.two")));

    // Each mount keeps its own state, and finds it again after a switch.
    #[derive(Clone, Copy, Default)]
    struct Scroll(RwSignal<u32>);
    session.in_slot(Slot::Stage).mounted::<Scroll>().0.set(40);
    assert_eq!(session.in_slot(Slot::Companion).mounted::<Scroll>().0.get_untracked(), 0);
    session.focus_slot(Slot::Stage);
    assert_eq!(session.mounted::<Scroll>().0.get_untracked(), 40);
    assert!(show(session, "classic") && show(session, "custom.one"));
    assert_eq!(session.mounted::<Scroll>().0.get_untracked(), 40);

    // A new name redraws nothing. A new definition takes over its keys and leaves no handler behind.
    let drawn = session.view_revision(&id("custom.one"));
    arrange::install_view(session, sheet("custom.one", "First", "grid.bold", "cockpit-light")).unwrap();
    assert_eq!((session.view_title(&id("custom.one")), session.view_revision(&id("custom.one"))), ("First".into(), drawn));
    let count = session.command_descriptors().len();
    arrange::install_view(session, sheet("custom.one", "First", "grid.underline", "cockpit-light")).unwrap();
    assert_ne!(session.view_revision(&id("custom.one")), drawn);
    assert_eq!(session.command_descriptors().len(), count);
    let before = look(&page);
    assert!(page.press("Ctrl+J", Focus::Stage));
    assert_eq!(look(&page), before);

    // A document that cannot open changes nothing.
    let mut broken = sheet("custom.one", "Broken", "no.such-command", "cockpit-light");
    assert!(arrange::install_view(session, broken.clone()).is_err());
    broken.id = id("custom.classic");
    assert!(arrange::install_view(session, broken).is_err());
    assert_eq!(session.view_title(&id("custom.one")), "First");
    assert_eq!(own_commands(session), ["custom.one/skin.go", "custom.two/skin.go"]);

    // The draft outlives the view it was typed in, on the stage and beside it.
    page.press("9", Focus::Stage);
    arrange::remove_view(session, &id("custom.one")).unwrap();
    assert_eq!((session.view(), session.edit().map(|draft| draft.text)), (id("classic"), Some("9".into())));
    session.focus_slot(Slot::Companion);
    arrange::remove_view(session, &id("custom.two")).unwrap();
    assert_eq!((session.view(), session.staged(Slot::Companion)), (id("classic"), None));
    page.press("Enter", Focus::Editor);
    assert_eq!(page.shown(page.at(1, 1)), "9");
    assert!(own_commands(session).is_empty());
    assert!(!show(session, "custom.one"));
    page.settle();
    assert_eq!(session.open_watches(), watches);
    assert!(Workspace::parse(store.0.borrow().as_ref().unwrap()).unwrap().views.is_empty());
}

/// Native-only: opens windows on the real workbook service.
#[test]
fn dc_z6mj9__a_saved_view_is_there_when_the_window_opens_again() {
    let store = Store::default();
    let first = open(&store);
    arrange::install_view(first.session, sheet("custom.one", "One", "grid.bold", "cockpit-light")).unwrap();
    drop(first);
    let page = open(&store);
    let session = page.session;
    assert!(session.arrangement().unwrap().offers(&id("custom.one")));
    assert!(show(session, "custom.one"));
    assert!(session.layout().places("grid") && session.layout().places("print-preview"));
    assert_eq!(dna_shell::workbook::strip::layout(session, &id("custom.one")).unwrap().items.len(), 1);
    // A view cannot stand beside itself, and one that is not there cannot stand anywhere.
    assert!(session.open_companion(id("custom.one")).is_err());
    assert!(session.open_companion(id("custom.none")).is_err());
    // Switching to the view beside the stage moves the focus, not the view.
    session.open_companion(id("classic")).unwrap();
    session.focus_slot(Slot::Stage);
    session.show(id("classic"));
    assert_eq!((session.focused_slot(), session.staged(Slot::Stage)), (Slot::Companion, Some(id("custom.one"))));
    session.close_companion();
    assert_eq!(session.view(), id("custom.one"));
}

/// Native-only: types through the real workbook service.
#[test]
fn dc_z6mj9__keys_typed_before_a_switch_arrive_before_it() {
    let store = Store::default();
    let page = open(&store);
    let session = page.session;
    let key = |key: &str| dna_kit::KeyInput {
        key: key.into(), ctrl: false, alt: false, shift: false, meta: false, alt_graph: false, composing: false,
    };
    // Faster than the workbook answers: 1, Enter, 2, Enter, then another view.
    session.key(&key("1"), Focus::Stage);
    for typed in ["Enter", "2", "Enter"] {
        session.key(&key(typed), Focus::Editor);
    }
    session.show(id("notebook"));
    page.settle();
    assert_eq!((page.shown(page.at(1, 1)), page.shown(page.at(2, 1))), ("1".into(), "2".into()));
    assert_eq!(session.view(), id("notebook"));
}

/// Native-only: types through the real workbook service.
#[test]
fn dc_z6mj9__a_notebook_draft_is_held_when_the_focus_leaves_it() {
    let page = open(&Store::default());
    let session = page.session;
    session.show(id("notebook"));
    session.open_companion(id("classic")).unwrap();
    session.focus_slot(Slot::Stage);
    session.begin_edit(page.at(3, 1), Some("=1+1".into()));
    session.take_focus(Slot::Companion);
    page.settle();
    assert_eq!((session.edit(), session.held_edits()), (None, 1));
    assert_eq!(page.shown(page.at(3, 1)), "");
    assert_eq!(session.held_edit(page.at(3, 1)).unwrap().text, "=1+1");
}
