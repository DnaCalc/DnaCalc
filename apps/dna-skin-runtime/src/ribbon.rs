//! An application's command surface as data: the tabs, groups, Quick Access Toolbar, backstage and older
//! menu paths of one Office build and locale, apart from any view.
//!
//! A [`ControlDef`] says what a control is and what it runs. A [`Placement`] puts a definition somewhere, with
//! its key tip, and one definition can be placed many times. [`RibbonProfile::resolve`] turns the profile into
//! one ordered list, and the painted group ([`Resolved::nodes`]), the key tips ([`Resolved::tips`]), search
//! and the Office ID mapping ([`Resolved::command_for`]) all read that list, so they cannot disagree.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock};

use calc_skin::{ViewRibbon, ViewToolbar};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blocks::Fault;
use crate::commands::{CommandArgs, KeyTip, KeyTipAction};
use crate::nodes::{CommandNode, NodeKind, Unavailable};

/// The profile's own namespace, for a definition whose Office `idMso` is not checked yet.
pub const LOCAL: &str = "dna";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RibbonProfile {
    /// The keymap profile this belongs to (`excel-365-win-en-us`).
    pub id: String,
    /// The Office build the inventory was taken from, or `unrecorded`.
    pub build: String,
    pub locale: String,
    /// Where the inventory comes from and how far it is checked.
    pub evidence: String,
    /// The definitions, by identifier. An identifier without a namespace is a built-in Office `idMso` and is
    /// case-sensitive; `dna:<name>` is this profile's own; `<namespace>:<name>` belongs to a provider.
    pub nodes: BTreeMap<String, ControlDef>,
    #[serde(default)]
    pub backstage: Vec<Placement>,
    pub tabs: Vec<Placement>,
    #[serde(default)]
    pub contextual_sets: Vec<ContextualSet>,
    #[serde(default)]
    pub qat: Vec<Placement>,
    /// Controls of the title bar that have a key tip, such as the search box.
    #[serde(default)]
    pub title_bar: Vec<Placement>,
    #[serde(default)]
    pub context_menus: BTreeMap<String, Vec<Placement>>,
    /// Compatibility paths such as Alt E S. They take keys and are never painted as tabs.
    #[serde(default)]
    pub legacy_paths: Vec<Placement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ControlKind {
    Tab,
    Group,
    Menu,
    Button,
    Toggle,
    Split,
    /// A box that takes typed text or a picked value; the value is the command's argument, given at use.
    Combo,
    /// A numbered Quick Access place: it runs whatever Alt and its digit are bound to.
    QuickAccess,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlDef {
    pub kind: ControlKind,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The state binding the control shows, as the command table names it (`bold`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// A condition in the command table's words; the control is left out while it does not hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub args: Value,
    /// Who owes the control, when nothing runs yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<Unavailable>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    Large,
    #[default]
    Normal,
    Small,
}

/// One place a definition appears. Its parent and order are its position in the profile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// The place, unique in the profile.
    pub key: String,
    #[serde(rename = "ref")]
    pub def: String,
    /// The key or keys that reach it from its parent. A place without one is passed through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keytip: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    /// A label for this place alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Takes keys but is not shown among the tips.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Placement>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Tabs that show only for a kind of selection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextualSet {
    pub key: String,
    pub label: String,
    pub when: String,
    pub tabs: Vec<Placement>,
}

/// Whose a definition is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    /// An Office `idMso`.
    BuiltIn,
    /// This profile's own, until its `idMso` is checked.
    Local,
    Provider(&'a str),
}

pub fn source(id: &str) -> Source<'_> {
    match id.split_once(':') {
        None => Source::BuiltIn,
        Some((LOCAL, _)) => Source::Local,
        Some((namespace, _)) => Source::Provider(namespace),
    }
}

/// Where in the profile a place is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Section {
    Backstage,
    Tabs,
    Contextual(String),
    Qat,
    TitleBar,
    ContextMenu(String),
    Legacy,
}

/// A place with its definition applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub key: String,
    pub def: String,
    pub section: Section,
    pub parent: Option<String>,
    /// Its position among the places of its parent.
    pub order: usize,
    pub depth: usize,
    pub kind: ControlKind,
    pub label: String,
    /// The keys from Alt to this place, or `None` when it has no key tip.
    pub path: Option<String>,
    pub size: Size,
    pub hidden: bool,
    pub command: Option<String>,
    pub args: Value,
    pub state: Option<String>,
    pub visible_when: Option<String>,
    pub image: Option<String>,
    pub missing: Option<Unavailable>,
    pub has_children: bool,
}

/// What a key tip does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipAction {
    Group,
    Command(String),
    /// Runs the command and keeps the next keys of this path available.
    CommandGroup(String),
    QuickAccess,
    Missing { owner: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tip {
    /// Space-delimited key names from Alt.
    pub path: String,
    pub label: String,
    pub action: TipAction,
    /// What the command is given.
    pub args: Value,
    pub hidden: bool,
}

/// The profile as one ordered list, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub controls: Vec<Control>,
}

