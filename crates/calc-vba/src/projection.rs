//! One VBA projection onto `calc_object_model::ObjectModel` (dc-piw0.5,
//! docs/architecture/OBJECT_MODEL.md section 8).
//!
//! Every Excel and Office object exposed to VBA (whether in DNA Calc over
//! `WorkbookAutomation`, or in OneCalc / standalone hosts over `InvocationModel`)
//! is a service-backed `calcvba_host_api::HostObject` carrying an `ObjectRef` and
//! an `Rc<dyn ObjectModel>`. This module translates between CalcVBA's `Variant` /
//! `EarlyMemberCall` / `DynamicMemberCall` and `calc_object_model::Call` /
//! `AutoValue` / `AutoError`, and never implements Excel member semantics itself.
use crate::descriptor;
use calc_object_model::{
    AutoArray, AutoArrayShape, AutoError, AutoValue, Call, Descriptor, InterfaceId, InvokeKind, Member,
    ObjectKey, ObjectModel, ObjectRef, ParamFlag, ReportItem,
    descriptor::{TypeKind, TypeRef},
};
use calc_func::value::ExcelText;
use calcvba_host_api::{
    self as api,
    object::{
        DynamicArgument, DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, EventCallback,
        EventDescriptor, EventParameter, EventSubscription, HostEnumerator, HostObject,
        HostObjectServices, InterfaceId as VbaIid,
    },
};
use calcvba_hal::HostServices;
use calcvba_runtime::{
    ObjectRef as VbaObjectRef, ObjectRefExt, VarType, Variant,
    safe_array::{SafeArray, SafeArrayBound, VT_R4_VALUE},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::{Rc, Weak},
    sync::{Arc, atomic::{AtomicU64, Ordering}},
};

const E_INVALIDARG: i32 = 0x8007_0057u32 as i32;
const E_FAIL: i32 = 0x8000_4005u32 as i32;
const DISP_E_PARAMNOTFOUND: i32 = 0x8002_0004u32 as i32;
const DISP_E_TYPEMISMATCH: i32 = 0x8002_0005u32 as i32;
const DISP_E_UNKNOWNNAME: i32 = 0x8002_0006u32 as i32;
const DISP_E_OVERFLOW: i32 = 0x8002_000Au32 as i32;
const DISP_E_BADINDEX: i32 = 0x8002_000Bu32 as i32;
const DISP_E_BADPARAMCOUNT: i32 = 0x8002_000Eu32 as i32;

// Per-thread registry of active session `ObjectModel`s, keyed by an opaque `u64`
// id held by `SpreadsheetHost` (which must be `Send + Sync` for `HostServices`).
thread_local! {
    static SESSION_MODELS: RefCell<HashMap<u64, Session>> = RefCell::new(HashMap::new());
    /// The objects that raise events, latest last. Every wrapper of such an object finds its hub
    /// here, so a `WithEvents` variable may hold any of them.
    static EVENT_HUBS: RefCell<Vec<(Weak<dyn ObjectModel>, ObjectRef, Weak<EventHub>)>> = const { RefCell::new(Vec::new()) };
}

/// A session's object model, and the wrappers of the objects Excel has one of: each read of such
/// an object gives the same wrapper, whose address is what `ObjPtr` answers (dc-bhl6c). They hold
/// the model, so the session drops them.
struct Session {
    model: Rc<dyn ObjectModel>,
    single: HashMap<(ObjectRef, VbaIid), HostObject>,
    /// CalcVBA's host for the objects that are not of the model, where there are such objects.
    outside: Option<Arc<dyn HostServices>>,
}

/// The application's events that DNA Calc raises. A handler for another one is refused by name (dc-p89s2).
const APPLICATION_EVENTS: &[&str] = &[
    "NewWorkbook", "WorkbookOpen", "WorkbookActivate", "WorkbookDeactivate", "WindowActivate", "WindowDeactivate",
    "SheetActivate", "SheetDeactivate", "SheetSelectionChange", "SheetChange", "SheetCalculate", "SheetBeforeDoubleClick",
    "SheetBeforeRightClick", "SheetFollowHyperlink",
    "WorkbookNewSheet", "WorkbookBeforeSave", "WorkbookAfterSave", "WorkbookBeforePrint", "WorkbookBeforeClose",
    "AfterCalculate",
];

static NEXT_MODEL_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn register_model(model: Rc<dyn ObjectModel>, outside: Option<Arc<dyn HostServices>>) -> u64 {
    let id = NEXT_MODEL_ID
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .expect("VBA object-model id exhausted");
    SESSION_MODELS.with(|map| {
        map.borrow_mut().insert(id, Session { model, single: HashMap::new(), outside });
    });
    id
}

pub(crate) fn unregister_model(id: u64) {
    if id != 0 {
        // Dropping a wrapper calls the model, which may look a session up here.
        let ended = SESSION_MODELS.with(|map| map.borrow_mut().remove(&id));
        drop(ended);
    }
}

pub(crate) fn get_model(id: u64) -> Option<Rc<dyn ObjectModel>> {
    if id == 0 {
        return None;
    }
    SESSION_MODELS.with(|map| map.borrow().get(&id).map(|session| session.model.clone()))
}

/// CalcVBA's host for the objects outside `model`, in the session of `model`.
fn outside_of(model: &Rc<dyn ObjectModel>) -> Option<Arc<dyn HostServices>> {
    SESSION_MODELS.with(|map| {
        map.borrow().values().filter(|session| Rc::ptr_eq(&session.model, model)).find_map(|session| session.outside.clone())
    })
}

/// The one wrapper of `object` for `iid` in the session of `model`, made by `make` at the first
/// read. An object that Excel makes anew at each read, or of no session, is made each time.
fn single_view(
    model: &Rc<dyn ObjectModel>,
    object: &ObjectRef,
    iid: VbaIid,
    make: impl FnOnce() -> HostObject,
) -> HostObject {
    if !object.key.is_one_object() {
        return make();
    }
    let id = SESSION_MODELS.with(|map| {
        let sessions = map.borrow();
        sessions.iter().find(|(_, session)| Rc::ptr_eq(&session.model, model)).map(|(id, _)| *id)
    });
    let Some(id) = id else { return make() };
    let key = (object.clone(), iid);
    let found = SESSION_MODELS.with(|map| map.borrow().get(&id)?.single.get(&key).cloned());
    found.unwrap_or_else(|| {
        let made = make();
        SESSION_MODELS.with(|map| {
            if let Some(session) = map.borrow_mut().get_mut(&id) {
                session.single.insert(key, made.clone());
            }
        });
        made
    })
}

/// Active event subscriptions for a projected event source.
pub(crate) struct EventHub {
    pub(crate) interface: InterfaceId,
    next: Cell<u64>,
    callbacks: RefCell<BTreeMap<u64, (EventDescriptor, EventCallback)>>,
}

impl EventHub {
    /// The hub of `object`, which raises events from now until the hub is dropped.
    pub(crate) fn new(model: &Rc<dyn ObjectModel>, object: &ObjectRef) -> Rc<Self> {
        let hub = Rc::new(Self {
            interface: object.interface,
            next: Cell::new(1),
            callbacks: RefCell::default(),
        });
        EVENT_HUBS.with(|hubs| {
            let mut hubs = hubs.borrow_mut();
            hubs.retain(|(_, _, hub)| hub.strong_count() > 0);
            hubs.push((Rc::downgrade(model), object.clone(), Rc::downgrade(&hub)));
        });
        hub
    }

    pub(crate) fn of(model: &Rc<dyn ObjectModel>, object: &ObjectRef) -> Option<Rc<Self>> {
        let model = Rc::downgrade(model);
        EVENT_HUBS.with(|hubs| {
            let hubs = hubs.borrow();
            let mut found = hubs.iter().rev().filter(|(owner, source, _)| source == object && owner.ptr_eq(&model));
            found.find_map(|(_, _, hub)| hub.upgrade())
        })
    }

    /// The objects of `model` that somebody listens to.
    pub(crate) fn objects(model: &Rc<dyn ObjectModel>) -> Vec<ObjectRef> {
        let model = Rc::downgrade(model);
        EVENT_HUBS.with(|hubs| {
            let hubs = hubs.borrow();
            hubs.iter().filter(|(owner, _, hub)| hub.strong_count() > 0 && owner.ptr_eq(&model)).map(|(_, object, _)| object.clone()).collect()
        })
    }

    pub(crate) fn subscription_count(&self) -> usize {
        self.callbacks.borrow().len()
    }

    /// Who hears `name`, in Excel's order: the `WithEvents` variables, the one set last first, then the
    /// module of the object itself (Excel 16.0.20625, dc-dls0z, dc-2b973).
    pub(crate) fn matching_ids(&self, name: &str) -> Vec<u64> {
        let callbacks = self.callbacks.borrow();
        let ids = |own_module| {
            let listens = move |d: &EventDescriptor| d.own_module == own_module && d.name.eq_ignore_ascii_case(name);
            callbacks.iter().filter(move |(_, (descriptor, _))| listens(descriptor)).map(|(id, _)| *id)
        };
        ids(false).rev().chain(ids(true)).collect()
    }

    pub(crate) fn has_callbacks(&self, name: &str) -> bool {
        self.callbacks.borrow().values().any(|(descriptor, _)| descriptor.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn callback(&self, id: u64) -> Option<EventCallback> {
        self.callbacks.borrow().get(&id).map(|(_, cb)| cb.clone())
    }
}

struct Subscription {
    hub: Weak<EventHub>,
    /// The hub of a chart or a query table, which lives as long as somebody listens to it.
    _kept: Option<Rc<EventHub>>,
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.callbacks.borrow_mut().remove(&self.id);
        }
    }
}

