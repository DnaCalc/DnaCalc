//! Ordered command nodes: what a menu bar, a toolbar or a context menu is made of, for any view.
//!
//! A node is a place a command appears. Its `id` names the place and its `command` names what runs, so one
//! command can appear in a menu, on two toolbars and in an overflow list, and every appearance reads the
//! same state ([`appearance`]). The tree is checked before it mounts ([`check`]), and keys move through it
//! by one state machine ([`MenuNav`]) whatever draws it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blocks::Fault;
use crate::commands::{CommandId, CommandState, CommandTable, Reading, StateValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeKind {
    /// Opens its children.
    Menu,
    /// A line between groups. Its label, when it has one, heads the group that follows.
    Separator,
    Button,
    /// A button that shows the checked state of its command.
    Toggle,
    /// A default action and a menu of alternatives, opened apart from it.
    Split,
    /// A fixed set of choices; picking one runs the command with that choice's value.
    List,
    /// A list that also takes typed text; the text is the command's argument.
    Combo,
}

/// Why a leaf does nothing yet, and who owns making it work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unavailable {
    pub owner: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandNode {
    /// The place, unique in its tree. It is never a command identifier's stand-in: two places can run one
    /// command.
    pub id: String,
    pub kind: NodeKind,
    #[serde(default)]
    pub label: String,
    /// The underlined letter. It must be a letter or digit of the label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mnemonic: Option<char>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub args: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<CommandNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// The command whose state the node shows, when that is not the command it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<Unavailable>,
}

impl CommandNode {
    fn of(id: &str, kind: NodeKind, label: &str) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            mnemonic: None,
            icon: None,
            command: None,
            args: Value::Null,
            children: Vec::new(),
            choices: Vec::new(),
            state: None,
            unavailable: None,
        }
    }

    pub fn button(id: &str, label: &str, command: &str) -> Self {
        Self { command: Some(command.into()), ..Self::of(id, NodeKind::Button, label) }
    }

    pub fn toggle(id: &str, label: &str, command: &str) -> Self {
        Self { command: Some(command.into()), ..Self::of(id, NodeKind::Toggle, label) }
    }

    pub fn menu(id: &str, label: &str, children: Vec<CommandNode>) -> Self {
        Self { children, ..Self::of(id, NodeKind::Menu, label) }
    }

    pub fn split(id: &str, label: &str, command: &str, children: Vec<CommandNode>) -> Self {
        Self { command: Some(command.into()), children, ..Self::of(id, NodeKind::Split, label) }
    }

    pub fn separator(id: &str) -> Self {
        Self::of(id, NodeKind::Separator, "")
    }

    pub fn mnemonic(mut self, letter: char) -> Self {
        self.mnemonic = Some(letter);
        self
    }

    /// Whether the node opens a menu of children.
    pub fn opens(&self) -> bool {
        matches!(self.kind, NodeKind::Menu | NodeKind::Split)
    }

    /// The command whose state every appearance of this node shows.
    pub fn state_command(&self) -> Option<&str> {
        self.state.as_deref().or(self.command.as_deref())
    }
}

/// The deepest a tree may nest.
pub const MAX_DEPTH: usize = 6;

/// Every problem in the tree, in reading order, with the path to each from `root` (`nodes[1].children[0]`).
/// With a command table, a leaf's command must be registered and take the arguments the node supplies.
pub fn check(nodes: &[CommandNode], root: &str, commands: Option<&CommandTable>) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut ids = BTreeSet::new();
    check_level(nodes, root, 1, commands, &mut ids, &mut faults);
    faults
}