impl RibbonProfile {
    /// The built-in Excel profile for Windows, en-US.
    pub fn excel() -> &'static Self {
        static PROFILE: OnceLock<RibbonProfile> = OnceLock::new();
        PROFILE.get_or_init(|| {
            serde_json::from_str(include_str!("../data/excel-365-win-en-us.ribbon.json"))
                .expect("the built-in Excel profile parses")
        })
    }

    /// A registered profile by its keymap profile name.
    pub fn named(id: &str) -> Option<&'static Self> {
        (id == Self::excel().id).then(Self::excel)
    }

    fn sections(&self) -> Vec<(Section, &[Placement])> {
        let mut sections = vec![(Section::Backstage, &self.backstage[..]), (Section::Tabs, &self.tabs[..])];
        sections.extend(self.contextual_sets.iter().map(|set| (Section::Contextual(set.key.clone()), &set.tabs[..])));
        sections.push((Section::Qat, &self.qat[..]));
        sections.push((Section::TitleBar, &self.title_bar[..]));
        sections.extend(self.context_menus.iter().map(|(menu, places)| (Section::ContextMenu(menu.clone()), &places[..])));
        sections.push((Section::Legacy, &self.legacy_paths[..]));
        sections
    }

    /// Every problem in the profile, in reading order. With the known commands, a control's command must be
    /// registered and take the arguments the definition supplies.
    pub fn check(&self, commands: Option<&dyn CommandArgs>) -> Vec<Fault> {
        let mut faults = Vec::new();
        for (id, def) in &self.nodes {
            let mut fault = |at: &str, reason: String| faults.push(Fault { path: format!("nodes.{id}{at}"), reason });
            let name_ok = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
            let id_ok = match id.split_once(':') {
                None => name_ok(id) && !id.contains(['.', '-']),
                Some((namespace, name)) => name_ok(namespace) && name_ok(name),
            };
            if !id_ok {
                fault("", format!("{id} is not an Office idMso or a namespace:name"));
            }
            if def.label.trim().is_empty() {
                fault(".label", format!("{id} needs a label"));
            }
            let container = matches!(def.kind, ControlKind::Tab | ControlKind::Group | ControlKind::Menu);
            match (&def.command, &def.missing) {
                (Some(_), Some(_)) => fault(".missing", format!("{id} both runs a command and is missing")),
                (None, None) if !container && def.kind != ControlKind::QuickAccess => {
                    fault(".command", format!("{id} names no command and does not say who owes it"))
                }
                (Some(_), _) | (_, Some(_)) if matches!(def.kind, ControlKind::Tab | ControlKind::Group | ControlKind::QuickAccess) => {
                    fault(".command", format!("{id} is a {:?} and runs nothing itself", def.kind))
                }
                _ => {}
            }
            if def.missing.as_ref().is_some_and(|missing| missing.owner.trim().is_empty() || missing.reason.trim().is_empty()) {
                fault(".missing", format!("{id} must name an owner and a reason"));
            }
            if def.command.is_none() && !def.args.is_null() {
                fault(".args", format!("{id} has arguments and no command"));
            }
            if let (Some(command), Some(known)) = (&def.command, commands) {
                match known.args_of(command) {
                    None => fault(".command", format!("{id} · command {command} is not available")),
                    // A box's value comes when it is used, so its command must be one that takes a value.
                    Some(args) if def.kind == ControlKind::Combo && def.args.is_null() => {
                        if args.check(&Value::Null).is_ok() {
                            fault(".kind", format!("{id} · {command} takes no value for a box to give"));
                        }
                    }
                    Some(args) => {
                        if let Err(reason) = args.check(&def.args) {
                            fault(".args", format!("{id} · {command}: {reason}"));
                        }
                    }
                }
            }
        }
        let mut keys = BTreeSet::new();
        for (section, places) in self.sections() {
            let root = match &section {
                Section::Backstage => "backstage".to_owned(),
                Section::Tabs => "tabs".to_owned(),
                Section::Contextual(set) => format!("contextual_sets.{set}"),
                Section::Qat => "qat".to_owned(),
                Section::TitleBar => "title_bar".to_owned(),
                Section::ContextMenu(menu) => format!("context_menus.{menu}"),
                Section::Legacy => "legacy_paths".to_owned(),
            };
            self.check_places(places, &root, &mut keys, &mut faults);
        }
        // Key paths are one space from Alt: two places cannot answer the same keys.
        let mut paths = BTreeSet::new();
        for control in self.resolve().controls {
            if let Some(path) = control.path
                && !paths.insert(path.clone())
            {
                faults.push(Fault { path: format!("{}.keytip", control.key), reason: format!("The keys {path} already reach another place") });
            }
        }
        faults
    }

    fn check_places<'a>(&'a self, places: &'a [Placement], root: &str, keys: &mut BTreeSet<&'a str>, faults: &mut Vec<Fault>) {
        for (index, place) in places.iter().enumerate() {
            let path = format!("{root}[{index}]");
            if place.key.is_empty() || !keys.insert(&place.key) {
                faults.push(Fault { path: format!("{path}.key"), reason: format!("Invalid or duplicate place {}", place.key) });
            }
            match self.nodes.get(&place.def) {
                None => faults.push(Fault { path: format!("{path}.ref"), reason: format!("Place {} names the unknown definition {}", place.key, place.def) }),
                Some(def) => {
                    let leaf = matches!(def.kind, ControlKind::Button | ControlKind::Toggle | ControlKind::Combo | ControlKind::QuickAccess);
                    if leaf && !place.children.is_empty() && def.command.is_none() {
                        faults.push(Fault { path: format!("{path}.children"), reason: format!("Place {} cannot hold other places", place.key) });
                    }
                }
            }
            if place.keytip.as_ref().is_some_and(|tip| tip.is_empty() || tip.contains(' ') || tip != &tip.to_uppercase()) {
                faults.push(Fault { path: format!("{path}.keytip"), reason: format!("Place {} needs an upper-case key tip without spaces", place.key) });
            }
            self.check_places(&place.children, &format!("{path}.children"), keys, faults);
        }
    }

    /// The single resolved list every reader uses. A place whose definition is unknown is left out; [`check`]
    /// reports it.
    ///
    /// [`check`]: Self::check
    pub fn resolve(&self) -> Resolved {
        let mut controls = Vec::new();
        for (section, places) in self.sections() {
            self.resolve_places(places, &section, None, None, 0, &mut controls);
        }
        Resolved { controls }
    }

    fn resolve_places(&self, places: &[Placement], section: &Section, parent: Option<&str>, keys: Option<&str>, depth: usize, out: &mut Vec<Control>) {
        for (order, place) in places.iter().enumerate() {
            let Some(def) = self.nodes.get(&place.def) else { continue };
            let path = place.keytip.as_ref().map(|tip| match keys {
                Some(before) => format!("{before} {tip}"),
                None => tip.clone(),
            });
            out.push(Control {
                key: place.key.clone(),
                def: place.def.clone(),
                section: section.clone(),
                parent: parent.map(str::to_owned),
                order,
                depth,
                kind: def.kind,
                label: place.label.clone().unwrap_or_else(|| def.label.clone()),
                path: path.clone(),
                size: place.size,
                hidden: place.hidden,
                command: def.command.clone(),
                args: def.args.clone(),
                state: def.state.clone(),
                visible_when: def.visible_when.clone(),
                image: def.image.clone(),
                missing: def.missing.clone(),
                has_children: !place.children.is_empty(),
            });
            // A place without a key tip is passed through: its children are reached from its parent's keys.
            self.resolve_places(&place.children, section, Some(&place.key), path.as_deref().or(keys), depth + 1, out);
        }
    }

    /// The command a built-in Office control stands for. Only an `idMso` is looked up: a local or provider
    /// identifier never answers for one. A definition answers whether or not it is placed anywhere.
    pub fn command_for(&self, id_mso: &str) -> Option<&str> {
        if source(id_mso) != Source::BuiltIn {
            return None;
        }
        self.nodes.get(id_mso).and_then(|def| def.command.as_deref())
    }

    /// The built-in Office identifiers that stand for each command, in order of identifier.
    pub fn office_ids(&self) -> BTreeMap<String, Vec<String>> {
        let mut ids: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, def) in &self.nodes {
            if let (Source::BuiltIn, Some(command)) = (source(id), &def.command) {
                ids.entry(command.clone()).or_default().push(id.clone());
            }
        }
        ids
    }

    /// The tabs as a view document holds them: whole and its own, so that it can be changed in any way. The
    /// File menu is the first of them. What a provider put into the profile stays behind, because only its
    /// provider can run it, and so do the numbered Quick Access places, which are a person's own.
    pub fn snapshot(&self) -> ViewRibbon {
        let resolved = self.resolve();
        let tabs: Vec<ViewToolbar> = resolved.controls.iter()
            .filter(|control| control.parent.is_none() && !control.hidden && matches!(control.section, Section::Backstage | Section::Tabs))
            .filter_map(|tab| {
                let items = resolved.tab_items(&tab.key);
                (!items.is_empty()).then(|| ViewToolbar {
                    id: tab.key.clone(),
                    label: tab.label.clone(),
                    keytip: tab.path.clone(),
                    command: tab.command.clone(),
                    items,
                })
            })
            .collect();
        ViewRibbon { profile: self.id.clone(), revision: Some(revision(&tabs)), tabs }
    }

    /// Moves a place to `index` among the places inside `parent`, another place's key. A draft copy changes;
    /// the profile it was copied from does not. A refused move changes nothing.
    pub fn move_place(&mut self, key: &str, parent: &str, index: usize) -> Result<(), String> {
        fn take(places: &mut Vec<Placement>, key: &str) -> Option<Placement> {
            if let Some(at) = places.iter().position(|place| place.key == key) {
                return Some(places.remove(at));
            }
            places.iter_mut().find_map(|place| take(&mut place.children, key))
        }
        fn find<'a>(places: &'a mut [Placement], key: &str) -> Option<&'a mut Placement> {
            for place in places {
                if place.key == key {
                    return Some(place);
                }
                if let Some(found) = find(&mut place.children, key) {
                    return Some(found);
                }
            }
            None
        }
        let resolved = self.resolve();
        if resolved.control(key).is_none() {
            return Err(format!("There is no place {key}"));
        }
        let mut above = resolved.control(parent).ok_or_else(|| format!("There is no place {parent}"))?;
        loop {
            if above.key == key {
                return Err(format!("{parent} is {key} or inside it"));
            }
            match above.parent.as_deref().and_then(|up| resolved.control(up)) {
                Some(up) => above = up,
                None => break,
            }
        }
        let mut lists: Vec<&mut Vec<Placement>> =
            vec![&mut self.backstage, &mut self.tabs, &mut self.qat, &mut self.title_bar, &mut self.legacy_paths];
        lists.extend(self.contextual_sets.iter_mut().map(|set| &mut set.tabs));
        lists.extend(self.context_menus.values_mut());
        let moved = lists.iter_mut().find_map(|list| take(list, key)).expect("the place was resolved");
        let target = lists.iter_mut().find_map(|list| find(list, parent)).expect("the parent was resolved");
        let at = index.min(target.children.len());
        target.children.insert(at, moved);
        Ok(())
    }
}