/// Shared state behind one VBA `HostObject` wrapper. Dropping the last `Rc` notifies
/// `ObjectModel::released` so tracked `StoredReference` leases are returned promptly.
pub(crate) struct ModelObject {
    self_weak: Weak<Self>,
    pub(crate) model: Rc<dyn ObjectModel>,
    pub(crate) object: ObjectRef,
    /// When `Some`, this object is an event `Target` bound to a specific event lease.
    pub(crate) lease: Option<u64>,
    /// The object that this one is for the running project ([`ModelObject::here`]), and which holds the lease.
    of: Option<Rc<ModelObject>>,
}

struct ModelPayload(Rc<ModelObject>);

impl Drop for ModelObject {
    fn drop(&mut self) {
        if self.of.is_none() {
            self.model.released(&self.object);
        }
    }
}

/// Wrap an `ObjectRef` as a service-backed `HostObject` carrying the real descriptor IID.
pub(crate) fn wrap_object(
    model: Rc<dyn ObjectModel>,
    object: ObjectRef,
    lease: Option<u64>,
) -> HostObject {
    let iid = descriptor::interface_iid_bytes(object.interface);
    let new = |model, object| {
        let inner = Rc::new_cyclic(|weak| ModelObject { self_weak: weak.clone(), model, object, lease, of: None });
        make_view(inner, iid)
    };
    if lease.is_some() {
        return new(model, object);
    }
    single_view(&model.clone(), &object.clone(), iid, || new(model, object))
}

fn make_view(inner: Rc<ModelObject>, iid: VbaIid) -> HostObject {
    let identity = Rc::as_ptr(&inner).cast();
    let payload = Rc::new(ModelPayload(inner.clone()));
    // SAFETY: `inner` is retained by both the payload and services for the full lifetime of the
    // `HostObject` and every view returned from `resolve_interface`, keeping `identity` canonical
    // and live without fabricating any native COM vtable.
    unsafe { HostObject::new_with_services(iid, vec![], payload, identity, inner) }
}

/// Extract the underlying `ModelObject` from a `VbaObjectRef` (including document module
/// singletons such as `Me` or `ThisWorkbook`, whose `HOST_DOCUMENT_FIELD` holds the `HostObject`).
pub(crate) fn unwrap_model_object(reference: &VbaObjectRef) -> Option<Rc<ModelObject>> {
    let host = unwrap_host_document(reference)?;
    host.payload()?
        .downcast_ref::<ModelPayload>()
        .map(|p| p.0.clone())
}

/// The object of the model that a value is.
fn own_object(value: &Variant) -> Option<Rc<ModelObject>> {
    unwrap_model_object(&value.as_object_ref()?)
}

pub(crate) fn unwrap_host_document(reference: &VbaObjectRef) -> Option<HostObject> {
    HostObject::from_object_ref(reference).or_else(|| {
        let native = reference.project_field_get(calcvba_bundle::HOST_DOCUMENT_FIELD)?;
        HostObject::from_object_ref(&native.as_object_ref()?)
    })
}

fn of_forms(id: InterfaceId) -> bool {
    Descriptor::get().library(id).name == "MSForms"
}

fn interface_supports_iid(object_iface: InterfaceId, requested: VbaIid) -> bool {
    if requested == api::object::IDISPATCH {
        return true;
    }
    let d = Descriptor::get();
    if requested == descriptor::interface_iid_bytes(object_iface) {
        return true;
    }
    let iface_name = &d.ty(object_iface).name;
    if iface_name == "_Application" && requested == descriptor::global_iid_bytes() {
        return true;
    }
    let guid = descriptor::bytes_to_guid(requested);
    if let Some(req_id) = d.by_guid(&guid) {
        if d.default_interface(req_id) == object_iface {
            return true;
        }
        // Walk base interface chain (e.g. TextFrame2 -> _IMsoDispObj).
        let mut current = Some(object_iface);
        while let Some(at) = current {
            if at == req_id {
                return true;
            }
            current = d
                .ty(at)
                .base
                .as_deref()
                .filter(|b| !b.eq_ignore_ascii_case("IDispatch") && !b.eq_ignore_ascii_case("IUnknown"))
                .and_then(|b| d.id(b));
        }
    }
    false
}

fn check_lease(lease: Option<u64>) -> Result<(), api::TypedFault> {
    let Some(expected) = lease else {
        return Ok(());
    };
    if !crate::events::lease_is_active(expected) {
        let reason = "an event Target outside its admitted event view";
        crate::runtime::spreadsheet::record_capability_refusal(reason);
        crate::events::record_event_refusal(reason.to_owned());
        return Err(fault(91, reason));
    }
    Ok(())
}

/// `Err` shows VBA's own text for a number that has one; `detail` describes the others.
pub(crate) fn fault(number: i32, detail: impl Into<String>) -> api::TypedFault {
    api::TypedFault {
        number,
        description: calcvba_runtime::vba_error::error_description(number, &detail.into()).into(),
        source: None,
        help_file: None,
        help_context: None,
    }
}

/// Error 1004 for which the object gave no text, in Excel's words: a member that VBA calls through the vtable is named
/// with its interface, one that it calls through IDispatch is not (Excel 16.0.20729: `Range("NoSuchName")`).
fn worded(mut fault: api::TypedFault, early: Option<&EarlyMemberCall<'_>>) -> api::TypedFault {
    // What Excel tells a caller through IDispatch of this one; through the vtable it gives no text.
    const SHOW_ALL: &str = "Unable to get the ShowAllData property of the Worksheet class";
    let untold = fault.description.is_empty() || fault.description == SHOW_ALL && early.is_some();
    if fault.number != 1004 || !untold {
        return fault;
    }
    let interface = early.and_then(|call| {
        if call.interface == crate::descriptor::global_iid_bytes() {
            return Some("_Global");
        }
        let descriptor = Descriptor::get();
        let kind = descriptor.ty(descriptor.by_guid(&crate::descriptor::bytes_to_guid(call.interface))?);
        (kind.dual && !kind.dispatch_only).then_some(kind.name.as_str())
    });
    fault.description = match (early, interface) {
        (Some(call), Some(interface)) => format!("Method '{}' of object '{interface}' failed", call.name),
        _ => "Application-defined or object-defined error".to_owned(),
    };
    fault
}

/// A method that failed without a reason, in Excel's words.
fn failed(mut fault: api::TypedFault, interface: InterfaceId, member: Option<&str>, kind: InvokeKind) -> api::TypedFault {
    if let Some(member) = member.filter(|_| fault.number == E_FAIL && kind == InvokeKind::Method) {
        fault.description = format!("Method '{member}' of object '{}' failed", Descriptor::get().ty(interface).name);
    }
    fault
}

/// VBA's `SendKeys`: the application's own method of the name.
pub(crate) fn send_keys(model: &dyn ObjectModel, keys: &Variant, wait: &Variant) -> Result<(), api::TypedFault> {
    let application = model.application();
    let args = [keys, wait].map(variant_to_auto).into_iter().collect::<Result<Vec<_>, _>>();
    let args = args.map_err(|error| map_auto_error(model, error))?;
    let member = Descriptor::get().member(application.interface, "SendKeys", InvokeKind::Method)
        .ok_or_else(|| fault(438, String::new()))?;
    model.invoke(&application, &Call { interface: application.interface, member, args, lcid: 0 })
        .map(drop)
        .map_err(|error| map_auto_error(model, error))
}

fn map_auto_error(model: &dyn ObjectModel, error: AutoError) -> api::TypedFault {
    match &error {
        AutoError::NotModelled { owner, .. } => {
            model.record_refusal(&error);
            let description = error.description();
            crate::runtime::spreadsheet::record_not_modelled(owner, description.clone());
            crate::events::record_event_refusal(description.clone());
            fault(1004, description)
        }
        AutoError::Excel { number, description } => fault(*number, description.clone()),
        AutoError::PolicyDenied { number, capability, subject } => {
            crate::events::record_object_denial(capability, subject.clone());
            fault(*number, error.description())
        }
        AutoError::NotAvailableHere { capability, route, subject } => {
            model.record_refusal(&error);
            crate::events::record_event_unavailable(
                calc_object_model::policy::Unavailable { capability: *capability, route: *route },
                subject.clone(),
            );
            fault(error.number(), error.description())
        }
        AutoError::Status(hr) => {
            let number = match *hr {
                DISP_E_TYPEMISMATCH => 13,
                DISP_E_BADPARAMCOUNT => 450,
                DISP_E_BADINDEX => 9,
                DISP_E_UNKNOWNNAME => 438,
                DISP_E_OVERFLOW => 6,
                DISP_E_PARAMNOTFOUND => 448,
                // Excel 16.0.20729, for command bars (dc-1r82v).
                E_INVALIDARG => return fault(5, "Invalid procedure call or argument"),
                E_FAIL => return fault(E_FAIL, calcvba_runtime::vba_error::default_error_message(E_FAIL)),
                other if (other as u32 & 0xFFFF_0000) == 0x800A_0000 => other & 0xFFFF,
                _ => 1004,
            };
            fault(number, error.description())
        }
        AutoError::Disconnected => fault(424, error.description()),
        AutoError::AfterCommit { cause, .. } => map_auto_error(model, cause.as_ref().clone()),
    }
}

