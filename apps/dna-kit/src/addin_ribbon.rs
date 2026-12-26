//! What add-ins put on the ribbon: their contributions ([`calc_skin::Contribution`]) as tabs and command nodes among the
//! ribbon's own, and a press of one sent back to its add-in.

use crate::{Session, ViewCommand};
use calc_skin::{ActionToken, ContributedControl, ContributionPlacement, Invocation as How, SurfaceBody, SurfaceId, SurfaceInput, SurfaceValue, ViewToolbar};
use dna_skin_runtime::commands::{Args, CommandState, Reading, StateValue};
use dna_skin_runtime::nodes::{Choice, CommandNode, NodeKind, NodeLine};
use dna_skin_runtime::ribbon::{Leaf, Resolved, RibbonProfile, Tip, TipAction};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Presses a control that an add-in put on the ribbon. The control's own state travels in the arguments.
pub const PRESS: &str = "add-in.press";

/// What one add-in shows on the ribbon.
#[derive(Clone, Debug, PartialEq)]
pub struct AddinRibbon {
    surface: SurfaceId,
    provider: String,
    tabs: Vec<ContributedControl>,
}

/// What the loaded add-ins have on the ribbon now.
pub fn shown(session: Session) -> Vec<AddinRibbon> {
    session.surfaces().into_iter().filter_map(|surface| match surface.body {
        SurfaceBody::Contribution(held) if held.placement == ContributionPlacement::Ribbon => {
            Some(AddinRibbon { surface: surface.id, provider: held.provider, tabs: held.controls })
        }
        _ => None,
    }).collect()
}

/// One entry that an add-in adds to a right-click menu, and where: by an Office name, or last.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Added {
    pub node: CommandNode,
    /// The entries it can stand before, the nearest first: an Office name, or `#` and the number of Excel's entry.
    pub before: Vec<String>,
    pub after: Option<String>,
    /// It only hides the program's own entry of this Office name.
    pub hides: Option<String>,
    /// It only turns that entry off.
    pub greys: Option<String>,
}

fn contributed(session: Session, menus: &[&str]) -> Vec<(SurfaceId, String, ContributedControl)> {
    session.surfaces().into_iter().filter_map(|surface| match surface.body {
        SurfaceBody::Contribution(held) if matches!(&held.placement, ContributionPlacement::Context { menu } if menus.contains(&menu.as_str())) => {
            Some((surface.id, held.provider, held.controls.into_iter().next()?))
        }
        _ => None,
    }).collect()
}

/// What the add-ins add to the menus with these Office names, such as `ContextMenuCell`.
pub(crate) fn in_menus(session: Session, menus: &[&str]) -> Vec<Added> {
    let mut entries = Vec::new();
    for (surface, provider, menu) in contributed(session, menus) {
        let of = AddinRibbon { surface, provider, tabs: Vec::new() };
        let prefix = format!("addin-{}-{}", plain(&of.provider), plain(&menu.id));
        let making = Making { of: &of, prefix, profile: RibbonProfile::excel_resolved() };
        for control in &menu.children {
            let named = |name| text(control, name).map(str::to_owned);
            // A command bar knows the program's own entry by its number. One with a label is another that a macro put here.
            let turned = text(control, "officeId").filter(|_| !control.props.contains_key("label")).map(|number| format!("#{number}"));
            let hides = named("idMso").or(turned.clone()).filter(|_| flag(control, "visible") == Some(false));
            let greys = turned.filter(|_| hides.is_none());
            let node = match hides.as_ref().or(greys.as_ref()) {
                Some(id) => CommandNode::of(id, NodeKind::Separator, ""),
                None => match making.entry(control) {
                    Some(node) => node,
                    None => continue,
                },
            };
            let mut before: Vec<_> = named("insertBeforeMso").into_iter().collect();
            before.extend(text(control, "insertBeforeIds").into_iter().flat_map(str::split_whitespace).map(|number| format!("#{number}")));
            entries.push(Added { node, before, after: named("insertAfterMso"), hides, greys });
        }
    }
    entries
}

/// Tells the add-ins that ask for it that one of these menus is about to open.
pub(crate) fn menus_open(session: Session, menus: &[&str]) {
    for (surface, _, menu) in leptos::prelude::untrack(|| contributed(session, menus)) {
        if let Some(action) = menu.action {
            session.surface_input(surface, SurfaceInput::Invoke { action, how: How::Click }, |_| ());
        }
    }
}