impl Resolved {
    /// The key tips, in reading order.
    pub fn tips(&self) -> Vec<Tip> {
        self.controls
            .iter()
            .filter_map(|control| {
                let path = control.path.clone()?;
                let action = match (&control.command, &control.missing, control.kind) {
                    (_, _, ControlKind::QuickAccess) => TipAction::QuickAccess,
                    (_, Some(missing), _) => TipAction::Missing { owner: missing.owner.clone() },
                    (Some(command), _, _) if control.has_children => TipAction::CommandGroup(command.clone()),
                    (Some(command), _, _) => TipAction::Command(command.clone()),
                    (None, None, _) => TipAction::Group,
                };
                Some(Tip { path, label: control.label.clone(), action, args: control.args.clone(), hidden: control.hidden })
            })
            .collect()
    }

    pub fn control(&self, key: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.key == key)
    }

    /// A tab's places in one list. A named separator begins each group, and an unnamed one what no group holds.
    fn tab_items(&self, tab: &str) -> Vec<CommandNode> {
        let mut items = Vec::new();
        let mut in_group = false;
        for control in self.controls.iter().filter(|control| control.parent.as_deref() == Some(tab)) {
            if control.kind == ControlKind::Group {
                let held = self.nodes(&control.key);
                if !held.is_empty() {
                    items.push(CommandNode::of(&control.key, NodeKind::Separator, &control.label));
                    items.extend(held);
                    in_group = true;
                }
            } else if let Some(node) = self.node(control) {
                if std::mem::take(&mut in_group) {
                    items.push(CommandNode::separator(&format!("{}-line", control.key)));
                }
                items.push(node);
            }
        }
        items
    }

    /// The places inside `parent` as command nodes, for a menu bar or toolbar to draw. A node's identifier is
    /// its place, so two places of one definition stay apart.
    pub fn nodes(&self, parent: &str) -> Vec<CommandNode> {
        self.controls
            .iter()
            .filter(|control| control.parent.as_deref() == Some(parent))
            .filter_map(|control| self.node(control))
            .collect()
    }

    /// One place with what it holds. `None` for a place that is not drawn, or that a provider owns.
    fn node(&self, control: &Control) -> Option<CommandNode> {
        if control.hidden || control.kind == ControlKind::QuickAccess || matches!(source(&control.def), Source::Provider(_)) {
            return None;
        }
        let children = self.nodes(&control.key);
        let kind = match control.kind {
            ControlKind::Toggle => NodeKind::Toggle,
            ControlKind::Split => NodeKind::Split,
            ControlKind::Combo => NodeKind::Combo,
            ControlKind::Button if children.is_empty() => NodeKind::Button,
            _ if children.is_empty() => return None,
            _ => NodeKind::Menu,
        };
        let mut node = CommandNode::of(&control.key, kind, &control.label);
        node.icon = control.image.clone();
        node.keytip = control.path.as_deref().and_then(|path| path.rsplit(' ').next()).map(str::to_owned);
        if kind != NodeKind::Menu {
            node.command = control.command.clone();
            node.args = control.args.clone();
            node.unavailable = control.missing.clone();
        }
        node.children = children;
        Some(node)
    }
}

