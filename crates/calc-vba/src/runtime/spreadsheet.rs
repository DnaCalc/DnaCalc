//! Spreadsheet host adapter over `calc_object_model::ObjectModel` (dc-piw0.5).
//!
//! Excel and Office type information comes from `crate::descriptor` (backed by
//! `crates/calc-object-model/descriptor/{excel,office}.json`), and member calls
//! route through `crate::projection` to the session's `ObjectModel` (`WorkbookAutomation`
//! in DNA Calc, or `InvocationModel` in Formula Explorer / standalone callers).
use super::outside_rules::OutsideRule;
use super::{Error, Value, from_variant, to_variant};
use crate::{descriptor, invocation_model, projection};
use calc_object_model::{AutoError, ObjectKey, ObjectModel, ObjectRef as ModelObjectRef, geometry::RangeAxis};
use calcvba_com::{
    ComCallbackPayload, ComCallbackToken, ComMemberToken, ComObjectDescriptor,
    ComSubscriptionToken, TypeLibCacheScope, TypeLibMemberMetadata, TypeLibMetadataBlob,
    TypeLibResolveRequest, TypeLibResolvedIdentity,
};
use calcvba_hal::{
    HostServices,
    adapters::builder::HostBuilder,
    error::{HalError, HalResult},
    model::{CapabilityId, HalDescriptor, HalProfileId, HostPolicy},
    traits::*,
};
use calcvba_com::route::{Decider, Route, note_decider, note_route};
use calcvba_runtime::{ObjectRef, Variant};
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// Opaque DNA-owned Range identity, never sheet coordinates from a previous call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Range {
    pub id: u64,
}
#[derive(Debug)]
pub struct RangeInfo {
    pub row: u32,
    pub column: u32,
    pub rows: u32,
    pub columns: u32,
    pub cells: u64,
    pub areas: u32,
    pub address: String,
}
impl RangeInfo {
    pub(crate) fn first_area_cells(&self) -> u64 {
        u64::from(self.rows) * u64::from(self.columns)
    }
}
#[derive(Debug, thiserror::Error)]
pub enum ContextError {
    #[error("VBA error {0}: {1}")]
    Vba(i32, String),
    #[error("{0}")]
    Refused(String),
}
impl From<String> for ContextError {
    fn from(message: String) -> Self {
        Self::Refused(message)
    }
}
impl From<&str> for ContextError {
    fn from(message: &str) -> Self {
        Self::Refused(message.into())
    }
}

/// Borrowed for a synchronous invocation only. It may read live references and invoke
/// the host's ordinary worksheet-function catalogue; neither backend implements one.
pub trait SpreadsheetContext {
    /// A reentered worksheet UDF cannot use a surrounding document event Target.
    fn event_view(&self) -> bool {
        false
    }
    /// Lend the live `UserFunctionContext` when running a worksheet UDF (`WorkbookAutomation`).
    fn with_user_context(
        &self,
        _call: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext),
    ) -> bool {
        false
    }
    /// The retained `StoredReference` backing `range` when invoked via `ContextBridge`.
    fn stored_reference(&self, _range: Range) -> Option<calc_func::StoredReference> {
        None
    }
    fn caller(&self) -> Option<Range>;
    /// The name of the sheet the person has active (`ActiveSheet.Name`), or why the host does not
    /// model one.
    fn active_sheet_name(&self) -> Result<String, ContextError> {
        Err(ContextError::Refused(
            "ActiveSheet (the host does not model the user's active sheet)".into(),
        ))
    }
    /// A range of the sheet the person has active, by A1 address (`ActiveSheet.Range("B2")`).
    fn active_range(&self, _address: &str) -> Result<Range, ContextError> {
        Err(ContextError::Refused(
            "ActiveSheet (the host does not model the user's active sheet)".into(),
        ))
    }
    /// The range the person has selected (`Selection`).
    fn selection(&self) -> Result<Range, ContextError> {
        Err(ContextError::Refused(
            "Selection (the host does not model the user's selection)".into(),
        ))
    }
    /// Record a capability refusal in the owning evaluator, independently of VBA On Error.
    fn refuse(&self, reason: &'static str) -> String {
        reason.into()
    }
    /// Record a capability refusal with its owning work-package id.
    fn refuse_by(&self, reason: &'static str, _owner: &'static str) -> String {
        self.refuse(reason)
    }
    fn metadata(&self, range: Range) -> Result<RangeInfo, ContextError>;
    fn external_address(&self, _range: Range) -> Result<String, ContextError> {
        Err(self
            .refuse("reference names without an admitted metadata view")
            .into())
    }
    fn cell(&self, range: Range, row: u32, column: u32) -> Result<Range, ContextError>;
    fn area(&self, range: Range, index: u32) -> Result<Range, ContextError>;
    fn read_range(&self, range: Range) -> Result<Value, ContextError>;
    fn read_argument_range(&self, range: Range) -> Result<Value, ContextError> {
        self.read_range(range)
    }
    fn worksheet_function(&self, name: &str, args: &[Value]) -> Result<Value, ContextError>;
    fn set_volatile(&self, value: bool) -> Result<(), ContextError>;
}

scoped_tls_hkt::scoped_thread_local!(static CONTEXT: for<'a> (
    &'a (dyn SpreadsheetContext + 'a), &'a RefCell<Option<String>>, bool
));

pub(crate) fn with_context<T>(
    context: &dyn SpreadsheetContext,
    call: impl FnOnce() -> Result<T, Error>,
) -> Result<T, Error> {
    scoped_context(context, true, call)
}

pub(crate) fn without_context<T>(call: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    struct Unavailable;
    impl SpreadsheetContext for Unavailable {
        fn caller(&self) -> Option<Range> {
            None
        }
        fn metadata(&self, _: Range) -> Result<RangeInfo, ContextError> {
            Err("spreadsheet context unavailable".into())
        }
        fn cell(&self, _: Range, _: u32, _: u32) -> Result<Range, ContextError> {
            Err("spreadsheet context unavailable".into())
        }
        fn area(&self, _: Range, _: u32) -> Result<Range, ContextError> {
            Err("spreadsheet context unavailable".into())
        }
        fn read_range(&self, _: Range) -> Result<Value, ContextError> {
            Err("spreadsheet context unavailable".into())
        }
        fn worksheet_function(&self, _: &str, _: &[Value]) -> Result<Value, ContextError> {
            Err("spreadsheet context unavailable".into())
        }
        fn set_volatile(&self, _: bool) -> Result<(), ContextError> {
            Err("spreadsheet context unavailable".into())
        }
    }
    scoped_context(&Unavailable, false, call)
}

