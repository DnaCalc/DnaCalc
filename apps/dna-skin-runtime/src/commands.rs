//! The command table and the keymap.
//!
//! Everything a person, a skin, a macro or an agent can ask the page to do is a command with an
//! identity. A key chord, a Deck button, the command search, a skin's named sequence and a
//! `DnaCalc.View` request all end in [`CommandTable::run`]; none of them calls a view or the shell
//! directly. The keymap turns a key press into a command identity and nothing else.
//!
//! Resolution order (SKIN_ARCHITECTURE.md 8.3): the safety keys, the focused editor, the focused
//! component, the active skin, the active view's profile, the shell. A skin can bind any chord
//! except a safety key, and every binding that changes what the view's profile does is counted.

use calc_skin::grid::Area;
use calc_skin::{CalculationMode, ChartFacts, ChartLines, ChartSide, DataTableFacts, ErrorBarFacts, ErrorBars, LabelPlace, LegendPlace, PivotFacts, PivotOption, TableOption, TableShift, PageMargins, PageOrientation, PageScaling, PageSettings, 
    CellFormatFacts, EditPermissions, HorizontalAlignment, KeyBinding, Sparkline, SparklineEnd, SparklineKind, SparklinePoint, Stamp, TextOrientation, UnderlineStyle,
    VerticalAlignment, ViewId, WorksheetGeometry,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandId(pub Cow<'static, str>);

impl CommandId {
    pub const fn new(id: &'static str) -> Self {
        Self(Cow::Borrowed(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for CommandId {
    fn from(id: &str) -> Self {
        Self(Cow::Owned(id.to_owned()))
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Excel's input modes, plus the two that other views add.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputMode {
    #[default]
    Ready,
    Enter,
    Edit,
    Point,
    Object,
    KeyTips,
    NotebookCommand,
}

impl InputMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Enter => "enter",
            Self::Edit => "edit",
            Self::Point => "point",
            Self::Object => "object",
            Self::KeyTips => "key-tips",
            Self::NotebookCommand => "notebook-command",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Enter => "Enter",
            Self::Edit => "Edit",
            Self::Point => "Point",
            Self::Object => "Object",
            Self::KeyTips => "Key tips",
            Self::NotebookCommand => "Command",
        }
    }

    /// Text is being typed into a draft.
    pub fn editing(self) -> bool {
        matches!(self, Self::Enter | Self::Edit | Self::Point)
    }

    const ALL: [Self; 7] = [
        Self::Ready,
        Self::Enter,
        Self::Edit,
        Self::Point,
        Self::Object,
        Self::KeyTips,
        Self::NotebookCommand,
    ];

    fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter()
        .find(|mode| mode.key() == key)
    }
}

/// Where the page stands when a key arrives or a command is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub view: ViewId,
    pub mode: InputMode,
    pub read_only: bool,
    pub component: Option<String>,
    /// The stage blocks the active view's layout places, by block id. A command that works on the
    /// worksheet asks for `block:grid`, so it runs in any view that places one and in no other.
    pub blocks: Vec<String>,
}

/// A condition on the context: a conjunction of `view:<id>`, `block:<id>`, `mode:<mode>`, `editing`,
/// `writable` and their negations with `!`. The skin manifest writes it as `view:classic && mode:ready`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct When(Vec<(bool, Atom)>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Atom {
    View(ViewId),
    Component(String),
    Block(String),
    Mode(InputMode),
    Editing,
    Writable,
}

impl When {
    pub const ALWAYS: Self = Self(Vec::new());

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut atoms = Vec::new();
        for part in text.split("&&").map(str::trim).filter(|p| !p.is_empty()) {
            let (wanted, part) = match part.strip_prefix('!') {
                Some(rest) => (false, rest.trim()),
                None => (true, part),
            };
            let atom = match part.split_once(':') {
                Some(("view", id)) if !id.is_empty() => Atom::View(ViewId(id.to_owned())),
                Some(("block", id)) if !id.is_empty() => Atom::Block(id.to_owned()),
                Some(("mode", mode)) => Atom::Mode(
                    InputMode::parse(mode).ok_or_else(|| format!("unknown input mode {mode}"))?,
                ),
                None if part == "editing" => Atom::Editing,
                None if part == "writable" => Atom::Writable,
                _ => return Err(format!("unknown condition {part}")),
            };
            atoms.push((wanted, atom));
        }
        Ok(Self(atoms))
    }

    pub fn view(view: &str) -> Self {
        Self(vec![(true, Atom::View(ViewId(view.to_owned())))])
    }

    /// The views the condition names, each with whether it asks for that view (`view:x`) or against it
    /// (`!view:x`).
    pub fn views(&self) -> Vec<(bool, &ViewId)> {
        self.0.iter().filter_map(|(wanted, atom)| match atom {
            Atom::View(view) => Some((*wanted, view)),
            _ => None,
        }).collect()
    }

    /// Holds in a view whose layout places the stage block.
    pub fn block(block: &str) -> Self {
        Self(vec![(true, Atom::Block(block.to_owned()))])
    }

    pub fn component(component: &str) -> Self {
        Self(vec![(true, Atom::Component(component.to_owned()))])
    }

    pub fn and(mut self, other: Self) -> Self {
        self.0.extend(other.0);
        self
    }

    /// Whether two conditions can hold at the same time in the keymap.
    fn overlaps(&self, other: &Self) -> bool {
        // An unmentioned view can have the same truth values only as another unmentioned view.
        let mut views = vec![ViewId(String::new())];
        let mut components = vec![None];
        let mut blocks: Vec<&String> = Vec::new();
        for (_, atom) in self.0.iter().chain(&other.0) {
            match atom {
                Atom::View(view) => views.push(view.clone()),
                Atom::Component(component) => components.push(Some(component.clone())),
                Atom::Block(block) if !blocks.contains(&block) => blocks.push(block),
                _ => {}
            }
        }
        // Which blocks a view places is not known here, so every mix of the named ones is tried.
        let placed: Vec<Vec<String>> = (0..1usize << blocks.len().min(8))
            .map(|mask| blocks.iter().enumerate().filter(|(bit, _)| mask >> bit & 1 == 1)
                .map(|(_, block)| (*block).clone()).collect())
            .collect();
        views.into_iter().any(|view| {
            InputMode::ALL.into_iter().any(|mode| {
                [false, true].into_iter().any(|read_only| {
                    components.iter().any(|component| {
                        placed.iter().any(|blocks| {
                            let context = Context {
                                view: view.clone(), mode, read_only, component: component.clone(),
                                blocks: blocks.clone(),
                            };
                            self.holds(&context) && other.holds(&context)
                        })
                    })
                })
            })
        })
    }

    /// The condition as a skin writes it: `view:classic && mode:ready && !editing`. Empty for [`When::ALWAYS`].
    pub fn text(&self) -> String {
        let atoms: Vec<String> = self
            .0
            .iter()
            .map(|(wanted, atom)| {
                let text = match atom {
                    Atom::View(view) => format!("view:{}", view.0),
                    Atom::Component(component) => format!("component:{component}"),
                    Atom::Block(block) => format!("block:{block}"),
                    Atom::Mode(mode) => format!("mode:{}", mode.key()),
                    Atom::Editing => "editing".into(),
                    Atom::Writable => "writable".into(),
                };
                if *wanted { text } else { format!("!{text}") }
            })
            .collect();
        atoms.join(" && ")
    }

    /// Whether the condition asks for a writable workbook.
    pub fn needs_writable(&self) -> bool {
        self.0.iter().any(|(wanted, atom)| *wanted && *atom == Atom::Writable)
    }

    pub fn holds(&self, context: &Context) -> bool {
        self.0.iter().all(|(wanted, atom)| {
            *wanted
                == match atom {
                    Atom::View(view) => *view == context.view,
                    Atom::Component(component) => context.component.as_ref() == Some(component),
                    Atom::Block(block) => context.blocks.contains(block),
                    Atom::Mode(mode) => *mode == context.mode,
                    Atom::Editing => context.mode.editing(),
                    Atom::Writable => !context.read_only,
                }
        })
    }
}

/// A key with its modifiers, in one spelling: `Ctrl+Alt+Shift+Meta+Key`. A letter is upper case.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    pub key: String,
}

impl Chord {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut chord = Self {
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
            key: String::new(),
        };
        // "Ctrl++" binds the plus key: the last part is the key even when it is empty.
        let mut parts: Vec<&str> = text.split('+').collect();
        let mut key = parts.pop().unwrap_or_default();
        if key.is_empty() && text.ends_with('+') {
            parts.pop();
            key = "+";
        }
        for part in parts {
            match part.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                "meta" | "cmd" | "win" => chord.meta = true,
                other => return Err(format!("unknown modifier {other}")),
            }
        }
        chord.key = normal_key(key.trim());
        if chord.key.is_empty() {
            return Err(format!("no key in {text}"));
        }
        Ok(chord)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.meta, "Meta+"),
        ] {
            if held {
                f.write_str(name)?;
            }
        }
        f.write_str(&self.key)
    }
}

fn normal_key(key: &str) -> String {
    let mut letters = key.chars();
    match (letters.next(), letters.next()) {
        (Some(' '), None) => "Space".into(),
        (Some(only), None) => only.to_uppercase().collect(),
        _ if key.eq_ignore_ascii_case("esc") => "Escape".into(),
        _ if key.eq_ignore_ascii_case("space") || key.eq_ignore_ascii_case("spacebar") => {
            "Space".into()
        }
        _ => key.to_owned(),
    }
}

/// A key press as the browser reports it, with no DOM type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    /// AltGr is held (`getModifierState("AltGraph")`). Browsers report it as Ctrl+Alt.
    pub alt_graph: bool,
    /// An input method is composing text.
    pub composing: bool,
}

impl KeyInput {
    pub fn chord(&self) -> Chord {
        Chord {
            ctrl: self.ctrl,
            alt: self.alt,
            shift: self.shift,
            meta: self.meta,
            key: normal_key(&self.key),
        }
    }

    /// The press as `Application.OnKey` spells it, `^+k` for Ctrl+Shift+K. The second is for a digit with Shift, which
    /// the browser reports as the character above it: `^+1` too for Ctrl+Shift+!, by the keys of a US keyboard.
    pub fn excel_keys(&self) -> Vec<String> {
        if self.meta || self.composing || self.alt_graph {
            return Vec::new();
        }
        let held: String = [(self.ctrl, '^'), (self.shift, '+'), (self.alt, '%')].into_iter()
            .filter_map(|(held, sign)| held.then_some(sign)).collect();
        let named = match self.key.as_str() {
            "ArrowUp" => "UP",
            "ArrowDown" => "DOWN",
            "ArrowLeft" => "LEFT",
            "ArrowRight" => "RIGHT",
            "PageUp" => "PGUP",
            "PageDown" => "PGDN",
            "Enter" => "RETURN",
            "Pause" | "Cancel" => "BREAK",
            other => other,
        }.to_ascii_uppercase();
        let mut letters = self.key.chars();
        let (Some(first), None) = (letters.next(), letters.next()) else {
            return vec![format!("{held}{{{named}}}")];
        };
        let one = |letter: char| match letter {
            '+' | '^' | '%' | '~' | '{' | '}' => format!("{held}{{{letter}}}"),
            letter => format!("{held}{}", letter.to_ascii_lowercase()),
        };
        let digit = "!@#$%^&*()".chars().position(|above| self.shift && above == first).and_then(|at| "1234567890".chars().nth(at));
        std::iter::once(first).chain(digit).map(one).collect()
    }

    /// The character this press types into a cell that is not being edited, which starts a draft
    /// (Excel's Enter mode). `None` for a named key, a command chord and composition: an input
    /// method composes in the editor, never over the grid.
    pub fn text(&self) -> Option<&str> {
        let printable = self.key.chars().count() == 1;
        let chord = (self.ctrl || self.alt || self.meta) && !self.alt_graph;
        (printable && !chord && !self.composing).then_some(self.key.as_str())
    }

    /// The press types a character: AltGr with a printable key, or composition. It never runs a
    /// command (decision D12: character entry wins over `Ctrl+Alt+<digit>`).
    fn types_text(&self) -> bool {
        self.composing || (self.alt_graph && self.key.chars().count() == 1)
    }
}

/// Whether a skin changes more of this view than its look: its keys, panels, pages and settings. Classic is
/// Excel's grid under any skin, and a view document says all of this for itself.
pub fn takes_skin(view: &ViewId) -> bool {
    view.0 != calc_skin::Arrangement::CLASSIC && !view.0.starts_with("custom.")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// Never rebound by a skin or a view: Esc, Ctrl+Z, Ctrl+Y, Alt+Q, the return to Classic.
    Safety,
    Editor,
    Component,
    Skin,
    View,
    Shell,
}

