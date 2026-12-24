//! U0.27 (dc-x7czy): new views from Retro, the Excel ribbon and a blank page, against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::{ViewId, ViewManifest};
use dna_kit::arrange;
use dna_kit::commands::Invocation;
use dna_kit::{Focus, Session};
use dna_skin_runtime::ribbon::RibbonProfile;
use dna_skin_runtime::starters::Starter;
use serde_json::{Value, json};
use std::sync::Arc;

#[allow(dead_code)]
mod page;
use page::Page;

const KEEP: &str = "arrange.keep-suggestion-for-me";

fn start() -> Page {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    Page::with_registry(book, |registry| {
        dna_view_classic::install(registry);
        dna_view_explorer::install_docked(registry);
        dna_view_custom::install(registry);
    })
}

fn run(page: &Page, command: &str, args: Value) -> Result<(), String> {
    let done = page.session.run(&Invocation { command: command.into(), args }).map_err(|refused| format!("{refused:?}"));
    page.settle();
    done
}

fn all(page: &Page, commands: &[(&str, Value)]) {
    for (command, args) in commands {
        run(page, command, args.clone()).unwrap_or_else(|refused| panic!("{command}: {refused}"));
    }
}

fn document(session: Session, view: &str) -> ViewManifest {
    session.view_document(&ViewId(view.into())).unwrap_or_else(|| panic!("no view {view}")).source.clone()
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_x7czy__three_starting_points_give_three_views_that_stand_alone() {
    let page = start();
    let session = page.session;
    // A name holds while another starting point is chosen, and the ID follows it.
    all(&page, &[
        ("studio.new-view", Value::Null), ("studio.name-view", json!("My Ribbon")), ("studio.new-view", json!("excel-ribbon")),
        ("studio.try-on", Value::Null), (KEEP, Value::Null),
        ("studio.new-view", json!("blank")), ("studio.try-on", Value::Null), (KEEP, Value::Null),
        ("studio.new-view", Value::Null), ("studio.try-on", Value::Null), (KEEP, Value::Null),
        ("studio.new-view", json!("excel-ribbon")), ("studio.name-view", json!("My Ribbon")), ("studio.try-on", Value::Null), (KEEP, Value::Null),
    ]);
    assert_eq!(session.view().0, "custom.my-ribbon-2");
    let excel = RibbonProfile::excel().snapshot();
    let first = document(session, "custom.my-ribbon");
    assert_eq!((first.name.as_str(), first.chrome.ribbon.as_ref()), ("My Ribbon", Some(&excel)));
    assert_eq!(document(session, "custom.blank").pages.len(), 1);
    assert_eq!(document(session, "custom.retro"), Starter::Retro.view(ViewId("custom.retro".into())));

    // A changed copy is the only one that changes.
    let mut changed = first;
    let ribbon = changed.chrome.ribbon.as_mut().unwrap();
    ribbon.tabs[1].items.reverse();
    changed.name = "Turned".into();
    all(&page, &[("studio.edit-view", json!("custom.my-ribbon"))]);
    all(&page, &[("studio.try-on", json!(serde_json::to_string(&changed).unwrap())), (KEEP, Value::Null)]);
    assert_eq!(document(session, "custom.my-ribbon"), changed);
    assert_eq!(document(session, "custom.my-ribbon-2").chrome.ribbon.as_ref(), Some(&excel));
    assert_eq!(RibbonProfile::excel().snapshot(), excel);
    // A view that is there keeps its ID under another name.
    all(&page, &[("studio.edit-view", json!("custom.blank")), ("studio.name-view", json!("Loans")), ("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    assert_eq!((session.view().0.as_str(), document(session, "custom.blank").name.as_str()), ("custom.blank", "Loans"));
    assert!(run(&page, "studio.name-view", json!("  ")).is_err());
    assert!(run(&page, "studio.new-view", json!("sheet")).is_err());
    assert!(run(&page, "studio.edit-view", json!("classic")).unwrap_err().contains("no document"));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_x7czy__cancel_leaves_no_view_and_no_name_behind() {
    let page = start();
    let before = page.session.arrangement();
    all(&page, &[("studio.new-view", json!("blank")), ("studio.name-view", json!("Gone")), ("studio.close", Value::Null)]);
    assert_eq!(page.session.arrangement(), before);
    all(&page, &[("studio.new-view", json!("blank")), ("studio.try-on", Value::Null)]);
    assert_eq!(page.session.view().0, "custom.blank");
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_x7czy__a_view_takes_the_new_excel_ribbon_only_when_asked() {
    let page = start();
    let session = page.session;
    let mut older = Starter::ExcelRibbon.view(ViewId("custom.older".into()));
    let ribbon = older.chrome.ribbon.as_mut().unwrap();
    ribbon.tabs.pop();
    ribbon.revision = Some("0000000000000000".into());
    arrange::install_view(session, older.clone()).unwrap();
    session.show(ViewId("custom.older".into()));
    page.settle();
    let menu = || dna_shell::workbook::probe(session)["view_menu"].to_string();
    assert!(menu().contains("Take the new Excel ribbon"), "{}", menu());
    assert_eq!(document(session, "custom.older"), older);
    all(&page, &[("studio.renew-ribbon", Value::Null)]);
    assert_eq!(document(session, "custom.older"), older, "nothing changes before it is tried on");
    all(&page, &[("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    assert_eq!(document(session, "custom.older").chrome.ribbon, Some(RibbonProfile::excel().snapshot()));
    assert!(!menu().contains("Take the new Excel ribbon"));
    assert!(run(&page, "studio.renew-ribbon", Value::Null).is_err());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_x7czy__the_keys_after_alt_are_those_of_the_ribbon_in_use() {
    let page = start();
    let session = page.session;
    let mut own = Starter::ExcelRibbon.view(ViewId("custom.keys".into()));
    own.chrome.ribbon.as_mut().unwrap().tabs[1].keytip = Some("Z".into());
    arrange::install_view(session, own).unwrap();
    session.show(ViewId("custom.keys".into()));
    page.settle();
    for key in ["F10", "z", "1"] {
        page.press(key, Focus::Stage);
        page.settle();
    }
    let bold = || page::format_of(&page, calc_skin::grid::Area(page.at(1, 1), page.at(1, 1))).common.bold;
    assert_eq!(bold(), Some(true));
    session.show(ViewId("classic".into()));
    page.settle();
    for key in ["F10", "h", "1"] {
        page.press(key, Focus::Stage);
        page.settle();
    }
    assert_eq!(bold(), Some(false));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_1eqyi__retro_stands_with_the_grid_and_a_view_is_copied_under_a_new_name() {
    let page = start();
    let session = page.session;
    let labels = || {
        let menu = dna_shell::workbook::probe(session)["view_menu"].clone();
        let entries: Vec<String> = menu["entries"].as_array().unwrap().iter().map(|entry| entry["label"].as_str().unwrap().to_owned()).collect();
        (menu["label"].as_str().unwrap().to_owned(), entries)
    };
    all(&page, &[("studio.new-view", json!("blank")), ("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    all(&page, &[("view.show", json!({ "id": "custom.retro" }))]);
    // Retro comes with DNA Calc and stands directly after the grid. The names are the ones on trial.
    let (title, entries) = labels();
    assert_eq!((title.as_str(), &entries[..3]), ("Grid - Retro", &["Grid".to_owned(), "Grid - Retro".into(), "Blank".into()][..]));
    assert!(entries.contains(&"Customize Grid - Retro".to_owned()), "{entries:?}");

    // What came with DNA Calc is changed in a copy, which has its own name and ID, and the view it started as is as it was.
    all(&page, &[("studio.copy-view", Value::Null), ("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    assert_eq!(session.view().0, "custom.retro-copy");
    let (retro, copy) = (document(session, "custom.retro"), document(session, "custom.retro-copy"));
    assert_eq!(copy.name, "Retro copy");
    assert_eq!(ViewManifest { id: retro.id.clone(), name: retro.name.clone(), ..copy }, retro);
    assert_eq!(labels().0, "Retro copy");

    // The grid's copy is the view with Excel's ribbon as a document.
    all(&page, &[("view.classic", Value::Null), ("studio.copy-view", Value::Null), ("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    assert_eq!(session.view().0, "custom.excel-ribbon");
}
