//! Application-scoped state (HOST_LAYERS 5.4, dc-0dh68): what Excel keeps once per application,
//! not once per workbook or per object-model caller. One `AppState` belongs to each [`HostRuntime`],
//! so a macro's `Application.StatusBar` is the value a COM client reads, and two runtimes never
//! share it.
//!
//! [`HostRuntime`]: super::books::HostRuntime
use super::{clipboard, find};
use std::{cell::{Cell, RefCell}, rc::Rc};

pub(super) struct AppState {
    /// `Application.ScreenUpdating`: a flag the application holds; no renderer is attached here.
    pub screen_updating: Rc<Cell<bool>>,
    /// `Application.MultiThreadedCalculation`: Enabled, ThreadMode (XlThreadMode) and the manual ThreadCount.
    pub multithreaded: Cell<(bool, i32, i32)>,
    /// `Application.DisplayAlerts`: a flag the application holds; no dialog is shown here.
    pub display_alerts: Cell<bool>,
    /// `Application.StatusBar`: the text set, or None for the default status.
    pub status_bar: RefCell<Option<String>>,
    /// `Application.DefaultFilePath` assigned in this application; `None` falls back to the host.
    pub default_file_path: Rc<RefCell<Option<String>>>,
    /// The settings `Range.Find` saves for the next call and for FindNext / FindPrevious.
    pub find: RefCell<find::FindState>,
    /// What the last Range.Copy or Range.Cut without a Destination left (dc-oxh8w.15): the marked copy.
    pub clipboard: RefCell<Option<clipboard::Clip>>,
    /// The areas the last `Application.Goto` selected, with the workbook that holds them: `Goto` without a Reference
    /// returns to them (dc-oxh8w.49). One per application, as Excel's is.
    pub last_goto: RefCell<Option<(u64, calc_func::StoredReference)>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            screen_updating: Rc::new(Cell::new(true)),
            multithreaded: Cell::new((true, 0, 1)),
            display_alerts: Cell::new(true),
            status_bar: RefCell::new(None),
            default_file_path: Rc::default(),
            find: RefCell::default(),
            clipboard: RefCell::new(None),
            last_goto: RefCell::new(None),
        }
    }
}