/// Whether a macro keeps these menus from opening.
pub(crate) fn menus_off(session: Session, menus: &[&str]) -> bool {
    leptos::prelude::untrack(|| contributed(session, menus)).iter().any(|(_, _, menu)| flag(menu, "enabled") == Some(false))
}

/// The menu that a macro opened with `ShowPopup`: its opening's number, and where on the screen.
pub(crate) fn popup(session: Session) -> Option<(u64, (Option<f64>, Option<f64>))> {
    let (_, _, menu) = contributed(session, &[POPUP]).pop()?;
    let number = |name| match menu.props.get(name) {
        Some(SurfaceValue::Number(number)) => Some(*number),
        _ => None,
    };
    Some((number("opening")? as u64, (number("x"), number("y"))))
}

/// The place of the menu that a macro opens.
pub(crate) const POPUP: &str = "ShowPopup";

/// Office's name for the control with this number, which is also that of its picture.
pub(crate) fn office_name(number: u32) -> Option<String> {
    static NAMES: std::sync::LazyLock<std::collections::BTreeMap<u32, String>> = std::sync::LazyLock::new(|| {
        RibbonProfile::excel().nodes.iter().filter_map(|(id, control)| Some((control.number?, id.clone()))).collect()
    });
    NAMES.get(&number).cloned()
}

/// The commands behind the program's own control that Office calls `id`.
pub(crate) fn office_commands(id: &str) -> BTreeSet<String> {
    RibbonProfile::excel_resolved().controls.iter().filter(|control| control.def == id).filter_map(|control| control.command.clone()).collect()
}

fn text<'a>(control: &'a ContributedControl, name: &str) -> Option<&'a str> {
    match control.props.get(name) {
        Some(SurfaceValue::Text(text)) => Some(text),
        _ => None,
    }
}

fn flag(control: &ContributedControl, name: &str) -> Option<bool> {
    match control.props.get(name) {
        Some(SurfaceValue::Boolean(on)) => Some(*on),
        _ => None,
    }
}

/// A name for the page's tree: no quote or space of a path in it.
fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// The picture that the built-in control `id` has, for an add-in that names it.
fn office_picture(id: &str) -> Option<String> {
    RibbonProfile::excel().nodes.get(id)?.image.clone()
}

struct Making<'a> {
    of: &'a AddinRibbon,
    prefix: String,
    profile: &'a Resolved,
}

