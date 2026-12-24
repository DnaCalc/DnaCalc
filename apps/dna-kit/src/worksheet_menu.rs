//! Shared command buttons and focus for worksheet menus.

use crate::menu_form;
use dna_forms::{Event, MenuItem, MenuRow};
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
    focus_soon(selector.to_owned(), 600);
}

/// Just after the start the rows wait for the forms library, for ten seconds at most.
fn focus_soon(selector: String, frames: u32) {
    let button = document().query_selector(&selector).ok().flatten().and_then(|element| element.dyn_into::<HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    } else if frames > 0 {
        request_animation_frame(move || focus_soon(selector, frames - 1));
    }
}

/// The arrow keys, Home and End in an open menu whose component has no key commands of its own.
pub fn step_focus(component: &str, event: &leptos::ev::KeyboardEvent) {
    let rows = format!("[data-dnacalc='{component}'] [role^=menuitem]:not([aria-disabled=true])");
    let Ok(rows) = document().query_selector_all(&rows) else { return };
    let rows: Vec<HtmlElement> = (0..rows.length()).filter_map(|at| rows.item(at)?.dyn_into().ok()).collect();
    let (Some(last), focused) = (rows.len().checked_sub(1), document().active_element()) else { return };
    let at = rows.iter().position(|row| focused.as_ref() == Some(row.as_ref()));
    let to = match event.key().as_str() {
        "ArrowDown" => at.map_or(0, |at| if at == last { 0 } else { at + 1 }),
        "ArrowUp" => at.map_or(last, |at| if at == 0 { last } else { at - 1 }),
        "Home" => 0,
        "End" => last,
        _ => return,
    };
    event.prevent_default();
    event.stop_propagation();
    let _ = rows[to].focus();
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
    let choices: Vec<Choice> = choices.into_iter().map(|item| (item, None)).collect();
    panel_with_submenus(component, title, (x, y), move || choices.clone(), run, |_| None, |_| {})
}

/// Commands with their captions, and a reason for each that is off.
pub type Choice = ((&'static str, &'static str), Option<&'static str>);

/// Each command carries a reason when disabled.
/// A submenu trigger reports its expanded state. Ordinary commands return None.
/// `choices` is read again when what it reads changes: the menu stays, and so does the focus in it.
pub fn panel_with_submenus<Choices: IntoIterator<Item = Choice>>(
    component: &'static str,
    title: &'static str,
    (x, y): (i32, i32),
    choices: impl Fn() -> Choices + 'static,
    run: impl Fn(&'static str) + Copy + 'static,
    expanded: impl Fn(&'static str) -> Option<bool> + Copy + Send + Sync + 'static,
    hover: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    let read = StoredValue::new_local(choices);
    let choices = Memo::new(move |_| read.with_value(|choices| choices().into_iter().collect::<Vec<Choice>>()));
    let form = Memo::new(move |_| {
        let mut rows = Vec::new();
        choices.with(|choices| for ((command, label), reason) in choices {
            if FIRST_OF_GROUP.contains(command) && !rows.is_empty() {
                rows.push(MenuRow::Line);
            }
            let mut marks = vec![("data-command".to_owned(), (*command).to_owned())];
            if let Some(reason) = reason {
                marks.extend(["disabled", "title", "aria-description"].map(|name| (name.to_owned(), (*reason).to_owned())));
            }
            rows.push(MenuRow::Item(MenuItem { enabled: reason.is_none(), submenu: expanded(command), marks, ..MenuItem::new(*command, *label) }));
        });
        menu_form::form(title, rows)
    });
    let command = move |row: &str| choices.with_untracked(|choices| choices.iter().map(|choice| choice.0.0).find(|command| *command == row));
    let opened = StoredValue::new(None::<&'static str>);
    let (run, hover) = (StoredValue::new_local(run), StoredValue::new_local(hover));
    let run = move |command| run.with_value(|run| run(command));
    let hover = move |command| hover.with_value(|hover| hover(command));
    let on_event = Callback::new(move |event: Event| match event {
        Event::Chosen { row, .. } => drop(command(&row).map(run)),
        Event::Submenu { row, by_pointer, .. } => {
            let Some(command) = command(&row) else { return };
            opened.set_value(Some(command));
            if by_pointer { hover(command) } else { run(command) }
        }
        Event::SubmenuLeft { .. } => {
            // No command: whatever submenu is open closes. The keys that were in it come back to this menu.
            hover("");
            if let Some(command) = opened.try_update_value(Option::take).flatten() {
                focus_item_in(component, command);
            }
        }
        _ => {}
    });
    // Percentages in translate resolve against the rendered menu itself.
    // Leave one CSS pixel at the trailing edges. A translated fractional menu
    // height can otherwise round past the viewport in Firefox at 100% zoom.
    let (x, y) = (x.max(0), y.max(0));
    view! {
        <div class="dna-worksheet-menu" data-form="true" data-dnacalc=component data-dna-key-component=component
            style:left=format!("{x}px")
            style:top=format!("{y}px")
            style:translate=format!("min(0px, 100vw - 1px - {x}px - 100%) min(0px, 100vh - 1px - {y}px - 100%)")>
            {menu_form::drawn(form.into(), on_event)}
        </div>
    }
}

/// The first command of each group of the cell menu: a line stands above it.
const FIRST_OF_GROUP: [&str; 6] = [
    "classic.insert", "grid.quick-analysis", "grid.get-data-from-table", "classic.cell-comment", "classic.format-cells", "classic.hyperlink",
];
