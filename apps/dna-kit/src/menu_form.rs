//! An open menu as a CalcForms form. Its owner, such as a bar ([`super::command_bar`]), keeps what is open and
//! where the keys are, and runs what is chosen. The keys are on the page element of a row, whose row is then
//! marked; the form tells the owner what the pointer does.

use crate::command_bar::{Bar, is_unbuilt, menu_of};
use crate::ribbon_form::{POINT, picture};
use dna_forms::{Control, Form, FormView, Handle, Kind, Place};
pub use dna_forms::{Event, MenuItem, MenuRow};
use dna_skin_runtime::commands::Reading;
use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use leptos::prelude::*;

fn mark(name: &str, value: impl Into<String>) -> (String, String) {
    (name.into(), value.into())
}

fn row(bar: Bar, node: &CommandNode, open: bool) -> Option<MenuRow> {
    if node.kind == NodeKind::Separator {
        return Some(if node.label.is_empty() { MenuRow::Line } else { MenuRow::Heading(node.label.clone()) });
    }
    let look = bar.look(node);
    if look.hidden {
        return None;
    }
    let shortcut = node.command.as_ref().and_then(|command| bar.shortcuts.with_value(|all| all.get(command).cloned()));
    let toggle = node.kind == NodeKind::Toggle;
    let checked = match look.checked {
        Reading::Known(on) => Some(if on { "true" } else { "false" }),
        Reading::Mixed => Some("mixed"),
        _ => None,
    };
    let mut marks = vec![mark("data-node", &node.id), mark("role", if toggle { "menuitemcheckbox" } else { "menuitem" })];
    marks.extend(node.command.as_ref().map(|command| mark("data-command", command)));
    marks.extend(is_unbuilt(node).then(|| mark("data-unbuilt", "true")));
    marks.extend(checked.filter(|_| toggle).map(|checked| mark("aria-checked", checked)));
    marks.push(mark("aria-disabled", (!look.enabled).to_string()));
    marks.push(mark("title", look.reason.unwrap_or_default()));
    Some(MenuRow::Item(MenuItem {
        key: node.mnemonic,
        shortcut: shortcut.unwrap_or_default(),
        picture: picture(node, None, checked == Some("true")),
        enabled: look.enabled,
        checked: toggle && checked == Some("true"),
        submenu: node.opens().then_some(open),
        marks,
        ..MenuItem::new(&node.id, look.caption.map_or_else(|| node.label.clone(), str::to_owned))
    }))
}

const MENU: &str = "menu";

/// The form of a menu with these rows.
pub fn form(title: &str, rows: Vec<MenuRow>) -> Form {
    let window_height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(f64::INFINITY);
    let (width, height) = dna_forms::menu_size(&rows);
    // One that is higher than the window scrolls.
    let height = height.min((window_height * 0.85 * POINT).floor());
    Form {
        title: title.to_owned(),
        width,
        height,
        controls: vec![Control {
            menu: rows,
            marks: vec![mark("aria-label", title)],
            ..Control::new(MENU, Kind::Menu, Place { x: 0., y: 0., w: width, h: height })
        }],
    }
}

/// Draws it, as soon as the forms library is there.
pub fn drawn(form: Signal<Form>, on_event: Callback<Event>) -> impl IntoView {
    crate::dialog::canvas::warm_after(std::time::Duration::ZERO, |_| {});
    let ready = Memo::new(|_| dna_forms::ready());
    view! {
        <Show when=move || ready.get()><FormView form=form handle=Handle::default() on_event=on_event quiet=true/></Show>
    }
}

/// The inside of the open menu of `node`, with the submenu that is open beside it.
pub(crate) fn view(bar: Bar, node: &CommandNode) -> AnyView {
    let title = node.label.clone();
    let menu = node.id.clone();
    let children = StoredValue::new(node.children.clone());
    // How many menus are open down to this one, the row in it that is chosen, and whether that one's menu is open.
    let place = {
        let menu = menu.clone();
        Memo::new(move |_| bar.shown.with(|tree| bar.nav.with(|nav| {
            let depth = nav.open_path(tree).iter().position(|open| *open == menu)?;
            Some((depth + 1, *nav.open.get(depth)?, nav.open.len() > depth + 1))
        })))
    };
    let open = Memo::new(move |_| place.get().filter(|place| place.2).and_then(|(_, at, _)| children.with_value(|children| children.get(at).cloned())));
    let shown = Memo::new(move |_| {
        let open = open.with(|open| open.as_ref().map(|node| node.id.clone()));
        let mut rows: Vec<MenuRow> = Vec::new();
        children.with_value(|children| for child in children {
            let Some(row) = row(bar, child, open.as_ref() == Some(&child.id)) else { continue };
            // What is left out now takes a line beside it along.
            if row != MenuRow::Line || !matches!(rows.last(), None | Some(MenuRow::Line)) {
                rows.push(row);
            }
        });
        if rows.last() == Some(&MenuRow::Line) {
            rows.pop();
        }
        form(&title, rows)
    });
    // Where the row with the open submenu stands. The menu says so when the pointer or a click opened it.
    let top = RwSignal::new(None::<(String, f64)>);
    let on_event = Callback::new(move |event: Event| match event {
        Event::Chosen { row, .. } => bar.invoke.run(row),
        Event::Submenu { row, top: at, .. } => {
            top.set(Some((row.clone(), at)));
            if open.with_untracked(|open| open.as_ref().is_none_or(|open| open.id != row)) {
                bar.flip(&row);
            }
        }
        Event::SubmenuLeft { .. } => {
            if let Some((depth, ..)) = place.get_untracked() {
                bar.nav.update(|nav| nav.open.truncate(depth));
            }
        }
        _ => {}
    });
    let height = move |id: &str| {
        let at = top.with(|top| top.as_ref().filter(|top| top.0 == id).map(|top| top.1)).or_else(|| shown.with(|form| {
            let rows = &form.controls[0].menu;
            let at = rows.iter().position(|row| matches!(row, MenuRow::Item(item) if item.id == id))?;
            Some(dna_forms::menu_row_top(rows, at))
        }));
        format!("{}px", at.unwrap_or_default() / POINT)
    };
    view! {
        {drawn(shown.into(), on_event)}
        {move || open.get().map(|node| {
            let id = node.id.clone();
            view! { <div class="dna-bar-entry dna-menu-anchor" data-open="true" style:top=move || height(&id)>{menu_of(bar, &node)}</div> }
        })}
    }
    .into_any()
}