impl Making<'_> {
    fn node(&self, control: &ContributedControl) -> Option<CommandNode> {
        if let Some(built_in) = text(control, "idMso") {
            return self.built_in(built_in, control);
        }
        if let Some(number) = text(control, "officeId") {
            return Some(self.numbered(number.parse().ok()?, control));
        }
        let kind = match control.kind.as_str() {
            "button" => NodeKind::Button,
            "toggleButton" | "checkBox" => NodeKind::Toggle,
            "menu" => NodeKind::Menu,
            "splitButton" => NodeKind::Split,
            "comboBox" | "editBox" => NodeKind::Combo,
            "dropDown" => NodeKind::List,
            "separator" => NodeKind::Separator,
            _ => return None,
        };
        let id = format!("{}-{}", self.prefix, plain(&control.id));
        // A split's face and its command are those of the button in it.
        let face = if kind == NodeKind::Split { control.children.iter().find(|child| child.kind != "menu")? } else { control };
        let label = text(face, "label").or(text(face, "title")).or(text(control, "label")).unwrap_or(if kind == NodeKind::Separator { "" } else { &face.id });
        let mut node = CommandNode::of(&id, kind, label.trim_end_matches('\u{200b}'));
        node.captioned = flag(face, "showLabel") != Some(false);
        node.icon = self.icon(face);
        if control.kind == "checkBox" {
            (node.icon, node.captioned) = (Some("check-box".into()), true);
        }
        node.keytip = text(control, "keytip").map(str::to_owned);
        if matches!(kind, NodeKind::Menu | NodeKind::Split) {
            let held = control.children.iter().filter(|child| kind == NodeKind::Menu || child.kind == "menu");
            node.children = if kind == NodeKind::Menu {
                held.filter_map(|child| self.node(child)).collect()
            } else {
                held.flat_map(|menu| &menu.children).filter_map(|child| self.node(child)).collect()
            };
            if kind == NodeKind::Menu {
                if flag(control, "enabled") == Some(false) {
                    node.args = json!({ "enabled": false });
                }
                self.fills(control, &mut node);
                if node.children.is_empty() {
                    return None;
                }
            }
        }
        if let Some(ActionToken(token)) = face.action.as_ref().filter(|_| kind != NodeKind::Menu) {
            let how = match face.kind.as_str() {
                "toggleButton" | "checkBox" => "toggle",
                "dropDown" => "select",
                "comboBox" | "editBox" => "text",
                _ => "click",
            };
            let tip = [text(face, "screentip"), text(face, "supertip")].into_iter().flatten().collect::<Vec<_>>().join("\n");
            node.command = Some(PRESS.into());
            node.args = json!({
                "surface": self.of.surface.0, "control": token, "how": how, "enabled": flag(face, "enabled") != Some(false),
            });
            if how == "toggle" {
                node.args["pressed"] = flag(face, "pressed").unwrap_or_default().into();
            }
            if matches!(how, "select" | "text") {
                node.args["text"] = text(face, "text").unwrap_or_default().into();
                let items = face.children.iter().filter(|child| child.kind == "item");
                node.choices = items.map(|item| {
                    let label = text(item, "label").unwrap_or(&item.id).to_owned();
                    let value = if how == "select" { json!({ "item": item.id }) } else { label.clone().into() };
                    Choice { label, value }
                }).collect();
            }
            if !tip.is_empty() {
                node.args["tip"] = tip.into();
            }
        }
        Some(node)
    }

    /// A menu that its add-in fills when it opens says what the page presses then ([`fill`]).
    fn fills(&self, control: &ContributedControl, node: &mut CommandNode) {
        let Some(ActionToken(token)) = &control.action else { return };
        node.args["fills"] = json!({ "surface": self.of.surface.0, "control": token });
        if node.children.is_empty() {
            let mut waits = CommandNode::of(&format!("{}-waits", node.id), NodeKind::Button, "…");
            // Off itself, but with a command, so that the menu can open.
            waits.command = Some(PRESS.into());
            waits.args = json!({ "enabled": false, "tip": "The add-in is filling this menu." });
            node.children.push(waits);
        }
    }

    /// A control as an entry of a menu: what holds others opens them beside it.
    fn entry(&self, control: &ContributedControl) -> Option<CommandNode> {
        let id = || format!("{}-{}", self.prefix, plain(&control.id));
        let menu = |label: &str| CommandNode { args: json!({ "enabled": flag(control, "enabled") != Some(false) }), ..CommandNode::of(&id(), NodeKind::Menu, label) };
        if text(control, "idMso").or(text(control, "officeId")).is_some() {
            return self.node(control);
        }
        match control.kind.as_str() {
            "menu" => {
                let mut node = menu(text(control, "label").unwrap_or(&control.id));
                node.icon = self.icon(control);
                node.children = control.children.iter().filter_map(|child| self.entry(child)).collect();
                self.fills(control, &mut node);
                Some(node)
            }
            "splitButton" => {
                let face = self.entry(control.children.iter().find(|child| child.kind != "menu")?)?;
                let listed = control.children.iter().filter(|child| child.kind == "menu").flat_map(|menu| &menu.children);
                let mut children: Vec<_> = listed.filter_map(|child| self.entry(child)).collect();
                if !children.iter().any(|child| child.label == face.label) {
                    children.insert(0, face.clone());
                }
                Some(CommandNode { icon: face.icon.clone(), children, ..menu(&face.label) })
            }
            // The choices of a list are a menu here.
            "dropDown" | "comboBox" => {
                let node = self.node(control)?;
                let chosen = |choice: &Choice| node.args["text"] == json!(choice.label);
                let children = node.choices.iter().enumerate().map(|(at, choice)| {
                    let mut entry = CommandNode::of(&format!("{}-{at}", node.id), NodeKind::Toggle, &choice.label);
                    (entry.command, entry.args) = (node.command.clone(), self::chosen(&node, choice.value.clone()));
                    entry.args["pressed"] = chosen(choice).into();
                    entry
                }).collect();
                Some(CommandNode { icon: node.icon.clone(), children, ..menu(&node.label) })
            }
            "editBox" => None,
            _ => self.node(control),
        }
    }

    fn icon(&self, control: &ContributedControl) -> Option<String> {
        (flag(control, "showImage") != Some(false)).then(|| {
            text(control, "image").filter(|image| image.starts_with("data:image/")).map(str::to_owned)
                .or_else(|| text(control, "imageMso").and_then(office_picture))
                .or_else(|| text(control, "faceId").and_then(|face| office_name(face.parse().ok()?)).and_then(|name| office_picture(&name)))
        }).flatten()
    }

    /// One of the ribbon's own controls in an add-in's group.
    fn built_in(&self, id: &str, control: &ContributedControl) -> Option<CommandNode> {
        let known = self.profile.controls.iter().find(|known| known.def == id && known.command.is_some())?;
        let mut node = CommandNode::of(&format!("{}-{}", self.prefix, plain(id)), NodeKind::Button, text(control, "label").unwrap_or(&known.label));
        (node.command, node.args, node.icon, node.captioned) = (known.command.clone(), known.args.clone(), known.image.clone(), true);
        Some(node)
    }

    /// One of Excel's own commands that a macro put in a menu or on a toolbar by its number. It is off where DNA Calc
    /// has no such command.
    fn numbered(&self, number: u32, control: &ContributedControl) -> CommandNode {
        let mut node = CommandNode::of(&format!("{}-{}", self.prefix, plain(&control.id)), NodeKind::Button, text(control, "label").unwrap_or_default());
        node.command = crate::addin_menus::numbered(number).pop_first();
        let known = self.profile.controls.iter().find(|known| known.command.is_some() && known.command == node.command);
        (node.args, node.icon) = known.map(|known| (known.args.clone(), known.image.clone())).unwrap_or_default();
        if node.command.is_none() || flag(control, "enabled") == Some(false) {
            node.args = json!({ "enabled": false });
        }
        node.captioned = true;
        node
    }

    /// The controls of a group with their lines: a large one is as tall as the group, the others stand three to a column.
    fn group(&self, group: &ContributedControl) -> Vec<CommandNode> {
        let mut held = 0;
        let mut nodes = Vec::new();
        for control in &group.children {
            if control.kind == "separator" {
                held = 0;
                continue;
            }
            let Some(mut node) = self.node(control) else { continue };
            node.line = Some(if text(control, "size") == Some("large") {
                held = 0;
                NodeLine::Tall
            } else {
                held += 1;
                [NodeLine::ThirdOfThree, NodeLine::FirstOfThree, NodeLine::SecondOfThree][held % 3]
            });
            nodes.push(node);
        }
        nodes
    }

    fn items(&self, tab: &ContributedControl) -> Vec<CommandNode> {
        let mut items = Vec::new();
        for group in tab.children.iter().filter(|child| child.kind == "group") {
            let (label, nodes) = match text(group, "idMso") {
                Some(id) => {
                    let Some(known) = self.profile.controls.iter().find(|known| known.def == id) else { continue };
                    let mut nodes = self.profile.nodes(&known.key);
                    for node in &mut nodes {
                        renamed(node, &self.prefix);
                    }
                    (known.label.as_str(), nodes)
                }
                None => (text(group, "label").unwrap_or_default(), self.group(group)),
            };
            if !nodes.is_empty() {
                items.push(CommandNode::of(&format!("{}-{}", self.prefix, plain(&group.id)), NodeKind::Separator, label));
                items.extend(nodes);
            }
        }
        items
    }
}

