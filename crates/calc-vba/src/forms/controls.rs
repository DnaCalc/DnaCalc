//! The live controls of a shown UserForm: their properties, lists and events.
//!
//! A control is a host object typed by its MSForms class. The form's class declares it
//! `WithEvents`, as Excel's own form class does (`F3Dynamic.UserForm`: `WithEvents ProbeList As
//! ListBox`, smc7 answers), so `CommandButton1_Click` is an ordinary event handler: the typed
//! route subscribes through [`HostObjectServices::subscribe_event`], the interpreter through
//! `advise_events` (see `runtime::spreadsheet`).

use super::design::{ControlDesign, ControlKind};
use calc_object_model::descriptor::{Descriptor, InvokeKind};
use calcvba_host_api::object::{
    DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, EventCallback, EventDescriptor,
    EventSubscription, HostObjectServices,
};
use calcvba_host_api::{self as api, HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_oxir::OxTy;
use calcvba_runtime::Variant;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use crate::descriptor::interface_iid_bytes;

pub(crate) fn fault(number: i32) -> TypedFault {
    TypedFault {
        number,
        description: calcvba_runtime::default_error_message(number).into(),
        source: None,
        help_file: None,
        help_context: None,
    }
}

pub(crate) fn refused(detail: &str) -> TypedFault {
    let reason = format!("{detail} (dc-3ir9d)");
    crate::events::record_event_refusal(reason.clone());
    TypedFault {
        description: reason,
        ..fault(438)
    }
}

/// What a control holds beside its saved design.
#[derive(Clone, Debug, Default)]
pub(crate) struct ListState {
    /// Rows of columns.
    pub rows: Vec<Vec<String>>,
    /// The current row, -1 for none.
    pub index: i32,
    /// Selected rows of a multi-select ListBox.
    pub selected: Vec<bool>,
}

/// A check control's value: `None` is Null.
pub(crate) type Check = Option<bool>;

pub(crate) struct Control {
    pub(crate) own: Weak<Self>,
    pub(crate) form: Weak<super::Form>,
    pub(crate) state: RefCell<ControlDesign>,
    pub(crate) list: RefCell<ListState>,
    pub(crate) check: Cell<Check>,
    pub(crate) number: Cell<i32>,
    /// How many times the value changed: the form compares it around the person's input.
    pub(crate) changes: Cell<u32>,
    /// The ControlSource cell's value as the control last saw it: the control follows the cell
    /// only when it changes, so the person's unsaved typing stays.
    seen: RefCell<Option<String>>,
    interface: InterfaceId,
    extender: Option<InterfaceId>,
    events: Option<calc_object_model::descriptor::InterfaceId>,
    /// Typed-route handlers by folded event name; a dropped token unsubscribes.
    typed: RefCell<Vec<(String, Weak<()>, EventCallback)>>,
    /// Interpreter subscriptions: (key, live token).
    advised: RefCell<Vec<(u64, Weak<()>)>>,
}

impl Control {
    pub(crate) fn new(form: Weak<super::Form>, design: ControlDesign) -> Rc<Self> {
        let descriptor = Descriptor::get();
        let class = descriptor
            .id_in("MSForms", design.kind.class())
            .expect("MSForms control class");
        let events = descriptor
            .ty(class)
            .coclass_interfaces
            .iter()
            .find(|i| i.source && i.default)
            .and_then(|i| descriptor.id_near(class, &i.name));
        let extender = descriptor
            .id_in("MSForms", "Control")
            .map(|control| interface_iid_bytes(descriptor.default_interface(control)));
        let check = design.kind.is_check().then(|| match design.value.as_str() {
            "1" | "-1" | "True" => Some(true),
            "" if design.kind == ControlKind::OptionButton => Some(false),
            "" | "0" | "False" => Some(false),
            _ => None,
        });
        let number = design.value.parse().unwrap_or(0);
        Rc::new_cyclic(|own| Self {
            own: own.clone(),
            form,
            interface: interface_iid_bytes(descriptor.default_interface(class)),
            extender,
            events,
            check: Cell::new(check.flatten()),
            number: Cell::new(number),
            changes: Cell::new(0),
            seen: RefCell::new(None),
            list: RefCell::new(ListState {
                index: -1,
                ..Default::default()
            }),
            state: RefCell::new(design),
            typed: RefCell::new(Vec::new()),
            advised: RefCell::new(Vec::new()),
        })
    }

    pub(crate) fn kind(&self) -> ControlKind {
        self.state.borrow().kind
    }

    pub(crate) fn name(&self) -> String {
        self.state.borrow().name.clone()
    }

    pub(crate) fn object(&self) -> HostObject {
        let own = self.own.upgrade().expect("live control");
        let identity = Rc::as_ptr(&own).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        unsafe { HostObject::new_with_services(self.interface, vec![], own.clone(), identity, own) }
    }

    pub(crate) fn variant(&self) -> Variant {
        Variant::from_object_ref(self.object().object_ref())
    }

    /// Subscribe an interpreter sink for `interface` (the class's event interface).
    pub(crate) fn advise(&self, interface: &str, key: u64) -> Result<Rc<()>, i32> {
        let descriptor = Descriptor::get();
        let matches = self.events.is_some_and(|events| {
            calc_object_model::descriptor::Guid::parse(interface)
                .zip(calc_object_model::descriptor::Guid::parse(&descriptor.ty(events).guid))
                .is_some_and(|(a, b)| a == b)
        });
        if !matches {
            return Err(459);
        }
        let token = Rc::new(());
        self.advised.borrow_mut().push((key, Rc::downgrade(&token)));
        Ok(token)
    }

    /// Run the handlers of `event` with no arguments.
    pub(crate) fn fire(&self, event: &str, context: &mut TypedContext) -> Result<(), TypedFault> {
        if let Some(form) = self.form.upgrade() {
            form.control_event(&self.name(), event, context)?;
        }
        let folded = event.to_ascii_lowercase();
        let typed: Vec<EventCallback> = {
            let mut typed = self.typed.borrow_mut();
            typed.retain(|(_, token, _)| token.strong_count() > 0);
            typed
                .iter()
                .filter(|(name, _, _)| *name == folded)
                .map(|(_, _, callback)| callback.clone())
                .collect()
        };
        for callback in typed {
            let result = api::with_native_call(context, || callback(&mut []));
            if let Some(failure) = api::take_unhandled_event_failure(context) {
                return Err(match failure {
                    api::UnhandledEventFailure::Runtime(fault) => fault,
                    api::UnhandledEventFailure::Compile(message) => TypedFault {
                        description: message,
                        ..fault(35)
                    },
                });
            }
            result.map_err(fault)?;
        }
        let keys: Vec<u64> = {
            let mut advised = self.advised.borrow_mut();
            advised.retain(|(_, token)| token.strong_count() > 0);
            advised.iter().map(|(key, _)| *key).collect()
        };
        if !keys.is_empty() {
            let descriptor = Descriptor::get();
            let Some(dispid) = self.events.and_then(|events| descriptor.dispid_of(events, event))
            else {
                return Ok(());
            };
            for key in keys {
                calcvba_runtime::events::deliver(key, dispid, &[]).map_err(|fault| TypedFault {
                    number: fault.number,
                    description: fault.description.to_string(),
                    source: Some(fault.source.to_string()),
                    help_file: None,
                    help_context: None,
                })?;
            }
        }
        Ok(())
    }

    fn changed(&self, context: &mut TypedContext, click: bool) -> Result<(), TypedFault> {
        self.changes.set(self.changes.get().wrapping_add(1));
        if let Some(form) = self.form.upgrade() {
            form.mark_dirty();
            form.note_change(self);
        }
        self.fire("Change", context)?;
        if click {
            self.fire("Click", context)?;
        }
        Ok(())
    }

    fn bound_rows(&self) -> bool {
        !self.state.borrow().row_source.is_empty()
    }

    /// The list from a RowSource range's value: its rows, each cell as text.
    pub(crate) fn fill_rows(&self, value: &Variant) {
        let text = |cell: &Variant| if is_null(cell) { String::new() } else { text_of(cell).unwrap_or_default() };
        let rows: Vec<Vec<String>> = match value.as_safearray() {
            Some(array) => {
                let bounds = array.bounds().unwrap_or_default();
                let cells = array.variant_elements().unwrap_or_default();
                match bounds.as_slice() {
                    [rows, columns] => {
                        let (rows, columns) = (rows.count as usize, columns.count as usize);
                        (0..rows)
                            .map(|r| (0..columns).map(|c| cells.get(r + c * rows).map_or(String::new(), text)).collect())
                            .collect()
                    }
                    _ => cells.iter().map(|cell| vec![text(cell)]).collect(),
                }
            }
            None => vec![vec![text(value)]],
        };
        let mut list = self.list.borrow_mut();
        if list.rows == rows {
            return;
        }
        if list.index >= rows.len() as i32 {
            list.index = -1;
        }
        list.selected.resize(rows.len(), false);
        list.rows = rows;
        drop(list);
        if let Some(form) = self.form.upgrade() {
            form.mark_dirty();
        }
    }

    /// The control wrote `value` to its ControlSource cell: that is the cell's value it has seen.
    pub(crate) fn wrote_cell(&self, value: &Variant) {
        let text = if is_null(value) { String::new() } else { text_of(value).unwrap_or_default() };
        *self.seen.borrow_mut() = Some(text);
    }

    /// The value a ControlSource cell takes from the control.
    pub(crate) fn bound_value(&self) -> Variant {
        match self.kind() {
            ControlKind::TextBox | ControlKind::ComboBox => Variant::from_string(self.state.borrow().value.as_str()),
            kind if kind.is_check() => self.check.get().map_or_else(Variant::null, Variant::from_bool),
            kind if kind.has_list() => self.list_value(),
            ControlKind::ScrollBar | ControlKind::SpinButton => Variant::from_i32(self.number.get()),
            _ => Variant::empty(),
        }
    }

    /// The control's value from its ControlSource cell, without events: the cell, not code, set it.
    pub(crate) fn follow_cell(&self, value: &Variant) -> bool {
        let text = if is_null(value) { String::new() } else { text_of(value).unwrap_or_default() };
        if self.seen.borrow().as_deref() == Some(text.as_str()) {
            return false;
        }
        *self.seen.borrow_mut() = Some(text.clone());
        let changed = match self.kind() {
            ControlKind::TextBox | ControlKind::ComboBox => {
                let mut state = self.state.borrow_mut();
                let changed = state.value != text;
                state.value = text;
                changed
            }
            kind if kind.is_check() => {
                let check = if text.is_empty() { Some(false) } else { bool_of(value).ok() };
                self.check.replace(check) != check
            }
            ControlKind::ListBox => {
                let column = usize::from(self.state.borrow().bound_column.max(1)) - 1;
                let found = self.list.borrow().rows.iter().position(|row| row.get(column).is_some_and(|cell| *cell == text));
                let index = found.map_or(-1, |found| found as i32);
                self.list.borrow_mut().index != index && {
                    self.list.borrow_mut().index = index;
                    true
                }
            }
            _ => false,
        };
        if changed && let Some(form) = self.form.upgrade() {
            form.mark_dirty();
        }
        changed
    }

    /// The text a list row shows in `column` (0-based).
    fn cell(&self, row: usize, column: usize) -> Option<String> {
        self.list.borrow().rows.get(row)?.get(column).cloned()
    }

    fn list_value(&self) -> Variant {
        let (index, bound) = (self.list.borrow().index, self.state.borrow().bound_column);
        if self.kind() == ControlKind::ComboBox {
            return Variant::from_string(self.state.borrow().value.as_str());
        }
        if index < 0 {
            return Variant::null();
        }
        let column = usize::from(bound.max(1)) - 1;
        match self.cell(index as usize, column) {
            Some(text) => Variant::from_string(text.as_str()),
            None => Variant::null(),
        }
    }

    fn list_text(&self) -> String {
        if self.kind() == ControlKind::ComboBox {
            return self.state.borrow().value.clone();
        }
        let index = self.list.borrow().index;
        let column = self.state.borrow().text_column;
        let column = if column <= 0 { 0 } else { column as usize - 1 };
        (index >= 0)
            .then(|| self.cell(index as usize, column))
            .flatten()
            .unwrap_or_default()
    }

    /// A SpinButton's arrow: the value moves by SmallChange within Min and Max (Change), then
    /// SpinUp or SpinDown, which Excel 20625 raises at the limit too (f5-events).
    pub(crate) fn spin(&self, up: bool, context: &mut TypedContext) -> Result<(), TypedFault> {
        let (low, high, step) = {
            let state = self.state.borrow();
            (state.min.min(state.max), state.min.max(state.max), state.small_change)
        };
        let number = self.number.get();
        let next = if up { number.saturating_add(step) } else { number.saturating_sub(step) }.clamp(low, high);
        if next != number {
            self.number.set(next);
            self.changed(context, false)?;
        }
        self.fire(if up { "SpinUp" } else { "SpinDown" }, context)
    }

    /// Select `index` (-1 for none) as the person or code does.
    pub(crate) fn select(&self, index: i32, context: &mut TypedContext) -> Result<(), TypedFault> {
        let rows = self.list.borrow().rows.len() as i32;
        if index < -1 || index >= rows {
            return Err(fault(380));
        }
        if self.list.borrow().index == index {
            return Ok(());
        }
        self.list.borrow_mut().index = index;
        if self.kind() == ControlKind::ComboBox {
            let text = if index < 0 { String::new() } else { self.list_text_at(index as usize) };
            self.state.borrow_mut().value = text;
        }
        // Excel 20625: ListIndex = -1 raises Change only (frm1 windows-answers).
        self.changed(context, index >= 0)
    }

    fn list_text_at(&self, row: usize) -> String {
        let column = self.state.borrow().text_column;
        let column = if column <= 0 { 0 } else { column as usize - 1 };
        self.cell(row, column).unwrap_or_default()
    }

    /// Set the text of a TextBox or ComboBox as typing (`by_code` false) or code does.
    ///
    /// Excel 20625 (frm1 windows-answers): code that sets a ComboBox to a list item, in any case,
    /// takes the item's text and raises Change then Click; text not in the list, and typing,
    /// raise Change only.
    pub(crate) fn set_text(&self, text: &str, by_code: bool, context: &mut TypedContext) -> Result<(), TypedFault> {
        let mut text = text.to_owned();
        let mut found = None;
        if self.kind() == ControlKind::ComboBox {
            let column = self.state.borrow().text_column;
            let column = if column <= 0 { 0 } else { column as usize - 1 };
            found = self.list.borrow().rows.iter().position(|row| {
                row.get(column).is_some_and(|cell| {
                    if by_code { cell.eq_ignore_ascii_case(&text) } else { *cell == text }
                })
            });
            if let Some(row) = found
                && by_code
            {
                text = self.list_text_at(row);
            }
        }
        if self.state.borrow().value == text {
            return Ok(());
        }
        self.state.borrow_mut().value = text;
        if self.kind() == ControlKind::ComboBox {
            self.list.borrow_mut().index = found.map_or(-1, |found| found as i32);
        }
        self.changed(context, by_code && found.is_some())
    }

    /// Set a check control's value; an OptionButton turned on turns off the others in its group.
    pub(crate) fn set_check(&self, value: Check, context: &mut TypedContext) -> Result<(), TypedFault> {
        if self.check.get() == value {
            return Ok(());
        }
        self.check.set(value);
        if self.kind() == ControlKind::OptionButton
            && value == Some(true)
            && let Some(form) = self.form.upgrade()
        {
            let (group, parent) = {
                let state = self.state.borrow();
                (state.group_name.clone(), state.parent)
            };
            for other in form.controls() {
                if Rc::ptr_eq(&other, &self.own.upgrade().expect("live control"))
                    || other.kind() != ControlKind::OptionButton
                {
                    continue;
                }
                let same = {
                    let state = other.state.borrow();
                    if group.is_empty() {
                        state.group_name.is_empty() && state.parent == parent
                    } else {
                        state.group_name.eq_ignore_ascii_case(&group)
                    }
                };
                if same && other.check.get() != Some(false) {
                    other.check.set(Some(false));
                    other.changed(context, false)?;
                }
            }
        }
        // Excel 20625: Click follows Change only when the control is on, or a CheckBox or
        // ToggleButton turned off; Null, and an OptionButton turned off, raise Change only.
        let click = match self.kind() {
            ControlKind::OptionButton => value == Some(true),
            _ => value.is_some(),
        };
        self.changed(context, click)
    }

    pub(crate) fn set_selected(&self, row: usize, on: bool, context: &mut TypedContext) -> Result<(), TypedFault> {
        let multi = self.state.borrow().multi_select != 0;
        if !multi {
            return self.select(if on { row as i32 } else { -1 }, context);
        }
        {
            let mut list = self.list.borrow_mut();
            if row >= list.rows.len() {
                return Err(fault(381));
            }
            let len = list.rows.len();
            list.selected.resize(len, false);
            if list.selected[row] == on {
                return Ok(());
            }
            list.selected[row] = on;
            list.index = row as i32;
        }
        self.changed(context, false)
    }

    fn add_item(&self, args: &[Variant], context: &mut TypedContext) -> Result<Variant, TypedFault> {
        let text = match args.first() {
            None => String::new(),
            Some(value) if missing(value) => String::new(),
            Some(value) => text_of(value)?,
        };
        let columns = (self.state.borrow().column_count.max(1)) as usize;
        let mut row = vec![String::new(); columns];
        row[0] = text;
        let at = match args.get(1) {
            Some(value) if !missing(value) => {
                let index = long_of(value)?;
                if index < 0 || index as usize > self.list.borrow().rows.len() {
                    return Err(fault(-2_147_024_809)); // E_INVALIDARG
                }
                Some(index as usize)
            }
            _ => None,
        };
        {
            let mut list = self.list.borrow_mut();
            match at {
                Some(at) => {
                    list.rows.insert(at, row);
                    if list.index >= at as i32 {
                        list.index += 1;
                    }
                }
                None => list.rows.push(row),
            }
            let len = list.rows.len();
            list.selected.resize(len, false);
        }
        let _ = context;
        if let Some(form) = self.form.upgrade() {
            form.mark_dirty();
        }
        Ok(Variant::empty())
    }

    fn list_member(&self, kind: DynamicMemberKind, args: &[Variant]) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Let};
        match (kind, args) {
            (Get, []) => {
                // The whole list as a 2-D array of rows and columns.
                let list = self.list.borrow();
                let columns = (self.state.borrow().column_count.max(1)) as usize;
                if list.rows.is_empty() {
                    return Ok(Variant::null());
                }
                let mut values = Vec::with_capacity(list.rows.len() * columns);
                // Column-major, as a SAFEARRAY stores (row, column) with the first index fastest.
                for column in 0..columns {
                    for row in &list.rows {
                        values.push(match row.get(column) {
                            Some(text) => Variant::from_string(text.as_str()),
                            None => Variant::null(),
                        });
                    }
                }
                let rows = list.rows.len() as u32;
                Ok(Variant::from_safearray(calcvba_runtime::safe_array::SafeArray::from_variants_nd(
                    vec![
                        calcvba_runtime::safe_array::SafeArrayBound { count: rows, lower: 0 },
                        calcvba_runtime::safe_array::SafeArrayBound { count: columns as u32, lower: 0 },
                    ],
                    values,
                )))
            }
            (Get, [row]) | (Get, [row, _]) => {
                let row = long_of(row)?;
                let column = match args.get(1) {
                    Some(column) if !missing(column) => long_of(column)?,
                    _ => 0,
                };
                if row < 0 || column < 0 {
                    return Err(fault(381));
                }
                let list = self.list.borrow();
                let Some(cells) = list.rows.get(row as usize) else {
                    return Err(fault(381));
                };
                Ok(match cells.get(column as usize) {
                    Some(text) => Variant::from_string(text.as_str()),
                    None => Variant::null(),
                })
            }
            (Let, [value]) => self.set_list(value),
            (Let, [row, value]) | (Let, [row, _, value]) => {
                let row = long_of(row)?;
                let column = match args {
                    [_, column, _] if !missing(column) => long_of(column)?,
                    _ => 0,
                };
                let text = text_of(value)?;
                let columns = (self.state.borrow().column_count.max(1)) as usize;
                let mut list = self.list.borrow_mut();
                let Some(cells) = (row >= 0).then(|| list.rows.get_mut(row as usize)).flatten() else {
                    return Err(fault(381));
                };
                if column < 0 || column as usize >= columns.max(cells.len()) {
                    return Err(fault(381));
                }
                if cells.len() <= column as usize {
                    cells.resize(column as usize + 1, String::new());
                }
                cells[column as usize] = text;
                drop(list);
                if let Some(form) = self.form.upgrade() {
                    form.mark_dirty();
                }
                Ok(Variant::empty())
            }
            _ => Err(fault(450)),
        }
    }

    /// `List = array`: a 1-D array is one column; a 2-D array is rows by columns.
    fn set_list(&self, value: &Variant) -> Result<Variant, TypedFault> {
        let Some(array) = value.as_safearray() else {
            return Err(fault(381));
        };
        let bounds = array.bounds().unwrap_or_default();
        let cells = array.variant_elements().ok_or_else(|| fault(381))?;
        let rows: Vec<Vec<String>> = match bounds.as_slice() {
            [_] => cells.iter().map(|cell| Ok(vec![text_of(cell)?])).collect::<Result<_, TypedFault>>()?,
            [rows, columns] => {
                let (rows, columns) = (rows.count as usize, columns.count as usize);
                (0..rows)
                    .map(|r| {
                        (0..columns)
                            .map(|c| cells.get(r + c * rows).map_or(Ok(String::new()), text_of))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .collect::<Result<_, _>>()?
            }
            _ => return Err(fault(381)),
        };
        let mut list = self.list.borrow_mut();
        list.selected = vec![false; rows.len()];
        list.rows = rows;
        list.index = -1;
        drop(list);
        if let Some(form) = self.form.upgrade() {
            form.mark_dirty();
        }
        Ok(Variant::empty())
    }

    pub(crate) fn invoke(
        &self,
        name: Option<&str>,
        kind: DynamicMemberKind,
        args: &[Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Let, Method, Set};
        let control_kind = self.kind();
        let folded = match name {
            Some(name) if !name.is_empty() => name.to_ascii_lowercase(),
            _ => self.default_member(),
        };
        let property = matches!(kind, Get | Let);
        macro_rules! design_get {
            ($field:ident, $make:expr) => {{
                let value = self.state.borrow().$field.clone();
                #[allow(clippy::redundant_closure_call)]
                Ok(($make)(value))
            }};
        }
        let mark = || {
            if let Some(form) = self.form.upgrade() {
                form.mark_dirty();
            }
        };
        // A bound control reads its cells again when code reads it: Excel's list and value follow
        // a cell the macro just wrote (f6-values 130-131, 173-174).
        if (matches!(kind, Get) && matches!(folded.as_str(), "list" | "listcount" | "column" | "value" | "text" | "listindex")
            || matches!(kind, Method) && matches!(folded.as_str(), "list" | "column"))
            && {
                let state = self.state.borrow();
                !state.row_source.is_empty() || !state.control_source.is_empty()
            }
            && let Some(form) = self.form.upgrade()
        {
            form.refresh_control(self, context)?;
        }
        match (folded.as_str(), kind, args) {
            ("name", Get, []) => Ok(Variant::from_string(self.name().as_str())),
            ("caption", Get, []) => design_get!(caption, |v: String| Variant::from_string(v.as_str())),
            ("caption", Let, [value]) => {
                let text = text_of(value)?;
                self.state.borrow_mut().caption = text;
                mark();
                Ok(Variant::empty())
            }
            ("tag" | "controltiptext" | "controlsource" | "rowsource" | "groupname", Get, []) => {
                let state = self.state.borrow();
                let text = match folded.as_str() {
                    "tag" => &state.tag,
                    "controltiptext" => &state.tip,
                    "controlsource" => &state.control_source,
                    "rowsource" => &state.row_source,
                    _ => &state.group_name,
                };
                Ok(Variant::from_string(text.as_str()))
            }
            ("tag" | "controltiptext" | "groupname", Let, [value]) => {
                let text = text_of(value)?;
                let mut state = self.state.borrow_mut();
                match folded.as_str() {
                    "tag" => state.tag = text,
                    "controltiptext" => state.tip = text,
                    _ => state.group_name = text,
                }
                drop(state);
                mark();
                Ok(Variant::empty())
            }
            ("rowsource" | "controlsource", Let, [value]) => {
                let text = text_of(value)?;
                let read = match (text.is_empty(), self.form.upgrade()) {
                    (true, _) => None,
                    (false, Some(form)) => Some(form.read_range(&text, context)?.ok_or_else(|| fault(380))?),
                    (false, None) => return Err(fault(380)),
                };
                if folded == "rowsource" {
                    self.state.borrow_mut().row_source = text;
                    match read {
                        Some(value) => self.fill_rows(&value),
                        // An emptied RowSource empties the list (f6-values 141-142).
                        None => *self.list.borrow_mut() = ListState { index: -1, ..Default::default() },
                    }
                } else {
                    self.state.borrow_mut().control_source = text;
                    if let Some(value) = read {
                        self.follow_cell(&value);
                    }
                }
                mark();
                Ok(Variant::empty())
            }
            ("left" | "top" | "width" | "height", Get, []) => {
                let state = self.state.borrow();
                let value = match folded.as_str() {
                    "left" => state.left,
                    "top" => state.top,
                    "width" => state.width,
                    _ => state.height,
                };
                Ok(Variant::from_f32(value))
            }
            ("left" | "top" | "width" | "height", Let, [value]) => {
                let value = single_of(value)?;
                if folded == "width" || folded == "height" {
                    if value < 0.0 {
                        return Err(fault(380));
                    }
                }
                let mut state = self.state.borrow_mut();
                match folded.as_str() {
                    "left" => state.left = value,
                    "top" => state.top = value,
                    "width" => state.width = value,
                    _ => state.height = value,
                }
                drop(state);
                mark();
                Ok(Variant::empty())
            }
            ("move", Method, values) if values.len() <= 5 => {
                let mut state = self.state.borrow_mut();
                for (index, value) in values.iter().take(4).enumerate() {
                    if missing(value) {
                        continue;
                    }
                    let value = single_of(value)?;
                    match index {
                        0 => state.left = value,
                        1 => state.top = value,
                        2 => state.width = value.max(0.0),
                        _ => state.height = value.max(0.0),
                    }
                }
                drop(state);
                mark();
                Ok(Variant::empty())
            }
            (
                "visible" | "enabled" | "locked" | "tabstop" | "wordwrap" | "multiline" | "autosize"
                | "default" | "cancel",
                Get,
                [],
            ) => {
                let state = self.state.borrow();
                Ok(Variant::from_bool(match folded.as_str() {
                    "visible" => state.visible,
                    "enabled" => state.enabled,
                    "locked" => state.locked,
                    "tabstop" => state.tab_stop,
                    "wordwrap" => state.word_wrap,
                    "multiline" => state.multi_line,
                    "autosize" => state.auto_size,
                    "default" => state.default,
                    _ => state.cancel,
                }))
            }
            (
                "visible" | "enabled" | "locked" | "tabstop" | "wordwrap" | "multiline" | "autosize"
                | "default" | "cancel",
                Let,
                [value],
            ) => {
                let on = bool_of(value)?;
                let mut state = self.state.borrow_mut();
                match folded.as_str() {
                    "visible" => state.visible = on,
                    "enabled" => state.enabled = on,
                    "locked" => state.locked = on,
                    "tabstop" => state.tab_stop = on,
                    "wordwrap" => state.word_wrap = on,
                    "multiline" => state.multi_line = on,
                    "autosize" => state.auto_size = on,
                    "default" => state.default = on,
                    _ => state.cancel = on,
                }
                drop(state);
                mark();
                Ok(Variant::empty())
            }
            ("backcolor" | "forecolor", Get, []) => {
                let state = self.state.borrow();
                let color = if folded == "backcolor" { state.back_color } else { state.fore_color };
                Ok(Variant::from_i32(color as i32))
            }
            ("backcolor" | "forecolor", Let, [value]) => {
                let color = long_of(value)? as u32;
                let mut state = self.state.borrow_mut();
                if folded == "backcolor" {
                    state.back_color = color;
                } else {
                    state.fore_color = color;
                }
                drop(state);
                mark();
                Ok(Variant::empty())
            }
            ("tabindex", Get, []) => Ok(Variant::from_i16(self.state.borrow().tab_index)),
            ("tabindex", Let, [value]) => {
                self.state.borrow_mut().tab_index = long_of(value)?.clamp(0, i16::MAX as i32) as i16;
                mark();
                Ok(Variant::empty())
            }
            ("maxlength", Get, []) => Ok(Variant::from_i32(self.state.borrow().max_length as i32)),
            ("maxlength", Let, [value]) => {
                self.state.borrow_mut().max_length = long_of(value)?.max(0) as u32;
                Ok(Variant::empty())
            }
            ("passwordchar", Get, []) => Ok(Variant::from_string(
                self.state.borrow().password_char.map(String::from).unwrap_or_default().as_str(),
            )),
            ("passwordchar", Let, [value]) => {
                self.state.borrow_mut().password_char = text_of(value)?.chars().next();
                mark();
                Ok(Variant::empty())
            }
            ("accelerator", Get, []) => Ok(Variant::from_string(
                self.state.borrow().accelerator.map(String::from).unwrap_or_default().as_str(),
            )),
            ("accelerator", Let, [value]) => {
                self.state.borrow_mut().accelerator = text_of(value)?.chars().next();
                mark();
                Ok(Variant::empty())
            }
            ("columncount", Get, []) => Ok(Variant::from_i32(self.state.borrow().column_count.into())),
            ("columncount", Let, [value]) => {
                self.state.borrow_mut().column_count = long_of(value)?.clamp(-1, i16::MAX as i32) as i16;
                mark();
                Ok(Variant::empty())
            }
            ("boundcolumn" | "textcolumn", Get, []) => {
                let state = self.state.borrow();
                Ok(Variant::from_i32(if folded == "boundcolumn" {
                    state.bound_column.into()
                } else {
                    state.text_column.into()
                }))
            }
            ("boundcolumn" | "textcolumn", Let, [value]) => {
                let value = long_of(value)?;
                let mut state = self.state.borrow_mut();
                if folded == "boundcolumn" {
                    state.bound_column = value.clamp(0, u16::MAX as i32) as u16;
                } else {
                    state.text_column = value.clamp(-1, i16::MAX as i32) as i16;
                }
                Ok(Variant::empty())
            }
            ("multiselect", Get, []) => Ok(Variant::from_i32(self.state.borrow().multi_select.into())),
            ("multiselect", Let, [value]) => {
                let value = long_of(value)?;
                if !(0..=2).contains(&value) {
                    return Err(fault(380));
                }
                self.state.borrow_mut().multi_select = value as u8;
                mark();
                Ok(Variant::empty())
            }
            ("style", Get, []) if control_kind == ControlKind::ComboBox => {
                Ok(Variant::from_i32(if self.state.borrow().drop_list { 2 } else { 0 }))
            }
            ("style", Let, [value]) if control_kind == ControlKind::ComboBox => {
                self.state.borrow_mut().drop_list = long_of(value)? == 2;
                mark();
                Ok(Variant::empty())
            }
            ("textalign", Get, []) => Ok(Variant::from_i32(self.state.borrow().text_align.into())),
            ("textalign", Let, [value]) => {
                let value = long_of(value)?;
                if !(1..=3).contains(&value) {
                    return Err(fault(380));
                }
                self.state.borrow_mut().text_align = value as u8;
                mark();
                Ok(Variant::empty())
            }
            ("min" | "max" | "smallchange" | "largechange", Get, []) => {
                let state = self.state.borrow();
                Ok(Variant::from_i32(match folded.as_str() {
                    "min" => state.min,
                    "max" => state.max,
                    "smallchange" => state.small_change,
                    _ => state.large_change,
                }))
            }
            ("min" | "max" | "smallchange" | "largechange", Let, [value]) => {
                let value = long_of(value)?;
                let mut state = self.state.borrow_mut();
                match folded.as_str() {
                    "min" => state.min = value,
                    "max" => state.max = value,
                    "smallchange" => state.small_change = value,
                    _ => state.large_change = value,
                }
                let (low, high) = (state.min.min(state.max), state.min.max(state.max));
                drop(state);
                mark();
                // Excel 20625: a value the new range leaves out moves into it, with Change
                // (f5-events: `SpinButton1.Max = 3: SpinButton1_Change 3`).
                let number = self.number.get();
                if matches!(control_kind, ControlKind::ScrollBar | ControlKind::SpinButton)
                    && !(low..=high).contains(&number)
                {
                    self.number.set(number.clamp(low, high));
                    self.changed(context, false)?;
                }
                Ok(Variant::empty())
            }
            ("pages", Get | Method, []) if control_kind == ControlKind::MultiPage => Ok(super::pages::PageList::variant(self)),
            ("tabs", Get | Method, []) if control_kind == ControlKind::TabStrip => Ok(super::pages::PageList::variant(self)),
            // `MultiPage1.Pages(1)`: the collection's default member in one call.
            ("pages", Get | Method, [key]) if control_kind == ControlKind::MultiPage => super::pages::PageList::item(self, key),
            ("tabs", Get | Method, [key]) if control_kind == ControlKind::TabStrip => super::pages::PageList::item(self, key),
            ("selecteditem", Get | Method, []) if matches!(control_kind, ControlKind::MultiPage | ControlKind::TabStrip) => {
                let (index, count) = (self.number.get(), self.state.borrow().pages.len());
                if index < 0 || index as usize >= count {
                    return Err(fault(91));
                }
                Ok(super::pages::PageItem::variant(self, index as usize))
            }
            // Value and Text.
            ("value", Get, []) => match control_kind {
                ControlKind::TextBox => Ok(Variant::from_string(self.state.borrow().value.as_str())),
                k if k.is_check() => Ok(match self.check.get() {
                    Some(on) => Variant::from_bool(on),
                    None => Variant::null(),
                }),
                k if k.has_list() => Ok(self.list_value()),
                ControlKind::ScrollBar | ControlKind::SpinButton | ControlKind::MultiPage | ControlKind::TabStrip => {
                    Ok(Variant::from_i32(self.number.get()))
                }
                ControlKind::CommandButton => Ok(Variant::from_bool(false)),
                _ => Err(fault(438)),
            },
            ("value", Let, [value]) => match control_kind {
                ControlKind::TextBox => {
                    let text = if is_null(value) { String::new() } else { text_of(value)? };
                    self.set_text(&text, true, context)?;
                    Ok(Variant::empty())
                }
                k if k.is_check() => {
                    let check = if is_null(value) { None } else { Some(bool_of(value)?) };
                    self.set_check(check, context)?;
                    Ok(Variant::empty())
                }
                ControlKind::ComboBox => {
                    let text = if is_null(value) { String::new() } else { text_of(value)? };
                    self.set_text(&text, true, context)?;
                    Ok(Variant::empty())
                }
                ControlKind::ListBox => {
                    if is_null(value) {
                        self.select(-1, context)?;
                        return Ok(Variant::empty());
                    }
                    let text = text_of(value)?;
                    let column = usize::from(self.state.borrow().bound_column.max(1)) - 1;
                    let found = self
                        .list
                        .borrow()
                        .rows
                        .iter()
                        .position(|row| row.get(column).is_some_and(|cell| cell.eq_ignore_ascii_case(&text)));
                    match found {
                        Some(found) => self.select(found as i32, context)?,
                        None => return Err(fault(380)),
                    }
                    Ok(Variant::empty())
                }
                ControlKind::ScrollBar | ControlKind::SpinButton => {
                    let number = long_of(value)?;
                    let (min, max) = {
                        let state = self.state.borrow();
                        (state.min.min(state.max), state.min.max(state.max))
                    };
                    if !(min..=max).contains(&number) {
                        return Err(fault(380));
                    }
                    if self.number.get() != number {
                        self.number.set(number);
                        self.changed(context, false)?;
                    }
                    Ok(Variant::empty())
                }
                // The selected page or tab; Excel 20625 raises 380 for one it does not have.
                ControlKind::MultiPage | ControlKind::TabStrip => {
                    let number = long_of(value)?;
                    if number < 0 || number as usize >= self.state.borrow().pages.len() {
                        return Err(fault(380));
                    }
                    if self.number.get() != number {
                        self.number.set(number);
                        self.changed(context, false)?;
                    }
                    Ok(Variant::empty())
                }
                // Excel 20625: CommandButton.Value = True raises its Click.
                ControlKind::CommandButton => {
                    if bool_of(value)? {
                        self.fire("Click", context)?;
                    }
                    Ok(Variant::empty())
                }
                _ => Err(fault(438)),
            },
            ("text", Get, []) => match control_kind {
                ControlKind::TextBox => Ok(Variant::from_string(self.state.borrow().value.as_str())),
                k if k.has_list() => Ok(Variant::from_string(self.list_text().as_str())),
                _ => Err(fault(438)),
            },
            ("text", Let, [value]) => match control_kind {
                ControlKind::TextBox | ControlKind::ComboBox => {
                    self.set_text(&text_of(value)?, true, context)?;
                    Ok(Variant::empty())
                }
                ControlKind::ListBox => self.invoke(Some("Value"), Let, args, context),
                _ => Err(fault(438)),
            },
            // Lists.
            // A list from a RowSource cannot be changed by code (f6-values 124-128).
            ("additem", Method, _) | ("list", Let, _) if control_kind.has_list() && self.bound_rows() => {
                Err(TypedFault { description: "Permission denied".into(), ..fault(70) })
            }
            ("removeitem" | "clear", Method, _) if control_kind.has_list() && self.bound_rows() => {
                Err(TypedFault { description: "Unspecified error".into(), ..fault(-2_147_467_259) })
            }
            ("additem", Method, values) if control_kind.has_list() && values.len() <= 2 => {
                self.add_item(values, context)
            }
            ("removeitem", Method, [index]) if control_kind.has_list() => {
                let index = long_of(index)?;
                let mut list = self.list.borrow_mut();
                if index < 0 || index as usize >= list.rows.len() {
                    return Err(fault(-2_147_024_809));
                }
                list.rows.remove(index as usize);
                if (index as usize) < list.selected.len() {
                    list.selected.remove(index as usize);
                }
                if list.index == index {
                    list.index = -1;
                } else if list.index > index {
                    list.index -= 1;
                }
                drop(list);
                mark();
                Ok(Variant::empty())
            }
            ("clear", Method, []) if control_kind.has_list() => {
                let had = self.list.borrow().index >= 0
                    || (control_kind == ControlKind::ComboBox && !self.state.borrow().value.is_empty());
                *self.list.borrow_mut() = ListState {
                    index: -1,
                    ..Default::default()
                };
                if control_kind == ControlKind::ComboBox {
                    self.state.borrow_mut().value.clear();
                }
                mark();
                if had {
                    self.changed(context, false)?;
                }
                Ok(Variant::empty())
            }
            ("listcount", Get, []) if control_kind.has_list() => {
                Ok(Variant::from_i32(self.list.borrow().rows.len() as i32))
            }
            ("listindex", Get, []) if control_kind.has_list() => Ok(Variant::from_i32(self.list.borrow().index)),
            ("listindex", Let, [value]) if control_kind.has_list() => {
                self.select(long_of(value)?, context)?;
                Ok(Variant::empty())
            }
            ("list", Get | Let, _) if control_kind.has_list() => self.list_member(kind, args),
            // `List(i, j)` in an expression is a call with arguments on the late-bound route.
            ("list", Method, [_, ..]) if control_kind.has_list() => self.list_member(Get, args),
            ("column", Get, [column]) | ("column", Get, [column, _]) if control_kind.has_list() => {
                let row = match args.get(1) {
                    Some(row) if !missing(row) => long_of(row)?,
                    _ => self.list.borrow().index,
                };
                let column = long_of(column)?;
                if row < 0 || column < 0 {
                    return Ok(Variant::null());
                }
                Ok(match self.cell(row as usize, column as usize) {
                    Some(text) => Variant::from_string(text.as_str()),
                    None => Variant::null(),
                })
            }
            ("selected", Get, [row]) if control_kind == ControlKind::ListBox => {
                let row = long_of(row)?;
                let list = self.list.borrow();
                if row < 0 || row as usize >= list.rows.len() {
                    return Err(fault(381));
                }
                let multi = self.state.borrow().multi_select != 0;
                Ok(Variant::from_bool(if multi {
                    list.selected.get(row as usize).copied().unwrap_or(false)
                } else {
                    list.index == row
                }))
            }
            ("selected", Let, [row, value]) if control_kind == ControlKind::ListBox => {
                let row = long_of(row)?;
                if row < 0 {
                    return Err(fault(381));
                }
                self.set_selected(row as usize, bool_of(value)?, context)?;
                Ok(Variant::empty())
            }
            ("topindex", Get, []) if control_kind.has_list() => Ok(Variant::from_i32(0)),
            ("dropdown", Method, []) if control_kind == ControlKind::ComboBox => Ok(Variant::empty()),
            // Excel 20625: SetFocus raises Exit and Enter as the person's moves do, and 2110 for a
            // control that cannot take the focus (frm1 windows-answers f5-events).
            ("setfocus", Method, []) => {
                if let Some(form) = self.form.upgrade() {
                    form.move_focus(&self.name(), context)?;
                }
                Ok(Variant::empty())
            }
            ("zorder", Method, _) | ("repaint", Method, []) => Ok(Variant::empty()),
            ("parent", Get, []) => match self.form.upgrade() {
                Some(form) => Ok(form.variant()),
                None => Err(fault(91)),
            },
            ("object", Get, []) => Ok(self.variant()),
            ("selstart" | "sellength", Get, []) if control_kind == ControlKind::TextBox => {
                let len = self.state.borrow().value.chars().count() as i32;
                Ok(Variant::from_i32(if folded == "selstart" { len } else { 0 }))
            }
            ("selstart" | "sellength", Let, [_]) if control_kind == ControlKind::TextBox => {
                Ok(Variant::empty())
            }
            ("seltext", Get, []) if control_kind == ControlKind::TextBox => Ok(Variant::from_string("")),
            (_, Set, _) => Err(fault(438)),
            _ if property && name.is_none() => Err(fault(438)),
            _ => Err(refused(&format!(
                "{}.{} is unavailable",
                control_kind.class(),
                name.unwrap_or("[default]")
            ))),
        }
    }

    /// The member DISPID_VALUE names on the control's class.
    fn default_member(&self) -> String {
        let descriptor = Descriptor::get();
        descriptor
            .id_in("MSForms", self.kind().class())
            .and_then(|class| {
                descriptor.member_by_dispid(descriptor.default_interface(class), 0, InvokeKind::Get)
            })
            .map(|member| member.name.to_ascii_lowercase())
            .unwrap_or_else(|| "value".into())
    }

    pub(crate) fn invoke_hal(
        &self,
        name: Option<&str>,
        kind: DynamicMemberKind,
        args: &[calcvba_com::DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let (values, names) = crate::projection::unpack_dynamic_args(args);
        if names.iter().any(Option::is_some) {
            return Err(refused("Named arguments to a form control"));
        }
        self.invoke(
            name,
            kind,
            &values,
            &mut TypedContext {
                remaining_blocks: 0,
            },
        )
    }
}

fn is_null(value: &Variant) -> bool {
    value.vtype() == calcvba_runtime::VarType::Null
}

pub(crate) fn missing(value: &Variant) -> bool {
    value.as_error_code() == Some(0x8002_0004_u32 as i32)
}

pub(crate) fn text_of(value: &Variant) -> Result<String, TypedFault> {
    let value = crate::runtime::coerce_argument(value.clone(), &OxTy::Str).map_err(|_| fault(13))?;
    Ok(value.as_bstr().ok_or_else(|| fault(13))?.to_string())
}

pub(crate) fn long_of(value: &Variant) -> Result<i32, TypedFault> {
    crate::runtime::coerce_argument(value.clone(), &OxTy::Long)
        .ok()
        .and_then(|value| value.as_i32())
        .ok_or_else(|| fault(13))
}

fn single_of(value: &Variant) -> Result<f32, TypedFault> {
    crate::runtime::coerce_argument(value.clone(), &OxTy::Single)
        .ok()
        .and_then(|value| value.as_f32())
        .filter(|value| value.is_finite())
        .ok_or_else(|| fault(13))
}

pub(crate) fn bool_of(value: &Variant) -> Result<bool, TypedFault> {
    crate::runtime::coerce_argument(value.clone(), &OxTy::Bool)
        .ok()
        .and_then(|value| value.as_bool())
        .ok_or_else(|| fault(13))
}

impl HostObjectServices for Control {
    fn resolve_interface(&self, interface: InterfaceId) -> Result<HostObject, i32> {
        if interface != self.interface && Some(interface) != self.extender {
            return Err(13);
        }
        let own = self.own.upgrade().ok_or(91)?;
        let identity = Rc::as_ptr(&own).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        Ok(unsafe { HostObject::new_with_services(interface, vec![], own.clone(), identity, own) })
    }

    fn subscribe_event(
        &self,
        event: &EventDescriptor,
        callback: EventCallback,
    ) -> Result<EventSubscription, i32> {
        let token = Rc::new(());
        self.typed
            .borrow_mut()
            .push((event.name.to_ascii_lowercase(), Rc::downgrade(&token), callback));
        Ok(EventSubscription::new(token))
    }

    fn invoke_early(
        &self,
        call: &EarlyMemberCall<'_>,
        args: &mut [Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        if call.arguments.iter().any(|arg| arg.name.is_some()) {
            return Err(refused("Named arguments to a form control"));
        }
        let name = (call.member_id != 0 || !call.name.is_empty()).then_some(call.name);
        self.invoke(name, call.kind, args, context)
    }

    fn invoke_dynamic(
        &self,
        call: &DynamicMemberCall,
        args: &mut [Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        if call.arguments.iter().any(|arg| arg.name.is_some()) {
            return Err(refused("Named arguments to a form control"));
        }
        self.invoke(call.name.as_deref(), call.kind, args, context)
    }
}
