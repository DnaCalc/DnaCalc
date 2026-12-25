//! The Office CommandBars object model used by workbook macros and the native COM projection.

use crate::{
    AutoError, AutoValue, Call, Descriptor, InterfaceId, InvokeKind, ObjectKey, ObjectRef,
};
use calc_value::ExcelText;
use std::{cell::RefCell, collections::BTreeMap};

type Reply = Result<AutoValue, AutoError>;
const BAR_LIST: u64 = 1;
const BUILTIN_WORKSHEET_BAR: u64 = 2;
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

const CELL_FILTER_CONTROLS: [(i32, &str, SelectedCellFilter); 3] = [
    (12_232, "Filter by Selected Cell's Value", SelectedCellFilter::Value),
    (12_233, "Filter by Selected Cell's Color", SelectedCellFilter::Fill),
    (12_234, "Filter by Selected Cell's Font Color", SelectedCellFilter::Font),
];
const CUSTOM_CONTROL_ID: i32 = 1;
// The top-level menus on Excel for Windows' legacy Worksheet Menu Bar.
const WORKSHEET_MENUS: [(&str, i32); 9] = [
    ("&File", 30002),
    ("&Edit", 30003),
    ("&View", 30004),
    ("&Insert", 30005),
    ("F&ormat", 30006),
    ("&Tools", 30007),
    ("&Data", 30011),
    ("&Window", 30009),
    ("&Help", 30010),
];
// Its Chart Menu Bar has a Chart menu in place of Data, and shows only while a chart is active.
const CHART_MENUS: [(&str, i32); 9] = [
    ("&File", 30002),
    ("&Edit", 30003),
    ("&View", 30004),
    ("&Insert", 30005),
    ("F&ormat", 30006),
    ("&Tools", 30007),
    ("&Chart", 30022),
    ("&Window", 30009),
    ("&Help", 30010),
];
const BAD_INDEX: i32 = 0x8002_000b_u32 as i32;
const BAD_ARGUMENT: i32 = 0x8007_0057_u32 as i32;
const FAILED: i32 = 0x8000_4005_u32 as i32;
const BAR_FLOATING: i32 = 4;
const BAR_POPUP: i32 = 5;
const BAR_MENU: i32 = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bars,
    Bar,
    Controls,
    Popup,
    Button,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Bars => "_CommandBars",
            Self::Bar => "CommandBar",
            Self::Controls => "CommandBarControls",
            Self::Popup => "CommandBarPopup",
            Self::Button => "_CommandBarButton",
        }
    }

    fn control_type(self) -> Option<i32> {
        match self {
            Self::Button => Some(1),
            Self::Popup => Some(10),
            _ => None,
        }
    }

    fn interface(self) -> InterfaceId {
        Descriptor::get()
            .id(self.name())
            .expect("Office command bar interface")
    }
}

struct Entry {
    kind: Kind,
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
    visible: bool,
    enabled: bool,
    begin_group: bool,
    face: i32,
    style: i32,
    position: i32,
    menu_bar: bool,
}

impl Entry {
    fn new(kind: Kind, parent: Option<u64>, owner: Option<u64>) -> Self {
        Self {
            kind,
            parent,
            children: Vec::new(),
            controls: None,
            menu: None,
            owner,
            builtin: false,
            builtin_id: None,
            caption: ExcelText::from_utf16_code_units(Vec::new()),
            action: ExcelText::from_utf16_code_units(Vec::new()),
            tag: ExcelText::from_utf16_code_units(Vec::new()),
            visible: true,
            enabled: true,
            begin_group: false,
            face: 0,
            style: 0,
            position: BAR_FLOATING,
            menu_bar: false,
        }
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
        menu.caption = entry.caption.clone();
        menu.position = BAR_POPUP;
        menu.controls = Some(controls);
        let menu = self.insert(menu);
        self.entries.get_mut(&popup).unwrap().menu = Some(menu);
        Ok(menu)
    }

    fn entry_at(&self, parent: u64, index: &AutoValue) -> Result<u64, AutoError> {
        let children = &self
            .entries
            .get(&parent)
            .ok_or(AutoError::Disconnected)?
            .children;
        let found = if let Some(caption) = index.as_text() {
            children.iter().copied().find(|child| {
                let entry = &self.entries[child];
                let label = entry.caption.to_string_lossy();
                label.eq_ignore_ascii_case(&caption)
                    || (entry.builtin_id.is_some()
                        && label.replace('&', "").eq_ignore_ascii_case(&caption))
            })
        } else {
            integer(index)?
                .checked_sub(1)
                .and_then(|index| children.get(index as usize))
                .copied()
        };
        found.ok_or(AutoError::Status(BAD_INDEX))
    }

