//! An object of the changed project, as the macro that changed it holds it.
//!
//! While a macro runs, what it wrote runs in a second project beside its own ([`crate::calcforms`]). An instance of a class
//! answers only in the project that made it, so the running macro gets a stand-in. Each call of it is an `Application.Run` of a
//! helper in the changed project, which also lets a form shown this way wait for the person.

use crate::calcforms::LIFETIME_MODULE;
use crate::projection::ModelObject;
use calcvba_host_api::object::{DynamicArgument, DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, HostEnumerator, HostObjectServices};
use calcvba_host_api::{self as api, HostObject};
use calcvba_runtime::{ObjectRefExt, Variant};
use std::rc::Rc;

/// The most arguments that the helper hands on.
const MOST: usize = 4;

struct StandIn {
    /// The instance in its own project.
    object: Variant,
    application: Rc<ModelObject>,
}

struct Payload(Variant);

/// The macro's own name for the helper's procedures.
fn helper(name: &str) -> Variant {
    Variant::from_string(format!("{LIFETIME_MODULE}.{name}"))
}

/// Whether what the procedure `name` returns belongs to the changed project.
pub(crate) fn returns_one(name: &Variant) -> bool {
    matches!(crate::projection::variant_to_auto(name), Ok(name) if name.as_text().is_some_and(|name| name.starts_with(LIFETIME_MODULE)))
}

/// The stand-in for an instance of another project; any other value stays as it is.
pub(crate) fn of(value: Variant, application: &Rc<ModelObject>) -> Variant {
    let own = calcvba_runtime::object_owner::RuntimeObjectOwner::current().id();
    if !value.as_object_ref().is_some_and(|object| {
        object.is_project_instance() && !object.is_nothing_placeholder() && object.object_owner_id() != Some(own)
    }) {
        return value;
    }
    let payload = Rc::new(Payload(value.clone()));
    let services = Rc::new(StandIn { object: value, application: application.clone() });
    let identity = Rc::as_ptr(&services).cast();
    // SAFETY: the object keeps the services, whose address is the identity, for as long as it lives, and gives no other views.
    let own = unsafe { HostObject::new_with_services(api::object::IDISPATCH, vec![], payload, identity, services) };
    Variant::from_object_ref(own.object_ref())
}

/// What the changed project gets for an argument: its own object for a stand-in.
pub(crate) fn given(values: &[Variant]) -> Vec<Variant> {
    values.iter().map(|value| meant(value).unwrap_or_else(|| value.clone())).collect()
}

fn meant(value: &Variant) -> Option<Variant> {
    let host = HostObject::from_object_ref(&value.as_object_ref()?)?;
    Some(host.payload()?.downcast_ref::<Payload>()?.0.clone())
}

impl StandIn {
    fn call(&self, procedure: &str, arguments: &[Variant], context: &mut api::TypedContext) -> Result<Variant, api::TypedFault> {
        let mut values = vec![helper(procedure), self.object.clone()];
        values.extend_from_slice(arguments);
        let call = DynamicMemberCall {
            name: Some("Run".to_owned()),
            kind: DynamicMemberKind::Method,
            arguments: (0..values.len()).map(|alias| DynamicArgument { name: None, by_ref: false, alias }).collect(),
        };
        self.application.invoke_dynamic(&call, &mut values, context)
    }

    fn member(&self, name: &str, kind: DynamicMemberKind, arguments: &[Variant], context: &mut api::TypedContext) -> Result<Variant, api::TypedFault> {
        if arguments.len() > MOST {
            return Err(crate::projection::fault(450, "Wrong number of arguments or invalid property assignment"));
        }
        let kind = match kind {
            DynamicMemberKind::Method => 1,
            DynamicMemberKind::Get => 2,
            DynamicMemberKind::Let => 4,
            DynamicMemberKind::Set => 8,
        };
        let mut values = vec![Variant::from_string(name), Variant::from_i32(kind)];
        values.extend_from_slice(arguments);
        self.call("CalcFormsHostCall", &values, context)
    }
}

impl HostObjectServices for StandIn {
    fn type_name(&self) -> Option<String> {
        Some(self.object.as_object_ref()?.class_descriptor().name.to_string())
    }

    fn changes_arguments(&self) -> bool {
        false
    }

    fn is_same_object(&self, other: &HostObject) -> bool {
        let other = other.payload().and_then(|payload| payload.downcast_ref::<Payload>());
        let identity = |value: &Variant| value.as_object_ref().map(|object| object.is_identity());
        other.is_some_and(|other| identity(&other.0) == identity(&self.object))
    }

    fn default_value(&self, context: &mut api::TypedContext) -> Option<Result<Variant, api::TypedFault>> {
        Some(self.member("", DynamicMemberKind::Get, &[], context))
    }

    fn invoke_dynamic(
        &self, call: &DynamicMemberCall, arguments: &mut [Variant], context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        if call.arguments.iter().any(|argument| argument.name.is_some()) {
            return Err(crate::projection::fault(446, "Object doesn't support named arguments"));
        }
        self.member(call.name.as_deref().unwrap_or_default(), call.kind, arguments, context)
    }

    fn invoke_early(
        &self, call: &EarlyMemberCall<'_>, arguments: &mut [Variant], context: &mut api::TypedContext,
    ) -> Result<Variant, api::TypedFault> {
        self.member(call.name, call.kind, arguments, context)
    }

    fn enumerator(&self, context: &mut api::TypedContext) -> Result<HostEnumerator, i32> {
        let mut items = Vec::new();
        loop {
            // Past the last one the helper raises error 9.
            match self.call("CalcFormsHostNth", &[Variant::from_i32(items.len() as i32)], context) {
                Ok(item) => items.push(item),
                Err(fault) if fault.number == 9 => break,
                Err(fault) => return Err(fault.publish(context)),
            }
        }
        let mut items = items.into_iter().map(api::Value::Variant);
        Ok(HostEnumerator::new(move |_| Ok(items.next())))
    }
}
