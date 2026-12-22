//! Runtime composition over neutral code/session ownership; no spreadsheet adapter dependency.
use super::*;
use calcvba_host_api as api;
pub struct OwnedSession {
    /// Shared with the debugger, which holds the session it answers in
    /// ([`crate::debug::DebugSession::host_session`]).
    inner: std::rc::Rc<calcvba_host::OwnedSession>,
    functions: Vec<(Function, calcvba_host::Procedure)>,
    spreadsheet: Option<Arc<spreadsheet::SpreadsheetHost>>,
    bound: Vec<calcvba_host_api::BoundProcedure>,
    catalogue: Vec<calcvba_host_api::Procedure>,
    document_catalogue: Vec<calcvba_host_api::Procedure>,
    typed: Vec<Option<typed::TypedEntry>>,
    event_project: bool,
    /// Reason a document function uses the dynamic runtime. The owning entry requires a
    /// supported signature and a linked body. `None` selects the owning entry (dc-hsa5.12).
    dynamic: Vec<Option<String>>,
    /// The modules as compiled for the debugger; empty for an ordinary project.
    debug_modules: Vec<crate::debug::DebugModule>,
    /// The files and policy the project was loaded with, for a reload.
    context: crate::LoadContext,
}
impl OwnedSession {
    pub(crate) fn application_events(&self) -> Result<crate::events::EventSource, String> {
        self.spreadsheet.as_ref().ok_or("No spreadsheet application")?.application_events()
    }

    pub(crate) fn form_session(&self) -> std::rc::Weak<calcvba_host::OwnedSession> {
        std::rc::Rc::downgrade(&self.inner)
    }
    pub(crate) fn record_observation_tag(&self, tag: std::num::NonZeroU32) {
        if let Some(model) = self.spreadsheet.as_ref().and_then(|host| host.model().ok()) {
            model.record_observation_tag(tag);
        }
    }

