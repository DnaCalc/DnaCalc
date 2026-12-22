//! Excel's published controls under the profile's own statements.
//!
//! `data/excel-365.controls.tsv` is Microsoft's list of the built-in controls in ribbon order (`cargo xtask
//! office-controls`). The profile document says what the list cannot: captions, key tips, commands and the
//! places that are ours. [`complete`] puts the two together by identifier and place, so that a control nobody
//! described is still there, says that its caption is not captured and names who owes it.

use std::collections::BTreeMap;

use super::{ContextualSet, ControlDef, ControlKind, Placement, RibbonProfile};
use crate::nodes::Unavailable;

const CONTROLS: &str = include_str!("../../data/excel-365.controls.tsv");

struct Row<'a> {
    id: &'a str,
    kind: &'a str,
    number: Option<u32>,
    children: Vec<Row<'a>>,
}

fn section<'a>(text: &'a str, name: &str) -> Vec<Row<'a>> {
    // The open rows, outermost first; a row closes the ones at its own depth and deeper.
    let mut open: Vec<Row<'a>> = Vec::new();
    let mut roots = Vec::new();
    let close = |open: &mut Vec<Row<'a>>, roots: &mut Vec<Row<'a>>, depth: usize| {
        while open.len() > depth {
            let row = open.pop().expect("a row is open");
            open.last_mut().map_or(&mut *roots, |parent| &mut parent.children).push(row);
        }
    };
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let mut fields = line.split('\t');
        if fields.next() != Some(name) {
            continue;
        }
        let depth = fields.next().and_then(|text| text.parse().ok()).expect("a control has a depth");
        close(&mut open, &mut roots, depth);
        open.push(Row {
            id: fields.next().expect("a control has a name"),
            kind: fields.next().expect("a control has a kind"),
            number: fields.next().and_then(|text| text.parse().ok()),
            children: Vec::new(),
        });
    }
    close(&mut open, &mut roots, 0);
    roots
}

fn kind_of(row: &Row<'_>) -> ControlKind {
    match row.kind {
        "tab" => ControlKind::Tab,
        "group" | "category" | "taskFormGroup" => ControlKind::Group,
        "menu" | "contextMenu" => ControlKind::Menu,
        "splitButton" => ControlKind::Split,
        "gallery" => ControlKind::Gallery,
        "checkBox" => ControlKind::CheckBox,
        "comboBox" | "dropDown" => ControlKind::Combo,
        "labelControl" => ControlKind::Label,
        "toggleButton" => ControlKind::Toggle,
        "button" | "button(dialogBoxLauncher)" | "task" => ControlKind::Button,
        _ => ControlKind::Custom,
    }
}

fn define(nodes: &mut BTreeMap<String, ControlDef>, row: &Row<'_>, owner: &str) {
    let kind = kind_of(row);
    let known = nodes.entry(row.id.to_owned()).or_insert_with(|| ControlDef {
        // A leaf that holds other controls is a menu, whatever it does when it is pressed.
        kind: if !row.children.is_empty() && matches!(kind, ControlKind::Button | ControlKind::Toggle | ControlKind::Combo) {
            ControlKind::Menu
        } else {
            kind
        },
        label: row.id.to_owned(),
        uncaptioned: true,
        number: None,
        image: None,
        state: None,
        visible_when: None,
        command: None,
        args: serde_json::Value::Null,
        choices: Vec::new(),
        missing: (!matches!(kind, ControlKind::Tab | ControlKind::Group | ControlKind::Menu | ControlKind::Label)).then(|| Unavailable {
            owner: owner.to_owned(),
            reason: "No command is bound to it yet".to_owned(),
        }),
    });
    known.number = known.number.or(row.number);
}

/// The rows as places inside `parent`. A place the profile states at the same position keeps its key, key tip
/// and order among its own additions, which follow the published controls.
fn places(nodes: &mut BTreeMap<String, ControlDef>, rows: &[Row<'_>], parent: &str, mut stated: Vec<Placement>, owner: &str) -> Vec<Placement> {
    let mut out = Vec::new();
    for row in rows {
        // The publisher left some rows without a name: nothing can refer to them.
        if row.id == "-" {
            out.extend(places(nodes, &row.children, parent, Vec::new(), owner));
            continue;
        }
        define(nodes, row, owner);
        let key = if parent.is_empty() { row.id.to_owned() } else { format!("{parent}.{}", row.id) };
        // The list repeats a few controls under one parent, for builds that show one or the other.
        if out.iter().any(|place: &Placement| place.def == row.id) {
            continue;
        }
        let mut place = match stated.iter().position(|place| place.def == row.id) {
            Some(at) => stated.remove(at),
            None => Placement::at(&key, row.id),
        };
        place.launcher = row.kind.ends_with("(dialogBoxLauncher)");
        place.children = places(nodes, &row.children, &key, std::mem::take(&mut place.children), owner);
        out.push(place);
    }
    out.extend(stated);
    out
}

/// Adds every published tab, contextual tab set, File page and context menu to the profile.
pub(super) fn complete(profile: &mut RibbonProfile) {
    let nodes = &mut profile.nodes;
    let mut stated = std::mem::take(&mut profile.tabs);
    for tab in section(CONTROLS, "tabs") {
        // Home is U2.02's, every other tab U2.03's.
        let owner = if tab.id == "TabHome" { "dc-coi23" } else { "dc-sei2d" };
        let own = stated.iter().position(|place| place.def == tab.id).map(|at| stated.remove(at));
        profile.tabs.extend(places(nodes, &[tab], "", own.into_iter().collect(), owner));
    }
    profile.tabs.append(&mut stated);

    let mut stated = std::mem::take(&mut profile.contextual_sets);
    for set in section(CONTROLS, "contextual") {
        define(nodes, &set, "dc-sei2d");
        let own = stated.iter().position(|own| own.key == set.id).map(|at| stated.remove(at));
        let own = own.unwrap_or_else(|| ContextualSet { key: set.id.to_owned(), label: set.id.to_owned(), when: None, tabs: Vec::new() });
        let tabs = places(nodes, &set.children, set.id, own.tabs, "dc-sei2d");
        profile.contextual_sets.push(ContextualSet { tabs, ..own });
    }
    profile.contextual_sets.append(&mut stated);

    if let Some(file) = profile.backstage.first_mut() {
        let own = std::mem::take(&mut file.children);
        let mut pages = places(nodes, &section(CONTROLS, "backstage"), "backstage", Vec::new(), "dc-sei2d");
        // What works comes first, in the profile's order; the list has some of it again.
        pages.retain(|page| !own.iter().any(|place| place.def == page.def));
        file.children = own.into_iter().chain(pages).collect();
    }

    for menu in section(CONTROLS, "context").into_iter().filter(|menu| menu.id != "-") {
        define(nodes, &menu, "dc-1r82v");
        let own = profile.context_menus.remove(menu.id).unwrap_or_default();
        let key = format!("context.{}", menu.id);
        let children = places(nodes, &menu.children, &key, own, "dc-1r82v");
        profile.context_menus.insert(menu.id.to_owned(), children);
    }
}