fn scoped_context<T>(
    context: &dyn SpreadsheetContext,
    available: bool,
    call: impl FnOnce() -> Result<T, Error>,
) -> Result<T, Error> {
    let refused = RefCell::new(None);
    let result = crate::region::in_region(|| CONTEXT.set((context, &refused, available), call));
    match refused.into_inner() {
        Some(message) => Err(Error::HostRefused(message)),
        None => result,
    }
}

pub(crate) fn record_capability_refusal(reason: &'static str) {
    if CONTEXT.is_set() {
        CONTEXT.with(|(context, refused, _)| {
            refused
                .borrow_mut()
                .get_or_insert_with(|| context.refuse(reason));
        });
    }
}

pub(crate) fn record_not_modelled(owner: &'static str, description: String) {
    if CONTEXT.is_set() {
        CONTEXT.with(|(context, refused, available)| {
            let mut slot = refused.borrow_mut();
            if slot.is_none() {
                if available && !context.event_view() {
                    let reason = if description.contains(crate::NEEDS_A_WORKBOOK) {
                        crate::NEEDS_A_WORKBOOK
                    } else {
                        "an unmodelled spreadsheet object-model operation"
                    };
                    let _ = context.refuse_by(reason, owner);
                }
                *slot = Some(description);
            }
        });
    }
}

pub(crate) fn record_refusal_message(message: String) {
    if CONTEXT.is_set() {
        CONTEXT.with(|(_, refused, _)| {
            refused.borrow_mut().get_or_insert(message);
        });
    }
}

pub(crate) fn with_user_context(call: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext)) {
    if CONTEXT.is_set() {
        CONTEXT.with(|(context, _, available)| {
            if available {
                context.with_user_context(call);
            }
        });
    }
}

fn active_stored_reference(range: Range) -> Option<calc_func::StoredReference> {
    if !CONTEXT.is_set() {
        return None;
    }
    CONTEXT.with(|(context, _, available)| available.then(|| context.stored_reference(range)).flatten())
}

pub(crate) fn with_active_context<T>(
    call: impl FnOnce(&dyn SpreadsheetContext) -> Result<T, ContextError>,
) -> Result<T, AutoError> {
    if !CONTEXT.is_set() {
        return Err(AutoError::not_modelled(
            "spreadsheet call context is not available",
            "dc-piw0",
        ));
    }
    CONTEXT.with(|(context, refused, available)| {
        let outcome = if available {
            call(context)
        } else {
            Err(ContextError::Refused(
                "spreadsheet call context is not available".into(),
            ))
        };
        match outcome {
            Ok(value) => Ok(value),
            Err(ContextError::Vba(number, message)) => Err(AutoError::excel(number, message)),
            Err(ContextError::Refused(message)) => {
                refused.borrow_mut().get_or_insert_with(|| message.clone());
                Err(AutoError::not_modelled(message, "dc-piw0"))
            }
        }
    })
}

pub(crate) fn event_view_active() -> bool {
    CONTEXT.is_set() && CONTEXT.with(|(context, _, available)| available && context.event_view())
}

/// Whether the running code was called as a worksheet function (a context with a calling cell),
/// not from a document event or outside a calculation.
pub(crate) fn worksheet_function_call_active() -> bool {
    CONTEXT.is_set() && CONTEXT.with(|(context, _, available)| available && !context.event_view())
}

/// Owns the session's `ObjectModel` registration (via thread-local id so `HostServices` stays
/// `Send + Sync`) and forwards non-DNA COM references to Windows COM when enabled.
pub(crate) struct SpreadsheetHost {
    base: Arc<dyn HostServices>,
    /// What `SaveSetting` writes in a project that has no way to the person's settings: Guarded, or on a page.
    own_settings: Option<Arc<dyn HostServices>>,
    #[cfg(not(target_arch = "wasm32"))]
    native_local: Option<Arc<dyn HostServices>>,
    /// Whether `base` came from a mounted [`crate::files::FileSession`].
    has_mounted_files: bool,
    /// Thread-local handle to this session's `Rc<dyn ObjectModel>` (`projection::SESSION_MODELS`).
    model_id: u64,
    /// `true` when the caller supplied an external `ObjectModel` (`WorkbookAutomation`); `false`
    /// for the portable `InvocationModel`.
    external_model: bool,
    /// CalcVBA's host for objects outside DNA Calc: the system's COM on Windows, for every
    /// project. DNA's own objects never reach it.
    com: Option<Arc<dyn HostServices>>,
    /// Whether a program may have the portable classes CalcVBA offers where there is no system
    /// COM. Guarded refuses them, as it refuses every outside class (OBJECT_MODEL.md 8a).
    offers_portable_classes: bool,
    /// A macro's DataObject reaches the person's clipboard.
    reaches_clipboard: bool,
    /// The record of outside requests: the load's audit log when it has a policy.
    audit: calcvba_hal::AuditHandle,
    /// Native Declare is available only while loading a Windows project in Full mode.
    native_dynlink: Option<Arc<dyn HostServices>>,
    /// `Declare` off Windows without Windows compatibility.
    portable_declare: Option<super::portable_declare::PortableDeclare>,
    /// Whether the project runs Guarded and its files are not ones the person named for macros.
    refuses_files: bool,
    host_paths: Option<crate::files::HostPaths>,
    /// Saved workbook modules whose default host object cannot be created.
    detached_workbooks: Vec<String>,
    /// CLSID and ProgID to class: what `New` activates (the same table native callers use).
    classes: calc_object_model::ClassTable,
    /// Whether the project's forms run on CalcForms, whose two objects it then makes.
    calcforms: bool,
}

impl Drop for SpreadsheetHost {
    fn drop(&mut self) {
        projection::unregister_model(self.model_id);
    }
}

const MAX_VALUE_CELLS: u64 = 1_048_576;

pub(super) fn fault(code: i32, message: impl Into<String>) -> HalError {
    HalError::adapter_fault(
        HalProfileId::Null,
        CapabilityId::ComActivationDispatch,
        "spreadsheet",
        message,
    )
    .with_host_error_code(code)
}

pub(crate) const TYPED_RANGE_IID: calcvba_host_api::InterfaceId = descriptor::TYPED_RANGE_IID;

impl SpreadsheetHost {
    pub(super) fn application_events(&self) -> Result<crate::events::EventSource, String> {
        let model = self.model().map_err(|error| error.to_string())?;
        crate::events::EventSource::for_object(model.clone(), model.application())
    }

