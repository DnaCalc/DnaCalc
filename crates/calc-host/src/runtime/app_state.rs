//! Application-scoped state (HOST_LAYERS 5.4, dc-0dh68): what Excel keeps once per application,
//! not once per workbook or per object-model caller. One `AppState` belongs to each [`HostRuntime`],
//! so a macro's `Application.StatusBar` is the value a COM client reads, and two runtimes never
//! share it.
//!
//! [`HostRuntime`]: crate::automation::HostRuntime
use crate::automation::{clipboard, find, object_clipboard};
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

/// `Application.MultiThreadedCalculation`: Enabled, ThreadMode and the manual ThreadCount.
#[derive(Clone, Copy)]
pub(crate) struct MultiThreaded {
    pub enabled: bool,
    /// xlThreadModeManual, not xlThreadModeAutomatic.
    pub manual: bool,
    pub count: i32,
}

impl MultiThreaded {
    fn processors() -> i32 {
        static PROCESSORS: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
        *PROCESSORS.get_or_init(|| {
            std::thread::available_parallelism().map_or(1, |n| i32::try_from(n.get()).unwrap_or(i32::MAX))
        })
    }

    /// What `ThreadCount` answers: one when it is off, the PC's processors in automatic mode.
    pub fn thread_count(self) -> i32 {
        match self {
            Self { enabled: false, .. } => 1,
            Self { manual: true, count, .. } => count,
            _ => Self::processors(),
        }
    }

    /// The threads a recalculation uses: never more than the PC has processors, and in automatic mode at most
    /// eight, since sixteen were no faster than eight on a PC with eight cores (dc-dxm).
    pub fn calculation_threads(self) -> usize {
        let most = if self.manual { Self::processors() } else { Self::processors().min(8) };
        usize::try_from(self.thread_count().min(most)).unwrap_or(1).max(1)
    }
}

