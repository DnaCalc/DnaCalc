//! One ribbon from the built-in profile and what workbooks, add-ins and the person say about it.
//!
//! A [`Layer`] is one customization document in the shape of Office's `customUI`: tabs, groups and controls,
//! each either a built-in one named by its `idMso` or the document's own. [`apply`] takes the layers in their
//! load order, with the person's saved one last, and gives a new profile. The built-in profile and the layers
//! are not changed, so leaving a layer out is a reset and each can still be exported as it came.
//!
//! Nothing is lost in silence: what a layer asks for and cannot have is in [`Applied::faults`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ControlDef, ControlKind, Placement, RibbonProfile, Source, source};
use crate::blocks::Fault;

/// One customization document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// The namespace its own identifiers are in. Two documents with one namespace share what they name alike.
    pub provider: String,
    /// `startFromScratch`: the built-in tabs do not show, except those a layer makes visible.
    #[serde(default)]
    pub from_scratch: bool,
    #[serde(default)]
    pub tabs: Vec<Entry>,
    /// The tabs it puts into a contextual tab set, by the set's `idMso`.
    #[serde(default)]
    pub contextual: BTreeMap<String, Vec<Entry>>,
}

/// One element of a document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// An `idMso`, or the provider's own `namespace:name`.
    pub id: String,
    /// What the provider's own element is. A built-in one is what the profile says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Anchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Its keys with one space between, in upper case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keytip: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Entry>,
}

/// Beside which element of the same parent an element goes. Without one it goes last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    Before(String),
    After(String),
}

impl Anchor {
    fn id(&self) -> &str {
        match self {
            Self::Before(id) | Self::After(id) => id,
        }
    }
}

/// The ribbon of all layers together.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub profile: RibbonProfile,
    /// What a layer asked for and did not get, in the order it was met. The path begins with the layer's place
    /// and provider.
    pub faults: Vec<Fault>,
}

struct Work {
    nodes: BTreeMap<String, ControlDef>,
    /// The last word on each place, by key.
    visible: BTreeMap<String, bool>,
    faults: Vec<Fault>,
    /// The layer in hand is the person's own.
    person: bool,
}

/// The profile with the layers applied in order.
pub fn apply(base: &RibbonProfile, layers: &[Layer]) -> Applied {
    let mut profile = base.clone();
    let mut work = Work { nodes: std::mem::take(&mut profile.nodes), visible: BTreeMap::new(), faults: Vec::new(), person: false };
    if layers.iter().any(|layer| layer.from_scratch) {
        work.visible.extend(profile.tabs.iter().map(|tab| (tab.key.clone(), false)));
    }
    for (index, layer) in layers.iter().enumerate() {
        let at = format!("layers[{index}] {}", layer.provider);
        work.person = layer.provider == super::settings::PERSON;
        work.place(base, &mut profile.tabs, &layer.tabs, "", ControlKind::Tab, &format!("{at}.tabs"));
        for (set, tabs) in &layer.contextual {
            let at = format!("{at}.contextual.{set}");
            match profile.contextual_sets.iter_mut().find(|own| own.key == *set) {
                Some(own) => work.place(base, &mut own.tabs, tabs, set, ControlKind::Tab, &at),
                None => work.fault(&at, format!("There is no contextual tab set {set}")),
            }
        }
    }
    let Work { nodes, visible, mut faults, .. } = work;
    fn prune(places: &mut Vec<Placement>, visible: &BTreeMap<String, bool>) {
        places.retain(|place| visible.get(&place.key).copied().unwrap_or(true));
        for place in places {
            prune(&mut place.children, visible);
        }
    }
    prune(&mut profile.tabs, &visible);
    for set in &mut profile.contextual_sets {
        prune(&mut set.tabs, &visible);
    }
    profile.nodes = nodes;
    drop_taken_keys(&mut profile, &mut faults);
    Applied { profile, faults }
}

impl Work {
    fn fault(&mut self, path: &str, reason: String) {
        self.faults.push(Fault { path: path.to_owned(), reason });
    }

