//! The menus and toolbars that macros make with `Application.CommandBars` (UI_PLAN U3.12), for a page: in the right-click
//! menus, on the Add-ins tab and as the shortcut menu that `ShowPopup` opens. They go the way of an add-in's ribbon
//! ([`crate::addin_ribbon`]).

use crate::addin_ribbon::CONTEXT_MENU;
use calc_host::automation::HostRuntime;
use calc_object_model::command_bars::{Menu, MenuItem, plain_caption};
use calc_skin::{ActionToken, ContributedControl, Invocation, SurfaceValue};
use std::collections::BTreeMap;

/// Whom a page has these from.
pub(crate) const PROVIDER: &str = "command bars";

/// The place of the menu that `ShowPopup` opened.
const POPUP: &str = "ShowPopup";

/// The Office names of the menus that macros know by the name of a command bar.
const MENUS: [(&str, &str); 7] = [
    ("Cell", "ContextMenuCell"),
    ("Row", "ContextMenuRow"),
    ("Column", "ContextMenuColumn"),
    ("Ply", "ContextMenuWorkbookPly"),
    ("List Range Popup", "ContextMenuListRange"),
    ("PivotTable Context Menu", "ContextMenuPivotTable"),
    ("Shapes", "ContextMenuShape"),
];

fn text(text: impl Into<String>) -> SurfaceValue {
    SurfaceValue::Text(text.into())
}

fn control(id: impl Into<String>, kind: &str, children: Vec<ContributedControl>) -> ContributedControl {
    ContributedControl { id: id.into(), kind: kind.into(), props: BTreeMap::new(), action: None, children }
}

fn entries(items: Vec<MenuItem>, opening: Option<u64>) -> Vec<ContributedControl> {
    let mut entries = Vec::new();
    for item in items {
        let numbers = item.before.iter().map(i32::to_string).collect::<Vec<_>>().join(" ");
        let place = (!numbers.is_empty()).then(|| ("insertBeforeIds".to_owned(), text(numbers)));
        if item.separator_before {
            let mut line = control(format!("line-{}", item.token), "separator", Vec::new());
            line.props.extend(place.clone());
            entries.push(line);
        }
        let kind = match (&item.children, &item.choices, item.control_type) {
            (Some(_), ..) => "menu",
            (_, Some(_), 2) => "editBox",
            (_, Some(_), 3) => "dropDown",
            (_, Some(_), _) => "comboBox",
            _ if item.pressed => "toggleButton",
            _ => "button",
        };
        let mut entry = control(item.token.to_string(), kind, entries_of(item.children, opening));
        if let Some((choices, shown)) = item.choices {
            entry.props.insert("text".into(), text(shown));
            entry.children = choices.into_iter().enumerate().map(|(at, choice)| {
                let mut item = control(at.to_string(), "item", Vec::new());
                item.props.insert("label".into(), text(choice));
                item
            }).collect();
        }
        // One of Excel's own commands that a macro put here.
        if let Some(own) = item.built_in {
            entry.props.insert("officeId".into(), text(own.to_string()));
        }
        entry.props.insert("label".into(), text(plain_caption(&item.label)));
        entry.props.insert("enabled".into(), SurfaceValue::Boolean(item.enabled));
        entry.props.extend(place);
        if let Some(face) = item.face {
            entry.props.insert("faceId".into(), text(face.to_string()));
        }
        if item.pressed {
            entry.props.insert("pressed".into(), SurfaceValue::Boolean(true));
        }
        for (name, value) in [("supertip", item.tip), ("shortcut", item.shortcut)] {
            if !value.is_empty() {
                entry.props.insert(name.into(), text(value));
            }
        }
        if kind != "menu" {
            entry.action = Some(ActionToken(match opening {
                Some(opening) => format!("{} {opening}", item.token),
                None => item.token.to_string(),
            }));
        }
        entries.push(entry);
    }
    entries
}

fn entries_of(items: Option<Vec<MenuItem>>, opening: Option<u64>) -> Vec<ContributedControl> {
    items.map_or_else(Vec::new, |items| entries(items, opening))
}

