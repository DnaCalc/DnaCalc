//! What `Application.Run` hands from one macro to another. Both ends are VBA, so an array keeps its element type, an
//! object its identity and a number its kind; only a caller outside VBA gives and gets the object model's values.
use crate::events::{ProcedureArg, ProcedureError, ProcedureResult};
use calc_object_model::{AutoError, AutoValue, ObjectModel};
use calcvba_runtime::{VarType, Variant};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// An argument as VBA holds it.
#[derive(Clone)]
pub struct HeldValue(pub(crate) Variant);

impl fmt::Debug for HeldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a VBA {:?}", self.0.vtype())
    }
}

/// Two objects or arrays are never the same argument.
impl PartialEq for HeldValue {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

thread_local! {
    /// The arguments that the VBA code calling `Application.Run` gave, until the macro is found.
    static GIVEN: RefCell<Option<Vec<Variant>>> = const { RefCell::new(None) };
    /// What the macro returned to that code.
    static ANSWER: RefCell<Option<Variant>> = const { RefCell::new(None) };
    /// The value of the procedure that ended last, while [`Handover::run`] waits for one.
    static ENDED: RefCell<Option<Option<Variant>>> = const { RefCell::new(None) };
}

/// Make the call `call` of `Application.Run` with `arguments`, the name left out. What the macro returned, when one ran.
pub(crate) fn calling<T>(arguments: &[Variant], call: impl FnOnce() -> T) -> (T, Option<Variant>) {
    let last = arguments.iter().rposition(|value| !is_missing(value)).map_or(0, |last| last + 1);
    crate::stand_in::expect_objects();
    let before = GIVEN.replace(Some(arguments[..last].to_vec()));
    let result = call();
    GIVEN.set(before);
    (result, ANSWER.take())
}

/// The project that made the object which is the first argument of the call.
pub(crate) fn first_owner() -> Option<u64> {
    use calcvba_runtime::ObjectRefExt;
    GIVEN.with_borrow(|given| given.as_ref()?.first()?.as_object_ref()?.object_owner_id())
}

pub(crate) fn is_missing(value: &Variant) -> bool {
    matches!(crate::projection::variant_to_auto(value), Ok(AutoValue::Missing))
}

/// A procedure ended with `value`.
pub(crate) fn ended(value: &Variant) {
    ENDED.with_borrow_mut(|ended| {
        if let Some(ended) = ended {
            *ended = Some(value.clone());
        }
    });
}

/// One run of a macro by `Application.Run`.
pub struct Handover {
    /// The caller is VBA code.
    vba: bool,
}

impl Handover {
    /// Take over the call's `arguments`, which are `values` for a caller outside VBA. Objects among those are of `model`.
    pub fn take(values: &[AutoValue], model: &Rc<dyn ObjectModel>) -> Result<(Self, Vec<ProcedureArg>), AutoError> {
        let given = GIVEN.take();
        let vba = given.is_some();
        let held = match given {
            Some(given) if given.len() == values.len() => given,
            _ => values.iter().map(|value| crate::projection::auto_to_variant(value.clone(), model)).collect::<Result<_, _>>()?,
        };
        Ok((Self { vba }, held.into_iter().map(argument).collect()))
    }

    /// Run the procedure with `call`. Its value goes to a VBA caller as it is, and to another as the object model has it.
    pub fn run(
        self,
        call: impl FnOnce() -> Result<ProcedureResult, ProcedureError>,
    ) -> Result<Result<AutoValue, AutoError>, ProcedureError> {
        let (result, value) = valued(call);
        result?;
        Ok(self.give(value))
    }

    /// Make `call`, which leaves VBA for an add-in. A macro that the add-in runs gets the add-in's arguments, and its value
    /// is the add-in's, not this caller's.
    pub fn outside_vba<T>(call: impl FnOnce() -> T) -> T {
        let given = GIVEN.take();
        let result = call();
        ANSWER.take();
        GIVEN.set(given);
        result
    }

    /// Go on with the macro that this call started, where `call` finds one.
    pub fn resume(
        call: impl FnOnce() -> Option<Result<ProcedureResult, ProcedureError>>,
    ) -> Option<Result<Result<AutoValue, AutoError>, ProcedureError>> {
        let given = GIVEN.take();
        let vba = given.is_some();
        let (result, value) = valued(call);
        if result.is_none() {
            GIVEN.set(given);
        }
        Some(result?.map(|_| Self { vba }.give(value)))
    }

    fn give(self, value: Variant) -> Result<AutoValue, AutoError> {
        if self.vba {
            ANSWER.set(Some(value));
            return Ok(AutoValue::Empty);
        }
        crate::projection::variant_to_auto(&value)
    }
}

/// `call`, and the value its procedure ended with.
fn valued<T>(call: impl FnOnce() -> T) -> (T, Variant) {
    let before = ENDED.replace(Some(None));
    let result = call();
    (result, ENDED.replace(before).flatten().unwrap_or_else(Variant::empty))
}

fn argument(value: Variant) -> ProcedureArg {
    match value.vtype() {
        VarType::Empty => ProcedureArg::Empty,
        _ if is_missing(&value) => ProcedureArg::Missing,
        _ => ProcedureArg::Held(HeldValue(value)),
    }
}
