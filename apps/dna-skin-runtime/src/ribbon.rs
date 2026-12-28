//! An application's command surface as data: the tabs, groups, Quick Access Toolbar, backstage and older
//! menu paths of one Office build and locale, apart from any view.
//!
//! A [`ControlDef`] says what a control is and what it runs. A [`Placement`] puts a definition somewhere, with
//! its key tip, and one definition can be placed many times. [`RibbonProfile::resolve`] turns the profile into
//! one ordered list, and the painted group ([`Resolved::nodes`]), the key tips ([`Resolved::tips`]), search
//! and the Office ID mapping ([`Resolved::command_for`]) all read that list, so they cannot disagree.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

use calc_skin::{ViewRibbon, ViewToolbar};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blocks::Fault;
use crate::commands::{CommandArgs, KeyTip, KeyTipAction, KeyTree};
use crate::nodes::{Choice, CommandNode, NodeKind, NodeLine, Unavailable};

pub mod context;
pub mod customize;
pub mod fit;
pub mod personal;
pub mod settings;
mod inventory;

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
    /// The pictures of built-in controls that show their caption beside it, by `idMso`. They go into `nodes` when the
    /// published list is added.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub images: BTreeMap<String, String>,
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
    /// A menu of pictures or samples.
    Gallery,
    CheckBox,
    /// Text that names what is beside it.
    Label,
    /// A control of Excel's own making, such as the name box.
    Custom,
    /// A numbered Quick Access place: it runs whatever Alt and its digit are bound to.
    QuickAccess,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlDef {
    pub kind: ControlKind,
    /// Its caption. A built-in control needs none here: Excel's own comes from the published list.
    #[serde(default)]
    pub label: String,
    /// The caption Excel gives it is not captured yet. The label is then the identifier, and is not drawn.
    #[serde(default, skip_serializing_if = "is_default")]
    pub uncaptioned: bool,
    /// The control's number, the `ID` of an Office `CommandBarControl`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Its caption stands beside the picture.
    #[serde(default, skip_serializing_if = "is_default")]
    pub captioned: bool,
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
    /// The values a box offers beside what is typed into it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// A split that shows and repeats the entry last chosen from its menu, as Borders does.
    #[serde(default, skip_serializing_if = "is_default")]
    pub remember: bool,
    /// Who owes the control, when nothing runs yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<Unavailable>,
}

/// One place a definition appears. Its parent and order are its position in the profile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// The place, unique in the profile.
    pub key: String,
    #[serde(rename = "ref")]
    pub def: String,
    /// The key or keys, with a space between, that reach it from its parent (`F P`). A place without one is
    /// passed through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keytip: Option<String>,
    /// Its line in the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<NodeLine>,
    /// The definition whose command and state this place has, where the same control does something else here: Banded
    /// Rows on a PivotTable's tab is not that of a table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub does: Option<String>,
    /// A label for this place alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Takes keys but is not shown among the tips.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    /// The small button in its group's corner that opens a dialog.
    #[serde(default, skip_serializing_if = "is_default")]
    pub launcher: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Placement>,
}

impl Placement {
    fn at(key: &str, def: &str) -> Self {
        Self { key: key.to_owned(), def: def.to_owned(), keytip: None, line: None, does: None, label: None, hidden: false, launcher: false, children: Vec::new() }
    }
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
    /// When its tabs show. `None` while no selection brings them up yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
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
    /// The key or keys from its parent.
    pub keytip: Option<String>,
    /// The keys from Alt to this place, or `None` when it has no key tip.
    pub path: Option<String>,
    pub line: Option<NodeLine>,
    pub hidden: bool,
    pub launcher: bool,
    pub uncaptioned: bool,
    pub command: Option<String>,
    pub args: Value,
    pub state: Option<String>,
    pub visible_when: Option<String>,
    pub image: Option<String>,
    pub captioned: bool,
    pub choices: Vec<Choice>,
    pub remember: bool,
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
    /// Puts the caret in the box at this place.
    Box(String),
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

/// A place of the ribbon that runs a command, as a search lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    pub label: String,
    /// The captions of what holds it, from its tab: `Data > Outline > Group`.
    pub location: String,
    pub command: String,
    pub args: Value,
}

/// The profile as one ordered list, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub controls: Vec<Control>,
}

/// The place of the Developer tab.
const DEVELOPER: &str = "l";

static DEVELOPER_SHOWN: OnceLock<()> = OnceLock::new();

/// The profiles given to [`RibbonProfile::install`], by name, each with its resolved list.
fn installed() -> &'static Mutex<BTreeMap<String, (&'static RibbonProfile, &'static Resolved)>> {
    static INSTALLED: OnceLock<Mutex<BTreeMap<String, (&'static RibbonProfile, &'static Resolved)>>> = OnceLock::new();
    INSTALLED.get_or_init(Mutex::default)
}

