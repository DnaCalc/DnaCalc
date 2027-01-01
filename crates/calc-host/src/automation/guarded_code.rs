//! Whether the code that uses the object model now runs at Guarded. Code of every level can change any open workbook, so
//! the workbook that is changed cannot tell from its own level.
use std::cell::Cell;

#[derive(Default)]
pub(super) struct GuardedCode {
    /// The calls of Guarded code that are under way. Code of more rights that runs within one works for it.
    calls: Cell<u32>,
    /// The next call comes from another workbook's model, which has counted its caller.
    handed_on: Cell<bool>,
}

/// One call of the object model, until it is answered.
pub(super) struct GuardedCall<'a>(Option<&'a GuardedCode>);

impl GuardedCode {
    pub(super) fn runs(&self) -> bool {
        self.calls.get() > 0
    }

    /// A call of code that runs at Guarded, or not.
    pub(super) fn enter(&self, guarded: bool) -> GuardedCall<'_> {
        let counted = !self.handed_on.take() && guarded;
        if counted {
            self.calls.set(self.calls.get() + 1);
        }
        GuardedCall(counted.then_some(self))
    }

    /// Pass a call on to the model of another workbook, whose own level says nothing about the caller.
    pub(super) fn hand_on<T>(&self, call: impl FnOnce() -> T) -> T {
        self.handed_on.set(true);
        let answer = call();
        self.handed_on.set(false);
        answer
    }
}

impl Drop for GuardedCall<'_> {
    fn drop(&mut self) {
        if let Some(code) = self.0 {
            code.calls.set(code.calls.get() - 1);
        }
    }
}
