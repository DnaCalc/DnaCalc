//! The Office CommandBars object model used by workbook macros and the native COM projection.
//!
//! What Excel's own bars hold, and how the members answer, is what Excel 16.0.20729 said (`data/command-bars.tsv` and
//! tests/fixtures/ordinary-macros/command_bars.txt of calc-host-vba).

use crate::{
    AutoError, AutoValue, Call, Descriptor, InterfaceId, InvokeKind, ObjectKey, ObjectRef,
};
use calc_value::ExcelText;
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, VecDeque};
use std::sync::LazyLock;

type Reply = Result<AutoValue, AutoError>;
const BAR_LIST: u64 = 1;
/// `CommandBars("Ribbon")`, which goes only by its name: the collection doesn't count it.
const RIBBON: u64 = 2;
/// `CommandBars("Ribbon").Controls(1)`.
const RIBBON_CONTROL: u64 = 4;
/// The owner of what an add-in made, or of its macro: it belongs to no workbook, and stays when one closes.
pub const NO_WORKBOOK: u64 = 0;
/// The Cell context menu commands that filter using the active cell.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SelectedCellFilter {
    /// Match the cell's value.
    Value,
    /// Match its fill colour.
    Fill,
    /// Match its font colour.
    Font,
}

const CELL_FILTER_CONTROLS: [(i32, SelectedCellFilter); 3] =
    [(12_232, SelectedCellFilter::Value), (12_233, SelectedCellFilter::Fill), (12_234, SelectedCellFilter::Font)];
const CUSTOM_CONTROL_ID: i32 = 1;
const BAD_INDEX: i32 = 0x8002_000b_u32 as i32;
const BAD_ARGUMENT: i32 = 0x8007_0057_u32 as i32;
const FAILED: i32 = 0x8000_4005_u32 as i32;
const BUTTON_CAPTION: i32 = 2;
const BUTTON_DOWN: i32 = -1;
const CONTROL_COMBO: i32 = 4;
const CONTROL_POPUP: i32 = 10;
/// The most characters of a caption. 300 are refused.
const LONGEST_TEXT: usize = 255;
const BAR_FLOATING: i32 = 4;
const BAR_POPUP: i32 = 5;
/// `Protection` of a shortcut menu that a macro made.
const POPUP_PROTECTION: i32 = 22;
const BAR_MENU: i32 = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bars,
    Bar,
    Controls,
    Popup,
    Button,
    Combo,
    /// A control of no other kind: the one that the ribbon's bar holds.
    Plain,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Bars => "_CommandBars",
            Self::Bar => "CommandBar",
            Self::Controls => "CommandBarControls",
            Self::Popup => "CommandBarPopup",
            Self::Button => "_CommandBarButton",
            Self::Combo => "_CommandBarComboBox",
            Self::Plain => "CommandBarControl",
        }
    }

    fn control_type(self) -> Option<i32> {
        match self {
            Self::Button => Some(1),
            Self::Popup => Some(CONTROL_POPUP),
            Self::Combo => Some(CONTROL_COMBO),
            _ => None,
        }
    }

    fn interface(self) -> InterfaceId {
        Descriptor::get()
            .id(self.name())
            .expect("Office command bar interface")
    }
}

/// The choices of a box and the text in it.
struct Choices {
    items: Vec<ExcelText>,
    /// The chosen item, from 1. 0: none, or the text was typed.
    chosen: i32,
    text: ExcelText,
    lines: i32,
    width: i32,
    headers: i32,
}

struct Entry {
    kind: Kind,
    /// Its number as a kind of control, where `kind` stands for several.
    control_type: Option<i32>,
    choices: Option<Box<Choices>>,
    parent: Option<u64>,
    children: Vec<u64>,
    controls: Option<u64>,
    /// `CommandBarPopup.CommandBar`: the menu that a popup control opens, holding the same controls.
    menu: Option<u64>,
    owner: Option<u64>,
    builtin: bool,
    builtin_id: Option<i32>,
    caption: ExcelText,
    action: ExcelText,
    tag: ExcelText,
    tooltip: ExcelText,
    description: ExcelText,
    shortcut: ExcelText,
    parameter: ExcelText,
    /// `msoButtonDown` (-1), `msoButtonUp` (0) or `msoButtonMixed` (2).
    pressed: i32,
    visible: bool,
    enabled: bool,
    /// A macro hid it or turned it off, whatever Excel shows of it by itself.
    hidden: bool,
    off: bool,
    /// A macro began a group at Excel's own entry, which had none.
    lined: bool,
    priority: i32,
    help: (ExcelText, i32),
    begin_group: bool,
    face: i32,
    style: i32,
    position: i32,
    menu_bar: bool,
    /// Where macros say that it stands and how large it is.
    numbers: BTreeMap<String, i32>,
}

impl Entry {
    fn new(kind: Kind, parent: Option<u64>, owner: Option<u64>) -> Self {
        Self {
            kind,
            control_type: kind.control_type(),
            choices: (kind == Kind::Combo).then(|| Box::new(Choices { items: Vec::new(), chosen: 0, text: words(""), lines: 0, width: 0, headers: -1 })),
            parent,
            children: Vec::new(),
            controls: None,
            menu: None,
            owner,
            builtin: false,
            builtin_id: None,
            caption: words(""),
            action: words(""),
            tag: words(""),
            tooltip: words(""),
            description: words(""),
            shortcut: words(""),
            parameter: words(""),
            pressed: 0,
            visible: true,
            enabled: true,
            hidden: false,
            off: false,
            lined: false,
            priority: 3,
            help: (words(""), 0),
            begin_group: false,
            face: i32::from(kind == Kind::Button),
            style: 0,
            position: BAR_FLOATING,
            menu_bar: false,
            numbers: BTreeMap::new(),
        }
    }

    /// A macro turned Excel's own entry off, or hid it.
    fn turned(&self) -> bool {
        self.builtin && (self.hidden || self.off || self.lined)
    }

    /// Is as Excel has it: its caption, its number, its picture.
    fn built_in(mut self, own: &BuiltIn) -> Self {
        self.builtin = true;
        self.builtin_id = Some(own.id);
        self.control_type = Some(own.control_type);
        self.caption = words(own.caption);
        self.face = own.id;
        self
    }
}

#[derive(Clone, Copy)]
struct OpenPopup {
    bar: u64,
    token: u64,
    at: (Option<i32>, Option<i32>),
}

struct State {
    entries: BTreeMap<u64, Entry>,
    next: u64,
    popup: Option<OpenPopup>,
    /// Grows with every change that a menu on the screen can show.
    revision: u64,
    /// The button whose macro runs now.
    action_control: Option<u64>,
}

impl State {
    fn insert(&mut self, entry: Entry) -> u64 {
        let token = self.new_token();
        self.entries.insert(token, entry);
        token
    }

    fn new_token(&mut self) -> u64 {
        let token = self.next;
        self.next = self
            .next
            .checked_add(1)
            .expect("command bar tokens exhausted");
        token
    }

    fn object(&self, token: u64) -> Result<ObjectRef, AutoError> {
        let entry = self.entries.get(&token).ok_or(AutoError::Disconnected)?;
        Ok(ObjectRef::new(
            entry.kind.interface(),
            ObjectKey::Host(token),
        ))
    }

    fn controls(&mut self, token: u64) -> Result<u64, AutoError> {
        let entry = self.entries.get(&token).ok_or(AutoError::Disconnected)?;
        if let Some(controls) = entry.controls {
            return Ok(controls);
        }
        let controls = self.insert(Entry::new(Kind::Controls, Some(token), entry.owner));
        self.entries.get_mut(&token).unwrap().controls = Some(controls);
        Ok(controls)
    }

    /// The menu of a popup control as a command bar.
    fn menu_of(&mut self, popup: u64) -> Result<u64, AutoError> {
        let controls = self.controls(popup)?;
        let entry = &self.entries[&popup];
        if let Some(menu) = entry.menu {
            return Ok(menu);
        }
        let mut menu = Entry::new(Kind::Bar, Some(popup), entry.owner);
        menu.builtin = entry.builtin;
        menu.caption = if entry.builtin { words(&plain_caption(&entry.caption.to_string_lossy())) } else { words(&format!("Custom Popup {popup}")) };
        menu.position = BAR_POPUP;
        menu.controls = Some(controls);
        let menu = self.insert(menu);
        self.entries.get_mut(&popup).unwrap().menu = Some(menu);
        Ok(menu)
    }

    /// The menu, one of a popup control, that goes by this name where no bar does.
    fn menu_named(&self, name: &AutoValue) -> Option<u64> {
        let name = without_keys(&name.as_text()?);
        let is = |caption: &ExcelText| without_keys(&caption.to_string_lossy()).eq_ignore_ascii_case(&name);
        if self.entries[&BAR_LIST].children.iter().any(|bar| is(&self.entries[bar].caption)) {
            return None;
        }
        let known = |popup: &Entry| match popup.menu {
            Some(menu) => is(&self.entries[&menu].caption),
            None => popup.builtin && is(&popup.caption),
        };
        self.entries.iter().find(|(_, entry)| entry.kind == Kind::Popup && known(entry)).map(|(&token, _)| token)
    }