fn to_invoke_kind(kind: DynamicMemberKind) -> InvokeKind {
    match kind {
        DynamicMemberKind::Get => InvokeKind::Get,
        DynamicMemberKind::Let => InvokeKind::Put,
        DynamicMemberKind::Set => InvokeKind::Putref,
        DynamicMemberKind::Method => InvokeKind::Method,
    }
}

fn d_is_application(iface: InterfaceId) -> bool {
    let d = Descriptor::get();
    d.id("Application").map(|app| d.default_interface(app)) == Some(iface)
}

fn lookup_member_by_dispid(
    iface: InterfaceId,
    dispid: i32,
    kind: InvokeKind,
) -> Option<&'static Member> {
    let d = Descriptor::get();
    d.member_by_dispid(iface, dispid, kind).or_else(|| match kind {
        InvokeKind::Get => d.member_by_dispid(iface, dispid, InvokeKind::Method),
        InvokeKind::Method => d.member_by_dispid(iface, dispid, InvokeKind::Get),
        InvokeKind::Putref => d.member_by_dispid(iface, dispid, InvokeKind::Put),
        InvokeKind::Put => d.member_by_dispid(iface, dispid, InvokeKind::Putref),
    })
}

fn lookup_member_by_name(
    iface: InterfaceId,
    name: Option<&str>,
    kind: InvokeKind,
) -> Option<&'static Member> {
    match name {
        None => lookup_member_by_dispid(iface, 0, kind),
        Some(name) => {
            let d = Descriptor::get();
            d.member(iface, name, kind).or_else(|| match kind {
                InvokeKind::Get => d.member(iface, name, InvokeKind::Method),
                InvokeKind::Method => d.member(iface, name, InvokeKind::Get),
                InvokeKind::Putref => d.member(iface, name, InvokeKind::Put),
                InvokeKind::Put => d.member(iface, name, InvokeKind::Putref),
            })
        }
    }
}

fn bind_arguments(
    member: &Member,
    values: &[Variant],
    names: &[Option<&str>],
) -> Result<Vec<AutoValue>, AutoError> {
    let declared: Vec<_> = member.arguments().collect();
    let is_put = matches!(member.invoke, InvokeKind::Put | InvokeKind::Putref);
    let has_named = names.iter().any(Option::is_some);

    if !has_named {
        if values.len() > declared.len() {
            return Err(AutoError::Status(DISP_E_BADPARAMCOUNT));
        }
        return values.iter().map(variant_to_auto).collect();
    }

    let mut slots = vec![AutoValue::Missing; declared.len()];
    let mut supplied = vec![false; declared.len()];
    let value_count = if is_put && !declared.is_empty() {
        let rhs = values.last().ok_or(AutoError::Status(DISP_E_BADPARAMCOUNT))?;
        let last = declared.len() - 1;
        slots[last] = variant_to_auto(rhs)?;
        supplied[last] = true;
        values.len() - 1
    } else {
        values.len()
    };

    for pos in 0..value_count {
        let slot = match names.get(pos).copied().flatten() {
            Some(param_name) => declared
                .iter()
                .position(|p| {
                    p.name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(param_name))
                })
                .ok_or_else(|| AutoError::Status(DISP_E_PARAMNOTFOUND))?,
            None => pos,
        };
        if slot >= declared.len() || supplied[slot] {
            return Err(AutoError::Status(DISP_E_PARAMNOTFOUND));
        }
        slots[slot] = variant_to_auto(&values[pos])?;
        supplied[slot] = true;
    }

    if declared.iter().zip(&supplied).any(|(param, &present)| {
        !present && !param.has(ParamFlag::Optional) && !param.has(ParamFlag::Hasdefault)
    }) {
        return Err(AutoError::Status(DISP_E_BADPARAMCOUNT));
    }

    if !is_put {
        while slots.last().is_some_and(AutoValue::is_missing) {
            slots.pop();
        }
    }
    Ok(slots)
}

pub(crate) fn variant_to_auto(value: &Variant) -> Result<AutoValue, AutoError> {
    Ok(match value.vtype() {
        VarType::Empty => AutoValue::Empty,
        VarType::Null => AutoValue::Null,
        VarType::Boolean => AutoValue::Bool(value.as_bool().expect("Boolean carrier")),
        VarType::Byte => AutoValue::I2(i16::from(value.as_u8().expect("Byte carrier"))),
        VarType::Integer => AutoValue::I2(value.as_i16().expect("Integer carrier")),
        VarType::Long => AutoValue::I4(value.as_i32().expect("Long carrier")),
        VarType::LongLong => {
            let n = value.as_i64().expect("LongLong carrier");
            match i32::try_from(n) {
                Ok(v) => AutoValue::I4(v),
                Err(_) => AutoValue::R8(n as f64),
            }
        }
        VarType::Single => AutoValue::R4(value.as_f32().expect("Single carrier")),
        VarType::Double => AutoValue::R8(value.as_f64().expect("Double carrier")),
        VarType::Currency => AutoValue::Currency(value.as_currency_scaled_i64().expect("Currency carrier")),
        VarType::Date => AutoValue::Date(value.as_date_f64().expect("Date carrier")),
        VarType::Decimal => {
            let number = calcvba_runtime::coerce::coerce_to(value, VarType::Double)
                .map_err(|_| AutoError::Status(DISP_E_TYPEMISMATCH))?;
            AutoValue::R8(number.as_f64().expect("Double coercion"))
        }
        VarType::Error => {
            let code = value.as_error_code().expect("Error carrier");
            if code == DISP_E_PARAMNOTFOUND {
                AutoValue::Missing
            } else if (code as u32 & 0xFFFF_0000) == 0x800A_0000 {
                AutoValue::Error(code & 0xFFFF)
            } else {
                AutoValue::Error(code)
            }
        }
        VarType::String => {
            let text = value.as_bstr().expect("String carrier");
            if !text.byte_len().is_multiple_of(2) {
                return Err(AutoError::not_modelled(
                    "odd BSTR byte length in Automation",
                    "dc-piw0",
                ));
            }
            AutoValue::Text(ExcelText::from_utf16_code_units(text.to_utf16_units()))
        }
        VarType::Object => match value.as_object_ref() {
            None => AutoValue::Empty,
            Some(reference) => {
                let Some(inner) = unwrap_model_object(&reference) else {
                    return Err(AutoError::Status(DISP_E_TYPEMISMATCH));
                };
                if let Some(expected) = inner.lease
                    && !crate::events::lease_is_active(expected)
                {
                    return Err(AutoError::not_modelled(
                        "an event Target outside its admitted event view",
                        "dc-hsa5.12",
                    ));
                }
                AutoValue::Object(inner.object.clone())
            }
        },
        VarType::ArrayVariant => {
            let array = value
                .as_safearray()
                .ok_or(AutoError::Status(DISP_E_TYPEMISMATCH))?;
            let bounds = array
                .bounds()
                .ok_or(AutoError::Status(DISP_E_TYPEMISMATCH))?;
            let (rows, columns) = match bounds.as_slice() {
                [dimension] => (1, dimension.count),
                [rows, cols] => (rows.count, cols.count),
                _ => {
                    return Err(AutoError::not_modelled(
                        "Automation array with rank > 2",
                        "dc-1nbp.6",
                    ));
                }
            };
            if rows == 0 || columns == 0 {
                return Err(AutoError::Status(DISP_E_TYPEMISMATCH));
            }
            // Convert VBA column-major (first dimension fastest) to AutoArray row-major.
            let mut values = Vec::with_capacity((rows as usize) * (columns as usize));
            for r in 0..rows as usize {
                for c in 0..columns as usize {
                    let elem = array
                        .variant_element(r + c * rows as usize)
                        .map_err(|_| AutoError::Status(DISP_E_TYPEMISMATCH))?;
                    values.push(variant_to_auto(&elem)?);
                }
            }
            let array = match bounds.as_slice() {
                [dimension] => AutoArray::vector(dimension.lower, values),
                [row, column] => AutoArray::matrix(rows, columns, (row.lower, column.lower), values),
                _ => unreachable!("rank checked before decoding elements"),
            };
            AutoValue::Array(Box::new(array))
        }
        _ => {
            return Err(AutoError::not_modelled(
                "unsupported VBA Variant carrier in Automation",
                "dc-piw0",
            ));
        }
    })
}

