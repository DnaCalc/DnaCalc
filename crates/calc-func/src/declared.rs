//! Holds each entry to the services it declares ([`calc_catalogue::ContextFacility`]).
//!
//! A kernel reaches a service only through the accessors of [`crate::call::EvalServices`] and
//! [`crate::kernel::Site`], and each accessor names the service here. A build with debug assertions,
//! as every test and development build is, panics when the running entry's declaration leaves the
//! service out; a release build does nothing. The entry's asking counts, whether or not the caller
//! supplied the service.
//!
//! Two inputs of a call are no declared service. The floating-point status ([`crate::FloatStatus`])
//! belongs to one formula's evaluation or one database function's call, and its own tables say how
//! each entry meets it. Whether the call reads arrays whole is a property of the formula's form.

use calc_catalogue::{ContextFacility, FunctionId};

#[cfg(debug_assertions)]
thread_local! {
    /// The entry whose kernel runs on this thread.
    static RUNNING: std::cell::Cell<Option<FunctionId>> = const { std::cell::Cell::new(None) };
}

/// Makes an entry the running one on this thread until it is dropped, which puts back the one before:
/// a call can run inside another.
pub struct Running {
    #[cfg(debug_assertions)]
    before: Option<FunctionId>,
}

impl Running {
    /// No entry runs: another formula is evaluated inside a call, as a cell of a what-if table is when the
    /// call reads it.
    pub fn formula() -> Self {
        Self {
            #[cfg(debug_assertions)]
            before: RUNNING.with(|running| running.replace(None)),
        }
    }

    #[cfg_attr(not(debug_assertions), allow(unused_variables))]
    pub(crate) fn entry(id: FunctionId) -> Self {
        Self {
            #[cfg(debug_assertions)]
            before: RUNNING.with(|running| running.replace(Some(id))),
        }
    }
}

#[cfg(debug_assertions)]
impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.with(|running| running.set(self.before));
    }
}

/// The running entry asks for `facility`.
#[cfg_attr(not(debug_assertions), allow(unused_variables), inline(always))]
pub(crate) fn uses(facility: ContextFacility) {
    #[cfg(debug_assertions)]
    if let Some(entry) = RUNNING.with(std::cell::Cell::get).and_then(calc_catalogue::declaration) {
        assert!(
            entry.uses_context(facility),
            "{} uses {facility:?}, which its catalogue declaration leaves out",
            entry.spelling()
        );
    }
}
