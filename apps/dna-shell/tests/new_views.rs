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
    session.command("customize.open").unwrap();
    let offered = || dna_shell::workbook::probe(session)["customize"].to_string();
    assert!(offered().contains("Take the new Excel ribbon"), "{}", offered());
    assert_eq!(document(session, "custom.older"), older);
    all(&page, &[("studio.renew-ribbon", Value::Null)]);
    assert_eq!(document(session, "custom.older"), older, "nothing changes before it is tried on");
    all(&page, &[("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    assert_eq!(document(session, "custom.older").chrome.ribbon, Some(RibbonProfile::excel().snapshot()));
    session.command("customize.open").unwrap();
    assert!(!offered().contains("Take the new Excel ribbon"));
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
    // Retro comes with DNA Calc and is a look of the grid, so the list has the Grid once.
    let (title, entries) = labels();
    assert_eq!((title.as_str(), &entries[..3]), ("Grid", &["Grid".to_owned(), "Blank".into(), "Retro".into()][..]));
    let menu = dna_shell::workbook::probe(session)["view_menu"].clone();
    let customize = menu["entries"].as_array().unwrap().iter().find(|entry| entry["id"] == "views.customize").unwrap().clone();
    assert_eq!(customize["label"].as_str(), Some("Customize…"));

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

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_1eqyi__a_view_that_came_with_dna_calc_is_changed_in_place_and_undone() {
    let page = start();
    let session = page.session;
    let retro = ViewId("custom.retro".into());
    let came = document(session, "custom.retro");
    let offered = || session.arrangement().unwrap().resolved.stages().map(|id| id.0.clone()).collect::<Vec<_>>();
    let before = offered();
    assert!(!dna_kit::arrange::is_customized(session, &retro));
    assert!(run(&page, "arrange.undo-customization", json!("custom.retro")).is_err(), "nothing to undo yet");

    // The person's version stands in the place of the one that came, under the same ID and in the same place.
    let mut mine = came.clone();
    mine.chrome.menus.truncate(3);
    all(&page, &[
        ("view.show", json!({ "id": "custom.retro" })), ("studio.edit-view", Value::Null),
        ("studio.try-on", json!(serde_json::to_string(&mine).unwrap())), (KEEP, Value::Null),
    ]);
    assert_eq!((session.view(), document(session, "custom.retro"), offered()), (retro.clone(), mine.clone(), before.clone()));
    assert!(dna_kit::arrange::is_customized(session, &retro));

    // Manage views says so, and its Undo customization is a step of the draft: nothing changes before Apply.
    let rows = |session| dna_shell::workbook::probe(session)["arranging"]["rows"].clone();
    let customized = |rows: &Value| rows.as_array().unwrap().iter().filter(|row| row["customized"] == true).map(|row| row["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    all(&page, &[("arrange.open", Value::Null)]);
    assert_eq!(customized(&rows(session)), ["classic"]);
    dna_kit::arrange::editor::undo_customization(session, &retro).unwrap();
    page.settle();
    assert!(customized(&rows(session)).is_empty());
    assert_eq!(document(session, "custom.retro"), mine, "the draft is not applied yet");
    all(&page, &[("arrange.cancel", Value::Null)]);
    assert_eq!(document(session, "custom.retro"), mine);

    // The command undoes it at once, and the view is as it came, still on show.
    all(&page, &[("arrange.undo-customization", Value::Null)]);
    assert_eq!((session.view(), document(session, "custom.retro"), offered()), (retro.clone(), came.clone(), before));
    assert!(!dna_kit::arrange::is_customized(session, &retro));

    // A version equal to the one that came is no customization.
    all(&page, &[("studio.edit-view", Value::Null), ("studio.try-on", json!(serde_json::to_string(&came).unwrap())), (KEEP, Value::Null)]);
    assert!(!dna_kit::arrange::is_customized(session, &retro));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_1eqyi__the_model_map_is_copied_changed_in_place_and_put_back() {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    let page = Page::with_registry(book, |registry| {
        dna_view_classic::install(registry);
        dna_view_map::install(registry);
        dna_view_custom::install(registry);
    });
    let session = page.session;
    let map = ViewId("map".into());
    let offered = || session.arrangement().unwrap().resolved.stages().map(|id| id.0.clone()).collect::<Vec<_>>();
    let before = offered();
    // The Model map is DNA Calc's code until somebody changes it: it has no document in the window, and one to
    // start from.
    let came = arrange::as_it_came(session, &map).expect("the Model map has a document to start from");
    // Its tools stand in the work area, so the document has no toolbar.
    assert_eq!((came.stage.block.as_str(), came.chrome.toolbars.len()), ("model-map", 0));
    assert!(session.view_document(&map).is_none() && !arrange::is_customized(session, &map));

    // A new view that starts as it: the same work area under a name of its own, with the map's commands.
    all(&page, &[("view.show", json!({ "id": "map" })), ("studio.copy-view", Value::Null), ("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    let copy = ViewId("custom.model-map-copy".into());
    assert_eq!(session.view(), copy);
    assert_eq!(document(session, &copy.0).stage.block, "model-map");
    assert!(session.offers_command("map.connections"), "the work area brings its commands to the copy");
    all(&page, &[("map.connections", Value::Null)]);
    assert_eq!(offered().len(), before.len() + 1);

    // The Model map itself, changed: the person's version stands in its place, once in the list.
    let mut mine = came.clone();
    mine.chrome.toolbars = serde_json::from_value(json!([{ "id": "tools", "label": "Model map", "items": [
        { "id": "in", "kind": "button", "label": "One level in", "command": "map.drill" },
        { "id": "out", "kind": "button", "label": "One level out", "command": "map.back" },
    ] }])).unwrap();
    all(&page, &[
        ("view.show", json!({ "id": "map" })), ("studio.edit-view", Value::Null),
        ("studio.try-on", json!(serde_json::to_string(&mine).unwrap())), (KEEP, Value::Null),
    ]);
    assert_eq!((session.view(), document(session, "map")), (map.clone(), mine.clone()));
    assert!(arrange::is_customized(session, &map));
    assert_eq!(offered().iter().filter(|id| *id == "map").count(), 1);
    assert!(session.offers_command("map.connections"));

    // Undo customization: DNA Calc's own Model map again.
    all(&page, &[("arrange.undo-customization", Value::Null)]);
    assert!(session.view_document(&map).is_none() && !arrange::is_customized(session, &map));
    assert_eq!(session.view(), map);
    assert!(session.offers_command("map.connections"));

    // Manage views has one row for it, though it is a view of the code and has a document as it came.
    all(&page, &[("arrange.open", Value::Null)]);
    // Also when the list leaves it out and it stands below, to be added.
    arrange::editor::follow(session, Some(calc_skin::Arrangement::classic_only())).unwrap();
    page.settle();
    let rows = dna_shell::workbook::probe(session)["arranging"]["rows"].clone();
    let ids: Vec<&str> = rows.as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids.iter().filter(|id| **id == "map").count(), 1, "{ids:?}");
    all(&page, &[("arrange.cancel", Value::Null)]);

    // A view of DNA Calc's own with no document to go back to cannot be replaced by a file.
    let mut inspector = came.clone();
    inspector.id = ViewId("inspector".into());
    assert!(arrange::install_view(session, inspector).is_err());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_1eqyi__the_notebook_is_changed_in_place_with_its_keys_and_put_back() {
    let book =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    let page = Page::with_registry(book, |registry| {
        dna_view_classic::install(registry);
        dna_view_notebook::install(registry);
        dna_view_custom::install(registry);
    });
    let session = page.session;
    let notebook = ViewId("notebook".into());
    let came = arrange::as_it_came(session, &notebook).expect("the Notebook has a document to start from");
    assert_eq!((came.stage.block.as_str(), came.chrome.toolbars[0].items.len()), ("notebook", 5));
    // A document knows one key profile; the Notebook's own keys go with its work area.
    assert_eq!(came.keymap.as_ref().unwrap().profile, dna_skin_runtime::view::PROFILE);
    all(&page, &[("view.show", json!({ "id": "notebook" }))]);
    assert_eq!(dna_shell::workbook::probe(session)["mode"], "Command");
    assert!(session.view_document(&notebook).is_none());

    // The Notebook itself, changed: the person's version stands in its place and takes keys as before.
    let mut mine = came.clone();
    mine.chrome.toolbars[0].items.truncate(2);
    all(&page, &[("studio.edit-view", Value::Null), ("studio.try-on", json!(serde_json::to_string(&mine).unwrap())), (KEEP, Value::Null)]);
    assert_eq!((session.view(), document(session, "notebook")), (notebook.clone(), mine.clone()));
    assert!(arrange::is_customized(session, &notebook));
    assert_eq!(dna_shell::workbook::probe(session)["mode"], "Command");
    assert!(session.offers_command("notebook.inserter"));
    all(&page, &[("notebook.inserter", Value::Null), ("notebook.inserter", Value::Null)]);

    // A copy of it under a name of its own takes the same keys, since it places the same work area.
    all(&page, &[("studio.copy-view", Value::Null), ("studio.try-on", Value::Null), (KEEP, Value::Null)]);
    let copy = session.view();
    assert!(copy.0.starts_with("custom."), "{copy:?}");
    assert_eq!(document(session, &copy.0).stage.block, "notebook");
    assert_eq!(dna_shell::workbook::probe(session)["mode"], "Command");

    // Classic stays a worksheet for typing.
    all(&page, &[("view.show", json!({ "id": "classic" }))]);
    assert_eq!(dna_shell::workbook::probe(session)["mode"], "Ready");

    // Undo customization: DNA Calc's own Notebook again.
    all(&page, &[("view.show", json!({ "id": "notebook" })), ("arrange.undo-customization", Value::Null)]);
    assert!(session.view_document(&notebook).is_none() && !arrange::is_customized(session, &notebook));
    assert_eq!(session.view(), notebook);
    assert_eq!(dna_shell::workbook::probe(session)["mode"], "Command");
}

/// The program's side of an add-in that is there already: it hears the presses.
struct Pressed(Vec<(String, calc_skin_host::RibbonPress)>);

impl calc_skin_host::AddinProvider for Pressed {
    fn browse(&mut self) -> Result<Option<calc_skin::AddinSummary>, String> {
        Ok(None)
    }
    fn load(&mut self, _: calc_skin_host::AddinLoad<'_>) -> calc_skin_host::AddinLoaded {
        unreachable!()
    }
    fn unload(&mut self, _: &calc_skin::AddinSummary) -> calc_skin_host::AddinUnloaded {
        calc_skin_host::AddinUnloaded::Unloaded { notes: Vec::new() }
    }
    fn press(&mut self, addin: &calc_skin::AddinSummary, press: &calc_skin_host::RibbonPress, _: calc_skin::WorkbookId) -> Result<(), String> {
        self.0.push((addin.label.clone(), press.clone()));
        Ok(())
    }
}

/// Native-only: mounts the shell on the real workbook service. An add-in's tab stands on the ribbon with keys of its own, its
/// group for the Home tab stands there, and both go with the add-in.
#[test]
fn dc_gm23w__an_add_ins_buttons_are_on_the_ribbon_while_it_is_loaded() {
    use calc_skin::{AddinCommand, AddinFeatures, AddinKind, AddinOrigin, AddinState, AddinSummary, ContributedControl, Invocation as How, SurfaceValue};
    use dna_kit::addin_ribbon::{shown, with_addins};
    let page = start();
    let session = page.session;
    let desk = calc_skin_host::AddinDesk::new(calc_skin_host::page_addin_routes());
    page.host.offer_addins(desk.clone());
    desk.set(AddinSummary {
        windows_compatibility: None,
        security: None,
        id: "/home/me/Sales.xll".into(),
        kind: AddinKind::Xll,
        label: "Sales".into(),
        state: AddinState::Loaded,
        origin: AddinOrigin::File,
        place: "/home/me/Sales.xll".into(),
        features: AddinFeatures::default(),
        approval: None,
        error: None,
        notes: Vec::new(),
    });
    let xml = r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui"><ribbon><tabs>
        <tab id="sales" label="Sales"><group id="g" label="Work">
          <button id="go" label="Go" size="large" onAction="Go"/>
          <toggleButton id="on" label="Follow" onAction="On"/>
          <dropDown id="day" label="Day" onAction="Day"><item id="mon" label="Monday"/><item id="tue" label="Tuesday"/></dropDown>
          <button id="off" label="Not now" enabled="false" onAction="Off"/><button id="gone" label="Hidden" visible="false"/>
        </group></tab>
        <tab idMso="TabHome"><group id="mine" label="Mine"><button id="here" label="Here" onAction="Here"/></group></tab>
        </tabs></ribbon><contextMenus>
        <contextMenu idMso="ContextMenuCell">
          <button id="first" label="First" insertBeforeMso="Cut" onAction="First"/>
          <button id="second" label="Second" insertBeforeMso="Cut" imageMso="Copy" onAction="Second"/>
          <button idMso="Copy" visible="false"/>
          <button id="late" label="Late" insertAfterMso="CellsInsertDialog" onAction="Late"/>
          <menuSeparator id="line"/>
          <menu id="more" label="More"><toggleButton id="tick" label="Tick" onAction="Tick"/>
            <menu id="deep" label="Deep"><button id="bottom" label="Bottom" onAction="Bottom"/></menu></menu>
          <menu id="none" label="None"/>
        </contextMenu>
        <contextMenu idMso="ContextMenuRow"><button id="row" label="For a row" onAction="Row"/></contextMenu>
        </contextMenus></customUI>"#;
    let mut ribbon = calc_skin_host::XllRibbon::default();
    ribbon.show(vec![calc_host::c_api_macros::RibbonText { xml: xml.into(), command: None }]).unwrap();
    desk.set_ribbon("/home/me/Sales.xll", ribbon.controls());
    page.settle();

    let home = RibbonProfile::excel().snapshot().tabs[1].clone();
    let tabs = || with_addins(&RibbonProfile::excel().id, std::slice::from_ref(&home), &shown(session));
    let [with_group, sales] = tabs().try_into().unwrap();
    assert_eq!((with_group.id.as_str(), sales.label.as_str()), (home.id.as_str(), "Sales"));
    let labels: Vec<_> = sales.items.iter().map(|node| node.label.as_str()).collect();
    assert_eq!(labels, ["Work", "Go", "Follow", "Day", "Not now"]);
    assert_eq!(with_group.items.last().unwrap().label, "Here");

    // Alt, the tab's key and the button's. The ribbon on the screen gives the session these keys; here none is drawn.
    let profile = &RibbonProfile::excel().id;
    let tips = dna_kit::addin_ribbon::tips(std::slice::from_ref(&home), &tabs());
    session.set_key_tips(session.view(), dna_kit::ribbon::key_tips_with(profile, tips).unwrap());
    let keys = |label: &str| {
        let node = sales.items.iter().find(|node| node.label == label).unwrap();
        ["F10".to_owned(), sales.keytip.clone().unwrap().to_lowercase(), node.keytip.clone().unwrap().to_lowercase()]
    };
    let mut heard = Pressed(Vec::new());
    let mut take = || {
        page.settle();
        desk.serve(&mut heard);
        page.settle();
        std::mem::take(&mut heard.0).into_iter().map(|(addin, press)| (addin, press.control, press.how)).collect::<Vec<_>>()
    };
    let press = |label: &str| {
        for key in keys(label) {
            page.press(&key, Focus::Stage);
            page.settle();
        }
    };
    press("Go");
    assert_eq!(take(), [("Sales".to_owned(), "0:go".to_owned(), How::Click)]);
    press("Follow");
    assert_eq!(take(), [("Sales".to_owned(), "0:on".to_owned(), How::Toggle(true))]);
    press("Not now");
    assert_eq!(take(), []);

    // The entries of the right-click menus, where they ask to be, and an entry deep in one of them.
    use dna_kit::{addin_menus, worksheet_menu::Row};
    let own = || [("classic.cut-cells", "Cut"), ("classic.copy-cells", "Copy"), ("classic.insert", "Insert…"), ("classic.delete", "Delete…")].map(|(command, label)| Row::new(command, label)).to_vec();
    let cell = addin_menus::with_addins(session, &["ContextMenuCell"], own());
    let labels: Vec<_> = cell.iter().map(|row| row.label.as_ref()).collect();
    assert_eq!(labels, ["First", "Second", "Cut", "Insert…", "Late", "Delete…", "", "More", "None"]);
    assert_eq!(cell.iter().filter(|row| row.takes_keys()).count(), 7, "neither the line nor the empty menu");
    let more = cell[7].added.clone().unwrap();
    let bottom = &more.children[1].children[0];
    assert!(addin_menus::run(session, &["ContextMenuCell"], &bottom.id));
    assert_eq!(take(), [("Sales".to_owned(), "0:bottom".to_owned(), How::Click)]);
    assert!(addin_menus::run(session, &["ContextMenuCell"], &more.children[0].id));
    assert_eq!(take(), [("Sales".to_owned(), "0:tick".to_owned(), How::Toggle(true))]);
    assert_eq!(addin_menus::with_addins(session, &["ContextMenuRow"], own()).last().unwrap().label, "For a row");
    assert_eq!(addin_menus::with_addins(session, &["ContextMenuColumn"], own()), own());
    assert!(!addin_menus::run(session, &["ContextMenuColumn"], &bottom.id));

    // What macros do to the same menu by the numbers that Office gives its entries.
    let entry = |id: &str, props: &[(&str, SurfaceValue)]| ContributedControl {
        id: id.into(), kind: "button".into(), action: None, children: Vec::new(),
        props: props.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect(),
    };
    let text = |text: &str| SurfaceValue::Text(text.into());
    let off = SurfaceValue::Boolean(false);
    desk.set_ribbon("/home/me/Sales.xll", vec![ContributedControl { kind: "contextMenu".into(), children: vec![
        entry("own-21", &[("officeId", text("21")), ("visible", off.clone())]),
        entry("own-19", &[("officeId", text("19")), ("enabled", off.clone())]),
        entry("5", &[("label", text("Stamp")), ("insertBeforeIds", text("21 999999 19")), ("faceId", text("19"))]),
        entry("6", &[("label", text("Row Height...")), ("officeId", text("541"))]),
        ContributedControl { kind: "separator".into(), ..entry("line-own-19", &[("insertBeforeIds", text("19"))]) },
        entry("7", &[("label", text("Chat")), ("officeId", text("44471"))]),
    ], ..entry("ContextMenuCell", &[]) }, ContributedControl { kind: "contextMenu".into(), children: Vec::new(), ..entry("ContextMenuRow", &[("enabled", off)]) }]);
    page.settle();
    let cell = addin_menus::with_addins(session, &["ContextMenuCell"], own());
    assert_eq!(cell.iter().map(|row| (row.label.as_ref(), row.off.is_some())).collect::<Vec<_>>(), [("Stamp", false), ("", false), ("Copy", true), ("Insert…", false), ("Delete…", false), ("Row Height...", false), ("Chat", true)]);
    assert_eq!(cell[5].added.as_ref().unwrap().command.as_deref(), Some("classic.row-height"));
    assert!(cell[0].added.as_ref().unwrap().icon.is_some(), "Office's picture with this number");
    assert!(addin_menus::opens(session, &["ContextMenuCell"]));
    assert!(!addin_menus::opens(session, &["ContextMenuRow"]));

    desk.ask(AddinCommand::Unload { id: "/home/me/Sales.xll".into() }, calc_skin::MacroPolicy::stored(calc_skin::MacroSecurity::Guarded)).unwrap();
    take();
    assert_eq!(shown(session), []);
    assert_eq!(tabs(), [home]);
}
