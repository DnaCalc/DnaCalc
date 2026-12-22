//! Application-scoped state (HOST_LAYERS 5.4, dc-0dh68): what Excel keeps once per application,
//! not once per workbook or per object-model caller. One `AppState` belongs to each [`HostRuntime`],
//! so a macro's `Application.StatusBar` is the value a COM client reads, and two runtimes never
//! share it.
//!
//! [`HostRuntime`]: crate::automation::HostRuntime
use crate::automation::{clipboard, find};
use super::feed::MousePointer;
use calc_object_model::geometry::ReferenceStyle;
use std::{cell::{Cell, RefCell}, collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy)]
pub(crate) enum CancelKey {
    Disabled = 0,
    Interrupt = 1,
    ErrorHandler = 2,
}

/// Only the outermost macro or event callback of this application returns it to idle.
pub(crate) struct CancelKeyScope<'a>(Option<&'a Cell<Option<CancelKey>>>);

impl Drop for CancelKeyScope<'_> {
    fn drop(&mut self) {
        if let Some(setting) = self.0 {
            setting.set(None);
        }
    }
}

pub(crate) struct UndoMacro {
    pub id: u64,
    pub owner: u64,
    pub label: String,
    pub procedure: String,
}

pub(crate) struct UndoCallbackScope<'a>(&'a Cell<bool>);

impl Drop for UndoCallbackScope<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

pub(crate) struct AppState {
    /// `Application.ScreenUpdating`: a flag the application holds; no renderer is attached here.
    pub screen_updating: Rc<Cell<bool>>,
    /// `Application.MultiThreadedCalculation`: Enabled, ThreadMode (XlThreadMode) and the manual ThreadCount.
    pub multithreaded: Cell<(bool, i32, i32)>,
    /// `Application.EnableEvents`: one switch for every workbook of the application; sessions share this cell.
    pub enable_events: Rc<Cell<bool>>,
    /// `Application.DisplayAlerts`: a flag the application holds; no dialog is shown here.
    pub display_alerts: Cell<bool>,
    /// `Application.EnableCancelKey`: an active macro's setting. Idle Excel reads xlInterrupt.
    pub(crate) cancel_key: Cell<Option<CancelKey>>,
    /// `Application.StatusBar`: the text set, or None for the default status.
    pub status_bar: RefCell<Option<String>>,
    /// The main application's custom caption, or the default title.
    pub caption: RefCell<Option<calc_value::ExcelText>>,
    /// `Application.ReferenceStyle`: the coordinate notation used by the workbook display.
    pub reference_style: Cell<ReferenceStyle>,
    pub mouse_pointer: Cell<MousePointer>,
    /// Whether the worksheet highlights the active cell's row and column.
    pub focus_cell: Cell<bool>,
    /// `Application.DefaultFilePath` assigned in this application; `None` falls back to the host.
    pub default_file_path: Rc<RefCell<Option<String>>>,
    /// The application's regional settings ([`crate::HostOptions::regional`]), from the workbook last bound to it.
    pub regional: RefCell<crate::HostOptions>,
    /// The settings `Range.Find` saves for the next call and for FindNext / FindPrevious.
    pub find: RefCell<find::FindState>,
    /// What the last Range.Copy or Range.Cut without a Destination left (dc-oxh8w.15): the marked copy.
    pub clipboard: RefCell<Option<clipboard::Clip>>,
    /// The areas the last `Application.Goto` selected, with the workbook that holds them: `Goto` without a Reference
    /// returns to them (dc-oxh8w.49). One per application, as Excel's is.
    pub last_goto: RefCell<Option<(u64, calc_func::StoredReference)>>,
    /// Application.OnKey, held here even when another workbook is active.
    pub shortcut_bindings: RefCell<BTreeMap<String, (u64, String)>>,
    pub shortcut_generation: Cell<u64>,
    pub custom_undo: RefCell<Option<UndoMacro>>,
    pub next_custom_undo: Cell<u64>,
    pub invoking_undo: Cell<bool>,
    /// A macro is paused at a prompt: nothing else of the application runs or changes until it goes on.
    pub macro_waits: Cell<bool>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            screen_updating: Rc::new(Cell::new(true)),
            multithreaded: Cell::new((true, 0, 1)),
            enable_events: Rc::new(Cell::new(true)),
            display_alerts: Cell::new(true),
            cancel_key: Cell::new(None),
            status_bar: RefCell::new(None),
            caption: RefCell::default(),
            reference_style: Cell::new(ReferenceStyle::A1),
            mouse_pointer: Cell::new(MousePointer::Default),
            focus_cell: Cell::new(false),
            default_file_path: Rc::default(),
            regional: RefCell::default(),
            find: RefCell::default(),
            clipboard: RefCell::new(None),
            last_goto: RefCell::new(None),
            shortcut_bindings: RefCell::default(),
            shortcut_generation: Cell::new(0),
            custom_undo: RefCell::default(),
            next_custom_undo: Cell::new(1),
            invoking_undo: Cell::new(false),
            macro_waits: Cell::new(false),
        }
    }
}

impl AppState {
    pub(crate) fn custom_undo_id(&self) -> Option<u64> {
        self.custom_undo.borrow().as_ref().map(|job| job.id)
    }

    pub(crate) fn take_undo_if_current(&self, id: Option<u64>) -> bool {
        let mut current = self.custom_undo.borrow_mut();
        current.take_if(|job| id == Some(job.id)).is_some()
    }

    pub(crate) fn begin_undo_callback(&self) -> UndoCallbackScope<'_> {
        self.invoking_undo.set(true);
        UndoCallbackScope(&self.invoking_undo)
    }

    pub(crate) fn cancel_key_scope(&self) -> CancelKeyScope<'_> {
        if self.cancel_key.get().is_some() {
            return CancelKeyScope(None);
        }
        self.cancel_key.set(Some(CancelKey::Interrupt));
        CancelKeyScope(Some(&self.cancel_key))
    }

    pub(crate) fn cancel_key(&self) -> CancelKey {
        self.cancel_key.get().unwrap_or(CancelKey::Interrupt)
    }

    pub(crate) fn set_cancel_key(&self, setting: CancelKey) {
        if self.cancel_key.get().is_some() {
            self.cancel_key.set(Some(setting));
        }
    }
}