    /// Puts one parent's entries among its places. An entry waits for an anchor that a later entry brings.
    fn place(&mut self, base: &RibbonProfile, places: &mut Vec<Placement>, entries: &[Entry], parent: &str, kind: ControlKind, at: &str) {
        let mut waiting: Vec<(usize, &Entry)> = entries.iter().enumerate().collect();
        // Where the last element beside each anchor went, so that elements after one anchor keep their order.
        let mut after: BTreeMap<&str, String> = BTreeMap::new();
        loop {
            let before = waiting.len();
            let mut later = Vec::new();
            for (index, entry) in waiting {
                let ready = entry.at.as_ref().is_none_or(|anchor| places.iter().any(|place| place.def == anchor.id()));
                if ready || places.iter().any(|place| place.def == entry.id) {
                    self.put(base, places, entry, parent, kind, &mut after, &format!("{at}[{index}]"));
                } else {
                    later.push((index, entry));
                }
            }
            waiting = later;
            if waiting.is_empty() || waiting.len() == before {
                break;
            }
        }
        // Nothing more comes: these wait for each other, or for something that is not there. They go last.
        let asked: Vec<&str> = waiting.iter().map(|(_, entry)| entry.id.as_str()).collect();
        for (index, entry) in &waiting {
            let at = format!("{at}[{index}]");
            let anchor = entry.at.as_ref().map_or("", Anchor::id);
            let reason = if asked.contains(&anchor) {
                format!("{} and {anchor} are each placed beside the other, so {} is last", entry.id, entry.id)
            } else {
                format!("{anchor} is not here to place {} beside, so it is last", entry.id)
            };
            self.fault(&at, reason);
            self.put(base, places, &Entry { at: None, ..(*entry).clone() }, parent, kind, &mut BTreeMap::new(), &at);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn put<'a>(
        &mut self,
        base: &RibbonProfile,
        places: &mut Vec<Placement>,
        entry: &'a Entry,
        parent: &str,
        kind: ControlKind,
        after: &mut BTreeMap<&'a str, String>,
        at: &str,
    ) {
        let built_in = source(&entry.id) == Source::BuiltIn;
        let known = places.iter().position(|place| place.def == entry.id);
        let index = match known {
            // Only the person moves what is there already: Excel's dialog lets them, and writes it so.
            Some(index) if self.person && entry.at.as_ref().is_some_and(|anchor| places.iter().any(|place| place.def == anchor.id())) => {
                let place = places.remove(index);
                let to = match &entry.at {
                    Some(Anchor::Before(id)) => places.iter().position(|place| place.def == *id),
                    Some(Anchor::After(id)) => places.iter().position(|place| place.def == *id).map(|at| at + 1),
                    None => None,
                };
                let to = to.unwrap_or(index.min(places.len()));
                places.insert(to, place);
                to
            }
            Some(index) => index,
            None => {
                let Some(mut place) = self.new_place(base, entry, parent, kind, at) else { return };
                if places.iter().any(|other| other.key == place.key) {
                    place.key = format!("{}-{}", place.key, places.len());
                }
                let to = match &entry.at {
                    None => places.len(),
                    Some(Anchor::Before(id)) => places.iter().position(|place| place.def == *id).unwrap_or(places.len()),
                    Some(Anchor::After(id)) => {
                        let last = after.get(id.as_str()).and_then(|key| places.iter().position(|place| place.key == *key));
                        after.insert(id.as_str(), place.key.clone());
                        last.or_else(|| places.iter().position(|place| place.def == *id)).map_or(places.len(), |index| index + 1)
                    }
                };
                places.insert(to, place);
                to
            }
        };
        let place = &mut places[index];
        if let Some(visible) = entry.visible {
            self.visible.insert(place.key.clone(), visible);
            // A tab that is hidden until someone asks for it, as Developer is, shows for the person who ticks it.
            if visible && self.person && kind == ControlKind::Tab {
                place.hidden = false;
            }
        }
        if let Some(label) = &entry.label {
            place.label = Some(label.clone());
        }
        if let Some(keytip) = &entry.keytip {
            place.keytip = Some(keytip.clone());
        }
        if entry.children.is_empty() {
            return;
        }
        let inner = match kind {
            ControlKind::Tab => ControlKind::Group,
            _ => ControlKind::Button,
        };
        // Office lets a document add groups to a built-in tab, but not controls to a built-in group.
        if built_in && kind != ControlKind::Tab {
            self.fault(at, format!("{} is built in, so nothing can be added to it", entry.id));
            return;
        }
        let key = place.key.clone();
        self.place(base, &mut place.children, &entry.children, &key, inner, &format!("{at}.children"));
    }

    fn new_place(&mut self, base: &RibbonProfile, entry: &Entry, parent: &str, kind: ControlKind, at: &str) -> Option<Placement> {
        let key = |id: &str| {
            let id = id.replace(':', ".");
            if parent.is_empty() { id } else { format!("{parent}.{id}") }
        };
        if source(&entry.id) == Source::BuiltIn {
            let Some(def) = self.nodes.get(&entry.id) else {
                self.fault(at, format!("There is no built-in control {}", entry.id));
                return None;
            };
            let fits = match kind {
                ControlKind::Tab => def.kind == ControlKind::Tab,
                ControlKind::Group => def.kind == ControlKind::Group,
                _ => !matches!(def.kind, ControlKind::Tab | ControlKind::Group),
            };
            if !fits {
                self.fault(at, format!("{} is a {:?} and cannot be here", entry.id, def.kind));
                return None;
            }
            // A built-in group in another tab brings what it holds.
            let mut copy = find(base, &entry.id).cloned().unwrap_or_else(|| Placement::at("", &entry.id));
            rename(&mut copy, &key(&entry.id));
            return Some(copy);
        }
        match (&entry.control, self.nodes.contains_key(&entry.id)) {
            (Some(control), false) => {
                self.nodes.insert(entry.id.clone(), control.clone());
            }
            // The same shared element again: the first document said what it is.
            (_, true) => {}
            (None, false) => {
                self.fault(at, format!("{} does not say what it is", entry.id));
                return None;
            }
        }
        Some(Placement::at(&key(&entry.id), &entry.id))
    }
}

fn find<'a>(profile: &'a RibbonProfile, id: &str) -> Option<&'a Placement> {
    fn within<'a>(places: &'a [Placement], id: &str) -> Option<&'a Placement> {
        places.iter().find_map(|place| if place.def == id { Some(place) } else { within(&place.children, id) })
    }
    within(&profile.tabs, id).or_else(|| profile.contextual_sets.iter().find_map(|set| within(&set.tabs, id)))
}