    fn wrap(
        inner: calcvba_host::OwnedSession,
        functions: Vec<(Function, calcvba_host::Procedure)>,
        spreadsheet: Option<Arc<spreadsheet::SpreadsheetHost>>,
        event_project: bool,
        debug_modules: Vec<crate::debug::DebugModule>,
        context: crate::LoadContext,
    ) -> Result<Self, Error> {
        let bound = bind_functions(&functions, |p| inner.bind(&p.module, &p.name, p.kind))?;
        let bound: Vec<_> = bound
            .into_iter()
            .map(|bound| {
                calcvba_host_api::BoundProcedure::from_provider(bound.clone(), bound.generation())
            })
            .collect();
        let catalogue = neutral::catalogue(&inner, inner.procedures());
        let document_catalogue = neutral::catalogue(&inner, inner.document_procedures());
        let typed = typed::entries(&inner, &functions, &bound);
        let mut dynamic = vec![None; functions.len()];
        if event_project {
            for (index, ((_, procedure), bound)) in functions.iter().zip(&bound).enumerate() {
                let fixed = procedure
                    .parameters
                    .iter()
                    .take_while(|p| !p.param_array)
                    .map(|p| owning_parameter_type(&inner, &p.ty))
                    .collect::<Option<Vec<_>>>();
                let result = procedure.return_type.as_ref().and_then(|ty| match ty {
                    OxTy::Date | OxTy::Currency => Some(api::ValueType::Variant),
                    ty => owning_type(ty),
                });
                let (Some(fixed), Some(result)) = (fixed, result) else {
                    dynamic[index] =
                        Some("a signature outside the owning value carriers".to_owned());
                    continue;
                };
                let linked = inner.bind_values(
                    neutral::handle(bound).map_err(neutral::adapter_error)?,
                    &fixed,
                    result,
                );
                match linked {
                    Ok(()) => {}
                    Err(calcvba_host::Error::UnsupportedSignature(why)) => {
                        dynamic[index] = Some(why)
                    }
                    Err(error) => return Err(engine_error(error)),
                }
            }
        }
        Ok(Self {
            dynamic,
            typed,
            catalogue,
            document_catalogue,
            inner: std::rc::Rc::new(inner),
            functions,
            spreadsheet,
            bound,
            event_project,
            debug_modules,
            context,
        })
    }
    pub fn backend(&self) -> Backend {
        self.inner.backend()
    }
    /// Whether the project was compiled for the debugger and runs on VM3.
    pub fn debuggable(&self) -> bool {
        self.inner.debuggable()
    }
    pub(crate) fn debug_modules(&self) -> &[crate::debug::DebugModule] {
        &self.debug_modules
    }
    pub(crate) fn attach_debugger(
        &self,
        installer: Box<dyn calcvba_host::DebugInstaller>,
    ) -> Result<(), String> {
        self.inner
            .attach_debugger(installer)
            .map_err(|e| e.to_string())
    }
    pub(crate) fn detach_debugger(&self) -> Result<(), String> {
        self.inner.detach_debugger().map_err(|e| e.to_string())
    }
    pub(crate) fn debugger_attached(&self) -> bool {
        self.inner.debugger_attached()
    }
    pub(crate) fn debug_idle(&self) -> bool {
        self.inner.debug_idle().is_ok()
    }
    /// The host session the debugger answers in.
    pub(crate) fn host_session(&self) -> std::rc::Rc<calcvba_host::OwnedSession> {
        std::rc::Rc::clone(&self.inner)
    }
    /// Why function `index` of a document project runs on the dynamic runtime, if it does.
    pub fn dynamic(&self, index: usize) -> Option<&str> {
        self.dynamic.get(index).and_then(Option::as_deref)
    }
    pub fn call(&self, index: usize, args: &[Value], max_steps: u64) -> Result<Value, Error> {
        let call = || self.call_inner(index, args, max_steps);
        if self.spreadsheet.is_some() {
            spreadsheet::without_context(call)
        } else {
            call()
        }
    }
    pub fn call_with_context(
        &self,
        index: usize,
        args: &[Value],
        max_steps: u64,
        context: &mut dyn SpreadsheetContext,
    ) -> Result<Value, Error> {
        spreadsheet::with_context(context, || self.call_inner(index, args, max_steps))
    }
    /// Function `index` on the run of this session that is active further up this thread (a
    /// macro whose write recalculates the function, or under the debugger any call: VM3 runs
    /// both), as `Application.Run` from that run calls it: inside `context`, with the budget the
    /// run has left. `None` when no run of this session is active on this thread (an event
    /// handler on the owning typed route has none).
    pub fn call_on_active_run(
        &self,
        index: usize,
        args: &[Value],
        context: &mut dyn SpreadsheetContext,
    ) -> Option<Result<Value, Error>> {
        let no_run = std::cell::Cell::new(false);
        let result = spreadsheet::with_context(context, || {
            call_function(
                &self.functions,
                self.spreadsheet.as_deref(),
                index,
                args,
                |mut values, tail| {
                    if let Some(tail) = tail {
                        values.push(Variant::from_safearray(SafeArray::from_variants(tail)));
                    }
                    calcvba_host_api::Session::call_bound_reentrant(
                        self,
                        &self.bound[index],
                        &values,
                    )
                    .map_err(|error| {
                        no_run.set(matches!(error, calcvba_host_api::Error::Reentry));
                        neutral::adapter_error(error)
                    })
                },
            )
        });
        (!no_run.get()).then_some(result)
    }
    fn call_inner(&self, index: usize, args: &[Value], max_steps: u64) -> Result<Value, Error> {
        call_function(
            &self.functions,
            self.spreadsheet.as_deref(),
            index,
            args,
            |mut values, tail| {
                if self.event_project && self.dynamic(index).is_none() {
                    // The owning typed route checks the whole reachable call graph before any
                    // body effect. A callee it cannot link (a class created with `New`, a
                    // typed Raise, a logical Or) refuses with UnsupportedSignature before
                    // anything ran, so the function runs on the dynamic runtime instead, as
                    // a function the signature check already sent there does (dc-tey4.3).
                    match self.call_owning(
                        index,
                        &values,
                        tail.as_deref().unwrap_or_default(),
                        max_steps,
                    ) {
                        Err(Error::UnsupportedSignature(_)) => {}
                        other => return other,
                    }
                }
                // The dynamic entry takes the packed carrier. The owning API packs its
                // own tail from the individual worksheet arguments.
                if let Some(tail) = tail {
                    values.push(Variant::from_safearray(SafeArray::from_variants(tail)));
                }
                calcvba_host_api::Session::call_bound(self, &self.bound[index], &values, max_steps)
                    .map_err(neutral::adapter_error)
            },
        )
    }
    pub(crate) fn current_directory(&self) -> Option<String> {
        self.spreadsheet
            .as_ref()
            .and_then(|host| host.current_directory())
    }
    pub(crate) fn windows_path_for_host(&self, path: &std::path::Path) -> Option<String> {
        self.spreadsheet
            .as_ref()
            .and_then(|host| host.windows_path_for_host(path))
    }
}
type SplitModule = (
    calcvba_host::Module,
    Vec<(Function, calcvba_host::Procedure)>,
    Option<Arc<spreadsheet::SpreadsheetHost>>,
    bool,
    Vec<crate::debug::DebugModule>,
);
fn split_module(
    module: Module,
    model: Option<std::rc::Rc<dyn calc_object_model::ObjectModel>>,
    values_only: bool,
) -> SplitModule {
    let spreadsheet = module.spreadsheet_objects.then(|| {
        let external = model.is_some();
        let resolved: std::rc::Rc<dyn calc_object_model::ObjectModel> = model
            .unwrap_or_else(|| std::rc::Rc::new(crate::invocation_model::InvocationModel::new(values_only)));
        Arc::new(spreadsheet::SpreadsheetHost::new(
            module.detached_workbooks,
            resolved,
            external,
            &module.context,
        ))
    });
    let engine = if let Some(host) = &spreadsheet {
        module.engine.with_host(crate::policy::wrap(&module.context, host.clone()))
    } else {
        module.engine
    };
    (
        engine,
        module.functions,
        spreadsheet,
        module.event_project,
        module.debug_modules.unwrap_or_default(),
    )
}
impl Module {
    /// The dynamic JIT drops a native WithEvents binding without calling the host's subscription
    /// refusal, so such an image is declined before initialization or user code.
    fn native_events_decline(&self) -> Option<crate::JitDecline> {
        let native = self
            .engine
            .event_routes()
            .iter()
            .any(|route| route.document_class.is_none() && route.native.is_some());
        if self.event_project || !native {
            return None;
        }
        Some(crate::JitDecline {
            procedure: None,
            module: None,
            line: None,
            construct: Some("WithEvents".into()),
            reason: "dynamic native WithEvents binding requires the interpreter (dc-snz)".into(),
        })
    }

