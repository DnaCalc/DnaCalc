//! Shared command buttons and focus for worksheet menus.

use crate::menu_form;
use dna_forms::{Event, MenuItem, MenuRow};
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys::HtmlElement};
use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use std::{borrow::Cow, sync::Arc};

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

/// Gives the first row of the menu that `selector` finds the keys, as soon as it is drawn. Stops when `open` says
/// that the menu has closed.
pub fn focus_first(selector: String, open: impl Fn() -> bool + 'static) {
    when_drawn(selector, open, |row| drop(row.focus()));
}

/// Runs `then` with the first row of the menu that `selector` finds, as soon as there is one: a form can take some
/// frames to come.
pub fn when_drawn(selector: String, open: impl Fn() -> bool + 'static, then: impl FnOnce(&HtmlElement) + 'static) {
    within_frames(selector, open, then, 600);
}

fn within_frames(selector: String, open: impl Fn() -> bool + 'static, then: impl FnOnce(&HtmlElement) + 'static, left: u32) {
    request_animation_frame(move || {
        if !open() {
            return;
        }
        match rows(&selector).first() {
            Some(row) => then(row),
            None if left > 0 => within_frames(selector, open, then, left - 1),
            None => {}
        }
    });
}

/// Moves the keys to the next or the previous row of the menu that `selector` finds.
pub fn focus_beside(selector: &str, next: bool) {
    let (rows, active) = (rows(selector), document().active_element());
    let Some(at) = rows.iter().position(|row| active.as_ref().is_some_and(|active| row.is_same_node(Some(active)))) else { return };
    let _ = rows[(at + if next { 1 } else { rows.len() - 1 }) % rows.len()].focus();
}

fn rows(selector: &str) -> Vec<HtmlElement> {
    let found = document().query_selector_all(&format!("{selector} [role^=menuitem]:not([aria-disabled=true])"));
    found.map(|found| (0..found.length()).filter_map(|at| found.item(at)?.dyn_into().ok()).collect()).unwrap_or_default()
}

/// The arrow keys, Home and End in an open menu whose component has no key commands of its own.
pub fn step_focus(component: &str, event: &leptos::ev::KeyboardEvent) {
    step_focus_in(&format!("[data-dnacalc='{component}']"), event);
}

/// [`step_focus`] in the menu that `selector` finds.
pub fn step_focus_in(selector: &str, event: &leptos::ev::KeyboardEvent) {
    let rows = rows(selector);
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

/// An entry of a menu, where a [`Choice`] says too little.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub command: &'static str,
    pub label: Cow<'static, str>,
    /// Why it is off.
    pub off: Option<&'static str>,
    pub checked: bool,
    /// What an add-in put here ([`crate::addin_menus`]).
    pub added: Option<Arc<CommandNode>>,
}

impl Row {
    pub fn new(command: &'static str, label: impl Into<Cow<'static, str>>) -> Self {
        Self { command, label: label.into(), off: None, checked: false, added: None }
    }

    /// Whether the arrow keys stop at it.
    pub fn takes_keys(&self) -> bool {
        self.off.is_none() && self.added.as_ref().is_none_or(|added| added.kind != NodeKind::Separator)
    }
}

/// The rows of the menu `nodes`.
pub(crate) fn rows_of(nodes: &[CommandNode], row: impl Fn(&CommandNode) -> Row) -> Vec<Row> {
    nodes.iter().map(row).collect()
}

impl From<Choice> for Row {
    fn from(((command, label), off): Choice) -> Self {
        Self { off, ..Self::new(command, label) }
    }
}

/// Each command carries a reason when disabled.
/// A submenu trigger reports its expanded state. Ordinary commands return None.
/// `choices` is read again when what it reads changes: the menu stays, and so does the focus in it.
pub fn panel_with_submenus<Choices: IntoIterator<Item: Into<Row>>>(
    component: &'static str,
    title: &'static str,
    (x, y): (i32, i32),
    choices: impl Fn() -> Choices + 'static,
    run: impl Fn(&'static str) + Copy + 'static,
    expanded: impl Fn(&'static str) -> Option<bool> + Copy + Send + Sync + 'static,
    hover: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    let read = StoredValue::new_local(choices);
    let choices = Memo::new(move |_| read.with_value(|choices| choices().into_iter().map(Into::into).collect::<Vec<Row>>()));
    let form = Memo::new(move |_| {
        let mut rows = Vec::new();
        choices.with(|choices| for Row { command, label, off: reason, checked, added } in choices {
            if added.as_ref().is_some_and(|added| added.kind == NodeKind::Separator) {
                // Two lines beside each other are one, and none stands first.
                if !label.is_empty() {
                    rows.push(MenuRow::Heading(label.to_string()));
                } else if rows.last().is_some_and(|last| *last != MenuRow::Line) {
                    rows.push(MenuRow::Line);
                }
                continue;
            }
            if FIRST_OF_GROUP.contains(command) && rows.last().is_some_and(|last| *last != MenuRow::Line) {
                rows.push(MenuRow::Line);
            }
            let mut marks = vec![("data-command".to_owned(), (*command).to_owned())];
            if let Some(reason) = reason {
                marks.extend(["disabled", "title", "aria-description"].map(|name| (name.to_owned(), (*reason).to_owned())));
            }
            let picture = added.as_ref().and_then(|added| crate::ribbon_form::picture(added, None, *checked));
            rows.push(MenuRow::Item(MenuItem { picture, enabled: reason.is_none(), checked: *checked, submenu: expanded(command), marks, ..MenuItem::new(*command, label.as_ref()) }));
        });
        if rows.last() == Some(&MenuRow::Line) {
            rows.pop();
        }
        menu_form::form(title, rows)
    });
    let command = move |row: &str| choices.with_untracked(|choices| choices.iter().map(|choice| choice.command).find(|command| *command == row));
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
const FIRST_OF_GROUP: [&str; 10] = [
    "classic.insert-rows", "classic.insert-columns",
    "classic.insert", "grid.quick-analysis", "grid.get-data-from-table", "classic.cell-comment", "classic.format-cells", "classic.hyperlink",
    "grid.fill-handle-days", "grid.fill-handle-linear-trend",
];