fn check_level<'a>(
    nodes: &'a [CommandNode],
    root: &str,
    depth: usize,
    commands: Option<&CommandTable>,
    ids: &mut BTreeSet<&'a str>,
    faults: &mut Vec<Fault>,
) {
    let mut letters = BTreeSet::new();
    for (index, node) in nodes.iter().enumerate() {
        let path = format!("{root}[{index}]");
        let mut fault = |at: &str, reason: String| {
            faults.push(Fault { path: format!("{path}{at}"), reason });
        };
        let valid_id = !node.id.is_empty()
            && node.id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'));
        if !valid_id || !ids.insert(&node.id) {
            fault(".id", format!("Invalid or duplicate node {}", node.id));
        }
        let name = &node.id;
        if node.kind != NodeKind::Separator && node.label.trim().is_empty() {
            fault(".label", format!("Node {name} needs a label"));
        }
        if let Some(letter) = node.mnemonic {
            let lower = letter.to_lowercase().to_string();
            if !letter.is_alphanumeric() || !node.label.to_lowercase().contains(&lower) {
                fault(".mnemonic", format!("Node {name} · {letter} is not a letter of its label"));
            } else if !letters.insert(lower) {
                fault(".mnemonic", format!("Node {name} · {letter} is already taken beside it"));
            }
        }
        let runs = node.command.is_some();
        let (wants_command, wants_children, wants_choices) = match node.kind {
            NodeKind::Menu => (false, true, false),
            NodeKind::Separator => (false, false, false),
            NodeKind::Button | NodeKind::Toggle | NodeKind::Combo => (true, false, false),
            NodeKind::Split => (true, true, false),
            NodeKind::List => (true, false, true),
        };
        if wants_command && runs == node.unavailable.is_some() {
            fault("", format!("Node {name} names either a command or why it is unavailable"));
        }
        if !wants_command && (runs || node.unavailable.is_some() || node.state.is_some()) {
            fault(".command", format!("Node {name} runs nothing itself"));
        }
        if wants_children == node.children.is_empty() {
            let reason = if wants_children { "needs children" } else { "takes no children" };
            fault(".children", format!("Node {name} {reason}"));
        }
        if wants_choices && node.choices.is_empty() {
            fault(".choices", format!("Node {name} needs choices"));
        }
        if !matches!(node.kind, NodeKind::List | NodeKind::Combo) && !node.choices.is_empty() {
            fault(".choices", format!("Node {name} takes no choices"));
        }
        if let Some(unavailable) = &node.unavailable
            && (unavailable.owner.trim().is_empty() || unavailable.reason.trim().is_empty())
        {
            fault(".unavailable", format!("Node {name} needs an owner and a reason"));
        }
        if let Some(table) = commands {
            for (at, id) in [(".command", node.command.as_deref()), (".state", node.state.as_deref())] {
                let Some(id) = id else { continue };
                let Some(known) = table.spec(&CommandId::from(id)) else {
                    fault(at, format!("Node {name} · command {id} is not available"));
                    continue;
                };
                if at != ".command" {
                    continue;
                }
                let supplied: Vec<(String, &Value)> = match node.kind {
                    NodeKind::List => node
                        .choices
                        .iter()
                        .enumerate()
                        .map(|(choice, entry)| (format!(".choices[{choice}].value"), &entry.value))
                        .collect(),
                    // A combo's argument is typed when it is used.
                    NodeKind::Combo => Vec::new(),
                    _ => vec![(".args".to_owned(), &node.args)],
                };
                for (at, args) in supplied {
                    if let Err(reason) = known.about.args.check(args) {
                        fault(&at, format!("Node {name} · command {id}: {reason}"));
                    }
                }
            }
        }
        if !node.children.is_empty() {
            if depth >= MAX_DEPTH {
                fault(".children", format!("Node {name} nests deeper than {MAX_DEPTH} levels"));
            } else {
                check_level(&node.children, &format!("{path}.children"), depth + 1, commands, ids, faults);
            }
        }
    }
}

/// What one appearance of a node shows now.
#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
    pub enabled: bool,
    pub checked: Reading<bool>,
    pub value: Reading<StateValue>,
    /// Why it is not enabled, for a tooltip.
    pub reason: Option<String>,
}