    fn entry_at(&self, parent: u64, index: &AutoValue) -> Result<u64, AutoError> {
        let children = &self
            .entries
            .get(&parent)
            .ok_or(AutoError::Disconnected)?
            .children;
        let caption = index.as_text().map(|caption| without_keys(&caption));
        let named = caption.is_some();
        let found = if let Some(caption) = caption {
            children.iter().copied().find(|child| {
                without_keys(&self.entries[child].caption.to_string_lossy()).eq_ignore_ascii_case(&caption)
            })
        } else {
            integer(index)?
                .checked_sub(1)
                .and_then(|index| children.get(index as usize))
                .copied()
        };
        found.ok_or(AutoError::Status(if named { BAD_ARGUMENT } else { BAD_INDEX }))
    }

    fn place(&self, parent: u64, before: &AutoValue) -> Result<usize, AutoError> {
        let entries = &self.entries.get(&parent).ok_or(AutoError::Disconnected)?.children;
        if missing(before) {
            return Ok(entries.len());
        }
        let index = integer(before)?;
        if index < 1 || index as usize > entries.len() + 1 {
            return Err(AutoError::Status(BAD_ARGUMENT));
        }
        Ok(index as usize - 1)
    }

    fn add(&mut self, parent: u64, entry: Entry, before: &AutoValue) -> Result<u64, AutoError> {
        let position = self.place(parent, before)?;
        let token = self.insert(entry);
        self.entries.get_mut(&parent).unwrap().children.insert(position, token);
        Ok(token)
    }

    /// Where `Move` and `Copy` put a control: the list of the bar `bar`, or its own, and the place in it.
    fn target_of(&mut self, token: u64, bar: &AutoValue, before: &AutoValue) -> Result<(u64, usize), AutoError> {
        let parent = match bar {
            bar if missing(bar) => self.entries[&token].parent.ok_or(AutoError::Disconnected)?,
            AutoValue::Object(ObjectRef { key: ObjectKey::Host(bar), .. }) if self.entries.get(bar).is_some_and(|bar| bar.kind == Kind::Bar) => self.controls(*bar)?,
            _ => return Err(AutoError::Status(BAD_ARGUMENT)),
        };
        Ok((parent, self.place(parent, before)?))
    }

    fn move_control(&mut self, token: u64, bar: &AutoValue, before: &AutoValue) -> Result<(), AutoError> {
        let (parent, mut place) = self.target_of(token, bar, before)?;
        let from = self.entries[&token].parent.ok_or(AutoError::Disconnected)?;
        let siblings = &mut self.entries.get_mut(&from).ok_or(AutoError::Disconnected)?.children;
        let at = siblings.iter().position(|known| *known == token).ok_or(AutoError::Disconnected)?;
        siblings.remove(at);
        if from == parent && at < place {
            place -= 1;
        }
        self.entries.get_mut(&parent).unwrap().children.insert(place, token);
        let entry = self.entries.get_mut(&token).unwrap();
        entry.parent = Some(parent);
        entry.begin_group &= place > 0;
        Ok(())
    }

    /// A copy of the control `token`, with what its menu holds.
    fn copy_control(&mut self, token: u64, parent: u64, place: usize) -> Result<u64, AutoError> {
        let from = &self.entries[&token];
        let copy = Entry {
            control_type: from.control_type,
            choices: from.choices.as_ref().map(|choices| Box::new(Choices { items: choices.items.clone(), text: choices.text.clone(), ..**choices })),
            builtin: from.builtin,
            builtin_id: from.builtin_id,
            caption: from.caption.clone(),
            action: from.action.clone(),
            tag: from.tag.clone(),
            tooltip: from.tooltip.clone(),
            description: from.description.clone(),
            shortcut: from.shortcut.clone(),
            parameter: from.parameter.clone(),
            pressed: from.pressed,
            visible: from.visible,
            enabled: from.enabled,
            hidden: from.hidden,
            off: from.off,
            priority: from.priority,
            help: from.help.clone(),
            begin_group: from.begin_group && place > 0,
            face: from.face,
            style: from.style,
            ..Entry::new(from.kind, Some(parent), from.owner)
        };
        let held = from.controls.map(|controls| self.entries[&controls].children.clone()).unwrap_or_default();
        let new = self.insert(copy);
        self.entries.get_mut(&parent).unwrap().children.insert(place, new);
        if !held.is_empty() {
            let controls = self.controls(new)?;
            for (at, child) in held.into_iter().enumerate() {
                self.copy_control(child, controls, at)?;
            }
        }
        Ok(new)
    }

    /// Puts one of Excel's own controls, or all of a bar, back as Excel has it.
    fn reset(&mut self, token: u64) {
        if self.entries[&token].kind == Kind::Bar {
            let children = self.entries[&token].controls.map(|controls| self.entries[&controls].children.clone()).unwrap_or_default();
            for child in children {
                if self.entries[&child].builtin_id.is_some() { self.reset(child) } else { self.remove(child) }
            }
            return;
        }
        let entry = self.entries.get_mut(&token).unwrap();
        let Some(own) = entry.builtin_id.and_then(built_in) else { return };
        entry.builtin = true;
        entry.caption = words(own.caption);
        entry.face = own.id;
        entry.action = words("");
        entry.tooltip = words("");
        // What Excel shows of it by itself depends on the cell, so what a macro hid or turned off comes back.
        entry.visible |= std::mem::take(&mut entry.hidden);
        entry.enabled |= std::mem::take(&mut entry.off);
        entry.begin_group &= !std::mem::take(&mut entry.lined);
    }

    fn remove(&mut self, token: u64) {
        let mut pending = vec![token];
        while let Some(token) = pending.pop() {
            let Some(entry) = self.entries.remove(&token) else {
                continue;
            };
            if let Some(parent) = entry.parent.and_then(|id| self.entries.get_mut(&id)) {
                parent.children.retain(|child| *child != token);
            }
            pending.extend(entry.controls);
            pending.extend(entry.menu);
            pending.extend(entry.children);
            if self.popup.is_some_and(|popup| popup.bar == token) {
                self.popup = None;
            }
        }
    }

    fn access(&self, token: u64) -> Result<Option<u64>, AutoError> {
        let mut opening = None;
        let mut next = Some(token);
        while let Some(token) = next {
            let entry = self.entries.get(&token).ok_or(AutoError::Disconnected)?;
            let visible = if entry.kind == Kind::Bar && entry.position == BAR_POPUP && entry.builtin && self.popup.is_none_or(|popup| popup.bar != token) {
                // One of Excel's own menus, which a right click opens.
                true
            } else if entry.kind == Kind::Bar && entry.position == BAR_POPUP {
                opening = self.popup.filter(|popup| popup.bar == token).map(|popup| popup.token);
                opening.is_some()
            } else {
                entry.visible
            };
            if !entry.enabled || !visible {
                return Err(AutoError::excel(1004, "This command is unavailable"));
            }
            next = entry.parent;
        }
        Ok(opening)
    }

    /// The controls that `call` asks for, or the first of them.
    fn find_controls(&self, root: u64, call: &Call<'_>, all: bool) -> Result<Vec<u64>, AutoError> {
        let control_type = (!missing(call.arg(0))).then(|| integer(call.arg(0))).transpose()?;
        let control_id = (!missing(call.arg(1))).then(|| integer(call.arg(1))).transpose()?;
        let tag = (!missing(call.arg(2))).then(|| text_of(call.arg(2))).transpose()?;
        let visible = !missing(call.arg(3)) && crate::geometry::boolean(call.arg(3))?;
        let all_bars = self.entries[&root].kind == Kind::Bars;
        let recursive = all_bars || (!missing(call.arg(4)) && crate::geometry::boolean(call.arg(4))?);
        let mut pending: VecDeque<u64> =
            if all_bars { self.entries[&root].children.iter().copied().collect() } else { VecDeque::from([root]) };
        let mut found = Vec::new();
        // The controls of every bar come before those of their menus.
        while let Some(token) = pending.pop_front() {
            let entry = &self.entries[&token];
            if visible && !entry.visible && entry.position != BAR_POPUP {
                continue;
            }
            if entry.control_type.is_some_and(|kind| control_type.is_none_or(|wanted| wanted == kind))
                && control_id.is_none_or(|id| id == entry.builtin_id.unwrap_or(CUSTOM_CONTROL_ID))
                && tag.as_ref().is_none_or(|wanted| wanted == &entry.tag)
            {
                found.push(token);
                if !all {
                    break;
                }
            }
            if (entry.kind == Kind::Bar || recursive)
                && let Some(controls) = entry.controls
            {
                pending.extend(&self.entries[&controls].children);
            }
        }
        Ok(found)
    }

    fn visible_children(&self, token: u64) -> Vec<MenuItem> {
        let Some(controls) = self.entries[&token].controls else { return Vec::new() };
        let children = &self.entries[&controls].children;
        children.iter().enumerate().filter_map(|(at, &token)| {
            let child = &self.entries[&token];
            (child.visible && child.owner.is_some()).then(|| MenuItem {
                before: children[at + 1..].iter().filter_map(|next| self.entries[next].builtin_id).collect(),
                ..self.item(token)
            })
        }).collect()
    }

