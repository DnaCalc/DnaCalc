//! The Office CommandBars object model used by workbook macros and the native COM projection.

use crate::{
    AutoError, AutoValue, Call, Descriptor, InterfaceId, InvokeKind, ObjectKey, ObjectRef,
};
use calc_value::ExcelText;
use std::{cell::RefCell, collections::BTreeMap};

type Reply = Result<AutoValue, AutoError>;
const BAR_LIST: u64 = 1;
const BUILTIN_WORKSHEET_BAR: u64 = 2;
const BAD_INDEX: i32 = 0x8002_000b_u32 as i32;
const BAD_ARGUMENT: i32 = 0x8007_0057_u32 as i32;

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
    owner: Option<u64>,
    caption: ExcelText,
    action: ExcelText,
    tag: ExcelText,
    visible: bool,
    enabled: bool,
    begin_group: bool,
    face: i32,
}

impl Entry {
    fn new(kind: Kind, parent: Option<u64>, owner: Option<u64>) -> Self {
        Self {
            kind,
            parent,
            children: Vec::new(),
            controls: None,
            owner,
            caption: ExcelText::from_utf16_code_units(Vec::new()),
            action: ExcelText::from_utf16_code_units(Vec::new()),
            tag: ExcelText::from_utf16_code_units(Vec::new()),
            visible: true,
            enabled: true,
            begin_group: false,
            face: 0,
        }
    }
}

struct State {
    entries: BTreeMap<u64, Entry>,
    next: u64,
}

impl State {
    fn insert(&mut self, entry: Entry) -> u64 {
        let token = self.next;
        self.next = self
            .next
            .checked_add(1)
            .expect("command bar tokens exhausted");
        self.entries.insert(token, entry);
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

    fn entry_at(&self, parent: u64, index: &AutoValue) -> Result<u64, AutoError> {
        let children = &self
            .entries
            .get(&parent)
            .ok_or(AutoError::Disconnected)?
            .children;
        let found = if let Some(caption) = index.as_text() {
            children.iter().copied().find(|child| {
                self.entries[child]
                    .caption
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&caption)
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
            pending.extend(entry.children);
        }
    }

    fn access(&self, token: u64) -> Result<(), AutoError> {
        let mut next = Some(token);
        while let Some(token) = next {
            let entry = self.entries.get(&token).ok_or(AutoError::Disconnected)?;
            if !entry.enabled || !entry.visible {
                return Err(AutoError::excel(1004, "This command is unavailable"));
            }
            next = entry.parent;
        }
        Ok(())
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
                    child.visible.then(|| MenuItem {
                        token,
                        label: child.caption.to_string_lossy(),
                        enabled: child.enabled
                            && parent.enabled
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
        };
        state.insert(Entry::new(Kind::Bars, None, None));
        let mut bar = Entry::new(Kind::Bar, Some(BAR_LIST), None);
        bar.caption =
            ExcelText::from_utf16_code_units("Worksheet Menu Bar".encode_utf16().collect());
        state
            .add(BAR_LIST, bar, &AutoValue::Missing)
            .expect("initial command bar");
        Self {
            state: RefCell::new(state),
        }
    }
}

impl CommandBars {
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
            (Bar | Popup, "Controls", Get) => {
                let controls = state.controls(token)?;
                Ok(AutoValue::Object(state.object(controls)?))
            }
            (Bars, "Add", Method) => {
                let mut entry = Entry::new(Bar, Some(token), owner);
                entry.caption = string(call.arg(0))?;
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
                if (!missing(call.arg(1)) && integer(call.arg(1))? != 1)
                    || !missing(call.arg(2))
                    || (!missing(call.arg(4)) && !crate::geometry::boolean(call.arg(4))?)
                {
                    return Err(unmodelled(call));
                }
                let token = state.add(token, Entry::new(role, Some(token), owner), call.arg(3))?;
                Ok(AutoValue::Object(state.object(token)?))
            }
            (Bar | Popup | Button, "Delete", Method) => {
                if entry.kind == Bar && token == BUILTIN_WORKSHEET_BAR {
                    return Err(AutoError::excel(
                        1004,
                        "A built-in command bar cannot be deleted",
                    ));
                }
                state.remove(token);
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
        state.entries[&BAR_LIST]
            .children
            .iter()
            .copied()
            .filter_map(|token| {
                let bar = &state.entries[&token];
                if !bar.visible {
                    return None;
                }
                let items = state.visible_children(token);
                (!items.is_empty()).then(|| Menu {
                    name: bar.caption.to_string_lossy(),
                    items,
                })
            })
            .collect()
    }

    /// Resolve a live menu press to the workbook and procedure that registered it.
    pub fn action(&self, token: u64) -> Result<(u64, String), AutoError> {
        let state = self.state.borrow();
        state.access(token)?;
        let entry = &state.entries[&token];
        let call = entry.action.to_string_lossy();
        match (entry.kind, entry.owner) {
            (Kind::Button, Some(workbook)) if !call.is_empty() => Ok((workbook, call)),
            _ => Err(AutoError::excel(1004, "This command has no assigned macro")),
        }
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