impl Layer {
    pub fn key(self) -> &'static str {
        match self {
            Self::Safety => "safety",
            Self::Editor => "editor",
            Self::Component => "component",
            Self::Skin => "skin",
            Self::View => "view",
            Self::Shell => "shell",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub layer: Layer,
    pub when: When,
    pub chord: Chord,
    pub command: CommandId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Command(CommandId),
    /// The press is text entry; leave it to the focused editor.
    Text,
    Unbound,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapError {
    Chord { chord: String, reason: String },
    When { when: String, reason: String },
    UnknownCommand(String),
    /// A skin tried to bind a safety key.
    Protected(Chord),
    Collision(Chord),
}

#[derive(Clone, Debug, Default)]
pub struct Keymap {
    bindings: Vec<Binding>,
    /// The keys each view document brings, apart so that one can be replaced or removed whole.
    views: BTreeMap<ViewId, Vec<Binding>>,
    /// Each view's own, made from its resolved profile.
    key_tips: BTreeMap<ViewId, Arc<KeyTree>>,
}

/// One key tip. Paths hold space-delimited key names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyTip {
    pub path: String,
    pub label: String,
    pub action: KeyTipAction,
    /// What the command is given. Null for a command that takes nothing.
    pub args: serde_json::Value,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyTipAction {
    Group,
    Command(String),
    /// Runs a command while keeping the next keys available on this path.
    CommandGroup(String),
    /// Resolve this numbered tip through the same binding as Alt plus its digit.
    QuickAccess,
    /// Puts the caret in the box at this place of the ribbon.
    Box(String),
    NotModelled { owner: String },
}

/// The key tips of one resolved profile as a prefix tree. A control can have a tip of several keys (`H F P`),
/// so a path can stop between two tips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyTree {
    /// In reading order.
    tips: Vec<KeyTip>,
    /// The tree's nodes: the keys that go on from each, and the tip that ends there. The first is the root.
    nodes: Vec<KeyNode>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KeyNode {
    next: BTreeMap<String, usize>,
    tip: Option<usize>,
}

/// A tip that shows at some path, with the keys still to press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChoice {
    pub keys: String,
    pub tip: KeyTip,
}

impl Default for KeyTree {
    fn default() -> Self {
        Self::new([])
    }
}

impl KeyTree {
    /// Of two tips with one path the first counts; the profile's check reports the second.
    pub fn new(tips: impl IntoIterator<Item = KeyTip>) -> Self {
        let mut tree = Self { tips: Vec::new(), nodes: vec![KeyNode::default()] };
        for tip in tips {
            let mut at = 0;
            for key in tip.path.split(' ') {
                at = match tree.nodes[at].next.get(key) {
                    Some(next) => *next,
                    None => {
                        tree.nodes.push(KeyNode::default());
                        let new = tree.nodes.len() - 1;
                        tree.nodes[at].next.insert(key.to_owned(), new);
                        new
                    }
                };
            }
            if tree.nodes[at].tip.is_none() {
                tree.nodes[at].tip = Some(tree.tips.len());
                tree.tips.push(tip);
            }
        }
        tree
    }

    pub fn tips(&self) -> &[KeyTip] {
        &self.tips
    }

    fn node(&self, path: &str) -> Option<usize> {
        path.split(' ').filter(|key| !key.is_empty()).try_fold(0, |at, key| self.nodes[at].next.get(key).copied())
    }

    /// The tip that ends at exactly this path.
    pub fn tip(&self, path: &str) -> Option<&KeyTip> {
        self.nodes[self.node(path)?].tip.map(|tip| &self.tips[tip])
    }

    /// The path after one more key, or `None` when no tip goes on with it. Letters match in either case.
    pub fn step(&self, path: &str, key: &str) -> Option<String> {
        let (key, _) = self.nodes[self.node(path)?].next.iter().find(|(known, _)| known.eq_ignore_ascii_case(key))?;
        Some(if path.is_empty() { key.clone() } else { format!("{path} {key}") })
    }

    /// The tips that show at a path, in reading order: every tip that can still be reached from it without
    /// passing another tip.
    pub fn choices(&self, path: &str) -> Vec<KeyChoice> {
        let Some(at) = self.node(path) else { return Vec::new() };
        let mut found = Vec::new();
        let mut open: Vec<usize> = self.nodes[at].next.values().copied().collect();
        while let Some(at) = open.pop() {
            match self.nodes[at].tip {
                Some(tip) => found.push(tip),
                None => open.extend(self.nodes[at].next.values()),
            }
        }
        found.sort_unstable();
        found
            .into_iter()
            .map(|tip| &self.tips[tip])
            .map(|tip| KeyChoice { keys: tip.path[path.len()..].trim_start().to_owned(), tip: tip.clone() })
            .collect()
    }
}

impl Keymap {
    /// Gives a view its key tips, in place of the ones it had, or with none takes them away.
    pub fn set_key_tips(&mut self, view: ViewId, tips: Arc<KeyTree>) {
        if tips.tips().is_empty() {
            self.key_tips.remove(&view);
        } else {
            self.key_tips.insert(view, tips);
        }
    }

    pub fn key_tips(&self, view: &ViewId) -> Option<&Arc<KeyTree>> {
        self.key_tips.get(view)
    }

    /// Adds a built-in binding. Within one layer a later binding wins.
    pub fn bind(&mut self, layer: Layer, when: When, chord: &str, command: CommandId) {
        let chord = Chord::parse(chord).expect("a built-in chord parses");
        self.bindings.push(Binding {
            layer,
            when,
            chord,
            command,
        });
    }

    fn all(&self) -> impl Iterator<Item = &Binding> {
        self.bindings.iter().chain(self.views.values().flatten())
    }

    /// The bindings that count in this view. Classic keeps Excel's keys and a view document has its own, so
    /// neither takes a skin's.
    fn known_in(&self, view: &ViewId) -> impl Iterator<Item = &Binding> {
        let skinned = takes_skin(view);
        self.bindings.iter().filter(move |binding| skinned || binding.layer != Layer::Skin).chain(self.views.values().flatten())
    }

    /// Replaces the keys of one view document, or removes them. They hold in that view alone, whatever
    /// their own condition says. The document was checked before, so a binding that does not parse is left out.
    pub fn set_view(&mut self, view: &ViewId, bindings: Option<&[KeyBinding]>) {
        let here = When::view(&view.0);
        let enter = Binding {
            layer: Layer::Editor,
            when: here.clone().and(When::parse("editing").expect("a built-in condition parses")),
            chord: Chord::parse("Enter").expect("a built-in chord parses"),
            command: CommandId::new("edit.commit"),
        };
        self.bindings.retain(|binding| *binding != enter);
        let Some(bindings) = bindings else {
            self.views.remove(view);
            return;
        };
        // Before every other key: a stage block with its own Enter, such as the grid that also moves on, wins.
        self.bindings.insert(0, enter);
        let (mut parsed, _) = Self::parse_skin_bindings(bindings);
        parsed.retain(|binding| !self.is_protected(&binding.chord));
        for binding in &mut parsed {
            binding.when = here.clone().and(binding.when.clone());
        }
        self.views.insert(view.clone(), parsed);
    }

