//! Host the default UserForm and the independent windows created from its design.

use calcvba_com::{
    DynamicCallArg, DynamicCallKind, DynamicMemberSelector, TypeLibMemberInvokeKind,
    TypeLibMemberMetadata,
};
use calcvba_host_api::object::{
    DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, EventCallback, EventDescriptor,
    EventSubscription, HostObjectServices,
};
use calcvba_host_api::{self as api, HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_oxir::OxTy;
use calcvba_runtime::{ObjectRef, Variant};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use crate::descriptor::{USERFORM_VBE_BASE, interface_iid_bytes};

mod controls;
mod design;
mod focus;
mod pages;
mod returns;
mod view;

pub(crate) use controls::Control;
pub(crate) use pages::{lookup_page, lookup_pages};
pub(crate) use returns::lookup_return;
pub use design::{
    ControlDesign, ControlKind, FontDesign, FormDesign, PageDesign, css_color, himetric_to_points,
};

/// Ends each line that a compile puts among a form's own lines to declare a control. The VBA editor
/// does not show these lines, so line numbers leave them out.
pub const DECLARED_LINE: &str = " ' DNA Calc: a control of the form";

/// The form event DNA Calc raises for a control event, and the form member that names it
/// (`namebox_change`). Neither is Excel's: the handler is generated with the form's members
/// (calc-host-vba `declare_form`), never authored.
pub const CONTROL_EVENT: &str = "DnaCalcControlEvent";
pub const CONTROL_EVENT_NAME: &str = "DnaCalcControlEventName";
/// The form member that carries that event's arguments by position, read and written back by
/// the generated handler (`UserForm_QueryClose`'s Cancel and CloseMode).
pub const EVENT_ARGUMENT: &str = "DnaCalcEventArgument";
/// The form member a form's generated `DnaCalcUnloadMe` calls for `Unload Me`: CalcVBA's
/// `Unload` statement cannot reach a host form yet (frm1 for-calcvba.md item 7).
pub const UNLOAD_MEMBER: &str = "DnaCalcUnload";
/// The events the generated handler answers by reading and writing `Application.Range(address)`
/// for RowSource and ControlSource (arguments: address, value, done).
pub const RANGE_READ: &str = "DnaCalcRead";
pub const RANGE_WRITE: &str = "DnaCalcWrite";

/// A UserForm the application is being asked to present.
pub struct FormWindow {
    /// The form's caption at Show.
    pub caption: String,
    /// Whether Show waits until the window closes.
    pub modal: bool,
    /// Explicit Left, Top, Width and Height in points, when set by VBA. Left and Top are absent
    /// when `start_up_position` centres the window.
    pub geometry: [Option<f32>; 4],
    /// The form's StartUpPosition: 1 centred on the application's window, 2 on the whole screen;
    /// 0 (Manual) and 3 (Windows Default) at Left and Top, which are 0 when never set.
    pub start_up_position: i16,
    /// The form and its controls as JSON (see `view`), when the form has saved controls. A
    /// presenter that shows controls renders this and sends the person's input back through
    /// [`FormView::next_input`].
    pub model: Option<String>,
}

/// One visible form window supplied by the application.
pub trait FormView {
    /// Whether the person can still see the form.
    fn visible(&self) -> bool;
    /// Close the form after VBA hides it or drops its instance.
    fn close(&self);
    /// The window's Left and Top in points, when the carrier knows them.
    fn corner(&self) -> Option<[f32; 2]> {
        None
    }
    /// Change the window's title after VBA changes Caption.
    fn set_caption(&self, caption: &str) -> Result<(), String>;
    /// Process window input until the person or VBA dismisses the modal form.
    fn wait_until_closed(&self) -> Result<(), String>;
    /// Send the form's current state (JSON, see `view`) to the window.
    fn post(&self, _state: &str) -> Result<(), String> {
        Ok(())
    }
    /// Wait for the person's next input on the form (JSON, see `view`); `None` when the window
    /// closed. A window without controls only waits until it closes.
    fn next_input(&self) -> Result<Option<String>, String> {
        self.wait_until_closed().map(|()| None)
    }
    /// The next input already waiting, without blocking (a modeless form).
    fn try_input(&self) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// The application carrier for a VBA UserForm on the current thread.
pub trait FormPresenter {
    /// Open the window and return a handle to its lifetime.
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String>;
}

thread_local! {
    static PRESENTER: RefCell<Option<Rc<dyn FormPresenter>>> = const { RefCell::new(None) };
    static PENDING: RefCell<Vec<Weak<Form>>> = const { RefCell::new(Vec::new()) };
    static SHOWN: RefCell<Vec<Weak<Form>>> = const { RefCell::new(Vec::new()) };
    static NEXT_FORM: Cell<u64> = const { Cell::new(1) };
}

/// Set the application carrier on its workbook thread.
pub fn set_form_presenter(presenter: Option<Rc<dyn FormPresenter>>) {
    PRESENTER.with(|current| *current.borrow_mut() = presenter);
}

pub(crate) struct Form {
    owner: Weak<calcvba_host::OwnedSession>,
    own: Weak<Self>,
    name: String,
    interface: InterfaceId,
    events: InterfaceId,
    id: u64,
    design: Option<FormDesign>,
    controls: RefCell<Vec<Rc<Control>>>,
    dirty: Cell<bool>,
    focus: RefCell<Option<String>>,
    /// Each container's active control (`None`: the form's own level), as the focus left it.
    active: RefCell<std::collections::BTreeMap<Option<usize>, String>>,
    /// Controls (folded names) whose change waits for the focus to leave them before
    /// BeforeUpdate and AfterUpdate.
    pending_update: RefCell<std::collections::BTreeSet<String>>,
    /// Counts the runtime's focus decisions, so a window puts the focus back only after one.
    focus_serial: Cell<u32>,
    /// Unloaded while one of its own handlers still runs: that handler goes on reading the
    /// controls as they were (Excel 20625, frm1 windows-answers-2 item 7); the next use of the
    /// form after it loads a new instance.
    dead: Cell<bool>,
    /// How many of the form's own event handlers are running.
    handling: Cell<u32>,
    pending_event: RefCell<Option<String>>,
    event_arguments: RefCell<Vec<Variant>>,
    attach_failure: RefCell<Option<String>>,
    unavailable_event: RefCell<Option<String>>,
    /// The session owns each subscription. A close or reset drops the callback.
    callbacks: RefCell<std::collections::BTreeMap<i32, Weak<EventCallback>>>,
    caption: RefCell<String>,
    tag: RefCell<String>,
    geometry: Cell<[Option<f32>; 4]>,
    start_up_position: Cell<i16>,
    view: RefCell<Option<Rc<dyn FormView>>>,
    initialized: Cell<bool>,
    loading: Cell<bool>,
    displaying: Cell<bool>,
    headless: Cell<bool>,
}

pub(crate) fn attach(
    owner: Weak<calcvba_host::OwnedSession>,
    name: &str,
    design: Option<FormDesign>,
) -> Result<(), String> {
    let session = owner
        .upgrade()
        .ok_or("The form's project has closed (dc-0ayrx)")?;
    let descriptor = calc_object_model::Descriptor::get();
    let form = descriptor
        .id_in("MSForms", "UserForm")
        .ok_or("Missing UserForm descriptor")?;
    let events = descriptor
        .id_in("MSForms", "FormEvents")
        .ok_or("Missing FormEvents descriptor")?;
    let form = new_form(
        owner, name, design, interface_iid_bytes(descriptor.default_interface(form)),
        interface_iid_bytes(events),
    );
    if let Err(error) = session.register_user_form(name, &form.object(form.interface)) {
        // A designer may have an event signature the runtime cannot deliver yet.
        // Retain the refusal on its container so it cannot make Show succeed silently.
        *form.attach_failure.borrow_mut() =
            Some(format!("UserForm.Show cannot attach {name}: {error}"));
    }
    Ok(())
}

fn new_form(
    owner: Weak<calcvba_host::OwnedSession>,
    name: &str,
    design: Option<FormDesign>,
    interface: InterfaceId,
    events: InterfaceId,
) -> Rc<Form> {
    let form = Rc::new_cyclic(|own| Form {
        owner,
        own: own.clone(),
        name: name.to_owned(),
        interface,
        events,
        id: NEXT_FORM.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        }),
        caption: RefCell::new(
            design
                .as_ref()
                .map(|design| design.caption.clone())
                .filter(|caption| !caption.is_empty())
                .unwrap_or_else(|| name.to_owned()),
        ),
        controls: RefCell::new(Vec::new()),
        start_up_position: Cell::new(design.as_ref().map_or(1, |design| design.start_up_position)),
        design,
        dirty: Cell::new(false),
        focus: RefCell::new(None),
        active: RefCell::new(Default::default()),
        pending_update: RefCell::new(Default::default()),
        focus_serial: Cell::new(0),
        dead: Cell::new(false),
        handling: Cell::new(0),
        pending_event: RefCell::new(None),
        event_arguments: RefCell::new(Vec::new()),
        attach_failure: RefCell::new(None),
        unavailable_event: RefCell::new(None),
        callbacks: RefCell::new(Default::default()),
        tag: RefCell::new(String::new()),
        geometry: Cell::new([None; 4]),
        view: RefCell::new(None),
        initialized: Cell::new(false),
        loading: Cell::new(false),
        displaying: Cell::new(false),
        headless: Cell::new(false),
    });
    if let Some(design) = &form.design {
        let controls = design
            .controls
            .iter()
            .map(|control| Control::new(Rc::downgrade(&form), control.clone()))
            .collect();
        *form.controls.borrow_mut() = controls;
    }
    form
}