pub(crate) fn auto_to_variant(
    value: AutoValue,
    model: &Rc<dyn ObjectModel>,
) -> Result<Variant, AutoError> {
    Ok(match value {
        AutoValue::Empty => Variant::empty(),
        AutoValue::Null => Variant::null(),
        AutoValue::Missing => Variant::from_error_code(DISP_E_PARAMNOTFOUND),
        AutoValue::Bool(v) => Variant::from_bool(v),
        AutoValue::I2(v) => Variant::from_i16(v),
        AutoValue::I4(v) => Variant::from_i32(v),
        AutoValue::R4(v) => Variant::from_f32(v),
        AutoValue::R8(v) => Variant::from_f64(v),
        AutoValue::Currency(v) => Variant::from_currency_scaled_i64(v),
        AutoValue::Date(v) => Variant::from_date_f64(v),
        AutoValue::Error(code) => Variant::from_error_code(code),
        AutoValue::Text(t) => {
            let text = String::from_utf16(t.utf16_code_units()).map_err(|_| {
                AutoError::not_modelled("invalid UTF-16 text in Automation result", "dc-hsa5.12")
            })?;
            Variant::from_string(text)
        }
        AutoValue::Object(obj) => {
            Variant::from_object_ref(wrap_object(model.clone(), obj, None).object_ref())
        }
        AutoValue::Foreign(_) => {
            return Err(AutoError::not_modelled(
                "foreign Automation object in VBA",
                "dc-piw0",
            ));
        }
        AutoValue::Array(arr) => {
            let (rows, columns) = arr.grid_size();
            let (row_count, column_count) = (rows as usize, columns as usize);
            // A list may have nothing in it, such as `Series.Values` of a new series: its upper bound is 0.
            let nothing = matches!(arr.shape, AutoArrayShape::Vector { .. }) && columns == 0;
            if rows == 0 || (columns == 0 && !nothing) || row_count.checked_mul(column_count) != Some(arr.values.len()) {
                return Err(AutoError::not_modelled(
                    "malformed Automation array result",
                    "dc-piw0",
                ));
            }
            // Convert AutoArray row-major to VBA column-major (first dimension fastest).
            let mut cells = Vec::with_capacity(arr.values.len());
            for c in 0..column_count {
                for r in 0..row_count {
                    cells.push(auto_to_variant(arr.values[r * column_count + c].clone(), model)?);
                }
            }
            let bounds = match arr.shape {
                AutoArrayShape::Vector { lower } => vec![SafeArrayBound { count: columns, lower }],
                AutoArrayShape::Matrix { lower, .. } => vec![
                    SafeArrayBound { count: rows, lower: lower.0 },
                    SafeArrayBound { count: columns, lower: lower.1 },
                ],
            };
            // Numbers that are all Single make an array of Single, as `Shape.Vertices` answers.
            let single = !nothing && arr.values.iter().all(|value| matches!(value, AutoValue::R4(_)));
            let safe = if single { SafeArray::from_typed_variants_nd(bounds, VT_R4_VALUE, cells) } else { SafeArray::from_shape_and_variants(bounds, cells) }
                .map_err(|_| AutoError::not_modelled("SafeArray allocation", "dc-piw0"))?;
            Variant::from_safearray(safe)
        }
    })
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dispatch_object_result_preserves_nothing_and_scalar_empty() {
        use calc_object_model::ObjectKey;

        struct EmptyRange;
        impl ObjectModel for EmptyRange {
            fn application(&self) -> ObjectRef {
                ObjectRef::new(Descriptor::get().id("_Application").unwrap(), ObjectKey::Application)
            }

            fn invoke(&self, _: &ObjectRef, _: &Call<'_>) -> Result<AutoValue, AutoError> {
                Ok(AutoValue::Empty)
            }
        }

        let range = ObjectRef::new(Descriptor::get().id("Range").unwrap(), ObjectKey::Host(1));
        let range = wrap_object(Rc::new(EmptyRange), range, None);
        let range = unwrap_model_object(&range.object_ref()).unwrap();
        let call = |member| range.invoke_late(Some(member), InvokeKind::Get, &[], &[]).unwrap();
        let table = call("ListObject");
        assert_eq!(table.vtype(), VarType::Object);
        assert!(table.as_object_ref().is_none());
        assert_eq!(call("Value2").vtype(), VarType::Empty);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn declared_office_dispatch_ids_reach_the_workbook_object_model() {
        use calc_object_model::{ObjectKey, command_bars::CommandBars};

        #[derive(Default)]
        struct OfficeModel(CommandBars);

        impl ObjectModel for OfficeModel {
            fn application(&self) -> ObjectRef {
                let interface = Descriptor::get().id("_Application").unwrap();
                ObjectRef::new(interface, ObjectKey::Application)
            }

            fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
                self.0.invoke(self.application(), target, call, None)
            }
        }

        let model = Rc::new(OfficeModel::default());
        let application = wrap_object(model.clone(), model.application(), None);
        let application = unwrap_model_object(&application.object_ref()).unwrap();
        let bars = application
            .invoke_late(Some("CommandBars"), InvokeKind::Get, &[], &[])
            .unwrap();
        let bars = unwrap_model_object(&bars.as_object_ref().unwrap()).unwrap();
        let bar = bars
            .invoke_late(
                Some("Item"),
                InvokeKind::Get,
                &[Variant::from_string("Worksheet Menu Bar")],
                &[None],
            )
            .unwrap();
        let bar = unwrap_model_object(&bar.as_object_ref().unwrap()).unwrap();
        let controls = Descriptor::get()
            .member(bar.object.interface, "Controls", InvokeKind::Get)
            .unwrap();
        let controls = bar
            .early_member(controls.dispid, InvokeKind::Get, &[], &[])
            .unwrap();
        let controls = unwrap_model_object(&controls.as_object_ref().unwrap()).unwrap();
        let count = controls
            .invoke_late(Some("Count"), InvokeKind::Get, &[], &[])
            .unwrap();
        assert_eq!(count.as_i32(), Some(9));
    }
}

#[cfg(test)]
mod array_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn variant_vector_keeps_its_negative_lower_bound() {
        let array = SafeArray::from_shape_and_variants(
            vec![SafeArrayBound { count: 2, lower: -3 }],
            vec![Variant::from_i32(7), Variant::from_i32(8)],
        )
        .unwrap();
        let decoded = variant_to_auto(&Variant::from_safearray(array)).unwrap();
        let AutoValue::Array(decoded) = decoded else {
            panic!("expected an Automation array");
        };
        assert_eq!(decoded.shape, AutoArrayShape::Vector { lower: -3 });
        assert!(matches!(decoded.values.as_slice(), [AutoValue::I4(7), AutoValue::I4(8)]));
    }
}

/// Dispinterfaces declare the result directly. Dual members put it in an out parameter.
fn returns_object(member: &Member) -> bool {
    let result = match member.retval() {
        Some(parameter) => {
            let TypeRef::Pointer(out) = parameter.type_ref().underlying() else {
                return false;
            };
            *out
        }
        None => TypeRef::parse(&member.ret).underlying(),
    };
    matches!(result, TypeRef::Pointer(interface) if matches!(*interface, TypeRef::Named(_)))
}

/// `msoOLEControlObject`, the type of a shape that holds an ActiveX control.
const ACTIVE_X: i32 = 12;

/// What a running control answers for its shape.
const PLACE_MEMBERS: [&str; 5] = ["Left", "Top", "Width", "Height", "Visible"];

/// What an `OLEObject` answers, as its `Shape` gives it: sides as Singles, and `msoTrue` for True.
fn of_shape(value: &Variant) -> Variant {
    if let Some(shown) = value.as_bool() {
        return Variant::from_i32(if shown { -1 } else { 0 });
    }
    value.as_f64().map_or_else(|| value.clone(), |side| Variant::from_f32(side as f32))
}

/// The properties that keep an object given to them without `Set`: a series stays linked to the cells, and an icon
/// format takes the set.
fn takes_object(interface: InterfaceId, member: &Member) -> bool {
    match Descriptor::get().ty(interface).name.as_str() {
        "Series" => matches!(member.name.as_str(), "Values" | "XValues" | "ErrorBar"),
        "IconSetCondition" => member.name == "IconSet",
        "Watches" => matches!(member.name.as_str(), "Add" | "Item" | "_Default"),
        _ => false,
    }
}

/// The arguments that read the cell given to them: `Find(What:=Range("A1"))` looks for what A1 holds.
fn reads_value(interface: InterfaceId, member: &Member, argument: &str) -> bool {
    Descriptor::get().ty(interface).name == "Range"
        && match member.name.as_str() {
            "Find" | "Replace" => matches!(argument, "What" | "Replacement"),
            "AutoFilter" => matches!(argument, "Criteria1" | "Criteria2"),
            "GoalSeek" => argument == "Goal",
            _ => false,
        }
}

impl ModelObject {
    fn invoke_member(
        &self,
        member: &Member,
        values: &[Variant],
        names: &[Option<&str>],
    ) -> Result<Variant, api::TypedFault> {
        check_lease(self.lease)?;
        // `boxes(1)` with `Set boxes = ActiveSheet.CheckBoxes`: the default member of the older collections is a value
        // without arguments, and VBA gives the object of that number (Excel 16.0.20729).
        if member.name == "_Default"
            && member.invoke == InvokeKind::Get
            && !values.is_empty()
            && member.arguments().next().is_none()
            && let Some(item) = Descriptor::get().member(self.object.interface, "Item", InvokeKind::Method)
        {
            return self.invoke_member(item, values, names).map_err(|mut fault| {
                fault.description = fault.description.replace("get the Item property", "get the _Default property");
                fault
            });
        }
        let space = self.model.identity_space();
        let control = self.control_key(member);
        let key = control.as_ref().unwrap_or(&self.object.key);
        if let Some(answer) = crate::calcforms::ole_member(space, key, member, values) {
            let through_shape = matches!(self.object.key, ObjectKey::Report { item: ReportItem::Shape(_), .. });
            return answer.map(|value| if through_shape { of_shape(&value) } else { value }).map_err(|(number, description)| fault(number, description));
        }
        if let Some(answer) = self.each_shape(space, member, values, names) {
            return answer;
        }
        let new_control = self.sheet_for_new_control(space, key, member)?;
        let value = self.ask_model(member, &self.given_values(member, values, names)?, names)?;
        self.follow_control(space, key, control.as_ref(), new_control.as_ref(), member, &value)?;
        Ok(value)
    }