/// A place that is on the ribbon twice needs a name of its own.
fn renamed(node: &mut CommandNode, prefix: &str) {
    node.id = format!("{prefix}-{}", node.id);
    node.keytip = None;
    node.children.iter_mut().for_each(|child| renamed(child, prefix));
}

/// `own`, the tabs of the ribbon profile `profile`, with those of the add-ins: a tab that names one of the ribbon's own
/// adds its groups to it, and any other stands where it asks to, or last.
pub fn with_addins(profile: &str, own: &[ViewToolbar], addins: &[AddinRibbon]) -> Vec<ViewToolbar> {
    let mut tabs = own.to_vec();
    let Some(resolved) = RibbonProfile::resolved(profile).filter(|_| !addins.is_empty()) else { return tabs };
    let key = |id: &str| resolved.controls.iter().find(|control| control.parent.is_none() && control.def == id).map(|control| control.key.clone());
    for addin in addins {
        for tab in addin.tabs.iter().filter(|tab| tab.kind == "tab") {
            let making = Making { of: addin, prefix: format!("addin-{}-{}", plain(&addin.provider), plain(&tab.id)), profile: resolved };
            let items = making.items(tab);
            if items.is_empty() {
                continue;
            }
            let built_in = text(tab, "idMso");
            let id = built_in.map_or_else(|| making.prefix.clone(), |id| key(id).unwrap_or_else(|| format!("addin-{}", plain(id))));
            if let Some(there) = tabs.iter_mut().find(|there| there.id == id) {
                there.items.extend(items);
                continue;
            }
            let named = built_in.filter(|id| *id == "TabAddIns").map(|_| "Add-ins");
            let label = text(tab, "label").or(named).unwrap_or(&tab.id).to_owned();
            let beside = |name: &str| text(tab, name).and_then(key).and_then(|key| tabs.iter().position(|tab| tab.id == key));
            let at = beside("insertAfterMso").map(|at| at + 1).or_else(|| beside("insertBeforeMso")).unwrap_or(tabs.len());
            tabs.insert(at, ViewToolbar { id, label, keytip: text(tab, "keytip").map(str::to_owned), command: None, items });
        }
    }
    with_keys(profile, own, &mut tabs);
    tabs
}

