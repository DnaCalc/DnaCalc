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

use calc_skin::{
    CellFormatFacts, EditPermissions, HorizontalAlignment, KeyBinding, Stamp, UnderlineStyle, ViewId, WorksheetGeometry,
};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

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
}

/// A condition on the context: a conjunction of `view:<id>`, `mode:<mode>`, `editing`, `writable`
/// and their negations with `!`. The skin manifest writes it as `view:classic && mode:ready`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct When(Vec<(bool, Atom)>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Atom {
    View(ViewId),
    Component(String),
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
        for (_, atom) in self.0.iter().chain(&other.0) {
            match atom {
                Atom::View(view) => views.push(view.clone()),
                Atom::Component(component) => components.push(Some(component.clone())),
                _ => {}
            }
        }
        views.into_iter().any(|view| {
            InputMode::ALL.into_iter().any(|mode| {
                [false, true].into_iter().any(|read_only| {
                    components.iter().any(|component| {
                        let context = Context { view: view.clone(), mode, read_only, component: component.clone() };
                        self.holds(&context) && other.holds(&context)
                    })
                })
            })
        })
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
    key_tips: Option<(ViewId, &'static [KeyTip])>,
}

/// One entry in the active view's Deck profile. Paths hold space-delimited key names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyTip {
    pub path: &'static str,
    pub label: &'static str,
    pub action: KeyTipAction,
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyTipAction {
    Group,
    Command(&'static str),
    /// Runs a command while keeping the next keys available on this path.
    CommandGroup(&'static str),
    /// Resolve this numbered tip through the same binding as Alt plus its digit.
    QuickAccess,
    NotModelled { owner: &'static str },
}

impl KeyTip {
    pub fn key(self) -> &'static str {
        self.path.rsplit(' ').next().expect("a tip contains a key")
    }
}

impl Keymap {
    pub fn set_key_tips(&mut self, view: ViewId, tips: &'static [KeyTip]) {
        self.key_tips = Some((view, tips));
    }

    pub fn key_tips(&self, view: &ViewId) -> &'static [KeyTip] {
        self.key_tips
            .as_ref()
            .filter(|(owner, _)| owner == view)
            .map_or(&[], |(_, tips)| *tips)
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

    /// Replaces the skin layer with a manifest's bindings. Every problem is reported and nothing
    /// is applied unless all bindings are valid.
    pub fn set_skin(
        &mut self,
        bindings: &[KeyBinding],
        commands: &CommandTable,
    ) -> Result<(), Vec<KeymapError>> {
        let (parsed, mut errors) = Self::parse_skin_bindings(bindings);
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
        let (_, errors) = Self::parse_skin_bindings(bindings);
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn parse_skin_bindings(bindings: &[KeyBinding]) -> (Vec<Binding>, Vec<KeymapError>) {
        // These keys must remain reachable even when a particular view hasn't mounted.
        const RESERVED: &[&str] = &[
            "Esc", "Ctrl+Z", "Ctrl+Y", "F4", "Ctrl+Enter", "Alt+Q", "Ctrl+Alt+1", "Alt+Shift+1"
        ];
        let reserved: Vec<_> = RESERVED.iter().map(|key| Chord::parse(key).expect("built-in chord")).collect();
        let flash_fill = Chord::parse("Ctrl+E").expect("built-in chord");
        let classic_ready = When::parse("view:classic && mode:ready").expect("built-in context");
        let mut errors = Vec::new();
        let mut parsed: Vec<Binding> = Vec::new();
        for binding in bindings {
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
                    errors.push(KeymapError::Protected(chord));
                }
                (Ok(chord), Ok(when))
                    if (chord == flash_fill && when.overlaps(&classic_ready))
                        || parsed.iter().any(|other| other.chord == chord && other.when.overlaps(&when)) =>
                {
                    errors.push(KeymapError::Collision(chord));
                }
                (Ok(chord), Ok(when)) => {
                    parsed.push(Binding {
                        layer: Layer::Skin,
                        when,
                        chord,
                        command: CommandId::from(binding.command.as_str()),
                    });
                }
                (chord, when) => errors.extend(chord.err().into_iter().chain(when.err())),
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
        self.bindings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.layer >= from && b.chord == *chord && b.when.holds(context))
            .filter(|(_, b)| {
                from > Layer::Skin
                    || b.layer != Layer::View
                    || !self.bindings.iter().any(|skin| {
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
            .bindings
            .iter()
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

    /// The chords where the skin makes the view's own profile do something else
    /// ("Departs from Excel in 2 keys").
    pub fn departures(&self, context: &Context) -> Vec<Chord> {
        let mut chords: Vec<Chord> = self
            .bindings
            .iter()
            .filter(|binding| binding.layer == Layer::View && binding.when.holds(context))
            .filter(|binding| {
                let chord = &binding.chord;
                let original = self
                    .lookup(chord, context, Layer::View)
                    .map(|binding| &binding.command);
                let active = self
                    .lookup(chord, context, Layer::Skin)
                    .map(|binding| &binding.command);
                original != active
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
    /// Checked when the sheet has frozen panes.
    Freeze,
    Gridlines,
    Zoom,
}

impl StateBinding {
    /// The command changes cell formats, so it needs the selection's format permission.
    pub fn formats(&self) -> bool {
        !matches!(self, Self::Freeze | Self::Gridlines | Self::Zoom)
    }
}

/// One reading of a command's state. `Mixed` and `Pending` are not false and not blank: a control shows them
/// as such (an indeterminate toggle, an empty box that is not "General").
#[derive(Clone, Debug, PartialEq)]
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

#[derive(Clone, Debug, PartialEq)]
pub enum StateValue {
    Text(String),
    Number(f64),
}

/// What every surface shows for one command now.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandState {
    /// The command would run if asked now. The same reading is taken again when it is dispatched.
    pub enabled: bool,
    pub checked: Reading<bool>,
    pub value: Reading<StateValue>,
    /// Why the command is not enabled, for a tooltip or the Strip.
    pub reason: Option<String>,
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
}

pub const PROTECTED: &str = "The cells are protected.";

impl CommandSpec {
    /// The command's state for `context` and `facts`. A command that formats is not enabled once the host has
    /// said the selection cannot be formatted; while that answer is pending it stays enabled, and the host
    /// refuses the write itself.
    pub fn state(&self, context: &Context, facts: &StateFacts) -> CommandState {
        let mut state = CommandState {
            enabled: self.enabled.holds(context),
            checked: Reading::Unsupported,
            value: Reading::Unsupported,
            reason: None,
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
            StateBinding::Bold => state.checked = format(&|format| format.common.bold),
            StateBinding::Italic => state.checked = format(&|format| format.common.italic),
            StateBinding::Underline => {
                state.checked = format(&|format| format.common.underline.map(|style| style != UnderlineStyle::None));
            }
            StateBinding::Strikethrough => state.checked = format(&|format| format.common.strikethrough),
            StateBinding::Wrap => state.checked = format(&|format| format.common.wrap),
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
            StateBinding::Horizontal(alignment) => {
                state.checked = match format(&|format| format.common.horizontal.map(|current| current == *alignment)) {
                    Reading::Mixed => Reading::Known(false),
                    reading => reading,
                };
            }
            StateBinding::Freeze => {
                state.checked = geometry(&|geometry| geometry.frozen_rows > 0 || geometry.frozen_columns > 0);
            }
            // The file states gridlines only when they are off.
            StateBinding::Gridlines => state.checked = geometry(&|geometry| geometry.show_grid_lines != Some(false)),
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
}

impl CommandTable {
    /// Registers a command. Registering an identity twice is a programming error: two owners of
    /// one command would make a key do different things depending on load order.
    pub fn register(
        &mut self,
        spec: CommandSpec,
        handler: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) {
        let id = spec.id.clone();
        let previous = self.commands.insert(id.clone(), (spec, Rc::new(handler)));
        assert!(previous.is_none(), "command {id} registered twice");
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
                enabled: When::ALWAYS,
                state: None,
            },
            move |_| steps.iter().try_for_each(&dispatch),
        );
        Ok(())
    }

    /// Clear the manifest's commands before replacing the skin layer.
    pub fn clear_skin_sequences(&mut self) {
        self.commands.retain(|id, _| !id.as_str().starts_with("skin."));
    }

    pub fn spec(&self, id: &CommandId) -> Option<&CommandSpec> {
        self.commands.get(id).map(|(spec, _)| spec)
    }

    pub fn can_run(&self, id: &CommandId, context: &Context) -> bool {
        self.spec(id).is_some_and(|spec| spec.enabled.holds(context))
    }

    pub fn run(&self, invocation: &Invocation, context: &Context) -> Result<(), CommandError> {
        let handler = self.handler(&invocation.command, context)?;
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
        }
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
    fn a_handler_taken_out_of_the_table_respects_the_commands_condition() {
        let mut table = CommandTable::default();
        table.register(
            CommandSpec {
                id: UNDO,
                label: "Undo".into(),
                enabled: When::parse("!editing").unwrap(),
                state: None,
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
        assert!(keymap.departures(&ready).is_empty());

        keymap
            .set_skin(
                &[
                    skin("view:classic && mode:ready", "ArrowDown", "inspector.next-issue"),
                    skin("view:classic", "Alt+Shift+X", "inspector.next-issue"),
                ],
                &commands,
            )
            .unwrap();
        assert_eq!(
            keymap.resolve(&press("ArrowDown", false, false), &ready),
            Resolution::Command(NEXT_ISSUE)
        );
        // Only the chord the profile already used is a departure.
        assert_eq!(keymap.departures(&ready), [Chord::parse("ArrowDown").unwrap()]);
        assert!(keymap.chords_for(&DOWN, &ready).is_empty());
        assert_eq!(keymap.chords_for(&NEXT_ISSUE, &ready).len(), 2);
        // Setting the skin again replaces the layer.
        keymap.set_skin(&[], &commands).unwrap();
        assert_eq!(
            keymap.resolve(&press("ArrowDown", false, false), &ready),
            Resolution::Command(DOWN)
        );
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
            .run(&Invocation::of("skin.tidy".into()), &classic)
            .unwrap();
        assert_eq!(*log.borrow(), ["inspector.next-issue", "edit.undo"]);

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
        }
    }

    const OPEN: EditPermissions = EditPermissions { read_only: false, protected: false, entry: true, format: true };

    fn facts<'a>(format: Fact<&'a CellFormatFacts>, geometry: Fact<&'a WorksheetGeometry>, permissions: Fact<EditPermissions>) -> StateFacts<'a> {
        StateFacts { stamp: None, selection_seq: 7, format, geometry, permissions }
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
}