/// What these tabs are, in short: other tabs have another name.
fn revision(tabs: &[ViewToolbar]) -> String {
    let text = serde_json::to_string(tabs).expect("plain data");
    // FNV-1a: small, and the same in every build.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The profile a view's ribbon was copied from has other tabs now.
#[derive(Clone, Debug, PartialEq)]
pub struct Renewal {
    pub ribbon: ViewRibbon,
    /// The view's own tabs are no longer what was copied, and taking the new ones loses that.
    pub edited: bool,
}

/// The profile's tabs, when they are not those this ribbon was copied from. Nothing changes a view by itself.
pub fn renewal(own: &ViewRibbon) -> Option<Renewal> {
    let copied = own.revision.as_ref()?;
    let ribbon = RibbonProfile::named(&own.profile)?.snapshot();
    (ribbon.revision.as_ref() != Some(copied)).then(|| Renewal { ribbon, edited: revision(&own.tabs) != *copied })
}

/// A place of a view's ribbon that a key reaches.
struct Reached<'a> {
    /// Where it stands in the document.
    at: String,
    path: String,
    tab: Option<&'a ViewToolbar>,
    node: Option<&'a CommandNode>,
}

/// The places with a key tip, in reading order. A place without one is passed through.
fn reached(tabs: &[ViewToolbar]) -> Vec<Reached<'_>> {
    fn inside<'a>(nodes: &'a [CommandNode], at: &str, keys: &str, out: &mut Vec<Reached<'a>>) {
        for (index, node) in nodes.iter().enumerate() {
            let at = format!("{at}[{index}]");
            let path = node.keytip.as_ref().map(|tip| if keys.is_empty() { tip.clone() } else { format!("{keys} {tip}") });
            if let Some(path) = &path {
                out.push(Reached { at: at.clone(), path: path.clone(), tab: None, node: Some(node) });
            }
            inside(&node.children, &format!("{at}.children"), path.as_deref().unwrap_or(keys), out);
        }
    }
    let mut out = Vec::new();
    for (index, tab) in tabs.iter().enumerate() {
        let at = format!("[{index}]");
        if let Some(tip) = &tab.keytip {
            out.push(Reached { at: at.clone(), path: tip.clone(), tab: Some(tab), node: None });
        }
        inside(&tab.items, &format!("{at}.items"), tab.keytip.as_deref().unwrap_or(""), &mut out);
    }
    out
}