/// The appearance of a node from the one state its command has. Every place a command appears calls this
/// with the same reader, so a button and a menu item can never disagree. A menu is enabled while anything
/// in it is.
pub fn appearance(node: &CommandNode, state_of: &dyn Fn(&str) -> Option<CommandState>) -> Appearance {
    let off = |reason: Option<String>| Appearance {
        enabled: false,
        checked: Reading::Unsupported,
        value: Reading::Unsupported,
        reason,
    };
    if let Some(unavailable) = &node.unavailable {
        return off(Some(unavailable.reason.clone()));
    }
    match node.kind {
        NodeKind::Separator => off(None),
        NodeKind::Menu => Appearance {
            enabled: node.children.iter().any(|child| appearance(child, state_of).enabled),
            ..off(None)
        },
        _ => match node.state_command().and_then(state_of) {
            Some(state) => {
                // What runs decides whether it can run; what it shows may be another command's reading.
                let runs = match (&node.state, node.command.as_deref()) {
                    (Some(_), Some(command)) => state_of(command),
                    _ => None,
                };
                let (enabled, reason) = match runs {
                    Some(runs) => (runs.enabled, runs.reason),
                    None => (state.enabled, state.reason),
                };
                Appearance { enabled, checked: state.checked, value: state.value, reason }
            }
            None => off(Some("This command is not available here".into())),
        },
    }
}

/// The first `fit` nodes of a toolbar as they are, and the rest under one overflow menu. A separator is
/// never the last thing shown nor the first thing in the overflow.
pub fn overflow(toolbar: &str, nodes: &[CommandNode], fit: usize) -> Vec<CommandNode> {
    if fit >= nodes.len() {
        return nodes.to_vec();
    }
    let mut shown: Vec<CommandNode> = nodes[..fit].to_vec();
    while shown.last().is_some_and(|node| node.kind == NodeKind::Separator) {
        shown.pop();
    }
    let rest: Vec<CommandNode> =
        nodes[fit..].iter().skip_while(|node| node.kind == NodeKind::Separator).cloned().collect();
    if !rest.is_empty() {
        shown.push(CommandNode::menu(&format!("{toolbar}.overflow"), "More", rest));
    }
    shown
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Escape,
    Letter(char),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavOutcome {
    /// Focus moved, or a menu opened or closed.
    Moved,
    /// Run the node with this placement identifier. Every open menu has closed.
    Invoke(String),
    /// Escape at the top level: give the keys back to where they came from.
    Leave,
    /// Not a key for this bar. A letter that matches nothing is left for whoever else wants it.
    Ignored,
}

/// Where the keys are in one mounted bar: the roving index along the bar and the open submenu path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuNav {
    /// The focused node of the bar itself.
    pub focus: usize,
    /// The focused index in each open menu, outermost first. Empty while no menu is open.
    pub open: Vec<usize>,
}