    fn item(&self, token: u64) -> MenuItem {
        let entry = &self.entries[&token];
        let children = (entry.kind == Kind::Popup).then(|| self.visible_children(token));
        MenuItem {
            token,
            label: entry.caption.to_string_lossy(),
            enabled: self.access(token).is_ok(),
            separator_before: entry.begin_group,
            children,
            pressed: entry.pressed == BUTTON_DOWN,
            // A caption alone, by its style.
            // Face 1 is empty.
            face: (entry.face > 1 && entry.style != BUTTON_CAPTION).then_some(entry.face),
            tip: entry.tooltip.to_string_lossy(),
            shortcut: entry.shortcut.to_string_lossy(),
            before: Vec::new(),
            built_in: entry.builtin_id,
            choices: entry.choices.as_ref().map(|choices| (choices.items.iter().map(ExcelText::to_string_lossy).collect(), choices.text.to_string_lossy())),
            control_type: entry.control_type.unwrap_or_default(),
        }
    }
}

/// A visible legacy menu or toolbar displayed in the Add-ins ribbon.
pub struct Menu {
    /// Bar caption.
    pub name: String,
    /// Menu items in command bar order.
    pub items: Vec<MenuItem>,
}

/// A temporarily displayed shortcut menu and its requested screen position.
pub struct PopupMenu {
    /// Distinguishes this opening from an earlier opening of the same bar.
    pub token: u64,
    /// Optional x and y coordinates in screen pixels. Each missing coordinate uses the pointer.
    pub at: (Option<i32>, Option<i32>),
    /// The bar's visible menu content.
    pub menu: Menu,
}

/// One visible command bar item.
pub struct MenuItem {
    /// Application-scoped identity used when the item is pressed.
    pub token: u64,
    /// Display caption.
    pub label: String,
    /// Whether the item accepts presses or can open.
    pub enabled: bool,
    /// The item starts a separate group.
    pub separator_before: bool,
    /// Visible children for a popup.
    pub children: Option<Vec<MenuItem>>,
    /// The item has a tick, or is drawn pushed in.
    pub pressed: bool,
    /// The number of its picture among Office's.
    pub face: Option<i32>,
    /// What it says when the pointer rests on it, unless that is its caption.
    pub tip: String,
    /// The keys that its caption names.
    pub shortcut: String,
    /// The numbers of Excel's own entries that follow it, nearest first.
    pub before: Vec<i32>,
    /// It does what Excel's control of this number does, unless it has a macro.
    pub built_in: Option<i32>,
    /// The choices of a box, and the text in it.
    pub choices: Option<(Vec<String>, String)>,
    /// `MsoControlType`.
    pub control_type: i32,
}

/// What macros changed in one of Excel's right-click menus.
pub struct ShortcutMenu {
    /// The menu's name among the command bars, such as `Cell`.
    pub name: String,
    /// It opens at all.
    pub enabled: bool,
    /// The entries that macros added.
    pub items: Vec<MenuItem>,
    /// Excel's own entries that macros hid or turned off.
    pub turned: Vec<TurnedEntry>,
}

/// One of Excel's own entries that a macro hid or turned off.
pub struct TurnedEntry {
    /// Its number.
    pub id: i32,
    /// It is there.
    pub visible: bool,
    /// It is greyed.
    pub off: bool,
    /// A line stands before it, which Excel doesn't have there.
    pub line: bool,
}

/// Excel's button for the design mode of the controls on its sheets.
const DESIGN_MODE: i32 = 1605;

/// One of Excel's own controls.
struct BuiltIn {
    id: i32,
    control_type: i32,
    /// Shown, on, begins a group.
    is: (bool, bool, bool),
    caption: &'static str,
}

enum Line {
    Bar { name: &'static str, kind: i32, position: i32, is: (bool, bool, bool) },
    Control { depth: u8, own: BuiltIn },
}

/// Excel's own bars and their controls, then those controls that stand on none of these.
static EXCEL: LazyLock<(Vec<Line>, Vec<BuiltIn>)> = LazyLock::new(|| {
    let text = std::str::from_utf8(include_bytes!("../data/command-bars.tsv")).expect("the table is UTF-8");
    let is = |text: &str| (text.contains('v'), text.contains('e'), text.contains('g'));
    let number = |text: Option<&str>| text.and_then(|text| text.parse().ok()).expect("a number");
    let (mut lines, mut others) = (Vec::new(), Vec::new());
    let mut other = false;
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let mut fields = line.split('\t');
        let first = fields.next().expect("a line has a first word");
        if first == "other" {
            other = true;
        } else if first == "bar" {
            let name = fields.next().expect("a bar has a name");
            lines.push(Line::Bar { name, kind: number(fields.next()), position: number(fields.next()), is: is(fields.next().unwrap_or_default()) });
        } else {
            let (id, control_type) = (number(fields.next()), number(fields.next()));
            let own = BuiltIn { id, control_type, is: is(fields.next().unwrap_or_default()), caption: fields.next().unwrap_or_default() };
            if other { others.push(own) } else { lines.push(Line::Control { depth: number(Some(first)) as u8, own }) }
        }
    }
    (lines, others)
});

/// Excel's own control with this number.
fn built_in(id: i32) -> Option<&'static BuiltIn> {
    static BY_NUMBER: LazyLock<BTreeMap<i32, &'static BuiltIn>> = LazyLock::new(|| {
        let mut controls = BTreeMap::new();
        let placed = EXCEL.0.iter().filter_map(|line| match line {
            Line::Control { own, .. } => Some(own),
            Line::Bar { .. } => None,
        });
        for own in placed.chain(&EXCEL.1) {
            controls.entry(own.id).or_insert(own);
        }
        controls
    });
    BY_NUMBER.get(&id).copied()
}

impl State {
    /// Excel's own bars, as it starts with them.
    fn excel() -> Self {
        let mut state = Self { entries: BTreeMap::new(), next: BAR_LIST, popup: None, revision: 0, action_control: None };
        state.insert(Entry::new(Kind::Bars, None, None));
        let mut ribbon = Entry::new(Kind::Bar, Some(BAR_LIST), None);
        (ribbon.builtin, ribbon.position, ribbon.caption) = (true, 1, words("Ribbon"));
        let ribbon = state.insert(ribbon);
        debug_assert_eq!(ribbon, RIBBON);
        // It holds one control, as large as itself.
        let list = state.controls(ribbon).expect("the controls of the ribbon");
        let mut whole = Entry::new(Kind::Plain, Some(list), None);
        (whole.builtin, whole.builtin_id, whole.control_type, whole.caption) = (true, Some(5746), Some(25), words("Ribbon"));
        let whole = state.add(list, whole, &AutoValue::Missing).expect("the ribbon's control");
        debug_assert_eq!(whole, RIBBON_CONTROL);
        // The list that the next control goes to, by depth.
        let mut lists = [BAR_LIST; 3];
        for line in &EXCEL.0 {
            match line {
                Line::Bar { name, kind, position, is } => {
                    let mut bar = Entry::new(Kind::Bar, Some(BAR_LIST), None);
                    (bar.builtin, bar.menu_bar, bar.position) = (true, *kind == 1, *position);
                    (bar.visible, bar.enabled) = (is.0, is.1);
                    bar.caption = words(name);
                    let bar = state.add(BAR_LIST, bar, &AutoValue::Missing).expect("a bar of Excel's");
                    lists[1] = state.controls(bar).expect("the controls of a bar");
                }
                Line::Control { depth, own } => {
                    let depth = usize::from(*depth);
                    let mut control = Entry::new(own.kind(), Some(lists[depth]), None).built_in(own);
                    (control.visible, control.enabled, control.begin_group) = own.is;
                    let popup = control.kind == Kind::Popup;
                    let token = state.add(lists[depth], control, &AutoValue::Missing).expect("a control of Excel's");
                    if popup && depth == 1 {
                        lists[2] = state.controls(token).expect("the controls of a menu");
                    }
                }
            }
        }
        state
    }
}

impl BuiltIn {
    fn kind(&self) -> Kind {
        match self.control_type {
            CONTROL_POPUP => Kind::Popup,
            2..=4 => Kind::Combo,
            _ => Kind::Button,
        }
    }
}

/// One application's Office command bars and their controls. Excel's own are made when something first asks for them.
#[derive(Default)]
pub struct CommandBars {
    state: RefCell<Option<State>>,
}

