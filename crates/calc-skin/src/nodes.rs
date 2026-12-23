//! Ordered command nodes: what a menu bar, a toolbar or a context menu is made of, as a document writes it.
//! `dna-skin-runtime` checks a tree and moves keys through it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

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

/// Where a control stands in its ribbon group, which is as tall as three lines of small controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeLine {
    /// As tall as the group.
    Tall,
    FirstOfThree,
    SecondOfThree,
    ThirdOfThree,
    FirstOfTwo,
    SecondOfTwo,
    /// The small button beside the group's name that opens a dialog.
    Corner,
}

/// Why a leaf does nothing yet, and who owns making it work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unavailable {
    pub owner: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandNode {
    /// The place, unique in its tree. It is never a command identifier's stand-in: two places can run one
    /// command.
    pub id: String,
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The underlined letter. It must be a letter or digit of the label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mnemonic: Option<char>,
    /// The key that reaches the place from the one that holds it, after Alt. Only a view's ribbon has key tips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keytip: Option<String>,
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
    /// Its line in a ribbon group. A menu or a toolbar takes no notice of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<NodeLine>,
    /// A ribbon group shows the label beside the icon. Without this a node with an icon shows only that, except as a
    /// tall button and in a menu.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub captioned: bool,
    /// A split that shows and repeats the entry last chosen from its menu.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remember: bool,
}

impl CommandNode {
    pub fn of(id: &str, kind: NodeKind, label: &str) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            mnemonic: None,
            keytip: None,
            icon: None,
            command: None,
            args: Value::Null,
            children: Vec::new(),
            choices: Vec::new(),
            state: None,
            unavailable: None,
            line: None,
            captioned: false,
            remember: false,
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