    /// The worksheet that takes the control which `OLEObjects.Add` or `Shapes.AddOLEObject` makes; `None` for every other member.
    fn sheet_for_new_control(&self, space: usize, key: &ObjectKey, member: &Member) -> Result<Option<ObjectKey>, api::TypedFault> {
        let ObjectKey::Report { workbook, sheet, item } = key else { return Ok(None) };
        if !matches!((item, member.name.as_str()), (ReportItem::OleObjects, "Add") | (ReportItem::Shapes, "AddOLEObject")) {
            return Ok(None);
        }
        let sheet = ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet };
        if !crate::calcforms::takes_controls(space, &sheet, || self.own_value("Parent")) {
            let refusal = AutoError::not_modelled("OLEObjects.Add on a sheet without a module of its own", "dc-m2mm5");
            return Err(map_auto_error(&*self.model, refusal));
        }
        Ok(Some(sheet))
    }

    /// The values of a call as the member takes them: the records of a recordset, and the value of an object that is
    /// assigned without `Set`.
    fn given_values<'v>(
        &self,
        member: &Member,
        values: &'v [Variant],
        names: &[Option<&str>],
    ) -> Result<std::borrow::Cow<'v, [Variant]>, api::TypedFault> {
        if crate::recordset::is_copy(member) {
            let outside = outside_of(&self.model);
            return crate::recordset::with_records(values, names, outside.as_deref())
                .map(Into::into)
                .map_err(|(number, description)| fault(number, description));
        }
        if member.invoke == InvokeKind::Put
            && !takes_object(self.object.interface, member)
            && let Some((value, given)) = values.split_last()
            && let Some(plain) = self.plain_value(value)?
        {
            return Ok(given.iter().cloned().chain([plain]).collect::<Vec<_>>().into());
        }
        if matches!(member.name.as_str(), "Find" | "Replace" | "AutoFilter" | "GoalSeek") && values.iter().any(|value| value.as_object_ref().is_some()) {
            return self.read_values(member, values, names).map(Into::into);
        }
        Ok(values.into())
    }

    /// The call itself. `Application.Run` nests here once for each macro that runs another, so what is only needed
    /// before or after the call stands in functions of its own: their stack is free again while the macro runs.
    fn ask_model(&self, member: &Member, values: &[Variant], names: &[Option<&str>]) -> Result<Variant, api::TypedFault> {
        let (args, handed) = self.arguments_for(member, values, names)?;
        let call = Call {
            interface: self.object.interface,
            member,
            args,
            lcid: 0,
        };
        let invoke = || self.model.invoke_with_observation(&self.object, &call);
        let (result, returned) = match handed {
            Some(given) => crate::run_values::calling(given, invoke),
            None => (invoke(), None),
        };
        self.answer_of(member, result, returned)
    }

    /// The arguments of a call for the object model, and for `Application.Run` the values that its macro gets.
    fn arguments_for<'v>(
        &self,
        member: &Member,
        values: &'v [Variant],
        names: &[Option<&str>],
    ) -> Result<(Vec<AutoValue>, Option<&'v [Variant]>), api::TypedFault> {
        // The macro that `Application.Run` starts gets the values themselves, also those the object model has no form for.
        let handed = match values {
            [name, given @ ..] if member.name == "Run" && d_is_application(self.object.interface) && names.iter().all(Option::is_none) => {
                Some((name, given))
            }
            _ => None,
        };
        let args = match handed {
            Some((name, given)) => variant_to_auto(name)
                .map(|name| std::iter::once(name).chain(given.iter().map(|value| variant_to_auto(value).unwrap_or(AutoValue::Foreign(0)))).collect()),
            None => bind_arguments(member, values, names),
        };
        let args = args.map_err(|err| map_auto_error(&*self.model, err))?;
        Ok((args, handed.map(|(_, given)| given)))
    }

    /// The value of a call that the object model answered with `result`; `returned` is what a macro gave back itself.
    fn answer_of(
        &self,
        member: &Member,
        result: Result<(AutoValue, Option<std::num::NonZeroU32>), AutoError>,
        returned: Option<Variant>,
    ) -> Result<Variant, api::TypedFault> {
        let (result, observation) = result.map_err(|err| match err {
            // What the macro said of its own error comes back from Application.Run, whatever its number.
            AutoError::Excel { number, description } if member.name == "Run" && !description.is_empty() => {
                api::TypedFault { description, ..fault(number, "") }
            }
            err => map_auto_error(&*self.model, err),
        })?;
        if let Some(returned) = returned {
            return Ok(returned);
        }
        let mut value = if matches!(result, AutoValue::Empty) && returns_object(member) {
            Variant::nothing()
        } else {
            auto_to_variant(result, &self.model).map_err(|err| map_auto_error(&*self.model, err))?
        };
        if let Some(tag) = observation {
            value.set_observation_tag(tag);
        }
        Ok(value)
    }

    /// Let the running controls follow a call that made, renamed or linked one of them. `value` is what the call gave.
    fn follow_control(
        &self,
        space: usize,
        key: &ObjectKey,
        control: Option<&ObjectKey>,
        new_control: Option<&ObjectKey>,
        member: &Member,
        value: &Variant,
    ) -> Result<(), api::TypedFault> {
        if member.invoke == InvokeKind::Put && matches!(member.name.as_str(), "LinkedCell" | "ListFillRange") {
            // The control works with the cells as the workbook keeps them from now on.
            let kept = self.named(Some(member.name.as_str()), InvokeKind::Get).map(|read| self.invoke_member(read, &[], &[]));
            if let Some(Ok(kept)) = kept {
                crate::calcforms::put_ole_cells(space, key, &member.name, kept);
            }
        }
        if let Some(sheet) = new_control
            && !own_object(value).and_then(|made| {
                // Of a shape its control.
                if member.name == "Add" { Some(made) } else { own_object(&own_object(&made.own_value("OLEFormat")?)?.own_value("Object")?) }
            }).is_some_and(|made| made.run_control(sheet))
        {
            return Err(fault(1004, "Cannot insert object."));
        }
        if member.invoke == InvokeKind::Put
            && member.name == "Name"
            && let Some(ObjectKey::Report { workbook, sheet, item: ReportItem::OleObject(before) }) = control
            && let Some(name) = self.text_of("Name")
        {
            crate::calcforms::rename_sheet_control(space, &ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet }, before, &name);
        }
        Ok(())
    }

    /// The place, size and visibility of several shapes with an ActiveX control among them: each shape is asked by itself,
    /// because the running control answers for its own.
    fn each_shape(&self, space: usize, member: &Member, values: &[Variant], names: &[Option<&str>]) -> Option<Result<Variant, api::TypedFault>> {
        let ObjectKey::Report { workbook, sheet, item: ReportItem::ShapeRange(items) } = &self.object.key else { return None };
        if !PLACE_MEMBERS.contains(&member.name.as_str()) || member.invoke == InvokeKind::Get && items.len() > 1 {
            return None;
        }
        if !crate::calcforms::has_controls(space, &ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet }) {
            return None;
        }
        let item = self.named(Some("Item"), InvokeKind::Method)?;
        let shapes: Option<Vec<_>> = (1..=items.len() as i32)
            .map(|at| own_object(&self.ask_model(item, &[Variant::from_i32(at)], &[None]).ok()?))
            .collect();
        let shapes = shapes?;
        if !shapes.iter().any(|shape| shape.own_value("Type").and_then(|kind| kind.as_i32()) == Some(ACTIVE_X)) {
            return None;
        }
        let mut last = Variant::empty();
        for shape in shapes {
            match shape.invoke_member(shape.named(Some(member.name.as_str()), member.invoke)?, values, names) {
                Ok(value) => last = value,
                fault => return Some(fault),
            }
        }
        Some(Ok(last))
    }

    /// The object by its name, as the running controls know it, where it is one that code put on the sheet.
    fn control_key(&self, member: &Member) -> Option<ObjectKey> {
        let ObjectKey::Report { workbook, sheet, item } = &self.object.key else { return None };
        match item {
            ReportItem::PlacedControl(_) => {}
            // The place, size and visibility of an ActiveX control through its shape.
            ReportItem::Shape(_) if PLACE_MEMBERS.contains(&member.name.as_str()) => {
                let of = ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet };
                if !crate::calcforms::has_controls(self.model.identity_space(), &of) || self.own_value("Type")?.as_i32() != Some(ACTIVE_X) {
                    return None;
                }
            }
            _ => return None,
        }
        if member.name == "Name" && member.invoke == InvokeKind::Get {
            return None;
        }
        Some(ObjectKey::Report { workbook: *workbook, sheet: *sheet, item: ReportItem::OleObject(self.text_of("Name")?) })
    }

    fn own_value(&self, member: &str) -> Option<Variant> {
        self.invoke_member(self.named(Some(member), InvokeKind::Get)?, &[], &[]).ok()
    }

    fn text_of(&self, member: &str) -> Option<String> {
        Some(self.own_value(member)?.as_bstr()?.to_string())
    }

    /// Make the running control of this `OLEObject`, which a macro has just put on `sheet`.
    fn run_control(&self, sheet: &ObjectKey) -> bool {
        let side = |member: &str| match variant_to_auto(&self.own_value(member)?) {
            Ok(AutoValue::R8(points)) => Some(points),
            _ => None,
        };
        let place = || Some([side("Left")?, side("Top")?, side("Width")?, side("Height")?]);
        let (Some(class), Some(name), Some(place)) = (self.text_of("progID"), self.text_of("Name"), place()) else { return false };
        let sheet_name = self.own_value("Parent").and_then(|parent| own_object(&parent)?.text_of("Name")).unwrap_or_default();
        crate::calcforms::add_sheet_control(self.model.identity_space(), sheet, &sheet_name, &class, &name, place)
    }

    /// Gives the caller's arguments the values that the call left in them.
    fn write_back(&self, arguments: &mut [Variant], names: &[Option<&str>], member: impl FnOnce() -> Option<&'static Member>) {
        if !writes_arguments(self.object.interface) {
            return;
        }
        let changed = self.model.take_changed_arguments();
        let Some(member) = member().filter(|_| !changed.is_empty()) else { return };
        for (at, value) in changed {
            let name = member.arguments().nth(at).and_then(|own| own.name.as_deref());
            let given = names.iter().position(|own| own.is_some() && name.zip(*own).is_some_and(|(name, own)| name.eq_ignore_ascii_case(own)));
            let place = given.or_else(|| names.get(at).is_none_or(Option::is_none).then_some(at));
            if let Some(argument) = place.and_then(|at| arguments.get_mut(at)) && let Ok(value) = auto_to_variant(value, &self.model) {
                *argument = value;
            }
        }
    }

    /// A member of the object's class, or one that the host gives this object beside it.
    fn numbered(&self, dispid: i32, kind: InvokeKind) -> Option<&'static Member> {
        lookup_member_by_dispid(self.object.interface, dispid, kind).or_else(|| self.own(kind, |own| own.dispid == dispid))
    }

    fn named(&self, name: Option<&str>, kind: InvokeKind) -> Option<&'static Member> {
        lookup_member_by_name(self.object.interface, name, kind).or_else(|| {
            let name = name?;
            self.own(kind, |own| own.name.eq_ignore_ascii_case(name))
        })
    }

    fn own(&self, kind: InvokeKind, is: impl Fn(&Member) -> bool) -> Option<&'static Member> {
        let other = match kind {
            InvokeKind::Get => InvokeKind::Method,
            InvokeKind::Method => InvokeKind::Get,
            InvokeKind::Putref => InvokeKind::Put,
            InvokeKind::Put => InvokeKind::Putref,
        };
        let members = self.model.own_members(&self.object);
        [kind, other].into_iter().find_map(|kind| members.iter().find(|own| own.invoke == kind && is(own)))
    }

    /// Whether a variable of this type takes a control of a form's design: `MSForms.Control` takes each.
    fn is_control(&self, interface: VbaIid) -> bool {
        let d = Descriptor::get();
        let asked = d.by_guid(&descriptor::bytes_to_guid(interface)).map(|id| d.default_interface(id));
        asked.is_some() && asked == d.id_in("MSForms", "IControl") && !self.model.own_members(&self.object).is_empty()
    }

    fn early_member(
        &self,
        member_dispid: i32,
        kind: InvokeKind,
        values: &[Variant],
        names: &[Option<&str>],
    ) -> Result<Variant, api::TypedFault> {
        let interface = self.object.interface;
        if let Some(member) = self.numbered(member_dispid, kind) {
            return self.invoke_member(member, values, names);
        }
        // Office's declared dispatch IDs can be greater than our Application alias base.
        let base = crate::descriptor::APPLICATION_ALIAS_BASE;
        if kind == InvokeKind::Method
            && member_dispid >= base
            && d_is_application(interface)
            && let Some(alias) = crate::descriptor::application_alias_members(Descriptor::get())
                .get((member_dispid - base) as usize)
                .copied()
        {
            return self.invoke_application_alias(alias, values, names);
        }
        Err(fault(438, format!("unknown member dispid {member_dispid}")))
    }

    /// `Application.<name>(...)` for a worksheet-function name: the call `WorksheetFunction.<name>`
    /// answers, except that a worksheet error comes back as a value (dc-711ye).
    fn invoke_application_alias(
        &self,
        member: &'static Member,
        values: &[Variant],
        names: &[Option<&str>],
    ) -> Result<Variant, api::TypedFault> {
        let d = Descriptor::get();
        let functions_member = d
            .member(self.object.interface, "WorksheetFunction", InvokeKind::Get)
            .ok_or_else(|| fault(438, "Application.WorksheetFunction missing from descriptor"))?;
        let functions = self.invoke_member(functions_member, &[], &[])?;
        let target = functions
            .as_object_ref()
            .and_then(|r| unwrap_model_object(&r))
            .ok_or_else(|| fault(438, "Application.WorksheetFunction is not an object"))?;
        calc_object_model::profile::worksheet_function::call_as_application(|| {
            target.invoke_member(member, values, names)
        })
    }

    fn invoke_late(
        &self,
        name: Option<&str>,
        kind: InvokeKind,
        values: &[Variant],
        names: &[Option<&str>],
    ) -> Result<Variant, api::TypedFault> {
        if let Some(member) = self.named(name, kind) {
            // In OLE Automation / VBA, indexing a 0-arg object-valued property on a late-bound
            // receiver (e.g. `Worksheets("S").Range("A1:B2").Cells(2, 2)` or `wb.Worksheets("S")`)
            // evaluates the 0-arg getter and forwards the arguments to the returned object's
            // default member (DISPID 0).
            if name.is_some()
                && !values.is_empty()
                && matches!(member.invoke, InvokeKind::Get | InvokeKind::Method)
                && member.arguments().next().is_none()
            {
                let inner = self.invoke_member(member, &[], &[])?;
                if let Some(target) = inner.as_object_ref().and_then(|r| unwrap_model_object(&r)) {
                    return target.invoke_late(None, kind, values, names);
                }
            }
            return self.invoke_member(member, values, names);
        }
        // VBA forwards Let through a read-only object getter to the returned object's default
        // setter (`lo.Range = 9`). Set with no indices targets the named property itself.
        // Indexed assignments such as `ws.Cells(2, 2) = 9` pass their indices to the setter, and those to a
        // collection reach the item's (`wb.BuiltinDocumentProperties("Title") = "Report"`).
        if (name.is_some() || values.len() > 1)
            && !values.is_empty()
            && (kind == InvokeKind::Put || (kind == InvokeKind::Putref && values.len() > 1))
            && let Some(getter) =
                self.named(name, InvokeKind::Get)
        {
            let params = getter.arguments().count();
            if params == 0 && name.is_some() {
                let inner = self.invoke_member(getter, &[], &[])?;
                if let Some(target) = inner.as_object_ref().and_then(|r| unwrap_model_object(&r)) {
                    return target.invoke_late(None, kind, values, names);
                }
            } else if params > 0 && values.len() > 1 {
                // `ws.Range("A1") = 3`: the getter takes the leading arguments (its own
                // parameters), the returned object's default member takes the assigned value
                // (dc-z34rd).
                let split = params.min(values.len() - 1);
                let inner = self.invoke_member(getter, &values[..split], &names[..split])?;
                if let Some(target) = inner.as_object_ref().and_then(|r| unwrap_model_object(&r)) {
                    return target.invoke_late(None, kind, &values[split..], &names[split..]);
                }
            }
        }
        if let Some(name) = name
            && d_is_application(self.object.interface)
            && let Some(alias) = crate::descriptor::application_alias_members(Descriptor::get())
                .into_iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
        {
            return self.invoke_application_alias(alias, values, names);
        }
        if let Some(name) = name
            && kind == InvokeKind::Get
            && values.is_empty()
        {
            check_lease(self.lease)?;
            if let Some(control) = crate::calcforms::sheet_control(self.model.identity_space(), &self.object.key, name) {
                return Ok(control);
            }
            if let Some(result) = self.model.get_dynamic_property(&self.object, name) {
                return result.and_then(|value| auto_to_variant(value, &self.model))
                    .map_err(|error| map_auto_error(&*self.model, error));
            }
        }
        Err(fault(438, format!("unknown member {name:?}")))
    }

    /// A call of a running procedure. The events it raises may wait for the page.
    fn host_call(
        &self,
        context: &mut api::TypedContext,
        call: impl FnOnce() -> Result<Variant, api::TypedFault>,
    ) -> Result<Variant, api::TypedFault> {
        api::with_native_call(context, || crate::dialog::with_events(call, || self.model.resume_events()))
    }

    /// This object as the running project's own `Application` gives it, where it came from another project, whose object
    /// model has no workbook to work with now.
    fn here(&self) -> Option<HostObject> {
        let model = crate::stand_in::running_model()?;
        let other = !Rc::ptr_eq(&model, &self.model) && model.identity_space() == self.model.identity_space();
        let of = self.self_weak.upgrade().filter(|_| other && self.lease.is_none())?;
        let object = self.object.clone();
        let own = Rc::new_cyclic(|weak| ModelObject { self_weak: weak.clone(), model, object, lease: None, of: Some(of) });
        Some(make_view(own, descriptor::interface_iid_bytes(self.object.interface)))
    }

    /// `Workbooks("Rates.xlsm").Refresh` and `Worksheets("Data").Total`: what the workbook's or sheet's own module
    /// has, once the object itself does not know the name.
    fn module_member(
        &self, call: &DynamicMemberCall, arguments: &mut [Variant], context: &mut api::TypedContext,
    ) -> Option<Result<Variant, api::TypedFault>> {
        let class = Descriptor::get().ty(self.object.interface).name.as_str();
        let name = call.name.as_deref().filter(|name| {
            matches!(class, "_Workbook" | "_Worksheet" | "_Chart")
                && [InvokeKind::Get, InvokeKind::Put, InvokeKind::Method].iter().all(|kind| self.named(Some(name), *kind).is_none())
        })?;
        let (book, module) = api::with_native_call(context, || {
            let read = |of: &Self, name| of.invoke_late(Some(name), InvokeKind::Get, &[], &[]).ok();
            let text = |of: &Self, name| Some(read(of, name)?.as_bstr()?.to_string());
            let book = if class == "_Workbook" { None } else { Some(unwrap_model_object(&read(self, "Parent")?.as_object_ref()?)?) };
            Some((text(book.as_deref().unwrap_or(self), "Name")?, text(self, "CodeName")?))
        })?;
        crate::stand_in::module_member(&self.model, &book, &module, name, call, arguments, context)
    }

    /// Keep what was asked, for whoever wants to know why a macro stopped (`crate::events::take_last_failure`).
    fn note_failure(&self, member: &str, arguments: &[Variant], fault: &api::TypedFault) {
        let argument = |value: &Variant| match (value.as_bstr(), value.as_f64()) {
            (Some(text), _) => format!("{:?}", text.to_string()),
            (_, Some(number)) => number.to_string(),
            _ if value.as_object_ref().is_some() => "an object".to_owned(),
            _ => "…".to_owned(),
        };
        let arguments = arguments.iter().map(argument).collect::<Vec<_>>().join(", ");
        let class = Descriptor::get().ty(self.object.interface).name.trim_start_matches('_');
        crate::events::record_failure(format!("{class}.{member}({arguments}): error {}, {}", fault.number, fault.description));
    }

    /// The value of an object that stands to the right of an assignment without `Set`: its default member's, as Excel
    /// reads it from the object it is passed. `None` for another value and an object without one.
    /// The arguments of a call, with the value of each object where the member wants one ([`reads_value`]).
    fn read_values(&self, member: &Member, values: &[Variant], names: &[Option<&str>]) -> Result<Vec<Variant>, api::TypedFault> {
        let own: Vec<_> = member.arguments().map(|own| own.name.as_deref().unwrap_or_default()).collect();
        values.iter().enumerate().map(|(at, value)| {
            let argument = names.get(at).copied().flatten().or_else(|| own.get(at).copied()).unwrap_or_default();
            let argument = own.iter().find(|name| name.eq_ignore_ascii_case(argument)).copied().unwrap_or_default();
            let plain = if reads_value(self.object.interface, member, argument) { self.plain_value(value)? } else { None };
            Ok(plain.unwrap_or_else(|| value.clone()))
        }).collect()
    }

    fn plain_value(&self, value: &Variant) -> Result<Option<Variant>, api::TypedFault> {
        let Some(object) = value.as_object_ref() else { return Ok(None) };
        if let Some(own) = unwrap_model_object(&object) {
            return own.default_member_value();
        }
        if let Some(host) = unwrap_host_document(&object) {
            return host.default_value(&mut api::TypedContext { remaining_blocks: 0 }).transpose();
        }
        if calcvba_lib::objects::is_object(&object) {
            return Ok(calcvba_lib::objects::dispatch(&object, "", calcvba_bundle::ProjectMemberKind::PropertyGet, &[], &[]).ok());
        }
        if object.is_project_instance() {
            return crate::stand_in::default_value(&object, &self.model);
        }
        Ok(outside_of(&self.model).and_then(|outside| {
            use calcvba_com::call::{ComCallKind, ComMember};
            outside.com().invoke_object(&object, ComMember::Id(0), ComCallKind::Get, &[]).ok()
        }))
    }

    fn default_member_value(&self) -> Result<Option<Variant>, api::TypedFault> {
        check_lease(self.lease)?;
        let Some(member) = lookup_member_by_dispid(self.object.interface, 0, InvokeKind::Get)
        else {
            return Ok(None);
        };
        self.invoke_member(member, &[], &[]).map(Some)
    }

    /// Materialize a `Range` returned from a worksheet function through `Value2` (matching Excel
    /// without failing on unmodelled date/currency formats).
    pub(crate) fn materialize_udf_range(&self) -> Result<Option<Variant>, api::TypedFault> {
        let d = Descriptor::get();
        if d.ty(self.object.interface).name != "Range" {
            return Ok(None);
        }
        let member = d
            .member(self.object.interface, "Value2", InvokeKind::Get)
            .ok_or_else(|| fault(438, "Range.Value2 missing from descriptor"))?;
        self.invoke_member(member, &[], &[]).map(Some)
    }

    /// What `For Each` goes through in a Range: its areas, or their rows or columns.
    fn range_parts(&self) -> Result<Option<Vec<Rc<ModelObject>>>, api::TypedFault> {
        check_lease(self.lease)?;
        let d = Descriptor::get();
        // For Range, iterate cells in each area in area order (matches Excel, OBJECT_MODEL.md §9).
        if d.ty(self.object.interface).name == "Range" {
            let areas_member = d
                .member(self.object.interface, "Areas", InvokeKind::Get)
                .ok_or_else(|| fault(438, "Range.Areas missing"))?;
            let AutoValue::Object(areas_ref) = self
                .model
                .invoke(
                    &self.object,
                    &Call {
                        interface: self.object.interface,
                        member: areas_member,
                        args: vec![],
                        lcid: 0,
                    },
                )
                .map_err(|err| map_auto_error(&*self.model, err))?
            else {
                return Err(fault(438, "Range.Areas did not return Areas"));
            };
            let areas_obj = Rc::new_cyclic(|weak| ModelObject {
                self_weak: weak.clone(),
                model: self.model.clone(),
                object: areas_ref,
                lease: None,
                of: None,
            });
            let area_count = areas_obj.collection_count()?;
            // A range of rows or columns (`Range.Rows`) gives those, of every area.
            if area_count == 1 {
                let own = self.self_weak.upgrade().ok_or_else(|| fault(424, "Object required"))?;
                return Ok(Some(vec![own]));
            }
            let view = self.object.area_view().and_then(|view| d.member(self.object.interface, view, InvokeKind::Get));
            let mut areas = Vec::new();
            for a in 1..=area_count {
                let area_var = areas_obj.collection_item(a)?;
                let Some(area_ref) = area_var.as_object_ref().and_then(|r| unwrap_model_object(&r))
                else {
                    return Err(fault(438, "Areas.Item did not return Range"));
                };
                let viewed = view.map(|view| area_ref.invoke_member(view, &[], &[])).transpose()?;
                let area_ref = viewed.and_then(|viewed| viewed.as_object_ref()).and_then(|r| unwrap_model_object(&r)).unwrap_or(area_ref);
                areas.push(area_ref);
            }
            return Ok(Some(areas));
        }
        Ok(None)
    }

    fn enumerate_items(&self) -> Result<Vec<Variant>, api::TypedFault> {
        let d = Descriptor::get();
        // Numbers in `CheckBoxes(Array("two", "three"))` count all check boxes of the sheet, `For Each` only gives these two
        // (Excel 16.0.20729).
        if matches!(self.object.key, ObjectKey::Report { item: ReportItem::ShapeRange(_), .. })
            && !matches!(d.ty(self.object.interface).name.as_str(), "ShapeRange" | "DrawingObjects" | "GroupShapes")
            && let Some(drawings) = d.id("DrawingObjects")
        {
            let mut object = self.object.clone();
            object.interface = d.default_interface(drawings);
            let these = Rc::new_cyclic(|weak| ModelObject { self_weak: weak.clone(), model: self.model.clone(), object, lease: self.lease, of: None });
            return these.enumerate_items();
        }
        let count = self.collection_count()?;
        let mut items = Vec::with_capacity(count as usize);
        // The axes of a chart have no numbers of their own: a kind, and the group of series they belong to.
        if d.ty(self.object.interface).name == "Axes" {
            let item = d.member(self.object.interface, "Item", InvokeKind::Method).ok_or_else(|| fault(438, "Axes.Item missing"))?;
            for (group, kind) in [(1, 2), (1, 1), (1, 3), (2, 2), (2, 1)] {
                let args = [AutoValue::I4(kind), AutoValue::I4(group)].to_vec();
                let call = Call { interface: self.object.interface, member: item, args, lcid: 0 };
                if let Ok(axis) = self.model.invoke(&self.object, &call) {
                    items.push(auto_to_variant(axis, &self.model).map_err(|err| map_auto_error(&*self.model, err))?);
                }
            }
            return Ok(items);
        }
        // The controls, pages and tabs of a form count from 0, and so do the watches.
        let first = if of_forms(self.object.interface) { 0 } else { d.first_item(self.object.interface) };
        for i in first..first + count {
            items.push(self.collection_item(i)?);
        }
        Ok(items)
    }

    fn collection_count(&self) -> Result<i32, api::TypedFault> {
        let d = Descriptor::get();
        let member = d
            .member(self.object.interface, "Count", InvokeKind::Get)
            .ok_or_else(|| fault(438, "object is not enumerable"))?;
        let val = self
            .model
            .invoke(
                &self.object,
                &Call {
                    interface: self.object.interface,
                    member,
                    args: vec![],
                    lcid: 0,
                },
            )
            .map_err(|err| map_auto_error(&*self.model, err))?;
        match val {
            AutoValue::I4(n) if n >= 0 => Ok(n),
            AutoValue::I2(n) if n >= 0 => Ok(i32::from(n)),
            AutoValue::R8(n) if n >= 0.0 && n <= i32::MAX as f64 => Ok(n as i32),
            _ => Err(fault(6, "Overflow")),
        }
    }

    fn collection_item(&self, index: i32) -> Result<Variant, api::TypedFault> {
        let d = Descriptor::get();
        let member = d
            .member(self.object.interface, "Item", InvokeKind::Get)
            .or_else(|| d.member(self.object.interface, "Item", InvokeKind::Method))
            .ok_or_else(|| fault(438, "collection has no Item"))?;
        let val = self
            .model
            .invoke(
                &self.object,
                &Call {
                    interface: self.object.interface,
                    member,
                    args: vec![AutoValue::I4(index)],
                    lcid: 0,
                },
            )
            .map_err(|err| map_auto_error(&*self.model, err))?;
        auto_to_variant(val, &self.model).map_err(|err| map_auto_error(&*self.model, err))
    }
}