impl RibbonProfile {
    /// The built-in Excel profile for Windows, en-US.
    pub fn excel() -> &'static Self {
        static PROFILE: OnceLock<RibbonProfile> = OnceLock::new();
        PROFILE.get_or_init(|| Self::built_in(DEVELOPER_SHOWN.get().is_some()))
    }

    fn built_in(developer: bool) -> Self {
        let mut profile: Self = serde_json::from_slice(include_bytes!("../data/excel-365-win-en-us.ribbon.json"))
            .expect("the built-in Excel profile parses");
        inventory::complete(&mut profile);
        if developer && let Some(tab) = profile.tabs.iter_mut().find(|tab| tab.key == DEVELOPER) {
            tab.hidden = false;
        }
        profile
    }

    /// The Developer tab shows from the start in this program, as in the desktop app. Elsewhere it shows for the person
    /// who ticks it. Said once, before anything reads the ribbon.
    pub fn show_developer() {
        DEVELOPER_SHOWN.get_or_init(|| ());
    }

    /// The resolved list of a registered profile, made once for each.
    pub fn resolved(id: &str) -> Option<&'static Resolved> {
        static RESOLVED: OnceLock<Resolved> = OnceLock::new();
        if id == Self::excel().id {
            return Some(RESOLVED.get_or_init(|| Self::excel().resolve()));
        }
        installed().lock().ok()?.get(id).map(|(_, resolved)| *resolved)
    }

    /// The built-in profile's controls.
    pub fn excel_resolved() -> &'static Resolved {
        Self::resolved(&Self::excel().id).expect("the built-in profile")
    }

    /// A registered profile by its keymap profile name: the built-in one, or one given to [`Self::install`].
    pub fn named(id: &str) -> Option<&'static Self> {
        if id == Self::excel().id {
            return Some(Self::excel());
        }
        installed().lock().ok()?.get(id).map(|(profile, _)| *profile)
    }

    /// Registers another profile, for another Excel build or language or a changed copy of one, under its
    /// own name. It must be whole (what [`Self::check`] asks), and its name must not be the built-in
    /// profile's. A name is given once for the life of the program: installing the same profile again
    /// answers with the one that is there, and another profile under that name is refused, because views
    /// and key tips already hold the first.
    pub fn install(profile: Self) -> Result<&'static Self, Vec<Fault>> {
        let refuse = |reason: String| vec![Fault { path: "id".to_owned(), reason }];
        if profile.id == Self::excel().id {
            return Err(refuse(format!("{} is the built-in profile; a changed copy needs a name of its own", profile.id)));
        }
        let faults = profile.check(None);
        if !faults.is_empty() {
            return Err(faults);
        }
        let mut installed = installed().lock().map_err(|_| refuse("the list of profiles is not usable".to_owned()))?;
        if let Some((held, _)) = installed.get(&profile.id) {
            return if **held == profile { Ok(held) } else { Err(refuse(format!("another profile is installed as {}", profile.id))) };
        }
        // Kept for the life of the program, as the built-in one is: one per name.
        let resolved: &'static Resolved = Box::leak(Box::new(profile.resolve()));
        let profile: &'static Self = Box::leak(Box::new(profile));
        installed.insert(profile.id.clone(), (profile, resolved));
        Ok(profile)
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
            let container = matches!(def.kind, ControlKind::Tab | ControlKind::Group | ControlKind::Menu | ControlKind::Label);
            match (&def.command, &def.missing) {
                (Some(_), Some(_)) => fault(".missing", format!("{id} both runs a command and is missing")),
                (None, None) if !container && def.kind != ControlKind::QuickAccess => {
                    fault(".command", format!("{id} names no command and does not say who owes it"))
                }
                (Some(_), _) | (_, Some(_)) if matches!(def.kind, ControlKind::Tab | ControlKind::Group | ControlKind::Label | ControlKind::QuickAccess) => {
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
        let resolved = self.resolve();
        let mut paths = BTreeMap::new();
        for control in &resolved.controls {
            // Tabs of different selections are never there together.
            if let (Some(path), false) = (&control.path, matches!(control.section, Section::Contextual(_)))
                && paths.insert(path.as_str(), control).is_some()
            {
                faults.push(Fault { path: format!("{}.keytip", control.key), reason: format!("The keys {path} already reach another place") });
            }
        }
        // Nor can one place's keys run out in the middle of another's: only what is inside a place continues it.
        for control in resolved.controls.iter().filter(|control| !matches!(control.section, Section::Contextual(_))) {
            let mut inside = control.parent.as_deref();
            let mut above = BTreeSet::new();
            while let Some(parent) = inside.and_then(|key| resolved.control(key)) {
                above.insert(parent.key.as_str());
                inside = parent.parent.as_deref();
            }
            let mut keys = control.path.as_deref().unwrap_or("");
            while let Some((before, _)) = keys.rsplit_once(' ') {
                if let Some(other) = paths.get(before)
                    && !above.contains(other.key.as_str())
                {
                    faults.push(Fault {
                        path: format!("{}.keytip", control.key),
                        reason: format!("The keys {before} already reach {}, before {}", other.key, control.path.as_deref().unwrap_or("")),
                    });
                }
                keys = before;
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
                    let leaf = matches!(def.kind, ControlKind::Button | ControlKind::Toggle | ControlKind::CheckBox | ControlKind::Combo | ControlKind::QuickAccess);
                    if leaf && !place.children.is_empty() && def.command.is_none() {
                        faults.push(Fault { path: format!("{path}.children"), reason: format!("Place {} cannot hold other places", place.key) });
                    }
                }
            }
            if let Some(does) = place.does.as_ref().filter(|does| !self.nodes.contains_key(*does)) {
                faults.push(Fault { path: format!("{path}.does"), reason: format!("Place {} names the unknown definition {does}", place.key) });
            }
            if place.keytip.as_ref().is_some_and(|tip| tip.split(' ').any(str::is_empty) || tip != &tip.to_uppercase()) {
                faults.push(Fault { path: format!("{path}.keytip"), reason: format!("Place {} needs an upper-case key tip with one space between keys", place.key) });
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
            let does = place.does.as_ref().and_then(|does| self.nodes.get(does)).unwrap_or(def);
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
                keytip: place.keytip.clone(),
                path: path.clone(),
                line: if place.launcher { Some(NodeLine::Corner) } else { place.line },
                hidden: place.hidden,
                launcher: place.launcher,
                uncaptioned: def.uncaptioned && place.label.is_none(),
                command: does.command.clone(),
                args: does.args.clone(),
                state: does.state.clone(),
                visible_when: def.visible_when.clone(),
                image: def.image.clone(),
                captioned: def.captioned,
                choices: def.choices.clone(),
                remember: def.remember,
                missing: does.missing.clone(),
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

    /// [`Self::command_for`] and the arguments its control gives it.
    pub fn invocation(&self, id_mso: &str) -> Option<(&str, &Value)> {
        self.command_for(id_mso).map(|command| (command, &self.nodes[id_mso].args))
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
    /// provider can run it, and so do the numbered Quick Access places, which are a person's own, and a tab
    /// whose caption is not captured.
    pub fn snapshot(&self) -> ViewRibbon {
        let resolved = self.resolve();
        let tabs: Vec<ViewToolbar> = resolved.controls.iter()
            .filter(|control| control.parent.is_none() && !control.hidden && !control.uncaptioned && matches!(control.section, Section::Backstage | Section::Tabs))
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
            // No selection brings up a contextual tab yet.
            .filter(|control| !matches!(control.section, Section::Contextual(_)))
            .filter_map(|control| {
                let path = control.path.clone()?;
                let action = match (&control.command, &control.missing, control.kind) {
                    (_, _, ControlKind::QuickAccess) => TipAction::QuickAccess,
                    // The keys of a split open what it holds; only a press runs its own command, if it has one.
                    (_, _, ControlKind::Split) if control.has_children && self.unbuilt(&control.key).is_none() => TipAction::Group,
                    (_, Some(missing), _) => TipAction::Missing { owner: missing.owner.clone() },
                    (Some(_), _, ControlKind::Combo) => TipAction::Box(control.key.clone()),
                    (Some(command), _, _) if control.has_children => TipAction::CommandGroup(command.clone()),
                    (Some(command), _, _) => TipAction::Command(command.clone()),
                    (None, None, _) => TipAction::Group,
                };
                Some(Tip { path, label: control.label.clone(), action, args: control.args.clone(), hidden: control.hidden })
            })
            .collect()
    }

    /// The places of the tabs that a press runs, contextual tabs last. A command with a place on two tabs is there
    /// twice.
    pub fn leaves(&self) -> Vec<Leaf> {
        let mut leaves = Vec::new();
        for control in &self.controls {
            let on_tab = matches!(control.section, Section::Tabs | Section::Contextual(_));
            let Some(command) = control.command.as_ref().filter(|_| on_tab && control.kind != ControlKind::Combo) else { continue };
            let holders = self.holders(control);
            if !control.hidden && !control.uncaptioned && holders.iter().all(|holder| !holder.hidden) {
                leaves.push(Leaf { label: control.label.clone(), location: captions(&holders), command: command.clone(), args: control.args.clone() });
            }
        }
        leaves
    }

    /// What holds a place, its tab first.
    fn holders(&self, control: &Control) -> Vec<&Control> {
        let mut holders = Vec::new();
        let mut parent = control.parent.as_deref();
        while let Some(holder) = parent.and_then(|parent| self.control(parent)) {
            parent = holder.parent.as_deref();
            holders.push(holder);
        }
        holders.reverse();
        holders
    }

    /// The name of a place that shows and that nothing runs yet, neither itself nor what it opens, with the captions of
    /// what holds it: `Insert > Charts > PivotChart`.
    pub fn unbuilt(&self, place: &str) -> Option<String> {
        let control = self.control(place).filter(|control| control.missing.is_some() && !control.hidden)?;
        let opens = self.controls.iter().any(|inside| inside.parent.as_deref() == Some(place) && !inside.hidden);
        (!opens).then(|| {
            let mut path = self.holders(control);
            path.push(control);
            captions(&path)
        })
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
                if control.hidden {
                    continue;
                }
                let held = self.nodes(&control.key);
                if !held.is_empty() {
                    items.push(if control.uncaptioned {
                        CommandNode::separator(&format!("{}-line", control.key))
                    } else {
                        CommandNode::of(&control.key, NodeKind::Separator, &control.label)
                    });
                    items.extend(held);
                    in_group = true;
                }
                continue;
            }
            let held = self.drawn(control);
            if !held.is_empty() && std::mem::take(&mut in_group) {
                items.push(CommandNode::separator(&format!("{}-line", control.key)));
            }
            items.extend(held);
        }
        items
    }

    /// The places inside `parent` as command nodes, for a menu bar or toolbar to draw. A node's identifier is
    /// its place, so two places of one definition stay apart. A control whose caption is not captured is left
    /// out, and what a menu of that kind holds is drawn in its place.
    pub fn nodes(&self, parent: &str) -> Vec<CommandNode> {
        // A label heads the controls under it in its column, which carry its name in theirs.
        let mut heading: Option<&str> = None;
        let places: Vec<_> = self
            .controls
            .iter()
            .filter(|control| control.parent.as_deref() == Some(parent))
            .map(|control| {
                let under = matches!(control.line, Some(NodeLine::SecondOfThree | NodeLine::ThirdOfThree));
                if control.kind == ControlKind::Label {
                    heading = Some(&control.label);
                } else if !under {
                    heading = None;
                }
                let mut nodes = self.drawn(control);
                if let (true, Some(heading), [node]) = (under, heading, nodes.as_mut_slice()) {
                    node.label = format!("{heading}: {}", node.label);
                }
                (control, nodes)
            })
            .collect();
        // A command that a menu without a caption passes up may have a place of its own here already.
        let own: Vec<_> = places.iter().filter(|(control, _)| !control.uncaptioned).filter_map(|(control, _)| control.command.clone()).collect();
        let shown = |control: &Control, node: &CommandNode| !control.uncaptioned || node.command.as_ref().is_none_or(|command| !own.contains(command));
        places.into_iter().flat_map(|(control, nodes)| nodes.into_iter().filter(|node| shown(control, node)).collect::<Vec<_>>()).collect()
    }

    /// What is drawn for one place: nothing for a place that is hidden or that a provider other than the person
    /// owns, and what it holds for one whose caption is not captured.
    fn drawn(&self, control: &Control) -> Vec<CommandNode> {
        if control.hidden || matches!(control.kind, ControlKind::QuickAccess)
            || matches!(source(&control.def), Source::Provider(provider) if provider != settings::PERSON)
        {
            return Vec::new();
        }
        if control.kind == ControlKind::Label {
            // In a menu it is the heading of the entries after it.
            let in_menu = control.parent.as_ref().and_then(|parent| self.controls.iter().find(|holder| holder.key == *parent))
                .is_some_and(|holder| matches!(holder.kind, ControlKind::Menu | ControlKind::Gallery | ControlKind::Split));
            return if in_menu { vec![CommandNode::of(&control.key, NodeKind::Separator, &control.label)] } else { Vec::new() };
        }
        let mut children = self.nodes(&control.key);
        if control.uncaptioned {
            // Its keys, when it has any, still come first.
            if let Some(before) = &control.keytip {
                for tip in children.iter_mut().filter_map(|node| node.keytip.as_mut()) {
                    *tip = format!("{before} {tip}");
                }
            }
            return children;
        }
        let kind = match control.kind {
            ControlKind::Toggle | ControlKind::CheckBox => NodeKind::Toggle,
            ControlKind::Split if control.command.is_some() && !children.is_empty() => NodeKind::Split,
            ControlKind::Split if children.is_empty() => NodeKind::Button,
            ControlKind::Combo => NodeKind::Combo,
            ControlKind::Button | ControlKind::Gallery | ControlKind::Custom if children.is_empty() => NodeKind::Button,
            _ if children.is_empty() => return Vec::new(),
            _ => NodeKind::Menu,
        };
        let mut node = CommandNode::of(&control.key, kind, &control.label);
        node.icon = control.image.clone();
        node.captioned = control.captioned;
        if control.kind == ControlKind::CheckBox && control.line.is_some() && node.icon.is_none() {
            node.icon = Some("check-box".into());
            node.captioned = true;
        }
        node.keytip = control.keytip.clone();
        if kind != NodeKind::Menu {
            node.command = control.command.clone();
            node.args = control.args.clone();
            node.unavailable = control.missing.clone();
        }
        if kind == NodeKind::Combo {
            node.choices = control.choices.clone();
        }
        node.line = control.line;
        node.remember = control.remember && kind == NodeKind::Split;
        if matches!(kind, NodeKind::Menu | NodeKind::Split) {
            node.children = children;
        }
        vec![node]
    }
}

fn captions(places: &[&Control]) -> String {
    let named = places.iter().filter(|place| !place.uncaptioned && !place.label.is_empty());
    named.map(|place| place.label.as_str()).collect::<Vec<_>>().join(" > ")
}

/// What these tabs are, in short: other tabs have another name. The Developer tab is left out, because a view goes from
/// the desktop app, which has it from the start, to a browser, which has not, and that is no other ribbon.
fn revision(tabs: &[ViewToolbar]) -> String {
    let tabs: Vec<_> = tabs.iter().filter(|tab| tab.id != DEVELOPER).collect();
    let text = serde_json::to_string(&tabs).expect("plain data");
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
        let reason = if tip.split(' ').any(str::is_empty) || tip != tip.to_uppercase() {
            format!("A key tip is an upper-case key, or several with one space between, not {tip:?}")
        } else if node.is_some_and(|node| matches!(node.kind, NodeKind::Separator | NodeKind::List)) {
            "Only a tab, a menu, a button and a box have a key tip".into()
        } else if !paths.insert(path.clone()) {
            format!("The keys {path} already reach another place")
        } else {
            continue;
        };
        faults.push(Fault { path: format!("{root}{at}.keytip"), reason });
    }
    faults
}