/// The first letter of `label`, or else letter or digit, that `taken` has not, which then takes it.
fn free_key(wanted: Option<&str>, label: &str, taken: &mut BTreeSet<String>) -> Option<String> {
    let wanted = wanted.filter(|key| key.len() == 1).map(str::to_uppercase);
    let own = label.chars().filter(char::is_ascii_alphanumeric).chain('A'..='Z').chain('1'..='9').map(|c| c.to_ascii_uppercase().to_string());
    let key = wanted.into_iter().chain(own).find(|key| !taken.contains(key))?;
    taken.insert(key.clone());
    Some(key)
}

fn first(path: &str) -> String {
    path.split(' ').next().unwrap_or_default().to_owned()
}

/// Gives the add-ins' tabs and controls their keys after Alt.
fn with_keys(profile: &str, own: &[ViewToolbar], tabs: &mut [ViewToolbar]) {
    let Some(resolved) = RibbonProfile::resolved(profile) else { return };
    let paths: BTreeSet<String> = resolved.tips().into_iter().map(|tip| tip.path).collect();
    let mut tab_keys: BTreeSet<String> = paths.iter().map(|path| first(path)).collect();
    for tab in tabs {
        let known = own.iter().find(|own| own.id == tab.id);
        if known.is_none() {
            tab.keytip = free_key(tab.keytip.as_deref(), &tab.label, &mut tab_keys);
        }
        let Some(tab_key) = &tab.keytip else { continue };
        let inside = format!("{tab_key} ");
        let mut taken: BTreeSet<String> = paths.iter().filter_map(|path| path.strip_prefix(&inside)).map(first).collect();
        for node in tab.items.iter_mut().skip(known.map_or(0, |own| own.items.len())).filter(|node| node.kind != NodeKind::Separator) {
            node.keytip = free_key(node.keytip.as_deref(), &node.label, &mut taken);
            entry_keys(node);
        }
    }
}

fn entry_keys(node: &mut CommandNode) {
    let mut taken = BTreeSet::new();
    for child in node.children.iter_mut().filter(|child| child.kind != NodeKind::Separator) {
        child.keytip = free_key(child.keytip.as_deref(), &child.label, &mut taken);
        entry_keys(child);
    }
}

/// The key tips of what [`with_addins`] added to `own`.
pub fn tips(own: &[ViewToolbar], tabs: &[ViewToolbar]) -> Vec<Tip> {
    fn within(path: &str, node: &CommandNode, tips: &mut Vec<Tip>) {
        let Some(key) = &node.keytip else { return };
        let path = format!("{path} {key}");
        let action = match (&node.command, node.kind) {
            _ if !node.children.is_empty() => TipAction::Group,
            (Some(_), NodeKind::Combo | NodeKind::List) => TipAction::Box(node.id.clone()),
            (Some(command), _) => TipAction::Command(command.clone()),
            (None, _) => return,
        };
        node.children.iter().for_each(|child| within(&path, child, tips));
        tips.push(Tip { path, label: node.label.clone(), action, args: node.args.clone(), hidden: false });
    }
    let mut tips = Vec::new();
    for (tab, key) in tabs.iter().filter_map(|tab| Some((tab, tab.keytip.as_ref()?))) {
        let known = own.iter().find(|own| own.id == tab.id);
        if known.is_none() {
            tips.push(Tip { path: key.clone(), label: tab.label.clone(), action: TipAction::Group, args: Value::Null, hidden: false });
        }
        tab.items.iter().skip(known.map_or(0, |own| own.items.len())).for_each(|node| within(key, node, &mut tips));
    }
    tips
}