fn writes_arguments(interface: InterfaceId) -> bool {
    matches!(Descriptor::get().ty(interface).name.as_str(), "_CodeModule" | "_CodePane")
}

fn names_from_specs(specs: &[DynamicArgument]) -> Vec<Option<&str>> {
    specs.iter().map(|s| s.name.as_deref()).collect()
}

impl HostObjectServices for ModelObject {
    /// Only the objects of the macro editor write into their arguments (`CodeModule.Find`).
    fn changes_arguments(&self) -> bool {
        writes_arguments(self.object.interface)
    }

    fn type_name(&self) -> Option<String> {
        let d = Descriptor::get();
        let name = &d.ty(self.object.interface).name;
        // The library MSForms names its interfaces otherwise than the classes: IMdcText is a TextBox.
        if of_forms(self.object.interface) {
            let class = d.types().find(|(id, own)| {
                own.kind == TypeKind::Coclass && of_forms(*id) && own.name != "NewFont" && d.default_interface(*id) == self.object.interface
            });
            if let Some((_, class)) = class {
                return Some(class.name.clone());
            }
        }
        Some(name.trim_start_matches('_').to_owned())
    }

    /// For an outside COM object that asks for a member's number before it calls it.
    fn has_member(&self, name: &str) -> bool {
        self.named(Some(name), InvokeKind::Get).is_some()
            || self.named(Some(name), InvokeKind::Put).is_some()
            || (d_is_application(self.object.interface)
                && crate::descriptor::application_alias_members(Descriptor::get())
                    .into_iter()
                    .any(|member| member.name.eq_ignore_ascii_case(name)))
            || crate::calcforms::sheet_control(self.model.identity_space(), &self.object.key, name).is_some()
            || self.model.get_dynamic_property(&self.object, name).is_some()
    }

