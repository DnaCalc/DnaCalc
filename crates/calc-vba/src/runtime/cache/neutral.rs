//! DNA runtime composition. Procedure metadata projection follows OxVba 325257ea
//! crates/oxvba-embed/src/provider.rs; runtime code and session checks stay there.
use super::*;
use calcvba_host_api as api;
use calcvba_com::ComInterfaceIid;
pub(super) fn handle(
    handle: &api::BoundProcedure,
) -> Result<&calcvba_host::BoundProcedure, api::Error> {
    let bound = handle
        .provider_payload::<calcvba_host::BoundProcedure>()
        .ok_or(api::Error::StaleHandle)?;
    if bound.generation() != handle.generation() {
        return Err(api::Error::StaleHandle);
    }
    Ok(bound)
}
fn error(value: calcvba_host::Error) -> api::Error {
    match value {
        calcvba_host::Error::Compile(s) => api::Error::Compile(s),
        calcvba_host::Error::StaleHandle => api::Error::StaleHandle,
        calcvba_host::Error::ArgumentMismatch => api::Error::ArgumentMismatch,
        calcvba_host::Error::Ended => api::Error::Ended,
        calcvba_host::Error::BudgetExceeded => api::Error::BudgetExceeded,
        calcvba_host::Error::Reentry => api::Error::Reentry,
        calcvba_host::Error::UnsupportedSignature(s) => api::Error::UnsupportedSignature(s),
        calcvba_host::Error::UnsupportedBackend(s) => api::Error::UnsupportedBackend(s),
        calcvba_host::Error::BackendUnavailable => api::Error::BackendUnavailable,
        calcvba_host::Error::Runtime {
            number,
            description,
            vba_source,
        } => api::Error::Runtime {
            number,
            description,
            vba_source,
        },
        other => api::Error::Backend(other.to_string()),
    }
}
pub(crate) fn adapter_error(value: api::Error) -> Error {
    match value {
        api::Error::UnsupportedSignature(reason) => Error::UnsupportedSignature(reason),
        api::Error::UnsupportedBackend(reason) => Error::UnsupportedBackend(reason),
        api::Error::BackendUnavailable => Error::BackendUnavailable,
        api::Error::BudgetExceeded => Error::BudgetExceeded,
        api::Error::Runtime {
            number,
            description,
            vba_source,
        } => Error::Runtime {
            number,
            description,
            vba_source,
        },
        other => Error::Backend(other.to_string()),
    }
}
impl api::Session for OwnedSession {
    fn attach_document(&self, module: &str, source: &api::HostObject) -> Result<(), api::Error> {
        self.inner.attach_document(module, source).map_err(error)
    }
    fn procedures(&self) -> &[api::Procedure] {
        &self.catalogue
    }
    fn document_procedures(&self) -> &[api::Procedure] {
        &self.document_catalogue
    }
    fn bind(
        &self,
        module: &str,
        name: &str,
        kind: api::ProcedureKind,
    ) -> Result<api::BoundProcedure, api::Error> {
        let kind = match kind {
            api::ProcedureKind::Sub => calcvba_host::ProcedureKind::Sub,
            api::ProcedureKind::Function => calcvba_host::ProcedureKind::Function,
            api::ProcedureKind::PropertyGet => calcvba_host::ProcedureKind::PropertyGet,
            api::ProcedureKind::PropertyLet => calcvba_host::ProcedureKind::PropertyLet,
            api::ProcedureKind::PropertySet => calcvba_host::ProcedureKind::PropertySet,
        };
        let bound = self.inner.bind(module, name, kind).map_err(error)?;
        Ok(api::BoundProcedure::from_provider(
            bound.clone(),
            bound.generation(),
        ))
    }
    fn bind_private(
        &self,
        module: &str,
        name: &str,
        kind: api::ProcedureKind,
    ) -> Result<api::BoundProcedure, api::Error> {
        let kind = match kind {
            api::ProcedureKind::Sub => calcvba_host::ProcedureKind::Sub,
            _ => calcvba_host::ProcedureKind::Function,
        };
        let mut found = self.inner.procedures().chain(self.inner.document_procedures()).filter(|procedure| {
            procedure.visibility == calcvba_host::Visibility::Private
                && procedure.kind == kind
                && procedure.module.eq_ignore_ascii_case(module)
                && procedure.name.eq_ignore_ascii_case(name)
        });
        let (Some(procedure), None) = (found.next(), found.next()) else {
            return Err(api::Error::UnknownProcedure(format!("{module}.{name}")));
        };
        let bound = self.inner.bind_procedure(procedure).map_err(error)?;
        let generation = bound.generation();
        Ok(api::BoundProcedure::from_provider(bound, generation))
    }
    fn call_bound(
        &self,
        bound: &api::BoundProcedure,
        args: &[api::Variant],
        max_steps: u64,
    ) -> Result<api::Variant, api::Error> {
        self.inner
            .call_bound(handle(bound)?, args, max_steps)
            .map_err(error)
    }
    fn call_bound_waiting(
        &self,
        bound: &api::BoundProcedure,
        args: &[api::Variant],
        max_steps: u64,
    ) -> Result<api::CallProgress, api::Error> {
        self.inner
            .call_bound_waiting(handle(bound)?, args, max_steps)
            .map_err(error)
    }
    fn resume_waiting(&self) -> Result<api::CallProgress, api::Error> {
        self.inner.resume_waiting().map_err(error)
    }
    fn cancel_waiting(&self) {
        self.inner.cancel_waiting();
    }
    fn call_bound_reentrant(
        &self,
        bound: &api::BoundProcedure,
        args: &[api::Variant],
    ) -> Result<api::Variant, api::Error> {
        self.inner
            .call_bound_reentrant(handle(bound)?, args)
            .map_err(error)
    }
    fn type_bound_values(
        &self,
        bound: &api::BoundProcedure,
        arguments: &[api::ValueType],
        result: api::ValueType,
    ) -> Result<api::BoundProcedure, api::Error> {
        self.inner.bind_values(handle(bound)?, arguments, result).map_err(error)?;
        Ok(bound.clone())
    }
    fn call_values_with_writebacks(
        &self,
        bound: &api::BoundProcedure,
        args: &mut [api::Value],
        context: &mut api::TypedContext,
    ) -> Result<api::Value, api::Error> {
        self.inner.call_values_with_writebacks(handle(bound)?, args, context).map_err(error)
    }
    fn bind_slots(
        &self,
        module: &str,
        name: &str,
        arguments: &[api::ScalarType],
        result: api::ScalarType,
    ) -> Result<api::BoundProcedure, api::Error> {
        let bound = api::Session::bind(self, module, name, api::ProcedureKind::Function)?;
        self.type_bound_slots(&bound, arguments, result)
    }
    fn type_bound_slots(
        &self,
        bound: &api::BoundProcedure,
        arguments: &[api::ScalarType],
        result: api::ScalarType,
    ) -> Result<api::BoundProcedure, api::Error> {
        self.inner
            .bind_slots(handle(bound)?, arguments, result)
            .map_err(error)?;
        Ok(bound.clone())
    }
    fn call_slots(
        &self,
        bound: &api::BoundProcedure,
        args: &[api::Slot<'_>],
        context: &mut api::TypedContext,
    ) -> Result<api::ScalarBits, api::Error> {
        self.inner
            .call_slots(handle(bound)?, args, context)
            .map_err(error)
    }
    fn begin_invocation(
        &self,
        bound: &api::BoundProcedure,
        args: &[api::Slot<'_>],
        frame: api::InvocationFrame,
        max_blocks: u64,
    ) -> Result<Box<dyn api::Invocation>, api::Error> {
        self.inner
            .begin_invocation(handle(bound)?, args, frame, max_blocks)
            .map_err(error)
    }
    fn reset(&self) -> Result<(), api::Error> {
        self.inner.reset().map_err(error)
    }
    fn reload(&mut self, project: &api::Project) -> Result<(), api::Error> {
        let [module] = project.modules.as_slice() else {
            return Err(api::Error::UnsupportedSignature(
                "DNA module registration expects one source module".into(),
            ));
        };
        if !project.references.is_empty() || !project.libraries.is_empty() {
            return Err(api::Error::UnsupportedSignature(
                "external library replacement requires a prepared DNA project".into(),
            ));
        }
        let module = Module::load_spreadsheet(&self.context, &module.name, &module.source)
            .map_err(|e| api::Error::Compile(e.to_string()))?;
        let (image, functions, spreadsheet, event_project, debug_modules) =
            split_module(module, None, false);
        // The debugger holds the session it answers in; a project under it is not replaced.
        std::rc::Rc::get_mut(&mut self.inner)
            .ok_or_else(|| {
                api::Error::Backend("a project under the debugger is not reloaded".into())
            })?
            .reload(image)
            .map_err(error)?;
        self.catalogue = catalogue(&self.inner, self.inner.procedures());
        self.document_catalogue = catalogue(&self.inner, self.inner.document_procedures());
        self.bound = bind_functions(&functions, |p| self.inner.bind(&p.module, &p.name, p.kind))
            .map_err(|e| api::Error::Backend(e.to_string()))?
            .into_iter()
            .map(|bound| api::BoundProcedure::from_provider(bound.clone(), bound.generation()))
            .collect();
        self.typed = super::typed::entries(&self.inner, &functions, &self.bound);
        self.functions = functions;
        self.spreadsheet = spreadsheet;
        self.event_project = event_project;
        self.debug_modules = debug_modules;
        Ok(())
    }
}
pub(super) fn catalogue<'a>(
    session: &calcvba_host::OwnedSession,
    procedures: impl Iterator<Item = &'a calcvba_host::Procedure>,
) -> Vec<api::Procedure> {
    procedures
        .map(|p| api::Procedure {
            project: p.project.clone(),
            module: p.module.clone(),
            name: p.name.clone(),
            kind: match p.kind {
                calcvba_host::ProcedureKind::Sub => api::ProcedureKind::Sub,
                calcvba_host::ProcedureKind::Function => api::ProcedureKind::Function,
                calcvba_host::ProcedureKind::PropertyGet => api::ProcedureKind::PropertyGet,
                calcvba_host::ProcedureKind::PropertyLet => api::ProcedureKind::PropertyLet,
                calcvba_host::ProcedureKind::PropertySet => api::ProcedureKind::PropertySet,
            },
            visibility: match p.visibility {
                calcvba_host::Visibility::Public => api::Visibility::Public,
                calcvba_host::Visibility::Private => api::Visibility::Private,
                calcvba_host::Visibility::Friend => api::Visibility::Friend,
            },
            option_private_module: p.option_private_module,
            parameters: p
                .parameters
                .iter()
                .map(|p| api::Parameter {
                    name: p.name.clone(),
                    ty: ty(&p.ty, session),
                    by_ref: p.by_ref,
                    optional: p.optional,
                    param_array: p.param_array,
                    default: p.default.as_ref().map(default_value),
                    array_element: p.array_element.as_ref().map(array_element),
                })
                .collect(),
            return_type: p.return_type.as_ref().map(|t| ty(t, session)),
        })
        .collect()
}
fn ty(value: &calcvba_oxir::OxTy, session: &calcvba_host::OwnedSession) -> api::Type {
    use {api::Type as T, calcvba_oxir::OxTy as O};
    match value {
        O::Variant => T::Variant,
        O::Bool => T::Boolean,
        O::Byte => T::Byte,
        O::Integer => T::Integer,
        O::Long => T::Long,
        O::LongLong => T::LongLong,
        O::Single => T::Single,
        O::Double => T::Double,
        O::Currency => T::Currency,
        O::Date => T::Date,
        O::Decimal => T::Decimal,
        O::Str => T::String,
        O::FixedStr(n) => T::FixedString(*n),
        O::ProcRef => T::Procedure,
        O::Object(calcvba_oxir::ObjClass::ComIface(i) | calcvba_oxir::ObjClass::Iface(i)) => {
            let interface = session.com_interfaces().get(i.0);
            T::Object {
                name: interface.map(|i| i.name().to_owned()),
                iid: interface.and_then(|i| match i {
                    calcvba_oxir::ComInterface::Com(meta) => meta.iid.map(interface_id),
                    _ => None,
                }),
            }
        }
        O::Object(_) => T::Object {
            name: None,
            iid: None,
        },
        O::Record(id) => T::Record(format!("record#{}", id.0)),
        O::Array(element, shape) => T::Array {
            element: Box::new(ty(element, session)),
            rank: match shape {
                calcvba_oxir::ArrayShape::Dynamic => None,
                calcvba_oxir::ArrayShape::Fixed { rank } => Some(*rank as usize),
            },
        },
    }
}
fn array_element(value: &calcvba_bundle::ArrayElementType) -> api::ArrayElement {
    use {
        api::{ArrayElement as A, Type as T},
        calcvba_bundle::ArrayElementType as E,
    };
    let scalar = match value {
        E::Variant => T::Variant,
        E::Integer => T::Integer,
        E::Long => T::Long,
        E::LongLong => T::LongLong,
        E::Byte => T::Byte,
        E::Single => T::Single,
        E::Double => T::Double,
        E::Currency => T::Currency,
        E::Date => T::Date,
        E::String => T::String,
        E::FixedString(n) => T::FixedString(*n as u32),
        E::Boolean => T::Boolean,
        E::Object => T::Object {
            name: None,
            iid: None,
        },
        E::Interface(iid) => T::Object {
            name: None,
            iid: Some(*iid),
        },
        E::DynamicArray(element) => T::Array {
            element: Box::new(match array_element(element) {
                A::Scalar(ty) => ty,
                _ => T::Variant,
            }),
            rank: None,
        },
        E::Record(fields) => return A::Record(fields.iter().map(array_element).collect()),
        E::FixedArray { element, bounds } => {
            return A::FixedArray {
                element: Box::new(array_element(element)),
                bounds: bounds.iter().map(|b| (b.lower, b.len)).collect(),
            };
        }
    };
    A::Scalar(scalar)
}
fn default_value(value: &calcvba_bundle::coreir::CoreConst) -> api::Variant {
    use {api::Variant as V, calcvba_bundle::coreir::CoreConst as C};
    match value {
        C::Empty => V::empty(),
        C::Null => V::null(),
        C::Nothing => V::nothing(),
        C::Bool(b) => V::from_bool(*b),
        C::I16(n) => V::from_i16(*n),
        C::I32(n) => V::from_i32(*n),
        C::I64(n) => V::from_i64(*n),
        C::F64(n) => V::from_f64(f64::from_bits(*n)),
        C::F32(n) => V::from_f32(f32::from_bits(*n)),
        C::Currency(n) => V::from_currency_scaled_i64(*n),
        C::Date(n) => V::from_date_f64(f64::from_bits(*n)),
        C::Str(s) => V::from_string(s.clone()),
        C::NullStr => V::null_string(),
        C::Missing => V::from_error_code(-2147352572),
    }
}
fn interface_id(iid: ComInterfaceIid) -> api::InterfaceId {
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&iid.data1.to_le_bytes());
    bytes[4..6].copy_from_slice(&iid.data2.to_le_bytes());
    bytes[6..8].copy_from_slice(&iid.data3.to_le_bytes());
    bytes[8..].copy_from_slice(&iid.data4);
    bytes
}