impl CommandBars {
    fn state(&self) -> RefMut<'_, State> {
        RefMut::map(self.state.borrow_mut(), |state| state.get_or_insert_with(State::excel))
    }

    /// What `read` finds, or nothing while no macro has asked for a command bar.
    fn if_used<T: Default>(&self, read: impl FnOnce(&State) -> T) -> T {
        self.state.borrow().as_ref().map(read).unwrap_or_default()
    }

    /// The built-in active-cell filter addressed by the object and whether it is enabled.
    pub fn selected_cell_filter(&self, target: &ObjectRef) -> Option<(SelectedCellFilter, bool)> {
        let ObjectKey::Host(token) = target.key else {
            return None;
        };
        let state = self.state.borrow();
        let entry = state.as_ref()?.entries.get(&token)?;
        if target.interface != Kind::Button.interface() || entry.kind != Kind::Button {
            return None;
        }
        let id = entry.builtin_id?;
        CELL_FILTER_CONTROLS.iter().find(|&(known, _)| *known == id).map(|&(_, action)| (action, entry.enabled))
    }

    /// Whether `target` is the application's CommandBars collection itself.
    pub fn is_collection(target: &ObjectRef) -> bool {
        target.key == ObjectKey::Host(BAR_LIST) && target.interface == Kind::Bars.interface()
    }

    /// The one control of the ribbon's bar.
    pub fn is_ribbon_control(target: &ObjectRef) -> bool {
        target.key == ObjectKey::Host(RIBBON_CONTROL)
    }

    /// The ribbon as a command bar.
    pub fn ribbon(&self) -> ObjectRef {
        ObjectRef::new(Kind::Bar.interface(), ObjectKey::Host(RIBBON))
    }

    /// Whether this call addresses the application's command bars.
    pub fn handles(target: &ObjectRef, call: &Call<'_>) -> bool {
        (target.key == ObjectKey::Application
            && call.member.name == "CommandBars"
            && call.member.invoke == InvokeKind::Get)
            || (matches!(target.key, ObjectKey::Host(_))
                && [
                    Kind::Bars,
                    Kind::Bar,
                    Kind::Controls,
                    Kind::Popup,
                    Kind::Button,
                    Kind::Combo,
                    Kind::Plain,
                ]
                .into_iter()
                .any(|kind| target.interface == kind.interface()))
    }

    /// Run one descriptor call with ownership assigned to the caller's workbook.
    pub fn invoke(
        &self,
        application: ObjectRef,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: Option<u64>,
    ) -> Reply {
        use InvokeKind::{Get, Method, Put};
        use Kind::*;
        let mut state = self.state();
        if operation_changes(call) {
            state.revision += 1;
        }
        if target.key == ObjectKey::Application {
            return Ok(AutoValue::Object(state.object(BAR_LIST)?));
        }
        let ObjectKey::Host(token) = target.key else {
            return Err(AutoError::Disconnected);
        };
        let entry = state.entries.get(&token).ok_or(AutoError::Disconnected)?;
        if target.interface != entry.kind.interface() {
            return Err(AutoError::Disconnected);
        }
        let name = call.member.name.as_str();
        let operation = call.member.invoke;
        match (entry.kind, name, operation) {
            (_, "Application", Get) => Ok(AutoValue::Object(application)),
            (_, "Creator", Get) => Ok(AutoValue::I4(0x5843454c)),
            (Bars | Controls, "Parent", Get) => Ok(AutoValue::Object(match entry.parent {
                Some(parent) => state.object(parent)?,
                None => application,
            })),
            (Bars | Controls, "Count", Get) => Ok(AutoValue::I4(entry.children.len() as i32)),
            // Excel also knows the menus of its menu bar by name: `CommandBars("Tools")`.
            (Bars, "Item", Get | Method) if state.menu_named(call.arg(0)).is_some() => {
                let menu = state.menu_named(call.arg(0)).expect("just found");
                let bar = state.menu_of(menu)?;
                Ok(AutoValue::Object(state.object(bar)?))
            }
            (Bars | Controls, "Item", Get | Method) => Ok(AutoValue::Object(
                state.object(state.entry_at(token, call.arg(0))?)?,
            )),
            // The menu bar that shows. Excel shows the Worksheet Menu Bar unless a chart is active.
            (Bars, "ActiveMenuBar", Get) => {
                let shown = entry.children.iter().copied()
                    .find(|bar| state.entries.get(bar).is_some_and(|bar| bar.menu_bar && bar.visible));
                shown.map_or(Ok(AutoValue::Empty), |bar| state.object(bar).map(AutoValue::Object))
            }
            (Bars, "ActionControl", Get) => match state.action_control.filter(|token| state.entries.contains_key(token)) {
                Some(token) => Ok(AutoValue::Object(state.object(token)?)),
                None => Ok(AutoValue::Empty),
            },
            (Bars | Bar, "FindControl", Method) => match state.find_controls(token, call, false)?.first() {
                Some(&found) => Ok(AutoValue::Object(state.object(found)?)),
                None => Ok(AutoValue::Empty),
            },
            (Bars, "FindControls", Method) => {
                let found = state.find_controls(token, call, true)?;
                if found.is_empty() {
                    return Ok(AutoValue::Empty);
                }
                // A list of its own, which stands in no bar.
                let list = state.insert(Entry { children: found, ..Entry::new(Controls, Some(BAR_LIST), None) });
                Ok(AutoValue::Object(state.object(list)?))
            }
            (Popup | Button | Combo | Plain, "Parent", Get) => {
                let list = entry.parent.ok_or(AutoError::Disconnected)?;
                let holder = state.entries[&list].parent.ok_or(AutoError::Disconnected)?;
                let bar = if state.entries[&holder].kind == Popup { state.menu_of(holder)? } else { holder };
                Ok(AutoValue::Object(state.object(bar)?))
            }
            (Bar | Popup, "Controls", Get) => {
                let controls = state.controls(token)?;
                Ok(AutoValue::Object(state.object(controls)?))
            }
            (Popup, "CommandBar", Get) => {
                let menu = state.menu_of(token)?;
                Ok(AutoValue::Object(state.object(menu)?))
            }
            (Bars, "Add", Method) => {
                let mut entry = Entry::new(Bar, Some(token), owner);
                entry.caption = if missing(call.arg(0)) { words(&format!("Custom {}", state.next)) } else { text_of(call.arg(0))? };
                state.free_name(&entry.caption)?;
                entry.menu_bar = !missing(call.arg(2)) && crate::geometry::boolean(call.arg(2))?;
                if !missing(call.arg(1)) {
                    entry.position = bar_position(call.arg(1))?;
                }
                entry.visible = false;
                let token = state.add(token, entry, &AutoValue::Missing)?;
                Ok(AutoValue::Object(state.object(token)?))
            }
            (Controls, "Add", Method) => {
                let kind = if missing(call.arg(0)) {
                    1
                } else {
                    integer(call.arg(0))?
                };
                let role = match kind {
                    1 => Button,
                    CONTROL_POPUP => Popup,
                    2..=4 => Combo,
                    _ => return Err(AutoError::Status(BAD_ARGUMENT)),
                };
                let mut control = Entry { control_type: Some(kind), ..Entry::new(role, Some(token), owner) };
                let id = if missing(call.arg(1)) { CUSTOM_CONTROL_ID } else { integer(call.arg(1))? };
                if id < 1 {
                    return Err(AutoError::Status(BAD_ARGUMENT));
                }
                if id != CUSTOM_CONTROL_ID {
                    let own = built_in(id).filter(|own| own.kind() == role).ok_or(AutoError::Status(FAILED))?;
                    control = control.built_in(own);
                }
                if !missing(call.arg(2)) {
                    control.parameter = text_of(call.arg(2))?;
                }
                // Without Temporary:=True Excel keeps the control for its next start. DNA Calc keeps none.
                let token = state.add(token, control, call.arg(3))?;
                Ok(AutoValue::Object(state.object(token)?))
            }
            (Bar, "Position", Get) => Ok(AutoValue::I4(entry.position)),
            (Bar, "Position", Put) => {
                let position = bar_position(call.arg(0))?;
                state.entries.get_mut(&token).unwrap().position = position;
                if position != BAR_POPUP && state.popup.is_some_and(|shown| shown.bar == token) {
                    state.popup = None;
                }
                Ok(AutoValue::Empty)
            }
            // Where a bar stands and how large a control is: kept for the macro that set it. The page places them itself.
            (Bar, "Left" | "Top" | "Width" | "Height" | "RowIndex" | "Protection", Put) | (Popup | Button | Combo, "Width" | "Height", Put) => {
                let number = integer(call.arg(0))?;
                state.entries.get_mut(&token).unwrap().numbers.insert(name.to_owned(), number);
                Ok(AutoValue::Empty)
            }
            (Bar, "Protection", Get) if !entry.numbers.contains_key(name) => {
                Ok(AutoValue::I4(if entry.position == BAR_POPUP { POPUP_PROTECTION } else { 0 }))
            }
            (Bar | Popup | Button | Combo | Plain, "Left" | "Top" | "Width" | "Height" | "RowIndex" | "Protection", Get) => match entry.numbers.get(name) {
                Some(number) => Ok(AutoValue::I4(*number)),
                // A control that isn't on the screen has no place there.
                None if entry.kind != Bar && matches!(name, "Left" | "Top") => Err(AutoError::excel(440, "Automation error")),
                None => Err(unmodelled(call)),
            },
            (Popup | Button | Combo | Plain, "InstanceId", Get) => Err(AutoError::Status(0x8002_0006_u32 as i32)),
            (Bar, "ShowPopup", Method) => {
                if entry.position != BAR_POPUP || !entry.enabled {
                    return Err(AutoError::Status(FAILED));
                }
                let coordinate = |value| (!missing(value)).then(|| integer(value)).transpose();
                let at = (coordinate(call.arg(0))?, coordinate(call.arg(1))?);
                let generation = state.new_token();
                state.popup = Some(OpenPopup { bar: token, token: generation, at });
                Ok(AutoValue::Empty)
            }
            (Bar | Popup | Button | Combo | Plain, "BuiltIn", Get) => {
                Ok(AutoValue::Bool(entry.builtin))
            }
            (Popup | Button | Combo | Plain, "Id", Get) => Ok(AutoValue::I4(entry.builtin_id.unwrap_or(CUSTOM_CONTROL_ID))),
            (Popup | Button | Combo | Plain, "Type", Get) => Ok(AutoValue::I4(entry.control_type.unwrap_or_default())),
            (Bar, "Type", Get) => Ok(AutoValue::I4(match entry.position {
                _ if entry.menu_bar => 1,
                BAR_POPUP => 2,
                _ => 0,
            })),
            (Bar, "NameLocal", Get) => Ok(AutoValue::Text(entry.caption.clone())),
            (Bar | Popup | Button | Combo, "Reset", Method) => {
                state.reset(token);
                Ok(AutoValue::Empty)
            }
            (Popup | Button | Combo, "Move", Method) => {
                state.move_control(token, call.arg(0), call.arg(1))?;
                Ok(AutoValue::Empty)
            }
            (Popup | Button | Combo, "Copy", Method) => {
                let (parent, place) = state.target_of(token, call.arg(0), call.arg(1))?;
                let copy = state.copy_control(token, parent, place)?;
                Ok(AutoValue::Object(state.object(copy)?))
            }
            (Popup | Button | Combo, "SetFocus", Method) => Ok(AutoValue::Empty),
            (Popup | Button | Combo | Plain, "Priority", Get) => Ok(AutoValue::I4(entry.priority)),
            (Popup | Button | Combo, "Priority", Put) => {
                let priority = integer(call.arg(0))?;
                if !(0..=7).contains(&priority) {
                    return Err(AutoError::Status(BAD_ARGUMENT));
                }
                state.entries.get_mut(&token).unwrap().priority = priority;
                Ok(AutoValue::Empty)
            }
            (Popup | Button | Combo | Plain, "IsPriorityDropped", Get) => Ok(AutoValue::Bool(false)),
            (Popup | Button | Combo | Plain, "OLEUsage", Get) => Ok(AutoValue::I4(1)),
            (Popup | Button | Combo | Plain, "HelpContextId", Get) => Ok(AutoValue::I4(entry.help.1)),
            (Popup | Button | Combo, "HelpContextId", Put) => {
                let topic = integer(call.arg(0))?;
                state.entries.get_mut(&token).unwrap().help.1 = topic;
                Ok(AutoValue::Empty)
            }
            (Button, "HyperlinkType", Get) => Ok(AutoValue::I4(0)),
            (Button, "BuiltInFace", Get) => Ok(AutoValue::Bool(entry.face == entry.builtin_id.unwrap_or(CUSTOM_CONTROL_ID))),
            (Button, "BuiltInFace", Put) => {
                let entry = state.entries.get_mut(&token).unwrap();
                if crate::geometry::boolean(call.arg(0))? {
                    entry.face = entry.builtin_id.unwrap_or(CUSTOM_CONTROL_ID);
                }
                Ok(AutoValue::Empty)
            }
            (Combo, _, _) if CHOICE_MEMBERS.contains(&name) => state.choices(token, call),
            (Bar | Popup | Button | Combo, "Delete", Method) => {
                if entry.kind == Bar && entry.builtin {
                    return Err(AutoError::Status(FAILED));
                }
                state.remove(token);
                Ok(AutoValue::Empty)
            }
            (Button | Combo, "Style", Get) => Ok(AutoValue::I4(entry.style)),
            (Button | Combo, "Style", Put) => {
                // Excel keeps every value from 0 to 15, also those MsoButtonStyle does not name.
                let style = integer(call.arg(0))?;
                if !(0..=15).contains(&style) {
                    return Err(AutoError::Status(FAILED));
                }
                state.entries.get_mut(&token).unwrap().style = style;
                Ok(AutoValue::Empty)
            }
            (Button, "State", Get) => Ok(AutoValue::I4(entry.pressed)),
            (Button, "State", Put) => {
                let pressed = integer(call.arg(0))?;
                if !matches!(pressed, BUTTON_DOWN | 0 | 2) {
                    return Err(AutoError::Status(FAILED));
                }
                state.entries.get_mut(&token).unwrap().pressed = pressed;
                Ok(AutoValue::Empty)
            }
            (Bar | Popup | Button | Combo | Plain, "Index", Get) => {
                let siblings = &state.entries[&entry.parent.ok_or(AutoError::Disconnected)?].children;
                // The menu that a popup control opens stands in no list.
                let at = siblings.iter().position(|&known| known == token).ok_or_else(|| unmodelled(call))?;
                Ok(AutoValue::I4(at as i32 + 1))
            }
            // A control's tooltip is its caption until it has one.
            (Popup | Button | Combo | Plain, "TooltipText", Get) if entry.tooltip.utf16_code_units().is_empty() => Ok(AutoValue::Text(entry.caption.clone())),
            (Bar, "Name" | "NameLocal", Put) => {
                let name = text_of(call.arg(0))?;
                state.free_name(&name)?;
                state.entries.get_mut(&token).unwrap().caption = name;
                Ok(AutoValue::Empty)
            }
            // A shortcut menu shows when it opens, and says that it is not visible.
            (Bar, "Visible", _) if entry.position == BAR_POPUP => match operation {
                Get => Ok(AutoValue::Bool(false)),
                _ => Err(AutoError::Status(FAILED)),
            },
            (Bar | Popup | Button | Combo | Plain, _, Get | Put) => {
                let entry = state.entries.get_mut(&token).unwrap();
                let member = match name {
                    "Name" if entry.kind == Bar => Some(&mut entry.caption),
                    "Caption" if entry.kind != Bar => Some(&mut entry.caption),
                    "HelpFile" if entry.kind != Bar => Some(&mut entry.help.0),
                    "OnAction" => Some(&mut entry.action),
                    "Tag" => Some(&mut entry.tag),
                    "TooltipText" if entry.kind != Bar => Some(&mut entry.tooltip),
                    "DescriptionText" if entry.kind != Bar => Some(&mut entry.description),
                    "Parameter" if entry.kind != Bar => Some(&mut entry.parameter),
                    "ShortcutText" if entry.kind == Button => Some(&mut entry.shortcut),
                    _ => None,
                };
                if let Some(text) = member {
                    if operation == Get {
                        return Ok(AutoValue::Text(text.clone()));
                    }
                    let new = text_of(call.arg(0))?;
                    if new.utf16_code_units().len() > LONGEST_TEXT {
                        return Err(AutoError::Status(BAD_ARGUMENT));
                    }
                    *text = new;
                    // With a macro one of Excel's own controls is the workbook's.
                    if name == "OnAction" && entry.builtin_id.is_some() {
                        entry.builtin = entry.action.utf16_code_units().is_empty();
                    }
                } else if name == "FaceId" && entry.kind == Button {
                    if operation == Get {
                        return Ok(AutoValue::I4(entry.face));
                    }
                    let face = integer(call.arg(0))?;
                    // 40,000 is taken and a million is not. Where the numbers end is not measured.
                    if !(0..=0xffff).contains(&face) {
                        return Err(AutoError::Status(FAILED));
                    }
                    entry.face = face;
                } else {
                    let flag = match name {
                        "Visible" => &mut entry.visible,
                        "Enabled" => &mut entry.enabled,
                        "BeginGroup" => &mut entry.begin_group,
                        _ => return Err(unmodelled(call)),
                    };
                    if operation == Get {
                        return Ok(AutoValue::Bool(*flag));
                    }
                    let on = crate::geometry::boolean(call.arg(0))?;
                    let was = std::mem::replace(flag, on);
                    match name {
                        "BeginGroup" if entry.builtin => entry.lined = on && (entry.lined || !was),
                        "Visible" => entry.hidden = !on,
                        "Enabled" => entry.off = !on,
                        _ => {}
                    }
                }
                Ok(AutoValue::Empty)
            }
            _ => Err(unmodelled(call)),
        }
    }

    /// Snapshot menu groups created by workbook macros.
    pub fn menus(&self) -> Vec<Menu> {
        self.if_used(State::menus)
    }
}