fn rename(place: &mut Placement, key: &str) {
    place.key = key.to_owned();
    for child in &mut place.children {
        let key = format!("{key}.{}", child.def.replace(':', "."));
        rename(child, &key);
    }
}

/// Keys that already lead somewhere stay with the place that had them first in the built-in ribbon or in load
/// order. What Excel does with two equal key tips is not measured yet, so the later one is left without a tip,
/// and so is what is inside it.
fn drop_taken_keys(profile: &mut RibbonProfile, faults: &mut Vec<Fault>) {
    struct Keys<'a> {
        taken: Vec<String>,
        faults: &'a mut Vec<Fault>,
    }
    fn clear(places: &mut [Placement]) -> bool {
        places.iter_mut().fold(false, |any, place| {
            let own = place.keytip.take().is_some();
            clear(&mut place.children) || own || any
        })
    }
    impl Keys<'_> {
        /// The built-in places first, then with `added` everything a layer brought, with what is inside it.
        fn walk(&mut self, places: &mut [Placement], keys: &str, added: bool, within: bool) {
            for place in places {
                let brought = within || matches!(source(&place.def), Source::Provider(_));
                if brought && !added {
                    continue;
                }
                let Some(tip) = &place.keytip else {
                    // Without keys of its own a tab leads nowhere. A group is passed through.
                    if brought && keys.is_empty() {
                        if clear(&mut place.children) {
                            self.faults.push(Fault { path: format!("{}.keytip", place.key), reason: "Without a key tip, no keys reach what is inside".into() });
                        }
                    } else {
                        self.walk(&mut place.children, keys, added, brought);
                    }
                    continue;
                };
                let full = if keys.is_empty() { tip.clone() } else { format!("{keys} {tip}") };
                if brought == added {
                    let inside = |outer: &str, path: &str| path.strip_prefix(outer).is_some_and(|rest| rest.starts_with(' '));
                    let clash = self.taken.iter().any(|other| *other == full || inside(&full, other) || inside(other, &full) && other != keys && !inside(other, keys));
                    if brought && clash {
                        self.faults.push(Fault { path: format!("{}.keytip", place.key), reason: format!("The keys {full} already reach another place") });
                        place.keytip = None;
                        clear(&mut place.children);
                        continue;
                    }
                    self.taken.push(full.clone());
                }
                self.walk(&mut place.children, &full, added, brought);
            }
        }
    }
    let mut keys = Keys { taken: Vec::new(), faults };
    for added in [false, true] {
        keys.walk(&mut profile.tabs, "", added, false);
        for set in &mut profile.contextual_sets {
            keys.walk(&mut set.tabs, "", added, false);
        }
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layer(value: serde_json::Value) -> Layer {
        serde_json::from_value(value).expect("a layer")
    }

    fn group(id: &str) -> serde_json::Value {
        json!({ "id": id, "control": { "kind": "group", "label": id } })
    }

    fn placed(id: &str, side: &str, anchor: &str) -> serde_json::Value {
        json!({ "id": id, "control": { "kind": "group", "label": id }, "at": { side: anchor } })
    }

    /// The first few identifiers inside a tab, or of the tabs.
    fn ids(applied: &Applied, tab: Option<&str>) -> Vec<String> {
        let places = match tab {
            None => &applied.profile.tabs,
            Some(tab) => &applied.profile.tabs.iter().find(|place| place.def == tab).unwrap().children,
        };
        places.iter().map(|place| place.def.clone()).collect()
    }

    fn faults(applied: &Applied) -> Vec<String> {
        applied.faults.iter().map(ToString::to_string).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__layers_add_beside_an_anchor_in_their_order_and_leaving_one_out_is_a_reset() {
        let base = RibbonProfile::excel();
        let first = layer(json!({ "provider": "a", "tabs": [
            { "id": "TabHome", "children": [placed("a:one", "after", "GroupFont"), placed("a:two", "after", "GroupFont"), placed("a:three", "before", "GroupFont")] },
            { "id": "a:Tab", "control": { "kind": "tab", "label": "Reports" }, "at": { "after": "TabHome" }, "keytip": "X", "children": [
                { "id": "a:own", "control": { "kind": "group", "label": "Own" }, "children": [
                    { "id": "a:Run", "control": { "kind": "button", "label": "Run", "command": "grid.bold" }, "keytip": "R" }
                ] },
                { "id": "GroupFont" }
            ] }
        ] }));
        let second = layer(json!({ "provider": "b", "tabs": [{ "id": "TabHome", "children": [placed("b:one", "after", "a:one"), group("b:last")] }] }));
        let both = apply(base, &[first.clone(), second.clone()]);
        assert_eq!(faults(&both), [""; 0]);
        let home = ids(&both, Some("TabHome"));
        assert_eq!(home[..6], ["GroupClipboard", "a:three", "GroupFont", "a:one", "b:one", "a:two"]);
        assert_eq!(home.last().unwrap(), "b:last");
        assert_eq!(ids(&both, None)[..3], ["TabHome", "a:Tab", "TabInsert"]);
        assert_eq!(both.profile.check(None), Vec::new());

        // The tab's own button and the built-in group's copy have keys and places of their own.
        let resolved = both.profile.resolve();
        assert_eq!(resolved.controls.iter().find(|control| control.def == "a:Run").unwrap().path.as_deref(), Some("X R"));
        let bold: Vec<_> = resolved.controls.iter().filter(|control| control.def == "Bold").map(|control| (control.key.as_str(), control.path.as_deref())).collect();
        assert_eq!(bold, [("h-1", Some("H 1")), ("a.Tab.GroupFont.Bold", Some("X 1"))]);

        // The built-in profile is as it was, and without the first layer nothing of it is left.
        assert_eq!(apply(base, &[]).profile, *base);
        let alone = apply(base, &[second]);
        assert_eq!(faults(&alone), ["layers[0] b.tabs[0].children[0] · a:one is not here to place b:one beside, so it is last"]);
        let home = ids(&alone, Some("TabHome"));
        assert_eq!(home[home.len() - 2..], ["b:last", "b:one"]);
        assert!(!alone.profile.nodes.keys().any(|id| id.starts_with("a:")));
        // The layer survives being written and read.
        assert_eq!(layer(serde_json::to_value(&first).unwrap()), first);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__what_cannot_be_placed_is_said_and_still_shown() {
        let base = RibbonProfile::excel();
        let applied = apply(base, &[layer(json!({ "provider": "a", "tabs": [
            { "id": "TabHome", "children": [
                placed("a:late", "after", "a:early"),
                placed("a:early", "before", "GroupFont"),
                placed("a:x", "after", "a:y"),
                placed("a:y", "after", "a:x"),
                { "id": "GroupFont", "children": [{ "id": "a:Button", "control": { "kind": "button", "label": "B", "command": "grid.bold" } }] },
                { "id": "Bold" },
                { "id": "GroupNowhere" },
                { "id": "a:Unknown" }
            ] }
        ], "contextual": { "TabSetNone": [] } }))]);
        assert_eq!(faults(&applied), [
            "layers[0] a.tabs[0].children[4] · GroupFont is built in, so nothing can be added to it",
            "layers[0] a.tabs[0].children[5] · Bold is a Toggle and cannot be here",
            "layers[0] a.tabs[0].children[6] · There is no built-in control GroupNowhere",
            "layers[0] a.tabs[0].children[7] · a:Unknown does not say what it is",
            "layers[0] a.tabs[0].children[2] · a:x and a:y are each placed beside the other, so a:x is last",
            "layers[0] a.tabs[0].children[3] · a:y and a:x are each placed beside the other, so a:y is last",
            "layers[0] a.contextual.TabSetNone · There is no contextual tab set TabSetNone",
        ]);
        let home = ids(&applied, Some("TabHome"));
        assert_eq!(home[..4], ["GroupClipboard", "a:early", "a:late", "GroupFont"]);
        assert_eq!(home[home.len() - 2..], ["a:x", "a:y"]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__visibility_is_the_last_layers_word_and_from_scratch_hides_the_built_in_tabs() {
        let base = RibbonProfile::excel();
        let hide = layer(json!({ "provider": "a", "tabs": [{ "id": "TabHome", "children": [{ "id": "GroupFont", "visible": false }] }, { "id": "TabData", "visible": false }] }));
        let show = layer(json!({ "provider": "user", "tabs": [{ "id": "TabData", "visible": true, "label": "Figures" }] }));
        let applied = apply(base, &[hide.clone(), show]);
        assert!(!ids(&applied, Some("TabHome")).contains(&"GroupFont".to_owned()));
        let resolved = applied.profile.resolve();
        assert_eq!(resolved.controls.iter().find(|control| control.def == "TabData").unwrap().label, "Figures");
        // Its keys go with it, and the command keeps its Office identifier.
        assert!(resolved.controls.iter().all(|control| control.path.as_deref() != Some("H 1")));
        assert_eq!(applied.profile.command_for("Bold"), Some("grid.bold"));
        assert!(!ids(&apply(base, &[hide]), None).contains(&"TabData".to_owned()));

        let scratch = layer(json!({ "provider": "a", "from_scratch": true, "tabs": [
            { "id": "a:Tab", "control": { "kind": "tab", "label": "Only" } }, { "id": "TabView", "visible": true }
        ] }));
        assert_eq!(ids(&apply(base, &[scratch]), None), ["TabView", "a:Tab"]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__a_key_tip_that_is_taken_is_left_to_the_place_that_had_it() {
        let base = RibbonProfile::excel();
        let tab = |provider: &str, keytip: &str| layer(json!({ "provider": provider, "tabs": [
            { "id": format!("{provider}:Tab"), "control": { "kind": "tab", "label": provider }, "keytip": keytip, "at": { "before": "TabHome" }, "children": [
                { "id": format!("{provider}:g"), "control": { "kind": "group", "label": "G" }, "children": [
                    { "id": format!("{provider}:Run"), "control": { "kind": "button", "label": "Run", "command": "grid.bold" }, "keytip": "R" }
                ] }
            ] }
        ] }));
        let applied = apply(base, &[tab("a", "H"), tab("b", "X"), tab("c", "X")]);
        assert_eq!(faults(&applied), [
            "a.Tab.keytip · The keys H already reach another place",
            "c.Tab.keytip · The keys X already reach another place",
        ]);
        assert_eq!(applied.profile.check(None), Vec::new());
        let resolved = applied.profile.resolve();
        let path = |id: &str| resolved.controls.iter().find(|control| control.def == id).unwrap().path.clone();
        assert_eq!((path("TabHome").as_deref(), path("b:Run").as_deref()), (Some("H"), Some("X R")));
        assert_eq!(path("a:Tab"), None);
    }
}
