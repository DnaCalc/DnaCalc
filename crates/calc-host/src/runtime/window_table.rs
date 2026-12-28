//! The window table (HOST_LAYERS 5.3, dc-1rixo): the runtime's one record of window state, keyed by
//! [`WindowId`]. Excel counts windows per workbook (`Book1:2`); until `NewWindow` exists every
//! workbook has window number 1. What a macro or a COM client sets on a window lives here, once, so
//! the caption, state and window-level display flags are the same value for every caller of the
//! runtime. Each window owns its selection and its per-sheet view.
use calc_value::SheetId;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

/// `WindowId = (WorkbookId, window number)`, as `Window.WindowNumber` counts per workbook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WindowId {
    pub workbook: u64,
    pub number: u32,
}

impl WindowId {
    /// A workbook's first window, the only one there is before `NewWindow`.
    pub(crate) fn first(workbook: u64) -> Self {
        Self { workbook, number: 1 }
    }
}

/// One window: what a macro set on it. `None` means the workbook-derived default.
#[derive(Default, Clone)]
pub(crate) struct WindowRecord {
    pub caption: Option<String>,
    /// `XlWindowState`.
    pub state: Option<i32>,
    /// The window-level display flags (`DisplayHorizontalScrollBar`, `DisplayVerticalScrollBar`,
    /// `DisplayWorkbookTabs`), which belong to the window and not to the sheet shown in it.
    pub flags: Vec<(&'static str, bool)>,
    /// The cells reported by the currently rendered unsplit worksheet view.
    pub visible_range: Option<calc_value::GridArea>,
}

#[derive(Default)]
pub(crate) struct WindowTable {
    windows: RefCell<HashMap<WindowId, WindowRecord>>,
    /// The window numbers each workbook has, in opening order; absent means the one window, number 1.
    numbers: RefCell<HashMap<u64, Vec<u32>>>,
    /// The window of each workbook that `ActiveWindow` answers; absent means its first.
    active: RefCell<HashMap<u64, u32>>,
    /// Each window's selection state (dc-gfac4); the session shown in the window holds the same cell.
    selections: RefCell<HashMap<WindowId, SelectionCell>>,
    /// Each window's view of each sheet (scroll, zoom, display flags; dc-h23a0); window 1's cell is the one
    /// the workbook's session holds and a save writes.
    views: RefCell<HashMap<WindowId, ViewCell>>,
}

impl WindowTable {
    /// The record of an open window (the default for one nothing was set on); `None` for a window that
    /// is not open, which has no state to answer from.
    pub(crate) fn get(&self, id: WindowId) -> Option<WindowRecord> {
        self.exists(id).then(|| self.windows.borrow().get(&id).cloned().unwrap_or_default())
    }
    /// The selection cell of window `id`, made on first ask.
    pub(crate) fn selection_cell(&self, id: WindowId) -> SelectionCell {
        self.selections.borrow_mut().entry(id).or_default().clone()
    }
    /// The per-sheet view cell of window `id`, made on first ask.
    pub(crate) fn view_cell(&self, id: WindowId) -> ViewCell {
        self.views.borrow_mut().entry(id).or_default().clone()
    }
    pub(crate) fn record_count(&self) -> usize {
        self.windows.borrow().len()
    }
    pub(crate) fn update(&self, id: WindowId, change: impl FnOnce(&mut WindowRecord)) {
        if !self.exists(id) {
            return;
        }
        change(self.windows.borrow_mut().entry(id).or_default());
    }
    /// The window numbers workbook `workbook` has, in opening order.
    pub(crate) fn numbers(&self, workbook: u64) -> Vec<u32> {
        self.numbers.borrow().get(&workbook).cloned().unwrap_or_else(|| vec![1])
    }
    /// `NewWindow`: a new window of `workbook`, which becomes its active one. Returns its number.
    pub(crate) fn open(&self, workbook: u64) -> u32 {
        // The new window starts from what the workbook's active window shows.
        let source = WindowId { workbook, number: self.active(workbook) };
        let copy = self.views.borrow().get(&source).map(|cell| cell.borrow().clone());
        let mut numbers = self.numbers.borrow_mut();
        let held = numbers.entry(workbook).or_insert_with(|| vec![1]);
        let number = held.iter().copied().max().unwrap_or(0) + 1;
        if let Some(copy) = copy {
            self.views.borrow_mut().insert(WindowId { workbook, number }, std::rc::Rc::new(RefCell::new(copy)));
        }
        // ... and with the selection that window holds.
        let selected = self.selections.borrow().get(&source).map(|cell| cell.borrow().clone());
        if let Some(selected) = selected {
            self.selections.borrow_mut().insert(WindowId { workbook, number }, std::rc::Rc::new(RefCell::new(selected)));
        }
        held.push(number);
        self.active.borrow_mut().insert(workbook, number);
        number
    }
    /// `Window.Close`: drop the window and its record. The workbook's last window is not closed here.
    pub(crate) fn close(&self, id: WindowId) -> bool {
        let mut numbers = self.numbers.borrow_mut();
        let held = numbers.entry(id.workbook).or_insert_with(|| vec![1]);
        if held.len() < 2 || !held.contains(&id.number) {
            return false;
        }
        held.retain(|n| *n != id.number);
        self.windows.borrow_mut().remove(&id);
        self.selections.borrow_mut().remove(&id);
        self.views.borrow_mut().remove(&id);
        let mut active = self.active.borrow_mut();
        if active.get(&id.workbook) == Some(&id.number) {
            active.insert(id.workbook, held[0]);
        }
        true
    }
    /// The number of the window of `workbook` that `ActiveWindow` answers.
    pub(crate) fn active(&self, workbook: u64) -> u32 {
        self.active.borrow().get(&workbook).copied().unwrap_or_else(|| self.numbers(workbook)[0])
    }
    pub(crate) fn set_active(&self, id: WindowId) {
        self.active.borrow_mut().insert(id.workbook, id.number);
    }
    /// Whether `id` names a window that is open.
    pub(crate) fn exists(&self, id: WindowId) -> bool {
        self.numbers(id.workbook).contains(&id.number)
    }
    /// Whether the workbook has this window and no other.
    pub(crate) fn is_last(&self, id: WindowId) -> bool {
        self.numbers(id.workbook) == [id.number]
    }
    /// A tab leaving the workbook or becoming hidden leaves every live group. A snapshot
    /// already held by a caller still names the sheets that were selected at the time.
    pub(crate) fn retain_visible_tabs(&self, workbook: u64, model: &crate::ModelRoot) {
        for (window, cell) in self.selections.borrow().iter() {
            if window.workbook != workbook || cell.borrow().grouped.is_empty() {
                continue;
            }
            let mut state = cell.borrow_mut();
            state.grouped.retain(|&id| {
                model.sheet_by_id(id).is_some_and(|tab| tab.visibility() == calc_doc_model::SheetVisibility::Visible)
            });
            if state.grouped.len() < 2 {
                state.grouped.clear();
            }
        }
    }