/// What is wrong with the key tips of a view's ribbon.
pub fn key_tip_faults(ribbon: &ViewRibbon, root: &str) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut paths = BTreeSet::new();
    for Reached { at, path, tab, node } in reached(&ribbon.tabs) {
        let tip = tab.and_then(|tab| tab.keytip.as_deref()).or_else(|| node.and_then(|node| node.keytip.as_deref())).unwrap_or("");
        let reason = if tip.is_empty() || tip.contains(char::is_whitespace) || tip != tip.to_uppercase() {
            format!("A key tip is one upper-case key, not {tip:?}")
        } else if node.is_some_and(|node| matches!(node.kind, NodeKind::Separator | NodeKind::List | NodeKind::Combo)) {
            "Only a tab, a menu and a button have a key tip".into()
        } else if !paths.insert(path.clone()) {
            format!("The keys {path} already reach another place")
        } else {
            continue;
        };
        faults.push(Fault { path: format!("{root}{at}.keytip"), reason });
    }
    faults
}

/// Keeps a text for the life of the program, once, because the keymap holds its tips by reference.
fn keep(text: &str) -> &'static str {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = kept.get(text) {
        return known;
    }
    let text: &'static str = Box::leak(text.into());
    kept.insert(text);
    text
}

fn kept_tip(tip: &Tip) -> KeyTip {
    KeyTip {
        path: keep(&tip.path),
        label: keep(&tip.label),
        action: match &tip.action {
            TipAction::Group => KeyTipAction::Group,
            TipAction::Command(id) => KeyTipAction::Command(keep(id)),
            TipAction::CommandGroup(id) => KeyTipAction::CommandGroup(keep(id)),
            TipAction::QuickAccess => KeyTipAction::QuickAccess,
            TipAction::Missing { owner } => KeyTipAction::NotModelled { owner: keep(owner) },
        },
        args: if tip.args.is_null() { "" } else { keep(&tip.args.to_string()) },
        hidden: tip.hidden,
    }
}