impl State {
    fn menus(&self) -> Vec<Menu> {
        let state = self;
        let mut menus = Vec::new();
        for &token in &state.entries[&BAR_LIST].children {
            let bar = &state.entries[&token];
            if !bar.visible || bar.position == BAR_POPUP {
                continue;
            }
            let items = state.visible_children(token);
            if !items.is_empty() {
                menus.push(Menu { name: bar.caption.to_string_lossy(), items });
            }
            if bar.builtin && bar.menu_bar && let Some(controls) = bar.controls {
                let items: Vec<_> = state.entries[&controls].children.iter()
                    .filter(|child| {
                        let entry = &state.entries[child];
                        entry.visible && entry.builtin_id.is_some()
                    })
                    .flat_map(|child| state.visible_children(*child))
                    .collect();
                if !items.is_empty() {
                    menus.push(Menu { name: "Menu Commands".into(), items });
                }
            }
        }
        menus
    }

    fn shortcut_menus(&self) -> Vec<ShortcutMenu> {
        let state = self;
        // Two menus of one name are one menu in two views. Macros reach the first.
        let mut names = std::collections::BTreeSet::new();
        state.entries[&BAR_LIST].children.iter().filter_map(|&token| {
            let bar = &state.entries[&token];
            if !bar.builtin || bar.position != BAR_POPUP || !names.insert(bar.caption.utf16_code_units()) {
                return None;
            }
            let own = bar.controls.map_or(&[][..], |controls| &state.entries[&controls].children);
            let turned: Vec<_> = own.iter().map(|child| &state.entries[child]).filter(|child| child.turned())
                .filter_map(|child| Some(TurnedEntry { id: child.builtin_id?, visible: !child.hidden, off: child.off, line: child.lined })).collect();
            let items = state.visible_children(token);
            (!bar.enabled || !turned.is_empty() || !items.is_empty()).then(|| ShortcutMenu {
                name: bar.caption.to_string_lossy(),
                enabled: bar.enabled,
                items,
                turned,
            })
        }).collect()
    }
}

