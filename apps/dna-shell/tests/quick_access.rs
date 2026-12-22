//! U2.05 (dc-sun2w): the Quick Access Toolbar's slots in a window, against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use dna_kit::arrange::{Startup, qat};
use dna_kit::commands::{CommandId, CommandSpec, Invocation, Scope, When};
use dna_kit::files::{self, Carrier};
use dna_kit::{Focus, Session};
use dna_skin_runtime::workspace::{SettingsStore, Workspace};
use serde_json::{Value, json};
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

fn open(store: &Store) -> Page {
    let workbook = HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let page = Page::started(
        workbook,
        |registry| {
            dna_view_classic::install(registry);
            dna_view_notebook::install(registry);
            dna_view_custom::install(registry);
        },
        Startup { settings: Some(Box::new(store.clone())), ..Startup::default() },
    );
    files::serve(page.session, Carrier {
        program: None,
        read: Rc::new(|_, done| done(Ok(Vec::new()))),
        choose: Rc::new(|| Ok(())),
        download: Rc::new(|_, _| Ok(())),
    });
    page
}

/// What shows, as `digit:command`, with `|` for a separator.
fn shown(session: Session) -> Vec<String> {
    let probe = dna_shell::workbook::probe(session);
    probe["quick_access"]["slots"].as_array().unwrap().iter().map(|slot| {
        if slot["separator"] == true {
            "|".to_owned()
        } else {
            format!("{}:{}", slot["tip"].as_str().unwrap_or("-"), slot["command"].as_str().unwrap())
        }
    }).collect()
}

fn run(page: &Page, command: &'static str, args: Value) -> Result<(), String> {
    let done = page.session.run(&Invocation { command: CommandId::new(command), args }).map_err(|error| format!("{error:?}"));
    page.settle();
    done
}

fn enter(page: &Page, row: u32, text: &str) {
    let at = page.at(row, 1);
    page.session.select_cell(at);
    page.settle();
    page.session.begin_edit(at, Some(text.into()));
    page.session.commit_edit();
    page.settle();
}

/// The digits that Alt offers for the toolbar, with the label each shows.
fn digits(page: &Page) -> Vec<(String, String)> {
    assert!(page.press("F10", Focus::Stage));
    let tips = page.session.key_tip_choices().into_iter()
        .filter(|choice| choice.keys.len() == 1 && choice.keys.chars().all(|key| key.is_ascii_digit()))
        .map(|choice| (choice.keys.clone(), page.session.key_tip_label(&choice.tip)))
        .collect();
    assert!(page.press("Escape", Focus::Stage));
    tips
}

/// The exit of U2.05, as far as it can be seen without Excel beside it.
/// Native-only: edits through the real workbook service.
#[test]
fn dc_sun2w__redo_first_a_separator_and_a_hidden_action_move_the_digits_with_them() {
    let store = Store::default();
    let page = open(&store);
    let session = page.session;
    page.settle();
    assert_eq!(shown(session), ["1:file.save", "2:edit.undo", "3:edit.redo"]);
    assert_eq!(digits(&page), [("1".into(), "Save".to_owned()), ("2".into(), "Undo".into()), ("3".into(), "Redo".into())]);
    assert_eq!(store.0.borrow().as_deref(), None, "nothing is saved until the person changes it");

    // Alt, 2 undoes: the digit runs what stands second.
    enter(&page, 1, "7");
    assert_eq!(page.shown(page.at(1, 1)), "7");
    for key in ["F10", "2"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "");

    // Redo to the first place, a separator after it, Save hidden.
    run(&page, "qat.move", json!({ "key": "redo", "to": 0 })).unwrap();
    run(&page, "qat.separator", json!({ "at": 1 })).unwrap();
    assert_eq!(shown(session), ["1:edit.redo", "|", "2:file.save", "3:edit.undo"]);
    run(&page, "qat.hide", json!({ "key": "save" })).unwrap();
    assert_eq!(shown(session), ["1:edit.redo", "|", "2:edit.undo"]);
    assert_eq!(digits(&page), [("1".into(), "Redo".to_owned()), ("2".into(), "Undo".into())]);
    // By keyboard: Alt, 1 is Redo now and puts the 7 back; Alt, 2 takes it away again.
    for key in ["F10", "1"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "7");
    for key in ["F10", "2"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "");
    // Ctrl+Z and Ctrl+Y do not come from the toolbar: with Undo removed from it they still work.
    run(&page, "qat.remove", json!({ "key": "undo" })).unwrap();
    assert_eq!(shown(session), ["1:edit.redo"]);
    assert!(page.press("Ctrl+y", Focus::Stage));
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "7");
    assert!(page.press("Ctrl+z", Focus::Stage));
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "");

    // It is saved with the person's views, and a window that opens later has it.
    let saved = Workspace::parse(store.0.borrow().as_ref().unwrap()).unwrap();
    assert_eq!(saved.qat.as_ref().map(|toolbar| toolbar.placements.len()), Some(3));
    let later = open(&store);
    later.settle();
    assert_eq!(shown(later.session), ["1:edit.redo"]);
    run(&later, "qat.show", json!({ "key": "save" })).unwrap();
    assert_eq!(shown(later.session), ["1:edit.redo", "|", "2:file.save"]);
    // Refusals change nothing.
    assert!(run(&later, "qat.move", json!({ "key": "gone", "to": 0 })).is_err());
    assert!(run(&later, "qat.add", json!({ "command": "no.such-command" })).is_err());
    assert!(run(&later, "qat.position", json!("left")).is_err());
    assert_eq!(shown(later.session), ["1:edit.redo", "|", "2:file.save"]);
    run(&later, "qat.position", json!("below")).unwrap();
    assert_eq!(dna_shell::workbook::probe(later.session)["quick_access"]["position"], "below");
    run(&later, "qat.reset", Value::Null).unwrap();
    assert_eq!(shown(later.session), ["1:file.save", "2:edit.undo", "3:edit.redo"]);
    assert_eq!(dna_shell::workbook::probe(later.session)["quick_access"]["position"], "above");
}