    pub(crate) fn typed_range(self: &Arc<Self>, range: Range) -> calcvba_host_api::HostObject {
        let host = self.clone();
        calcvba_host_api::HostObject::new(
            TYPED_RANGE_IID,
            vec![calcvba_host_api::HostSlot::double(move |_| {
                let value = host
                    .read(range)
                    .map_err(|error| error.host_error_code.unwrap_or(5))?;
                let variant = to_variant(&value).map_err(|_| 13)?;
                let value =
                    super::coerce_argument(variant, &calcvba_oxir::OxTy::Double).map_err(|_| 13)?;
                value.as_f64().ok_or(13)
            })],
        )
    }

    pub(crate) fn current_directory(&self) -> Option<String> {
        if !self.has_mounted_files && !cfg!(windows) {
            return None;
        }
        self.base
            .fs()
            .cur_dir_variant(Variant::from_string(""))
            .ok()
            .and_then(|value| value.as_bstr().map(|path| path.as_str().to_owned()))
    }

    /// The mounted files, or Windows' own. `None` where neither is there.
    pub(crate) fn whole_files(&self) -> Option<crate::files::WholeFiles<'_>> {
        (self.has_mounted_files || cfg!(windows)).then(|| crate::files::WholeFiles { files: self.base.fs(), refused: self.refuses_files })
    }

    pub(crate) fn has_mounted_files(&self) -> bool {
        self.has_mounted_files
    }

    pub(crate) fn windows_path_for_host(&self, path: &std::path::Path) -> Option<String> {
        if !self.has_mounted_files && !cfg!(windows) {
            return None;
        }
        self.base.fs().windows_path_for_host(path)
    }

    /// How the project names the workbook file `path` of the program around it.
    pub(crate) fn shown_path(&self, path: &str) -> Option<String> {
        self.host_paths.as_ref()?;
        self.base.fs().windows_path_for_host(std::path::Path::new(path))
    }

    /// The program's path for the workbook file that the project names `path`.
    pub(crate) fn host_path(&self, path: &str) -> Option<String> {
        self.host_paths.as_ref()?(path)
    }

    /// Whether VBA here names files as Windows does. A project without files keeps Excel's answers.
    pub(crate) fn uses_windows_paths(&self) -> bool {
        cfg!(windows) || !self.has_mounted_files || crate::files::uses_windows_paths(self.base.policy())
    }

    pub(crate) fn new(
        detached_workbooks: Vec<String>,
        model: Rc<dyn ObjectModel>,
        external_model: bool,
        context: &crate::LoadContext,
        calcforms: bool,
    ) -> Self {
        let mounted_host = context.files().map(crate::files::FileSession::host);
        // A Linux or Mac file session supplies both the path map and the Declare service.
        // Its Windows shims use the same mounted namespace and current directory as VBA.
        let native_dynlink = if (cfg!(windows) || mounted_host.is_none())
            && context.policy().is_some()
        {
            platform_services(false, true)
        } else {
            None
        };
        let has_mounted_files = mounted_host.is_some();
        let base = mounted_host.unwrap_or_else(|| {
            HostBuilder::new()
                .policy(HostPolicy {
                    allow_dynamic_link: native_dynlink.is_some(),
                    ..HostPolicy::default()
                })
                .build()
        });
        let com = platform_services(true, false);
        let offers_portable_classes =
            cfg!(not(windows)) && context.policy() != Some(crate::policy::PolicyMode::Safe);
        let outside = com.clone().or_else(|| (offers_portable_classes && has_mounted_files).then(|| base.clone()));
        let model_id = projection::register_model(model, outside);
        let declares = native_dynlink.as_ref().unwrap_or(&base);
        let portable_declare = cfg!(any(target_os = "linux", target_os = "macos"))
            .then(|| super::portable_declare::PortableDeclare::new(declares.clone()));
        let refuses_files = context.files().is_some_and(crate::files::FileSession::needs_unguarded)
            && context.policy() == Some(crate::policy::PolicyMode::Safe);
        Self {
            portable_declare,
            refuses_files,
            host_paths: context.files().and_then(crate::files::FileSession::host_paths),
            #[cfg(not(target_arch = "wasm32"))]
            native_local: (external_model && !has_mounted_files)
                .then(crate::files::native_local_host),
            detached_workbooks,
            base,
            own_settings: (cfg!(target_arch = "wasm32") || context.policy() == Some(crate::policy::PolicyMode::Safe)).then(|| {
                let policy = HostPolicy { deterministic_mode: true, ..HostPolicy::default() };
                HostBuilder::new().profile(HalProfileId::Linux).policy(policy).build()
            }),
            has_mounted_files,
            model_id,
            external_model,
            com,
            offers_portable_classes,
            reaches_clipboard: context.policy() != Some(crate::policy::PolicyMode::Safe),
            audit: context.audit().cloned().unwrap_or_default(),
            native_dynlink,
            // Empty until a portable class registers (dc-8svfs.8): `New Excel.Application` in
            // Excel starts a second instance, which this host does not model.
            classes: calc_object_model::ClassTable::new(),
            calcforms,
        }
    }

    pub(super) fn model(&self) -> HalResult<Rc<dyn ObjectModel>> {
        projection::get_model(self.model_id)
            .ok_or_else(|| fault(429, "spreadsheet object model is unavailable on this thread"))
    }

    fn settings(&self) -> &dyn ProcessEnvHal {
        if let Some(own) = &self.own_settings {
            return own.process();
        }
        // The settings store of Linux and the Mac already serves mounted VBA sessions. Use it for
        // hosted workbooks too. The enclosing PolicyHost still mediates each settings operation.
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(native) = &self.native_local {
            return native.process();
        }
        self.base.process()
    }

    /// CalcVBA's host for an object that is not DNA's. Every object of DNA's (a range, a form, a
    /// control) is a host object or a document that stands for one.
    fn foreign(&self, object: &ObjectRef) -> Option<&dyn ComHal> {
        if projection::unwrap_host_document(object).is_some() {
            return None;
        }
        match &self.com {
            Some(com) => Some(com.com()),
            None => self.offers_portable_classes.then(|| self.base.com()),
        }
    }

    fn outside(&self, object: &ObjectRef) -> HalResult<&dyn ComHal> {
        self.foreign(object).ok_or_else(|| OutsideRule::NotOurObject.refuse())
    }

    fn native_range(&self, object: &ObjectRef) -> Option<calcvba_host_api::HostObject> {
        let object = calcvba_host_api::HostObject::from_object_ref(object)?;
        (object.header().iid == TYPED_RANGE_IID).then_some(object)
    }

    fn native_value(&self, object: &calcvba_host_api::HostObject) -> HalResult<Variant> {
        // Result/default materialization admits no further VM work. This callback reads
        // through the current invocation's already-authorized DNA context.
        let mut context = calcvba_host_api::TypedContext {
            remaining_blocks: 0,
        };
        // SAFETY: from_object_ref proved this exact HostObject allocation; the retained
        // owner spans the checked slot call, and this local context has one mutable borrow.
        let value = unsafe {
            calcvba_host_api::object::invoke_double_slot(
                object.argument().as_ptr(),
                TYPED_RANGE_IID,
                0,
                None,
                &mut context,
            )
        }
        .map_err(|number| fault(number, "numeric Range callback failed"))?;
        Ok(Variant::from_f64(value.as_double()))
    }

    pub(crate) fn range_variant(&self, range: Range) -> Result<Variant, Error> {
        let model = self
            .model()
            .map_err(|e| Error::Backend(e.to_string()))?;
        let range_iface = descriptor::interface_id_by_name("Range")
            .ok_or_else(|| Error::Backend("Range missing from object-model descriptor".into()))?;
        let key = if self.external_model {
            let stored = active_stored_reference(range).ok_or_else(|| {
                Error::ValueConversion("Range requires a live stored reference".into())
            })?;
            ObjectKey::Range(stored)
        } else {
            ObjectKey::Host(invocation_model::encode_range(range, RangeAxis::Cells))
        };
        let host_obj = projection::wrap_object(
            model,
            ModelObjectRef::new(range_iface, key),
            None,
        );
        Ok(Variant::from_object_ref(host_obj.object_ref()))
    }

    fn context<T>(
        &self,
        call: impl FnOnce(&dyn SpreadsheetContext) -> Result<T, ContextError>,
    ) -> HalResult<T> {
        if !CONTEXT.is_set() {
            return Err(fault(5, "spreadsheet call context is not available"));
        }
        CONTEXT.with(|(context, refused, available)| {
            match if available {
                call(context)
            } else {
                Err("spreadsheet call context is not available".into())
            } {
                Ok(value) => Ok(value),
                Err(ContextError::Vba(number, message)) => Err(fault(number, message)),
                Err(ContextError::Refused(message)) => {
                    refused.borrow_mut().get_or_insert_with(|| message.clone());
                    Err(fault(5, message))
                }
            }
        })
    }

    fn unsupported<T>(&self, reason: &'static str) -> HalResult<T> {
        note_decider(Decider::Host);
        self.context(|context| Err(context.refuse(reason).into()))
    }

    pub(crate) fn read_argument_range(&self, range: Range) -> Result<Value, Error> {
        self.read_for(range, true)
            .map_err(|e| Error::ValueConversion(e.to_string()))
    }

    fn read(&self, range: Range) -> HalResult<Value> {
        self.read_for(range, false)
    }

    fn read_for(&self, range: Range, argument: bool) -> HalResult<Value> {
        let info = self.context(|context| context.metadata(range))?;
        let read_cells = if argument {
            info.cells
        } else {
            info.first_area_cells()
        };
        if read_cells > MAX_VALUE_CELLS {
            return self.unsupported("Range.Value2 exceeds the per-read cell limit");
        }
        self.context(|context| {
            let value = if argument {
                context.read_argument_range(range)
            } else {
                context.read_range(range)
            }?;
            let shape_ok = match &value {
                Value::Array { rows, columns, .. } => {
                    *rows == info.rows
                        && *columns == info.columns
                        && (info.rows != 1 || info.columns != 1)
                }
                Value::Range(_) | Value::Missing => false,
                _ => info.rows == 1 && info.columns == 1,
            };
            if !shape_ok {
                return Err(ContextError::Refused(
                    "host supplied an invalid Range.Value2 shape".into(),
                ));
            }
            Ok(value)
        })
    }

    pub(crate) fn result(&self, value: &Variant) -> Result<Value, Error> {
        if let Some(native) = value
            .as_object_ref()
            .and_then(|object| self.native_range(&object))
        {
            return self
                .native_value(&native)
                .map_err(|error| Error::Backend(error.to_string()))
                .and_then(|value| from_variant(&value, false));
        }
        if let Some(inner) = value
            .as_object_ref()
            .and_then(|object| projection::unwrap_model_object(&object))
            && let Some(materialized) = inner
                .materialize_udf_range()
                .map_err(|err| Error::ValueConversion(err.description))?
        {
            // Excel materializes an object-valued UDF result through its Range value.
            return from_variant(&materialized, false);
        }
        from_variant(value, false)
    }
}