/// The key tips of a view's own ribbon. The older menu paths and the title bar's tips of the profile it was
/// copied from go on working, except where a tab of the view has their first key.
pub fn view_key_tips(ribbon: &ViewRibbon) -> Vec<KeyTip> {
    let mut tips: Vec<Tip> = reached(&ribbon.tabs).into_iter().map(|Reached { path, tab, node, .. }| {
        let label = tab.map(|tab| &tab.label).or_else(|| node.map(|node| &node.label)).cloned().unwrap_or_default();
        let action = match node {
            Some(CommandNode { unavailable: Some(missing), .. }) => TipAction::Missing { owner: missing.owner.clone() },
            Some(node) if !node.opens() => node.command.clone().map_or(TipAction::Group, TipAction::Command),
            Some(_) => TipAction::Group,
            None => tab.and_then(|tab| tab.command.clone()).map_or(TipAction::Group, TipAction::CommandGroup),
        };
        let args = node.filter(|_| matches!(action, TipAction::Command(_))).map(|node| node.args.clone()).unwrap_or_default();
        Tip { path, label, action, args, hidden: false }
    }).collect();
    let first = |path: &str| path.split(' ').next().map(str::to_owned);
    let taken: BTreeSet<_> = tips.iter().map(|tip| first(&tip.path)).collect();
    let profile = RibbonProfile::named(&ribbon.profile).map(RibbonProfile::resolve);
    tips.extend(profile.into_iter().flat_map(|mut resolved| {
        resolved.controls.retain(|control| matches!(control.section, Section::Legacy | Section::TitleBar));
        resolved.tips()
    }).filter(|tip| !taken.contains(&first(&tip.path))));
    tips.iter().map(kept_tip).collect()
}

/// The key tips of a registered profile, by its keymap profile name.
pub fn key_tips(profile: &str) -> Option<&'static [KeyTip]> {
    RibbonProfile::named(profile).map(|_| excel_key_tips())
}

