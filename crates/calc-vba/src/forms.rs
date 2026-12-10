//! Host the predeclared UserForm document and its visible lifetime.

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

/// A UserForm the application is being asked to present.
pub struct FormWindow {
    /// The form's caption at Show.
    pub caption: String,
    /// Whether Show waits until the window closes.
    pub modal: bool,
    /// Explicit Left, Top, Width and Height in points, when set by VBA.
    pub geometry: [Option<f32>; 4],
}

/// One visible form window supplied by the application.
pub trait FormView {
    /// Whether the person can still see the form.
    fn visible(&self) -> bool;
    /// Close the form after VBA hides it or drops its instance.
    fn close(&self);
    /// Change the window's title after VBA changes Caption.
    fn set_caption(&self, caption: &str) -> Result<(), String>;
    /// Process window input until the person or VBA dismisses the modal form.
    fn wait_until_closed(&self) -> Result<(), String>;
}

/// The application carrier for a VBA UserForm on the current thread.
pub trait FormPresenter {
    /// Open the window and return a handle to its lifetime.
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String>;
}

thread_local! {
    static PRESENTER: RefCell<Option<Rc<dyn FormPresenter>>> = const { RefCell::new(None) };
    static PENDING: RefCell<Vec<Weak<Form>>> = const { RefCell::new(Vec::new()) };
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
    has_controls: bool,
    attach_failure: RefCell<Option<String>>,
    unavailable_event: RefCell<Option<String>>,
    has_lifecycle_handlers: Cell<bool>,
    caption: RefCell<String>,
    tag: RefCell<String>,
    geometry: Cell<[Option<f32>; 4]>,
    view: RefCell<Option<Rc<dyn FormView>>>,
    initialized: Cell<bool>,
    displaying: Cell<bool>,
    headless: Cell<bool>,
}

pub(crate) fn attach(
    owner: Weak<calcvba_host::OwnedSession>,
    name: &str,
    has_controls: bool,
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
    let form = Rc::new_cyclic(|own| Form {
        owner,
        own: own.clone(),
        name: name.to_owned(),
        interface: interface_iid_bytes(descriptor.default_interface(form)),
        events: interface_iid_bytes(events),
        has_controls,
        attach_failure: RefCell::new(None),
        unavailable_event: RefCell::new(None),
        has_lifecycle_handlers: Cell::new(false),
        caption: RefCell::new(name.to_owned()),
        tag: RefCell::new(String::new()),
        geometry: Cell::new([None; 4]),
        view: RefCell::new(None),
        initialized: Cell::new(false),
        displaying: Cell::new(false),
        headless: Cell::new(false),
    });
    if let Err(error) = session.attach_document(name, &form.object(form.interface)) {
        // A designer may have an event signature the runtime cannot deliver yet.
        // Retain the refusal on its container so it cannot make Show succeed silently.
        *form.attach_failure.borrow_mut() =
            Some(format!("UserForm.Show cannot attach {name}: {error}"));
    }
    Ok(())
}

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
        if name.eq_ignore_ascii_case("Show") && self.has_lifecycle_handlers.get() {
            return Err(refused(
                "UserForm.Show cannot deliver lifecycle handlers inside this VBA run (dc-7dioy)",
            ));
        }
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

    fn fire(&self, event: i32, context: &mut TypedContext) -> Result<(), TypedFault> {
        let owner = self
            .owner
            .upgrade()
            .ok_or_else(|| refused("The UserForm project has closed"))?;
        owner
            .deliver_document_event(
                &self.name,
                self.events,
                USERFORM_VBE_BASE + 0x100 + event,
                &mut [],
                context,
            )
            .map_err(|error| refused(&format!("UserForm event in {}: {error}", self.name)))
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
        if self.has_controls {
            return Err(refused(
                "UserForm.Show with designer controls requires a control presenter (dc-1jia7)",
            ));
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
        if !self.initialized.get() {
            self.fire(0, context)?;
            self.initialized.set(true);
        }
        let view = presenter
            .map(|presenter| {
                presenter
                    .present(&FormWindow {
                        caption: self.caption.borrow().clone(),
                        modal,
                        geometry: self.geometry.get(),
                    })
                    .map_err(|reason| refused(&format!("UserForm.Show: {reason}")))
            })
            .transpose()?;
        *self.view.borrow_mut() = view.clone();
        self.headless.set(close);
        if !modal {
            PENDING.with(|pending| pending.borrow_mut().push(self.own.clone()));
            return Ok(());
        }
        self.fire(2, context)?;
        let unloaded = self.visible();
        if let Some(view) = view {
            view.wait_until_closed()
                .map_err(|reason| refused(&format!("UserForm.Show: {reason}")))?;
        }
        self.close();
        if unloaded {
            self.initialized.set(false);
        }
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
        if let Some(index) = ["left", "top", "width", "height"]
            .iter()
            .position(|name| *name == folded)
        {
            return self.geometry_member(index, kind, args);
        }
        match (folded.as_str(), kind, args) {
            ("show", Method, _) => self.show(args, context),
            ("hide", Method, []) => {
                self.close();
                Ok(Variant::empty())
            }
            ("visible", Get, []) => Ok(Variant::from_bool(self.visible())),
            ("name", Get, []) => Ok(Variant::from_string(self.name.as_str())),
            ("caption", Get, []) => Ok(Variant::from_string(self.caption.borrow().as_str())),
            ("tag", Get, []) => Ok(Variant::from_string(self.tag.borrow().as_str())),
            ("move", Method, values) if (1..=4).contains(&values.len()) => {
                if self.visible() {
                    return Err(refused("Moving a visible UserForm is unavailable"));
                }
                let mut geometry = self.geometry.get();
                for (index, value) in values.iter().enumerate() {
                    if value.as_error_code() != Some(0x8002_0004_u32 as i32) || index == 0 {
                        geometry[index] = Some(coordinate(value, index)?);
                    }
                }
                self.geometry.set(geometry);
                Ok(Variant::empty())
            }
            ("caption" | "tag", Let, [arg]) => {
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
    ) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Let};
        let mut geometry = self.geometry.get();
        match (kind, args) {
            (Get, []) => geometry[index]
                .or_else(|| (index < 2).then_some(0.0))
                .map(Variant::from_f32)
                .ok_or_else(|| refused("The UserForm's saved design size is unavailable")),
            (Let, [value]) if !self.visible() => {
                geometry[index] = Some(coordinate(value, index)?);
                self.geometry.set(geometry);
                Ok(Variant::empty())
            }
            _ => Err(refused(
                "Changing the dimensions of a visible UserForm is unavailable",
            )),
        }
    }
}

fn coordinate(value: &Variant, index: usize) -> Result<f32, TypedFault> {
    crate::runtime::coerce_argument(value.clone(), &OxTy::Single)
        .ok()
        .and_then(|value| value.as_f32())
        .filter(|value| value.is_finite() && (index < 2 || *value > 0.0))
        .ok_or_else(|| fault(5))
}

impl Drop for Form {
    fn drop(&mut self) {
        self.close();
    }
}

impl HostObjectServices for Form {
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
        if matches!(event.name.as_str(), "Initialize" | "Activate") {
            self.has_lifecycle_handlers.set(true);
        } else {
            *self.unavailable_event.borrow_mut() = Some(event.name.clone());
        }
        // The form delivers lifecycle notifications through its owning document session.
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
                form.close();
                form.initialized.set(false);
            }
        }
    }
    Ok(())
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