impl HostServices for SpreadsheetHost {
    fn is_host_class(&self, target: &str) -> bool {
        target.eq_ignore_ascii_case(descriptor::GLOBAL_GUID_TEXT)
            || crate::data_object::is_class(target)
            || self.calcforms && crate::calcforms::is_own_class(target)
    }
    fn permits_com_activation(&self) -> bool {
        self.com.is_some()
    }
    /// CalcVBA's portable classes, made by the host that serves the project's files: they see the
    /// same mounts and current directory as `Open` and `Dir`.
    fn create_offered_object(&self, prog_id: &str) -> HalResult<Option<Variant>> {
        if crate::data_object::is_class(prog_id) {
            let made = crate::data_object::create(self.reaches_clipboard);
            Ok(Some(Variant::from_object_ref(made.object_ref())))
        } else if self.offers_portable_classes {
            self.base.create_offered_object(prog_id)
        } else {
            Ok(None)
        }
    }
    /// Outside objects take one route, the general one, which has every fallback Excel has.
    fn typed_route_takes_outside_objects(&self) -> bool {
        false
    }
    fn audit_log(&self) -> Option<&calcvba_hal::AuditHandle> {
        Some(&self.audit)
    }
    fn profile(&self) -> HalProfileId {
        HalProfileId::Null
    }
    fn descriptor(&self) -> HalDescriptor {
        let mut descriptor = self.base.descriptor();
        for capability in &mut descriptor.capabilities {
            match capability.id {
                CapabilityId::ComActivationDispatch | CapabilityId::EventPump => capability.supported = true,
                CapabilityId::DynamicLinking if self.native_dynlink.is_some() => {
                    capability.supported = true;
                }
                _ => {}
            }
        }
        descriptor
    }
    fn policy(&self) -> &HostPolicy {
        self.base.policy()
    }
    fn console(&self) -> &dyn ConsoleHal {
        self.base.console()
    }
    fn ui(&self) -> &dyn UiInteractionHal {
        self
    }
    fn events(&self) -> &dyn EventPumpHal {
        self
    }
    fn fs(&self) -> &dyn FileSystemHal {
        self.base.fs()
    }
    fn process(&self) -> &dyn ProcessEnvHal {
        self
    }
    fn com(&self) -> &dyn ComHal {
        self
    }
    fn time_locale(&self) -> &dyn TimeLocaleHal {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(clock) = crate::files::LocalClock::get() {
            return clock;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(native) = &self.native_local {
            return native.time_locale();
        }
        #[cfg(target_arch = "wasm32")]
        if self.external_model
            && !self.has_mounted_files
            && let Some(clock) = crate::files::LocalClock::get()
        {
            return clock;
        }
        self.base.time_locale()
    }
    fn dynlink(&self) -> &dyn DynamicLinkHal {
        if let Some(portable) = &self.portable_declare {
            return portable;
        }
        self.native_dynlink
            .as_deref()
            .unwrap_or(self.base.as_ref())
            .dynlink()
    }
    fn diag(&self) -> &dyn DiagnosticsHal {
        self.base.diag()
    }
}

impl ProcessEnvHal for SpreadsheetHost {
    fn command_variant(&self) -> HalResult<Variant> {
        self.base.process().command_variant()
    }

