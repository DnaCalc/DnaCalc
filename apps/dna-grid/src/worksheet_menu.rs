//! The command buttons and focus shared by worksheet drop menus.

use dna_kit::Session;
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys::HtmlElement};

pub(super) fn focus_grid(session: Session) {
    if let Some(grid) = session.local::<super::autofit::GridElement>().0.try_get_untracked().flatten() {
        let _ = grid.focus();
    }
}

pub(super) fn focus_item(command: &str) {
    if let Some(button) = document()
        .query_selector(&format!("[data-command='{command}']"))
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<HtmlElement>().ok())
    {
        let _ = button.focus();
    }
}

pub(super) fn panel(
    session: Session,
    component: &'static str,
    title: &'static str,
    x: i32,
    y: i32,
    height: &'static str,
    choices: impl IntoIterator<Item = (&'static str, &'static str)>,
) -> impl IntoView {
    let buttons = choices
        .into_iter()
        .map(|(command, label)| {
            view! {
                <button type="button" role="menuitem" data-command=command
                    on:click=move |_| { let _ = session.command(command); }>{label}</button>
            }
        })
        .collect_view();
    view! {
        <div class="dna-worksheet-menu" role="menu" aria-label=title
            data-dnacalc=component data-dna-key-component=component
            style:left=format!("clamp(0px, {x}px, max(0px, calc(100vw - 13rem)))")
            style:top=format!("clamp(0px, {y}px, max(0px, calc(100vh - {height})))")>
            {buttons}
        </div>
    }
}
