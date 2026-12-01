//! The window table (HOST_LAYERS 5.3, dc-1rixo): the runtime's one record of window state, keyed by
//! [`WindowId`]. Excel counts windows per workbook (`Book1:2`); until `NewWindow` exists every
//! workbook has window number 1. What a macro or a COM client sets on a window lives here, once, so
//! the caption, state and window-level display flags are the same value for every caller of the
//! runtime. The table holds no selection or scroll yet (dc-mjtfh moves those with `ViewCommand`).
use std::{cell::RefCell, collections::HashMap};

/// `WindowId = (WorkbookId, window number)`, as `Window.WindowNumber` counts per workbook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct WindowId {
    pub workbook: u64,
    pub number: u32,
}

impl WindowId {
    /// A workbook's first window, the only one there is before `NewWindow`.
    pub(super) fn first(workbook: u64) -> Self {
        Self { workbook, number: 1 }
    }
}

/// One window: what a macro set on it. `None` means the workbook-derived default.
#[derive(Default, Clone)]
pub(super) struct WindowRecord {
    pub caption: Option<String>,
    /// `XlWindowState`.
    pub state: Option<i32>,
    /// The window-level display flags (`DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar`,
    /// `DisplayWorkbookTabs`), which belong to the window and not to the sheet shown in it.
    pub flags: Vec<(&'static str, bool)>,
}

#[derive(Default)]
pub(super) struct WindowTable {
    windows: RefCell<HashMap<WindowId, WindowRecord>>,
}

impl WindowTable {
    pub(super) fn get(&self, id: WindowId) -> WindowRecord {
        self.windows.borrow().get(&id).cloned().unwrap_or_default()
    }
    pub(super) fn update(&self, id: WindowId, change: impl FnOnce(&mut WindowRecord)) {
        change(self.windows.borrow_mut().entry(id).or_default());
    }
}