    fn get_setting_variant(&self, app: Variant, section: Variant, key: Variant, default: Variant) -> HalResult<Variant> {
        self.settings().get_setting_variant(app, section, key, default)
    }

    fn get_all_settings_variant(&self, app: Variant, section: Variant) -> HalResult<Variant> {
        self.settings().get_all_settings_variant(app, section)
    }

    fn save_setting_variant(&self, app: Variant, section: Variant, key: Variant, value: Variant) -> HalResult<Variant> {
        self.settings().save_setting_variant(app, section, key, value)
    }

    fn delete_setting_variant(&self, app: Variant, section: Variant, key: Variant) -> HalResult<Variant> {
        self.settings().delete_setting_variant(app, section, key)
    }

    fn shell_variant(&self, command: Variant, window_style: Variant) -> HalResult<Variant> {
        self.base.process().shell_variant(command, window_style)
    }

    fn environ_variant(&self, key: Variant) -> HalResult<Variant> {
        self.base.process().environ_variant(key)
    }

    fn dir_variant(&self, path: Variant, attributes: Variant) -> HalResult<Variant> {
        self.base.process().dir_variant(path, attributes)
    }
}

impl UiInteractionHal for SpreadsheetHost {
    fn msg_box(&self, call: calcvba_hal::MsgBoxCall) -> HalResult<Variant> {
        match crate::dialog::msg_box(&call) {
            Ok(Some(answer)) => Ok(answer),
            Ok(None) => self.base.ui().msg_box(call),
            Err(reason) => Err(HalError::adapter_fault(
                self.profile(),
                CapabilityId::UiInteraction,
                "msg_box",
                reason,
            )),
        }
    }

    fn input_box(&self, call: calcvba_hal::InputBoxCall) -> HalResult<Variant> {
        match crate::dialog::input_box(&call) {
            Ok(Some(answer)) => Ok(answer),
            Ok(None) => self.base.ui().input_box(call),
            Err(reason) => Err(HalError::adapter_fault(
                self.profile(),
                CapabilityId::UiInteraction,
                "input_box",
                reason,
            )),
        }
    }

    fn send_keys_variant(&self, keys: Variant, wait: Variant) -> HalResult<Variant> {
        // DNA Calc's own window presses them, as for `Application.SendKeys`. The system would give them to
        // whichever program is in front.
        projection::send_keys(self.model()?.as_ref(), &keys, &wait).map_err(|error| fault(error.number, error.description))?;
        Ok(Variant::empty())
    }

    fn app_activate_variant(&self, title: Variant, wait: Variant) -> HalResult<Variant> {
        self.base.ui().app_activate_variant(title, wait)
    }
}

/// Supply the platform facilities. The enclosing PolicyHost authorizes each Declare call.
fn platform_services(allow_com: bool, allow_dynamic_link: bool) -> Option<Arc<dyn HostServices>> {
    if !(cfg!(windows) || (cfg!(any(target_os = "linux", target_os = "macos")) && allow_dynamic_link)) {
        return None;
    }
    let policy = HostPolicy {
        allow_interaction: false,
        allow_process_spawn: false,
        allow_filesystem_mutation: false,
        allow_dynamic_link,
        allow_com_activation: allow_com,
        deterministic_mode: false,
        com_invocation_strategy: calcvba_hal::model::ComInvocationStrategy::PreferVtable,
        ..HostPolicy::default()
    };
    Some(
        HostBuilder::new()
            .profile(calcvba_hal::model::native_host_profile())
            .policy(policy)
            .build(),
    )
}

/// `DoEvents` hands control to the modeless forms waiting for activation and returns 0.
impl EventPumpHal for SpreadsheetHost {
    fn do_events_variant(&self) -> HalResult<Variant> {
        crate::calcforms::settle(false).map_err(|error| fault(error.number, error.description))?;
        Ok(Variant::from_i32(0))
    }
}

/// Gives back a reference to a COM object.
///
/// # Safety
/// `dispatch` is null or an object of which the caller owns one reference.
unsafe fn let_go(dispatch: *mut core::ffi::c_void) {
    if !dispatch.is_null() {
        // The third method of every COM object is `Release`.
        let release = unsafe { *(*dispatch.cast::<*const *const core::ffi::c_void>()).add(2) };
        let release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 = unsafe { std::mem::transmute(release) };
        unsafe { release(dispatch) };
    }
}

impl ComHal for SpreadsheetHost {
    fn document_object_variant(&self, module: &str) -> HalResult<Option<Variant>> {
        if self
            .detached_workbooks
            .iter()
            .any(|name| calc_func::value::workbook_names_equal(name, module))
        {
            return Err(fault(429, "ActiveX component can't create object"));
        }
        Ok(None)
    }

