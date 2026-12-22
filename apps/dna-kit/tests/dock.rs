//! U0.15e (dc-ci23s): registered pages mounted in the side areas of a real page. The session has no workbook
//! behind it, so the test is about what is on the page and what is left when it goes.
#![cfg(target_arch = "wasm32")]
#![allow(non_snake_case)]

use calc_skin::{Page, ViewId};
use dna_kit::commands::{CommandId, Invocation};
use dna_kit::dock::{CLOSE, DockSide, PLACE};
use dna_kit::page::{PageAccess, input};
use dna_kit::{PageSpec, Registry, Session};
use leptos::prelude::*;
use serde_json::json;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web_sys::HtmlElement;

wasm_bindgen_test_configure!(run_in_browser);

fn page(title: &str) -> Page {
    let source = |row| {
        json!({ "anchor": format!("00000000-0000-0000-0000-00000000000{row}"), "address": format!("Sheet1!A{row}") })
    };
    serde_json::from_value(json!({
        "schema": "dna.page/1", "title": title, "input": "batched",
        "root": { "kind": "stack", "children": [
            { "kind": "part", "id": "rate", "component": "input", "bind": { "value": source(1) } },
            { "kind": "part", "id": "total", "component": "value", "bind": { "value": source(2) } },
        ] },
    }))
    .unwrap()
}

async fn drawn() {
    leptos::task::tick().await;
    leptos::task::tick().await;
}

#[wasm_bindgen_test]
async fn dc_ci23s__a_page_panel_moves_between_the_sides_and_leaves_nothing_when_it_closes() {
    let document = web_sys::window().unwrap().document().unwrap();
    let root: HtmlElement = document.create_element("div").unwrap().unchecked_into();
    document.body().unwrap().append_child(&root).unwrap();
    let mut registry = Registry::default();
    for (id, access) in [("planning", PageAccess::Input), ("reading", PageAccess::Read)] {
        registry.page(PageSpec { id: id.into(), title: id.into(), access, load: Rc::new(move |_| Ok(page(id))) });
    }
    let held = Rc::new(Cell::new(None::<Session>));
    let out = held.clone();
    let handle = leptos::mount::mount_to(root.clone(), move || {
        let session = Session::new(ViewId("classic".into()), |_| {});
        registry.install_commands(session);
        out.set(Some(session));
        let docks: Vec<_> = registry.docks().collect();
        let right = docks.iter().map(|dock| (dock.mount)(session, DockSide::Right)).collect_view();
        let bottom = docks.iter().map(|dock| (dock.mount)(session, DockSide::Bottom)).collect_view();
        view! { <div id="right">{right}</div><div id="bottom">{bottom}</div> }
    });
    let session = held.get().unwrap();
    let run = |command: &str, args| session.run(&Invocation { command: CommandId::from(command), args }).unwrap();
    let count = |selector: &str| root.query_selector_all(selector).unwrap().length();
    drawn().await;
    assert_eq!(count("[data-dnacalc=page-panel]"), 0);
    let watches = session.open_watches();

    run("panel.planning", json!(null));
    run("panel.reading", json!(null));
    drawn().await;
    assert_eq!(count("#right [data-dnacalc=page-panel] .dna-page"), 2);
    assert_eq!(input::held(session), (2, 0));
    // Only the page that may write has its Apply button.
    assert_eq!(count("#right [data-panel=planning] [data-command='page.apply-inputs']"), 1);
    assert_eq!(count("#right [data-panel=reading] [data-command='page.apply-inputs']"), 0);

    // The panel's own Move button.
    let selector = format!("#right [data-panel=planning] [data-command='{PLACE}']");
    let button: HtmlElement = root.query_selector(&selector).unwrap().unwrap().unchecked_into();
    button.click();
    drawn().await;
    assert_eq!((count("#right [data-panel=planning]"), count("#bottom [data-panel=planning]")), (0, 1));
    assert_eq!(input::held(session), (2, 0));

    run(CLOSE, json!({ "panel": "planning" }));
    run("panel.reading", json!(null));
    drawn().await;
    assert_eq!(count("[data-dnacalc=page-panel]"), 0);
    assert_eq!(input::held(session), (0, 0));
    assert_eq!(session.open_watches(), watches);
    drop(handle);
}
