//! The ribbon as a person arranges it: the tabs in their order, each with its groups, and the commands of the groups
//! that the person made. [`Tree`] is what a dialog changes; it is kept as the person's [`Layer`], which says only what
//! differs from the built-in ribbon.
//!
//! What Office allows holds here too: a built-in tab or group can be renamed, moved and hidden, and commands go only
//! into groups the person made.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::customize::{Anchor, Entry, Layer, apply};
use super::settings::PERSON;
use super::{ControlDef, ControlKind, Placement, RibbonProfile};

/// A command in a group of the person's.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The identifier of a built-in control, or the person's own name for a command that no control has.
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: String,
    pub label: String,
    /// The person made it.
    pub own: bool,
    /// What it holds. Said only for the person's own.
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub label: String,
    pub own: bool,
    pub visible: bool,
    pub groups: Vec<Group>,
}

/// The main tabs as the person has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub tabs: Vec<Tab>,
    /// What the person's own controls run, by their names.
    pub controls: BTreeMap<String, ControlDef>,
}

fn own(id: &str) -> bool {
    id.strip_prefix(PERSON).is_some_and(|rest| rest.starts_with(':'))
}

fn plain(kind: ControlKind, label: &str) -> ControlDef {
    serde_json::from_value(serde_json::json!({ "kind": kind, "label": label })).expect("a control with a kind and a label")
}

impl Tree {
    /// The built-in tabs with what the person's layer says. A built-in tab with nothing to show is not among them.
    pub fn of(base: &RibbonProfile, layer: Option<&Layer>) -> Self {
        // The tabs that are hidden are in the list too.
        let mut shown = layer.cloned().unwrap_or_default();
        let mut said = BTreeMap::new();
        for tab in &mut shown.tabs {
            if let Some(visible) = tab.visible.take() {
                said.insert(tab.id.clone(), visible);
            }
        }
        let profile = apply(base, std::slice::from_ref(&shown)).profile;
        let label = |place: &Placement| place.label.clone()
            .unwrap_or_else(|| profile.nodes.get(&place.def).map_or_else(|| place.def.clone(), |def| def.label.clone()));
        let tabs = profile.tabs.iter().filter(|tab| own(&tab.def) || tab.children.iter().any(|group| !group.hidden)).map(|tab| Tab {
            id: tab.def.clone(),
            label: label(tab),
            own: own(&tab.def),
            visible: said.get(&tab.def).copied().unwrap_or(!tab.hidden),
            groups: tab.children.iter()
                .filter(|group| !group.hidden && profile.nodes.get(&group.def).is_some_and(|def| def.kind == ControlKind::Group))
                .map(|group| Group {
                    id: group.def.clone(),
                    label: label(group),
                    own: own(&group.def),
                    items: group.children.iter().filter(|_| own(&group.def))
                        .map(|item| Item { id: item.def.clone(), label: label(item) }).collect(),
                }).collect(),
        }).collect();
        let controls = profile.nodes.iter()
            .filter(|(id, def)| own(id) && !matches!(def.kind, ControlKind::Tab | ControlKind::Group))
            .map(|(id, def)| (id.clone(), def.clone())).collect();
        Self { tabs, controls }
    }

