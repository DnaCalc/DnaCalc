//! The ActiveX controls that add-ins put on sheets (`OLEObjects.Add`), on the side of COM: the program holds each one's
//! window, and the object model reaches the control itself.
use crate::office::keep_owned;
use crate::projection::State;
use calc_object_model::sheet_controls::SheetControlHost;
use calc_object_model::{AutoError, AutoValue};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use windows::Win32::System::Com::IDispatch;
use windows::core::{IUnknown, Interface};

/// The program's side of the windows. It must not call the add-in or the object model back from within a call.
pub trait SheetControlWindows {
    /// Make the ActiveX control with this programmatic id (or class id), out of sight. `Err` is an HRESULT.
    fn create(&self, control: u64, class: &str) -> Result<IUnknown, i32>;
    fn delete(&self, control: u64);
}

pub(crate) struct SheetControls {
    state: Weak<State>,
    windows: Rc<dyn SheetControlWindows>,
    open: RefCell<BTreeMap<u64, IUnknown>>,
    last: Cell<u64>,
}

impl SheetControls {
    pub(crate) fn new(state: Weak<State>, windows: Rc<dyn SheetControlWindows>) -> Self {
        Self { state, windows, open: RefCell::default(), last: Cell::new(0) }
    }

    /// The program ends: the windows go while the add-ins still run.
    pub(crate) fn end_all(&self) {
        let all: Vec<u64> = self.open.borrow().keys().copied().collect();
        for control in all {
            self.end(control);
        }
    }
}

impl SheetControlHost for SheetControls {
    fn create(&self, class: &str) -> Result<u64, AutoError> {
        let number = self.last.get() + 1;
        self.last.set(number);
        let control = self.windows.create(number, class).map_err(AutoError::Status)?;
        self.open.borrow_mut().insert(number, control);
        Ok(number)
    }

    fn object(&self, control: u64) -> Result<AutoValue, AutoError> {
        let control = self.open.borrow().get(&control).cloned().ok_or(AutoError::Disconnected)?;
        let control = control.cast::<IDispatch>().map_err(|why| AutoError::Status(why.code().0))?;
        self.state.upgrade().ok_or(AutoError::Disconnected)?.foreign_result(control)
    }

    /// The window lets go of the control first, while the reference here keeps it alive.
    fn end(&self, control: u64) {
        let held = self.open.borrow_mut().remove(&control);
        self.windows.delete(control);
        if let Some(held) = held {
            keep_owned(&held, 1);
        }
    }
}