/// The key tips of a view's own ribbon. The older menu paths and the title bar's tips of the profile it was
/// copied from go on working, except where a tab of the view has their first key.
pub fn view_key_tips(ribbon: &ViewRibbon) -> Arc<KeyTree> {
    let mut tips: Vec<Tip> = reached(&ribbon.tabs).into_iter().map(|Reached { path, tab, node, .. }| {
        let label = tab.map(|tab| &tab.label).or_else(|| node.map(|node| &node.label)).cloned().unwrap_or_default();
        let action = match node {
            Some(node) if node.kind == NodeKind::Split && !node.children.is_empty() => TipAction::Group,
            Some(CommandNode { unavailable: Some(missing), .. }) => TipAction::Missing { owner: missing.owner.clone() },
            Some(node) if node.kind == NodeKind::Combo => TipAction::Box(node.id.clone()),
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
    Arc::new(key_tree(tips))
}

/// Key tips as the keymap uses them. Made again from the list whenever the list changes.
fn key_tree(tips: Vec<Tip>) -> KeyTree {
    KeyTree::new(tips.into_iter().map(|tip| KeyTip {
        path: tip.path,
        label: tip.label,
        action: match tip.action {
            TipAction::Group => KeyTipAction::Group,
            TipAction::Command(id) => KeyTipAction::Command(id),
            TipAction::CommandGroup(id) => KeyTipAction::CommandGroup(id),
            TipAction::QuickAccess => KeyTipAction::QuickAccess,
            TipAction::Box(place) => KeyTipAction::Box(place),
            TipAction::Missing { owner } => KeyTipAction::NotModelled { owner },
        },
        args: tip.args,
        hidden: tip.hidden,
    }))
}

/// The key tips of a registered profile, by its keymap profile name.
pub fn key_tips(profile: &str) -> Option<Arc<KeyTree>> {
    key_tips_with(profile, Vec::new())
}

/// [`key_tips`], with `more` that stand on the ribbon beside the profile's own.
pub fn key_tips_with(profile: &str, more: Vec<Tip>) -> Option<Arc<KeyTree>> {
    RibbonProfile::resolved(profile).map(|resolved| Arc::new(key_tree(resolved.tips().into_iter().chain(more).collect())))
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
        assert_eq!(tips.len(), 493);

        // Bold is bound once, in its definition; the tip, the painted node and the Office ID all come from it.
        let bold = resolved.control("h-1").unwrap();
        assert_eq!((bold.def.as_str(), bold.command.as_deref(), bold.path.as_deref()), ("Bold", Some("grid.bold"), Some("H 1")));
        assert_eq!((bold.parent.as_deref(), bold.state.as_deref()), (Some("home-font"), Some("bold")));
        assert!(tips.contains(&Tip { path: "H 1".into(), label: "Bold".into(), action: TipAction::Command("grid.bold".into()), args: Value::Null, hidden: false }));
        assert_eq!(profile.command_for("Bold"), Some("grid.bold"));
        assert_eq!(profile.command_for("bold"), None, "an idMso is case-sensitive");
        assert_eq!(profile.command_for("dna:grid.flash-fill"), None, "a local identifier is not an Office one");
        assert_eq!(profile.command_for("PasteValues"), Some("classic.paste-values"));
        assert_eq!(profile.office_ids().get("grid.bold"), Some(&vec!["Bold".to_owned()]));
        assert_eq!(profile.office_ids().len(), 381);
        let font: Vec<_> = resolved.nodes("home-font").into_iter().map(|node| (node.id, node.kind, node.command)).collect();
        assert_eq!(font, [
            ("TabHome.GroupFont.Font".to_owned(), NodeKind::Combo, Some("grid.font-name".to_owned())),
            ("TabHome.GroupFont.FontSize".to_owned(), NodeKind::Combo, Some("grid.font-size".to_owned())),
            ("TabHome.GroupFont.FontSizeIncrease".to_owned(), NodeKind::Button, Some("grid.increase-font-size".to_owned())),
            ("TabHome.GroupFont.FontSizeDecrease".to_owned(), NodeKind::Button, Some("grid.decrease-font-size".to_owned())),
            ("h-1".to_owned(), NodeKind::Toggle, Some("grid.bold".to_owned())),
            ("h-2".to_owned(), NodeKind::Toggle, Some("grid.italic".to_owned())),
            ("TabHome.GroupFont.UnderlineGallery".to_owned(), NodeKind::Split, Some("grid.underline".to_owned())),
            ("h-b".to_owned(), NodeKind::Split, Some("grid.bottom-border".to_owned())),
            ("TabHome.GroupFont.CellFillColorPicker".to_owned(), NodeKind::Split, Some("grid.fill-color".to_owned())),
            ("TabHome.GroupFont.FontColorPicker".to_owned(), NodeKind::Split, Some("grid.font-color".to_owned())),
            ("h-f-n".to_owned(), NodeKind::Button, Some("classic.format-cells-font".to_owned())),
        ]);
        assert_eq!(crate::nodes::check(&resolved.nodes("home-font"), "nodes", None), Vec::new());

        // "View" under the label Gridlines says of what.
        let options: Vec<_> = resolved.nodes("TabPageLayoutExcel.GroupPageLayoutSheetOptions").into_iter().map(|node| node.label).collect();
        assert_eq!(options, ["Gridlines: View", "Gridlines: Print", "Headings: View", "Headings: Print", "Sheet Options"]);
        // They are check boxes, as in Excel, and so are those of View > Show.
        for group in ["TabPageLayoutExcel.GroupPageLayoutSheetOptions", "w-v"] {
            let boxes = resolved.nodes(group).into_iter().filter(|node| node.icon.as_deref() == Some("check-box")).count();
            assert!(boxes >= 4, "{group}: {boxes}");
        }

        // A group has no key tip, so the keys pass through it; a compatibility path stays out of the tabs.
        assert_eq!(resolved.control("home-font").unwrap().path, None);
        let legacy = resolved.control("e-s").unwrap();
        assert_eq!((legacy.section.clone(), legacy.path.as_deref()), (Section::Legacy, Some("E S")));
        assert!(tips.contains(&Tip { path: "E S".into(), label: "Paste Special...".into(), action: TipAction::CommandGroup("classic.paste-special".into()), args: Value::Null, hidden: false }));
        assert!(tips.iter().any(|tip| tip.path == "E" && tip.hidden));
        assert!(resolved.controls.iter().filter(|control| control.section == Section::Tabs).all(|control| !control.path.as_deref().unwrap_or("").starts_with('E')));
        // One definition, two places.
        let values: Vec<_> = resolved.controls.iter().filter(|control| control.def == "PasteValues").map(|control| control.path.clone().unwrap()).collect();
        assert_eq!(values, ["H V V", "E S V ENTER"]);
        // What is not built says who owes it.
        let justify = tips.iter().find(|tip| tip.path == "H F I J").unwrap();
        assert_eq!(justify.action, TipAction::Missing { owner: "dc-s2xup".into() });
        // A split with no command of its own still opens.
        assert!(tips.iter().any(|tip| tip.path == "M K" && tip.label.starts_with("Error Checking") && tip.action == TipAction::Group));
        assert_eq!((source("Bold"), source("dna:menu.edit"), source("contoso:Report")), (Source::BuiltIn, Source::Local, Source::Provider("contoso")));
        // The keymap's form is the same list.
        let tree = key_tips("excel-365-win-en-us").unwrap();
        assert_eq!(tree.tips().len(), tips.len());
        assert!(tree.tips().iter().zip(&tips).all(|(kept, tip)| kept.path == tip.path && kept.label == tip.label && kept.hidden == tip.hidden));
        assert_eq!(key_tips("jupyter"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_1vsn6_4__a_second_profile_is_installed_beside_the_built_in_one_and_each_keeps_its_own_list() {
        let excel = RibbonProfile::excel();
        let before = excel.resolve();
        // A changed copy for another language: Bold has another caption and stands in Alignment.
        let mut second = excel.clone();
        second.id = "test-excel-de-de".to_owned();
        second.locale = "de-DE".to_owned();
        second.nodes.get_mut("Bold").unwrap().label = "Fett".to_owned();
        second.move_place("h-1", "home-alignment", 0).unwrap();
        assert_eq!(RibbonProfile::named(&second.id), None);
        assert_eq!(key_tips(&second.id), None);

        let installed = RibbonProfile::install(second.clone()).unwrap();
        assert_eq!((installed.locale.as_str(), installed), ("de-DE", &second));
        assert!(std::ptr::eq(RibbonProfile::named(&second.id).unwrap(), installed));
        let bold = RibbonProfile::resolved(&second.id).unwrap().control("h-1").unwrap();
        assert_eq!((bold.label.as_str(), bold.parent.as_deref(), bold.path.as_deref()), ("Fett", Some("home-alignment"), Some("H 1")));
        let tips = key_tips(&second.id).unwrap();
        assert_eq!(tips.tips().iter().find(|tip| tip.path == "H 1").unwrap().label, "Fett");
        assert_eq!(installed.snapshot().profile, second.id);

        // The built-in profile is what it was, by every way of asking.
        assert_eq!(excel.resolve(), before);
        assert_eq!(RibbonProfile::resolved(&excel.id).unwrap(), &before);
        let bold = RibbonProfile::resolved(&excel.id).unwrap().control("h-1").unwrap();
        assert_eq!((bold.label.as_str(), bold.parent.as_deref()), ("Bold", Some("home-font")));
        assert_eq!(key_tips(&excel.id).unwrap().tips().iter().find(|tip| tip.path == "H 1").unwrap().label, "Bold");

        // The same profile again is the one that is there; another under its name is refused.
        assert!(std::ptr::eq(RibbonProfile::install(second.clone()).unwrap(), installed));
        let mut other = second.clone();
        other.locale = "de-AT".to_owned();
        let refused: Vec<_> = RibbonProfile::install(other).unwrap_err().iter().map(ToString::to_string).collect();
        assert_eq!(refused, ["id · another profile is installed as test-excel-de-de"]);
        assert_eq!(RibbonProfile::named(&second.id).unwrap().locale, "de-DE");
        // The built-in name is not given away.
        let refused: Vec<_> = RibbonProfile::install(excel.clone()).unwrap_err().iter().map(ToString::to_string).collect();
        assert_eq!(refused, ["id · excel-365-win-en-us is the built-in profile; a changed copy needs a name of its own"]);
        // A profile with a fault is not installed, and says the fault.
        let mut broken = second.clone();
        broken.id = "test-excel-broken".to_owned();
        let home = broken.tabs[0].children.iter_mut().find(|group| group.key == "home-font").unwrap();
        home.children.iter_mut().find(|place| place.key == "h-2").unwrap().keytip = Some("F".into());
        let refused: Vec<_> = RibbonProfile::install(broken).unwrap_err().iter().map(ToString::to_string).collect();
        assert!(refused.iter().any(|fault| fault.contains("The keys H F already reach h-2")), "{refused:?}");
        assert_eq!(RibbonProfile::named("test-excel-broken"), None);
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
        assert_eq!(moved.nodes("home-font").len() + 1, before.nodes("home-font").len());
        assert_eq!(moved.nodes("home-alignment")[0].command.as_deref(), Some("grid.bold"));
        assert_eq!(draft.check(None), Vec::new());
        // Into a menu with its own key, Bold's keys change in the draft alone.
        draft.move_place("h-1", "h-m", 0).unwrap();
        assert_eq!(draft.resolve().control("h-1").unwrap().path.as_deref(), Some("H M 1"));
        assert_eq!(profile.resolve(), before);
        assert_eq!(key_tips(&profile.id).unwrap().tips().iter().find(|tip| tip.label == "Bold").unwrap().path, "H 1");
        // A refused move changes nothing.
        let kept = draft.clone();
        assert_eq!(draft.move_place("h-m", "h-1", 0).unwrap_err(), "h-1 is h-m or inside it");
        assert_eq!(draft.move_place("nowhere", "h-m", 0).unwrap_err(), "There is no place nowhere");
        assert_eq!(draft.move_place("h-2", "nowhere", 0).unwrap_err(), "There is no place nowhere");
        assert_eq!(draft, kept);
    }

    /// The published list's own shape, counted from the data file: every named control has its place once under
    /// each parent, in the list's order.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__every_published_control_is_placed_in_order_and_says_what_is_missing() {
        let profile = RibbonProfile::excel();
        let resolved = RibbonProfile::resolved(&profile.id).unwrap();
        let mut published: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut open: Vec<&str> = Vec::new();
        for line in include_str!("../data/excel-365.controls.tsv").lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = line.split('\t').collect();
            open.truncate(fields[1].parse().unwrap());
            open.push(fields[2]);
            if fields[2] != "-" {
                let path = open.iter().filter(|id| **id != "-").copied().collect::<Vec<_>>().join("/");
                let paths = published.entry(fields[0]).or_default();
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        let placed = |keep: &dyn Fn(&Section) -> bool| {
            let mut open: Vec<&str> = Vec::new();
            let mut paths = Vec::new();
            for control in resolved.controls.iter().filter(|control| keep(&control.section)) {
                open.truncate(control.depth);
                open.push(&control.def);
                paths.push(open.join("/"));
            }
            paths
        };
        let tabs = placed(&|section| *section == Section::Tabs);
        let ours = |path: &String| !published["tabs"].contains(path);
        assert_eq!(tabs.iter().filter(|path| !ours(path)).cloned().collect::<Vec<_>>(), published["tabs"]);
        // What the profile adds to the tabs: the choices of galleries, which the list does not open, and ours. Each
        // color menu holds its default and the ten standard colors.
        // Icon Sets lists the 17 standard sets, Size ten papers, Data Bars twelve bars under two headings and Color
        // Scales twelve scales. Insert > Charts lists 28 charts. Line Color adds eleven colors and Line Style the fourteen choices of a line.
        // Each menu of functions has one entry, in whose place its functions stand.
        let colors = |path: &&str| ["dna:fill-color.", "dna:font-color.", "dna:border-color.", "dna:border-line.", "dna:functions.", "dna:tab-color.", "dna:icon-set.", "dna:paper.", "dna:data-bar.", "dna:color-scale.", "dna:chart."].iter().any(|list| path.starts_with(list));
        let (palette, added): (Vec<_>, Vec<_>) =
            tabs.iter().filter(|path| ours(path)).map(|path| path.rsplit('/').next().unwrap()).partition(colors);
        assert_eq!(palette.len(), 33 + 17 + 10 + 14 + 12 + 11 + 14 + 13 + 28);
        assert_eq!(added, [
            "PasteValues", "PasteFormulas", "PasteTranspose", "PasteValuesAndNumberFormatting", "PasteFormulasAndNumberFormatting",
            "PasteFormatting", "PasteNoBorders", "PasteLink", "dna:table-style.default", "dna:cell-style.normal", "dna:shapes.all", "dna:margins.normal", "dna:margins.wide", "dna:margins.narrow",
            "dna:page.portrait", "dna:page.landscape", "dna:arrange.rotate-right", "dna:arrange.rotate-left", "dna:arrange.flip-vertical",
            "dna:arrange.flip-horizontal", "dna:use-name", "dna:circular-reference", "FreezePanes", "FreezeTopRow", "FreezeFirstColumn", "dna:switch-window", "dna:workshop",
        ]);
        // A tab set is a section, so its tabs begin the path here.
        let sets: Vec<_> = published["contextual"].iter().filter_map(|path| path.split_once('/').map(|(_, path)| path.to_owned())).collect();
        let (own, theirs): (Vec<_>, Vec<_>) =
            placed(&|section| matches!(section, Section::Contextual(_))).into_iter().partition(|path| path.contains("/dna:"));
        assert_eq!(theirs, sets);
        // The table styles stand in the place of the first; then the place of the sparkline styles, seven menus of ten colors, nine weights, and the three
        // headings of the Axis menu.
        let (tables, own): (Vec<_>, Vec<_>) = own.into_iter().partition(|path| path.starts_with("TabTableToolsDesignExcel/"));
        assert_eq!(tables, ["TabTableToolsDesignExcel/GroupTableStylesExcel/TableStylesGalleryExcel/dna:table-style.default"]);
        // The entries of Add Chart Element: two axes, three for axis titles, three for the chart's title, eleven for
        // labels, four for error bars, four gridlines, five for the legend, three for lines, five for trendlines and two for
        // up/down bars.
        let (elements, own): (Vec<_>, Vec<_>) =
            own.into_iter().partition(|path| path.starts_with("TabChartToolsDesignNew/GroupChartLayouts/AddChartElementMenu/"));
        assert_eq!(elements.len(), 2 + 3 + 3 + 11 + 3 + 4 + 4 + 5 + 3 + 5 + 2);
        // The chart styles and the palettes stand in the places of the first. On the Format tab of a chart the fill and the
        // outline have the choices of a picture's outline, and Shadow has none and nine places.
        let (looks, own): (Vec<_>, Vec<_>) = own.into_iter().partition(|path| path.starts_with("TabChartToolsDesignNew/GroupChartStyles/") || path.contains("/ChartLayoutGallery/"));
        assert_eq!(looks.len(), 3, "{looks:?}");
        let (parts, own): (Vec<_>, Vec<_>) = own.into_iter().partition(|path| path.starts_with("TabChartToolsFormatNew/"));
        assert_eq!(parts.len(), 11 + 11 + 9 + 8 + 10);
        // Shape Format: the menu of shapes, ten colors and none for the fill and for the outline, nine weights, eight
        // dashes, four kinds of arrows, ten shadows and four turns. Picture Format has the outline without arrows, and the turns.
        let (shapes, own): (Vec<_>, Vec<_>) = own.into_iter().partition(|path| path.starts_with("TabDrawingToolsFormat/"));
        assert_eq!(shapes.len(), 1 + 11 + 11 + 9 + 8 + 4 + 10 + 4);
        let (pictures, own): (Vec<_>, Vec<_>) = own.into_iter().partition(|path| path.starts_with("TabPictureToolsFormat/"));
        assert_eq!(pictures.len(), 11 + 9 + 8 + 4);
        // The PivotTable styles stand in the place of the first.
        let (pivots, own): (Vec<_>, Vec<_>) = own.into_iter().partition(|path| path.starts_with("TabPivotTableToolsDesign/GroupPivotTableStyles/"));
        assert_eq!(pivots, ["TabPivotTableToolsDesign/GroupPivotTableStyles/PivotTableStylesGallery/dna:pivot-style.default"]);
        assert!(own.iter().all(|path| path.starts_with("TabSparklineDesign/")), "{own:?}");
        assert_eq!(own.len(), 1 + 7 * 10 + 9 + 3);
        // Check boxes on a contextual tab stand three high.
        let options: Vec<_> = resolved.nodes("TabSetTableToolsExcel.TabTableToolsDesignExcel.GroupTableStyleOptions").into_iter().filter_map(|node| node.line).collect();
        let column = [NodeLine::FirstOfThree, NodeLine::SecondOfThree, NodeLine::ThirdOfThree];
        assert_eq!(options, [column.as_slice(), &column, &column[..1]].concat());

        // Nothing is silent: a control runs a command, holds others or names an owner, and one whose caption was
        // not captured says so and is not drawn.
        let mut open = 0;
        for control in &resolved.controls {
            let passive = matches!(control.kind, ControlKind::Tab | ControlKind::Group | ControlKind::Menu | ControlKind::Label | ControlKind::QuickAccess);
            assert!(passive || control.command.is_some() != control.missing.is_some(), "{}", control.key);
            assert_eq!(control.uncaptioned, control.label == control.def && profile.nodes[&control.def].uncaptioned, "{}", control.key);
            open += usize::from(control.missing.is_some());
        }
        assert!(open > 2000, "{open}");
        fn drawn(nodes: &[CommandNode], found: &mut Vec<String>) {
            for node in nodes {
                found.push(node.id.clone());
                drawn(&node.children, found);
            }
        }
        let mut found = Vec::new();
        for control in resolved.controls.iter().filter(|control| control.kind == ControlKind::Group) {
            drawn(&resolved.nodes(&control.key), &mut found);
        }
        assert!(found.iter().all(|key| !resolved.control(key).unwrap().uncaptioned));
        // The corner button of the Font group is known as one.
        assert!(resolved.control("h-f-n").unwrap().launcher && !resolved.control("h-1").unwrap().launcher);
    }

    /// What a person sees works or is planned, and what is planned has a tracker item of its own.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_az15f__the_ribbon_shows_what_works_and_what_is_planned() {
        let profile = RibbonProfile::built_in(true);
        let resolved = profile.resolve();
        let mut unbuilt = BTreeSet::new();
        fn walk(nodes: &[CommandNode], resolved: &Resolved, unbuilt: &mut BTreeSet<String>) {
            for node in nodes {
                if let Some(missing) = &node.unavailable {
                    assert!(!matches!(missing.owner.as_str(), "dc-coi23" | "dc-sei2d"), "{} is shown, and no item of its own plans it", node.id);
                    assert_eq!(missing.reason, "This isn't built yet", "{}", node.id);
                    assert!(resolved.unbuilt(&node.id).is_some_and(|name| name.ends_with(&node.label)), "{}", node.id);
                    unbuilt.insert(resolved.control(&node.id).unwrap().def.clone());
                }
                walk(&node.children, resolved, unbuilt);
            }
        }
        let tabs = profile.snapshot().tabs;
        let sets = profile.contextual();
        for tab in tabs.iter().chain(sets.iter().flat_map(|set| &set.tabs)) {
            walk(&tab.items, &resolved, &mut unbuilt);
        }
        // Every planned control is there to be asked for.
        let planned: BTreeSet<String> = serde_json::from_slice::<RibbonProfile>(include_bytes!("../data/excel-365-win-en-us.ribbon.json")).unwrap()
            .nodes.into_iter().filter(|(_, def)| def.missing.is_some()).map(|(id, _)| id).collect();
        assert_eq!(unbuilt, planned);
        assert_eq!(resolved.unbuilt("TabInsert.GroupInsertChartsExcel.NewPivotChartSplitButton").as_deref(), Some("Insert > Charts > PivotChart"));

        assert!(resolved.tips().contains(&Tip {
            path: "N S Z".into(), label: "PivotChart".into(), args: Value::Null, hidden: false,
            action: TipAction::Missing { owner: profile.nodes["NewPivotChartSplitButton"].missing.as_ref().unwrap().owner.clone() },
        }));

        // A tab with nothing to show stays away and has no keys. Its commands keep their Office names.
        let names: Vec<_> = tabs.iter().map(|tab| tab.label.as_str()).collect();
        assert_eq!(names, ["File", "Home", "Insert", "Page Layout", "Formulas", "Data", "Review", "View", "Developer", "Help"]);
        let gone = resolved.controls.iter().find(|control| control.def == "OfficeScriptsGallery" && control.section == Section::Tabs).unwrap();
        assert!(gone.hidden && gone.path.is_none() && profile.nodes.contains_key("PowerAutomate"));
        assert!(!resolved.tips().iter().any(|tip| tip.path.starts_with('U')));

        // In a browser the Developer tab waits to be ticked. A view that goes from one to the other has the same ribbon.
        let browser = RibbonProfile::built_in(false).snapshot();
        assert!(!browser.tabs.iter().any(|tab| tab.label == "Developer"));
        assert_eq!(profile.snapshot().revision, browser.revision);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__a_tip_of_two_keys_shows_on_its_control_and_narrows_with_the_first() {
        let tree = key_tips("excel-365-win-en-us").unwrap();
        let shown = |path: &str| tree.choices(path).into_iter().map(|choice| (choice.keys, choice.tip.label)).collect::<Vec<_>>();
        let home = shown("H");
        assert!(home.contains(&("F P".to_owned(), "Format Painter".to_owned())));
        assert!(home.contains(&("1".to_owned(), "Bold".to_owned())));
        assert!(!home.iter().any(|(keys, _)| keys == "F"), "no control answers F alone");
        assert!(shown("H F").contains(&("P".to_owned(), "Format Painter".to_owned())));
        assert!(!shown("H F").iter().any(|(_, label)| label == "Bold"));
        // Case does not matter, and a key that leads nowhere is refused.
        assert_eq!(tree.step("H", "f").as_deref(), Some("H F"));
        assert_eq!(tree.tip("H F"), None);
        assert_eq!(tree.step("H F", "p").as_deref(), Some("H F P"));
        assert_eq!(tree.tip("H F P").unwrap().action, KeyTipAction::Command("classic.format-painter".into()));
        assert_eq!(tree.step("H", "q"), None);
        assert_eq!((shown("Z Z"), tree.step("Z", "Z")), (Vec::new(), None));
        // Paste Special's compatibility path goes on through its dialog.
        assert_eq!(tree.tip("E S").unwrap().action, KeyTipAction::CommandGroup("classic.paste-special".into()));
        assert_eq!(shown("E S V"), [("ENTER".to_owned(), "Paste Values".to_owned())]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__a_key_tip_that_hides_a_longer_one_is_a_fault() {
        let mut draft = RibbonProfile::excel().clone();
        let home = draft.tabs[0].children.iter_mut().find(|group| group.key == "home-font").unwrap();
        home.children.iter_mut().find(|place| place.key == "h-1").unwrap().keytip = Some("F".into());
        let faults: Vec<_> = draft.check(None).iter().map(ToString::to_string).collect();
        assert!(faults.contains(&"h-f-p.keytip · The keys H F already reach h-1, before H F P".to_owned()), "{faults:?}");
        // What is inside the place goes on from its keys, and is no fault.
        assert!(!faults.iter().any(|fault| fault.contains("before H V")));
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
        let tree = key_tips("excel-365-win-en-us").unwrap();
        // Developer is hidden, and a hidden tab stays out of the copy with all that is on it.
        let hidden: Vec<_> = tree.tips().iter().filter(|tip| tip.hidden && !tip.path.contains(' ')).map(|tip| format!("{} ", tip.path)).collect();
        let shown = |path: &str| !hidden.iter().any(|tab| path.starts_with(tab.as_str()));
        for tip in tree.tips().iter().filter(|tip| matches!(tip.action, KeyTipAction::Command(_)) && shown(&tip.path)) {
            assert!(own.tips().iter().any(|copied| copied.path == tip.path && copied.action == tip.action && copied.args == tip.args), "{}", tip.path);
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
            "tabs[1].keytip · A key tip is an upper-case key, or several with one space between, not \"f\"".to_owned(),
            format!("tabs[1].items[{}].keytip · The keys f 1 already reach another place", bold + 1),
        ]);
        // A tab that takes a letter of the old menus has it.
        own.tabs[1].keytip = Some("E".into());
        let tips = view_key_tips(&own);
        assert!(tips.tips().iter().all(|tip| tip.path != "E S V ENTER"));
        assert!(tips.tips().iter().any(|tip| tip.path == "E 3"));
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
            "tabs[0].children[2].keytip · Place lost needs an upper-case key tip with one space between keys",
            "bold.keytip · The keys H 1 already reach another place",
        ]);
        // An unknown field is refused where the document is read.
        profile.tabs.clear();
        assert!(serde_json::from_str::<RibbonProfile>(r#"{"id":"x","build":"b","locale":"l","evidence":"e","nodes":{},"tabs":[],"ribbon":1}"#).is_err());
        // Against the real table, every command the Excel profile names must exist (checked in the shell's tests).
        assert_eq!(profile.check(None).len(), 6);
    }
}    #[test]
    fn dc_y8y37__the_keys_of_a_box_put_the_caret_in_it() {
        let tree = key_tips("excel-365-win-en-us").unwrap();
        let of = |path: &str| tree.tips().iter().find(|tip| tip.path == path).map(|tip| tip.action.clone());
        for (path, place) in [
            ("H F F", "TabHome.GroupFont.Font"), ("H F S", "TabHome.GroupFont.FontSize"), ("H N", "TabHome.GroupNumber.NumberFormatGallery"),
        ] {
            assert_eq!(of(path), Some(KeyTipAction::Box(place.into())), "{path}");
        }
    }