    /// What differs from the built-in ribbon, or nothing.
    pub fn layer(&self, base: &RibbonProfile) -> Option<Layer> {
        let unchanged = Self::of(base, None);
        let order: Vec<_> = self.tabs.iter().map(|tab| tab.id.as_str()).collect();
        let was: Vec<_> = unchanged.tabs.iter().map(|tab| tab.id.as_str()).collect();
        let mut tabs = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            let before = unchanged.tabs.iter().find(|held| held.id == tab.id);
            let entry = Entry {
                control: tab.own.then(|| plain(ControlKind::Tab, &tab.label)),
                at: place(&order, &was, index),
                visible: (tab.visible != before.is_none_or(|before| before.visible)).then_some(tab.visible),
                label: before.filter(|before| before.label != tab.label).map(|_| tab.label.clone()),
                children: self.groups(base, tab, before),
                ..named(&tab.id)
            };
            if entry != named(&tab.id) {
                tabs.push(entry);
            }
        }
        (!tabs.is_empty()).then(|| Layer { provider: PERSON.into(), tabs, ..Layer::default() })
    }

    fn groups(&self, base: &RibbonProfile, tab: &Tab, before: Option<&Tab>) -> Vec<Entry> {
        let order: Vec<_> = tab.groups.iter().map(|group| group.id.as_str()).collect();
        let held = before.map_or(&[][..], |before| &before.groups);
        // A group that was taken off is hidden, and stands no longer among those that are put in order.
        let was: Vec<_> = held.iter().map(|group| group.id.as_str()).filter(|id| order.contains(id)).collect();
        let gone = held.iter().filter(|group| !order.contains(&group.id.as_str()))
            .map(|group| Entry { visible: Some(false), ..named(&group.id) });
        let kept = tab.groups.iter().enumerate().map(|(index, group)| {
            let before = held.iter().find(|held| held.id == group.id);
            Entry {
                control: group.own.then(|| plain(ControlKind::Group, &group.label)),
                at: place(&order, &was, index),
                label: before.filter(|before| before.label != group.label).map(|_| group.label.clone()),
                children: group.items.iter().map(|item| Entry {
                    control: self.controls.get(&item.id).cloned(),
                    // A caption of the person's own, which a settings file may give a built-in command.
                    label: base.nodes.get(&item.id).filter(|def| def.label != item.label).map(|_| item.label.clone()),
                    ..named(&item.id)
                }).collect(),
                ..named(&group.id)
            }
        });
        kept.filter(|entry| *entry != named(&entry.id)).chain(gone).collect()
    }

    /// A name of the person's that nothing here has yet: `person:tab-1`.
    fn free(&self, kind: &str) -> String {
        let taken: BTreeSet<&str> = self.tabs.iter()
            .flat_map(|tab| std::iter::once(tab.id.as_str()).chain(tab.groups.iter().flat_map(|group| {
                std::iter::once(group.id.as_str()).chain(group.items.iter().map(|item| item.id.as_str()))
            })))
            .collect();
        (1usize..).map(|number| format!("{PERSON}:{kind}-{number}")).find(|name| !taken.contains(name.as_str())).expect("some number is free")
    }

    /// A new tab after the one at `at`, with one new group in it, as Excel makes it.
    pub fn new_tab(&mut self, at: usize) -> usize {
        let id = self.free("tab");
        let to = (at + 1).min(self.tabs.len());
        self.tabs.insert(to, Tab { id, label: "New Tab".into(), own: true, visible: true, groups: Vec::new() });
        self.new_group(to, None);
        to
    }

    /// A new group in a tab, after the group at `after` or last.
    pub fn new_group(&mut self, tab: usize, after: Option<usize>) -> Option<usize> {
        let id = self.free("group");
        let groups = &mut self.tabs.get_mut(tab)?.groups;
        let to = after.map_or(groups.len(), |after| (after + 1).min(groups.len()));
        groups.insert(to, Group { id, label: "New Group".into(), own: true, items: Vec::new() });
        Some(to)
    }

    /// Puts a command into a group of the person's: the built-in control `id`, or a button of the person's own that
    /// runs `command`.
    pub fn add(&mut self, tab: usize, group: usize, after: Option<usize>, item: Item, command: Option<(&str, Value)>) -> Result<usize, String> {
        let free = self.free("command");
        let group = self.tabs.get_mut(tab).and_then(|tab| tab.groups.get_mut(group)).filter(|group| group.own)
            .ok_or("Commands go into a group that you made. Choose one, or press New Group first.")?;
        let item = match command {
            None => item,
            Some((command, args)) => {
                let def = ControlDef { command: Some(command.to_owned()), args, ..plain(ControlKind::Button, &item.label) };
                self.controls.insert(free.clone(), def);
                Item { id: free, ..item }
            }
        };
        if let Some(there) = group.items.iter().position(|held| held.id == item.id) {
            return Ok(there);
        }
        let to = after.map_or(group.items.len(), |after| (after + 1).min(group.items.len()));
        group.items.insert(to, item);
        Ok(to)
    }

    /// The built-in ribbon with the person's changes, under a name of its own, and what could not be done.
    pub fn applied(base: &RibbonProfile, layer: &Layer) -> (RibbonProfile, Vec<String>) {
        let applied = apply(base, std::slice::from_ref(layer));
        let mut profile = applied.profile;
        // One name for each content: a profile keeps its name for the life of the program.
        let text = serde_json::to_string(layer).unwrap_or_default();
        let mark = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |mark, byte| (mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
        profile.id = format!("{}-{PERSON}-{mark:016x}", base.id);
        // Which keys Excel gives a person's own tab is not measured, so it has none, and that is no fault of theirs.
        (profile, applied.faults.iter().filter(|fault| !fault.path.ends_with(".keytip")).map(ToString::to_string).collect())
    }
}