    /// Everything that keeps this project off the JIT; `None` when this build has no JIT.
    pub(crate) fn jit_declines(&self) -> Option<Vec<crate::JitDecline>> {
        let mut declines = self.engine.jit_declines().ok()?;
        declines.extend(self.native_events_decline());
        Some(declines)
    }
}
pub struct CodeCache(calcvba_host::CodeCache);
impl CodeCache {
    pub fn new(max_entries: usize, max_description_bytes: usize) -> Self {
        Self(calcvba_host::CodeCache::new(
            max_entries,
            max_description_bytes,
        ))
    }
    pub fn stats(&self) -> CacheStats {
        self.0.stats()
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn prepare(
        &mut self,
        module: Module,
        backend: Backend,
        model: Option<std::rc::Rc<dyn calc_object_model::ObjectModel>>,
        values_only: bool,
    ) -> Result<OwnedSession, Error> {
        if backend == Backend::Jit
            && let Some(decline) = module.native_events_decline()
        {
            return Err(Error::UnsupportedBackend(decline.reason));
        }
        let context = module.context.clone();
        let (module, functions, spreadsheet, event_project, debug_modules) =
            split_module(module, model, values_only);
        OwnedSession::wrap(
            self.0.prepare(module, backend).map_err(engine_error)?,
            functions,
            spreadsheet,
            event_project,
            debug_modules,
            context,
        )
    }
}

fn owning_type(ty: &OxTy) -> Option<api::ValueType> {
    use api::ValueType as T;
    Some(match ty {
        OxTy::Long => T::Long,
        OxTy::Double => T::Double,
        OxTy::Bool => T::Boolean,
        OxTy::Str => T::String,
        OxTy::Variant => T::Variant,
        _ => return None,
    })
}

fn owning_parameter_type(inner: &calcvba_host::OwnedSession, ty: &OxTy) -> Option<api::ValueType> {
    use calcvba_oxir::{ComInterface, ObjClass};

    if let OxTy::Object(ObjClass::ComIface(id) | ObjClass::Iface(id)) = ty
        && let Some(ComInterface::Com(meta)) = inner.com_interfaces().get(id.0)
        && let Some(range) = crate::descriptor::interface_id_by_name("Range")
        && meta.iid == Some(crate::descriptor::bytes_to_com_iid(crate::descriptor::interface_iid_bytes(range)))
    {
        return Some(api::ValueType::HostObject);
    }
    owning_type(ty)
}

impl OwnedSession {
    fn call_owning(
        &self,
        index: usize,
        values: &[Variant],
        tail: &[Variant],
        max_steps: u64,
    ) -> Result<Variant, Error> {
        let procedure = &self.functions[index].1;
        let values = values
            .iter()
            .zip(&procedure.parameters)
            .map(|(value, parameter)| {
                let carrier = owning_parameter_type(&self.inner, &parameter.ty)
                    .expect("document project signature was checked before preparation");
                Ok(match carrier {
                    api::ValueType::Long => api::Value::Long(value.as_i32().ok_or_else(|| {
                        Error::ValueConversion("Long event-project argument".into())
                    })?),
                    api::ValueType::Double => {
                        api::Value::Double(value.as_f64().ok_or_else(|| {
                            Error::ValueConversion("Double event-project argument".into())
                        })?)
                    }
                    api::ValueType::Boolean => {
                        api::Value::Boolean(value.as_bool().ok_or_else(|| {
                            Error::ValueConversion("Boolean event-project argument".into())
                        })?)
                    }
                    api::ValueType::String => api::Value::String(
                        value
                            .as_bstr()
                            .ok_or_else(|| {
                                Error::ValueConversion("String event-project argument".into())
                            })?
                            .into(),
                    ),
                    api::ValueType::Variant => api::Value::Variant(value.clone()),
                    api::ValueType::HostObject => value
                        .as_object_ref()
                        .map_or(api::Value::Object(None), api::Value::RuntimeObject),
                    _ => unreachable!("admitted owning value type"),
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let mut slots = values
            .iter()
            .map(|v| {
                v.borrow_slot()
                    .ok_or_else(|| Error::ValueConversion("event-project argument carrier".into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        slots.extend(tail.iter().map(api::ValueSlot::Variant));
        let handle = neutral::handle(&self.bound[index]).map_err(neutral::adapter_error)?;
        let call =
            |context: &mut api::TypedContext| self.inner.call_values(handle, &slots, context);
        let returned = if crate::events::callback_active() {
            api::with_native_callback_context(call).map_err(neutral::adapter_error)?
        } else {
            call(&mut api::TypedContext {
                remaining_blocks: max_steps,
            })
        }
        .map_err(engine_error)?;
        Ok(match returned {
            api::Value::Long(v) => Variant::from_i32(v),
            api::Value::Double(v) => Variant::from_f64(v),
            api::Value::Boolean(v) => Variant::from_bool(v),
            api::Value::String(v) => Variant::from_string(v),
            api::Value::Variant(v) => v,
            _ => {
                return Err(Error::ValueConversion(
                    "event-project result carrier".into(),
                ));
            }
        })
    }
}

pub(super) mod neutral;

mod typed;