/// The places of what [`with_addins`] added, for the search of commands.
pub fn leaves(own: &[ViewToolbar], tabs: &[ViewToolbar]) -> Vec<Leaf> {
    fn within(location: &str, nodes: &[CommandNode], leaves: &mut Vec<Leaf>) {
        let mut location = location.to_owned();
        let tab = location.clone();
        for node in nodes {
            if node.kind == NodeKind::Separator {
                location = if node.label.is_empty() { tab.clone() } else { format!("{tab} > {}", node.label) };
                continue;
            }
            if let Some(command) = node.command.as_ref().filter(|_| !matches!(node.kind, NodeKind::Combo | NodeKind::List)) {
                leaves.push(Leaf { label: node.label.clone(), location: location.clone(), command: command.clone(), args: node.args.clone() });
            }
            within(&format!("{location} > {}", node.label), &node.children, leaves);
        }
    }
    let mut leaves = Vec::new();
    for tab in tabs {
        let known = own.iter().find(|own| own.id == tab.id).map_or(0, |own| own.items.len());
        within(&tab.label, &tab.items[known..], &mut leaves);
    }
    leaves
}

/// The state of an add-in's control, which its arguments carry. `None` for any other node.
pub(crate) fn state(node: &CommandNode) -> Option<CommandState> {
    if node.command.as_deref() != Some(PRESS) {
        return None;
    }
    let args = &node.args;
    Some(CommandState {
        enabled: args["enabled"] != json!(false),
        checked: args["pressed"].as_bool().map_or(Reading::Unsupported, Reading::Known),
        value: args["text"].as_str().map_or(Reading::Unsupported, |text| Reading::Known(StateValue::Text(text.into()))),
        reason: args["tip"].as_str().map(str::to_owned),
        caption: None,
        hidden: false,
        stamp: None,
        selection_seq: 0,
    })
}

/// The arguments with which a list or a box of `node` runs, for what was chosen or typed.
pub(crate) fn chosen(node: &CommandNode, value: Value) -> Value {
    if node.command.as_deref() != Some(PRESS) {
        return value;
    }
    let mut args = node.args.clone();
    args["value"] = value;
    args
}

fn press(session: Session, args: &Value) -> Result<(), String> {
    let (Some(surface), Some(control)) = (args["surface"].as_u64(), args["control"].as_str()) else {
        return Err("Press an add-in's control on the ribbon".into());
    };
    if args["enabled"] == json!(false) {
        return Err("The add-in has switched this off for now".into());
    }
    let how = match (args["how"].as_str(), &args["value"]) {
        (Some("toggle"), _) => How::Toggle(args["pressed"] != json!(true)),
        (Some("select"), value) => How::Select(value["item"].as_str().ok_or("Choose one of the list")?.into()),
        (Some("text"), Value::String(text)) => How::Text(text.clone()),
        (Some("text"), _) => return Err("Type a text".into()),
        _ => How::Click,
    };
    let input = SurfaceInput::Invoke { action: ActionToken(control.into()), how };
    session.surface_input(SurfaceId(surface), input, move |taken| if let Err(why) = taken { session.refuse(why) });
    Ok(())
}

/// Whether an add-in fills the menu of `node` when it opens.
pub(crate) fn fills(node: &CommandNode) -> bool {
    node.args["fills"].is_object()
}

/// The menu of `node` opens: where its add-in fills it, it does so now.
pub(crate) fn fill(session: Session, node: &CommandNode) {
    if fills(node) {
        let _ = press(session, &node.args["fills"]);
    }
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    vec![ViewCommand::global(PRESS, "Use an add-in's control", &[], move |invocation| press(session, &invocation.args)).args(Args::Any).when("mode:ready")]
}