impl CommandBars {
    /// What macros changed in Excel's right-click menus. A menu that is as Excel has it is left out.
    pub fn shortcut_menus(&self) -> Vec<ShortcutMenu> {
        self.if_used(State::shortcut_menus)
    }

    /// Grows when what the menus show may have changed.
    pub fn revision(&self) -> u64 {
        self.if_used(|state| state.revision)
    }

    /// The macro behind `control`, which `CommandBarControl.Execute` runs, with the workbook that made it. `None`: it has none.
    pub fn macro_of(&self, control: &ObjectRef) -> Result<Option<(u64, u64, String)>, AutoError> {
        let ObjectKey::Host(token) = control.key else { return Err(AutoError::Disconnected) };
        let mut state = self.state();
        let entry = state.entries.get(&token).ok_or(AutoError::Disconnected)?;
        if !entry.enabled {
            return Err(AutoError::Status(FAILED));
        }
        // On or off is all there is to it here: the controls on a sheet work in both. An add-in turns it on to change its
        // own control, as PyXLL does.
        if entry.builtin && entry.builtin_id == Some(DESIGN_MODE) {
            let pressed = if entry.pressed == 0 { -1 } else { 0 };
            for own in state.entries.values_mut().filter(|own| own.builtin_id == Some(DESIGN_MODE)) {
                own.pressed = pressed;
            }
            return Ok(None);
        }
        if entry.builtin {
            return Err(AutoError::not_modelled(format!("CommandBarControl.Execute of Excel's own control {}", entry.builtin_id.unwrap_or_default()), "dc-1r82v"));
        }
        let action = entry.action.to_string_lossy();
        Ok(entry.owner.filter(|_| !action.is_empty()).map(|owner| (token, owner, action)))
    }

    /// The control whose macro runs now.
    pub fn action_control(&self) -> Option<u64> {
        self.if_used(|state| state.action_control)
    }

    /// The item at `place`, from 0, of the box `token`.
    pub fn choice(&self, token: u64, place: usize) -> Option<String> {
        let state = self.state.borrow();
        Some(state.as_ref()?.entries.get(&token)?.choices.as_ref()?.items.get(place)?.to_string_lossy())
    }

    /// A person chose an item of the box `token`, or typed `text` in it.
    pub fn enter(&self, token: u64, text: &str) {
        let mut state = self.state();
        if let Some(choices) = state.entries.get_mut(&token).and_then(|entry| entry.choices.as_mut()) {
            choices.text = words(text);
            choices.chosen = choices.items.iter().position(|item| *item == choices.text).map_or(0, |at| at as i32 + 1);
            state.revision += 1;
        }
    }

    /// The macro of `control` runs now, or none does: `CommandBars.ActionControl`.
    pub fn set_action_control(&self, control: Option<u64>) {
        self.state().action_control = control;
    }

    /// Snapshot the shortcut menu currently displayed by ShowPopup.
    pub fn popup(&self) -> Option<PopupMenu> {
        let state = self.state.borrow();
        let state = state.as_ref()?;
        let popup = state.popup?;
        let bar = state.entries.get(&popup.bar)?;
        Some(PopupMenu {
            token: popup.token,
            at: popup.at,
            menu: Menu {
                name: bar.caption.to_string_lossy(),
                items: state.visible_children(popup.bar),
            },
        })
    }

    /// Dismiss the opening being displayed by the carrier.
    pub fn dismiss_popup(&self, token: u64) {
        let mut state = self.state();
        if state.popup.is_some_and(|popup| popup.token == token) {
            state.popup = None;
            state.revision += 1;
        }
    }

    /// Resolve a live menu press to the workbook and procedure that registered it. `None`: only its events tell of it.
    pub fn action(&self, token: u64, opening: Option<u64>) -> Result<Option<(u64, String)>, AutoError> {
        let mut state = self.state();
        if state.access(token)? != opening {
            return Err(AutoError::excel(1004, "This command is unavailable"));
        }
        let entry = &state.entries[&token];
        let call = entry.action.to_string_lossy();
        if !matches!(entry.kind, Kind::Button | Kind::Combo) || entry.owner.is_none() {
            return Err(AutoError::excel(1004, "This command has no assigned macro"));
        }
        let action = entry.owner.filter(|_| !call.is_empty()).map(|workbook| (workbook, call));
        if opening.is_some() {
            state.popup = None;
            state.revision += 1;
        }
        Ok(action)
    }

    /// The control `token`, the workbook that made it, and every control whose listeners hear of a press of it: Office
    /// tells those of all controls with the same Id and Tag.
    pub fn listeners(&self, token: u64) -> Option<(ObjectRef, Option<u64>, Vec<u64>)> {
        let state = self.state();
        let entry = state.entries.get(&token)?;
        let alike = |other: &Entry| {
            other.kind == entry.kind && other.builtin_id == entry.builtin_id && other.tag == entry.tag && !entry.tag.utf16_code_units().is_empty()
        };
        let heard = state.entries.iter().filter(|(own, other)| **own == token || alike(other)).map(|(own, _)| *own).collect();
        Some((state.object(token).ok()?, entry.owner, heard))
    }

    /// Remove workbook-owned menus when the workbook leaves the application.
    pub fn detach(&self, workbook: u64) {
        if self.state.borrow().is_none() {
            return;
        }
        let mut state = self.state();
        state.revision += 1;
        let owned: Vec<_> = state
            .entries
            .iter()
            .filter_map(|(&token, entry)| (entry.owner == Some(workbook)).then_some(token))
            .collect();
        for token in owned {
            state.remove(token);
        }
    }
}

const CHOICE_MEMBERS: [&str; 10] =
    ["AddItem", "Clear", "RemoveItem", "List", "ListCount", "ListIndex", "ListHeaderCount", "Text", "DropDownLines", "DropDownWidth"];

impl State {
    /// A bar's name is its own.
    fn free_name(&self, name: &ExcelText) -> Result<(), AutoError> {
        let name = name.to_string_lossy();
        let taken = self.entries[&BAR_LIST].children.iter().any(|bar| self.entries[bar].caption.to_string_lossy().eq_ignore_ascii_case(&name));
        if taken { Err(AutoError::Status(BAD_ARGUMENT)) } else { Ok(()) }
    }

    /// The members of a box that say what is in it.
    fn choices(&mut self, token: u64, call: &Call<'_>) -> Reply {
        use InvokeKind::{Get, Method, Put};
        let entry = self.entries.get_mut(&token).ok_or(AutoError::Disconnected)?;
        let drop_down = entry.control_type == Some(3);
        let choices = entry.choices.as_mut().ok_or(AutoError::Disconnected)?;
        let at = |value: &AutoValue, last: usize| {
            let index = integer(value)?;
            if index < 1 || index as usize > last { Err(AutoError::Status(BAD_ARGUMENT)) } else { Ok(index as usize - 1) }
        };
        let count = choices.items.len();
        Ok(match (call.member.name.as_str(), call.member.invoke) {
            ("AddItem", Method) => {
                let text = text_of(call.arg(0))?;
                let place = if missing(call.arg(1)) { count } else { at(call.arg(1), count + 1)? };
                choices.items.insert(place, text);
                AutoValue::Empty
            }
            ("Clear", Method) => {
                (choices.items, choices.chosen, choices.text) = (Vec::new(), 0, words(""));
                AutoValue::Empty
            }
            ("RemoveItem", Method) => {
                choices.items.remove(at(call.arg(0), count)?);
                AutoValue::Empty
            }
            ("List", Get) => AutoValue::Text(choices.items[at(call.arg(0), count)?].clone()),
            ("List", Put) => {
                let text = text_of(call.arg(1))?;
                choices.items[at(call.arg(0), count)?] = text;
                AutoValue::Empty
            }
            ("ListCount", Get) => AutoValue::I4(count as i32),
            ("ListIndex", Get) => AutoValue::I4(choices.chosen),
            ("ListIndex", Put) => {
                if integer(call.arg(0))? == 0 {
                    (choices.chosen, choices.text) = (0, words(""));
                } else {
                    let place = at(call.arg(0), count)?;
                    (choices.chosen, choices.text) = (place as i32 + 1, choices.items[place].clone());
                }
                AutoValue::Empty
            }
            ("Text", Get) => AutoValue::Text(choices.text.clone()),
            // A list has no text but that of an item.
            ("Text", Put) if drop_down => return Err(AutoError::Status(0x8002_0006_u32 as i32)),
            ("Text", Put) => {
                (choices.text, choices.chosen) = (text_of(call.arg(0))?, 0);
                AutoValue::Empty
            }
            ("DropDownLines", Get) => AutoValue::I4(choices.lines),
            ("DropDownLines", Put) => {
                choices.lines = integer(call.arg(0))?;
                AutoValue::Empty
            }
            ("DropDownWidth", Get) => AutoValue::I4(choices.width),
            ("DropDownWidth", Put) => {
                choices.width = integer(call.arg(0))?;
                AutoValue::Empty
            }
            ("ListHeaderCount", Get) => AutoValue::I4(choices.headers),
            ("ListHeaderCount", Put) => {
                choices.headers = integer(call.arg(0))?;
                AutoValue::Empty
            }
            _ => return Err(unmodelled(call)),
        })
    }
}