/// The built-in Excel profile's key tips in the keymap's form. They are made once and kept for the life of
/// the program, because the keymap holds them by reference.
pub fn excel_key_tips() -> &'static [KeyTip] {
    static TIPS: OnceLock<Vec<KeyTip>> = OnceLock::new();
    TIPS.get_or_init(|| RibbonProfile::excel().resolve().tips().iter().map(kept_tip).collect())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::commands::{About, CommandId, CommandSpec, CommandTable, When};

    fn table(ids: &[&str]) -> CommandTable {
        let mut table = CommandTable::default();
        for id in ids {
            let spec = CommandSpec {
                id: CommandId::from(*id),
                label: (*id).to_owned().into(),
                enabled: When::ALWAYS,
                state: None,
                about: About::default(),
            };
            table.register(spec, |_| Ok(()));
        }
        table
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_asxai__the_excel_profile_is_well_formed_and_one_list_feeds_tips_paint_and_office_ids() {
        let profile = RibbonProfile::excel();
        assert_eq!(profile.check(None), Vec::new());
        assert_eq!((profile.id.as_str(), profile.locale.as_str()), ("excel-365-win-en-us", "en-US"));
        let resolved = profile.resolve();
        let tips = resolved.tips();
        assert_eq!((profile.nodes.len(), resolved.controls.len(), tips.len()), (164, 158, 155));

        // Bold is bound once, in its definition; the tip, the painted node and the Office ID all come from it.
        let bold = resolved.control("h-1").unwrap();
        assert_eq!((bold.def.as_str(), bold.command.as_deref(), bold.path.as_deref()), ("Bold", Some("grid.bold"), Some("H 1")));
        assert_eq!((bold.parent.as_deref(), bold.order, bold.state.as_deref()), (Some("home-font"), 0, Some("bold")));
        assert!(tips.contains(&Tip { path: "H 1".into(), label: "Bold".into(), action: TipAction::Command("grid.bold".into()), args: Value::Null, hidden: false }));
        assert_eq!(profile.command_for("Bold"), Some("grid.bold"));
        assert_eq!(profile.command_for("bold"), None, "an idMso is case-sensitive");
        assert_eq!(profile.command_for("dna:grid.flash-fill"), None, "a local identifier is not an Office one");
        assert_eq!(profile.command_for("PasteValues"), Some("classic.paste-values"));
        assert_eq!(profile.office_ids().get("grid.bold"), Some(&vec!["Bold".to_owned()]));
        assert_eq!(profile.office_ids().len(), 117);
        let font: Vec<_> = resolved.nodes("home-font").into_iter().map(|node| (node.id, node.kind, node.command)).collect();
        assert_eq!(font, [
            ("h-1".to_owned(), NodeKind::Toggle, Some("grid.bold".to_owned())),
            ("h-2".to_owned(), NodeKind::Toggle, Some("grid.italic".to_owned())),
            ("h-3".to_owned(), NodeKind::Toggle, Some("grid.underline".to_owned())),
        ]);
        assert_eq!(crate::nodes::check(&resolved.nodes("home-font"), "nodes", None), Vec::new());

        // A group has no key tip, so the keys pass through it; a compatibility path stays out of the tabs.
        assert_eq!(resolved.control("home-font").unwrap().path, None);
        let legacy = resolved.control("e-s").unwrap();
        assert_eq!((legacy.section.clone(), legacy.path.as_deref()), (Section::Legacy, Some("E S")));
        assert!(tips.contains(&Tip { path: "E S".into(), label: "Paste Special".into(), action: TipAction::CommandGroup("classic.paste-special".into()), args: Value::Null, hidden: false }));
        assert!(tips.iter().any(|tip| tip.path == "E" && tip.hidden));
        assert!(resolved.controls.iter().filter(|control| control.section == Section::Tabs).all(|control| !control.path.as_deref().unwrap_or("").starts_with('E')));
        // One definition, two places.
        let values: Vec<_> = resolved.controls.iter().filter(|control| control.def == "PasteValues").map(|control| control.path.clone().unwrap()).collect();
        assert_eq!(values, ["H V V", "E S V ENTER"]);
        // What is not built says who owes it.
        let seek = tips.iter().find(|tip| tip.path == "A W G").unwrap();
        assert_eq!(seek.action, TipAction::Missing { owner: "dc-s2xup".into() });
        assert_eq!((source("Bold"), source("dna:menu.edit"), source("contoso:Report")), (Source::BuiltIn, Source::Local, Source::Provider("contoso")));
        // The keymap's form is the same list.
        let keymap = excel_key_tips();
        assert_eq!(keymap.len(), tips.len());
        assert!(keymap.iter().zip(&tips).all(|(kept, tip)| kept.path == tip.path && kept.label == tip.label && kept.hidden == tip.hidden));
        assert_eq!(key_tips("jupyter"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_asxai__a_draft_copy_moves_bold_without_changing_the_profile_it_came_from() {
        let profile = RibbonProfile::excel();
        let before = profile.resolve();
        let mut draft = profile.clone();
        draft.move_place("h-1", "home-alignment", 0).unwrap();
        let moved = draft.resolve();
        let bold = moved.control("h-1").unwrap();
        assert_eq!((bold.parent.as_deref(), bold.order, bold.path.as_deref()), (Some("home-alignment"), 0, Some("H 1")));
        assert_eq!(moved.nodes("home-font").len(), 2);
        assert_eq!(moved.nodes("home-alignment")[0].command.as_deref(), Some("grid.bold"));
        assert_eq!(draft.check(None), Vec::new());
        // Into a menu with its own key, Bold's keys change in the draft alone.
        draft.move_place("h-1", "h-m", 0).unwrap();
        assert_eq!(draft.resolve().control("h-1").unwrap().path.as_deref(), Some("H M 1"));
        assert_eq!(profile.resolve(), before);
        assert_eq!(excel_key_tips().iter().find(|tip| tip.label == "Bold").unwrap().path, "H 1");
        // A refused move changes nothing.
        let kept = draft.clone();
        assert_eq!(draft.move_place("h-m", "h-1", 0).unwrap_err(), "h-1 is h-m or inside it");
        assert_eq!(draft.move_place("nowhere", "h-m", 0).unwrap_err(), "There is no place nowhere");
        assert_eq!(draft.move_place("h-2", "nowhere", 0).unwrap_err(), "There is no place nowhere");
        assert_eq!(draft, kept);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_x7czy__a_copy_of_the_ribbon_is_whole_and_leaves_what_a_provider_owns() {
        let copy = RibbonProfile::excel().snapshot();
        let tabs: Vec<_> = copy.tabs.iter().map(|tab| (tab.label.as_str(), tab.keytip.as_deref())).collect();
        assert_eq!(tabs[..3], [("File", Some("F")), ("Home", Some("H")), ("Insert", Some("N"))]);
        let home = copy.tabs.iter().find(|tab| tab.label == "Home").unwrap();
        let bold = home.items.iter().find(|node| node.command.as_deref() == Some("grid.bold")).unwrap();
        assert_eq!((bold.kind, bold.keytip.as_deref()), (NodeKind::Toggle, Some("1")));
        assert!(home.items.iter().any(|node| node.kind == NodeKind::Separator && node.label == "Font"));
        assert_eq!(key_tip_faults(&copy, "tabs"), Vec::new());
        // The keys of the copy reach what the profile's own reach.
        let own = view_key_tips(&copy);
        for tip in excel_key_tips().iter().filter(|tip| matches!(tip.action, KeyTipAction::Command(_))) {
            assert!(own.iter().any(|copied| copied.path == tip.path && copied.action == tip.action && copied.args == tip.args), "{}", tip.path);
        }

        // A provider's entry stays behind.
        let mut profile = RibbonProfile::excel().clone();
        profile.nodes.insert("contoso:Report".into(), profile.nodes["Bold"].clone());
        fn first_group(places: &mut [Placement]) -> &mut Vec<Placement> { &mut places[0].children[0].children }
        let mut added = first_group(&mut profile.tabs)[0].clone();
        (added.key, added.def, added.children) = ("contoso".into(), "contoso:Report".into(), Vec::new());
        first_group(&mut profile.tabs).push(added);
        assert!(profile.resolve().control("contoso").is_some());
        assert_eq!(profile.snapshot(), copy);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_x7czy__a_view_hears_of_a_new_ribbon_and_of_what_it_would_lose() {
        let copy = RibbonProfile::excel().snapshot();
        assert_eq!(renewal(&copy), None);
        let mut own = copy.clone();
        own.tabs.reverse();
        assert_eq!(renewal(&own), None, "a change of one's own is not a new Excel ribbon");
        // A copy of an older ribbon, as it was taken and with a change.
        let mut older = copy.clone();
        older.tabs.pop();
        older.revision = Some(revision(&older.tabs));
        assert_eq!(renewal(&older), Some(Renewal { ribbon: copy.clone(), edited: false }));
        older.tabs.reverse();
        assert_eq!(renewal(&older), Some(Renewal { ribbon: copy.clone(), edited: true }));
        assert_eq!(renewal(&ViewRibbon { revision: None, ..older.clone() }), None);
        assert_eq!(renewal(&ViewRibbon { profile: "another".into(), ..older }), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_x7czy__key_tips_of_a_view_must_be_keys_and_reach_one_place() {
        let mut own = RibbonProfile::excel().snapshot();
        own.tabs.truncate(2);
        own.tabs[1].keytip = Some("f".into());
        let bold = own.tabs[1].items.iter().position(|node| node.command.as_deref() == Some("grid.bold")).unwrap();
        own.tabs[1].items[bold + 1].keytip = Some("1".into());
        let faults: Vec<_> = key_tip_faults(&own, "tabs").iter().map(ToString::to_string).collect();
        assert_eq!(faults, [
            "tabs[1].keytip · A key tip is one upper-case key, not \"f\"".to_owned(),
            format!("tabs[1].items[{}].keytip · The keys f 1 already reach another place", bold + 1),
        ]);
        // A tab that takes a letter of the old menus has it.
        own.tabs[1].keytip = Some("E".into());
        let tips = view_key_tips(&own);
        assert!(tips.iter().all(|tip| tip.path != "E S V ENTER"));
        assert!(tips.iter().any(|tip| tip.path == "E 3"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_asxai__a_malformed_profile_names_each_fault_and_its_place() {
        let mut profile: RibbonProfile = serde_json::from_value(serde_json::json!({
            "id": "test", "build": "unrecorded", "locale": "en-US", "evidence": "a test",
            "nodes": {
                "TabHome": { "kind": "tab", "label": "Home" },
                "Bold": { "kind": "toggle", "label": "Bold", "command": "grid.bold" },
                "Italic": { "kind": "toggle", "label": "Italic", "command": "grid.italics" },
                "Nothing": { "kind": "button", "label": "Nothing" },
                "Both": { "kind": "button", "label": "Both", "command": "grid.bold", "missing": { "owner": "dc-x", "reason": "soon" } },
                "bad id": { "kind": "button", "label": "", "missing": { "owner": "", "reason": "soon" } },
                "TabRuns": { "kind": "tab", "label": "Runs", "command": "grid.bold" },
                "Args": { "kind": "button", "label": "Args", "command": "grid.bold", "args": { "on": true } }
            },
            "tabs": [
                { "key": "home", "ref": "TabHome", "keytip": "H", "children": [
                    { "key": "bold", "ref": "Bold", "keytip": "1" },
                    { "key": "bold", "ref": "Italic", "keytip": "1" },
                    { "key": "lost", "ref": "Gone", "keytip": "x y" }
                ] }
            ]
        })).unwrap();
        let known = table(&["grid.bold"]);
        let faults: Vec<String> = profile.check(Some(&known)).into_iter().map(|fault| fault.to_string()).collect();
        assert_eq!(faults, [
            "nodes.Args.args · Args · grid.bold: it takes no arguments",
            "nodes.Both.missing · Both both runs a command and is missing",
            "nodes.Italic.command · Italic · command grid.italics is not available",
            "nodes.Nothing.command · Nothing names no command and does not say who owes it",
            "nodes.TabRuns.command · TabRuns is a Tab and runs nothing itself",
            "nodes.bad id · bad id is not an Office idMso or a namespace:name",
            "nodes.bad id.label · bad id needs a label",
            "nodes.bad id.missing · bad id must name an owner and a reason",
            "tabs[0].children[1].key · Invalid or duplicate place bold",
            "tabs[0].children[2].ref · Place lost names the unknown definition Gone",
            "tabs[0].children[2].keytip · Place lost needs an upper-case key tip without spaces",
            "bold.keytip · The keys H 1 already reach another place",
        ]);
        // An unknown field is refused where the document is read.
        profile.tabs.clear();
        assert!(serde_json::from_str::<RibbonProfile>(r#"{"id":"x","build":"b","locale":"l","evidence":"e","nodes":{},"tabs":[],"ribbon":1}"#).is_err());
        // Against the real table, every command the Excel profile names must exist (checked in the shell's tests).
        assert_eq!(profile.check(None).len(), 6);
    }
}