pub(crate) struct AppState {
    /// `Application.ScreenUpdating`: a flag the application holds; no renderer is attached here.
    pub screen_updating: Rc<Cell<bool>>,
    /// `Application.MultiThreadedCalculation`, for every workbook of the application; sessions share this cell.
    pub multithreaded: Rc<Cell<MultiThreaded>>,
    /// `Application.EnableEvents`: one switch for every workbook of the application; sessions share this cell.
    pub enable_events: Rc<Cell<bool>>,
    /// `Application.Calculation`: one mode for every workbook of the application (dc-6jt0v); sessions share this cell.
    /// `None` while no workbook is open.
    pub calculation: Rc<Cell<Option<calc_doc::CalcMode>>>,
    /// The mode when the last open workbook closed, which a new workbook takes.
    pub last_calculation: Cell<Option<calc_doc::CalcMode>>,
    /// The empty workbook the application started with, while it is open.
    pub started_with: Cell<Option<u64>>,
    /// `Application.DisplayAlerts`: a flag the application holds; no dialog is shown here.
    pub display_alerts: Cell<bool>,
    /// Whether macros can end the program ([`crate::automation::HostRuntime::let_macros_quit`]).
    pub(super) can_quit: Cell<bool>,
    /// `Application.Quit` was called: whether the person is asked about changed workbooks.
    pub(super) quit_asked: Cell<Option<bool>>,
    /// The workbooks whose own macros closed them, and whether the person is asked about their changes.
    pub(super) closes_asked: RefCell<Vec<(u64, bool)>>,
    /// The workbooks that an add-in or another program closed while they were in use, where this program closes them
    /// afterwards ([`crate::automation::HostRuntime::close_for_programs_later`]).
    pub(super) closes_by_programs: RefCell<Option<Vec<u64>>>,
    /// `Application.EnableCancelKey`: an active macro's setting. Idle Excel reads xlInterrupt.
    pub(crate) cancel_key: Cell<Option<CancelKey>>,
    /// `Application.StatusBar`: the text set, or None for the default status.
    pub status_bar: RefCell<Option<String>>,
    /// The main application's custom caption, or the default title.
    pub caption: RefCell<Option<calc_value::ExcelText>>,
    /// What tables do by themselves after an entry; sessions share this cell.
    pub table_typing: Rc<Cell<crate::TableTyping>>,
    /// `Application.UserName`: the author of new notes.
    pub user_name: RefCell<String>,
    /// The custom lists programs added (`Application.AddCustomList`), after Excel's own four.
    pub custom_lists: RefCell<Vec<Vec<String>>>,
    /// The program shows its own file dialogs for macros.
    pub file_dialogs_shown: Cell<bool>,
    /// The add-ins that the program lists, and those that macros added to them.
    pub addin_source: RefCell<Option<crate::automation::AddinSource>>,
    pub added_addins: RefCell<Vec<crate::automation::KnownAddin>>,
    /// `Application.RecentFiles`.
    pub recent_files: RefCell<crate::automation::RecentFiles>,
    /// Application properties that only a window would show, as a program set them: they read back and do nothing else.
    pub kept: RefCell<BTreeMap<crate::automation::kept::KeptKey, calc_object_model::AutoValue>>,
    /// The `Sort` objects a program has filled in.
    pub sorts: RefCell<BTreeMap<crate::automation::sort_object::SortHome, crate::automation::sort_object::SortState>>,
    /// Rows and columns a program asked to split off by window and sheet, until it freezes them.
    pub asked_splits: RefCell<BTreeMap<(u64, u32, calc_value::SheetId), (u32, u32)>>,
    /// `Application.FileDialog`, by its type.
    pub file_dialogs: RefCell<BTreeMap<i32, crate::automation::small_objects::PickerState>>,
    /// The sheets that were last protected with `UserInterfaceOnly`, which the next `Protect` keeps where it leaves it out.
    pub person_only: RefCell<std::collections::BTreeSet<(u64, calc_value::SheetId)>>,
    /// The queries that macros asked for, by workbook and name; an object holds its place here.
    pub queries: RefCell<Vec<(u64, String)>>,
    /// What macros publish as web pages; an object holds its place here.
    pub published: RefCell<Vec<crate::automation::web_publishing::Published>>,
    /// The sheets that one workbook sends to another, while the other takes them in.
    pub arriving: RefCell<Option<crate::automation::sheets_between::Arriving>>,
    /// The custom XML items a program has opened as trees, by workbook and item ID.
    pub custom_xml: RefCell<BTreeMap<(u64, String), crate::automation::custom_xml::OpenItem>>,
    /// The macros of the workbooks as macros read and change them, and whether a person allows that.
    pub macro_code: RefCell<BTreeMap<u64, crate::automation::macro_code::OpenCode>>,
    pub macro_code_access: Cell<bool>,
    pub next_module: Cell<u32>,
    /// What macros did with the windows of the VBA editor.
    pub editor: RefCell<crate::automation::macro_editor::Editor>,
    /// The workbooks whose macros a macro has changed.
    pub changed_code: RefCell<BTreeMap<u64, crate::automation::books::ChangedCode>>,
    /// Whether one of them has changed since its macros were last made to run.
    pub code_waits: Cell<bool>,
    /// A page shows the workbooks and presses the keys that macros send.
    pub takes_keys: Cell<bool>,
    pub ribbon: crate::automation::RibbonState,
    /// The keys and commands that macros sent and no page took yet.
    pub sent_keys: RefCell<Vec<crate::automation::Sent>>,
    /// What the last member call changed of its arguments.
    pub changed_arguments: RefCell<Vec<(usize, calc_object_model::AutoValue)>>,
    /// The shape or Forms control a program selected (`Shape.Select`), with its workbook and sheet, until cells are selected.
    /// The part of a chart that took the place of another, by workbook and the other part.
    pub renewed_charts: RefCell<BTreeMap<(u64, String), String>>,
    pub selected_drawing: RefCell<Option<(u64, calc_value::SheetId, calc_object_model::ObjectRef)>>,
    /// The slicer caches that programs added and that no slicer uses yet, with their workbook.
    pub new_slicer_caches: RefCell<Vec<(u64, crate::automation::slicer_objects::HeldCache)>>,
    /// The header pictures whose image a program took away: they still have an empty file name.
    pub emptied_pictures: RefCell<Vec<calc_object_model::ObjectKey>>,
    /// The freeforms that programs are building, by their number: points on the sheet, in points.
    pub freeforms: RefCell<Vec<Vec<crate::automation::freeforms::Segment>>>,
    /// What `Application.FindFormat` and `ReplaceFormat` ask for, in the order it was asked: the part, the member and its
    /// value.
    pub sought_formats: RefCell<[Vec<(calc_object_model::SoughtPart, String, calc_object_model::AutoValue)>; 2]>,
    /// `Range.ID`, which Excel does not save.
    pub range_ids: RefCell<BTreeMap<(u64, calc_value::CellKey), String>>,
    /// `Application.ReferenceStyle`: the coordinate notation used by the workbook display.
    pub reference_style: Cell<ReferenceStyle>,
    pub mouse_pointer: Cell<MousePointer>,
    /// Whether the worksheet highlights the active cell's row and column.
    pub focus_cell: Cell<bool>,
    /// `Application.DefaultFilePath` assigned in this application; `None` falls back to the host.
    pub default_file_path: Rc<RefCell<Option<String>>>,
    /// The application's regional settings ([`crate::HostOptions::regional`]), from the workbook last bound to it.
    pub regional: RefCell<crate::HostOptions>,
    /// `Application.UseSystemSeparators`, `DecimalSeparator` and `ThousandsSeparator`.
    pub separators: RefCell<super::separators::Separators>,
    /// The settings `Range.Find` saves for the next call and for FindNext / FindPrevious.
    pub find: RefCell<find::FindState>,
    /// What the last Range.Copy or Range.Cut without a Destination left (dc-oxh8w.15): the marked copy.
    pub clipboard: RefCell<Option<clipboard::Clip>>,
    /// What a page put on the system clipboard last. `None` from a new Copy or Cut until its page has written it.
    pub written: RefCell<Option<super::feed::WrittenCopy>>,
    /// What the last Copy or Cut of a drawing object left, until cells are copied.
    pub copied_objects: RefCell<Option<object_clipboard::CopiedObjects>>,
    /// The areas the last `Application.Goto` selected, with the workbook that holds them: `Goto` without a Reference
    /// returns to them (dc-oxh8w.49). One per application, as Excel's is.
    pub last_goto: RefCell<Option<(u64, calc_func::StoredReference)>>,
    /// What was selected before the last times `Goto` went somewhere: workbook, sheet and address, the latest first.
    pub previous: RefCell<Vec<(String, String, String)>>,
    /// `Application.AutomationSecurity`, an MsoAutomationSecurity. At 3, force disable, what a macro opens runs no macros of
    /// its own. The other two let nothing run that the person's own choice does not.
    pub automation_security: Cell<i32>,
    /// The workbooks that a macro opened so.
    pub opened_without_macros: RefCell<std::collections::BTreeSet<u64>>,
    /// The ranges people may change that got another title while a macro held them: the workbook, the sheet and the title
    /// before, and the one since.
    pub retitled_ranges: RefCell<Vec<((u64, calc_value::SheetId, String), String)>>,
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
            multithreaded: Rc::new(Cell::new(MultiThreaded { enabled: true, manual: false, count: 1 })),
            enable_events: Rc::new(Cell::new(true)),
            calculation: Rc::default(),
            last_calculation: Cell::default(),
            started_with: Cell::default(),
            display_alerts: Cell::new(true),
            can_quit: Cell::new(false),
            quit_asked: Cell::new(None),
            closes_asked: RefCell::default(),
            closes_by_programs: RefCell::default(),
            cancel_key: Cell::new(None),
            status_bar: RefCell::new(None),
            caption: RefCell::default(),
            table_typing: Rc::default(),
            user_name: RefCell::new("User".into()),
            custom_lists: RefCell::default(),
            file_dialogs_shown: Cell::default(),
            addin_source: RefCell::default(),
            added_addins: RefCell::default(),
            recent_files: RefCell::default(),
            kept: RefCell::default(),
            sorts: RefCell::default(),
            asked_splits: RefCell::default(),
            file_dialogs: RefCell::default(),
            person_only: RefCell::default(),
            queries: RefCell::default(),
            published: RefCell::default(),
            arriving: RefCell::default(),
            custom_xml: RefCell::default(),
            macro_code: RefCell::default(),
            macro_code_access: Cell::new(false),
            next_module: Cell::new(0),
            editor: RefCell::default(),
            changed_code: RefCell::default(),
            code_waits: Cell::new(false),
            takes_keys: Cell::new(false),
            ribbon: Default::default(),
            sent_keys: RefCell::default(),
            changed_arguments: RefCell::default(),
            range_ids: RefCell::default(),
            renewed_charts: RefCell::default(),
            selected_drawing: RefCell::default(),
            new_slicer_caches: RefCell::default(),
            freeforms: RefCell::default(),
            emptied_pictures: RefCell::default(),
            sought_formats: RefCell::default(),
            reference_style: Cell::new(ReferenceStyle::A1),
            mouse_pointer: Cell::new(MousePointer::Default),
            focus_cell: Cell::new(false),
            default_file_path: Rc::default(),
            regional: RefCell::default(),
            separators: RefCell::default(),
            find: RefCell::default(),
            clipboard: RefCell::new(None),
            written: RefCell::new(None),
            copied_objects: RefCell::new(None),
            last_goto: RefCell::new(None),
            previous: RefCell::new(Vec::new()),
            automation_security: Cell::new(1),
            opened_without_macros: RefCell::default(),
            retitled_ranges: RefCell::new(Vec::new()),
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