    fn is_same_object(&self, other: &HostObject) -> bool {
        let Some(other) = other.payload().and_then(|payload| payload.downcast_ref::<ModelPayload>()) else {
            return false;
        };
        self.object.key.is_one_object()
            && self.object.key == other.0.object.key
            && self.model.identity_space() == other.0.model.identity_space()
    }

    fn default_value(&self, context: &mut api::TypedContext) -> Option<Result<Variant, api::TypedFault>> {
        if let Some(own) = self.here() {
            return own.default_value(context);
        }
        api::with_native_call(context, || self.default_member_value()).transpose()
    }

    fn resolve_interface(&self, interface: VbaIid) -> Result<HostObject, i32> {
        if (interface_supports_iid(self.object.interface, interface) || self.is_control(interface))
            && let Some(inner) = self.self_weak.upgrade()
        {
            if self.lease.is_some() {
                return Ok(make_view(inner, interface));
            }
            Ok(single_view(&self.model, &self.object, interface, || make_view(inner, interface)))
        } else {
            Err(438)
        }
    }

    fn invoke_early(
        &self,
        call: &EarlyMemberCall<'_>,
        arguments: &mut [Variant],
        context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        if let Some(own) = self.here() {
            return own.invoke_early(call, arguments, context);
        }
        let kind = to_invoke_kind(call.kind);
        let names = names_from_specs(call.arguments);
        self.host_call(context, || {
            self.early_member(call.member_id, kind, arguments, &names).inspect(|_| self.write_back(arguments, &names, || self.numbered(call.member_id, kind))).map_err(|fault| failed(worded(fault, Some(call)), self.object.interface, Some(call.name), kind))
        })
        .inspect_err(|fault| {
            let member = self.numbered(call.member_id, kind).map_or("a member", |member| &member.name);
            self.note_failure(member, arguments, fault);
        })
    }