/// Native-only: replaces the workbook through the real workbook service.
#[test]
fn dc_sun2w__a_workbooks_own_places_go_with_it_and_a_providers_with_the_provider() {
    let store = Store::default();
    let page = open(&store);
    let session = page.session;
    page.settle();
    run(&page, "qat.move", json!({ "key": "redo", "to": 0 })).unwrap();
    // An add-in's command, placed for this workbook alone, and Bold placed for the person.
    let mut contributed = CommandSpec {
        id: CommandId::new("acme.refresh"),
        label: "Refresh prices".into(),
        enabled: When::ALWAYS,
        state: None,
        about: Default::default(),
    };
    contributed.about.scope = Scope::Contribution("acme.addin".into());
    session.register(contributed, |_| Ok(()));
    run(&page, "qat.add", json!({ "command": "acme.refresh", "book": true })).unwrap();
    run(&page, "qat.add", json!({ "command": "grid.bold", "book": true })).unwrap();
    assert_eq!(shown(session), ["1:edit.redo", "2:file.save", "3:edit.undo", "4:acme.refresh", "5:grid.bold"]);
    assert_eq!(qat::book_places(session).len(), 2);
    assert_eq!(digits(&page)[3], ("4".into(), "Refresh prices".to_owned()));

    // The provider goes: its place is not shown and the digits close up. It comes back with the provider.
    assert_eq!(session.remove_contributed_commands("acme.addin"), 1);
    assert_eq!(shown(session), ["1:edit.redo", "2:file.save", "3:edit.undo", "4:grid.bold"]);

    // Another workbook: the workbook's own places are gone, the person's order is as it was, and the history
    // is the new workbook's.
    enter(&page, 1, "7");
    let before = session.stamp().unwrap().workbook;
    run(&page, files::NEW, Value::Null).unwrap();
    run(&page, "file.replace-workbook", Value::Null).unwrap();
    assert_ne!(session.stamp().unwrap().workbook, before);
    assert_eq!(shown(session), ["1:edit.redo", "2:file.save", "3:edit.undo"]);
    assert!(qat::book_places(session).is_empty());
    enter(&page, 2, "9");
    for key in ["F10", "3"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    page.settle();
    assert_eq!((page.shown(page.at(1, 1)), page.shown(page.at(2, 1))), (String::new(), String::new()));
    // Nothing of the workbook's places went into the person's saved settings.
    let saved = Workspace::parse(store.0.borrow().as_ref().unwrap()).unwrap();
    assert!(saved.qat.unwrap().placements.iter().all(|place| place.command != "acme.refresh" && place.command != "grid.bold"));
}

/// Native-only: mounts views on the real workbook service.
#[test]
fn dc_sun2w__a_view_without_the_windows_ribbon_has_no_toolbar_and_no_digits() {
    let store = Store::default();
    let page = open(&store);
    let session = page.session;
    page.settle();
    assert_eq!(shown(session).len(), 3);
    session.request_view(calc_skin::ViewId("notebook".into()), dna_kit::session::ViewCause::Person).unwrap();
    page.settle();
    assert_eq!(shown(session), Vec::<String>::new());
    assert!(qat::at_tip(session, "1").is_none());
}

/// Past the ninth command the keys are two: Alt, 0, 9 runs the tenth, as Excel shows it (dc-sun2w's answers).
/// Native-only: edits through the real workbook service.
#[test]
fn dc_sun2w__the_tenth_command_runs_by_alt_zero_nine() {
    let store = Store::default();
    let page = open(&store);
    let session = page.session;
    page.settle();
    for n in 0..7 {
        run(&page, "qat.add", json!({ "command": "grid.bold", "args": n })).unwrap();
    }
    run(&page, "qat.move", json!({ "key": "undo", "to": 99 })).unwrap();
    let slots = shown(session);
    assert_eq!(slots.len(), 10);
    assert_eq!((slots[0].as_str(), slots[1].as_str(), slots[8].as_str(), slots[9].as_str()), ("1:file.save", "2:edit.redo", "9:grid.bold", "0 9:edit.undo"));

    // Alt shows 0 for what is behind it; 0 then shows 9 for Undo.
    assert!(page.press("F10", Focus::Stage));
    let first: Vec<(String, String)> = session.key_tip_choices().into_iter()
        .filter(|choice| choice.keys.starts_with('0'))
        .map(|choice| (choice.keys.clone(), session.key_tip_label(&choice.tip)))
        .collect();
    assert_eq!(first, [("0 9".to_owned(), "Undo".to_owned())]);
    assert!(page.press("Escape", Focus::Stage));

    enter(&page, 1, "7");
    assert_eq!(page.shown(page.at(1, 1)), "7");
    for key in ["F10", "0", "9"] {
        assert!(page.press(key, Focus::Stage), "{key}");
    }
    page.settle();
    assert_eq!(page.shown(page.at(1, 1)), "", "Alt, 0, 9 ran Undo");
    assert_eq!(session.key_tip_path(), None, "the tips are away after the command");
}