    /// A workbook closed: its windows and their records go with it.
    pub(crate) fn forget(&self, workbook: u64) {
        self.numbers.borrow_mut().remove(&workbook);
        self.active.borrow_mut().remove(&workbook);
        self.windows.borrow_mut().retain(|id, _| id.workbook != workbook);
        self.selections.borrow_mut().retain(|id, _| id.workbook != workbook);
        self.views.borrow_mut().retain(|id, _| id.workbook != workbook);
    }
}

/// What a window holds of the selection: the current one and the one each sheet last held while another
/// sheet was active (`Worksheet.Select` and `Activate` bring a sheet back with its own selection, as Excel does).
#[derive(Default, Clone)]
pub(crate) struct SelectionState {
    pub current: crate::Selection,
    /// Empty for a single tab. The active sheet is a member of every nonempty group.
    pub grouped: BTreeSet<SheetId>,
    pub chart: Option<calc_doc_model::value::SheetId>,
    pub embedded_chart: Option<(calc_doc_model::value::SheetId, String)>,
    pub remembered: std::collections::BTreeMap<calc_doc_model::value::SheetId, crate::Selection>,
}

impl SelectionState {
    pub(crate) fn sheet(&self) -> Option<calc_doc_model::value::SheetId> {
        self.chart
            .or_else(|| self.current.active.map(|at| at.sheet()))
            .or_else(|| self.current.areas.first().map(|area| area.sheet()))
    }

    pub(crate) fn set(
        &mut self,
        selection: crate::Selection,
        chart: Option<calc_doc_model::value::SheetId>,
    ) -> bool {
        let had_embedded_chart = self.embedded_chart.take().is_some();
        if self.current == selection && self.chart == chart {
            return had_embedded_chart;
        }
        if let Some(at) = self.current.active
            && !self.current.areas.is_empty()
        {
            self.remembered.insert(at.sheet(), std::mem::take(&mut self.current));
        }
        self.current = selection;
        self.chart = chart;
        if !self.sheet().is_some_and(|sheet| self.grouped.contains(&sheet)) {
            self.grouped.clear();
        }
        true
    }

    /// Read the live group in workbook order. A retained SelectedSheets collection instead
    /// keeps the snapshot it took here, even if a member is subsequently deleted.
    pub(crate) fn selected_tabs(&self, active: SheetId, model: &crate::ModelRoot) -> Vec<SheetId> {
        if !self.grouped.contains(&active) {
            return vec![active];
        }
        model.sheets().iter()
            .filter(|tab| self.grouped.contains(&tab.id()) && tab.visibility() == calc_doc_model::SheetVisibility::Visible)
            .map(calc_doc_model::SheetEntry::id)
            .collect()
    }

    /// Nothing was ever selected in it.
    pub(crate) fn is_unset(&self) -> bool {
        self.current == crate::Selection::default()
            && self.grouped.is_empty()
            && self.chart.is_none()
            && self.embedded_chart.is_none()
            && self.remembered.is_empty()
    }
}

/// One window's selection state as a session shows it ([`crate::HostSession::exchange_window_view`]).
pub struct WindowView(pub(crate) SelectionCell);

/// The shared handle to one window's selection state: the session reads and writes it, the table owns it.
pub(crate) type SelectionCell = std::rc::Rc<RefCell<SelectionState>>;

/// What one window holds of each sheet's view: the scroll, zoom and display settings set on it.
pub(crate) type ViewCell = std::rc::Rc<RefCell<std::collections::BTreeMap<calc_doc_model::value::SheetId, crate::state::SheetViewOverride>>>;