    /// Replaces the skin layer with a manifest's bindings. Every problem is reported and nothing
    /// is applied unless all bindings are valid.
    pub fn set_skin(
        &mut self,
        bindings: &[KeyBinding],
        commands: &CommandTable,
    ) -> Result<(), Vec<KeymapError>> {
        let (parsed, errors) = Self::parse_skin_bindings(bindings);
        let mut errors: Vec<KeymapError> = errors.into_iter().map(|(_, error)| error).collect();
        for source in bindings {
            if commands.spec(&CommandId::from(source.command.as_str())).is_none() {
                errors.push(KeymapError::UnknownCommand(source.command.clone()));
            }
        }
        for binding in &parsed {
            if self.is_protected(&binding.chord) {
                errors.push(KeymapError::Protected(binding.chord.clone()));
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        self.bindings.retain(|b| b.layer != Layer::Skin);
        self.bindings.extend(parsed);
        Ok(())
    }

    /// Checks a manifest's binding syntax without requiring the installation's command table.
    pub fn validate_skin_bindings(bindings: &[KeyBinding]) -> Result<(), Vec<KeymapError>> {
        let errors = Self::skin_binding_errors(bindings);
        if errors.is_empty() { Ok(()) } else { Err(errors.into_iter().map(|(_, error)| error).collect()) }
    }

    /// The keys no skin and no view may bind. They must remain reachable even when a particular view hasn't
    /// mounted.
    pub const SAFETY_KEYS: [&'static str; 8] = ["Esc", "Ctrl+Z", "Ctrl+Y", "F4", "Ctrl+Enter", "Alt+Q", "Ctrl+Alt+1", "Alt+Shift+1"];

    /// The same check with the index of the binding at fault.
    pub fn skin_binding_errors(bindings: &[KeyBinding]) -> Vec<(usize, KeymapError)> {
        Self::parse_skin_bindings(bindings).1
    }

    fn parse_skin_bindings(bindings: &[KeyBinding]) -> (Vec<Binding>, Vec<(usize, KeymapError)>) {
        let reserved: Vec<_> = Self::SAFETY_KEYS.iter().map(|key| Chord::parse(key).expect("built-in chord")).collect();
        let flash_fill = Chord::parse("Ctrl+E").expect("built-in chord");
        let classic_ready = When::parse("view:classic && mode:ready").expect("built-in context");
        let mut errors = Vec::new();
        let mut parsed: Vec<Binding> = Vec::new();
        for (index, binding) in bindings.iter().enumerate() {
            let chord = Chord::parse(&binding.chord).map_err(|reason| KeymapError::Chord {
                chord: binding.chord.clone(),
                reason,
            });
            let when = When::parse(&binding.when).map_err(|reason| KeymapError::When {
                when: binding.when.clone(),
                reason,
            });
            match (chord, when) {
                (Ok(chord), Ok(_)) if reserved.contains(&chord) => {
                    errors.push((index, KeymapError::Protected(chord)));
                }
                (Ok(chord), Ok(when))
                    if (chord == flash_fill && when.overlaps(&classic_ready))
                        || parsed.iter().any(|other| other.chord == chord && other.when.overlaps(&when)) =>
                {
                    errors.push((index, KeymapError::Collision(chord)));
                }
                (Ok(chord), Ok(when)) => {
                    parsed.push(Binding {
                        layer: Layer::Skin,
                        when,
                        chord,
                        command: CommandId::from(binding.command.as_str()),
                    });
                }
                (chord, when) => {
                    errors.extend(chord.err().into_iter().chain(when.err()).map(|error| (index, error)));
                }
            }
        }
        (parsed, errors)
    }

    fn is_protected(&self, chord: &Chord) -> bool {
        self.bindings
            .iter()
            .any(|b| b.layer == Layer::Safety && b.chord == *chord)
    }

    pub fn resolve(&self, input: &KeyInput, context: &Context) -> Resolution {
        if input.types_text() {
            return Resolution::Text;
        }
        let chord = input.chord();
        self.lookup(&chord, context, Layer::Safety)
            .map_or(Resolution::Unbound, |b| {
                Resolution::Command(b.command.clone())
            })
    }

    /// The winning binding at or below `from` in the resolution order.
    fn lookup(&self, chord: &Chord, context: &Context, from: Layer) -> Option<&Binding> {
        self.known_in(&context.view)
            .enumerate()
            .filter(|(_, b)| b.layer >= from && b.chord == *chord && b.when.holds(context))
            .filter(|(_, b)| {
                from > Layer::Skin
                    || b.layer != Layer::View
                    || !self.known_in(&context.view).any(|skin| {
                        skin.layer == Layer::Skin
                            && skin.command == b.command
                            && skin.chord != b.chord
                            && skin.when.holds(context)
                    })
            })
            // The first layer in the order wins; within a layer the latest binding.
            .min_by_key(|(index, b)| (b.layer, std::cmp::Reverse(*index)))
            .map(|(_, b)| b)
    }

    /// The chords a command answers to in this context, for menus, tooltips and the search list.
    pub fn chords_for(&self, command: &CommandId, context: &Context) -> Vec<Chord> {
        let mut chords: Vec<Chord> = self
            .known_in(&context.view)
            .filter(|b| b.command == *command && b.when.holds(context))
            .filter(|b| {
                self.lookup(&b.chord, context, Layer::Safety)
                    .is_some_and(|winner| winner.command == *command)
            })
            .map(|b| b.chord.clone())
            .collect();
        chords.sort();
        chords.dedup();
        chords
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub id: CommandId,
    pub label: Cow<'static, str>,
    /// When the command can run. The Deck greys it out and the search list hides it otherwise.
    pub enabled: When,
    /// What a control that runs the command shows of the selection, and so which permission the command needs.
    pub state: Option<StateBinding>,
    /// What the command takes and where it comes from, for the exported table.
    pub about: About,
}

/// The arguments a command takes. They are checked where a key, a control and a sequence all arrive
/// ([`CommandTable::admit`]), before the handler sees them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Args {
    /// None: the invocation's `args` is `null`, and anything else is refused.
    #[default]
    None,
    /// Any JSON. The handler reads and refuses it itself.
    Any,
    /// A JSON Schema of `type` (a name or a list of names), `enum`, `items`, `properties`, `required` and
    /// `additionalProperties: false`.
    Schema(serde_json::Value),
}

impl Args {
    /// The schema as exported: `null` for a command that takes nothing, `{}` for any JSON.
    pub fn schema(&self) -> serde_json::Value {
        match self {
            Self::None => serde_json::Value::Null,
            Self::Any => serde_json::json!({}),
            Self::Schema(schema) => schema.clone(),
        }
    }

    /// The arguments an exported schema describes.
    pub fn from_schema(schema: serde_json::Value) -> Self {
        match &schema {
            serde_json::Value::Null => Self::None,
            serde_json::Value::Object(members) if members.is_empty() => Self::Any,
            _ => Self::Schema(schema),
        }
    }

    pub fn check(&self, args: &serde_json::Value) -> Result<(), String> {
        match self {
            Self::None if args.is_null() => Ok(()),
            Self::None => Err("it takes no arguments".into()),
            Self::Any => Ok(()),
            Self::Schema(schema) => fits(schema, args, "arguments"),
        }
    }
}

/// The known commands as a check needs them: what each one takes. A window answers from its command table and
/// the command line from the list of a full installation.
pub trait CommandArgs {
    /// `None` when there is no such command.
    fn args_of(&self, id: &str) -> Option<Args>;
}

impl CommandArgs for CommandTable {
    fn args_of(&self, id: &str) -> Option<Args> {
        self.spec(&CommandId::from(id)).map(|spec| spec.about.args.clone())
    }
}

pub(crate) fn fits(schema: &serde_json::Value, value: &serde_json::Value, path: &str) -> Result<(), String> {
    use serde_json::Value;
    let named = |name: &str| match name {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        _ => false,
    };
    let wanted: Vec<&str> = match schema.get("type") {
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !wanted.is_empty() && !wanted.iter().any(|name| named(name)) {
        return Err(format!("{path} must be {}", wanted.join(" or ")));
    }
    if let Some(choices) = schema.get("enum").and_then(Value::as_array)
        && !choices.contains(value)
    {
        return Err(format!("{path} is not one of the allowed values"));
    }
    if let (Some(schema), Some(members)) = (schema.get("items"), value.as_array()) {
        for (at, member) in members.iter().enumerate() {
            fits(schema, member, &format!("{path}[{at}]"))?;
        }
    }
    let Some(object) = value.as_object() else { return Ok(()) };
    let properties = schema.get("properties").and_then(Value::as_object);
    for name in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !object.contains_key(name) {
            return Err(format!("{path} needs {name}"));
        }
    }
    for (name, member) in object {
        match properties.and_then(|properties| properties.get(name)) {
            Some(schema) => fits(schema, member, &format!("{path}.{name}"))?,
            None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                return Err(format!("{path} has no member {name}"));
            }
            None => {}
        }
    }
    Ok(())
}

/// The format a toggle reads: the active cell's where the host gives it, else the selection's common one.
fn led(facts: &CellFormatFacts) -> &calc_skin::CellFormatting {
    facts.active_format.as_deref().unwrap_or(&facts.common)
}

/// Who registered a command and for how long it stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Registered by the shell, a view, a tool or the file commands: there for the life of the page.
    #[default]
    BuiltIn,
    /// A skin's named sequence: there while that skin is.
    Skin,
    /// Contributed at run time by a provider (an add-in), and removed with it.
    Contribution(String),
}

impl Scope {
    pub fn temporary(&self) -> bool {
        *self != Self::BuiltIn
    }
}

/// What the exported table says of a command beyond its label and condition. It holds no handler and no
/// provider token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub args: Args,
    /// The arguments a control sends when it gives none of its own; `null` when there are none.
    pub defaults: serde_json::Value,
    /// The Office control IDs (`idMso`) this command stands for. Several placements can name one command,
    /// and most commands have none.
    pub office: Vec<Cow<'static, str>>,
    pub scope: Scope,
    /// The host capability the command needs, when it needs one.
    pub capability: Option<calc_skin::Capability>,
    /// The work item that owns the command while it is registered and not yet able to run.
    pub unavailable_owner: Option<Cow<'static, str>>,
}

/// One command as the exported table lists it. It is the same for every workbook: no value of a workbook and
/// nothing executable is in it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct CommandDescriptor {
    pub id: String,
    pub label: String,
    /// `null` when the command takes no arguments.
    pub args_schema: serde_json::Value,
    pub defaults: serde_json::Value,
    /// The condition as a skin writes it; empty when the command can always run.
    pub enabled_when: String,
    pub state_binding: Option<String>,
    #[serde(rename = "idMso")]
    pub id_mso: Vec<String>,
    pub chords: Vec<ChordDescriptor>,
    /// `built-in`, `skin` or `contribution:<provider>`.
    pub scope: String,
    /// The command goes when the skin or provider that registered it does.
    pub temporary: bool,
    pub capability: Option<calc_skin::Capability>,
    pub unavailable_owner: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ChordDescriptor {
    pub chord: String,
    pub when: String,
    pub layer: &'static str,
}

/// The fact of the selection or its sheet that a command reflects: Bold is checked on bold cells, the Zoom box
/// holds the sheet's zoom. Every surface that offers the command reads the same [`CommandState`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateBinding {
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Wrap,
    FontName,
    FontSize,
    /// The number format code as its value; with a code, checked when the selection has that format.
    NumberFormat(Option<Cow<'static, str>>),
    /// Checked when every selected cell has this horizontal alignment.
    Horizontal(HorizontalAlignment),
    /// Checked when the active cell has this vertical alignment, text orientation or locking.
    Vertical(VerticalAlignment),
    Orientation(TextOrientation),
    Locked,
    /// Checked when the sheet has frozen panes.
    Freeze,
    Gridlines,
    /// Checked while the sheet shows its row and column headings.
    Headings,
    /// Checked while the window shows the formula bar.
    FormulaBar,
    /// Checked while every note on the sheet is shown.
    AllNotes,
    /// Checked while the Comments pane is beside the sheet.
    CommentsPane,
    /// Checked while Watch Window is beside the sheet.
    WatchWindow,
    /// Checked while the Navigation pane is beside the sheet.
    NavigationPane,
    /// Checked while the row and the column of the active cell stand out.
    FocusCell,
    /// Checked while the pointer selects objects and not cells.
    ObjectPicker,
    /// Checked while values that are out of date are struck through.
    StaleValues,
    Zoom,
    /// Checked while the sheet is protected. The command is then called Unprotect Sheet.
    SheetProtected,
    /// Checked while the workbook's structure is protected.
    StructureProtected,
    Page(PageState),
    /// Enabled while the selection lies in a table: anywhere, or where the table can take this change, which is
    /// hidden elsewhere.
    Table(Option<TableShift>),
    /// The name of the table at the active cell.
    TableName,
    /// The height or the width of the selected objects, in inches.
    ObjectHeight,
    ObjectWidth,
    /// Checked while this option of the table at the active cell is on.
    TableOption(TableOption),
    /// Enabled while the active cell holds a sparkline, and checked when its group is set this way.
    Sparkline(SparklineState),
    /// Enabled while the active cell is in a PivotTable.
    Pivot(PivotState),
    /// Enabled while one chart is selected, and checked when it is set this way.
    Chart(ChartState),
    /// Checked while this tool draws on the cells.
    BorderTool(BorderTool),
    /// Checked while the workbook calculates this way.
    Calculation(CalculationMode),
}

/// A length in inches as the ribbon writes it: two decimals at most.
fn inches_text(inches: f64) -> String {
    format!("{}\"", (inches * 100.0).round() / 100.0)
}

/// What a command shows of the selected chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartState {
    /// Nothing but that there is one.
    Any,
    /// The name of the part that is chosen in it.
    Part,
    /// It has a title, or none.
    Title(bool),
    Axis(ChartSide),
    AxisTitle(ChartSide),
    /// The gridlines that start at this axis.
    Gridlines { axis: ChartSide, minor: bool },
    Legend(Option<LegendPlace>),
    /// The place of its labels. A place that its kind does not offer is left out.
    Labels(Option<LabelPlace>),
    /// The table under it, with the legend's keys or without.
    DataTable(Option<bool>),
    Lines(ChartLines),
    UpDownBars(bool),
    ErrorBars(Option<ErrorBars>),
    /// It has no trendline, or one of its series can have one more.
    NoTrendline,
    Trendline,
}

impl ChartState {
    fn key(self) -> String {
        fn name(value: &impl serde::Serialize) -> String {
            serde_json::to_value(value).ok().and_then(|name| name.as_str().map(str::to_owned)).unwrap_or_default()
        }
        match self {
            Self::Any => "chart".into(),
            Self::Part => "chart-part".into(),
            Self::Title(shown) => format!("chart-title:{}", if shown { "above" } else { "none" }),
            Self::Axis(axis) => format!("chart-axis:{}", name(&axis)),
            Self::AxisTitle(axis) => format!("chart-axis-title:{}", name(&axis)),
            Self::Gridlines { axis, minor } => format!("chart-gridlines:{}-{}", if minor { "minor" } else { "major" }, name(&axis)),
            Self::Legend(place) => format!("chart-legend:{}", place.map_or("none".into(), |place| name(&place))),
            Self::Labels(place) => format!("chart-labels:{}", place.map_or("none".into(), |place| name(&place))),
            Self::DataTable(keys) => format!("chart-data-table:{}", match keys { None => "none", Some(true) => "legend-keys", Some(false) => "no-legend-keys" }),
            Self::Lines(lines) => format!("chart-lines:{}", name(&lines)),
            Self::UpDownBars(shown) => format!("chart-up-down-bars:{}", if shown { "shown" } else { "none" }),
            Self::ErrorBars(bars) => format!("chart-error-bars:{}", bars.map_or("none".into(), |bars| name(&bars))),
            Self::NoTrendline => "chart-trendline:none".into(),
            Self::Trendline => "chart-trendline".into(),
        }
    }

    /// Whether the chart is set this way, or why its kind cannot be.
    fn checked(self, chart: &ChartFacts) -> Result<Option<bool>, &'static str> {
        let axis = |side: ChartSide| match side {
            ChartSide::Horizontal => chart.horizontal.as_ref(),
            ChartSide::Vertical => chart.vertical.as_ref(),
        }.ok_or("This kind of chart has no axes.");
        Ok(match self {
            Self::Any | Self::Part => None,
            Self::Title(shown) => Some(chart.title.is_some() == shown),
            Self::Axis(side) => Some(axis(side)?.shown),
            Self::AxisTitle(side) => Some(axis(side)?.title.is_some()),
            Self::Gridlines { axis: side, minor } => {
                let axis = axis(side)?;
                Some(if minor { axis.minor_gridlines } else { axis.major_gridlines })
            }
            Self::Legend(place) => Some(chart.legend == place),
            Self::Labels(place) => Some(chart.labels == place),
            Self::DataTable(keys) => Some(chart.data_table.ok_or("This kind of chart has no data table.")? == match keys {
                None => DataTableFacts::None,
                Some(true) => DataTableFacts::LegendKeys,
                Some(false) => DataTableFacts::NoLegendKeys,
            }),
            Self::Lines(ChartLines::None) if chart.line_choices.is_empty() => return Err("This kind of chart has no such lines."),
            Self::Lines(lines) if lines != ChartLines::None && !chart.line_choices.contains(&lines) => {
                return Err("This kind of chart has no such lines.");
            }
            Self::Lines(lines) => Some(chart.lines == Some(lines)),
            Self::UpDownBars(shown) => {
                Some(chart.up_down_bars.ok_or("Up/down bars need a line chart with two series or more.")? == shown)
            }
            Self::ErrorBars(bars) => {
                Some(chart.error_bars.ok_or("This kind of chart has no error bars.")? == bars.map_or(ErrorBarFacts::None, ErrorBarFacts::All))
            }
            Self::NoTrendline | Self::Trendline => {
                let mut held = chart.series.iter().filter_map(|series| series.trendlines).peekable();
                held.peek().ok_or("This kind of chart has no trendlines.")?;
                (self == Self::NoTrendline).then(|| held.all(|count| count == 0))
            }
        })
    }

    fn offered(self, chart: &ChartFacts) -> bool {
        match self {
            Self::Labels(Some(LabelPlace::Automatic)) => chart.label_places.is_empty(),
            Self::Labels(Some(place)) => chart.label_places.contains(&place),
            _ => true,
        }
    }
}

/// What a command shows of the PivotTable at the active cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotState {
    Any,
    /// Whether the PivotTable Fields pane is shown.
    FieldList,
    Name,
    /// Whether a PivotTable Style Option is on.
    Option(PivotOption),
    /// Whether labels with items under them have a button.
    Buttons,
    /// Whether the captions of the fields and their arrows are shown.
    FieldHeaders,
}

/// What a command shows of the group of sparklines at the active cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SparklineState {
    /// Nothing but that there is one.
    Any,
    /// Enabled while more than one cell is selected.
    Cells,
    Kind(SparklineKind),
    Shows(SparklinePoint),
    Axis,
    RightToLeft,
    /// The end of the vertical axis is fitted to the whole group, or to each sparkline.
    Lowest { shared: bool },
    Highest { shared: bool },
    /// The end of the vertical axis is a number of its own.
    LowestValue,
    HighestValue,
    /// The points stand at dates, or evenly spaced.
    Dated(bool),
}