/// Whether what `call` does can change a menu on the screen.
fn operation_changes(call: &Call<'_>) -> bool {
    match call.member.invoke {
        InvokeKind::Get => false,
        InvokeKind::Method => !matches!(call.member.name.as_str(), "Item" | "FindControl" | "FindControls"),
        _ => true,
    }
}

fn words(text: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

/// The text by which a macro finds a control: its caption without any `&`.
fn without_keys(caption: &str) -> String {
    caption.replace('&', "")
}

/// A caption without the marks of its access key.
pub fn plain_caption(caption: &str) -> String {
    let mut plain = String::with_capacity(caption.len());
    let mut chars = caption.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            plain.push(c);
        } else if let Some(next) = chars.next() {
            plain.push(next);
        }
    }
    plain
}

fn bar_position(value: &AutoValue) -> Result<i32, AutoError> {
    let position = integer(value)?;
    if (0..=BAR_MENU).contains(&position) {
        Ok(position)
    } else {
        Err(AutoError::Status(BAD_ARGUMENT))
    }
}

fn integer(value: &AutoValue) -> Result<i32, AutoError> {
    match value {
        AutoValue::I2(value) => Ok(i32::from(*value)),
        AutoValue::I4(value) => Ok(*value),
        AutoValue::Bool(value) => Ok(if *value { -1 } else { 0 }),
        AutoValue::R4(value) => integer(&AutoValue::R8(f64::from(*value))),
        AutoValue::R8(value)
            if value.fract() == 0.0
                && *value >= f64::from(i32::MIN)
                && *value <= f64::from(i32::MAX) =>
        {
            Ok(*value as i32)
        }
        _ => Err(crate::geometry::type_mismatch()),
    }
}

/// A text, or what a macro gives in its place: `Tag = 7` keeps "7".
fn text_of(value: &AutoValue) -> Result<ExcelText, AutoError> {
    Ok(match value {
        AutoValue::Text(text) => text.clone(),
        AutoValue::Empty => words(""),
        AutoValue::I2(number) => words(&number.to_string()),
        AutoValue::I4(number) => words(&number.to_string()),
        AutoValue::R8(number) if number.fract() == 0.0 && number.abs() < 1e15 => words(&format!("{number:.0}")),
        AutoValue::Bool(on) => words(if *on { "True" } else { "False" }),
        _ => return Err(crate::geometry::type_mismatch()),
    })
}

fn missing(value: &AutoValue) -> bool {
    matches!(value, AutoValue::Missing | AutoValue::Empty)
}

fn unmodelled(call: &Call<'_>) -> AutoError {
    // A control's name says more than the member does.
    let what = match call.arg(0).as_text().filter(|_| call.member.name.ends_with("Mso")) {
        Some(id) => format!("CommandBars.{}(\"{id}\")", call.member.name),
        None => call.label(),
    };
    AutoError::not_modelled(what, "dc-1r82v")
}

