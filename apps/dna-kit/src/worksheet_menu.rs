//! Shared command buttons and focus for worksheet menus.

use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys::HtmlElement};

/// Focus a worksheet command by its registered identifier.
pub fn focus_item(command: &str) {
    focus_selector(&format!("[data-command='{command}']"));
}

/// Focus a worksheet command in one open menu.
pub fn focus_item_in(component: &str, command: &str) {
    focus_selector(&format!("[data-dnacalc='{component}'] [data-command='{command}']"));
}

fn focus_selector(selector: &str) {
    if let Some(button) = document()
        .query_selector(selector)
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<HtmlElement>().ok())
    {
        let _ = button.focus();
    }
}

/// Render the fixed-position worksheet command menu.
pub fn panel_with_handler(
    component: &'static str,
    title: &'static str,
    x: i32,
    y: i32,
    height: &'static str,
    choices: impl IntoIterator<Item = (&'static str, &'static str)>,
    run: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    let buttons = choices
        .into_iter()
        .map(|(command, label)| {
            view! {
                <button type="button" role="menuitem" data-command=command
                    on:click=move |_| run(command)>{label}</button>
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
