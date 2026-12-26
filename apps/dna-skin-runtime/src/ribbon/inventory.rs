//! Excel's published controls under the profile's own statements.
//!
//! `data/excel-365.controls.tsv` is Microsoft's list of the built-in controls in ribbon order (`cargo xtask
//! office-controls`), with the caption, the key tip, the visibility and the line in the group that Excel showed.
//! The profile document says what the list cannot: commands, pictures and the places that are ours. [`complete`] puts the two together by identifier and place, so that a control nobody
//! described is still there and names who owes it. One whose caption was not captured says so.
//!
//! A ribbon shows what works and what is planned. The profile document names each planned control with `missing` and the
//! tracker item that will build it. Every other control without a command keeps its Office name and its place, for add-ins
//! and imported settings, and is hidden.

use std::collections::{BTreeMap, BTreeSet};

use super::{ContextualSet, ControlDef, ControlKind, Placement, RibbonProfile};
use crate::nodes::{NodeLine, Unavailable};

// include_bytes!, not include_str!: the portable-package scan allows only the former.
const CONTROLS: &str = match core::str::from_utf8(include_bytes!("../../data/excel-365.controls.tsv")) {
    Ok(text) => text,
    Err(_) => panic!("the table is UTF-8"),
};

struct Row<'a> {
    id: &'a str,
    kind: &'a str,
    number: Option<u32>,
    caption: Option<&'a str>,
    keytip: Option<&'a str>,
    look: Option<&'a str>,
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
            caption: fields.next().filter(|text| *text != "-"),
            keytip: fields.next().filter(|text| *text != "-"),
            look: fields.next().filter(|text| *text != "-"),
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
        label: String::new(),
        uncaptioned: false,
        number: None,
        image: None,
        captioned: false,
        state: None,
        visible_when: None,
        command: None,
        args: serde_json::Value::Null,
        choices: Vec::new(),
        remember: false,
        missing: (!matches!(kind, ControlKind::Tab | ControlKind::Group | ControlKind::Menu | ControlKind::Label)).then(|| Unavailable {
            owner: owner.to_owned(),
            reason: "DNA Calc does not have it".to_owned(),
        }),
    });
    // The profile states what a check box does; that it is one comes from the list.
    if kind == ControlKind::CheckBox && known.kind == ControlKind::Toggle {
        known.kind = kind;
    }
    known.number = known.number.or(row.number);
    if known.label.is_empty() || known.uncaptioned {
        known.uncaptioned = row.caption.is_none();
        known.label = row.caption.unwrap_or(row.id).to_owned();
    }
}

/// The rows as places inside `parent`. A place the profile states at the same position keeps its key, key tip
/// and order among its own additions, which follow the published controls. A published control that the profile
/// states after additions of its own stays after them, as More Colors does below the colors.
fn places(nodes: &mut BTreeMap<String, ControlDef>, rows: &[Row<'_>], parent: &str, mut stated: Vec<Placement>, owner: &str) -> Vec<Placement> {
    let mut out = Vec::new();
    let published = |place: &Placement| rows.iter().any(|row| row.id == place.def);
    // The size of the controls on contextual tabs is not captured. Excel stacks a group of check boxes three high.
    let stacked = rows.len() > 1 && rows.iter().all(|row| row.kind == "checkBox" && row.look.is_none());
    let order: Vec<String> = stated.iter().skip_while(|place| published(place)).map(|place| place.def.clone()).collect();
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
            // Excel shows some controls only at times. What the profile states is there always.
            None => Placement { hidden: row.look == Some("h"), ..Placement::at(&key, row.id) },
        };
        // The same control can have another caption at another place.
        if let (None, Some(caption)) = (&place.label, row.caption.filter(|caption| *caption != nodes[row.id].label)) {
            place.label = Some(caption.to_owned());
        }
        place.keytip = place.keytip.or_else(|| row.keytip.map(str::to_owned));
        place.line = match row.look {
            Some("L") => Some(NodeLine::Tall),
            Some("1") => Some(NodeLine::FirstOfThree),
            Some("2") => Some(NodeLine::SecondOfThree),
            Some("3") => Some(NodeLine::ThirdOfThree),
            Some("a") => Some(NodeLine::FirstOfTwo),
            Some("b") => Some(NodeLine::SecondOfTwo),
            _ if stacked => Some([NodeLine::FirstOfThree, NodeLine::SecondOfThree, NodeLine::ThirdOfThree][out.len() % 3]),
            _ => place.line,
        };
        place.launcher = row.kind.ends_with("(dialogBoxLauncher)");
        place.children = places(nodes, &row.children, &key, std::mem::take(&mut place.children), owner);
        out.push(place);
    }
    out.extend(stated);
    let (mut out, mut last): (Vec<_>, Vec<_>) = out.into_iter().partition(|place| !order.contains(&place.def));
    last.sort_by_key(|place| order.iter().position(|def| *def == place.def));
    out.extend(last);
    out
}