impl SparklineState {
    fn key(self) -> String {
        let end = |shared| if shared { "same" } else { "each" };
        match self {
            Self::Any => "sparkline".into(),
            Self::Cells => "sparkline-cells".into(),
            Self::Kind(kind) => format!("sparkline-kind:{}", format!("{kind:?}").to_lowercase()),
            Self::Shows(point) => format!("sparkline-shows:{}", format!("{point:?}").to_lowercase()),
            Self::Axis => "sparkline-axis".into(),
            Self::RightToLeft => "sparkline-right-to-left".into(),
            Self::Lowest { shared } => format!("sparkline-minimum:{}", end(shared)),
            Self::Highest { shared } => format!("sparkline-maximum:{}", end(shared)),
            Self::LowestValue => "sparkline-minimum:value".into(),
            Self::HighestValue => "sparkline-maximum:value".into(),
            Self::Dated(true) => "sparkline-axis-type:date".into(),
            Self::Dated(false) => "sparkline-axis-type:general".into(),
        }
    }

    pub fn checked(self, sparkline: &Sparkline) -> Option<bool> {
        let end = |shared| if shared { SparklineEnd::Group } else { SparklineEnd::Each };
        Some(match self {
            Self::Any | Self::Cells => return None,
            Self::Kind(kind) => sparkline.kind == kind,
            Self::Shows(point) => match point {
                SparklinePoint::Negative => sparkline.negative,
                SparklinePoint::Markers => sparkline.markers,
                SparklinePoint::High => sparkline.high,
                SparklinePoint::Low => sparkline.low,
                SparklinePoint::First => sparkline.first,
                SparklinePoint::Last => sparkline.last,
            }.is_some(),
            Self::Axis => sparkline.axis.is_some(),
            Self::RightToLeft => sparkline.right_to_left,
            Self::Lowest { shared } => sparkline.lowest == end(shared),
            Self::Highest { shared } => sparkline.highest == end(shared),
            Self::LowestValue => matches!(sparkline.lowest, SparklineEnd::Value(_)),
            Self::HighestValue => matches!(sparkline.highest, SparklineEnd::Value(_)),
            Self::Dated(dated) => sparkline.positions.is_empty() != dated,
        })
    }
}

/// What the pointer does to the borders of the cells while Draw Border, Draw Border Grid or Erase Border is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderTool {
    Line,
    Grid,
    Eraser,
}

/// The entries of the Margins menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginPreset {
    Normal,
    Wide,
    Narrow,
}

impl MarginPreset {
    pub fn margins(self) -> PageMargins {
        match self {
            Self::Normal => PageMargins::NORMAL,
            Self::Wide => PageMargins::WIDE,
            Self::Narrow => PageMargins::NARROW,
        }
    }
}

/// What a command shows of the sheet's page setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageState {
    /// Checked when the pages stand this way, or have these margins.
    Orientation(PageOrientation),
    Margins(MarginPreset),
    /// The paper's code as its value.
    Paper,
    /// The pages the printout is fitted to: `auto` or their number.
    Wide,
    Tall,
    /// The scale in percent.
    Scale,
    /// Checked when these are printed.
    Gridlines,
    Headings,
}

impl PageState {
    fn key(self) -> &'static str {
        match self {
            Self::Orientation(PageOrientation::Portrait) => "page-portrait",
            Self::Orientation(PageOrientation::Landscape) => "page-landscape",
            Self::Margins(MarginPreset::Normal) => "page-margins-normal",
            Self::Margins(MarginPreset::Wide) => "page-margins-wide",
            Self::Margins(MarginPreset::Narrow) => "page-margins-narrow",
            Self::Paper => "page-paper",
            Self::Wide => "page-wide",
            Self::Tall => "page-tall",
            Self::Scale => "page-scale",
            Self::Gridlines => "print-gridlines",
            Self::Headings => "print-headings",
        }
    }

    fn checked(self, page: &PageSettings) -> Option<bool> {
        match self {
            Self::Orientation(to) => page.orientation.map(|now| now == to),
            Self::Margins(to) => page.margins.map(|now| now == to.margins()),
            Self::Gridlines => page.gridlines,
            Self::Headings => page.headings,
            Self::Paper | Self::Wide | Self::Tall | Self::Scale => None,
        }
    }

    fn value(self, page: &PageSettings) -> Option<StateValue> {
        let pages = |count: Option<u16>| StateValue::Text(count.map_or_else(|| "auto".into(), |count| count.to_string()));
        match (self, page.scaling) {
            (Self::Paper, _) => page.paper_size.map(|code| StateValue::Text(code.to_string())),
            (Self::Wide, Some(PageScaling::FitTo { wide, .. })) => Some(pages(wide)),
            (Self::Tall, Some(PageScaling::FitTo { tall, .. })) => Some(pages(tall)),
            (Self::Wide | Self::Tall, Some(PageScaling::AdjustTo(_))) => Some(pages(None)),
            (Self::Scale, Some(PageScaling::AdjustTo(percent))) => Some(StateValue::Number(f64::from(percent))),
            // Excel shows 100% while Width or Height decides the scale.
            (Self::Scale, Some(PageScaling::FitTo { .. })) => Some(StateValue::Number(100.0)),
            _ => None,
        }
    }
}

impl StateBinding {
    /// The binding's name in the exported table: `bold`, `number-format:0%`, `horizontal:center`.
    pub fn key(&self) -> String {
        match self {
            Self::Bold => "bold".into(),
            Self::Italic => "italic".into(),
            Self::Underline => "underline".into(),
            Self::Strikethrough => "strikethrough".into(),
            Self::Wrap => "wrap".into(),
            Self::FontName => "font-name".into(),
            Self::FontSize => "font-size".into(),
            Self::NumberFormat(None) => "number-format".into(),
            Self::NumberFormat(Some(code)) => format!("number-format:{code}"),
            Self::Horizontal(alignment) => format!("horizontal:{}", format!("{alignment:?}").to_lowercase()),
            Self::Vertical(alignment) => format!("vertical:{}", format!("{alignment:?}").to_lowercase()),
            Self::Orientation(TextOrientation::Degrees(degrees)) => format!("orientation:{degrees}"),
            Self::Orientation(TextOrientation::Stacked) => "orientation:stacked".into(),
            Self::Locked => "locked".into(),
            Self::Freeze => "freeze".into(),
            Self::Gridlines => "gridlines".into(),
            Self::Headings => "headings".into(),
            Self::FormulaBar => "formula-bar".into(),
            Self::AllNotes => "all-notes".into(),
            Self::CommentsPane => "comments-pane".into(),
            Self::WatchWindow => "watch-window".into(),
            Self::NavigationPane => "navigation-pane".into(),
            Self::FocusCell => "focus-cell".into(),
            Self::ObjectPicker => "object-picker".into(),
            Self::StaleValues => "stale-values".into(),
            Self::Zoom => "zoom".into(),
            Self::SheetProtected => "sheet-protected".into(),
            Self::StructureProtected => "structure-protected".into(),
            Self::Page(state) => state.key().into(),
            Self::Calculation(CalculationMode::Automatic) => "calculation:automatic".into(),
            Self::Calculation(CalculationMode::ExceptTables) => "calculation:partial".into(),
            Self::Calculation(CalculationMode::Manual) => "calculation:manual".into(),
            Self::BorderTool(BorderTool::Line) => "draw-border".into(),
            Self::BorderTool(BorderTool::Grid) => "draw-border-grid".into(),
            Self::BorderTool(BorderTool::Eraser) => "erase-border".into(),
            Self::Sparkline(state) => state.key(),
            Self::Pivot(PivotState::Any) => "pivot".into(),
            Self::Pivot(PivotState::FieldList) => "pivot-field-list".into(),
            Self::Pivot(PivotState::Name) => "pivot-name".into(),
            Self::Pivot(PivotState::Buttons) => "pivot-buttons".into(),
            Self::Pivot(PivotState::FieldHeaders) => "pivot-field-headers".into(),
            Self::Pivot(PivotState::Option(PivotOption::RowHeaders)) => "pivot-row-headers".into(),
            Self::Pivot(PivotState::Option(PivotOption::ColumnHeaders)) => "pivot-column-headers".into(),
            Self::Pivot(PivotState::Option(PivotOption::BandedRows)) => "pivot-banded-rows".into(),
            Self::Pivot(PivotState::Option(PivotOption::BandedColumns)) => "pivot-banded-columns".into(),
            Self::Chart(state) => state.key(),
            Self::Table(None) => "table".into(),
            Self::TableName => "table-name".into(),
            Self::ObjectHeight => "object-height".into(),
            Self::ObjectWidth => "object-width".into(),
            Self::TableOption(option) => match option {
                TableOption::HeaderRow => "table-header-row",
                TableOption::TotalRow => "table-total-row",
                TableOption::BandedRows => "table-banded-rows",
                TableOption::FirstColumn => "table-first-column",
                TableOption::LastColumn => "table-last-column",
                TableOption::BandedColumns => "table-banded-columns",
                TableOption::FilterButton => "table-filter-button",
            }.into(),
            Self::Table(Some(shift)) => match shift {
                TableShift::RowsAbove => "table-rows-above",
                TableShift::RowBelow => "table-row-below",
                TableShift::ColumnsLeft => "table-columns-left",
                TableShift::ColumnRight => "table-column-right",
                TableShift::DeleteRows => "table-delete-rows",
                TableShift::DeleteColumns => "table-delete-columns",
            }.into(),
        }
    }

    /// The command changes cell formats, so it needs the selection's format permission.
    pub fn formats(&self) -> bool {
        !matches!(self, Self::Freeze | Self::Gridlines | Self::Headings | Self::FormulaBar | Self::AllNotes | Self::CommentsPane | Self::WatchWindow | Self::NavigationPane | Self::ObjectHeight | Self::ObjectWidth | Self::Zoom
            | Self::FocusCell | Self::ObjectPicker | Self::StaleValues
            | Self::SheetProtected | Self::StructureProtected | Self::Page(_) | Self::Table(_) | Self::Sparkline(_) | Self::Pivot(_))
    }
}

/// One reading of a command's state. `Mixed` and `Pending` are not false and not blank: a control shows them
/// as such (an indeterminate toggle, an empty box that is not "General").
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reading<T> {
    /// The command has no state of this kind, or the host cannot say.
    Unsupported,
    /// The answer for the current selection has not arrived.
    Pending,
    /// The selected cells differ.
    Mixed,
    Known(T),
}

impl<T> Reading<T> {
    pub fn known(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            _ => None,
        }
    }

    fn of(fact: &Fact<impl Sized>, read: impl FnOnce() -> Option<T>) -> Self {
        match fact {
            Fact::Unsupported => Self::Unsupported,
            Fact::Pending => Self::Pending,
            Fact::Known(_) => read().map_or(Self::Mixed, Self::Known),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum StateValue {
    Text(String),
    Number(f64),
}

/// What every surface shows for one command now.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct CommandState {
    /// The command would run if asked now. The same reading is taken again when it is dispatched.
    pub enabled: bool,
    pub checked: Reading<bool>,
    pub value: Reading<StateValue>,
    /// Why the command is not enabled, for a tooltip or the Strip.
    pub reason: Option<String>,
    /// What the command is called now, where that differs from its label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<&'static str>,
    /// A menu leaves the command out here, as Excel does.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// The workbook state the readings describe.
    pub stamp: Option<Stamp>,
    /// The selection the readings describe.
    pub selection_seq: u64,
}

/// A fact the page asked the host for, for the current selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact<T> {
    /// The host refused or does not answer this query.
    Unsupported,
    /// Asked and not answered for this selection, or answered in part.
    Pending,
    Known(T),
}

/// What the page knows for the current selection when a command's state is resolved.
#[derive(Clone, Copy, Debug)]
pub struct StateFacts<'a> {
    pub stamp: Option<Stamp>,
    pub selection_seq: u64,
    pub format: Fact<&'a CellFormatFacts>,
    pub geometry: Fact<&'a WorksheetGeometry>,
    pub permissions: Fact<EditPermissions>,
    /// The selected cells, when they are one range.
    pub selected: Option<Area>,
    pub sheet_protected: bool,
    pub structure_protected: bool,
    /// The window shows the formula bar.
    pub formula_bar: bool,
    pub all_notes: bool,
    /// The Comments pane is beside the sheet.
    pub comments_pane: bool,
    /// Watch Window is beside the sheet.
    pub watch_window: bool,
    /// The Navigation pane is beside the sheet.
    pub navigation_pane: bool,
    /// The height and the width of the selected objects in inches, each where they all have the same.
    pub object_size: Option<(Option<f64>, Option<f64>)>,
    pub focus_cell: bool,
    pub object_picker: bool,
    pub format_stale_values: bool,
    /// The tool that draws on the cells.
    pub border_tool: Option<BorderTool>,
    pub calculation: Option<CalculationMode>,
    /// The sparkline in the active cell.
    pub sparkline: Option<&'a Sparkline>,
    /// The PivotTable of the active cell, and whether its field list is shown.
    pub pivot: Option<&'a PivotFacts>,
    pub pivot_fields: bool,
    /// The chart that is selected alone, and the part that is chosen in it.
    pub chart: Option<&'a ChartFacts>,
    pub chart_part: Option<calc_skin::ChartPart>,
}