/// The Add-ins tab, where Excel puts what macros add to its old menu bar and the toolbars they make.
fn tab(menus: Vec<Menu>) -> Option<ContributedControl> {
    let mut commands = Vec::new();
    let mut toolbars = Vec::new();
    for Menu { name, items } in menus {
        let group = if matches!(name.as_str(), "Worksheet Menu Bar" | "Menu Commands") { &mut commands } else { &mut toolbars };
        if !group.is_empty() {
            group.push(control(format!("line-{name}"), "separator", Vec::new()));
        }
        group.extend(entries(items, None));
    }
    let groups: Vec<_> = [("Menu Commands", commands), ("Custom Toolbars", toolbars)].into_iter().filter(|group| !group.1.is_empty()).map(|(name, items)| {
        let mut group = control(name.replace(' ', "-"), "group", items);
        group.props.insert("label".into(), text(name));
        group
    }).collect();
    (!groups.is_empty()).then(|| {
        let mut tab = control("TabAddIns", "tab", groups);
        tab.props.insert("idMso".into(), text("TabAddIns"));
        tab
    })
}

/// What macros made, as controls of a ribbon. `popup`: with the shortcut menu that a macro opened.
pub(crate) fn controls(runtime: &HostRuntime, popup: bool) -> Vec<ContributedControl> {
    let mut controls: Vec<_> = tab(runtime.command_bar_menus()).into_iter().collect();
    for menu in runtime.command_bar_shortcut_menus() {
        let Some((_, place)) = MENUS.iter().find(|known| known.0 == menu.name) else { continue };
        let mut children = Vec::new();
        for turned in menu.turned.iter().filter(|turned| turned.off || !turned.visible) {
            let mut own = control(format!("own-{}", turned.id), "button", Vec::new());
            own.props.insert("officeId".into(), text(turned.id.to_string()));
            own.props.insert(if turned.visible { "enabled" } else { "visible" }.into(), SurfaceValue::Boolean(false));
            children.push(own);
        }
        children.extend(entries(menu.items, None));
        // After the entries, so that such a line stands between them and Excel's own entry.
        for turned in menu.turned.iter().filter(|turned| turned.line && turned.visible) {
            let mut line = control(format!("line-own-{}", turned.id), "separator", Vec::new());
            line.props.insert("insertBeforeIds".into(), text(turned.id.to_string()));
            children.push(line);
        }
        let mut held = control(*place, CONTEXT_MENU, children);
        held.props.insert("enabled".into(), SurfaceValue::Boolean(menu.enabled));
        controls.push(held);
    }
    if let Some(open) = runtime.command_bar_popup().filter(|_| popup) {
        let mut held = control(POPUP, CONTEXT_MENU, entries(open.menu.items, Some(open.token)));
        held.props.insert("label".into(), text(plain_caption(&open.menu.name)));
        held.props.insert("opening".into(), SurfaceValue::Number(open.token as f64));
        for (name, at) in [("x", open.at.0), ("y", open.at.1)] {
            if let Some(at) = at {
                held.props.insert(name.into(), SurfaceValue::Number(at.into()));
            }
        }
        held.action = Some(ActionToken(format!("close {}", open.token)));
        controls.push(held);
    }
    controls
}

/// A person used what `token` stands for. Its macro runs as soon as the program has time.
pub(crate) fn press(runtime: &HostRuntime, token: &str, how: &Invocation) {
    if let Some(opening) = token.strip_prefix("close ") {
        return drop(opening.parse().map(|opening| runtime.dismiss_command_bar_popup(opening)));
    }
    let (button, opening) = token.split_once(' ').map_or((token, None), |(button, opening)| (button, opening.parse().ok()));
    if let Ok(button) = button.parse() {
        match how {
            Invocation::Text(text) => runtime.enter_in_command_bar(button, text),
            Invocation::Select(item) => {
                // The page knows an item by its place.
                if let Some(chosen) = item.parse().ok().and_then(|at| runtime.command_bar_choice(button, at)) {
                    runtime.enter_in_command_bar(button, &chosen);
                }
            }
            Invocation::Click | Invocation::Toggle(_) => {}
        }
        runtime.ask_command_bar_button(button, opening);
    }
}