    fn invoke_dynamic(
        &self,
        call: &DynamicMemberCall,
        arguments: &mut [Variant],
        context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        if let Some(own) = self.here() {
            return own.invoke_dynamic(call, arguments, context);
        }
        let kind = to_invoke_kind(call.kind);
        let names = names_from_specs(&call.arguments);
        self.host_call(context, || self.invoke_late(call.name.as_deref(), kind, arguments, &names)
            .inspect(|_| self.write_back(arguments, &names, || self.named(call.name.as_deref(), kind)))
            .map_err(|fault| failed(worded(fault, None), self.object.interface, call.name.as_deref(), kind)))
            .or_else(|fault| self.module_member(call, arguments, context).unwrap_or(Err(fault)))
            .inspect_err(|fault| self.note_failure(call.name.as_deref().unwrap_or("the default member"), arguments, fault))
    }

    fn enumerator(&self, context: &mut api::TypedContext) -> Result<HostEnumerator, i32> {
        if let Some(own) = self.here() {
            return own.enumerator(context);
        }
        // The cells of a range are made one at a time: a loop over a whole column often ends early.
        if let Some(parts) = api::with_native_call(context, || self.range_parts()).map_err(|fault| fault.publish(context))? {
            let mut parts = parts.into_iter();
            let (mut part, mut at) = (parts.next(), 0);
            return Ok(HostEnumerator::new(move |context| {
                // The loop goes as far as the range reaches now: its code may have deleted or inserted cells.
                while let Some(range) = &part
                    && api::with_native_call(context, || range.collection_count()).map_or(true, |count| at >= count)
                {
                    (part, at) = (parts.next(), 0);
                }
                let Some(range) = &part else { return Ok(None) };
                at += 1;
                let item = api::with_native_call(context, || range.collection_item(at)).map_err(|fault| fault.publish(context))?;
                Ok(Some(api::Value::Variant(item)))
            }));
        }
        let items = api::with_native_call(context, || self.enumerate_items())
            .map_err(|fault| fault.publish(context))?;
        let mut iter = items.into_iter().map(api::Value::Variant);
        Ok(HostEnumerator::new(move |_| Ok(iter.next())))
    }

    fn subscribe_event(
        &self,
        descriptor: &EventDescriptor,
        callback: EventCallback,
    ) -> Result<EventSubscription, i32> {
        let application = Some(self.object.interface) == descriptor::interface_id_by_name("Application");
        let hub = EventHub::of(&self.model, &self.object).filter(|_| {
            !application || !crate::runtime::spreadsheet::worksheet_function_call_active()
        });
        let of_a_chart = Descriptor::get().ty(self.object.interface).name == "_Chart";
        // The objects without a module of their own have a hub from the first listener on.
        let of_office = descriptor::OBJECT_EVENTS.iter().find(|(ty, _)| *ty == Descriptor::get().ty(self.object.interface).name);
        let without_module = of_a_chart || of_office.is_some() || Descriptor::get().ty(self.object.interface).name == "_QueryTable";
        let hub = hub.or_else(|| without_module.then(|| EventHub::new(&self.model, &self.object)));
        let Some(hub) = hub else {
            let err = AutoError::not_modelled(
                format!("events of {} for WithEvents variables", Descriptor::get().ty(self.object.interface).name),
                "dc-hsa5.12",
            );
            self.model.record_refusal(&err);
            crate::runtime::spreadsheet::record_refusal_message(err.description());
            crate::events::record_event_refusal(err.description());
            return Err(438);
        };
        let d = Descriptor::get();
        let iface_name = &d.ty(hub.interface).name;
        if application
            && !APPLICATION_EVENTS
                .iter()
                .any(|name| descriptor.name.eq_ignore_ascii_case(name))
        {
            let err = AutoError::not_modelled(format!("AppEvents.{}", descriptor.name), "dc-p89s2");
            crate::events::record_event_refusal(err.description());
            return Err(438);
        }
        if of_a_chart && descriptor::is_undelivered_document_event("Chart", &descriptor.name) {
            let err = AutoError::not_modelled(format!("ChartEvents.{}", descriptor.name), "dc-3zb90");
            crate::events::record_event_refusal(err.description());
            return Err(438);
        }
        let (host_type, event_interface) = match iface_name.as_str() {
            "_Chart" => ("Chart", "ChartEvents"),
            "_QueryTable" => ("QueryTable", "RefreshEvents"),
            "_Worksheet" => ("Worksheet", "DocEvents"),
            "_Workbook" => ("Workbook", "WorkbookEvents"),
            "_Application" => ("Application", "AppEvents"),
            _ => *of_office.ok_or(459)?,
        };
        let expected_events = descriptor::interface_iid_bytes(d.id(event_interface).expect("event interface in descriptor"));
        let valid = descriptor.interface == expected_events
            && descriptor::event_for_object(d, host_type, &descriptor.name).is_some_and(
                |(member, shape)| {
                    member.dispid == descriptor.dispatch_id
                        && shape.len() == descriptor.parameters.len()
                        && shape.iter().zip(&descriptor.parameters).all(|(want, got)| {
                            match (want, got) {
                                (descriptor::EventShape::Object, EventParameter::Object(_))
                                | (descriptor::EventShape::Boolean, EventParameter::Boolean)
                                | (descriptor::EventShape::Long, EventParameter::Long)
                                | (
                                    descriptor::EventShape::BooleanByRef,
                                    EventParameter::BooleanByRef,
                                ) => true,
                                _ => false,
                            }
                        })
                },
            );
        if !valid {
            return Err(13);
        }
        let id = hub.next.get();
        hub.next.set(id.checked_add(1).ok_or(7)?);
        hub.callbacks
            .borrow_mut()
            .insert(id, (descriptor.clone(), callback));
        Ok(EventSubscription::new(Subscription {
            hub: Rc::downgrade(&hub),
            _kept: without_module.then_some(hub),
            id,
        }))
    }
}