    fn get_object_variant(&self, pathname: Variant, class: Variant) -> HalResult<Variant> {
        match &self.com {
            Some(com) => com.com().get_object_variant(pathname, class),
            // No running instance and no file a class could open: Excel's errors for those.
            None if pathname.as_bstr().is_some_and(|path| !path.is_empty()) => Err(OutsideRule::NoFileObject.refuse()),
            None => Err(OutsideRule::NoRunningObject.refuse()),
        }
    }
    unsafe fn bind_native_dispatch_object_variant(
        &self,
        prog_id: &str,
        dispatch: *mut core::ffi::c_void,
    ) -> HalResult<Variant> {
        match &self.com {
            // SAFETY: the caller's retained-pointer contract is forwarded unchanged.
            Some(com) => unsafe {
                com.com()
                    .bind_native_dispatch_object_variant(prog_id, dispatch)
            },
            None => {
                // SAFETY: the reference is the caller's to give, and nobody takes it.
                unsafe { let_go(dispatch) };
                Err(OutsideRule::NoNativeObject.refuse())
            }
        }
    }
    fn retain_native_dispatch_object(
        &self,
        object: ObjectRef,
    ) -> HalResult<*mut core::ffi::c_void> {
        match self.foreign(&object) {
            Some(com) => com.retain_native_dispatch_object(object),
            None => Err(OutsideRule::NoNativeDispatch.refuse()),
        }
    }
    unsafe fn bind_native_dispatch_value(
        &self,
        type_hint: &str,
        dispatch: *mut core::ffi::c_void,
    ) -> HalResult<Variant> {
        match &self.com {
            // SAFETY: the caller's retained-pointer contract is forwarded unchanged.
            Some(com) => unsafe { com.com().bind_native_dispatch_value(type_hint, dispatch) },
            None => {
                // SAFETY: the reference is the caller's to give, and nobody takes it.
                unsafe { let_go(dispatch) };
                Err(OutsideRule::NoNativeObject.refuse())
            }
        }
    }
    fn release_object_variant(&self, object: ObjectRef) -> HalResult<Variant> {
        match self.foreign(&object) {
            Some(com) => com.release_object_variant(object),
            None => Ok(Variant::empty()),
        }
    }
    fn unsubscribe_event_variant(&self, subscription: ComSubscriptionToken) -> HalResult<Variant> {
        match &self.com {
            Some(com) => com.com().unsubscribe_event_variant(subscription),
            None => Err(OutsideRule::NoOutsideEvents.refuse()),
        }
    }
    fn event_callback_variant(
        &self,
        callback: ComCallbackToken,
        index: usize,
    ) -> HalResult<Variant> {
        match &self.com {
            Some(com) => com.com().event_callback_variant(callback, index),
            None => Err(OutsideRule::NoOutsideEvents.refuse()),
        }
    }
    fn release_event_callback_variant(&self, callback: ComCallbackToken) -> HalResult<Variant> {
        match &self.com {
            Some(com) => com.com().release_event_callback_variant(callback),
            None => Err(OutsideRule::NoOutsideEvents.refuse()),
        }
    }
    fn com_dispatch_transport_counts(&self) -> (u64, u64) {
        self.com
            .as_ref()
            .map_or((0, 0), |com| com.com().com_dispatch_transport_counts())
    }
    fn prepare_dynamic_object(&self, object: ObjectRef) -> HalResult<calcvba_host_api::HostObject> {
        projection::unwrap_host_document(&object).ok_or_else(|| OutsideRule::NotATypedReceiver.refuse())
    }

    fn app_object_variant(&self, name: Variant) -> HalResult<Variant> {
        if name
            .as_bstr()
            .is_some_and(|s| s.as_str().eq_ignore_ascii_case(descriptor::GLOBAL_GUID_TEXT))
        {
            let model = self.model()?;
            let app = model.application();
            let host_obj = projection::wrap_object(model, app, None);
            return Ok(Variant::from_object_ref(host_obj.object_ref()));
        }
        // Another library's application object (DAO's DBEngine behind an unqualified
        // OpenDatabase): CalcVBA names it by CLSID and its COM host keeps one instance per
        // session, creating it when the class is creatable and activation is allowed.
        // CreateObject would read the CLSID as a ProgID and raise 429 (dc-x5o1d).
        if let Some(com) = self.com.as_ref() {
            return com.com().app_object_variant(name);
        }
        self.create_object_variant(name)
    }