impl MenuNav {
    /// The nodes of the level the keys are in, and the index focused there.
    fn level<'a>(&self, bar: &'a [CommandNode]) -> (&'a [CommandNode], usize) {
        let mut nodes = bar;
        let mut focus = self.focus;
        for &index in &self.open {
            match nodes.get(focus) {
                Some(parent) => nodes = &parent.children,
                None => break,
            }
            focus = index;
        }
        (nodes, focus)
    }

    /// The node the keys are on.
    pub fn focused<'a>(&self, bar: &'a [CommandNode]) -> Option<&'a CommandNode> {
        let (nodes, focus) = self.level(bar);
        nodes.get(focus)
    }

    /// The placement identifiers of the open menus, outermost first.
    pub fn open_path<'a>(&self, bar: &'a [CommandNode]) -> Vec<&'a str> {
        let mut path = Vec::new();
        let mut nodes = bar;
        let mut focus = self.focus;
        for &index in &self.open {
            let Some(parent) = nodes.get(focus) else { break };
            path.push(parent.id.as_str());
            nodes = &parent.children;
            focus = index;
        }
        path
    }

    fn set_focus(&mut self, index: usize) {
        match self.open.last_mut() {
            Some(last) => *last = index,
            None => self.focus = index,
        }
    }

    /// Moves to the bar node under the pointer and closes what was open.
    pub fn point(&mut self, bar: &[CommandNode], index: usize) {
        if bar.get(index).is_some_and(|node| node.kind != NodeKind::Separator) {
            self.focus = index;
            self.open.clear();
        }
    }

    /// Opens the focused node's menu, or closes it when it is the one open. A click on a menu does this.
    pub fn toggle_open(&mut self, bar: &[CommandNode]) -> bool {
        if !self.open.is_empty() {
            self.open.clear();
            return true;
        }
        self.descend(bar)
    }

    /// Closes every open menu, as a click elsewhere does.
    pub fn close_all(&mut self) {
        self.open.clear();
    }

    /// Puts the keys on the node with this placement identifier, opening the menus on the way to it and
    /// closing any other. False when the tree has no such node or it is a separator.
    pub fn focus_node(&mut self, bar: &[CommandNode], id: &str) -> bool {
        fn find(nodes: &[CommandNode], id: &str, path: &mut Vec<usize>) -> bool {
            for (index, node) in nodes.iter().enumerate() {
                path.push(index);
                if (node.id == id && node.kind != NodeKind::Separator) || find(&node.children, id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        let mut path = Vec::new();
        if !find(bar, id, &mut path) {
            return false;
        }
        self.focus = path[0];
        self.open = path[1..].to_vec();
        true
    }

    /// Opens the focused node's menu and puts the keys on its first entry.
    pub fn descend(&mut self, bar: &[CommandNode]) -> bool {
        let Some(node) = self.focused(bar) else { return false };
        match first(&node.children) {
            Some(index) if node.opens() => {
                self.open.push(index);
                true
            }
            _ => false,
        }
    }

    /// One key. `enabled` says whether a node can run now; a disabled node keeps focus and runs nothing.
    pub fn key(&mut self, bar: &[CommandNode], enabled: &dyn Fn(&CommandNode) -> bool, key: NavKey) -> NavOutcome {
        let (nodes, focus) = self.level(bar);
        if nodes.is_empty() {
            return NavOutcome::Ignored;
        }
        let in_menu = !self.open.is_empty();
        let moved = |nav: &mut Self, to: Option<usize>| match to {
            Some(index) => {
                nav.set_focus(index);
                NavOutcome::Moved
            }
            None => NavOutcome::Ignored,
        };
        // The bar runs across and its menus run down, so the arrows trade places between them.
        let (back, forth, into, out) = if in_menu {
            (NavKey::Up, NavKey::Down, NavKey::Right, NavKey::Left)
        } else {
            (NavKey::Left, NavKey::Right, NavKey::Down, NavKey::Up)
        };
        match key {
            key if key == back => moved(self, step(nodes, focus, false)),
            key if key == forth => moved(self, step(nodes, focus, true)),
            NavKey::Home => moved(self, first(nodes)),
            NavKey::End => moved(self, nodes.iter().rposition(|node| node.kind != NodeKind::Separator)),
            key if key == into => {
                if self.descend(bar) {
                    NavOutcome::Moved
                } else if in_menu {
                    // Right on a leaf walks to the next menu of the bar and opens it.
                    self.across(bar, true)
                } else {
                    NavOutcome::Ignored
                }
            }
            key if key == out => {
                if self.open.len() > 1 {
                    self.open.pop();
                    NavOutcome::Moved
                } else if in_menu {
                    self.across(bar, false)
                } else {
                    NavOutcome::Ignored
                }
            }
            NavKey::Escape => match self.open.pop() {
                Some(_) => NavOutcome::Moved,
                None => NavOutcome::Leave,
            },
            NavKey::Enter => self.activate(bar, enabled),
            NavKey::Letter(letter) => {
                let lower = letter.to_lowercase().to_string();
                let hit = nodes.iter().position(|node| {
                    node.mnemonic.is_some_and(|mnemonic| mnemonic.to_lowercase().to_string() == lower)
                });
                match hit {
                    Some(index) => {
                        self.set_focus(index);
                        match self.activate(bar, enabled) {
                            NavOutcome::Ignored => NavOutcome::Moved,
                            outcome => outcome,
                        }
                    }
                    None => NavOutcome::Ignored,
                }
            }
            _ => NavOutcome::Ignored,
        }
    }

    /// Enter on the focused node: a menu opens, anything else runs. A split runs its default action; its
    /// menu opens with the arrow into it.
    fn activate(&mut self, bar: &[CommandNode], enabled: &dyn Fn(&CommandNode) -> bool) -> NavOutcome {
        let Some(node) = self.focused(bar) else { return NavOutcome::Ignored };
        if node.kind == NodeKind::Menu {
            return if self.descend(bar) { NavOutcome::Moved } else { NavOutcome::Ignored };
        }
        if node.kind == NodeKind::Separator || !enabled(node) {
            return NavOutcome::Ignored;
        }
        let id = node.id.clone();
        self.open.clear();
        NavOutcome::Invoke(id)
    }

    /// From inside a menu, to the neighbouring node of the bar, opening it when it has a menu.
    fn across(&mut self, bar: &[CommandNode], forward: bool) -> NavOutcome {
        let Some(next) = step(bar, self.focus, forward) else { return NavOutcome::Ignored };
        self.focus = next;
        self.open.clear();
        self.descend(bar);
        NavOutcome::Moved
    }
}

fn first(nodes: &[CommandNode]) -> Option<usize> {
    nodes.iter().position(|node| node.kind != NodeKind::Separator)
}

/// The next node that is not a separator, wrapping round.
fn step(nodes: &[CommandNode], from: usize, forward: bool) -> Option<usize> {
    let count = nodes.len();
    (1..=count)
        .map(|offset| if forward { (from + offset) % count } else { (from + count * 2 - offset) % count })
        .find(|&index| nodes[index].kind != NodeKind::Separator)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A nested menu and the two toolbars beside it: Bold is in the Format menu and on both toolbars.
    fn sample() -> (Vec<CommandNode>, Vec<CommandNode>, Vec<CommandNode>) {
        let menu = vec![
            CommandNode::menu("menu.file", "File", vec![
                CommandNode::button("menu.file.save", "Save", "file.save").mnemonic('S'),
            ])
            .mnemonic('F'),
            CommandNode::menu("menu.format", "Format", vec![
                CommandNode::toggle("menu.format.bold", "Bold", "grid.bold").mnemonic('B'),
                CommandNode::separator("menu.format.sep"),
                CommandNode::menu("menu.format.align", "Align", vec![
                    CommandNode::button("menu.format.align.left", "Left", "grid.align-left").mnemonic('L'),
                    CommandNode::button("menu.format.align.right", "Right", "grid.align-right").mnemonic('R'),
                ])
                .mnemonic('A'),
            ])
            .mnemonic('o'),
        ];
        let standard = vec![
            CommandNode::button("standard.save", "Save", "file.save"),
            CommandNode::separator("standard.sep"),
            CommandNode::split("standard.paste", "Paste", "edit.paste", vec![
                CommandNode::button("standard.paste.values", "Values", "edit.paste-values"),
            ]),
        ];
        let formatting = vec![
            CommandNode::toggle("formatting.bold", "Bold", "grid.bold"),
            CommandNode::toggle("formatting.italic", "Italic", "grid.italic"),
        ];
        (menu, standard, formatting)
    }

    fn all(_: &CommandNode) -> bool {
        true
    }

    fn messages(faults: Vec<Fault>) -> Vec<String> {
        faults.iter().map(ToString::to_string).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__the_sample_menu_and_toolbars_pass_and_round_trip() {
        let (menu, standard, formatting) = sample();
        for nodes in [&menu, &standard, &formatting] {
            assert_eq!(messages(check(nodes, "nodes", None)), [""; 0]);
            let text = serde_json::to_value(nodes).expect("json");
            let back: Vec<CommandNode> = serde_json::from_value(text).expect("nodes");
            assert_eq!(&back, nodes);
        }
        assert_eq!(
            serde_json::to_value(&formatting[0]).expect("json"),
            json!({ "id": "formatting.bold", "kind": "toggle", "label": "Bold", "command": "grid.bold" })
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__duplicate_sibling_mnemonics_and_malformed_nodes_fail_with_a_path() {
        let nodes: Vec<CommandNode> = serde_json::from_value(json!([
            { "id": "m", "kind": "menu", "label": "Edit", "mnemonic": "E", "children": [
                { "id": "m.cut", "kind": "button", "label": "Cut", "mnemonic": "t", "command": "edit.cut" },
                { "id": "m.paste", "kind": "button", "label": "Paste", "mnemonic": "T", "command": "edit.paste" },
                { "id": "m.cut", "kind": "button", "label": "Copy", "mnemonic": "x", "command": "edit.copy" },
            ] },
            { "id": "e", "kind": "menu", "label": "Empty", "mnemonic": "e" },
            { "id": "b", "kind": "button", "label": " " },
            { "id": "s", "kind": "separator", "command": "edit.cut" },
            { "id": "l", "kind": "list", "label": "Size", "command": "grid.font-size" },
            { "id": "u", "kind": "button", "label": "Share", "unavailable": { "owner": "dc-x", "reason": "" } },
        ]))
        .expect("nodes");
        assert_eq!(messages(check(&nodes, "nodes", None)), [
            "nodes[0].children[1].mnemonic · Node m.paste · T is already taken beside it",
            "nodes[0].children[2].id · Invalid or duplicate node m.cut",
            "nodes[0].children[2].mnemonic · Node m.cut · x is not a letter of its label",
            "nodes[1].mnemonic · Node e · e is already taken beside it",
            "nodes[1].children · Node e needs children",
            "nodes[2].label · Node b needs a label",
            "nodes[2] · Node b names either a command or why it is unavailable",
            "nodes[3].command · Node s runs nothing itself",
            "nodes[4].choices · Node l needs choices",
            "nodes[5].unavailable · Node u needs an owner and a reason",
        ]);
        // The same letter in two different menus is no clash.
        let (menu, ..) = sample();
        assert_eq!(messages(check(&menu, "nodes", None)), [""; 0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__with_a_command_table_a_leaf_names_a_registered_command_with_fitting_arguments() {
        use crate::commands::{About, Args, CommandSpec, When};
        let mut table = CommandTable::default();
        let mut register = |id: &'static str, args: Args| {
            table.register(
                CommandSpec {
                    id: CommandId::new(id),
                    label: id.into(),
                    enabled: When::ALWAYS,
                    state: None,
                    about: About { args, ..About::default() },
                },
                |_| Ok(()),
            );
        };
        register("grid.bold", Args::None);
        register("grid.font-size", Args::Schema(json!({ "type": "number" })));
        let nodes: Vec<CommandNode> = serde_json::from_value(json!([
            { "id": "bold", "kind": "toggle", "label": "Bold", "command": "grid.bold" },
            { "id": "loud", "kind": "button", "label": "Bold!", "command": "grid.bold", "args": true },
            { "id": "size", "kind": "list", "label": "Size", "command": "grid.font-size", "choices": [
                { "label": "10", "value": 10 }, { "label": "Big", "value": "big" },
            ] },
            { "id": "typed", "kind": "combo", "label": "Size", "command": "grid.font-size" },
            { "id": "gone", "kind": "button", "label": "Gone", "command": "grid.gone", "state": "grid.also-gone" },
        ]))
        .expect("nodes");
        assert_eq!(messages(check(&nodes, "props.nodes", Some(&table))), [
            "props.nodes[1].args · Node loud · command grid.bold: it takes no arguments",
            "props.nodes[2].choices[1].value · Node size · command grid.font-size: arguments must be number",
            "props.nodes[4].command · Node gone · command grid.gone is not available",
            "props.nodes[4].state · Node gone · command grid.also-gone is not available",
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__every_appearance_of_a_command_reads_one_state() {
        let (menu, _, formatting) = sample();
        let state = |enabled: bool, checked: Reading<bool>| CommandState {
            enabled,
            checked,
            value: Reading::Unsupported,
            reason: (!enabled).then(|| "The sheet is protected".to_owned()),
            stamp: None,
            selection_seq: 3,
        };
        let read = |bold: CommandState| {
            move |id: &str| match id {
                "grid.bold" => Some(bold.clone()),
                "grid.italic" | "grid.align-left" => Some(state(true, Reading::Unsupported)),
                _ => None,
            }
        };
        let in_menu = &menu[1].children[0];
        let on_bar = &formatting[0];
        for bold in [state(true, Reading::Mixed), state(true, Reading::Known(true)), state(false, Reading::Pending)] {
            let reader = read(bold.clone());
            let (first, second) = (appearance(in_menu, &reader), appearance(on_bar, &reader));
            assert_eq!(first, second);
            assert_eq!((first.enabled, first.checked, first.reason), (bold.enabled, bold.checked, bold.reason));
        }
        // A menu is enabled while anything under it is; a command nobody registered is off and says so.
        let reader = read(state(false, Reading::Pending));
        assert!(appearance(&menu[1], &reader).enabled, "Align Left is still enabled under Format");
        let file = appearance(&menu[0], &reader);
        assert_eq!((file.enabled, file.reason), (false, None));
        let save = appearance(&menu[0].children[0], &reader);
        assert_eq!((save.enabled, save.reason.as_deref()), (false, Some("This command is not available here")));
        // A leaf that is not built yet shows its reason and never runs.
        let mut share = CommandNode::of("share", NodeKind::Button, "Share");
        share.unavailable = Some(Unavailable { owner: "dc-x".into(), reason: "Sharing is not built yet".into() });
        let shown = appearance(&share, &reader);
        assert_eq!((shown.enabled, shown.reason.as_deref()), (false, Some("Sharing is not built yet")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__keys_walk_the_menu_open_submenus_and_invoke_by_enter_and_letter() {
        let (menu, ..) = sample();
        let mut nav = MenuNav::default();
        let press = |nav: &mut MenuNav, key| nav.key(&menu, &all, key);
        // Along the bar, wrapping; Down opens.
        assert_eq!(press(&mut nav, NavKey::Right), NavOutcome::Moved);
        assert_eq!(nav.focused(&menu).unwrap().id, "menu.format");
        assert_eq!(press(&mut nav, NavKey::Right), NavOutcome::Moved);
        assert_eq!(nav.focused(&menu).unwrap().id, "menu.file");
        assert_eq!(press(&mut nav, NavKey::Left), NavOutcome::Moved);
        assert_eq!(press(&mut nav, NavKey::Down), NavOutcome::Moved);
        assert_eq!((nav.open_path(&menu), nav.focused(&menu).unwrap().id.as_str()), (vec!["menu.format"], "menu.format.bold"));
        // Down skips the separator; End and Home go to the ends; Right opens the submenu.
        assert_eq!(press(&mut nav, NavKey::Down), NavOutcome::Moved);
        assert_eq!(nav.focused(&menu).unwrap().id, "menu.format.align");
        assert_eq!(press(&mut nav, NavKey::Home), NavOutcome::Moved);
        assert_eq!(nav.focused(&menu).unwrap().id, "menu.format.bold");
        assert_eq!(press(&mut nav, NavKey::End), NavOutcome::Moved);
        assert_eq!(press(&mut nav, NavKey::Right), NavOutcome::Moved);
        assert_eq!(nav.open_path(&menu), ["menu.format", "menu.format.align"]);
        assert_eq!(nav.focused(&menu).unwrap().id, "menu.format.align.left");
        // Escape goes back one level and keeps the parent focused; Left does the same from a submenu.
        assert_eq!(press(&mut nav, NavKey::Escape), NavOutcome::Moved);
        assert_eq!((nav.open_path(&menu), nav.focused(&menu).unwrap().id.as_str()), (vec!["menu.format"], "menu.format.align"));
        assert_eq!(press(&mut nav, NavKey::Enter), NavOutcome::Moved);
        assert_eq!(press(&mut nav, NavKey::Left), NavOutcome::Moved);
        assert_eq!(nav.open_path(&menu), ["menu.format"]);
        // The underlined letters: A opens Align, R runs Right and closes everything.
        assert_eq!(press(&mut nav, NavKey::Letter('a')), NavOutcome::Moved);
        assert_eq!(press(&mut nav, NavKey::Letter('R')), NavOutcome::Invoke("menu.format.align.right".into()));
        assert!(nav.open.is_empty());
        assert_eq!(nav.focused(&menu).unwrap().id, "menu.format");
        // A letter nobody has is left alone; Escape at the bar gives the keys back.
        assert_eq!(press(&mut nav, NavKey::Letter('z')), NavOutcome::Ignored);
        assert_eq!(press(&mut nav, NavKey::Escape), NavOutcome::Leave);
        // From a leaf of one menu, Left walks to the neighbouring menu and opens it.
        assert_eq!(press(&mut nav, NavKey::Letter('o')), NavOutcome::Moved);
        assert_eq!(press(&mut nav, NavKey::Left), NavOutcome::Moved);
        assert_eq!((nav.open_path(&menu), nav.focused(&menu).unwrap().id.as_str()), (vec!["menu.file"], "menu.file.save"));
        assert_eq!(press(&mut nav, NavKey::Enter), NavOutcome::Invoke("menu.file.save".into()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__a_split_runs_its_default_or_opens_and_a_disabled_node_runs_nothing() {
        let (_, standard, _) = sample();
        let mut nav = MenuNav::default();
        // Right skips the separator to the split. Enter runs its default; Down opens its alternatives.
        assert_eq!(nav.key(&standard, &all, NavKey::Right), NavOutcome::Moved);
        assert_eq!(nav.focused(&standard).unwrap().id, "standard.paste");
        assert_eq!(nav.key(&standard, &all, NavKey::Enter), NavOutcome::Invoke("standard.paste".into()));
        assert_eq!(nav.key(&standard, &all, NavKey::Down), NavOutcome::Moved);
        assert_eq!(nav.open_path(&standard), ["standard.paste"]);
        assert_eq!(nav.key(&standard, &all, NavKey::Enter), NavOutcome::Invoke("standard.paste.values".into()));
        // The pointer does the same: a click on the arrow opens, a second closes, a click elsewhere closes.
        nav.point(&standard, 2);
        assert!(nav.toggle_open(&standard));
        assert_eq!(nav.open_path(&standard), ["standard.paste"]);
        assert!(nav.toggle_open(&standard));
        assert!(nav.open.is_empty());
        assert!(nav.toggle_open(&standard));
        nav.close_all();
        assert!(nav.open.is_empty());
        nav.point(&standard, 1);
        assert_eq!(nav.focus, 2, "a separator takes no focus");
        // The pointer reaches a nested node directly: the menus on the way to it are the open ones.
        let (menu, ..) = sample();
        let mut deep = MenuNav::default();
        assert!(deep.focus_node(&menu, "menu.format.align.right"));
        assert_eq!(deep.open_path(&menu), ["menu.format", "menu.format.align"]);
        assert_eq!(deep.focused(&menu).unwrap().id, "menu.format.align.right");
        assert!(deep.focus_node(&menu, "menu.format.align"));
        assert_eq!(deep.open_path(&menu), ["menu.format"]);
        assert!(!deep.focus_node(&menu, "menu.format.sep"));
        assert!(!deep.focus_node(&menu, "nowhere"));
        // Disabled: focus stays, nothing runs.
        let none = |_: &CommandNode| false;
        assert_eq!(nav.key(&standard, &none, NavKey::Enter), NavOutcome::Ignored);
        assert_eq!(nav.focused(&standard).unwrap().id, "standard.paste");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__a_narrow_toolbar_keeps_what_fits_and_moves_the_rest_under_one_menu() {
        let (_, standard, _) = sample();
        assert_eq!(overflow("standard", &standard, 3), standard);
        let narrow = overflow("standard", &standard, 2);
        let ids: Vec<&str> = narrow.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(ids, ["standard.save", "standard.overflow"]);
        assert_eq!(narrow[1].children.len(), 1);
        assert_eq!(narrow[1].children[0].id, "standard.paste");
        assert_eq!(messages(check(&narrow, "nodes", None)), [""; 0]);
        // The overflowed command is reached by keys and runs as itself; Escape cancels its submenu first.
        let mut nav = MenuNav::default();
        assert_eq!(nav.key(&narrow, &all, NavKey::End), NavOutcome::Moved);
        assert_eq!(nav.key(&narrow, &all, NavKey::Down), NavOutcome::Moved);
        assert_eq!(nav.key(&narrow, &all, NavKey::Right), NavOutcome::Moved);
        assert_eq!(nav.open_path(&narrow), ["standard.overflow", "standard.paste"]);
        assert_eq!(nav.key(&narrow, &all, NavKey::Escape), NavOutcome::Moved);
        assert_eq!(nav.open_path(&narrow), ["standard.overflow"]);
        assert_eq!(nav.key(&narrow, &all, NavKey::Enter), NavOutcome::Invoke("standard.paste".into()));
        assert_eq!(overflow("standard", &standard, 0).len(), 1);
    }
}
