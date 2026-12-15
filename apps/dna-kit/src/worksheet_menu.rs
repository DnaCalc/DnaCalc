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
    choices: impl IntoIterator<Item = (&'static str, &'static str)>,
    run: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    panel_with_submenus(component, title, (x, y), choices.into_iter().map(|item| (item, None)), run, |_| None, |_| {})
}

/// Each command carries a reason when disabled.
/// A submenu trigger reports its expanded state. Ordinary commands return None.
pub fn panel_with_submenus(
    component: &'static str,
    title: &'static str,
    (x, y): (i32, i32),
    choices: impl IntoIterator<Item = ((&'static str, &'static str), Option<&'static str>)>,
    run: impl Fn(&'static str) + Copy + 'static,
    expanded: impl Fn(&'static str) -> Option<bool> + Copy + Send + Sync + 'static,
    hover: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    let buttons = choices
        .into_iter()
        .map(|((command, label), reason)| {
            view! {
                <button type="button" role="menuitem" data-command=command disabled=reason.is_some()
                    title=reason aria-description=reason
                    aria-haspopup=move || expanded(command).map(|_| "menu")
                    aria-expanded=move || expanded(command).map(|open| open.to_string())
                    on:pointermove=move |_| hover(command)
                    on:click=move |_| run(command)>{label}</button>
            }
        })
        .collect_view();
    // Percentages in translate resolve against the rendered menu itself.
    // Leave one CSS pixel at the trailing edges. A translated fractional menu
    // height can otherwise round past the viewport in Firefox at 100% zoom.
    let (x, y) = (x.max(0), y.max(0));
    view! {
        <div class="dna-worksheet-menu" role="menu" aria-label=title
            data-dnacalc=component data-dna-key-component=component
            style:left=format!("{x}px")
            style:top=format!("{y}px")
            style:translate=format!("min(0px, 100vw - 1px - {x}px - 100%) min(0px, 100vh - 1px - {y}px - 100%)")>
            {buttons}
        </div>
    }
}