    fn create_object_variant(&self, name: Variant) -> HalResult<Variant> {
        if name.as_bstr().is_some_and(|text| crate::data_object::is_class(&text.as_str())) {
            return Ok(Variant::from_object_ref(crate::data_object::create(self.reaches_clipboard).object_ref()));
        }
        if self.calcforms
            && let Some(made) = name
                .as_bstr()
                .and_then(|text| crate::calcforms::create(&text.as_str()))
        {
            return Ok(Variant::from_object_ref(made.object_ref()));
        }
        // The portable class table (PORTABLE_EXECUTION 5.1) serves `New Lib.Class` and
        // `CreateObject` on every host.
        if let Some(entry) = name
            .as_bstr()
            .and_then(|text| self.classes.resolve(&text.as_str()))
        {
            note_route(Route::HostObject);
            let model = self.model()?;
            let made = entry
                .create(model.as_ref())
                .map_err(|e| fault(429, format!("ActiveX component can't create object: {e:?}")))?;
            let host_obj = projection::wrap_object(model, made, None);
            return Ok(Variant::from_object_ref(host_obj.object_ref()));
        }
        match &self.com {
            Some(com) => com.com().create_object_variant(name),
            // Excel's error for a class the machine does not have. A types-only library
            // (PORTABLE_EXECUTION.md 5.2, dc-9brxh) compiles and has no classes to make.
            None => Err(OutsideRule::NoSuchClass.refuse()),
        }
    }
    // DNA's own objects answer for themselves (`HostObjectServices`, OBJECT_MODEL.md 8); what
    // comes here is about an outside object and goes to CalcVBA's own route for it (8a).
    fn invoke_object(
        &self,
        object: &ObjectRef,
        member: calcvba_com::call::ComMember<'_>,
        kind: calcvba_com::call::ComCallKind,
        args: &[calcvba_com::call::ComArg<'_>],
    ) -> HalResult<Variant> {
        self.outside(object)?.invoke_object(object, member, kind, args)
    }
    fn invoke_early_bound_object(
        &self,
        object: &ObjectRef,
        member: &TypeLibMemberMetadata,
        args: &[calcvba_com::call::ComArg<'_>],
    ) -> HalResult<Variant> {
        self.outside(object)?.invoke_early_bound_object(object, member, args)
    }
    fn object_enumerator(
        &self,
        object: &ObjectRef,
    ) -> HalResult<Box<dyn calcvba_com::call::ComEnumerator>> {
        self.outside(object)?.object_enumerator(object)
    }
    fn describe_object(&self, object: ObjectRef) -> HalResult<Option<ComObjectDescriptor>> {
        self.outside(&object)?.describe_object(object)
    }
    fn object_default_value(&self, object: ObjectRef) -> HalResult<Option<Variant>> {
        if let Some(com) = self.foreign(&object) {
            return com.object_default_value(object);
        }
        self.native_range(&object).map(|native| self.native_value(&native)).transpose()
    }
    fn object_type_name(&self, object: ObjectRef) -> HalResult<Option<String>> {
        if self.native_range(&object).is_some() {
            return Ok(Some("Range".into()));
        }
        self.outside(&object)?.object_type_name(object)
    }
    fn advise_events(
        &self,
        source: &ObjectRef,
        interface: &str,
        key: u64,
    ) -> HalResult<Box<dyn calcvba_com::call::ComEventConnection>> {
        self.outside(source)?.advise_events(source, interface, key)
    }

    fn subscribe_event(
        &self,
        object: ObjectRef,
        event: ComMemberToken,
    ) -> HalResult<ComSubscriptionToken> {
        self.outside(&object)?.subscribe_event(object, event)
    }
    fn poll_event_callback(&self) -> HalResult<Option<ComCallbackPayload>> {
        match &self.com {
            Some(com) => com.com().poll_event_callback(),
            None => Ok(None),
        }
    }
    fn event_callback_subscription(
        &self,
        callback: ComCallbackToken,
    ) -> HalResult<ComSubscriptionToken> {
        match &self.com {
            Some(com) => com.com().event_callback_subscription(callback),
            None => Err(OutsideRule::NoOutsideEvents.refuse()),
        }
    }
    fn event_callback_arity(&self, callback: ComCallbackToken) -> HalResult<usize> {
        match &self.com {
            Some(com) => com.com().event_callback_arity(callback),
            None => Err(OutsideRule::NoOutsideEvents.refuse()),
        }
    }
    fn resolve_typelib_reference(
        &self,
        request: &TypeLibResolveRequest,
    ) -> HalResult<TypeLibResolvedIdentity> {
        match &self.com {
            Some(com) => com.com().resolve_typelib_reference(request),
            None => Err(OutsideRule::NoTypeLibrary.refuse()),
        }
    }
    fn load_typelib_metadata(
        &self,
        identity: &TypeLibResolvedIdentity,
    ) -> HalResult<TypeLibMetadataBlob> {
        match &self.com {
            Some(com) => com.com().load_typelib_metadata(identity),
            None => Err(OutsideRule::NoTypeLibrary.refuse()),
        }
    }
    fn invalidate_typelib_cache(
        &self,
        scope: TypeLibCacheScope,
        reference_name: Option<&str>,
    ) -> HalResult<Variant> {
        match &self.com {
            Some(com) => com.com().invalidate_typelib_cache(scope, reference_name),
            None => Ok(Variant::empty()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptor::DescriptorTypeLibResolver;
    use calcvba_com::TypeLibMemberInvokeKind;
    use calcvba_symbol::TypeLibResolver;

    fn early(
        object: &ObjectRef,
        member: &TypeLibMemberMetadata,
        args: &[Variant],
    ) -> Result<Variant, calcvba_host_api::TypedFault> {
        use calcvba_host_api::object::{DynamicMemberKind, EarlyMemberCall};
        let object = projection::unwrap_host_document(object).unwrap();
        let call = EarlyMemberCall {
            interface: object.header().iid,
            member_id: member.token,
            vtable_slot: member.vtable_slot,
            name: &member.name,
            kind: match member.invoke_kind {
                TypeLibMemberInvokeKind::PropertyPut => DynamicMemberKind::Let,
                _ => DynamicMemberKind::Get,
            },
            arguments: &[],
        };
        let mut context = calcvba_host_api::TypedContext { remaining_blocks: 1_000 };
        object.invoke_early(&call, &mut args.to_vec(), &mut context)
    }

    fn type_name(host: &SpreadsheetHost, object: &ObjectRef) -> Option<String> {
        calcvba_hal::host_objects::type_name(host, object).unwrap()
    }

    fn test_host() -> SpreadsheetHost {
        SpreadsheetHost::new(
            Vec::new(),
            Rc::new(invocation_model::InvocationModel::new(false)),
            false,
            &Default::default(),
            false,
        )
    }

    /// `New Lib.Class` and `CreateObject` resolve through the portable class table; a class nobody
    /// has is Excel's error 429, which `On Error` catches.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_class_table_class_activates_and_an_unknown_one_is_error_429() {
        let mut host = test_host();
        let clsid = calc_object_model::Guid::parse("{11111111-2222-3333-4444-555555555555}").unwrap();
        host.classes.register(
            clsid,
            &["Lib.App"],
            Rc::new(|model: &dyn ObjectModel| Ok(model.application())),
        );
        let name = || Variant::from_string("Lib.App");
        let made = host.create_object_variant(name()).unwrap().as_object_ref().unwrap();
        assert_eq!(type_name(&host, &made).as_deref(), Some("Application"));
        let unknown = host.create_object_variant(Variant::from_string("No.Such")).unwrap_err();
        assert_eq!(unknown.host_error_code, Some(429));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn descriptor_projection_uses_real_dispids_and_refuses_unknown_dispid() {
        let host = test_host();
        struct Fixture;
        impl SpreadsheetContext for Fixture {
            fn caller(&self) -> Option<Range> {
                None
            }
            fn selection(&self) -> Result<Range, ContextError> {
                Ok(Range { id: 1 })
            }
            fn metadata(&self, _: Range) -> Result<RangeInfo, ContextError> {
                Ok(RangeInfo {
                    row: 1,
                    column: 1,
                    rows: 2,
                    columns: 3,
                    cells: 6,
                    areas: 1,
                    address: "$A$1:$C$2".into(),
                })
            }
            fn cell(&self, _: Range, _: u32, _: u32) -> Result<Range, ContextError> {
                unreachable!()
            }
            fn area(&self, _: Range, _: u32) -> Result<Range, ContextError> {
                unreachable!()
            }
            fn read_range(&self, _: Range) -> Result<Value, ContextError> {
                unreachable!()
            }
            fn worksheet_function(&self, _: &str, _: &[Value]) -> Result<Value, ContextError> {
                unreachable!()
            }
            fn set_volatile(&self, _: bool) -> Result<(), ContextError> {
                unreachable!()
            }
        }
        let value = host.range_variant(Range { id: 0 }).unwrap();
        let object = value.as_object_ref().unwrap();
        let resolver = DescriptorTypeLibResolver {
            has_workbook: true,
            events: crate::events::DocumentEvents::All,
        };
        let metadata = resolver
            .resolve(&TypeLibResolveRequest {
                reference_name: "Excel".into(),
                requested_coclass: Some("Range".into()),
                importlib_hint: None,
                libid_hint: None,
                major_version_hint: None,
                minor_version_hint: None,
                lcid_hint: None,
            })
            .unwrap();
        // Real Excel Range.Count DISPID is 118 from excel.json.
        let mut count_member = metadata
            .members
            .iter()
            .find(|m| m.name == "Count" && m.invoke_kind == TypeLibMemberInvokeKind::PropertyGet)
            .cloned()
            .unwrap();
        assert_eq!(count_member.token, 118);
        count_member.name = "not-a-host-member".into();
        let result = with_context(&Fixture, || {
            early(&object, &count_member, &[]).map_err(|e| Error::Backend(e.description))
        })
        .unwrap();
        assert_eq!(result, Variant::from_i32(6));
        count_member.name = "Count".into();
        count_member.token = 999_999;
        assert_eq!(
            early(&object, &count_member, &[]).unwrap_err().number,
            438,
            "a recognizable name cannot recover an unknown descriptor DISPID"
        );
        // Excel.Global appobject returns Application, whose Selection returns a Range with
        // real Range IID and TypeName "Range".
        with_context(&Fixture, || {
            let app = host
                .app_object_variant(Variant::from_string(descriptor::GLOBAL_GUID_TEXT))
                .unwrap()
                .as_object_ref()
                .unwrap();
            assert_eq!(
                type_name(&host, &app).as_deref(),
                Some("Application")
            );
            let app_meta = resolver
                .resolve(&TypeLibResolveRequest {
                    reference_name: "Excel".into(),
                    requested_coclass: Some("Application".into()),
                    importlib_hint: None,
                    libid_hint: None,
                    major_version_hint: None,
                    minor_version_hint: None,
                    lcid_hint: None,
                })
                .unwrap();
            let sel_member = app_meta
                .members
                .iter()
                .find(|m| m.name == "Selection")
                .unwrap();
            let sel = early(&app, sel_member, &[]).unwrap().as_object_ref().unwrap();
            let native = host.prepare_dynamic_object(sel.clone()).unwrap();
            let again = host.prepare_dynamic_object(sel).unwrap();
            assert!(native.same_identity(&again));
            assert_eq!(
                type_name(&host, &native.object_ref()).as_deref(),
                Some("Range")
            );
            let addr_member = metadata
                .members
                .iter()
                .find(|m| m.name == "Address")
                .unwrap();
            let result = early(&native.object_ref(), addr_member, &[]).unwrap();
            assert_eq!(result, Variant::from_string("$A$1:$C$2"));
            Ok(())
        })
        .unwrap();
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cell_write_is_error_1004_in_udf_and_refusal_outside_udf() {
        struct Bare {
            event: bool,
        }
        impl SpreadsheetContext for Bare {
            fn event_view(&self) -> bool {
                self.event
            }
            fn caller(&self) -> Option<Range> {
                None
            }
            fn metadata(&self, _: Range) -> Result<RangeInfo, ContextError> {
                unreachable!()
            }
            fn cell(&self, _: Range, _: u32, _: u32) -> Result<Range, ContextError> {
                unreachable!()
            }
            fn area(&self, _: Range, _: u32) -> Result<Range, ContextError> {
                unreachable!()
            }
            fn read_range(&self, _: Range) -> Result<Value, ContextError> {
                unreachable!()
            }
            fn worksheet_function(&self, _: &str, _: &[Value]) -> Result<Value, ContextError> {
                unreachable!()
            }
            fn set_volatile(&self, _: bool) -> Result<(), ContextError> {
                unreachable!()
            }
        }
        let host = test_host();
        let range = host.range_variant(Range { id: 0 }).unwrap().as_object_ref().unwrap();
        let resolver = DescriptorTypeLibResolver {
            has_workbook: true,
            events: crate::events::DocumentEvents::All,
        };
        let put_v2 = resolver
            .resolve(&TypeLibResolveRequest {
                reference_name: "Excel".into(),
                requested_coclass: Some("Range".into()),
                importlib_hint: None,
                libid_hint: None,
                major_version_hint: None,
                minor_version_hint: None,
                lcid_hint: None,
            })
            .unwrap()
            .members
            .into_iter()
            .find(|m| m.name == "Value2" && m.invoke_kind == TypeLibMemberInvokeKind::PropertyPut)
            .unwrap();
        let arg = [Variant::from_i32(7)];
        let udf_err = with_context(&Bare { event: false }, || {
            assert_eq!(early(&range, &put_v2, &arg).unwrap_err().number, 1004);
            Ok(())
        });
        assert!(udf_err.is_ok(), "UDF write raises trappable 1004, not a host refusal");

        let event_err = with_context(&Bare { event: true }, || {
            let _ = early(&range, &put_v2, &arg);
            Ok(())
        })
        .unwrap_err();
        assert!(
            matches!(event_err, Error::HostRefused(ref why) if why.contains("read-only")),
            "unexpected: {event_err:?}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn office_descriptor_resolves_textframe2_and_cross_library_shape_return() {
        let resolver = DescriptorTypeLibResolver {
            has_workbook: true,
            events: crate::events::DocumentEvents::All,
        };
        let shape_meta = resolver
            .resolve(&TypeLibResolveRequest {
                reference_name: "Excel".into(),
                requested_coclass: Some("Shape".into()),
                importlib_hint: None,
                libid_hint: None,
                major_version_hint: None,
                minor_version_hint: None,
                lcid_hint: None,
            })
            .unwrap();
        let tf2 = shape_meta
            .members
            .iter()
            .find(|m| m.name == "TextFrame2")
            .expect("Shape.TextFrame2 in descriptor");
        assert!(matches!(
            tf2.return_wire_type,
            Some(calcvba_com::TypeLibWireType::InterfacePointer { ref name })
                if name.eq_ignore_ascii_case("Office.TextFrame2")
        ));
        let office_tf2 = resolver
            .resolve(&TypeLibResolveRequest {
                reference_name: "Office".into(),
                requested_coclass: Some("TextFrame2".into()),
                importlib_hint: None,
                libid_hint: None,
                major_version_hint: None,
                minor_version_hint: None,
                lcid_hint: None,
            })
            .unwrap();
        assert!(
            office_tf2.members.iter().any(|m| m.name == "TextRange"),
            "Office.TextFrame2 must expose TextRange from office.json"
        );
    }
}
