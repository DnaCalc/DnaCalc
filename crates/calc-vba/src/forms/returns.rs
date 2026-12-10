//! The objects a control event passes for the handler to answer through (`MSForms.ReturnBoolean`
//! for `Exit(ByVal Cancel As MSForms.ReturnBoolean)`, `MSForms.ReturnInteger` for `KeyPress`):
//! the handler sets `Cancel = True` (the default member), and the form reads it afterwards.

use super::controls::{bool_of, fault, long_of, refused};
use calc_object_model::descriptor::Descriptor;
use calcvba_host_api::object::{DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, HostObjectServices};
use calcvba_host_api::{HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_runtime::{ObjectRef, Variant};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

use crate::descriptor::interface_iid_bytes;

/// Which MSForms answer object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Boolean,
    Integer,
}

pub(crate) struct ReturnValue {
    own: Weak<Self>,
    interface: InterfaceId,
    answer: Answer,
    value: Cell<i32>,
}

impl ReturnValue {
    pub(crate) fn new(answer: Answer, value: i32) -> Rc<Self> {
        let descriptor = Descriptor::get();
        let class = descriptor
            .id_in("MSForms", match answer {
                Answer::Boolean => "ReturnBoolean",
                Answer::Integer => "ReturnInteger",
            })
            .expect("MSForms answer class");
        Rc::new_cyclic(|own| Self {
            own: own.clone(),
            interface: interface_iid_bytes(descriptor.default_interface(class)),
            answer,
            value: Cell::new(value),
        })
    }

    pub(crate) fn get(&self) -> i32 {
        self.value.get()
    }

    fn object(&self) -> Result<HostObject, i32> {
        let own = self.own.upgrade().ok_or(91)?;
        let identity = Rc::as_ptr(&own).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        Ok(unsafe { HostObject::new_with_services(self.interface, vec![], own.clone(), identity, own) })
    }

    pub(crate) fn variant(&self) -> Variant {
        self.object().map_or_else(|_| Variant::nothing(), |object| Variant::from_object_ref(object.object_ref()))
    }

    pub(crate) fn invoke(&self, name: Option<&str>, kind: DynamicMemberKind, args: &[Variant]) -> Result<Variant, TypedFault> {
        let value = name.is_none_or(|name| name.eq_ignore_ascii_case("value"));
        match (value, kind, args) {
            (true, DynamicMemberKind::Get | DynamicMemberKind::Method, []) => Ok(match self.answer {
                Answer::Boolean => Variant::from_bool(self.value.get() != 0),
                Answer::Integer => Variant::from_i32(self.value.get()),
            }),
            (true, DynamicMemberKind::Let, [new]) => {
                let new = match self.answer {
                    Answer::Boolean => -i32::from(bool_of(new)?),
                    Answer::Integer => {
                        let new = long_of(new)?;
                        if !(i16::MIN as i32..=i16::MAX as i32).contains(&new) {
                            return Err(fault(6));
                        }
                        new
                    }
                };
                self.value.set(new);
                Ok(Variant::empty())
            }
            (true, _, _) => Err(fault(450)),
            (false, _, _) => Err(refused(&format!("ReturnBoolean.{} is unavailable", name.unwrap_or_default()))),
        }
    }

    pub(crate) fn invoke_hal(
        &self,
        name: Option<&str>,
        kind: DynamicMemberKind,
        args: &[calcvba_com::DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let (values, names) = crate::projection::unpack_dynamic_args(args);
        if names.iter().any(Option::is_some) {
            return Err(fault(446));
        }
        self.invoke(name, kind, &values)
    }
}

/// The answer object behind `reference`, for the interpreter's calls.
pub(crate) fn lookup_return(reference: &ObjectRef) -> Option<Rc<ReturnValue>> {
    let object = HostObject::from_object_ref(reference)?;
    object.payload()?.downcast_ref::<ReturnValue>()?.own.upgrade()
}

impl HostObjectServices for ReturnValue {
    fn resolve_interface(&self, interface: InterfaceId) -> Result<HostObject, i32> {
        if interface != self.interface {
            return Err(13);
        }
        self.object()
    }

    fn invoke_early(
        &self,
        call: &EarlyMemberCall<'_>,
        args: &mut [Variant],
        _context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        let name = (call.member_id != 0 || !call.name.is_empty()).then_some(call.name);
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
}
