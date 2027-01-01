//! The runtime's call stack (HOST_LAYERS 5.8): the workbook sessions lent to the events and macros
//! that are running, innermost last. It belongs to one [`HostRuntime`](crate::automation::HostRuntime),
//! so two runtimes on one thread have two stacks.

use crate::automation::{EventSession, WorkbookAutomation};
use std::{cell::RefCell, ptr::NonNull};

struct Frame {
    /// Identity of the workbook's model; compared, never dereferenced.
    model: *const WorkbookAutomation,
    /// The open workbook whose session it is.
    workbook: Option<u64>,
    loan: NonNull<dyn EventSession>,
}

/// The sessions lent by the frames that are running. A nested loan (a macro in one workbook running
/// another's) leaves the loans below it in place, so the workbook that is running stays reachable
/// (dc-oxh8w.56).
#[derive(Default)]
pub(crate) struct CallStack {
    frames: RefCell<Vec<Frame>>,
}

/// Takes its frame, and any above it, off the stack when the call returns or unwinds.
struct Running<'a> {
    stack: &'a CallStack,
    depth: usize,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.stack.frames.borrow_mut().truncate(self.depth);
    }
}

impl CallStack {
    /// Run `call` with `loan` lent for `model`.
    pub(crate) fn lend<T>(&self, model: &WorkbookAutomation, loan: &dyn EventSession, call: impl FnOnce() -> T) -> T {
        // SAFETY: only the trait object's lifetime changes. `Running` removes the frame before this
        // function returns or unwinds, so the pointer never outlives `loan`, and the stack hands it
        // out only inside `with_loan`, to a callback that cannot keep the reference.
        let loan = unsafe { std::mem::transmute::<NonNull<dyn EventSession + '_>, NonNull<dyn EventSession>>(NonNull::from(loan)) };
        let depth = self.frames.borrow().len();
        self.frames.borrow_mut().push(Frame { model, workbook: model.workbook_identity().ok(), loan });
        let _running = Running { stack: self, depth };
        call()
    }

    /// Whether a running frame holds a loan of `model` itself.
    pub(crate) fn holds(&self, model: &WorkbookAutomation) -> bool {
        self.frames.borrow().iter().any(|frame| std::ptr::eq(frame.model, model))
    }

    /// Use the innermost loan of `model`, if a running frame holds one. Else that of another model of the same workbook: an
    /// add-in that a workbook's macro calls has an object model of its own.
    pub(crate) fn with_loan<T>(&self, model: &WorkbookAutomation, use_loan: impl FnOnce(&dyn EventSession) -> T) -> Option<T> {
        // The stack's own borrow ends here: what uses the loan may lend another session.
        let own = self.frames.borrow().iter().rev().find(|frame| std::ptr::eq(frame.model, model)).map(|frame| frame.loan);
        let loan = own.or_else(|| {
            let workbook = model.workbook_identity().ok()?;
            self.frames.borrow().iter().rev().find(|frame| frame.workbook == Some(workbook)).map(|frame| frame.loan)
        })?;
        // SAFETY: the frame is on the stack, so the `lend` that pushed it is still running further up
        // this thread's native stack (the runtime is not `Send` or `Sync`) and its `loan` is alive.
        // It cannot return before this call does.
        Some(use_loan(unsafe { loan.as_ref() }))
    }
}