/// Adds every published tab, contextual tab set, File page and context menu to the profile.
pub(super) fn complete(profile: &mut RibbonProfile) {
    let nodes = &mut profile.nodes;
    let planned: BTreeSet<String> = nodes.iter().filter(|(_, def)| def.missing.is_some()).map(|(id, _)| id.clone()).collect();
    let mut stated = std::mem::take(&mut profile.tabs);
    for tab in section(CONTROLS, "tabs") {
        // Home is U2.02's, every other tab U2.03's.
        let owner = if tab.id == "TabHome" { "dc-coi23" } else { "dc-sei2d" };
        let own = stated.iter().position(|place| place.def == tab.id).map(|at| stated.remove(at));
        profile.tabs.extend(places(nodes, &[tab], "", own.into_iter().collect(), owner));
    }
    profile.tabs.append(&mut stated);
    hide_unplanned(&mut profile.tabs, nodes, &planned);
    one_place_for_each_key(&mut profile.tabs, nodes, &mut Vec::new());

    let mut stated = std::mem::take(&mut profile.contextual_sets);
    for set in section(CONTROLS, "contextual") {
        define(nodes, &set, "dc-sei2d");
        let own = stated.iter().position(|own| own.key == set.id).map(|at| stated.remove(at));
        let own = own.unwrap_or_else(|| ContextualSet { key: set.id.to_owned(), label: set.id.to_owned(), when: None, tabs: Vec::new() });
        let mut tabs = places(nodes, &set.children, set.id, own.tabs, "dc-sei2d");
        hide_unplanned(&mut tabs, nodes, &planned);
        profile.contextual_sets.push(ContextualSet { tabs, ..own });
    }
    profile.contextual_sets.append(&mut stated);

    if let Some(file) = profile.backstage.first_mut() {
        let own = std::mem::take(&mut file.children);
        let mut rows = section(CONTROLS, "backstage");
        // The File page draws its own; these only say what is not there.
        rows.iter_mut().for_each(without_caption);
        let mut pages = places(nodes, &rows, "backstage", Vec::new(), "dc-sei2d");
        // What works comes first, in the profile's order; the list has some of it again.
        pages.retain(|page| !own.iter().any(|place| place.def == page.def));
        file.children = own.into_iter().chain(pages).collect();
    }

    for (id, image) in std::mem::take(&mut profile.images) {
        let node = nodes.get_mut(&id).unwrap_or_else(|| panic!("{id} has a picture and is not in Excel's list"));
        node.image = Some(image);
        node.captioned = true;
    }

    for menu in section(CONTROLS, "context").into_iter().filter(|menu| menu.id != "-") {
        define(nodes, &menu, "dc-1r82v");
        let own = profile.context_menus.remove(menu.id).unwrap_or_default();
        let key = format!("context.{}", menu.id);
        let children = places(nodes, &menu.children, &key, own, "dc-1r82v");
        profile.context_menus.insert(menu.id.to_owned(), children);
    }
}

fn without_caption(row: &mut Row<'_>) {
    row.caption = None;
    row.children.iter_mut().for_each(without_caption);
}

/// What stays of some places.
#[derive(Clone, Copy, Default)]
struct Kept {
    /// Something runs.
    runs: bool,
    /// Something is planned.
    planned: bool,
}

/// Hides each place where nothing runs and nothing is planned, itself or in it, and takes its keys away. A menu with
/// only planned entries is not worth opening, so it goes too, unless it is planned itself.
fn hide_unplanned(places: &mut [Placement], nodes: &BTreeMap<String, ControlDef>, planned: &BTreeSet<String>) -> Kept {
    let mut kept = Kept::default();
    // A label is there for what follows it.
    let mut followed = false;
    for place in places.iter_mut().rev() {
        let inside = hide_unplanned(&mut place.children, nodes, planned);
        let does = place.does.as_ref().unwrap_or(&place.def);
        let own = Kept { runs: inside.runs || nodes[does].command.is_some(), planned: planned.contains(does) };
        let stays = match nodes[&place.def].kind {
            ControlKind::Label => std::mem::take(&mut followed),
            ControlKind::Tab | ControlKind::Group => own.runs || inside.planned,
            _ => own.runs || own.planned,
        };
        if stays {
            followed |= nodes[&place.def].kind != ControlKind::Label && !place.hidden;
            kept.runs |= own.runs;
            kept.planned |= own.planned || inside.planned;
        } else {
            place.hidden = true;
            place.keytip = None;
        }
    }
    kept
}

/// Excel gives a few places keys that another place beside them has already, and a second press goes on to the
/// next one. Here the keys belong to one place: to one that runs something before one that does not yet, and
/// then to the first. `taken` holds the keys of the places that are reached from the same place.
fn one_place_for_each_key(places: &mut [Placement], nodes: &BTreeMap<String, ControlDef>, taken: &mut Vec<String>) {
    fn runs(place: &Placement, nodes: &BTreeMap<String, ControlDef>) -> bool {
        nodes[&place.def].command.is_some() || place.children.iter().any(|child| runs(child, nodes))
    }
    fn claim(places: &mut [Placement], nodes: &BTreeMap<String, ControlDef>, taken: &mut Vec<String>, running: bool) {
        for place in places {
            match &place.keytip {
                Some(tip) if runs(place, nodes) == running => {
                    let clash = |other: &String| other == tip || other.starts_with(&format!("{tip} ")) || tip.starts_with(&format!("{other} "));
                    if taken.iter().any(clash) {
                        forget(place);
                    } else {
                        taken.push(tip.clone());
                    }
                }
                Some(_) => {}
                None => claim(&mut place.children, nodes, taken, running),
            }
        }
    }
    fn forget(place: &mut Placement) {
        place.keytip = None;
        place.children.iter_mut().for_each(forget);
    }
    fn inside(places: &mut [Placement], nodes: &BTreeMap<String, ControlDef>) {
        for place in places {
            if place.keytip.is_some() {
                one_place_for_each_key(&mut place.children, nodes, &mut Vec::new());
            } else {
                inside(&mut place.children, nodes);
            }
        }
    }
    claim(places, nodes, taken, true);
    claim(places, nodes, taken, false);
    inside(places, nodes);
}