pub const PROTECTED: &str = "The cells are protected.";

impl CommandSpec {
    /// What the command takes ([`Args`]); a spec that says nothing takes nothing.
    pub fn args(mut self, args: Args) -> Self {
        self.about.args = args;
        self
    }

    /// The command's state for `context` and `facts`. A command that formats is not enabled once the host has
    /// said the selection cannot be formatted; while that answer is pending it stays enabled, and the host
    /// refuses the write itself.
    pub fn state(&self, context: &Context, facts: &StateFacts) -> CommandState {
        let mut state = CommandState {
            enabled: self.enabled.holds(context),
            checked: Reading::Unsupported,
            value: Reading::Unsupported,
            reason: None,
            caption: None,
            hidden: false,
            stamp: facts.stamp,
            selection_seq: facts.selection_seq,
        };
        if !state.enabled {
            state.reason = Some(if context.read_only && self.enabled.needs_writable() {
                "The workbook is read-only.".into()
            } else {
                "The command is not available here.".into()
            });
        }
        let Some(binding) = &self.state else { return state };
        if binding.formats()
            && state.enabled
            && let Fact::Known(permissions) = facts.permissions
            && !permissions.format
        {
            state.enabled = false;
            state.reason = Some(if permissions.read_only { "The workbook is read-only.".into() } else { PROTECTED.into() });
        }
        let format = |read: &dyn Fn(&CellFormatFacts) -> Option<bool>| {
            Reading::of(&facts.format, || match facts.format { Fact::Known(format) => read(format), _ => None })
        };
        let text = |read: &dyn Fn(&CellFormatFacts) -> Option<String>| {
            Reading::of(&facts.format, || match facts.format {
                Fact::Known(format) => read(format).map(StateValue::Text),
                _ => None,
            })
        };
        let geometry = |read: &dyn Fn(&WorksheetGeometry) -> bool| {
            Reading::of(&facts.geometry, || match facts.geometry { Fact::Known(geometry) => Some(read(geometry)), _ => None })
        };
        match binding {
            // Excel's toggle buttons follow the active cell (16.0.20625, dc-28yxi), so a mixed selection is
            // not Mixed for them where the host gives the active cell's format.
            StateBinding::Bold => state.checked = format(&|format| led(format).bold),
            StateBinding::Italic => state.checked = format(&|format| led(format).italic),
            StateBinding::Underline => {
                state.checked = format(&|format| led(format).underline.map(|style| style != UnderlineStyle::None));
            }
            StateBinding::Strikethrough => state.checked = format(&|format| led(format).strikethrough),
            StateBinding::Wrap => state.checked = format(&|format| led(format).wrap),
            StateBinding::FontName => state.value = text(&|format| format.common.font_name.clone()),
            StateBinding::FontSize => state.value = text(&|format| format.common.font_size.clone()),
            StateBinding::NumberFormat(code) => {
                state.value = text(&|format| format.common.number_format.clone());
                if let Some(code) = code {
                    // A mixed selection has no one format, so it does not have this one.
                    state.checked = match &state.value {
                        Reading::Known(StateValue::Text(current)) => Reading::Known(current == code),
                        Reading::Mixed => Reading::Known(false),
                        Reading::Pending => Reading::Pending,
                        _ => Reading::Unsupported,
                    };
                }
            }
            StateBinding::Horizontal(_) | StateBinding::Vertical(_) | StateBinding::Orientation(_) => {
                let has = |format: &CellFormatFacts| match binding {
                    StateBinding::Horizontal(alignment) => led(format).horizontal.map(|current| current == *alignment),
                    StateBinding::Vertical(alignment) => led(format).vertical.map(|current| current == *alignment),
                    StateBinding::Orientation(to) => led(format).orientation.map(|current| current == *to),
                    _ => None,
                };
                state.checked = match format(&has) {
                    Reading::Mixed => Reading::Known(false),
                    reading => reading,
                };
            }
            StateBinding::Locked => state.checked = format(&|format| led(format).locked),
            StateBinding::Freeze => {
                state.checked = geometry(&|geometry| geometry.frozen_rows > 0 || geometry.frozen_columns > 0);
            }
            // The file states gridlines only when they are off.
            StateBinding::Gridlines => state.checked = geometry(&|geometry| geometry.show_grid_lines != Some(false)),
            StateBinding::Headings => state.checked = geometry(&|geometry| !geometry.hide_headings),
            StateBinding::FormulaBar => state.checked = Reading::Known(facts.formula_bar),
            StateBinding::AllNotes => state.checked = Reading::Known(facts.all_notes),
            StateBinding::CommentsPane => state.checked = Reading::Known(facts.comments_pane),
            StateBinding::WatchWindow => state.checked = Reading::Known(facts.watch_window),
            StateBinding::NavigationPane => state.checked = Reading::Known(facts.navigation_pane),
            StateBinding::FocusCell => state.checked = Reading::Known(facts.focus_cell),
            StateBinding::ObjectPicker => state.checked = Reading::Known(facts.object_picker),
            StateBinding::StaleValues => state.checked = Reading::Known(facts.format_stale_values),
            StateBinding::SheetProtected => {
                state.checked = Reading::Known(facts.sheet_protected);
                state.caption = facts.sheet_protected.then_some("Unprotect Sheet...");
            }
            StateBinding::StructureProtected => state.checked = Reading::Known(facts.structure_protected),
            StateBinding::Page(page) => {
                let settings = || match facts.geometry { Fact::Known(geometry) => geometry.page.as_deref(), _ => None };
                state.checked = Reading::of(&facts.geometry, || settings().and_then(|settings| page.checked(settings)));
                state.value = Reading::of(&facts.geometry, || settings().and_then(|settings| page.value(settings)));
                let fitted = settings().is_some_and(|settings| matches!(settings.scaling,
                    Some(PageScaling::FitTo { wide, tall }) if wide.is_some() || tall.is_some()));
                if *page == PageState::Scale && fitted && state.enabled {
                    state.enabled = false;
                    state.reason = Some("The printout is fitted to a number of pages.".into());
                }
            }
            StateBinding::Calculation(mode) => {
                state.checked = facts.calculation.map_or(Reading::Pending, |now| Reading::Known(now == *mode));
            }
            StateBinding::BorderTool(tool) => state.checked = Reading::Known(facts.border_tool == Some(*tool)),
            StateBinding::Sparkline(set) => match facts.sparkline {
                Some(_) if *set == SparklineState::Cells && facts.selected.is_some_and(|area| area.0 == area.1) => {
                    if state.enabled {
                        state.enabled = false;
                        state.reason = Some("Select more than one sparkline.".into());
                    }
                }
                Some(sparkline) => state.checked = set.checked(sparkline).map_or(Reading::Unsupported, Reading::Known),
                None if state.enabled => {
                    state.enabled = false;
                    state.reason = Some("Select a cell that holds a sparkline.".into());
                }
                None => {}
            },
            StateBinding::Pivot(set) => match (facts.pivot, set) {
                (Some(_), PivotState::Any) => {}
                (Some(_), PivotState::FieldList) => state.checked = Reading::Known(facts.pivot_fields),
                (Some(pivot), PivotState::Option(option)) => state.checked = Reading::Known(pivot.options.contains(option)),
                (Some(pivot), PivotState::Buttons) => state.checked = Reading::Known(pivot.settings.buttons),
                (Some(pivot), PivotState::FieldHeaders) => state.checked = Reading::Known(pivot.settings.field_headers),
                (Some(pivot), PivotState::Name) => state.value = Reading::Known(StateValue::Text(pivot.name.clone())),
                (None, _) if state.enabled => {
                    state.enabled = false;
                    state.reason = Some("Select a cell of a PivotTable.".into());
                }
                (None, _) => {}
            },
            StateBinding::Chart(set) => match facts.chart {
                Some(chart) => {
                    state.hidden = !set.offered(chart);
                    if *set == ChartState::Part {
                        state.value = Reading::Known(StateValue::Text(crate::chart_parts::name(chart, facts.chart_part)));
                    }
                    match set.checked(chart) {
                        Ok(checked) => state.checked = checked.map_or(Reading::Unsupported, Reading::Known),
                        Err(reason) if state.enabled => {
                            state.enabled = false;
                            state.reason = Some(reason.into());
                        }
                        Err(_) => {}
                    }
                }
                None if state.enabled => {
                    state.enabled = false;
                    state.reason = Some("Select one chart.".into());
                }
                None => {}
            },
            StateBinding::Table(shift) => {
                let offered = facts.selected.is_some_and(|selected| match facts.geometry {
                    Fact::Known(geometry) => geometry.table_bounds.iter().any(|table| match shift {
                        Some(shift) => shift.cells(selected, table).is_some(),
                        None => table.0.area().zip(selected.area()).is_some_and(|(table, selected)| table.contains(selected.first())),
                    }),
                    _ => false,
                });
                state.hidden = shift.is_some() && !offered;
                if !offered && state.enabled {
                    state.enabled = false;
                    state.reason = Some("Select cells of a table.".into());
                }
            }
            StateBinding::ObjectHeight | StateBinding::ObjectWidth => match facts.object_size {
                Some((height, width)) => {
                    let inches = if *binding == StateBinding::ObjectHeight { height } else { width };
                    state.value = inches.map_or(Reading::Mixed, |inches| Reading::Known(StateValue::Text(inches_text(inches))));
                }
                None if state.enabled => {
                    state.enabled = false;
                    state.reason = Some("Select an object.".into());
                }
                None => {}
            },
            StateBinding::TableName | StateBinding::TableOption(_) => {
                let table = match facts.geometry {
                    Fact::Known(geometry) => facts.selected.and_then(|selected| geometry.table_at(selected.0)),
                    _ => None,
                };
                let refused = match (binding, table) {
                    (_, None) => Some("Select a cell of a table."),
                    (StateBinding::TableOption(TableOption::FilterButton), Some(table))
                        if !table.options.contains(&TableOption::HeaderRow) => Some("The filter buttons stand in the header row."),
                    _ => None,
                };
                if let Some(reason) = refused.filter(|_| state.enabled) {
                    state.enabled = false;
                    state.reason = Some(reason.into());
                }
                match (binding, table) {
                    (StateBinding::TableOption(option), Some(table)) => state.checked = Reading::Known(table.options.contains(option)),
                    (StateBinding::TableName, Some(table)) => state.value = Reading::Known(StateValue::Text(table.name.clone())),
                    _ => {}
                }
            }
            StateBinding::Zoom => {
                state.value = Reading::of(&facts.geometry, || match facts.geometry {
                    Fact::Known(geometry) => Some(StateValue::Number(f64::from(geometry.zoom))),
                    _ => None,
                });
            }
        }
        state
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandError {
    Unknown(CommandId),
    /// The command exists and its condition does not hold here.
    NotNow(CommandId),
    /// The invocation's arguments are not what the command takes. Nothing ran.
    BadArguments(CommandId, String),
    /// The command ran and refused; the text is for the Strip.
    Refused(String),
}

/// One request to run a command. `args` is the command's own JSON, `null` when it takes none.
#[derive(Clone, Debug, PartialEq)]
pub struct Invocation {
    pub command: CommandId,
    pub args: serde_json::Value,
}

impl Invocation {
    pub fn of(command: CommandId) -> Self {
        Self {
            command,
            args: serde_json::Value::Null,
        }
    }
}

pub type Handler = Rc<dyn Fn(&Invocation) -> Result<(), String>>;

#[derive(Clone, Default)]
pub struct CommandTable {
    commands: BTreeMap<CommandId, (CommandSpec, Handler)>,
    /// Commands that only the program around the window can do, and that it has not registered.
    declared: BTreeSet<CommandId>,
}

/// Why a command that is only declared does nothing.
pub const NOT_IN_THIS_WINDOW: &str = "This window cannot do this.";

impl CommandTable {
    /// Makes a command known that the program around the window does, such as Save. A menu can name it in any
    /// window. It is refused until the program registers it, before this or after.
    pub fn declare(&mut self, spec: CommandSpec) {
        let id = spec.id.clone();
        if !self.commands.contains_key(&id) {
            self.register(spec, |_| Err(NOT_IN_THIS_WINDOW.into()));
            self.declared.insert(id);
        }
    }

    pub fn is_declared(&self, id: &CommandId) -> bool {
        self.declared.contains(id)
    }

    /// Registers a command. Registering an identity twice is a programming error: two owners of
    /// one command would make a key do different things depending on load order.
    pub fn register(
        &mut self,
        spec: CommandSpec,
        handler: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) {
        let id = spec.id.clone();
        let previous = self.commands.insert(id.clone(), (spec, Rc::new(handler)));
        assert!(self.declared.remove(&id) || previous.is_none(), "command {id} registered twice");
    }

    /// Registers a skin's named sequence. It runs its steps in order and stops at the first that
    /// refuses. Dispatch each step through the direct command route to check availability
    /// after the effects of the preceding steps.
    pub fn register_sequence(
        &mut self,
        id: &str,
        label: &str,
        steps: Vec<Invocation>,
        dispatch: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) -> Result<(), CommandError> {
        let id = CommandId::from(id);
        if !id.as_str().starts_with("skin.") || self.commands.contains_key(&id) {
            return Err(CommandError::Refused(format!("Invalid or duplicate skin command {id}")));
        }
        if let Some(step) = steps.iter().find(|step| {
            step.command.as_str().starts_with("skin.")
                || step.command.as_str().starts_with("studio.")
                || !self.commands.contains_key(&step.command)
        }) {
            return Err(CommandError::Unknown(step.command.clone()));
        }
        self.register(
            CommandSpec {
                id,
                label: Cow::Owned(label.to_owned()),
                enabled: When::parse("!view:classic").expect("a built-in condition parses"),
                state: None,
                about: About { scope: Scope::Skin, ..About::default() },
            },
            move |_| steps.iter().try_for_each(&dispatch),
        );
        Ok(())
    }

    /// Replaces the sequences one view document brings, or removes them with an empty list. Each can run only
    /// in that view, and they are found under the view's ID as the provider.
    pub fn set_view_sequences(
        &mut self,
        view: &ViewId,
        sequences: &[calc_skin::CommandSequence],
        dispatch: impl Fn(&Invocation) -> Result<(), String> + Clone + 'static,
    ) {
        self.remove_contributions(&view.0);
        for sequence in sequences {
            let steps: Vec<Invocation> = sequence.steps.iter()
                .map(|(command, args)| Invocation { command: CommandId::from(command.as_str()), args: args.clone() })
                .collect();
            let dispatch = dispatch.clone();
            self.register(
                CommandSpec {
                    id: CommandId::from(sequence.id.as_str()),
                    label: Cow::Owned(sequence.label.clone()),
                    enabled: When::view(&view.0),
                    state: None,
                    about: About { scope: Scope::Contribution(view.0.clone()), ..About::default() },
                },
                move |_| steps.iter().try_for_each(&dispatch),
            );
        }
    }

    /// Clear the manifest's commands before replacing the skin layer.
    pub fn clear_skin_sequences(&mut self) {
        self.commands.retain(|id, _| !id.as_str().starts_with("skin."));
    }

    pub fn spec(&self, id: &CommandId) -> Option<&CommandSpec> {
        self.commands.get(id).map(|(spec, _)| spec)
    }

    /// Names the Office controls a registered command stands for. False when there is no such command.
    pub fn set_office(&mut self, id: &CommandId, ids: Vec<Cow<'static, str>>) -> bool {
        match self.commands.get_mut(id) {
            Some((spec, _)) => {
                spec.about.office = ids;
                true
            }
            None => false,
        }
    }

    pub fn can_run(&self, id: &CommandId, context: &Context) -> bool {
        self.spec(id).is_some_and(|spec| spec.enabled.holds(context))
    }

    /// Every registered command once, in order of its ID, whether it can run now or not.
    pub fn iter(&self) -> impl Iterator<Item = &CommandSpec> {
        self.commands.values().map(|(spec, _)| spec)
    }

    /// The command an Office control ID stands for: the first, in order of ID, that names it.
    pub fn for_office(&self, id_mso: &str) -> Option<&CommandSpec> {
        self.iter().find(|spec| spec.about.office.iter().any(|id| id == id_mso))
    }

    /// Removes what a provider contributed, when it unloads. Returns how many commands went.
    pub fn remove_contributions(&mut self, provider: &str) -> usize {
        let before = self.commands.len();
        self.commands.retain(|_, (spec, _)| spec.about.scope != Scope::Contribution(provider.to_owned()));
        before - self.commands.len()
    }

    /// The table as it is exported, with each command's chords from `keymap`. Handlers stay here.
    pub fn describe(&self, keymap: &Keymap) -> Vec<CommandDescriptor> {
        self.iter()
            .map(|spec| CommandDescriptor {
                id: spec.id.as_str().to_owned(),
                label: spec.label.to_string(),
                args_schema: spec.about.args.schema(),
                defaults: spec.about.defaults.clone(),
                enabled_when: spec.enabled.text(),
                state_binding: spec.state.as_ref().map(StateBinding::key),
                id_mso: spec.about.office.iter().map(|id| id.to_string()).collect(),
                chords: keymap
                    .all()
                    .filter(|binding| binding.command == spec.id)
                    .map(|binding| ChordDescriptor {
                        chord: binding.chord.to_string(),
                        when: binding.when.text(),
                        layer: binding.layer.key(),
                    })
                    .collect(),
                scope: match &spec.about.scope {
                    Scope::BuiltIn => "built-in".into(),
                    Scope::Skin => "skin".into(),
                    Scope::Contribution(provider) => format!("contribution:{provider}"),
                },
                temporary: spec.about.scope.temporary(),
                capability: spec.about.capability.clone(),
                unavailable_owner: spec.about.unavailable_owner.as_ref().map(|owner| owner.to_string()),
            })
            .collect()
    }

    /// The one entry a key, a control and a sequence arrive at: the command exists, its condition holds and
    /// the arguments are what it takes. The handler comes back for the caller to run once the table is released.
    pub fn admit(&self, invocation: &Invocation, context: &Context) -> Result<Handler, CommandError> {
        let handler = self.handler(&invocation.command, context)?;
        let spec = self.spec(&invocation.command).expect("a command with a handler has a spec");
        spec.about
            .args
            .check(&invocation.args)
            .map_err(|reason| CommandError::BadArguments(invocation.command.clone(), reason))?;
        Ok(handler)
    }

    pub fn run(&self, invocation: &Invocation, context: &Context) -> Result<(), CommandError> {
        let handler = self.admit(invocation, context)?;
        handler(invocation).map_err(CommandError::Refused)
    }

    /// The command's handler, when it can run here. A caller that keeps the table behind a
    /// `RefCell` takes the handler out and releases the table before running it, so a command
    /// may register or run other commands.
    pub fn handler(&self, id: &CommandId, context: &Context) -> Result<Handler, CommandError> {
        let (spec, handler) = self
            .commands
            .get(id)
            .ok_or_else(|| CommandError::Unknown(id.clone()))?;
        if !spec.enabled.holds(context) {
            return Err(CommandError::NotNow(id.clone()));
        }
        Ok(handler.clone())
    }

    /// The commands that can run here whose label or identity contains every word of `text`,
    /// labels that start with the text first. An empty text lists them all.
    pub fn search(&self, text: &str, context: &Context) -> Vec<&CommandSpec> {
        let text = text.trim().to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut found: Vec<&CommandSpec> = self
            .commands
            .values()
            .map(|(spec, _)| spec)
            .filter(|spec| spec.enabled.holds(context))
            .filter(|spec| {
                let label = spec.label.to_lowercase();
                words
                    .iter()
                    .all(|word| label.contains(word) || spec.id.as_str().contains(word))
            })
            .collect();
        found.sort_by_key(|spec| {
            (
                !spec.label.to_lowercase().starts_with(&text),
                spec.label.to_lowercase(),
            )
        });
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const UNDO: CommandId = CommandId::new("edit.undo");
    const DOWN: CommandId = CommandId::new("grid.move-down");
    const NEXT_ISSUE: CommandId = CommandId::new("inspector.next-issue");
    const CLASSIC: CommandId = CommandId::new("view.classic");

    fn context(view: &str, mode: InputMode) -> Context {
        Context {
            view: ViewId(view.into()),
            mode,
            read_only: false,
            component: None,
            blocks: Vec::new(),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_press_is_spelled_as_onkey_has_it() {
        let keys = |key: &str, ctrl, shift, alt| {
            KeyInput { key: key.into(), ctrl, shift, alt, meta: false, alt_graph: false, composing: false }.excel_keys()
        };
        assert_eq!(keys("K", true, true, false), ["^+k"]);
        assert_eq!(keys("F7", true, true, false), ["^+{F7}"]);
        assert_eq!(keys("ArrowDown", false, false, true), ["%{DOWN}"]);
        assert_eq!(keys("Enter", false, false, false), ["{RETURN}"]);
        assert_eq!(keys("!", true, true, false), ["^+!", "^+1"]);
        assert_eq!(keys("+", true, false, false), ["^{+}"]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_a_printable_key_without_a_command_modifier_starts_a_draft() {
        assert_eq!(press("a", false, false).text(), Some("a"));
        assert_eq!(press("=", false, false).text(), Some("="));
        assert_eq!(press("é", false, false).text(), Some("é"));
        assert_eq!(press(" ", false, false).text(), Some(" "));
        assert_eq!(press(" ", true, false).chord(), Chord::parse("Ctrl+Space").unwrap());
        // A named key and a command chord type nothing.
        assert_eq!(press("Enter", false, false).text(), None);
        assert_eq!(press("z", true, false).text(), None);
        assert_eq!(press("q", false, true).text(), None);
        // AltGr arrives as Ctrl+Alt and types its character; composition belongs to the editor.
        let alt_graph = KeyInput {
            alt_graph: true,
            ..press("{", true, true)
        };
        assert_eq!(alt_graph.text(), Some("{"));
        let composing = KeyInput {
            composing: true,
            ..press("k", false, false)
        };
        assert_eq!(composing.text(), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_e65oi__a_block_condition_holds_in_any_view_that_places_the_block_and_in_no_other() {
        let grid = When::parse("block:grid && !editing").unwrap();
        assert_eq!(grid.text(), "block:grid && !editing");
        assert_eq!(grid, When::block("grid").and(When::parse("!editing").unwrap()));
        let mut classic = context("classic", InputMode::Ready);
        classic.blocks = vec!["grid".into(), "chart-sheet".into()];
        let mut custom = context("custom.ledger", InputMode::Ready);
        custom.blocks = vec!["grid".into()];
        let page_only = context("app", InputMode::Ready);
        assert!(grid.holds(&classic) && grid.holds(&custom));
        assert!(!grid.holds(&page_only), "a view that places no worksheet takes no worksheet command");
        assert!(When::parse("!block:grid").unwrap().holds(&page_only));
        assert_eq!(When::parse("block:").unwrap_err(), "unknown condition block:");

        // The same key may mean one thing with a worksheet and another without; two worksheet meanings clash.
        let mut keymap = Keymap::default();
        keymap.bind(Layer::View, When::block("grid"), "F2", CommandId::new("grid.edit-cell"));
        keymap.bind(Layer::View, When::parse("!block:grid").unwrap(), "F2", CommandId::new("app.edit-field"));
        assert!(!When::block("grid").overlaps(&When::parse("!block:grid").unwrap()));
        assert!(When::block("grid").overlaps(&When::view("classic")));
        let f2 = KeyInput { key: "F2".into(), alt: false, ctrl: false, shift: false, meta: false, alt_graph: false, composing: false };
        assert_eq!(keymap.resolve(&f2, &custom), Resolution::Command(CommandId::new("grid.edit-cell")));
        assert_eq!(keymap.resolve(&f2, &page_only), Resolution::Command(CommandId::new("app.edit-field")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_handler_taken_out_of_the_table_respects_the_commands_condition() {
        let mut table = CommandTable::default();
        table.register(
            CommandSpec {
                id: UNDO,
                label: "Undo".into(),
                enabled: When::parse("!editing").unwrap(),
                state: None,
                about: About::default(),
            },
            |_| Ok(()),
        );
        assert!(table.handler(&UNDO, &context("classic", InputMode::Ready)).is_ok());
        assert_eq!(
            table.handler(&UNDO, &context("classic", InputMode::Edit)).err(),
            Some(CommandError::NotNow(UNDO))
        );
        assert_eq!(
            table.handler(&DOWN, &context("classic", InputMode::Ready)).err(),
            Some(CommandError::Unknown(DOWN))
        );
    }

    fn press(key: &str, ctrl: bool, alt: bool) -> KeyInput {
        KeyInput {
            key: key.into(),
            ctrl,
            alt,
            shift: false,
            meta: false,
            alt_graph: false,
            composing: false,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_keyboard_component_takes_control_only_while_focused() {
        let mut keymap = keymap();
        keymap.bind(
            Layer::Component,
            When::component("inspector-dependencies").and(When::parse("!editing").unwrap()),
            "ArrowDown",
            NEXT_ISSUE,
        );
        let input = press("ArrowDown", false, false);
        let mut active = context("classic", InputMode::Ready);
        assert_eq!(keymap.resolve(&input, &active), Resolution::Command(DOWN));
        active.component = Some("inspector-dependencies".into());
        assert_eq!(keymap.resolve(&input, &active), Resolution::Command(NEXT_ISSUE));
        active.component = Some("other".into());
        assert_eq!(keymap.resolve(&input, &active), Resolution::Command(DOWN));
    }

    fn table(log: &Rc<RefCell<Vec<String>>>) -> CommandTable {
        let mut table = CommandTable::default();
        for (id, label, enabled) in [
            (UNDO, "Undo", When::parse("writable").unwrap()),
            (DOWN, "Move down", When::view("classic")),
            (NEXT_ISSUE, "Next issue", When::ALWAYS),
            (CLASSIC, "Show Classic view", When::ALWAYS),
        ] {
            let log = log.clone();
            let name = id.clone();
            table.register(
                CommandSpec {
                    id,
                    label: label.into(),
                    enabled,
                    state: None,
                    // The fixture's handler reads its argument.
                    about: About { args: Args::Any, ..About::default() },
                },
                move |call| {
                    if call.args == serde_json::json!("refuse") {
                        return Err("refused".into());
                    }
                    log.borrow_mut().push(name.to_string());
                    Ok(())
                },
            );
        }
        table
    }

    fn keymap() -> Keymap {
        let mut keymap = Keymap::default();
        keymap.bind(Layer::Safety, When::ALWAYS, "Ctrl+Z", UNDO);
        keymap.bind(Layer::Safety, When::ALWAYS, "Ctrl+Alt+1", CLASSIC);
        keymap.bind(
            Layer::View,
            When::parse("view:classic && mode:ready").unwrap(),
            "ArrowDown",
            DOWN,
        );
        keymap
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_chord_has_one_spelling() {
        let chord = Chord::parse("shift+CTRL+z").unwrap();
        assert_eq!(chord.to_string(), "Ctrl+Shift+Z");
        assert_eq!(Chord::parse("Esc").unwrap().key, "Escape");
        assert_eq!(Chord::parse("Ctrl++").unwrap().to_string(), "Ctrl++");
        assert_eq!(Chord::parse("Alt+F4").unwrap().key, "F4");
        assert!(Chord::parse("Hyper+Z").is_err());
        assert!(Chord::parse("Ctrl+").is_ok_and(|c| c.key == "+"));
        assert_eq!(press("z", true, false).chord(), Chord::parse("Ctrl+Z").unwrap());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_binding_applies_only_where_its_condition_holds() {
        let keymap = keymap();
        let ready = context("classic", InputMode::Ready);
        assert_eq!(
            keymap.resolve(&press("ArrowDown", false, false), &ready),
            Resolution::Command(DOWN)
        );
        for other in [
            context("classic", InputMode::Edit),
            context("notebook", InputMode::Ready),
        ] {
            assert_eq!(
                keymap.resolve(&press("ArrowDown", false, false), &other),
                Resolution::Unbound
            );
        }
        assert!(When::parse("view:classic && colour:red").is_err());
        assert!(When::parse("mode:flying").is_err());
        assert!(When::parse("!editing").unwrap().holds(&ready));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn alt_graph_text_and_composition_never_run_a_command() {
        let keymap = keymap();
        let ready = context("notebook", InputMode::Ready);
        let mut input = press("1", true, true);
        assert_eq!(keymap.resolve(&input, &ready), Resolution::Command(CLASSIC));
        input.alt_graph = true;
        input.key = "¹".into();
        assert_eq!(keymap.resolve(&input, &ready), Resolution::Text);
        let mut composing = press("z", true, false);
        composing.composing = true;
        assert_eq!(keymap.resolve(&composing, &ready), Resolution::Text);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_skin_binds_over_the_view_profile_and_never_over_a_safety_key() {
        let log = Rc::default();
        let commands = table(&log);
        let mut keymap = keymap();
        let skin = |when: &str, chord: &str, command: &str| KeyBinding {
            when: when.into(),
            chord: chord.into(),
            command: command.into(),
        };
        let errors = keymap
            .set_skin(
                &[
                    skin("view:classic", "Ctrl+Z", "inspector.next-issue"),
                    skin("view:classic", "Alt+Shift+X", "no.such.command"),
                    skin("mode:flying", "Hyper+X", "inspector.next-issue"),
                ],
                &commands,
            )
            .unwrap_err();
        assert_eq!(errors.len(), 4, "{errors:?}");
        assert!(errors.contains(&KeymapError::Protected(Chord::parse("Ctrl+Z").unwrap())));
        assert!(errors.contains(&KeymapError::UnknownCommand("no.such.command".into())));
        let ready = context("classic", InputMode::Ready);
        // A refused manifest changes nothing.
        assert_eq!(
            keymap.resolve(&press("z", true, false), &ready),
            Resolution::Command(UNDO)
        );

        keymap
            .set_skin(
                &[
                    skin("mode:ready", "ArrowDown", "inspector.next-issue"),
                    skin("mode:ready", "Alt+Shift+X", "inspector.next-issue"),
                ],
                &commands,
            )
            .unwrap();
        let down = press("ArrowDown", false, false);
        // Classic and a view document keep their own keys under any skin.
        for view in ["classic", "custom.ledger"] {
            let own = context(view, InputMode::Ready);
            assert!(keymap.resolve(&down, &own) != Resolution::Command(NEXT_ISSUE), "{view}");
        }
        assert_eq!(keymap.resolve(&down, &ready), Resolution::Command(DOWN));
        assert!(!keymap.chords_for(&DOWN, &ready).is_empty());
        let notebook = context("notebook", InputMode::Ready);
        assert_eq!(keymap.resolve(&down, &notebook), Resolution::Command(NEXT_ISSUE));
        assert_eq!(keymap.chords_for(&NEXT_ISSUE, &notebook).len(), 2);
        // Setting the skin again replaces the layer.
        keymap.set_skin(&[], &commands).unwrap();
        assert!(keymap.resolve(&down, &notebook) != Resolution::Command(NEXT_ISSUE));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_route_to_a_command_runs_the_same_handler_under_the_same_condition() {
        let log: Rc<RefCell<Vec<String>>> = Rc::default();
        let mut commands = table(&log);
        let classic = context("classic", InputMode::Ready);
        let notebook = context("notebook", InputMode::Ready);
        let mut locked = classic.clone();
        locked.read_only = true;

        commands.run(&Invocation::of(DOWN), &classic).unwrap();
        assert_eq!(
            commands.run(&Invocation::of(DOWN), &notebook),
            Err(CommandError::NotNow(DOWN))
        );
        assert_eq!(
            commands.run(&Invocation::of(UNDO), &locked),
            Err(CommandError::NotNow(UNDO))
        );
        assert_eq!(
            commands.run(&Invocation::of(CommandId::from("nope")), &classic),
            Err(CommandError::Unknown(CommandId::from("nope")))
        );
        assert_eq!(
            commands.run(
                &Invocation {
                    command: UNDO,
                    args: serde_json::json!("refuse")
                },
                &classic
            ),
            Err(CommandError::Refused("refused".into()))
        );

        let builtins = commands.clone();
        let sequence_context = classic.clone();
        commands
            .register_sequence(
                "skin.tidy",
                "Tidy",
                vec![Invocation::of(NEXT_ISSUE), Invocation::of(UNDO)],
                move |step| builtins.run(step, &sequence_context).map_err(|err| format!("{err:?}")),
            )
            .unwrap();
        assert_eq!(
            commands.register_sequence("skin.bad", "Bad", vec![Invocation::of("nope".into())], |_| Ok(())),
            Err(CommandError::Unknown("nope".into()))
        );
        log.borrow_mut().clear();
        commands
            .run(&Invocation::of("skin.tidy".into()), &notebook)
            .unwrap();
        assert_eq!(*log.borrow(), ["inspector.next-issue", "edit.undo"]);
        assert_eq!(commands.run(&Invocation::of("skin.tidy".into()), &classic), Err(CommandError::NotNow("skin.tidy".into())));

        let labels = |text: &str, context: &Context| -> Vec<String> {
            commands
                .search(text, context)
                .into_iter()
                .map(|spec| spec.label.to_string())
                .collect()
        };
        assert_eq!(labels("un", &classic), ["Undo"]);
        assert_eq!(labels("view show", &classic), ["Show Classic view"]);
        assert!(!labels("", &notebook).contains(&"Move down".to_owned()));
        assert!(!labels("", &locked).contains(&"Undo".to_owned()));
    }

    fn format_facts(common: calc_skin::CellFormatting) -> CellFormatFacts {
        CellFormatFacts {
            common,
            active: calc_skin::grid::Key(0, 0, 1, 1),
            sample: calc_skin::RawValue::Blank,
            sample_text: String::new(),
            custom_formats: Vec::new(),
            normal_font: ("Calibri".into(), "11".into()),
            date1904: false,
            merge_discards: false,
            merge_across_discards: false,
            active_format: None,
        }
    }

    fn geometry(frozen_rows: u32, zoom: u16, show_grid_lines: Option<bool>) -> WorksheetGeometry {
        serde_json::from_value(serde_json::json!({
            "rows": [], "columns": [], "default_row_height": 15.0, "default_column_width": 8.43,
            "default_digit_px": 7.0, "merges": [], "frozen_rows": frozen_rows, "frozen_columns": 0,
            "zoom": zoom, "show_grid_lines": show_grid_lines,
        }))
        .unwrap()
    }

    fn bound(id: &'static str, binding: StateBinding) -> CommandSpec {
        CommandSpec {
            id: CommandId::new(id),
            label: id.into(),
            enabled: When::parse("mode:ready && writable").unwrap(),
            state: Some(binding),
            about: About::default(),
        }
    }

    const OPEN: EditPermissions = EditPermissions { read_only: false, protected: false, entry: true, format: true };

    fn facts<'a>(format: Fact<&'a CellFormatFacts>, geometry: Fact<&'a WorksheetGeometry>, permissions: Fact<EditPermissions>) -> StateFacts<'a> {
        StateFacts { comments_pane: false, watch_window: false, navigation_pane: false, object_size: None, stamp: None, selection_seq: 7, format, geometry, permissions, selected: None, border_tool: None, calculation: None, sparkline: None, pivot: None, pivot_fields: false, chart: None, chart_part: None, all_notes: false, focus_cell: false, object_picker: false, format_stale_values: true, sheet_protected: false, structure_protected: false, formula_bar: true }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_28yxi__a_bound_command_reads_known_mixed_pending_and_unsupported_apart() {
        use calc_skin::CellFormatting;
        let ready = context("classic", InputMode::Ready);
        let bold = bound("grid.bold", StateBinding::Bold);
        let checked = |format| bold.state(&ready, &facts(format, Fact::Pending, Fact::Known(OPEN))).checked;
        let on = format_facts(CellFormatting { bold: Some(true), ..Default::default() });
        let off = format_facts(CellFormatting { bold: Some(false), ..Default::default() });
        let mixed = format_facts(CellFormatting::default());
        assert_eq!(checked(Fact::Known(&on)), Reading::Known(true));
        assert_eq!(checked(Fact::Known(&off)), Reading::Known(false));
        assert_eq!(checked(Fact::Known(&mixed)), Reading::Mixed);
        // The toggles follow the active cell where the host gives it, on a selection that is mixed.
        let mut led = mixed.clone();
        led.active_format = Some(Box::new(CellFormatting {
            bold: Some(true), italic: Some(true), wrap: Some(false),
            horizontal: Some(HorizontalAlignment::Center), ..Default::default()
        }));
        assert_eq!(checked(Fact::Known(&led)), Reading::Known(true));
        let of = |binding| {
            bound("grid.toggle", binding).state(&ready, &facts(Fact::Known(&led), Fact::Pending, Fact::Known(OPEN))).checked
        };
        assert_eq!(of(StateBinding::Italic), Reading::Known(true));
        assert_eq!(of(StateBinding::Wrap), Reading::Known(false));
        assert_eq!(of(StateBinding::Horizontal(HorizontalAlignment::Center)), Reading::Known(true));
        assert_eq!(of(StateBinding::Horizontal(HorizontalAlignment::Left)), Reading::Known(false));
        assert_eq!(checked(Fact::Pending), Reading::Pending);
        assert_eq!(checked(Fact::Unsupported), Reading::Unsupported);
        // The reading names the selection it is for, and a toggle has no value.
        let state = bold.state(&ready, &facts(Fact::Known(&on), Fact::Pending, Fact::Known(OPEN)));
        assert_eq!((state.selection_seq, state.enabled, &state.value, &state.reason), (7, true, &Reading::Unsupported, &None));

        // Each format binding reads its own property.
        let styled = format_facts(CellFormatting {
            italic: Some(true),
            underline: Some(UnderlineStyle::Single),
            strikethrough: Some(false),
            wrap: Some(true),
            font_name: Some("Aptos".into()),
            font_size: Some("10.5".into()),
            number_format: Some("0%".into()),
            horizontal: Some(HorizontalAlignment::Center),
            ..Default::default()
        });
        let read = |binding, format: &CellFormatFacts| {
            let state = bound("x", binding).state(&ready, &facts(Fact::Known(format), Fact::Pending, Fact::Known(OPEN)));
            (state.checked, state.value)
        };
        let text = |text: &str| Reading::Known(StateValue::Text(text.into()));
        assert_eq!(read(StateBinding::Italic, &styled), (Reading::Known(true), Reading::Unsupported));
        assert_eq!(read(StateBinding::Underline, &styled).0, Reading::Known(true));
        assert_eq!(read(StateBinding::Strikethrough, &styled).0, Reading::Known(false));
        assert_eq!(read(StateBinding::Wrap, &styled).0, Reading::Known(true));
        assert_eq!(read(StateBinding::FontName, &styled), (Reading::Unsupported, text("Aptos")));
        assert_eq!(read(StateBinding::FontSize, &styled).1, text("10.5"));
        assert_eq!(read(StateBinding::NumberFormat(None), &styled), (Reading::Unsupported, text("0%")));
        assert_eq!(read(StateBinding::NumberFormat(Some("0%".into())), &styled), (Reading::Known(true), text("0%")));
        assert_eq!(read(StateBinding::NumberFormat(Some("General".into())), &styled).0, Reading::Known(false));
        assert_eq!(read(StateBinding::Horizontal(HorizontalAlignment::Center), &styled).0, Reading::Known(true));
        assert_eq!(read(StateBinding::Horizontal(HorizontalAlignment::Left), &styled).0, Reading::Known(false));
        let turned = format_facts(CellFormatting {
            vertical: Some(VerticalAlignment::Top), orientation: Some(TextOrientation::Degrees(45)), locked: Some(true), ..Default::default()
        });
        assert_eq!(read(StateBinding::Vertical(VerticalAlignment::Top), &turned).0, Reading::Known(true));
        assert_eq!(read(StateBinding::Vertical(VerticalAlignment::Center), &turned).0, Reading::Known(false));
        assert_eq!(read(StateBinding::Orientation(TextOrientation::Degrees(45)), &turned).0, Reading::Known(true));
        assert_eq!(read(StateBinding::Orientation(TextOrientation::Stacked), &turned).0, Reading::Known(false));
        assert_eq!(read(StateBinding::Locked, &turned).0, Reading::Known(true));
        assert_eq!(StateBinding::Orientation(TextOrientation::Degrees(-90)).key(), "orientation:-90");
        // A mixed font has no name to show, which is not an empty name; a mixed selection is not left-aligned.
        assert_eq!(read(StateBinding::FontName, &mixed).1, Reading::Mixed);
        assert_eq!(read(StateBinding::NumberFormat(Some("0%".into())), &mixed), (Reading::Known(false), Reading::Mixed));
        assert_eq!(read(StateBinding::Horizontal(HorizontalAlignment::Left), &mixed).0, Reading::Known(false));

        // The sheet's view settings come from its geometry and need no format answer.
        let view = |binding, geometry: Fact<&WorksheetGeometry>| {
            let state = bound("x", binding).state(&ready, &facts(Fact::Unsupported, geometry, Fact::Pending));
            (state.checked, state.value)
        };
        let (plain, frozen) = (geometry(0, 100, None), geometry(2, 85, Some(false)));
        assert_eq!(view(StateBinding::Freeze, Fact::Known(&plain)).0, Reading::Known(false));
        assert_eq!(view(StateBinding::Freeze, Fact::Known(&frozen)).0, Reading::Known(true));
        assert_eq!(view(StateBinding::Gridlines, Fact::Known(&plain)).0, Reading::Known(true));
        assert_eq!(view(StateBinding::Gridlines, Fact::Known(&frozen)).0, Reading::Known(false));
        assert_eq!(view(StateBinding::Headings, Fact::Known(&plain)).0, Reading::Known(true));
        let bare = WorksheetGeometry { hide_headings: true, ..plain.clone() };
        assert_eq!(view(StateBinding::Headings, Fact::Known(&bare)).0, Reading::Known(false));
        assert_eq!(view(StateBinding::Zoom, Fact::Known(&frozen)).1, Reading::Known(StateValue::Number(85.0)));
        assert_eq!(view(StateBinding::Zoom, Fact::Pending), (Reading::Unsupported, Reading::Pending));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_28yxi__availability_follows_the_context_and_the_hosts_permissions() {
        let ready = context("classic", InputMode::Ready);
        let bold = bound("grid.bold", StateBinding::Bold);
        let zoom = bound("grid.zoom-in", StateBinding::Zoom);
        let with = |spec: &CommandSpec, context: &Context, permissions| {
            let state = spec.state(context, &facts(Fact::Pending, Fact::Pending, permissions));
            (state.enabled, state.reason)
        };
        let protected = EditPermissions { protected: true, entry: false, format: false, ..OPEN };
        let locked = EditPermissions { read_only: true, entry: false, format: false, ..OPEN };
        assert_eq!(with(&bold, &ready, Fact::Known(OPEN)), (true, None));
        // While the host has not said, and when it cannot say, the command stays available: the host checks the write.
        assert_eq!(with(&bold, &ready, Fact::Pending), (true, None));
        assert_eq!(with(&bold, &ready, Fact::Unsupported), (true, None));
        assert_eq!(with(&bold, &ready, Fact::Known(protected)), (false, Some(PROTECTED.into())));
        assert_eq!(with(&bold, &ready, Fact::Known(locked)), (false, Some("The workbook is read-only.".into())));
        // A view setting is not a cell format.
        assert_eq!(with(&zoom, &ready, Fact::Known(protected)), (true, None));
        // The command's own condition comes first, and says why.
        let editing = context("classic", InputMode::Edit);
        assert_eq!(with(&bold, &editing, Fact::Known(OPEN)), (false, Some("The command is not available here.".into())));
        let read_only = Context { read_only: true, ..ready.clone() };
        assert_eq!(with(&zoom, &read_only, Fact::Known(OPEN)), (false, Some("The workbook is read-only.".into())));
        // A command with no binding has no state beyond its condition.
        let plain = CommandSpec { state: None, ..bold.clone() };
        let state = plain.state(&ready, &facts(Fact::Pending, Fact::Pending, Fact::Known(protected)));
        assert_eq!((state.enabled, state.checked, state.value), (true, Reading::Unsupported, Reading::Unsupported));
    }

    fn plain(id: &'static str) -> CommandSpec {
        CommandSpec { id: CommandId::new(id), label: id.into(), enabled: When::ALWAYS, state: None, about: About::default() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_oqro6__arguments_are_checked_before_the_handler_at_the_one_entry() {
        use serde_json::json;
        let ran = Rc::new(std::cell::Cell::new(0));
        let mut table = CommandTable::default();
        let count = |ran: &Rc<std::cell::Cell<u32>>| {
            let ran = ran.clone();
            move |_: &Invocation| {
                ran.set(ran.get() + 1);
                Ok(())
            }
        };
        table.register(plain("a.none"), count(&ran));
        table.register(plain("a.any").args(Args::Any), count(&ran));
        table.register(plain("a.flag").args(Args::Schema(json!({ "type": "boolean" }))), count(&ran));
        let shape = json!({
            "type": ["null", "object"],
            "properties": { "to": { "type": "string", "enum": ["left", "right"] }, "count": { "type": "integer" } },
            "required": ["to"],
            "additionalProperties": false,
        });
        table.register(plain("a.move").args(Args::Schema(shape)), count(&ran));
        let ready = context("classic", InputMode::Ready);
        let run = |id: &'static str, args| table.run(&Invocation { command: CommandId::new(id), args }, &ready);
        let bad = |id: &'static str, reason: &str| Err(CommandError::BadArguments(CommandId::new(id), reason.into()));

        assert_eq!(run("a.none", json!(null)), Ok(()));
        assert_eq!(run("a.none", json!(true)), bad("a.none", "it takes no arguments"));
        assert_eq!(run("a.any", json!({ "x": [1, 2] })), Ok(()));
        assert_eq!(run("a.flag", json!(false)), Ok(()));
        assert_eq!(run("a.flag", json!("yes")), bad("a.flag", "arguments must be boolean"));
        assert_eq!(run("a.flag", json!(null)), bad("a.flag", "arguments must be boolean"));
        assert_eq!(run("a.move", json!(null)), Ok(()));
        assert_eq!(run("a.move", json!({ "to": "left", "count": 2 })), Ok(()));
        assert_eq!(run("a.move", json!({ "count": 2 })), bad("a.move", "arguments needs to"));
        assert_eq!(run("a.move", json!({ "to": "up" })), bad("a.move", "arguments.to is not one of the allowed values"));
        assert_eq!(run("a.move", json!({ "to": "left", "count": 1.5 })), bad("a.move", "arguments.count must be integer"));
        assert_eq!(run("a.move", json!({ "to": "left", "speed": 1 })), bad("a.move", "arguments has no member speed"));
        assert_eq!(run("a.move", json!([])), bad("a.move", "arguments must be null or object"));
        // Five good runs, and not one of the refused ones reached a handler.
        assert_eq!(ran.get(), 5);
        // The exported schema: null for none, an empty schema for any JSON.
        let keymap = Keymap::default();
        let schemas: Vec<_> = table.describe(&keymap).into_iter().map(|command| (command.id, command.args_schema)).collect();
        assert_eq!(schemas[0], ("a.any".to_owned(), json!({})));
        assert_eq!(schemas[1], ("a.flag".to_owned(), json!({ "type": "boolean" })));
        assert_eq!(schemas[3], ("a.none".to_owned(), json!(null)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_oqro6__the_table_lists_each_command_once_with_its_chords_scope_and_office_ids() {
        let mut table = CommandTable::default();
        let mut keymap = Keymap::default();
        let ok = |_: &Invocation| Ok(());
        let mut bold = bound("grid.bold", StateBinding::Bold);
        bold.about.office = vec!["Bold".into()];
        let mut heavy = plain("report.heavy");
        heavy.about.office = vec!["Bold".into(), "FontBold".into()];
        heavy.about.scope = Scope::Contribution("acme".into());
        heavy.about.unavailable_owner = Some("dc-x".into());
        table.register(heavy, ok);
        table.register(plain("view.map"), ok);
        table.register(bold, ok);
        keymap.bind(Layer::View, When::parse("view:classic && mode:ready && !editing").unwrap(), "Ctrl+b", CommandId::new("grid.bold"));
        keymap.bind(Layer::View, When::view("classic"), "Ctrl+2", CommandId::new("grid.bold"));
        table.register_sequence("skin.tidy", "Tidy", vec![Invocation::of(CommandId::new("grid.bold"))], |_| Ok(())).unwrap();

        let listed = table.describe(&keymap);
        assert_eq!(listed.iter().map(|command| command.id.as_str()).collect::<Vec<_>>(), ["grid.bold", "report.heavy", "skin.tidy", "view.map"]);
        assert_eq!(table.iter().count(), 4);
        let bold = &listed[0];
        assert_eq!(bold.enabled_when, "mode:ready && writable");
        assert_eq!(bold.state_binding.as_deref(), Some("bold"));
        assert_eq!(bold.id_mso, ["Bold"]);
        assert_eq!(
            bold.chords,
            [
                ChordDescriptor { chord: "Ctrl+B".into(), when: "view:classic && mode:ready && !editing".into(), layer: "view" },
                ChordDescriptor { chord: "Ctrl+2".into(), when: "view:classic".into(), layer: "view" },
            ]
        );
        assert_eq!((bold.scope.as_str(), bold.temporary), ("built-in", false));
        assert_eq!((listed[1].scope.as_str(), listed[1].temporary, listed[1].unavailable_owner.as_deref()), ("contribution:acme", true, Some("dc-x")));
        assert_eq!((listed[2].scope.as_str(), listed[2].temporary, listed[2].enabled_when.as_str()), ("skin", true, "!view:classic"));
        assert!(listed[3].id_mso.is_empty() && listed[3].chords.is_empty());
        // The JSON has the Office spelling, and nothing of a handler.
        let json = serde_json::to_value(&listed[0]).unwrap();
        assert_eq!(json["idMso"], serde_json::json!(["Bold"]));
        assert_eq!(json.as_object().unwrap().len(), 12);

        // Two commands name Bold: the first in order of ID stands for it.
        assert_eq!(table.for_office("Bold").map(|spec| spec.id.as_str()), Some("grid.bold"));
        assert_eq!(table.for_office("FontBold").map(|spec| spec.id.as_str()), Some("report.heavy"));
        assert!(table.for_office("Italic").is_none());
        // What a provider or a skin added goes with it.
        assert_eq!(table.remove_contributions("acme"), 1);
        assert_eq!(table.remove_contributions("acme"), 0);
        table.clear_skin_sequences();
        assert_eq!(table.iter().map(|spec| spec.id.as_str()).collect::<Vec<_>>(), ["grid.bold", "view.map"]);
        assert!(table.for_office("FontBold").is_none());
    }

    /// Native-only: a panic is the visible failure, and the browser test runner cannot expect one.
    #[test]
    #[should_panic(expected = "command grid.bold registered twice")]
    fn dc_oqro6__a_second_registration_of_one_id_fails_loudly() {
        let mut table = CommandTable::default();
        table.register(plain("grid.bold"), |_| Ok(()));
        table.register(plain("grid.bold"), |_| Ok(()));
    }
}