#[cfg(test)]
mod tests {
    use super::*;
    use InvokeKind::{Get, Method, Put};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn addin_compatibility_find_control_keeps_order_and_filters_tag_type_and_visibility() {
        let bars = CommandBars::default();
        let application = ObjectRef::new(
            Descriptor::get().id("_Application").unwrap(),
            ObjectKey::Application,
        );
        let invoke = |target: &ObjectRef, name, kind, args| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, kind).unwrap();
            let call = Call { interface, member, args, lcid: 0 };
            bars.invoke(application.clone(), target, &call, Some(1)).unwrap()
        };
        let object = |reply| {
            let AutoValue::Object(object) = reply else { panic!("{reply:?}") };
            object
        };
        let list = object(invoke(&application, "CommandBars", Get, vec![]));
        let bar = object(invoke(&list, "Add", Method, vec![AutoValue::text("Test toolbar")]));
        let controls = object(invoke(&bar, "Controls", Get, vec![]));
        let popup = object(invoke(&controls, "Add", Method, vec![AutoValue::I4(10)]));
        let submenu = object(invoke(&popup, "Controls", Get, vec![]));
        let nested = object(invoke(&submenu, "Add", Method, vec![AutoValue::I4(1)]));
        let top_level = object(invoke(&controls, "Add", Method, vec![AutoValue::I4(1)]));
        for button in [&top_level, &nested] {
            invoke(button, "Tag", Put, vec![AutoValue::text("macro")]);
        }
        let query = || vec![AutoValue::I4(1), AutoValue::I4(1), AutoValue::text("macro")];
        assert_eq!(object(invoke(&bar, "FindControl", Method, query())), top_level);
        let mut recursive = query();
        recursive.extend([AutoValue::Bool(false), AutoValue::Bool(true)]);
        // Excel finds the Copy of the Cell menu before that of the Edit menu, which is in an earlier bar but deeper.
        assert_eq!(object(invoke(&bar, "FindControl", Method, recursive)), top_level);
        assert_eq!(object(invoke(&list, "FindControl", Method, vec![AutoValue::Missing, AutoValue::I4(19)])), {
            let cell = object(invoke(&list, "Item", Get, vec![AutoValue::text("Cell")]));
            let controls = object(invoke(&cell, "Controls", Get, vec![]));
            object(invoke(&controls, "Item", Get, vec![AutoValue::text("Copy")]))
        });
        let many = object(invoke(&list, "FindControls", Method, query()));
        assert!(matches!(invoke(&many, "Count", Get, vec![]), AutoValue::I4(2)));
        assert_eq!(object(invoke(&many, "Item", Get, vec![AutoValue::I4(2)])), nested);
        let mut visible = query();
        visible.push(AutoValue::Bool(true));
        assert!(matches!(invoke(&list, "FindControl", Method, visible.clone()), AutoValue::Empty));
        invoke(&bar, "Visible", Put, vec![AutoValue::Bool(true)]);
        invoke(&popup, "Visible", Put, vec![AutoValue::Bool(false)]);
        assert_eq!(object(invoke(&list, "FindControl", Method, visible)), top_level);
        let mut no_match = query();
        no_match[1] = AutoValue::I4(3);
        assert!(matches!(invoke(&bar, "FindControl", Method, no_match), AutoValue::Empty));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn popup_bar_keeps_its_controls_out_of_the_persistent_menu() {
        let bars = CommandBars::default();
        let application = ObjectRef::new(
            Descriptor::get().id("_Application").unwrap(),
            ObjectKey::Application,
        );
        let invoke = |target: &ObjectRef, name, kind, args| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, kind).unwrap();
            let call = Call { interface, member, args, lcid: 0 };
            bars.invoke(application.clone(), target, &call, Some(11))
        };
        let object = |reply: Reply| {
            let AutoValue::Object(object) = reply.unwrap() else { panic!("expected command bar object") };
            object
        };
        let list = object(invoke(&application, "CommandBars", Get, vec![]));
        let bar = object(invoke(&list, "Add", Method, vec![AutoValue::text("Test popup"), AutoValue::I4(5)]));
        let controls = object(invoke(&bar, "Controls", Get, vec![]));
        let button = object(invoke(&controls, "Add", Method, vec![]));
        invoke(&button, "Caption", Put, vec![AutoValue::text("Record")]).unwrap();
        invoke(&button, "OnAction", Put, vec![AutoValue::text("RecordSelection")]).unwrap();
        assert!(bars.menus().is_empty());
        invoke(&bar, "ShowPopup", Method, vec![AutoValue::I4(40), AutoValue::I4(60)]).unwrap();
        assert!(bars.menus().is_empty());
        let shown = bars.popup().unwrap();
        assert_eq!(shown.at, (Some(40), Some(60)));
        assert_eq!(shown.menu.name, "Test popup");
        let command = &shown.menu.items[0];
        assert_eq!(command.label, "Record");
        assert!(command.enabled);
        assert_eq!(bars.action(command.token, Some(shown.token)).unwrap(), Some((11, "RecordSelection".into())));
        assert!(bars.popup().is_none());
        assert!(bars.action(command.token, Some(shown.token)).is_err());
        invoke(&bar, "ShowPopup", Method, vec![]).unwrap();
        let next = bars.popup().unwrap();
        assert_eq!(next.at, (None, None));
        assert!(bars.action(command.token, Some(shown.token)).is_err());
        assert!(bars.action(command.token, None).is_err());
        bars.dismiss_popup(shown.token);
        assert!(bars.popup().is_some());
        bars.dismiss_popup(next.token);
        assert!(bars.popup().is_none());
        invoke(&bar, "ShowPopup", Method, vec![]).unwrap();
        bars.detach(11);
        assert!(bars.popup().is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn addin_compatibility_built_in_menus_host_commands_without_displaying_builtin_items() {
        let bars = CommandBars::default();
        let application = ObjectRef::new(
            Descriptor::get().id("_Application").unwrap(),
            ObjectKey::Application,
        );
        let invoke = |target: &ObjectRef, name, kind, args| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, kind).unwrap();
            let call = Call { interface, member, args, lcid: 0 };
            bars.invoke(application.clone(), target, &call, Some(11)).unwrap()
        };
        let object = |reply| {
            let AutoValue::Object(object) = reply else { panic!("{reply:?}") };
            object
        };
        assert!(bars.menus().is_empty());
        let list = object(invoke(&application, "CommandBars", Get, vec![]));
        let bar = object(invoke(&list, "Item", Get, vec![AutoValue::text("Worksheet Menu Bar")]));
        let controls = object(invoke(&bar, "Controls", Get, vec![]));
        assert!(matches!(invoke(&controls, "Count", Get, vec![]), AutoValue::I4(9)));
        let tools = object(invoke(&controls, "Item", Get, vec![AutoValue::text("Tools")]));
        assert_eq!(tools, object(invoke(&controls, "Item", Get, vec![AutoValue::I4(6)])));
        let found = object(invoke(&bar, "FindControl", Method, vec![AutoValue::Missing, AutoValue::I4(30007)]));
        assert_eq!(tools, found);
        assert!(matches!(invoke(&tools, "BuiltIn", Get, vec![]), AutoValue::Bool(true)));
        assert!(matches!(invoke(&tools, "Id", Get, vec![]), AutoValue::I4(30007)));
        assert!(matches!(invoke(&tools, "Type", Get, vec![]), AutoValue::I4(10)));
        let submenu = object(invoke(&tools, "Controls", Get, vec![]));
        let button = object(invoke(&submenu, "Add", Method, vec![]));
        assert!(matches!(invoke(&button, "Id", Get, vec![]), AutoValue::I4(1)));
        assert!(matches!(invoke(&button, "BuiltIn", Get, vec![]), AutoValue::Bool(false)));
        invoke(&button, "Caption", Put, vec![AutoValue::text("Record")]);
        invoke(&button, "OnAction", Put, vec![AutoValue::text("RecordSelection")]);
        let menus = bars.menus();
        assert_eq!(menus.len(), 1);
        assert_eq!(menus[0].name, "Menu Commands");
        assert_eq!(menus[0].items.len(), 1);
        assert_eq!(menus[0].items[0].label, "Record");
        assert_eq!(bars.action(menus[0].items[0].token, None).unwrap(), Some((11, "RecordSelection".into())));
        bars.detach(11);
        assert!(bars.menus().is_empty());
        let found = object(invoke(&bar, "FindControl", Method, vec![AutoValue::Missing, AutoValue::I4(30007)]));
        assert_eq!(tools, found);
    }

    /// An Excel-DNA add-in builds its menu like this when it starts, and Yahoo Finance's walks
    /// both menu bars; the answers are Excel's (dc-sr88m).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn addin_menu_buttons_keep_a_style_and_both_menu_bars_exist() {
        let bars = CommandBars::default();
        let application = ObjectRef::new(
            Descriptor::get().id("_Application").unwrap(),
            ObjectKey::Application,
        );
        let invoke = |target: &ObjectRef, name, kind, args| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, kind).unwrap();
            let call = Call { interface, member, args, lcid: 0 };
            bars.invoke(application.clone(), target, &call, Some(1))
        };
        let object = |reply: Reply| {
            let AutoValue::Object(object) = reply.unwrap() else { panic!("expected an object") };
            object
        };
        let number = |reply: Reply| integer(&reply.unwrap()).unwrap();
        let list = object(invoke(&application, "CommandBars", Get, vec![]));
        let bar = |name| object(invoke(&list, "Item", Get, vec![AutoValue::text(name)]));
        let chart = bar("Chart Menu Bar");
        assert_eq!(chart, object(invoke(&list, "Item", Get, vec![AutoValue::I4(2)])));
        assert_eq!(number(invoke(&chart, "Type", Get, vec![])), 1);
        assert!(matches!(invoke(&chart, "Visible", Get, vec![]), Ok(AutoValue::Bool(false))));
        let menus = object(invoke(&chart, "Controls", Get, vec![]));
        assert_eq!(number(invoke(&menus, "Count", Get, vec![])), 9);
        let menu = object(invoke(&menus, "Item", Get, vec![AutoValue::text("Chart")]));
        assert_eq!(number(invoke(&menu, "Id", Get, vec![])), 30022);

        let menus = object(invoke(&bar("Worksheet Menu Bar"), "Controls", Get, vec![]));
        let popup = object(invoke(&menus, "Add", Method, vec![AutoValue::I4(10)]));
        let items = object(invoke(&popup, "Controls", Get, vec![]));
        let button = object(invoke(&items, "Add", Method, vec![AutoValue::I4(1)]));
        assert_eq!(number(invoke(&button, "Style", Get, vec![])), 0);
        for style in [2, 15] {
            invoke(&button, "Style", Put, vec![AutoValue::I4(style)]).unwrap();
            assert_eq!(number(invoke(&button, "Style", Get, vec![])), style);
        }
        for style in [-1, 16] {
            let refused = invoke(&button, "Style", Put, vec![AutoValue::I4(style)]);
            assert!(matches!(refused, Err(AutoError::Status(FAILED))));
        }
        assert_eq!(number(invoke(&button, "Style", Get, vec![])), 15);
    }

    /// Opening macros of published workbooks turn these shortcut menus off and take the active menu bar (dc-jiaqa).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn shortcut_menus_turn_off_and_the_active_menu_bar_is_the_worksheets() {
        let bars = CommandBars::default();
        let application = ObjectRef::new(Descriptor::get().id("_Application").unwrap(), ObjectKey::Application);
        let invoke = |target: &ObjectRef, name, kind, args| {
            let interface = target.interface;
            let member = Descriptor::get().member(interface, name, kind).unwrap();
            bars.invoke(application.clone(), target, &Call { interface, member, args, lcid: 0 }, Some(1)).unwrap()
        };
        let object = |reply| {
            let AutoValue::Object(object) = reply else { panic!("{reply:?}") };
            object
        };
        let list = object(invoke(&application, "CommandBars", Get, vec![]));
        for name in ["Cell", "Row", "Column", "Ply"] {
            let bar = object(invoke(&list, "Item", Get, vec![AutoValue::text(name)]));
            assert!(matches!(invoke(&bar, "BuiltIn", Get, vec![]), AutoValue::Bool(true)));
            assert!(matches!(invoke(&bar, "Enabled", Get, vec![]), AutoValue::Bool(true)));
            invoke(&bar, "Enabled", Put, vec![AutoValue::Bool(false)]);
            assert!(matches!(invoke(&bar, "Enabled", Get, vec![]), AutoValue::Bool(false)), "{name}");
        }
        let active = object(invoke(&list, "ActiveMenuBar", Get, vec![]));
        assert_eq!(active, object(invoke(&list, "Item", Get, vec![AutoValue::text("Worksheet Menu Bar")])));
        assert!(bars.menus().is_empty());

        let controls = object(invoke(&active, "Controls", Get, vec![]));
        let popup = object(invoke(&controls, "Add", Method, vec![AutoValue::I4(10)]));
        invoke(&popup, "Caption", Put, vec![AutoValue::text("Tasks")]);
        let menu = object(invoke(&popup, "CommandBar", Get, vec![]));
        assert_eq!(menu, object(invoke(&popup, "CommandBar", Get, vec![])));
        let of_menu = object(invoke(&menu, "Controls", Get, vec![]));
        let button = object(invoke(&of_menu, "Add", Method, vec![AutoValue::I4(1), AutoValue::I4(1)]));
        invoke(&button, "Caption", Put, vec![AutoValue::text("Open")]);
        assert_eq!(of_menu, object(invoke(&popup, "Controls", Get, vec![])));
        let shown = bars.menus();
        assert_eq!(shown[0].items[0].label, "Tasks");
        assert_eq!(shown[0].items[0].children.as_ref().unwrap()[0].label, "Open");
        invoke(&popup, "Delete", Method, vec![]);
        assert!(bars.menus().is_empty());
        assert_eq!(bars.state().entries.values().filter(|entry| entry.owner.is_some()).count(), 0);
    }
}
