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
    /// The window numbers each workbook has, in opening order; absent means the one window, number 1.
    numbers: RefCell<HashMap<u64, Vec<u32>>>,
    /// The window of each workbook that `ActiveWindow` answers; absent means its first.
    active: RefCell<HashMap<u64, u32>>,
}

impl WindowTable {
    /// The record of an open window (the default for one nothing was set on); `None` for a window that
    /// is not open, which has no state to answer from.
    pub(super) fn get(&self, id: WindowId) -> Option<WindowRecord> {
        self.exists(id).then(|| self.windows.borrow().get(&id).cloned().unwrap_or_default())
    }
    pub(super) fn record_count(&self) -> usize {
        self.windows.borrow().len()
    }
    pub(super) fn update(&self, id: WindowId, change: impl FnOnce(&mut WindowRecord)) {
        if !self.exists(id) {
            return;
        }
        change(self.windows.borrow_mut().entry(id).or_default());
    }
    /// The window numbers workbook `workbook` has, in opening order.
    pub(super) fn numbers(&self, workbook: u64) -> Vec<u32> {
        self.numbers.borrow().get(&workbook).cloned().unwrap_or_else(|| vec![1])
    }
    /// `NewWindow`: a new window of `workbook`, which becomes its active one. Returns its number.
    pub(super) fn open(&self, workbook: u64) -> u32 {
        let mut numbers = self.numbers.borrow_mut();
        let held = numbers.entry(workbook).or_insert_with(|| vec![1]);
        let number = held.iter().copied().max().unwrap_or(0) + 1;
        held.push(number);
        self.active.borrow_mut().insert(workbook, number);
        number
    }
    /// `Window.Close`: drop the window and its record. The workbook's last window is not closed here.
    pub(super) fn close(&self, id: WindowId) -> bool {
        let mut numbers = self.numbers.borrow_mut();
        let held = numbers.entry(id.workbook).or_insert_with(|| vec![1]);
        if held.len() < 2 || !held.contains(&id.number) {
            return false;
        }
        held.retain(|n| *n != id.number);
        self.windows.borrow_mut().remove(&id);
        let mut active = self.active.borrow_mut();
        if active.get(&id.workbook) == Some(&id.number) {
            active.insert(id.workbook, held[0]);
        }
        true
    }
    /// The number of the window of `workbook` that `ActiveWindow` answers.
    pub(super) fn active(&self, workbook: u64) -> u32 {
        self.active.borrow().get(&workbook).copied().unwrap_or_else(|| self.numbers(workbook)[0])
    }
    pub(super) fn set_active(&self, id: WindowId) {
        self.active.borrow_mut().insert(id.workbook, id.number);
    }
    /// Whether `id` names a window that is open.
    pub(super) fn exists(&self, id: WindowId) -> bool {
        self.numbers(id.workbook).contains(&id.number)
    }
    /// A workbook closed: its windows and their records go with it.
    pub(super) fn forget(&self, workbook: u64) {
        self.numbers.borrow_mut().remove(&workbook);
        self.active.borrow_mut().remove(&workbook);
        self.windows.borrow_mut().retain(|id, _| id.workbook != workbook);
    }
}