fn named(id: &str) -> Entry {
    Entry { id: id.to_owned(), control: None, at: None, visible: None, label: None, keytip: None, children: Vec::new() }
}

/// Where an element goes: nothing while all stand in the order they had, else first of all or after the one before it.
fn place(order: &[&str], was: &[&str], index: usize) -> Option<Anchor> {
    if order == was {
        return None;
    }
    match index.checked_sub(1) {
        Some(before) => Some(Anchor::After(order[before].to_owned())),
        None => was.first().filter(|first| **first != order[0]).map(|first| Anchor::Before((*first).to_owned())),
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn labels(tree: &Tree) -> Vec<&str> {
        tree.tabs.iter().map(|tab| tab.label.as_str()).collect()
    }

    fn at(tree: &Tree, label: &str) -> usize {
        tree.tabs.iter().position(|tab| tab.label == label).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_gfmgq__what_a_person_changes_is_kept_as_a_layer_and_read_back() {
        let base = RibbonProfile::excel();
        let mut tree = Tree::of(base, None);
        assert_eq!(tree.layer(base), None);
        assert_eq!(labels(&tree)[..2], ["Home", "Insert"]);
        let developer = at(&tree, "Developer");
        assert!(!tree.tabs[developer].visible);
        assert!(!labels(&tree).contains(&"Automate"), "a tab with nothing to show is not offered");

        // Developer is ticked, Insert renamed, Home stands after it, Help is hidden.
        tree.tabs[developer].visible = true;
        tree.tabs[1].label = "Put in".into();
        tree.tabs.swap(0, 1);
        let help = at(&tree, "Help");
        tree.tabs[help].visible = false;
        // Home loses its first group, and its last one stands first.
        let home = at(&tree, "Home");
        tree.tabs[home].groups.remove(0);
        let last = tree.tabs[home].groups.pop().unwrap();
        tree.tabs[home].groups.insert(0, last);
        // A tab of the person's own with two commands.
        let own = tree.new_tab(home);
        tree.tabs[own].label = "Mine".into();
        tree.add(own, 0, None, Item { id: "Bold".into(), label: "Bold".into() }, None).unwrap();
        tree.add(own, 0, None, Item { id: String::new(), label: "Undo".into() }, Some(("edit.undo", Value::Null))).unwrap();
        assert!(tree.add(home, 0, None, Item { id: "Bold".into(), label: "Bold".into() }, None).is_err(), "a built-in group takes no commands");

        let layer = tree.layer(base).unwrap();
        let kept: Layer = serde_json::from_str(&serde_json::to_string(&layer).unwrap()).unwrap();
        assert_eq!(Tree::of(base, Some(&kept)), tree);

        let (profile, notes) = Tree::applied(base, &kept);
        assert_eq!(notes, [""; 0]);
        assert_eq!(profile.check(None), Vec::new());
        let resolved = profile.resolve();
        let shown: Vec<_> = resolved.controls.iter().filter(|control| control.kind == ControlKind::Tab && control.section == super::super::Section::Tabs && !control.hidden)
            .map(|control| control.label.as_str()).collect();
        assert_eq!(shown[..3], ["Put in", "Home", "Mine"]);
        assert!(shown.contains(&"Developer") && !shown.contains(&"Help"));
        assert!(resolved.controls.iter().any(|control| control.command.as_deref() == Some("edit.undo") && own_control(&control.def)));
        assert_ne!(profile.id, base.id);
        // The window draws the tab too, with its commands.
        let drawn = profile.snapshot().tabs;
        let mine = drawn.iter().find(|tab| tab.label == "Mine").expect("the own tab is drawn");
        assert_eq!(mine.items.iter().map(|item| item.label.as_str()).collect::<Vec<_>>(), ["New Group", "Bold", "Undo"]);
    }

    fn own_control(id: &str) -> bool {
        own(id)
    }
}