/// The index of [`CONTROL_EVENT`] among the VBE's form events.
pub(crate) const CONTROL_EVENT_INDEX: i32 = 6;

fn fault(number: i32) -> TypedFault {
    TypedFault {
        number,
        description: calcvba_runtime::default_error_message(number).into(),
        source: None,
        help_file: None,
        help_context: None,
    }
}

fn refused(detail: &str) -> TypedFault {
    let reason = format!("{detail} (dc-0ayrx)");
    crate::events::record_event_refusal(reason.clone());
    TypedFault {
        description: reason,
        ..fault(438)
    }
}

pub(crate) fn lookup(reference: &ObjectRef) -> Option<Rc<Form>> {
    let object = crate::projection::unwrap_host_document(reference)?;
    object.payload()?.downcast_ref::<Form>()?.own.upgrade()
}

impl Form {
    pub(crate) fn invoke_early_hal(
        &self,
        member: &TypeLibMemberMetadata,
        args: &[DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let kind = match member.invoke_kind {
            TypeLibMemberInvokeKind::Method => DynamicMemberKind::Method,
            TypeLibMemberInvokeKind::PropertyGet => DynamicMemberKind::Get,
            TypeLibMemberInvokeKind::PropertyPut => DynamicMemberKind::Let,
            TypeLibMemberInvokeKind::PropertyPutRef => DynamicMemberKind::Set,
        };
        self.invoke_hal(&member.name, kind, args)
    }

    pub(crate) fn invoke_dynamic_hal(
        &self,
        member: &DynamicMemberSelector,
        kind: Option<DynamicCallKind>,
        args: &[DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let kind = match kind {
            Some(DynamicCallKind::Method) => DynamicMemberKind::Method,
            Some(DynamicCallKind::PropertyLet) => DynamicMemberKind::Let,
            Some(DynamicCallKind::PropertySet) => DynamicMemberKind::Set,
            Some(DynamicCallKind::PropertyGet) | None => DynamicMemberKind::Get,
        };
        let name = match member {
            DynamicMemberSelector::Name(name) | DynamicMemberSelector::TokenNamed { name, .. } => {
                name.as_str()
            }
            _ => return Err(refused("UserForm member selection by index is unavailable")),
        };
        self.invoke_hal(name, kind, args)
    }

    fn invoke_hal(
        &self,
        name: &str,
        kind: DynamicMemberKind,
        args: &[DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let (values, names) = crate::projection::unpack_dynamic_args(args);
        if name.eq_ignore_ascii_case("Move") && names.iter().any(Option::is_some) {
            return Err(fault(446));
        }
        // The dynamic entry doesn't lend its VM or budget to a second activation.
        self.invoke(
            name,
            kind,
            &values,
            &mut TypedContext {
                remaining_blocks: 0,
            },
        )
    }

    fn object(self: &Rc<Self>, interface: InterfaceId) -> HostObject {
        let identity = Rc::as_ptr(self).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        unsafe {
            HostObject::new_with_services(interface, vec![], self.clone(), identity, self.clone())
        }
    }

    fn visible(&self) -> bool {
        self.headless.get()
            || self
                .view
                .borrow()
                .as_ref()
                .is_some_and(|view| view.visible())
    }

    fn close(&self) {
        self.headless.set(false);
        if let Some(view) = self.view.borrow_mut().take() {
            view.close();
        }
    }

    pub(crate) fn has_controls(&self) -> bool {
        !self.controls.borrow().is_empty()
    }

    pub(crate) fn controls(&self) -> Vec<Rc<Control>> {
        self.controls.borrow().clone()
    }

    pub(crate) fn control(&self, name: &str) -> Option<Rc<Control>> {
        self.controls
            .borrow()
            .iter()
            .find(|control| control.name().eq_ignore_ascii_case(name))
            .cloned()
    }

    pub(crate) fn mark_dirty(&self) {
        self.dirty.set(true);
    }

    pub(crate) fn set_focus(&self, name: &str) {
        *self.focus.borrow_mut() = Some(name.to_owned());
        self.dirty.set(true);
    }

    pub(crate) fn variant(&self) -> Variant {
        match self.own.upgrade() {
            Some(own) => Variant::from_object_ref(own.object(self.interface).object_ref()),
            None => Variant::nothing(),
        }
    }

    /// Send the form's state to its window when VBA changed it.
    fn flush(&self) -> Result<(), TypedFault> {
        if !self.dirty.replace(false) {
            return Ok(());
        }
        let view = self.view.borrow().clone();
        if let Some(view) = view.filter(|view| view.visible()) {
            view.post(&view::state(self))
                .map_err(|reason| refused(&format!("UserForm window: {reason}")))?;
        }
        Ok(())
    }

    /// Apply one input from the form's window and run its handlers.
    fn input(&self, input: &str, context: &mut TypedContext) -> Result<(), TypedFault> {
        let input = view::Input::parse(input).map_err(|reason| refused(&reason))?;
        // The person moved the focus (a click or Tab): Exit and Enter first. A handler that
        // keeps the focus where it was drops the input that would have moved it. A control the
        // person used takes the focus first, whatever focus the window last reported (it may
        // have put the focus back before the click went).
        let used = matches!(input.event.as_str(), "click" | "change" | "select" | "selected" | "dblclick" | "spin")
            .then(|| input.control.clone())
            .flatten()
            .filter(|name| self.control(name).is_some_and(|control| control.kind() != ControlKind::Frame));
        if let Some(focus) = used.as_deref().or(input.focus.as_deref()).filter(|focus| self.control(focus).is_some()) {
            match self.move_focus(focus, context) {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(error) if error.number == 2110 => {}
                Err(error) => return Err(error),
            }
        }
        match input.event.as_str() {
            "focus" => return Ok(()),
            "close" => {
                self.unload(0, context)?;
                return Ok(());
            }
            "key" => return self.key(&input, context),
            _ => {}
        }
        let control = input
            .control
            .as_deref()
            .and_then(|name| self.control(name))
            .ok_or_else(|| refused("Input for a control the form does not have"))?;
        if !control.state.borrow().enabled {
            return Ok(());
        }
        let kind = control.kind();
        let changes = control.changes.get();
        match input.event.as_str() {
            "dblclick" => {
                self.cancelled(&control.name(), "DblClick", context)?;
                return Ok(());
            }
            "click" => match kind {
                ControlKind::CheckBox | ControlKind::ToggleButton => {
                    let next = !control.check.get().unwrap_or(false);
                    control.set_check(Some(next), context)?
                }
                ControlKind::OptionButton => control.set_check(Some(true), context)?,
                _ => control.fire("Click", context)?,
            },
            "change" => {
                let text = input.value.unwrap_or_default();
                match kind {
                    ControlKind::TextBox | ControlKind::ComboBox => control.set_text(&text, false, context)?,
                    ControlKind::ScrollBar | ControlKind::SpinButton => {
                        let number: i32 = text.parse().map_err(|_| refused("A scroll value that is not a number"))?;
                        control.invoke(Some("Value"), DynamicMemberKind::Let, &[Variant::from_i32(number)], context)?;
                    }
                    // The person picked a tab: Change, then Click (Excel 20625, f5-events).
                    ControlKind::MultiPage | ControlKind::TabStrip => {
                        let number: i32 = text.parse().map_err(|_| refused("A tab that is not a number"))?;
                        let before = control.changes.get();
                        control.invoke(Some("Value"), DynamicMemberKind::Let, &[Variant::from_i32(number)], context)?;
                        if control.changes.get() != before {
                            control.fire("Click", context)?;
                        }
                    }
                    _ => return Err(refused("Text input for a control without text")),
                }
            }
            "select" => control.select(input.index.unwrap_or(-1), context)?,
            "spin" if kind == ControlKind::SpinButton => control.spin(input.key.as_deref() == Some("up"), context)?,
            "selected" => {
                let index = input.index.unwrap_or(-1);
                if index >= 0 {
                    control.set_selected(index as usize, input.on.unwrap_or(true), context)?;
                }
            }
            other => return Err(refused(&format!("UserForm input {other:?}"))),
        }
        // A check control or a list the person changed updates at once (Excel 20625: Change,
        // Click, BeforeUpdate, AfterUpdate); text, spin and scroll values when the focus leaves.
        if control.changes.get() != changes && !focus::updates_on_leaving(kind) {
            self.updated(&control, context)?;
        }
        Ok(())
    }

    /// Enter, Escape and accelerator keys, as the form handles them (default and cancel buttons).
    fn key(&self, input: &view::Input, context: &mut TypedContext) -> Result<(), TypedFault> {
        let focused = self.focus.borrow().clone().and_then(|name| self.control(&name));
        let button = |pick: fn(&ControlDesign) -> bool| {
            self.controls()
                .into_iter()
                .find(|control| {
                    let state = control.state.borrow();
                    state.kind == ControlKind::CommandButton && pick(&state) && state.visible && state.enabled
                })
        };
        let target = match input.key.as_deref() {
            Some("Enter") => {
                let own = focused.as_ref().filter(|control| {
                    let state = control.state.borrow();
                    state.kind == ControlKind::CommandButton
                        || (state.kind == ControlKind::TextBox && state.multi_line)
                });
                match own {
                    Some(control) if control.kind() == ControlKind::CommandButton => Some(control.clone()),
                    Some(_) => None,
                    None => button(|state| state.default),
                }
            }
            Some("Escape") => button(|state| state.cancel),
            Some(key) if input.alt => {
                let mut chars = key.chars();
                let (Some(letter), None) = (chars.next(), chars.next()) else {
                    return Ok(());
                };
                let controls = self.controls();
                let Some(at) = controls.iter().position(|control| {
                    let state = control.state.borrow();
                    state.visible
                        && state.enabled
                        && state.accelerator.is_some_and(|accelerator| accelerator.eq_ignore_ascii_case(&letter))
                }) else {
                    return Ok(());
                };
                let control = controls[at].clone();
                match control.kind() {
                    // A Label's or Frame's accelerator moves the focus to the next control in tab order.
                    ControlKind::Label | ControlKind::Frame => {
                        let index = control.state.borrow().tab_index;
                        let next = controls
                            .iter()
                            .filter(|other| {
                                let state = other.state.borrow();
                                state.tab_index > index && state.tab_stop && state.visible && state.enabled
                            })
                            .min_by_key(|other| other.state.borrow().tab_index)
                            .cloned();
                        if let Some(next) = next {
                            self.set_focus(&next.name());
                        }
                        None
                    }
                    ControlKind::TextBox | ControlKind::ListBox | ControlKind::ComboBox => {
                        self.set_focus(&control.name());
                        None
                    }
                    _ => {
                        self.set_focus(&control.name());
                        Some(control)
                    }
                }
            }
            _ => None,
        };
        if let Some(control) = target {
            // Enter and Escape take the focus to their button before it clicks (Excel 20625);
            // Escape leaves the box's change unwritten (no BeforeUpdate, ControlSource untouched).
            let update = input.key.as_deref() != Some("Escape");
            if !self.move_focus_with(&control.name(), update, context)? {
                return Ok(());
            }
            let click = view::Input {
                event: "click".into(),
                control: Some(control.name()),
                ..Default::default()
            };
            self.input(&click.to_json(), context)?;
        }
        Ok(())
    }

    /// Run the form's `<control>_<event>` procedure, if it has one.
    pub(crate) fn control_event(
        &self,
        control: &str,
        event: &str,
        context: &mut TypedContext,
    ) -> Result<(), TypedFault> {
        let previous = self
            .pending_event
            .replace(Some(format!("{control}_{event}").to_ascii_lowercase()));
        let result = self.fire(CONTROL_EVENT_INDEX, context);
        *self.pending_event.borrow_mut() = previous;
        result
    }

    /// Run the form's `<control>_<event>` procedure with `arguments`; their values afterwards,
    /// as the procedure left its ByRef parameters.
    pub(crate) fn control_event_with(
        &self,
        control: &str,
        event: &str,
        arguments: Vec<Variant>,
        context: &mut TypedContext,
    ) -> Result<Vec<Variant>, TypedFault> {
        let previous = self.event_arguments.replace(arguments);
        let result = self.control_event(control, event, context);
        let arguments = self.event_arguments.replace(previous);
        result.map(|()| arguments)
    }

    /// Load the form if it is not loaded: its bound controls read their cells, then Initialize
    /// runs. Excel loads the default instance on the first use of any of its members.
    fn load(&self, context: &mut TypedContext) -> Result<(), TypedFault> {
        if self.dead.get() {
            if self.handling.get() > 0 {
                return Ok(());
            }
            self.revive();
        }
        if self.initialized.get() || self.loading.get() {
            return Ok(());
        }
        self.loading.set(true);
        let result = self.refresh_bound(context).and_then(|()| self.fire(0, context));
        self.loading.set(false);
        result?;
        self.initialized.set(true);
        Ok(())
    }

    /// The value of `address` (`Sheet1!A1:B3`, a name) as the workbook's `Application.Range`
    /// reads it, through the form's generated handler; `None` when the reference is not valid.
    pub(crate) fn read_range(&self, address: &str, context: &mut TypedContext) -> Result<Option<Variant>, TypedFault> {
        self.range_call(RANGE_READ, address, Variant::empty(), context)
    }

    /// Write `value` to the cells of `address`; `None` when the reference is not valid.
    pub(crate) fn write_range(&self, address: &str, value: Variant, context: &mut TypedContext) -> Result<Option<()>, TypedFault> {
        Ok(self.range_call(RANGE_WRITE, address, value, context)?.map(|_| ()))
    }

    fn range_call(&self, event: &str, address: &str, value: Variant, context: &mut TypedContext) -> Result<Option<Variant>, TypedFault> {
        let previous = self
            .pending_event
            .replace(Some(format!("UserForm_{event}").to_ascii_lowercase()));
        let arguments = self
            .event_arguments
            .replace(vec![Variant::from_string(address), value, Variant::empty()]);
        let result = self.deliver(CONTROL_EVENT_INDEX, context);
        let answer = self.event_arguments.replace(arguments);
        *self.pending_event.borrow_mut() = previous;
        // The workbook's own error for a reference it cannot read is Excel's 380 to the caller;
        // the handler's failure is taken here so that it does not end the run.
        let mut failed = result?.is_err();
        failed |= api::take_unhandled_event_failure(context).is_some();
        if let Some(owner) = self.owner.upgrade() {
            failed |= owner.take_event_error().is_some();
        }
        if failed {
            return Ok(None);
        }
        match answer.get(2).and_then(|done| done.as_bool()) {
            Some(true) => Ok(answer.get(1).cloned()),
            Some(false) => Ok(None),
            None => Err(refused("A control bound to cells needs the form's generated handler")),
        }
    }

    /// Bring the controls bound to cells up to date: RowSource lists and ControlSource values
    /// follow their cells while the form is up (Excel 20625, f6-values 130-131 and 173-174).
    pub(crate) fn refresh_bound(&self, context: &mut TypedContext) -> Result<(), TypedFault> {
        for control in self.controls() {
            self.refresh_control(&control, context)?;
        }
        Ok(())
    }

    /// One control's RowSource list and ControlSource value, read from their cells now.
    pub(crate) fn refresh_control(&self, control: &Control, context: &mut TypedContext) -> Result<(), TypedFault> {
        let (rows, source) = {
            let state = control.state.borrow();
            (state.row_source.clone(), state.control_source.clone())
        };
        if !rows.is_empty() && control.kind().has_list()
            && let Some(value) = self.read_range(&rows, context)?
        {
            control.fill_rows(&value);
        }
        if !source.is_empty()
            && let Some(value) = self.read_range(&source, context)?
            && control.follow_cell(&value)
            && self.initialized.get()
        {
            // Excel 20625: a bound box takes its cell's new value at once and raises Change
            // (frm1 windows-answers-2 item 9).
            control.fire("Change", context)?;
        }
        Ok(())
    }

    /// The person changed `control`: a ControlSource takes its new value.
    fn update_bound(&self, control: &Control, context: &mut TypedContext) -> Result<(), TypedFault> {
        let source = control.state.borrow().control_source.clone();
        if source.is_empty() {
            return Ok(());
        }
        let value = control.bound_value();
        control.wrote_cell(&value);
        self.write_range(&source, value, context)?;
        Ok(())
    }

    /// Unload the form as the close box (`mode` 0) or `Unload` (1) does (Excel 20625, frm1
    /// windows-answers): QueryClose, which may cancel, then Terminate. The controls go back to
    /// their design; the next Show runs Initialize again.
    pub(crate) fn unload(&self, mode: i16, context: &mut TypedContext) -> Result<bool, TypedFault> {
        let answer = self.control_event_with(
            "UserForm",
            "QueryClose",
            vec![Variant::from_i16(0), Variant::from_i16(mode)],
            context,
        )?;
        let cancel = answer
            .first()
            .and_then(|value| crate::runtime::coerce_argument(value.clone(), &OxTy::Long).ok())
            .and_then(|value| value.as_i32())
            .unwrap_or(0);
        if cancel != 0 {
            return Ok(false);
        }
        // The close box writes the focused box's change (Excel 20625: QueryClose 0 >
        // BeforeUpdate > AfterUpdate > Exit > Terminate, frm1 windows-answers-2 item 9).
        if mode == 0
            && let Some(focused) = self.focus.borrow().clone().and_then(|name| self.control(&name))
        {
            self.update(&focused, context)?;
        }
        self.exit_all(context)?;
        self.close();
        if self.initialized.replace(false) {
            self.fire(1, context)?;
        }
        // The instance is gone; a handler still running keeps reading its controls.
        self.dead.set(true);
        // A close box or the generated Unload Me can bypass the VBA Unload statement.
        // Retire this window even when the form has no Terminate handler.
        if let (Some(session), Some(form)) = (self.owner.upgrade(), self.own.upgrade()) {
            session.user_form_closed(&self.name, &form.object(self.interface))
                .map_err(|error| refused(&format!("UserForm close: {error}")))?;
        }
        Ok(true)
    }

    /// A new instance in place of the unloaded one: controls, caption and the rest as designed.
    fn revive(&self) {
        self.dead.set(false);
        if let Some(design) = &self.design {
            let controls = design
                .controls
                .iter()
                .map(|control| Control::new(self.own.clone(), control.clone()))
                .collect();
            *self.controls.borrow_mut() = controls;
            *self.caption.borrow_mut() = if design.caption.is_empty() { self.name.clone() } else { design.caption.clone() };
        }
        self.tag.borrow_mut().clear();
        self.geometry.set([None; 4]);
        self.start_up_position.set(self.design.as_ref().map_or(1, |design| design.start_up_position));
        *self.focus.borrow_mut() = None;
    }

    fn fire(&self, event: i32, context: &mut TypedContext) -> Result<(), TypedFault> {
        self.deliver(event, context)?
            .map_err(|error| refused(&format!("UserForm event in {}: {error}", self.name)))
    }

    /// Run a form event; the outer error is the host's, the inner one the handler's.
    fn deliver(&self, event: i32, context: &mut TypedContext) -> Result<Result<(), String>, TypedFault> {
        let _owner = self.owner.upgrade().ok_or_else(|| refused("The UserForm project has closed"))?;
        // The module name addresses only the default instance. The callback supplied
        // to this window is bound to the right Me, including during nested events.
        let id = USERFORM_VBE_BASE + 0x100 + event;
        let Some(callback) = self.callbacks.borrow().get(&id).and_then(Weak::upgrade) else {
            return Ok(Ok(()));
        };
        self.handling.set(self.handling.get() + 1);
        let result = api::with_native_call(context, || callback(&mut []));
        self.handling.set(self.handling.get() - 1);
        let result = match api::take_unhandled_event_failure(context) {
            Some(api::UnhandledEventFailure::Runtime(error)) => Err(error.description),
            Some(api::UnhandledEventFailure::Compile(message)) => Err(message),
            None => result.map_err(|number| fault(number).description),
        };
        Ok(result)
    }

    fn show(&self, args: &[Variant], context: &mut TypedContext) -> Result<Variant, TypedFault> {
        if let Some(reason) = self.attach_failure.borrow().as_ref() {
            return Err(refused(reason));
        }
        if let Some(event) = self.unavailable_event.borrow().as_ref() {
            return Err(refused(&format!("UserForm event {event} is unavailable")));
        }
        let modal = match args {
            [] => true,
            [arg] if arg.as_error_code() == Some(0x8002_0004_u32 as i32) => true,
            [arg] => match crate::runtime::coerce_argument(arg.clone(), &OxTy::Long)
                .ok()
                .and_then(|value| value.as_i32())
            {
                Some(0) => false,
                Some(1) => true,
                _ => return Err(fault(5)),
            },
            _ => return Err(fault(450)),
        };
        if self.displaying.get() || self.visible() {
            return Err(refused("Showing an already displayed UserForm"));
        }
        if self.view.borrow().is_some() {
            self.close();
            self.initialized.set(false);
        }
        let presenter = PRESENTER.with(|presenter| presenter.borrow().clone());
        let close = presenter.is_none() && crate::dialog::userform_close(&self.name);
        if presenter.is_none() && !close {
            return Err(refused(
                "UserForm.Show requires a window or an explicit close answer",
            ));
        }
        self.displaying.set(true);
        let result = self.display(presenter, close, modal, context);
        self.displaying.set(false);
        if result.is_err() {
            self.close();
        }
        result.map(|()| Variant::empty())
    }

    fn display(
        &self,
        presenter: Option<Rc<dyn FormPresenter>>,
        close: bool,
        modal: bool,
        context: &mut TypedContext,
    ) -> Result<(), TypedFault> {
        self.load(context)?;
        self.enter_first(context)?;
        // Excel 20625 (cvmem1 windows/place.csv): every Show centres a form whose position is 1 or
        // 2, whatever Left and Top were; 0 and 3 both keep them.
        let centred = matches!(self.start_up_position.get(), 1 | 2);
        if centred {
            let [_, _, width, height] = self.geometry.get();
            self.geometry.set([None, None, width, height]);
        }
        let view = presenter
            .map(|presenter| {
                presenter
                    .present(&FormWindow {
                        caption: self.caption.borrow().clone(),
                        modal,
                        geometry: self.geometry.get(),
                        start_up_position: self.start_up_position.get(),
                        model: self.has_controls().then(|| view::model(self, modal)),
                    })
                    .map_err(|reason| refused(&format!("UserForm.Show: {reason}")))
            })
            .transpose()?;
        if centred && let Some([left, top]) = view.as_ref().and_then(|view| view.corner()) {
            let [_, _, width, height] = self.geometry.get();
            self.geometry.set([Some(left), Some(top), width, height]);
        }
        *self.view.borrow_mut() = view.clone();
        self.headless.set(close);
        self.dirty.set(false);
        SHOWN.with(|shown| shown.borrow_mut().push(self.own.clone()));
        if !modal {
            PENDING.with(|pending| pending.borrow_mut().push(self.own.clone()));
            return Ok(());
        }
        self.fire(2, context)?;
        match view {
            // The macro waits here while the person uses the form (Excel's modal Show), until
            // Hide, the close box or the window going away.
            Some(view) => {
                while self.visible() {
                    self.refresh_bound(context)?;
                    self.flush()?;
                    let input = view
                        .next_input()
                        .map_err(|reason| refused(&format!("UserForm.Show: {reason}")))?;
                    match input {
                        Some(input) => self.input(&input, context)?,
                        None => {
                            self.unload(0, context)?;
                            break;
                        }
                    }
                }
            }
            // The explicit close answer is the person pressing the close box.
            None if self.visible() => {
                self.unload(0, context)?;
            }
            None => {}
        }
        self.close();
        Ok(())
    }

    fn invoke(
        &self,
        name: &str,
        kind: DynamicMemberKind,
        args: &[Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Let, Method};
        let folded = name.to_ascii_lowercase();
        // Any member of an unloaded form loads it first (frm1 windows-answers, the life of a
        // form); DNA Calc's own members are the generated handler's, used while it is loaded.
        let own = [CONTROL_EVENT_NAME, EVENT_ARGUMENT, UNLOAD_MEMBER, "Unload"].iter().any(|own| own.eq_ignore_ascii_case(name));
        // Once no handler of the unloaded form runs, naming it is a new instance (Show included).
        if self.dead.get() && self.handling.get() == 0 {
            self.revive();
        }
        if !own && !folded.eq_ignore_ascii_case("show") {
            self.load(context)?;
        }
        // The unloaded form inside its own handler: its controls still answer, the form does not.
        if self.dead.get() && !own && folded != "controls" && self.control(name).is_none() {
            return Err(TypedFault {
                description: "Automation error\nThe callee (server [not server application]) is not available and \
                              disappeared; all connections are invalid. The call may have executed."
                    .into(),
                ..fault(-2_147_418_105)
            });
        }
        if let Some(index) = ["left", "top", "width", "height"]
            .iter()
            .position(|name| *name == folded)
        {
            return self.geometry_member(index, kind, args, context);
        }
        if let (Get, []) = (kind, args)
            && let Some(control) = self.control(name)
        {
            return Ok(control.variant());
        }
        match (folded.as_str(), kind, args) {
            ("controls", Get, []) => Ok(ControlsCollection::variant(self)),
            (n, Get, []) if n == CONTROL_EVENT_NAME.to_ascii_lowercase() => Ok(Variant::from_string(
                self.pending_event.borrow().clone().unwrap_or_default().as_str(),
            )),
            ("controls", Get, [key]) => ControlsCollection::item(self, key),
            (n, Get, [index]) if n == EVENT_ARGUMENT.to_ascii_lowercase() => {
                let index = crate::runtime::coerce_argument(index.clone(), &OxTy::Long)
                    .ok()
                    .and_then(|value| value.as_i32())
                    .ok_or_else(|| fault(13))?;
                let arguments = self.event_arguments.borrow();
                usize::try_from(index).ok().and_then(|index| arguments.get(index).cloned()).ok_or_else(|| fault(9))
            }
            (n, Let, [index, value]) if n == EVENT_ARGUMENT.to_ascii_lowercase() => {
                let index = crate::runtime::coerce_argument(index.clone(), &OxTy::Long)
                    .ok()
                    .and_then(|value| value.as_i32())
                    .ok_or_else(|| fault(13))?;
                let mut arguments = self.event_arguments.borrow_mut();
                let slot = usize::try_from(index).ok().and_then(|index| arguments.get_mut(index)).ok_or_else(|| fault(9))?;
                *slot = value.clone();
                Ok(Variant::empty())
            }
            ("startupposition", Get, []) => Ok(Variant::from_i16(self.start_up_position.get())),
            ("startupposition", Let, [value]) => {
                let value = crate::runtime::coerce_argument(value.clone(), &OxTy::Integer)
                    .map_err(|error| fault(if crate::runtime::is_overflow(&error) { 6 } else { 13 }))?
                    .as_i16()
                    .ok_or_else(|| fault(13))?;
                // Excel 20625 (frm1 mac1-answers-3 section 51): 380 outside 0 to 3.
                if !(0..=3).contains(&value) {
                    return Err(fault(380));
                }
                self.start_up_position.set(value);
                Ok(Variant::empty())
            }
            ("insidewidth", Get, []) => Ok(Variant::from_f32(self.inside(2))),
            ("insideheight", Get, []) => Ok(Variant::from_f32(self.inside(3))),
            ("backcolor" | "forecolor", Get, []) => {
                let design = self.design.clone().unwrap_or_default();
                let color = if folded == "backcolor" { design.back_color } else { design.fore_color };
                Ok(Variant::from_i32(color as i32))
            }
            ("repaint", Method, []) => {
                self.dirty.set(true);
                self.flush()?;
                Ok(Variant::empty())
            }
            ("show", Method, _) => self.show(args, context),
            // VBA's `Load` and `Unload` statements; CalcVBA also asks for `Load` on the first use of an unloaded
            // form, which was loaded above. `false` tells CalcVBA that QueryClose kept the form.
            ("load", Method, []) => Ok(Variant::empty()),
            ("unload", Method, []) => {
                let kept = self.initialized.get() && !self.unload(1, context)?;
                Ok(if kept { Variant::from_bool(false) } else { Variant::empty() })
            }
            (n, Method, []) if n == UNLOAD_MEMBER.to_ascii_lowercase() => {
                self.unload(1, context)?;
                Ok(Variant::empty())
            }
            ("hide", Method, []) => {
                self.close();
                Ok(Variant::empty())
            }
            ("visible", Get, []) => Ok(Variant::from_bool(self.visible())),
            ("name", Get, []) => Ok(Variant::from_string(self.name.as_str())),
            ("caption", Get, []) => Ok(Variant::from_string(self.caption.borrow().as_str())),
            ("tag", Get, []) => Ok(Variant::from_string(self.tag.borrow().as_str())),
            ("move", Method, values) if (1..=4).contains(&values.len()) => {
                self.dirty.set(true);
                let mut geometry = self.geometry.get();
                let mut sized = false;
                for (index, value) in values.iter().enumerate() {
                    if value.as_error_code() != Some(0x8002_0004_u32 as i32) || index == 0 {
                        geometry[index] = Some(coordinate(value, index)?);
                        sized |= index >= 2;
                    }
                }
                self.geometry.set(geometry);
                // Excel 20625: one Resize for a Move that sizes; none for Left and Top only.
                if sized && self.initialized.get() {
                    self.fire(4, context)?;
                }
                Ok(Variant::empty())
            }
            ("caption" | "tag", Let, [arg]) => {
                self.dirty.set(true);
                let value = crate::runtime::coerce_argument(arg.clone(), &OxTy::Str)
                    .map_err(|_| fault(13))?;
                let text = value.as_bstr().ok_or_else(|| fault(13))?.to_string();
                if name.eq_ignore_ascii_case("caption") {
                    if let Some(view) = self.view.borrow().as_ref().filter(|view| view.visible()) {
                        view.set_caption(&text).map_err(|detail| refused(&detail))?;
                    }
                    *self.caption.borrow_mut() = text;
                } else {
                    *self.tag.borrow_mut() = text;
                }
                Ok(Variant::empty())
            }
            _ => Err(refused(&format!("UserForm.{name} is unavailable"))),
        }
    }

    fn geometry_member(
        &self,
        index: usize,
        kind: DynamicMemberKind,
        args: &[Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Let};
        let mut geometry = self.geometry.get();
        match (kind, args) {
            (Get, []) => Ok(Variant::from_f32(geometry[index].unwrap_or_else(|| self.outside(index)))),
            (Let, [value]) => {
                let mut value = coordinate(value, index)?;
                // Excel 20625: Width = 10 makes 102, Height = 0 makes 29.25 (the frame alone).
                if index == 2 {
                    value = value.max(102.0);
                } else if index == 3 {
                    value = value.max(FRAME_PIXELS[1] as f32 * 0.75);
                }
                geometry[index] = Some(value);
                self.geometry.set(geometry);
                self.dirty.set(true);
                if index >= 2 && self.initialized.get() {
                    self.fire(4, context)?;
                }
                Ok(Variant::empty())
            }
            _ => Err(fault(450)),
        }
    }

    /// The design's inside width (2) or height (3) in points.
    fn designed_inside(&self, index: usize) -> f32 {
        match (&self.design, index) {
            (Some(design), 2) if design.inside_width > 0.0 => design.inside_width,
            (Some(design), 3) if design.inside_height > 0.0 => design.inside_height,
            // A new form in the designer: ClientWidth 4560, ClientHeight 3015 twips.
            (_, 2) => 228.0,
            _ => 150.75,
        }
    }

    /// Left, Top, Width or Height before code sets it. Excel 20625 at 96 dpi (frm1
    /// windows-answers section 1): the window is the inside in pixels plus 16 x 39 pixels of
    /// border and caption, so a 228 x 150.75 inside makes 240 x 180.
    fn outside(&self, index: usize) -> f32 {
        match index {
            0 | 1 => 0.0,
            _ => (points_to_pixels(self.designed_inside(index)) + FRAME_PIXELS[index - 2]) as f32 * 0.75,
        }
    }

    /// InsideWidth (2) or InsideHeight (3): the window's whole pixels less the frame.
    fn inside(&self, index: usize) -> f32 {
        match self.geometry.get()[index] {
            Some(outside) => (points_to_pixels(outside) - FRAME_PIXELS[index - 2]).max(0) as f32 * 0.75,
            None => self.designed_inside(index),
        }
    }
}

/// A form window's border and caption in pixels at 96 dpi: 8 left and right, 31 above and 8 below.
const FRAME_PIXELS: [i32; 2] = [16, 39];

/// Points to whole pixels at 96 dpi, as Excel sizes a form's window (200 points make 267).
fn points_to_pixels(points: f32) -> i32 {
    (f64::from(points) * 96.0 / 72.0).round() as i32
}

fn coordinate(value: &Variant, index: usize) -> Result<f32, TypedFault> {
    crate::runtime::coerce_argument(value.clone(), &OxTy::Single)
        .ok()
        .and_then(|value| value.as_f32())
        .filter(|value| value.is_finite())
        .ok_or_else(|| fault(5))
        .and_then(|value| if index >= 2 && value < 0.0 { Err(fault(380)) } else { Ok(value) })
}

impl Drop for Form {
    fn drop(&mut self) {
        self.close();
    }
}

impl HostObjectServices for Form {
    fn new_user_form(&self) -> Result<HostObject, i32> {
        let copy = new_form(self.owner.clone(), &self.name, self.design.clone(), self.interface, self.events);
        Ok(copy.object(self.interface))
    }

    fn user_form_visible(&self) -> bool {
        self.visible()
    }

    fn resolve_interface(&self, interface: InterfaceId) -> Result<HostObject, i32> {
        if interface != self.interface {
            return Err(13);
        }
        Ok(self.own.upgrade().ok_or(91)?.object(interface))
    }

    fn subscribe_event(
        &self,
        event: &EventDescriptor,
        callback: EventCallback,
    ) -> Result<EventSubscription, i32> {
        if event.interface != self.events {
            return Err(438);
        }
        // Excel 20625 never raised Deactivate for a form (frm1 windows-answers).
        if !matches!(event.name.as_str(), "Initialize" | "Activate" | "Terminate" | "Resize" | "Deactivate" | CONTROL_EVENT) {
            *self.unavailable_event.borrow_mut() = Some(event.name.clone());
        }
        let callback = Rc::new(callback);
        self.callbacks.borrow_mut().insert(event.dispatch_id, Rc::downgrade(&callback));
        Ok(EventSubscription::new(callback))
    }

    fn invoke_early(
        &self,
        call: &EarlyMemberCall<'_>,
        args: &mut [Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        if call.name.eq_ignore_ascii_case("Move")
            && call.arguments.iter().any(|arg| arg.name.is_some())
        {
            return Err(fault(446));
        }
        self.invoke(call.name, call.kind, args, context)
    }

    fn invoke_dynamic(
        &self,
        call: &DynamicMemberCall,
        args: &mut [Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        if call
            .name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case("Move"))
            && call.arguments.iter().any(|arg| arg.name.is_some())
        {
            return Err(fault(446));
        }
        self.invoke(
            call.name.as_deref().ok_or_else(|| fault(438))?,
            call.kind,
            args,
            context,
        )
    }
}

pub(crate) fn pump(context: &mut TypedContext) -> Result<(), TypedFault> {
    let pending = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    for form in pending.into_iter().filter_map(|form| form.upgrade()) {
        if form.visible() {
            form.fire(2, context)?;
            if form.headless.get() {
                form.unload(0, context)?;
            }
        }
    }
    Ok(())
}

/// The outermost run failed: as Excel's End, the forms it showed modeless and has not yet
/// activated go away without QueryClose or Terminate (frm1 windows-answers), and their Activate
/// does not run later in another run.
pub(crate) fn end_failed_run() {
    let pending = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    for form in pending.into_iter().filter_map(|form| form.upgrade()) {
        form.close();
        form.initialized.set(false);
    }
}

pub(crate) fn pump_from_host() -> Result<(), TypedFault> {
    if PENDING.with(|pending| pending.borrow().is_empty()) {
        return Ok(());
    }
    api::with_native_callback_context(pump).unwrap_or_else(|_| {
        // A dynamic call has no typed callback budget. Its remaining form work is pumped
        // at the host's outer procedure boundary when the session is available again.
        Err(refused(
            "UserForm activation inside this DoEvents call is unavailable",
        ))
    })
}

/// `UserForm.Controls`: every control of the form, in site order.
pub(crate) struct ControlsCollection {
    own: Weak<Self>,
    form: Weak<Form>,
}

impl ControlsCollection {
    fn variant(form: &Form) -> Variant {
        let collection = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            form: form.own.clone(),
        });
        let descriptor = calc_object_model::Descriptor::get();
        let interface = descriptor
            .id_in("MSForms", "Controls")
            .map(interface_iid_bytes)
            .unwrap_or(form.interface);
        let identity = Rc::as_ptr(&collection).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        let object = unsafe {
            HostObject::new_with_services(interface, vec![], collection.clone(), identity, collection)
        };
        Variant::from_object_ref(object.object_ref())
    }

    fn item(form: &Form, key: &Variant) -> Result<Variant, TypedFault> {
        let controls = form.controls();
        let found = match key.as_bstr() {
            Some(name) => controls
                .iter()
                .find(|control| control.name().eq_ignore_ascii_case(&name.to_string())),
            None => {
                let index = controls::long_of(key)?;
                (index >= 0).then(|| controls.get(index as usize)).flatten()
            }
        };
        found
            .map(|control| control.variant())
            .ok_or_else(|| controls::fault(-2_147_024_809))
    }

    fn invoke(&self, name: Option<&str>, kind: DynamicMemberKind, args: &[Variant]) -> Result<Variant, TypedFault> {
        let form = self.form.upgrade().ok_or_else(|| fault(91))?;
        let folded = name.unwrap_or("item").to_ascii_lowercase();
        match (folded.as_str(), kind, args) {
            ("item" | "", DynamicMemberKind::Get | DynamicMemberKind::Method, [key]) => Self::item(&form, key),
            ("count", DynamicMemberKind::Get, []) => Ok(Variant::from_i32(form.controls().len() as i32)),
            _ => Err(refused(&format!("Controls.{} is unavailable", name.unwrap_or("[default]")))),
        }
    }
}

impl HostObjectServices for ControlsCollection {
    fn resolve_interface(&self, interface: InterfaceId) -> Result<HostObject, i32> {
        let own = self.own.upgrade().ok_or(91)?;
        let identity = Rc::as_ptr(&own).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        Ok(unsafe { HostObject::new_with_services(interface, vec![], own.clone(), identity, own) })
    }

    fn invoke_early(
        &self,
        call: &EarlyMemberCall<'_>,
        args: &mut [Variant],
        _context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        let name = (call.member_id != 0).then_some(call.name);
        self.invoke(name, call.kind, args)
    }

    fn invoke_dynamic(
        &self,
        call: &DynamicMemberCall,
        args: &mut [Variant],
        _context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        self.invoke(call.name.as_deref(), call.kind, args)
    }

    fn enumerator(&self, _context: &mut TypedContext) -> Result<calcvba_host_api::object::HostEnumerator, i32> {
        let controls = self.form.upgrade().ok_or(91)?.controls();
        let mut at = 0;
        Ok(calcvba_host_api::object::HostEnumerator::new(move |_| {
            let next = controls.get(at).map(|control| calcvba_host_api::Value::Object(Some(control.object())));
            at += 1;
            Ok(next)
        }))
    }
}

/// The control behind `reference`, for the interpreter's calls and event subscriptions.
pub(crate) fn lookup_control(reference: &ObjectRef) -> Option<Rc<Control>> {
    let object = HostObject::from_object_ref(reference)?;
    object.payload()?.downcast_ref::<Control>()?.own.upgrade()
}

/// The `Controls` collection behind `reference`.
pub(crate) fn lookup_collection(reference: &ObjectRef) -> Option<Rc<ControlsCollection>> {
    let object = HostObject::from_object_ref(reference)?;
    object.payload()?.downcast_ref::<ControlsCollection>()?.own.upgrade()
}

impl ControlsCollection {
    pub(crate) fn invoke_hal(
        &self,
        name: Option<&str>,
        kind: DynamicMemberKind,
        args: &[calcvba_com::DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let (values, _) = crate::projection::unpack_dynamic_args(args);
        self.invoke(name, kind, &values)
    }
}

/// Deliver the window input that arrived for a modeless form while no macro waits on it.
/// Returns whether any form took input.
pub fn pump_modeless() -> Result<bool, String> {
    let shown = SHOWN.with(|shown| {
        let mut shown = shown.borrow_mut();
        shown.retain(|form| form.upgrade().is_some_and(|form| form.visible()));
        shown.clone()
    });
    let mut any = false;
    for form in shown.into_iter().filter_map(|form| form.upgrade()) {
        let Some(view) = form.view.borrow().clone() else {
            continue;
        };
        while let Some(input) = view.try_input().map_err(|reason| reason.to_string())? {
            any = true;
            let mut context = TypedContext {
                remaining_blocks: 1_000_000,
            };
            form.input(&input, &mut context).map_err(|fault| fault.description)?;
            form.flush().map_err(|fault| fault.description)?;
        }
        form.flush().map_err(|fault| fault.description)?;
    }
    Ok(any)
}

/// An interpreter subscription to a control's events; dropping it unsubscribes.
pub(crate) struct ControlConnection(#[allow(dead_code)] pub(crate) Rc<()>);
impl calcvba_com::call::ComEventConnection for ControlConnection {}

pub(crate) fn member_kind(kind: TypeLibMemberInvokeKind) -> DynamicMemberKind {
    match kind {
        TypeLibMemberInvokeKind::Method => DynamicMemberKind::Method,
        TypeLibMemberInvokeKind::PropertyGet => DynamicMemberKind::Get,
        TypeLibMemberInvokeKind::PropertyPut => DynamicMemberKind::Let,
        TypeLibMemberInvokeKind::PropertyPutRef => DynamicMemberKind::Set,
    }
}

/// The name (None for the default member) and kind an interpreter late-bound call selects.
pub(crate) fn dynamic_selector(
    member: &DynamicMemberSelector,
    kind: Option<DynamicCallKind>,
) -> Result<(Option<&str>, DynamicMemberKind), TypedFault> {
    let kind = match kind {
        Some(DynamicCallKind::Method) => DynamicMemberKind::Method,
        Some(DynamicCallKind::PropertyLet) => DynamicMemberKind::Let,
        Some(DynamicCallKind::PropertySet) => DynamicMemberKind::Set,
        Some(DynamicCallKind::PropertyGet) | None => DynamicMemberKind::Get,
    };
    let name = match member {
        DynamicMemberSelector::Name(name) | DynamicMemberSelector::TokenNamed { name, .. } => Some(name.as_str()),
        DynamicMemberSelector::DefaultMember => None,
        _ => return Err(controls::refused("Form control member selection by index")),
    };
    Ok((name, kind))
}