    fn add(&mut self, parent: u64, entry: Entry, before: &AutoValue) -> Result<u64, AutoError> {
        let entries = &self
            .entries
            .get(&parent)
            .ok_or(AutoError::Disconnected)?
            .children;
        let position = if missing(before) {
            entries.len()
        } else {
            let index = integer(before)?;
            if index < 1 || index as usize > entries.len() + 1 {
                return Err(AutoError::Status(BAD_ARGUMENT));
            }
            index as usize - 1
        };
        let token = self.insert(entry);
        self.entries
            .get_mut(&parent)
            .unwrap()
            .children
            .insert(position, token);
        Ok(token)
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
            let visible = if entry.kind == Kind::Bar && entry.position == BAR_POPUP {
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

    fn find_control(&self, root: u64, call: &Call<'_>) -> Reply {
        let control_type = (!missing(call.arg(0))).then(|| integer(call.arg(0))).transpose()?;
        let control_id = (!missing(call.arg(1))).then(|| integer(call.arg(1))).transpose()?;
        let tag = (!missing(call.arg(2))).then(|| string(call.arg(2))).transpose()?;
        let visible = !missing(call.arg(3)) && crate::geometry::boolean(call.arg(3))?;
        let all_bars = self.entries[&root].kind == Kind::Bars;
        let recursive = all_bars || (!missing(call.arg(4)) && crate::geometry::boolean(call.arg(4))?);
        let mut pending = if all_bars {
            self.entries[&root].children.iter().rev().copied().collect()
        } else {
            vec![root]
        };
        while let Some(token) = pending.pop() {
            let entry = &self.entries[&token];
            if visible && !entry.visible {
                continue;
            }
            if entry.kind.control_type().is_some_and(|kind| control_type.is_none_or(|wanted| wanted == kind))
                && control_id.is_none_or(|id| id == entry.builtin_id.unwrap_or(CUSTOM_CONTROL_ID))
                && tag.as_ref().is_none_or(|wanted| wanted == &entry.tag)
            {
                return Ok(AutoValue::Object(self.object(token)?));
            }
            if (entry.kind == Kind::Bar || recursive)
                && let Some(controls) = entry.controls
            {
                pending.extend(self.entries[&controls].children.iter().rev().copied());
            }
        }
        Ok(AutoValue::Empty)
    }

    fn visible_children(&self, token: u64) -> Vec<MenuItem> {
        let parent = &self.entries[&token];
        parent.controls.map_or_else(Vec::new, |controls| {
            self.entries[&controls]
                .children
                .iter()
                .copied()
                .filter_map(|token| {
                    let child = &self.entries[&token];
                    (child.visible && child.builtin_id.is_none()).then(|| MenuItem {
                        token,
                        label: child.caption.to_string_lossy(),
                        enabled: self.access(token).is_ok()
                            && (child.kind == Kind::Popup
                                || !child.action.utf16_code_units().is_empty()),
                        separator_before: child.begin_group,
                        children: if child.kind == Kind::Popup {
                            Some(self.visible_children(token))
                        } else {
                            None
                        },
                    })
                })
                .collect()
        })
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
}

/// One application's Office command bars and their controls.
pub struct CommandBars {
    state: RefCell<State>,
}

impl Default for CommandBars {
    fn default() -> Self {
        let mut state = State {
            entries: BTreeMap::new(),
            next: BAR_LIST,
            popup: None,
        };
        state.insert(Entry::new(Kind::Bars, None, None));
        for (name, menus, visible) in [
            ("Worksheet Menu Bar", WORKSHEET_MENUS, true),
            ("Chart Menu Bar", CHART_MENUS, false),
        ] {
            let mut bar = Entry::new(Kind::Bar, Some(BAR_LIST), None);
            bar.builtin = true;
            bar.menu_bar = true;
            bar.visible = visible;
            bar.position = BAR_MENU;
            bar.caption = ExcelText::from_utf16_code_units(name.encode_utf16().collect());
            let bar = state
                .add(BAR_LIST, bar, &AutoValue::Missing)
                .expect("initial command bar");
            let controls = state.controls(bar).expect("initial command bar controls");
            for (caption, id) in menus {
                let mut menu = Entry::new(Kind::Popup, Some(controls), None);
                menu.caption = ExcelText::from_utf16_code_units(caption.encode_utf16().collect());
                menu.builtin = true;
                menu.builtin_id = Some(id);
                let menu = state.add(controls, menu, &AutoValue::Missing).expect("initial menu");
                // Add-ins ask File > New or Open whether a cell is being edited: Excel turns them off then.
                if id == 30002 {
                    let controls = state.controls(menu).expect("initial menu controls");
                    for (id, caption) in [(18, "&New..."), (23, "&Open...")] {
                        let mut button = Entry::new(Kind::Button, Some(controls), None);
                        button.builtin = true;
                        button.builtin_id = Some(id);
                        button.caption = ExcelText::from_utf16_code_units(caption.encode_utf16().collect());
                        state.add(controls, button, &AutoValue::Missing).expect("initial menu command");
                    }
                }
            }
        }
        let mut cell = Entry::new(Kind::Bar, Some(BAR_LIST), None);
        cell.builtin = true;
        cell.position = BAR_POPUP;
        cell.caption = ExcelText::from_utf16_code_units("Cell".encode_utf16().collect());
        let cell = state.add(BAR_LIST, cell, &AutoValue::Missing).expect("initial Cell command bar");
        let controls = state.controls(cell).expect("Cell command bar controls");
        let mut filter = Entry::new(Kind::Popup, Some(controls), None);
        filter.builtin = true;
        filter.caption = ExcelText::from_utf16_code_units("Filter".encode_utf16().collect());
        let filter = state.add(controls, filter, &AutoValue::Missing).expect("Cell filter menu");
        let controls = state.controls(filter).expect("Cell filter menu controls");
        for (id, caption, _) in CELL_FILTER_CONTROLS {
            let mut button = Entry::new(Kind::Button, Some(controls), None);
            button.builtin = true;
            button.builtin_id = Some(id);
            button.caption = ExcelText::from_utf16_code_units(caption.encode_utf16().collect());
            state.add(controls, button, &AutoValue::Missing).expect("selected-cell filter command");
        }
        // The shortcut menus of row and column headings and of sheet tabs, which macros turn off and on. They list
        // none of Excel's own commands yet.
        for name in ["Row", "Column", "Ply"] {
            let mut menu = Entry::new(Kind::Bar, Some(BAR_LIST), None);
            menu.builtin = true;
            menu.position = BAR_POPUP;
            menu.caption = ExcelText::from_utf16_code_units(name.encode_utf16().collect());
            state.add(BAR_LIST, menu, &AutoValue::Missing).expect("initial shortcut menu");
        }
        Self {
            state: RefCell::new(state),
        }
    }
}

impl CommandBars {
    /// The built-in active-cell filter addressed by the object and whether it is enabled.
    pub fn selected_cell_filter(&self, target: &ObjectRef) -> Option<(SelectedCellFilter, bool)> {
        let ObjectKey::Host(token) = target.key else {
            return None;
        };
        let state = self.state.borrow();
        let entry = state.entries.get(&token)?;
        if target.interface != Kind::Button.interface() || entry.kind != Kind::Button {
            return None;
        }
        let id = entry.builtin_id?;
        CELL_FILTER_CONTROLS.iter().find(|&(known, _, _)| *known == id)
            .map(|&(_, _, action)| (action, entry.enabled))
    }

    /// Whether `target` is the application's CommandBars collection itself.
    pub fn is_collection(target: &ObjectRef) -> bool {
        target.key == ObjectKey::Host(BAR_LIST) && target.interface == Kind::Bars.interface()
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
        let mut state = self.state.borrow_mut();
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
            (Bars | Controls, "Item", Get | Method) => Ok(AutoValue::Object(
                state.object(state.entry_at(token, call.arg(0))?)?,
            )),
            // The menu bar that shows. Excel shows the Worksheet Menu Bar unless a chart is active.
            (Bars, "ActiveMenuBar", Get) => {
                let shown = entry.children.iter().copied()
                    .find(|bar| state.entries.get(bar).is_some_and(|bar| bar.menu_bar && bar.visible));
                shown.map_or(Ok(AutoValue::Empty), |bar| state.object(bar).map(AutoValue::Object))
            }
            (Bars | Bar, "FindControl", Method) => state.find_control(token, call),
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
                entry.caption = string(call.arg(0))?;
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
                    10 => Popup,
                    _ => return Err(unmodelled(call)),
                };
                if (!missing(call.arg(1)) && integer(call.arg(1))? != CUSTOM_CONTROL_ID)
                    || !missing(call.arg(2))
                    || (!missing(call.arg(4)) && !crate::geometry::boolean(call.arg(4))?)
                {
                    return Err(unmodelled(call));
                }
                let token = state.add(token, Entry::new(role, Some(token), owner), call.arg(3))?;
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
            (Bar, "ShowPopup", Method) => {
                if entry.position != BAR_POPUP || !entry.enabled {
                    return Err(AutoError::excel(1004, "This command bar cannot be shown as a popup"));
                }
                let coordinate = |value| (!missing(value)).then(|| integer(value)).transpose();
                let at = (coordinate(call.arg(0))?, coordinate(call.arg(1))?);
                let generation = state.new_token();
                state.popup = Some(OpenPopup { bar: token, token: generation, at });
                Ok(AutoValue::Empty)
            }
            (Bar | Popup | Button, "BuiltIn", Get) => {
                Ok(AutoValue::Bool(entry.builtin))
            }
            (Popup | Button, "Id", Get) => Ok(AutoValue::I4(entry.builtin_id.unwrap_or(CUSTOM_CONTROL_ID))),
            (Popup | Button, "Type", Get) => Ok(AutoValue::I4(entry.kind.control_type().unwrap())),
            (Bar, "Type", Get) if entry.builtin => {
                Ok(AutoValue::I4(if entry.menu_bar { 1 } else { 2 }))
            }
            (Bar | Popup | Button, "Delete", Method) => {
                if entry.kind == Bar && entry.builtin {
                    return Err(AutoError::excel(
                        1004,
                        "A built-in command bar cannot be deleted",
                    ));
                }
                state.remove(token);
                Ok(AutoValue::Empty)
            }
            (Button, "Style", Get) => Ok(AutoValue::I4(entry.style)),
            (Button, "Style", Put) => {
                // Excel keeps every value from 0 to 15, also those MsoButtonStyle does not name.
                let style = integer(call.arg(0))?;
                if !(0..=15).contains(&style) {
                    return Err(AutoError::Status(FAILED));
                }
                state.entries.get_mut(&token).unwrap().style = style;
                Ok(AutoValue::Empty)
            }
            (Bar | Popup | Button, _, Get | Put) => {
                let entry = state.entries.get_mut(&token).unwrap();
                let member = match name {
                    "Caption" | "Name" => Some(&mut entry.caption),
                    "OnAction" => Some(&mut entry.action),
                    "Tag" => Some(&mut entry.tag),
                    _ => None,
                };
                if let Some(text) = member {
                    if operation == Get {
                        return Ok(AutoValue::Text(text.clone()));
                    }
                    *text = string(call.arg(0))?;
                } else if name == "FaceId" {
                    if operation == Get {
                        return Ok(AutoValue::I4(entry.face));
                    }
                    entry.face = integer(call.arg(0))?;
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
                    *flag = crate::geometry::boolean(call.arg(0))?;
                }
                Ok(AutoValue::Empty)
            }
            _ => Err(unmodelled(call)),
        }
    }

    /// Snapshot menu groups created by workbook macros.
    pub fn menus(&self) -> Vec<Menu> {
        let state = self.state.borrow();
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
            if token == BUILTIN_WORKSHEET_BAR && let Some(controls) = bar.controls {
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

    /// Snapshot the shortcut menu currently displayed by ShowPopup.
    pub fn popup(&self) -> Option<PopupMenu> {
        let state = self.state.borrow();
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
        let mut state = self.state.borrow_mut();
        if state.popup.is_some_and(|popup| popup.token == token) {
            state.popup = None;
        }
    }

    /// Resolve a live menu press to the workbook and procedure that registered it.
    pub fn action(&self, token: u64, opening: Option<u64>) -> Result<(u64, String), AutoError> {
        let mut state = self.state.borrow_mut();
        if state.access(token)? != opening {
            return Err(AutoError::excel(1004, "This command is unavailable"));
        }
        let entry = &state.entries[&token];
        let call = entry.action.to_string_lossy();
        let Some(workbook) = entry.owner.filter(|_| entry.kind == Kind::Button && !call.is_empty()) else {
            return Err(AutoError::excel(1004, "This command has no assigned macro"));
        };
        if opening.is_some() {
            state.popup = None;
        }
        Ok((workbook, call))
    }

    /// Remove workbook-owned menus when the workbook leaves the application.
    pub fn detach(&self, workbook: u64) {
        let mut state = self.state.borrow_mut();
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

fn string(value: &AutoValue) -> Result<ExcelText, AutoError> {
    let AutoValue::Text(text) = value else {
        return Err(crate::geometry::type_mismatch());
    };
    Ok(text.clone())
}

fn missing(value: &AutoValue) -> bool {
    matches!(value, AutoValue::Missing | AutoValue::Empty)
}

fn unmodelled(call: &Call<'_>) -> AutoError {
    AutoError::not_modelled(call.label(), "dc-gvj4p")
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
        assert_eq!(object(invoke(&bar, "FindControl", Method, recursive)), nested);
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
        assert_eq!(bars.action(command.token, Some(shown.token)).unwrap(), (11, "RecordSelection".into()));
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
        assert_eq!(bars.action(menus[0].items[0].token, None).unwrap(), (11, "RecordSelection".into()));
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
        assert_eq!(bars.state.borrow().entries.values().filter(|entry| entry.owner.is_some()).count(), 0);
    }
}
