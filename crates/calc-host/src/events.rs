//! Workbook event positions. The runtime owns handler selection and project state;
//! the host supplies committed authored inputs and completed calculation views.
use crate::{
    BeforeSaveOutcome, CellEdit, CellInput, CommandIngress, CommandReceipt, HostProgress,
    HostSession, HostState, SaveOperation,
};
use calc_func::{ReferenceHandles, StoredReference};
use calc_value::{CellKey, GridArea, ReferenceLike, SheetId};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    rc::Rc,
};

/// The workbook event associated with a delivery failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkbookEvent {
    /// The application announced that the workbook opened.
    Open,
    /// A committed command wrote worksheet inputs.
    WorksheetChange {
        /// Worksheet containing the input writes.
        sheet: SheetId,
        /// Areas written by the command on this worksheet.
        target: Vec<GridArea>,
    },
    /// A scheduled Application.OnTime callback failed.
    ScheduledMacro,
    /// A successful calculation evaluated formulas or was explicitly requested.
    AfterCalculate,
    /// The worksheet selection changed.
    SelectionChanged {
        /// Worksheet containing the selection.
        sheet: SheetId,
        /// Areas in the new selection.
        target: Vec<GridArea>,
    },
    /// A completed calculation published values on a worksheet.
    WorksheetCalculate {
        /// Worksheet that published calculated values.
        sheet: SheetId,
    },
    /// The session was preparing to save the workbook.
    BeforeSave {
        /// Requested save operation.
        operation: SaveOperation,
    },
    /// A document event raised by a host action other than a cell write or calculation.
    Document(DocumentEvent),
}

/// Excel document events raised from the host action that causes them (dc-oxh8w.27).
/// The runtime delivers each to the sheet's module first, then to the workbook's, as Excel
/// does for events at two levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentEvent {
    /// A save finished; `success` is false when it failed after BeforeSave allowed it.
    AfterSave {
        /// Whether the save succeeded.
        success: bool,
    },
    /// The workbook is closing; a handler may cancel it.
    BeforeClose,
    /// The workbook is about to print; a handler may cancel it.
    BeforePrint,
    /// A worksheet cell was double-clicked; a handler may cancel its default action.
    BeforeDoubleClick {
        /// Cell nearest the double-click.
        at: CellKey,
    },
    /// Cells of a worksheet were right-clicked; a handler may keep the menu from opening.
    BeforeRightClick {
        /// What is selected by then: the cell under the pointer, or the selection around it.
        areas: Vec<GridArea>,
    },
    /// A person followed the link of a cell; its page or place is already shown.
    FollowHyperlink {
        /// The cell with the link.
        at: CellKey,
    },
    /// Something happened to a chart of a worksheet. (dc-3zb90)
    Chart {
        /// Its sheet.
        sheet: SheetId,
        /// Its part.
        part: String,
        /// What happened.
        event: ChartEvent,
    },
    /// A macro refreshes a query table. A handler may cancel it before. (dc-3zb90)
    QueryTable {
        /// Its sheet.
        sheet: SheetId,
        /// Its key ([`calc_doc::QueryTable`]).
        key: u32,
        /// Afterwards, whether the data came. `None` before.
        success: Option<bool>,
    },
    /// A person or a macro pressed a button of a command bar, or chose in one of its boxes.
    BarPressed {
        /// The control ([`ObjectKey::Host`](calc_object_model::ObjectKey::Host)).
        control: u64,
        /// It has a macro too, which a handler may keep from running.
        decides: bool,
    },
    /// A reference was added to a VBA project, or is about to be taken away.
    Reference {
        /// The workbook of the project.
        workbook: u64,
        /// The name of the library or project.
        name: String,
        /// Whether it came.
        added: bool,
    },
    /// A worksheet or chart sheet was added.
    NewSheet {
        /// The new sheet.
        sheet: SheetId,
    },
    /// A sheet stopped being the active sheet.
    SheetDeactivate {
        /// The sheet that was left.
        sheet: SheetId,
    },
    /// A sheet became the active sheet.
    SheetActivate {
        /// The sheet that was entered.
        sheet: SheetId,
    },
    /// Two windows of the same workbook exchanged activation.
    WindowActivation {
        /// The window receiving the notification.
        window: u32,
        /// True for the incoming window, false for the outgoing window.
        active: bool,
        /// As in [`DocumentEvent::WorkbookActivation`].
        told: bool,
    },
    /// The workbook was made new and not opened from a file.
    NewWorkbook,
    /// The application's active workbook changed: this one was left, or is the active one now.
    WorkbookActivation {
        /// True for the incoming workbook, false for the outgoing one.
        active: bool,
        /// The workbook's own project was told as it opened, so only the application's listeners are.
        told: bool,
    },
}

impl DocumentEvent {
    /// An event of Office or of the VBA editor, which comes with `EnableEvents = False` too.
    pub fn is_of_office(&self) -> bool {
        matches!(self, Self::BarPressed { .. } | Self::Reference { .. })
    }
}

/// An event of a chart ([`DocumentEvent::Chart`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartEvent {
    /// It became the chart that a person or a macro works on.
    Activate,
    /// It was that chart until now.
    Deactivate,
    /// Another part of it is selected: its `XlChartItem` and the two numbers that say which one.
    Select([i32; 3]),
    /// It has another size.
    Resize,
}

impl ChartEvent {
    /// The name of the event, and its arguments.
    pub fn parts(&self) -> (&'static str, &[i32]) {
        match self {
            Self::Activate => ("Activate", &[]),
            Self::Deactivate => ("Deactivate", &[]),
            Self::Select(element) => ("Select", element),
            Self::Resize => ("Resize", &[]),
        }
    }
}

/// `xlChartArea`, which is selected in a chart that was never worked on.
const CHART_AREA: [i32; 3] = [2, 0, 0];

/// One registered owner. It supplies runtime-wired document sources, not handler names.
/// The session lends exclusive authority during each synchronous callback. A nested
/// command completes its transaction, calculation and events before the caller resumes.
/// BeforeSave may also return an authored batch for the existing pre-pin route.
pub trait WorkbookEventHandler {
    /// Update the runtime workbook name, even while event delivery is disabled.
    fn file_identity_changed(&self, _name: &str) {}
    /// Refresh runtime context from the current session.
    fn context_changed(&self, _session: &HostSession) {}
    /// Handle the open announcement for the admitted project.
    fn workbook_open(&self, _session: &mut HostSession) -> Result<(), String> {
        Ok(())
    }
    /// Handle committed input writes to one sheet.
    fn worksheet_change(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        target: &[GridArea],
    ) -> Result<(), String>;
    /// Handle a sheet that published values in a completed calculation.
    fn worksheet_calculate(&self, session: &mut HostSession, sheet: SheetId) -> Result<(), String>;
    /// Handle the new selection areas on a worksheet.
    fn selection_changed(
        &self,
        _session: &mut HostSession,
        _sheet: SheetId,
        _target: &[GridArea],
    ) -> Result<(), String> {
        Ok(())
    }
    /// Whether [`Self::document_event`] has a handler of double clicks, or of right clicks.
    fn hears_clicks(&self, _right: bool) -> bool {
        true
    }
    /// Whether [`Self::document_event`] has a handler of followed links.
    fn hears_links(&self) -> bool {
        true
    }
    /// Tell the project's own listeners to the application that a calculation ended.
    fn after_calculate(&self, _session: &mut HostSession) -> Result<(), String> {
        Ok(())
    }
    /// Handle a document event; return true to cancel its default action when supported.
    fn document_event(
        &self,
        _session: &mut HostSession,
        _event: &DocumentEvent,
    ) -> Result<bool, String> {
        Ok(false)
    }
    /// Return the save outcome, including any edits to apply before pinning the revision.
    fn before_save(
        &self,
        session: &mut HostSession,
        operation: SaveOperation,
    ) -> Result<BeforeSaveOutcome, String>;
    /// Put the state of the workbook's running ActiveX controls where a save takes it from
    /// ([`HostSession::set_active_x_state`]).
    fn keep_controls(&self, _session: &mut HostSession) {}
    /// A macro inserted or deleted rows or columns, or gave a sheet or a name another name, and goes on: tell the running ActiveX controls where their linked
    /// cells are now. Also while events are off.
    fn cells_moved(&self, _session: &mut HostSession) {}
    /// Rows or columns of `sheets` are about to go in or out, or to get another size: take note of the cells under the running ActiveX controls that
    /// code moved, which know only their points.
    fn rows_will_move(&self, _session: &mut HostSession, _sheets: &[SheetId]) {}
    /// They did, or the edit was refused: put those controls where their cells went.
    fn rows_have_moved(&self, _session: &mut HostSession) {}
    /// Whether the event just delivered waits at a question to the person. The session keeps it with the
    /// events after it, and delivers it again after [`Self::resume`] ([`HostSession::resume_events`]).
    fn paused(&self) -> bool {
        false
    }
    /// The next event delivered is the last one that paused, which goes on where it stopped.
    fn resume(&self) {}
}

/// A projection observes the same committed events after the owning VBA handler.
/// Callbacks borrow the session only for their duration; they must not retain its address.
///
/// # Examples
///
/// ```
/// use std::{cell::Cell, rc::Rc, sync::Arc};
///
/// use calc_host::{
///     HostOptions, HostSession, MemorySource, OpenPolicy, WorkbookEventObserver, blank_package,
/// };
///
/// #[derive(Default)]
/// struct Opens(Cell<u32>);
///
/// impl WorkbookEventObserver for Opens {
///     fn workbook_open(&self, _: &mut HostSession) -> Result<(), String> {
///         self.0.set(self.0.get() + 1);
///         Ok(())
///     }
/// }
///
/// let mut book = HostSession::open(
///     Arc::new(MemorySource::new(blank_package())),
///     &OpenPolicy::default(),
///     HostOptions::default(),
/// ).unwrap();
/// let observer = Rc::new(Opens::default());
/// let registration = book.add_workbook_event_observer(observer.clone());
/// book.notify_workbook_open();
/// assert_eq!(observer.0.get(), 1);
/// assert!(book.remove_workbook_event_observer(registration));
/// ```
pub trait WorkbookEventObserver {
    /// Bind to the current session context, including on initial registration.
    fn context_changed(&self, _session: &HostSession) {}
    /// Observe the application open announcement.
    fn workbook_open(&self, _session: &mut HostSession) -> Result<(), String> {
        Ok(())
    }
    /// Observe the new selection areas on a worksheet.
    fn selection_changed(
        &self,
        _session: &mut HostSession,
        _sheet: SheetId,
        _target: &[GridArea],
    ) -> Result<(), String> {
        Ok(())
    }
    /// Whether [`Self::document_event`] may do something at a double click, or at a right click.
    fn hears_clicks(&self, _right: bool) -> bool {
        false
    }
    /// Whether [`Self::document_event`] may do something when a link is followed.
    fn hears_links(&self) -> bool {
        false
    }
    /// Observe a document event after the owning handler and take part in cancellation.
    fn document_event(
        &self,
        _session: &mut HostSession,
        _event: &DocumentEvent,
        _cancel: &mut bool,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Observe the requested save and set the shared cancel flag to request cancellation.
    fn before_save(
        &self,
        _session: &mut HostSession,
        _operation: SaveOperation,
        _cancel: &mut bool,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Observe committed input writes after the owning handler.
    fn worksheet_change(
        &self,
        _session: &mut HostSession,
        _sheet: SheetId,
        _target: &[GridArea],
    ) -> Result<(), String> {
        Ok(())
    }
    /// A sheet that calculated in a completed calculation command, after the owning VBA
    /// handler and before `after_calculate` (Excel's AppEvents SheetCalculate).
    fn worksheet_calculate(
        &self,
        _session: &mut HostSession,
        _sheet: SheetId,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Observe successful completion after any worksheet calculation callbacks.
    fn after_calculate(&self, _session: &mut HostSession) -> Result<(), String> {
        Ok(())
    }
}

/// How many calculations ended since the last [`HostSession::take_calculation_endings`]: what an
/// add-in hears that registered a function with the C API's `xlEventRegister`.
///
/// Excel tells it of Calculate Now, a full calculation, an automatic one after an edit and one
/// after new live data, and not of `Application.Calculate`, `Worksheet.Calculate` and
/// `Range.Calculate` (docs/architecture/ASYNC_IN_CELLS.md 2.1 and 3.4.2), which aren't counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CalculationEndings {
    /// Calculations that were interrupted. Excel tells such a one twice: cancelled, then ended.
    pub cancelled: u64,
    /// Calculations that ran to their end.
    pub completed: u64,
}

impl CalculationEndings {
    /// Whether there is nothing to tell.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A callback error or an event delivery refusal recorded by the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookEventFailure {
    /// Sequence number assigned in failure recording order.
    pub sequence: u64,
    /// Authored revision current when the session recorded the failure.
    pub revision: calc_doc_model::AuthoredRevision,
    /// Event whose delivery failed or was refused.
    pub event: WorkbookEvent,
    /// Diagnostic text supplied by the callback or session.
    pub reason: String,
}

/// A bounded report of event failures and the number of older entries dropped.
#[derive(Debug, Default)]
pub struct WorkbookEventFailures {
    /// Retained failures in recording order, oldest first.
    pub failures: Vec<WorkbookEventFailure>,
    /// Older undrained failures omitted from the bounded queue, never counted as successes.
    pub omitted: u64,
}

/// A session-local registration ID for removing a workbook event observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorkbookEventObserverId(u64);

/// Why a value a macro read is not a plain calculated or authored value (dc-oxh8w.38).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ObservedProvenance {
    /// The cell holds the value loaded from the file; no calculation produced it.
    FileCache,
    /// The cell's last value is stale: its inputs changed and it has not been recalculated.
    Stale,
    /// The calculation read an external link.
    ExternalLink,
    /// The calculation was held by a circular-reference rule.
    CircularHeld,
    /// The calculation read an imported or boundary cache, or carries observations.
    CachedInputs,
    /// The calculation carries no stamp certifying its reads.
    Uncertified,
}

/// A macro or event read of a cell whose value is a cache or uncertified. The read is admitted,
/// as Excel returns the loaded cache; the record keeps its provenance traceable.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct MacroObservation {
    /// The cell read.
    pub at: calc_value::CellKey,
    /// Why its value is not a plain calculated value.
    pub provenance: ObservedProvenance,
}

#[derive(Default)]
struct ObservationTags {
    ids: std::collections::HashMap<MacroObservation, std::num::NonZeroU32>,
    sources: std::collections::HashMap<std::num::NonZeroU32, MacroObservation>,
}

thread_local! {
    static NEXT_OBSERVATION_TAG: Cell<u32> = const { Cell::new(0) };
}

pub(crate) struct EntryUndo {
    at: CellKey,
    expected: Option<CellInput>,
    restore: Vec<CellEdit>,
    references: Rc<dyn ReferenceHandles>,
    reference: StoredReference,
}

impl EntryUndo {
    pub(crate) fn for_entry(
        host: &HostState,
        forward: &[CellEdit],
        inverse: &Result<crate::history::Inverse, crate::history::Irreversible>,
    ) -> Option<Self> {
        let (at, expected) = match forward {
            [CellEdit::Set { at, input }] => (*at, Some(input.clone())),
            [CellEdit::Clear { area }] if area.cell_count() == 1 => (area.first(), None),
            _ => return None,
        };
        let Ok(crate::history::Inverse::Edits(restore)) = inverse else {
            return None;
        };
        let area = GridArea::cell(at);
        if !restore.iter().all(|edit| match edit {
            CellEdit::Set { at: edited, .. } => *edited == at,
            CellEdit::Clear { area: edited } => *edited == area,
            _ => false,
        }) {
            return None;
        }
        // A handler can move or delete the target before asking to undo it.
        let references = host.reference_view();
        let range = ReferenceLike::from_areas(vec![area]).ok()?;
        let reference = references.retain(&range).ok()?;
        Some(Self {
            at,
            expected,
            restore: restore.clone(),
            references,
            reference,
        })
    }
}

impl Drop for EntryUndo {
    fn drop(&mut self) {
        self.references.release(&self.reference);
    }
}

struct WorksheetChange {
    areas: Vec<GridArea>,
    entry: Option<EntryUndo>,
}

struct DeferredCalculation {
    sheets: BTreeSet<SheetId>,
    after_calculate: bool,
    pending_changes: Vec<WorksheetChange>,
}

/// One event the session tells its owner, then its observers.
enum Notice {
    Open { observers: bool },
    Change { sheet: SheetId, target: Vec<GridArea>, active: ActiveChange },
    Selection { sheet: SheetId, target: Vec<GridArea> },
    Calculate { sheet: SheetId },
    AfterCalculate,
    /// A document event that nobody can cancel, or a macro's `BeforePrint`.
    Document(DocumentEvent),
}

impl Notice {
    fn event(&self) -> WorkbookEvent {
        match self {
            Self::Open { .. } => WorkbookEvent::Open,
            Self::Change { sheet, target, .. } => WorkbookEvent::WorksheetChange { sheet: *sheet, target: target.clone() },
            Self::Selection { sheet, target } => WorkbookEvent::SelectionChanged { sheet: *sheet, target: target.clone() },
            Self::Calculate { sheet } => WorkbookEvent::WorksheetCalculate { sheet: *sheet },
            Self::AfterCalculate => WorkbookEvent::AfterCalculate,
            Self::Document(event) => WorkbookEvent::Document(event.clone()),
        }
    }
}

/// A press of the mouse that selects. Excel moves the selection at once, but raises nothing before the button is up: then
/// the Change of an entry that the press ended, and one SelectionChange, or the sheet's Deactivate and Activate
/// (16.0.20729, with a real mouse).
struct Press {
    before: crate::Selection,
    waiting: VecDeque<Notice>,
    /// The button is up. What waits goes out once an entry's calculation has ended.
    released: bool,
}

struct ActiveChange {
    ingress: CommandIngress,
    entry: Option<EntryUndo>,
    discard_history: bool,
}

/// Which events of a calculation Excel does not raise, because a macro asked for cells that were up to date.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Unheard {
    #[default]
    Nothing,
    /// `Range.Calculate`: no SheetCalculate.
    Sheets,
    /// `Worksheet.Calculate`: no AfterCalculate either.
    All,
}

pub(crate) enum UndoChange {
    Restore(Vec<CellEdit>),
    Unavailable,
    Unsupported,
}

pub(crate) struct WorkbookEventState {
    pub(crate) observations: std::cell::RefCell<VecDeque<MacroObservation>>,
    // Retained values may outlive a drain of the observation report.
    observation_tags: std::cell::RefCell<ObservationTags>,
    owner: Option<Rc<dyn WorkbookEventHandler>>,
    owner_registration: Option<Rc<()>>,
    observers: BTreeMap<WorkbookEventObserverId, Rc<dyn WorkbookEventObserver>>,
    application_observer: Option<WorkbookEventObserverId>,
    vba_application_observer: Option<WorkbookEventObserverId>,
    next_observer: u64,
    /// `Application.EnableEvents`: the runtime's cell once the session joins one; one value for every workbook.
    enabled: std::cell::RefCell<Rc<Cell<bool>>>,
    /// Names this session's workbook to the runtime's scope table (what the switch used to be before it was shared).
    pub(crate) identity: Rc<()>,
    next: u64,
    failures: VecDeque<WorkbookEventFailure>,
    omitted: u64,
    owner_open_delivered: bool,
    observer_open_delivered: bool,
    calculation: Option<(crate::CalcCommandId, BTreeSet<SheetId>)>,
    deferred_calculations: Option<Vec<DeferredCalculation>>,
    pub(crate) unheard: Unheard,
    /// The input areas of person-entered commits whose Change waits for the automatic calculation
    /// the entry started (ww8: SheetCalculate and AfterCalculate, then SheetChange).
    pending_changes: Vec<WorksheetChange>,
    active_change: Option<ActiveChange>,
    automation_print: bool,
    /// Whether the macro's `BeforePrint` told last was cancelled.
    print_cancelled: bool,
    /// The click told last, once its handlers have ended, and whether one of them cancelled it.
    click: Option<(DocumentEvent, bool)>,
    /// The active chart as the handlers know it, and the part that was last selected in each chart.
    active_chart: Option<(SheetId, String)>,
    chart_elements: BTreeMap<(SheetId, String), [i32; 3]>,
    /// A person selects a chart, which takes more than one step: the handlers hear of the outcome.
    charts_wait: bool,
    /// An event of the running host call waits, so the call's later events queue behind it.
    holding: bool,
    /// The mouse button is down on cells, headings or a sheet tab, and what it does waits for the release.
    press: Option<Press>,
    /// The view command that runs now is a person's.
    by_person: bool,
    /// The waiting events with those behind them: one queue for each host call that raised them, innermost first.
    paused: Vec<VecDeque<Notice>>,
}
impl Default for WorkbookEventState {
    fn default() -> Self {
        Self {
            observations: Default::default(),
            observation_tags: Default::default(),
            owner: None,
            owner_registration: None,
            observers: BTreeMap::new(),
            application_observer: None,
            vba_application_observer: None,
            next_observer: 1,
            enabled: std::cell::RefCell::new(Rc::new(Cell::new(true))),
            identity: Rc::new(()),
            next: 1,
            failures: VecDeque::new(),
            omitted: 0,
            owner_open_delivered: false,
            observer_open_delivered: false,
            calculation: None,
            deferred_calculations: None,
            unheard: Unheard::Nothing,
            pending_changes: Vec::new(),
            active_change: None,
            automation_print: false,
            print_cancelled: false,
            click: None,
            active_chart: None,
            chart_elements: BTreeMap::new(),
            charts_wait: false,
            holding: false,
            press: None,
            by_person: false,
            paused: Vec::new(),
        }
    }
}
impl HostSession {
    pub(crate) fn notify_file_identity(&self, name: &str) {
        // Identity is state, so it must also update while event delivery is disabled.
        if let Some(owner) = &self.workbook_events.owner {
            owner.file_identity_changed(name);
        }
    }
    /// The application announces an open after project admission. A project admitted later
    /// can receive its own Open without replaying the already delivered projection event.
    pub fn notify_workbook_open(&mut self) {
        let notify_owner = self.workbook_events.owner.is_some()
            && !std::mem::replace(&mut self.workbook_events.owner_open_delivered, true);
        let notify_observers =
            !std::mem::replace(&mut self.workbook_events.observer_open_delivered, true);
        if notify_owner && self.event_owner().is_some() {
            self.notify(Notice::Open { observers: notify_observers });
        } else if notify_observers {
            let _ = self.notify_observers(WorkbookEvent::Open, |observer, session| observer.workbook_open(session));
        }
    }

    /// The workbook was made new, from a template or without one. Its own project hears Open, and the application's
    /// listeners NewWorkbook.
    pub fn notify_new_workbook(&mut self) {
        self.workbook_events.observer_open_delivered = true;
        if self.workbook_events.owner.is_some() {
            self.notify_workbook_open();
        }
        self.notify_document_event(DocumentEvent::NewWorkbook);
    }

    /// Deliver `notice`, or queue it behind one of the same host call that waits.
    fn notify(&mut self, notice: Notice) {
        let by_person = self.workbook_events.by_person;
        if let Some(press) = &mut self.workbook_events.press {
            match &notice {
                Notice::Change { active, .. } if active.ingress == CommandIngress::UserInterface => {
                    let selected = press.waiting.iter().position(|waiting| matches!(waiting, Notice::Selection { .. }));
                    press.waiting.insert(selected.unwrap_or(press.waiting.len()), notice);
                    return;
                }
                _ if by_person => {
                    if matches!(notice, Notice::Selection { .. }) {
                        press.waiting.retain(|waiting| !matches!(waiting, Notice::Selection { .. }));
                    }
                    press.waiting.push_back(notice);
                    return;
                }
                _ => {}
            }
        }
        if self.workbook_events.holding {
            let queue = self.workbook_events.paused.last_mut().expect("an event that waits has a queue");
            queue.push_back(notice);
        } else if let Some(paused) = self.deliver(notice, false) {
            self.workbook_events.holding = true;
            self.workbook_events.paused.push(VecDeque::from([paused]));
        }
    }

    /// The mouse button went down on what it selects: a person's selections and entries raise their events at the release.
    pub fn press_began(&mut self) {
        self.deliver_released();
        let before = self.selection();
        let press = self.workbook_events.press.get_or_insert_with(|| Press { before, waiting: VecDeque::new(), released: false });
        press.released = false;
    }

    /// The mouse button is up. While `later`, for a macro that waits, the events stay until the next chance.
    /// Whether anything was raised.
    pub fn press_ended(&mut self, later: bool) -> bool {
        if let Some(press) = &mut self.workbook_events.press {
            press.released = true;
        }
        !later && self.deliver_released()
    }

    /// Raise what waited for the release of the mouse button.
    fn deliver_released(&mut self) -> bool {
        if !self.workbook_events.press.as_ref().is_some_and(|press| press.released)
            || !self.workbook_events.pending_changes.is_empty()
            || self.workbook_events.deferred_calculations.is_some()
        {
            return false;
        }
        let Some(press) = self.workbook_events.press.take() else { return false };
        // A drag that came back to where the selection was has changed nothing.
        let unmoved = press.before == self.selection();
        let mut raised = false;
        for notice in press.waiting {
            if !(unmoved && matches!(notice, Notice::Selection { .. })) {
                self.notify(notice);
                raised = true;
            }
        }
        raised
    }

    /// Run a view command, which is a person's or not.
    pub(crate) fn acting_for<R>(&mut self, person: bool, run: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.workbook_events.by_person, person);
        let result = run(self);
        self.workbook_events.by_person = outer;
        result
    }

    /// Go on with the event that waits, and deliver those queued behind it.
    pub fn resume_events(&mut self) {
        let Some(mut queue) = self.workbook_events.paused.pop() else { return };
        self.workbook_events.holding = false;
        let mut resumes = true;
        while let Some(notice) = queue.pop_front() {
            if let Some(paused) = self.deliver(notice, std::mem::take(&mut resumes)) {
                queue.push_front(paused);
                self.workbook_events.holding = true;
                self.workbook_events.paused.push(queue);
                return;
            }
        }
    }

    /// Whether an event waits at a question to the person.
    pub fn events_wait(&self) -> bool {
        !self.workbook_events.paused.is_empty()
    }

    /// Give up the events that wait and those behind them.
    pub fn abandon_events(&mut self) {
        self.workbook_events.holding = false;
        self.workbook_events.paused.clear();
    }

    /// Tell the owner and then the observers of `notice`. It comes back when the owner's handler waits.
    fn deliver(&mut self, mut notice: Notice, resumes: bool) -> Option<Notice> {
        // The handler that waited may have turned events off, or removed its own sheet.
        if !resumes {
            let sheet = match &notice {
                Notice::Change { sheet, .. } | Notice::Calculate { sheet } => Some(*sheet),
                _ => None,
            };
            if !self.workbook_events_enabled() && !matches!(notice, Notice::Selection { .. } | Notice::Document(_))
                || sheet.is_some_and(|sheet| self.host.model().sheet_by_id(sheet).is_none())
            {
                return None;
            }
        }
        let always = matches!(&notice, Notice::Document(event) if event.is_of_office());
        let owner = if resumes || always { self.workbook_events.owner.clone() } else { self.event_owner() };
        // Swapped in for the handler, which can read and use it.
        let mut enclosing = None;
        let changes = if let Notice::Change { active, .. } = &mut notice {
            let idle = ActiveChange { ingress: active.ingress, entry: None, discard_history: false };
            enclosing = self.workbook_events.active_change.replace(std::mem::replace(active, idle));
            true
        } else {
            false
        };
        let mut cancel = false;
        if let Some(owner) = owner {
            if resumes {
                owner.resume();
            }
            let told = match &notice {
                Notice::Open { .. } => owner.workbook_open(self),
                Notice::Change { sheet, target, .. } => owner.worksheet_change(self, *sheet, target),
                Notice::Selection { sheet, target } => owner.selection_changed(self, *sheet, target),
                Notice::Calculate { sheet } => owner.worksheet_calculate(self, *sheet),
                Notice::Document(event) => owner.document_event(self, event).map(|cancelled| cancel = cancelled),
                Notice::AfterCalculate => owner.after_calculate(self),
            };
            if owner.paused() {
                if let Notice::Change { active, .. } = &mut notice {
                    let change = std::mem::replace(&mut self.workbook_events.active_change, enclosing);
                    *active = change.expect("the change being told");
                }
                return Some(notice);
            }
            if let Err(reason) = told {
                self.record_event_failure(notice.event(), reason);
            }
        }
        // Nested handler writes finish their own VBA and native events before these.
        let present = |session: &Self, sheet: SheetId| session.host.model().sheet_by_id(sheet).is_some();
        let _ = match &notice {
            Notice::Open { observers: false } => Ok(()),
            Notice::Change { sheet, .. } | Notice::Selection { sheet, .. } | Notice::Calculate { sheet }
                if !present(self, *sheet) => Ok(()),
            _ => self.notify_observers(notice.event(), |observer, session| match &notice {
                Notice::Open { .. } => observer.workbook_open(session),
                Notice::Change { sheet, target, .. } => observer.worksheet_change(session, *sheet, target),
                Notice::Selection { sheet, target } => observer.selection_changed(session, *sheet, target),
                // The native projection's SheetCalculate follows the owning VBA handler's, as its SheetChange does.
                Notice::Calculate { sheet } => observer.worksheet_calculate(session, *sheet),
                Notice::AfterCalculate => observer.after_calculate(session),
                Notice::Document(event) => observer.document_event(session, event, &mut cancel),
            }),
        };
        if matches!(notice, Notice::Document(DocumentEvent::BeforePrint)) {
            self.workbook_events.print_cancelled = cancel;
        }
        if let Notice::Document(event @ (DocumentEvent::BeforeDoubleClick { .. } | DocumentEvent::BeforeRightClick { .. })) = &notice {
            self.workbook_events.click = Some((event.clone(), cancel));
        }
        if changes {
            let change = std::mem::replace(&mut self.workbook_events.active_change, enclosing);
            if change.is_some_and(|change| change.discard_history) {
                self.discard_undo_history();
            }
        }
        None
    }
    /// Replace or clear the owning handler and refresh the workbook context.
    pub fn set_workbook_event_handler(&mut self, owner: Option<Rc<dyn WorkbookEventHandler>>) {
        self.workbook_events.owner_registration = owner.as_ref().map(|_| Rc::new(()));
        self.workbook_events.owner = owner;
        self.notify_workbook_context();
    }

    pub(crate) fn workbook_event_handler_registration(&self) -> std::rc::Weak<()> {
        self.workbook_events.owner_registration.as_ref().map(Rc::downgrade).unwrap_or_default()
    }
    /// Set the session-wide event delivery switch used by the owner and observers.
    pub fn set_workbook_events_enabled(&mut self, enabled: bool) {
        self.workbook_events.enabled.borrow().set(enabled);
    }
    /// Return the current event delivery setting.
    pub fn workbook_events_enabled(&self) -> bool {
        self.workbook_events.enabled.borrow().get()
    }
    /// Adopt the runtime's `EnableEvents` cell, so every workbook of the application reads and sets one value.
    pub(crate) fn share_events_switch(&self, shared: Rc<Cell<bool>>) {
        let mut own = self.workbook_events.enabled.borrow_mut();
        // A session whose events were switched off before it joined a runtime keeps them off for the application.
        if !Rc::ptr_eq(&own, &shared) && !own.get() {
            shared.set(false);
        }
        *own = shared;
    }
    /// The token that names this session's workbook in the runtime's scope table.
    pub(crate) fn events_identity(&self) -> Rc<()> {
        self.workbook_events.identity.clone()
    }
    /// The projection and VBA use this same switch, including during synchronous callbacks.
    pub fn workbook_events_switch(&self) -> Rc<Cell<bool>> {
        self.workbook_events.enabled.borrow().clone()
    }
    /// Replace the application observer, preserving independently registered observers.
    pub fn set_workbook_event_observer(&mut self, observer: Option<Rc<dyn WorkbookEventObserver>>) {
        if let Some(previous) = self.workbook_events.application_observer.take() {
            self.remove_workbook_event_observer(previous);
        }
        self.workbook_events.application_observer =
            observer.map(|observer| self.add_workbook_event_observer(observer));
    }
    /// Set the observer that forwards events from this workbook to installed VBA projects.
    pub fn set_vba_application_event_observer(&mut self, observer: Rc<dyn WorkbookEventObserver>) {
        if let Some(previous) = self.workbook_events.vba_application_observer.take() {
            self.remove_workbook_event_observer(previous);
        }
        self.workbook_events.vba_application_observer = Some(self.add_workbook_event_observer(observer));
    }
    /// Register an independent observer and immediately deliver its current context.
    ///
    /// # Panics
    ///
    /// Panics if the session exhausts its observer IDs.
    pub fn add_workbook_event_observer(
        &mut self,
        observer: Rc<dyn WorkbookEventObserver>,
    ) -> WorkbookEventObserverId {
        let id = WorkbookEventObserverId(self.workbook_events.next_observer);
        self.workbook_events.next_observer =
            id.0.checked_add(1)
                .expect("workbook event observer IDs exhausted");
        observer.context_changed(self);
        self.workbook_events.observers.insert(id, observer);
        id
    }
    /// Remove the registration and return whether it was present.
    pub fn remove_workbook_event_observer(&mut self, id: WorkbookEventObserverId) -> bool {
        self.workbook_events.observers.remove(&id).is_some()
    }
    pub(crate) fn notify_workbook_context(&self) {
        if let Some(owner) = &self.workbook_events.owner {
            owner.context_changed(self);
        }
        for observer in self.workbook_events.observers.values() {
            observer.context_changed(self);
        }
    }

    fn notify_observers(
        &mut self,
        event: WorkbookEvent,
        mut deliver: impl FnMut(&dyn WorkbookEventObserver, &mut HostSession) -> Result<(), String>,
    ) -> Result<(), String> {
        // Excel's EnableEvents says nothing about the events of Office and of the VBA editor.
        let always = matches!(&event, WorkbookEvent::Document(event) if event.is_of_office());
        if !always && !self.workbook_events_enabled() {
            return Ok(());
        }
        // Callbacks can remove observers, start nested commands, or disable events.
        let recipients: Vec<_> = self.workbook_events.observers.keys().copied().collect();
        let mut first_failure = None;
        for id in recipients {
            if !always && !self.workbook_events_enabled() {
                break;
            }
            if let Some(observer) = self.workbook_events.observers.get(&id).cloned()
                && let Err(reason) = deliver(&*observer, self)
            {
                self.record_event_failure(event.clone(), reason.clone());
                first_failure.get_or_insert(reason);
            }
        }
        first_failure.map_or(Ok(()), Err)
    }

    /// The cached or uncertified cell values macros have read since the last drain (bounded to
    /// the latest 1024), oldest first.
    pub fn take_macro_observations(&mut self) -> Vec<MacroObservation> {
        self.workbook_events
            .observations
            .get_mut()
            .drain(..)
            .collect()
    }
    pub(crate) fn record_macro_observation(&self, observation: MacroObservation) {
        let mut log = self.workbook_events.observations.borrow_mut();
        if log.len() == 1024 {
            log.pop_front();
        }
        log.push_back(observation);
    }

    pub(crate) fn tag_macro_observation(
        &self,
        observation: MacroObservation,
    ) -> Option<std::num::NonZeroU32> {
        let mut tags = self.workbook_events.observation_tags.borrow_mut();
        if let Some(tag) = tags.ids.get(&observation) {
            return Some(*tag);
        }
        let tag = NEXT_OBSERVATION_TAG.with(|next| {
            let tag = std::num::NonZeroU32::new(next.get().checked_add(1)?)?;
            next.set(tag.get());
            Some(tag)
        })?;
        tags.ids.insert(observation, tag);
        tags.sources.insert(tag, observation);
        Some(tag)
    }

    pub(crate) fn record_reused_observation(&self, tag: std::num::NonZeroU32) -> bool {
        let tags = self.workbook_events.observation_tags.borrow();
        let Some(observation) = tags.sources.get(&tag) else {
            return false;
        };
        self.record_macro_observation(*observation);
        true
    }

    /// Inspect the bounded event report without editing or invalidating the workbook.
    pub fn workbook_event_failures(&self) -> WorkbookEventFailures {
        WorkbookEventFailures {
            failures: self.workbook_events.failures.iter().cloned().collect(),
            omitted: self.workbook_events.omitted,
        }
    }
    /// Drain the retained failures and reset the count of omitted entries.
    pub fn take_workbook_event_failures(&mut self) -> WorkbookEventFailures {
        WorkbookEventFailures {
            failures: self.workbook_events.failures.drain(..).collect(),
            omitted: std::mem::take(&mut self.workbook_events.omitted),
        }
    }
    /// Ask the running ActiveX controls for their state ([`WorkbookEventHandler::keep_controls`]), also while
    /// events are off. A save does it itself.
    pub fn keep_controls(&mut self) {
        if let Some(owner) = self.workbook_events.owner.clone() {
            owner.keep_controls(self);
        }
    }
    /// See [`WorkbookEventHandler::cells_moved`].
    pub(crate) fn tell_cells_moved(&mut self) {
        if let Some(owner) = self.workbook_events.owner.clone() {
            owner.cells_moved(self);
        }
    }
    /// Make `edit`, which inserts, deletes or sizes rows or columns of `sheets`, or brings them back, and has the running controls
    /// there follow their cells.
    pub(crate) fn moving_controls<T>(&mut self, sheets: &[SheetId], edit: impl FnOnce(&mut Self) -> T) -> T {
        let Some(owner) = self.workbook_events.owner.clone().filter(|_| !sheets.is_empty()) else { return edit(self) };
        owner.rows_will_move(self, sheets);
        let done = edit(self);
        owner.rows_have_moved(self);
        done
    }
    fn event_owner(&self) -> Option<Rc<dyn WorkbookEventHandler>> {
        self.workbook_events_enabled()
            .then(|| self.workbook_events.owner.clone())
            .flatten()
    }
    fn event_owner_still_active(&self, owner: &Rc<dyn WorkbookEventHandler>) -> bool {
        self.workbook_events.enabled.borrow().get()
            && self
                .workbook_events
                .owner
                .as_ref()
                .is_some_and(|current| Rc::ptr_eq(current, owner))
    }
    /// Record the failure of an Application.OnTime callback for the workbook receiving it.
    pub fn record_scheduled_macro_failure(&mut self, reason: String) {
        self.record_event_failure(WorkbookEvent::ScheduledMacro, reason);
    }

    fn record_event_failure(&mut self, event: WorkbookEvent, reason: String) {
        let state = &mut self.workbook_events;
        let sequence = state.next;
        state.next = state.next.checked_add(1).expect("event sequence exhausted");
        if state.failures.len() == 128 {
            state.failures.pop_front();
            state.omitted = state.omitted.saturating_add(1);
        }
        state.failures.push_back(WorkbookEventFailure {
            sequence,
            revision: self.host.revision(),
            event,
            reason,
        });
    }
    pub(crate) fn can_observe_change(&self) -> bool {
        self.workbook_events_enabled()
            && (self.workbook_events.owner.is_some() || !self.workbook_events.observers.is_empty())
    }
    pub(crate) fn notify_workbook_change(
        &mut self,
        receipt: &CommandReceipt,
        ingress: CommandIngress,
        undo: Option<EntryUndo>,
    ) {
        self.notify_change_of(receipt.input_writes(), ingress, undo);
    }
    /// A person's entry in Automatic calculation raises its Change after the calculation it
    /// starts, which then sees the calculated values: Excel 16.0.20527 committed B3
    /// `=X0.Hello("single")` through its grid and raised SheetCalculate, AfterCalculate, then
    /// SheetChange whose Target held the new result (ww8); a VBA A1 Change saw the recalculated
    /// value (ww13 E4). Raised by [`Self::raise_pending_changes`].
    pub(crate) fn defer_workbook_change(
        &mut self,
        receipt: &CommandReceipt,
        entry: Option<EntryUndo>,
    ) {
        self.workbook_events.pending_changes.push(WorksheetChange {
            areas: receipt.input_writes().to_vec(),
            entry,
        });
    }
    /// Raises the deferred Changes, oldest first, once their calculation has ended.
    pub(crate) fn raise_pending_changes(&mut self) {
        for change in std::mem::take(&mut self.workbook_events.pending_changes) {
            self.notify_change_of(&change.areas, CommandIngress::UserInterface, change.entry);
        }
        self.deliver_released();
    }
    fn notify_change_of(
        &mut self,
        areas: &[GridArea],
        ingress: CommandIngress,
        mut entry: Option<EntryUndo>,
    ) {
        // Behind an event that waits, each is judged when its turn comes.
        let holding = self.workbook_events.holding;
        if !holding && !self.workbook_events_enabled() {
            return;
        }
        let owner = self.event_owner().filter(|_| !holding);
        let mut targets: BTreeMap<SheetId, Vec<GridArea>> = BTreeMap::new();
        for area in areas.iter().copied() {
            targets.entry(area.sheet()).or_default().push(area);
        }
        for (sheet, target) in targets {
            if !self.workbook_events.holding
                && (!self.workbook_events_enabled()
                    || owner.as_ref().is_some_and(|owner| !self.event_owner_still_active(owner)))
            {
                break;
            }
            let target = crate::copy_metadata::merge(target);
            let entry = entry.take_if(|entry| target == [GridArea::cell(entry.at)]);
            self.notify(Notice::Change { sheet, target, active: ActiveChange { ingress, entry, discard_history: false } });
        }
    }

    /// Whether the change that is told of now is a person's entry into one cell.
    pub(crate) fn typed_entry(&self) -> bool {
        self.workbook_events.active_change.as_ref().is_some_and(|change| change.entry.is_some())
    }

    pub(crate) fn take_worksheet_change_undo(&mut self) -> UndoChange {
        let enabled = self.workbook_events_enabled();
        let nothing = self.history.undo_depth() == 0;
        let Some(change) = &mut self.workbook_events.active_change else {
            return if nothing { UndoChange::Unavailable } else { UndoChange::Unsupported };
        };
        if change.ingress == CommandIngress::Automation || change.discard_history {
            change.discard_history = true;
            return UndoChange::Unavailable;
        }
        let Some(entry) = &change.entry else {
            return UndoChange::Unsupported;
        };
        if enabled {
            return UndoChange::Unsupported;
        }
        let at = entry.at;
        if self.host.model().cell(at) != entry.expected.as_ref()
            || !self.host.reference_view().resolve(&entry.reference)
                .is_ok_and(|range| range.areas() == [GridArea::cell(at)])
        {
            return UndoChange::Unavailable;
        }
        change.discard_history = true;
        let mut entry = change.entry.take().expect("checked cell entry");
        UndoChange::Restore(std::mem::take(&mut entry.restore))
    }
    pub(crate) fn notify_workbook_selection_changed(
        &mut self,
        sheet: SheetId,
        target: &[GridArea],
    ) {
        self.notify(Notice::Selection { sheet, target: target.to_vec() });
    }
    pub(crate) fn refuse_automation_change(&mut self, receipt: &CommandReceipt) {
        if !self.workbook_events_enabled()
            || (self.workbook_events.owner.is_none() && self.workbook_events.observers.is_empty())
        {
            return;
        }
        let mut targets: BTreeMap<SheetId, Vec<GridArea>> = BTreeMap::new();
        for area in receipt.input_writes().iter().copied() {
            targets.entry(area.sheet()).or_default().push(area);
        }
        for (sheet, target) in targets {
            let target = crate::copy_metadata::merge(target);
            self.record_event_failure(
                WorkbookEvent::WorksheetChange { sheet, target },
                "Automation Change before terminal successful calculation is not modelled (dc-hsa5.12)".into(),
            );
        }
    }
    pub(crate) fn notify_workbook_calculation(&mut self, progress: &HostProgress) {
        self.tell_calculation(progress);
        self.deliver_released();
    }

    fn tell_calculation(&mut self, progress: &HostProgress) {
        let HostProgress::Published(delta) = progress else {
            let ended = matches!(progress, HostProgress::Failed(_) | HostProgress::Cancelled);
            if ended {
                self.workbook_events.calculation = None;
            }
            // A calculation that ended without completing, or parked on a provider (as the
            // Automation route refuses its Change), leaves the waiting Changes unraised.
            if ended || matches!(progress, HostProgress::Waiting { .. }) {
                for change in std::mem::take(&mut self.workbook_events.pending_changes) {
                    let mut targets: BTreeMap<SheetId, Vec<GridArea>> = BTreeMap::new();
                    for area in change.areas {
                        targets.entry(area.sheet()).or_default().push(area);
                    }
                    for (sheet, target) in targets {
                        self.record_event_failure(
                            WorkbookEvent::WorksheetChange {
                                sheet,
                                target: crate::copy_metadata::merge(target),
                            },
                            "Change of an entry whose calculation did not complete or waits for a provider is not modelled (dc-hsa5.12)".into(),
                        );
                    }
                }
            }
            return;
        };
        let command = delta.publication().expect("published unit").command;
        let state = &mut self.workbook_events;
        if state
            .calculation
            .as_ref()
            .is_none_or(|(previous, _)| *previous != command)
        {
            state.calculation = Some((command, BTreeSet::new()));
        }
        let (_, sheets) = state.calculation.as_mut().expect("current command");
        sheets.extend(delta.changes().iter().filter_map(|change| match change {
            calc_engine::ValueChange::Published { at, .. } => Some(at.sheet()),
            calc_engine::ValueChange::Removed { .. } => None,
        }));
        let Some(completion) = delta.completion() else {
            return;
        };
        if completion.outcome == crate::CompletionOutcome::Complete
            && (completion.coverage.calculated > 0 || self.host.calculation_demanded)
        {
            self.host.calculation_endings.completed += 1;
        }
        let state = &mut self.workbook_events;
        let (_, mut sheets) = state.calculation.take().expect("completed command");
        let unheard = state.unheard;
        if unheard != Unheard::Nothing {
            sheets.clear();
        }
        // The Changes this calculation's entries wait for follow its own Calculate and
        // AfterCalculate events, after any calculation their handlers start (ww13 E4).
        let pending = std::mem::take(&mut state.pending_changes);
        let after_calculate = |host: &mut crate::HostState| {
            // AfterCalculate follows a calculation that ran: one that calculated a formula or
            // that was asked for. An undemanded pass that calculated nothing does not raise it.
            let demanded = std::mem::take(&mut host.calculation_demanded);
            unheard != Unheard::All
                && completion.outcome == crate::CompletionOutcome::Complete
                && (completion.coverage.calculated > 0 || demanded)
        };
        if let Some(deferred) = &mut state.deferred_calculations {
            deferred.push(DeferredCalculation {
                sheets,
                after_calculate: after_calculate(&mut self.host),
                pending_changes: pending,
            });
        } else {
            self.deliver_calculation_events(sheets, pending, after_calculate);
        }
    }

    /// GoalSeek completes every trial calculation before its Calculate handlers can read cells.
    pub(crate) fn with_deferred_calculation_events<R>(
        &mut self,
        run: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = self
            .workbook_events
            .deferred_calculations
            .replace(Vec::new());
        let result = run(self);
        let deferred = std::mem::replace(&mut self.workbook_events.deferred_calculations, outer)
            .expect("the calculation event queue is installed");
        if let Some(outer) = &mut self.workbook_events.deferred_calculations {
            outer.extend(deferred);
        } else {
            for event in deferred {
                self.deliver_calculation_events(event.sheets, event.pending_changes, |_| {
                    event.after_calculate
                });
            }
        }
        result
    }

    /// The last calculation that waits for its handlers to be told is told `times` times in all: Excel raises
    /// Calculate once for each trial of a goal seek, after the search.
    pub(crate) fn repeat_deferred_calculation(&mut self, times: usize) {
        if let Some(deferred) = &mut self.workbook_events.deferred_calculations
            && let Some(DeferredCalculation { sheets, after_calculate, .. }) = deferred.last()
        {
            let (sheets, after_calculate) = (sheets.clone(), *after_calculate);
            deferred.extend((1..times).map(|_| DeferredCalculation {
                sheets: sheets.clone(),
                after_calculate,
                pending_changes: Vec::new(),
            }));
        }
    }

    fn deliver_calculation_events(
        &mut self,
        sheets: BTreeSet<SheetId>,
        pending: Vec<WorksheetChange>,
        after_calculate: impl FnOnce(&mut crate::HostState) -> bool,
    ) {
        let owner = self.event_owner();
        for sheet in sheets {
            if !self.workbook_events.holding
                && (!self.workbook_events_enabled()
                    || owner.as_ref().is_some_and(|owner| !self.event_owner_still_active(owner)))
            {
                break;
            }
            self.notify(Notice::Calculate { sheet });
        }
        if after_calculate(&mut self.host) {
            self.notify(Notice::AfterCalculate);
        }
        for change in pending {
            self.notify_change_of(&change.areas, CommandIngress::UserInterface, change.entry);
        }
    }

    /// Raise a document event, calling the owning handler before the observers.
    pub(crate) fn notify_document_event(&mut self, event: DocumentEvent) -> bool {
        // The active chart of the sheet that was left hears of it before the next sheet does.
        if matches!(event, DocumentEvent::SheetActivate { .. }) {
            self.notify_active_chart(None, false);
        }
        if !matches!(event, DocumentEvent::BeforeClose | DocumentEvent::BeforePrint | DocumentEvent::QueryTable { success: None, .. }
            | DocumentEvent::BarPressed { decides: true, .. } | DocumentEvent::Reference { added: false, .. })
        {
            self.notify(Notice::Document(event));
            return false;
        }
        let mut cancel = false;
        let owner = if event.is_of_office() { self.workbook_events.owner.clone() } else { self.event_owner() };
        if let Some(owner) = owner {
            match owner.document_event(self, &event) {
                Ok(c) => cancel |= c,
                Err(reason) => {
                    self.record_event_failure(WorkbookEvent::Document(event.clone()), reason)
                }
            }
        }
        let _ = self.notify_observers(
            WorkbookEvent::Document(event.clone()),
            |observer, session| observer.document_event(session, &event, &mut cancel),
        );
        cancel
    }

    /// Tell the charts when another one is active than before, or, with `again`, that a macro selected in the active one.
    /// `element` is what is selected in it. Excel tells the active chart each time that it is left and entered (16.0.20729).
    pub(crate) fn notify_active_chart(&mut self, element: Option<[i32; 3]>, again: bool) {
        if self.workbook_events.charts_wait {
            return;
        }
        let now = self.selected_chart();
        if now == self.workbook_events.active_chart && !(again && now.is_some()) {
            return;
        }
        if let Some((sheet, part)) = std::mem::replace(&mut self.workbook_events.active_chart, now.clone()) {
            self.notify_document_event(DocumentEvent::Chart { sheet, part, event: ChartEvent::Deactivate });
        }
        let Some((sheet, part)) = now else { return };
        self.notify_document_event(DocumentEvent::Chart { sheet, part: part.clone(), event: ChartEvent::Activate });
        let element = element.unwrap_or(CHART_AREA);
        if self.workbook_events.chart_elements.insert((sheet, part.clone()), element) != Some(element) {
            self.notify_document_event(DocumentEvent::Chart { sheet, part, event: ChartEvent::Select(element) });
        }
    }

    /// While `wait`, the charts hear nothing. Afterwards they hear which one is active.
    pub fn hold_chart_events(&mut self, wait: bool) {
        self.workbook_events.charts_wait = wait;
        self.notify_active_chart(None, false);
    }

    /// The sheet a person sees, a worksheet or a chart sheet.
    pub fn sheet_in_front(&self) -> Option<SheetId> {
        crate::automation::WorkbookAutomation::session_active_sheet(self)
    }

    /// Raise the events of an edit that put another sheet in front of `left`: a sheet it inserted, or one it
    /// unhid. Excel tells of the new sheet first, then of the one left and the one entered.
    pub fn notify_sheet_in_front(&mut self, left: Option<SheetId>, inserted: bool) {
        let Some(sheet) = self.sheet_in_front().filter(|sheet| left != Some(*sheet)) else { return };
        if inserted {
            self.notify_document_event(DocumentEvent::NewSheet { sheet });
        }
        if let Some(sheet) = left {
            self.notify_document_event(DocumentEvent::SheetDeactivate { sheet });
        }
        self.notify_document_event(DocumentEvent::SheetActivate { sheet });
    }

    /// Notify the outgoing window and then the incoming one, after activation is visible.
    pub(crate) fn notify_window_switch(&mut self, previous: u32, current: u32) {
        if previous != current {
            self.notify_document_event(DocumentEvent::WindowActivation { window: previous, active: false, told: false });
            self.notify_document_event(DocumentEvent::WindowActivation { window: current, active: true, told: false });
        }
    }
    /// This workbook became the application's active one, or was it until now: its window's event and its own.
    /// `told` as in [`DocumentEvent::WorkbookActivation`].
    pub(crate) fn notify_workbook_switch(&mut self, window: u32, active: bool, told: bool) {
        let window = DocumentEvent::WindowActivation { window, active, told };
        let workbook = DocumentEvent::WorkbookActivation { active, told };
        // In: the workbook, then its window. Out: the window, then its workbook.
        let events = if active { [workbook, window] } else { [window, workbook] };
        for event in events {
            self.notify_document_event(event);
        }
    }
    /// The application finished a save: raises `AfterSave(Success)`.
    pub fn notify_after_save(&mut self, success: bool) {
        self.notify_document_event(DocumentEvent::AfterSave { success });
    }
    /// The application is closing the workbook: raises `BeforeClose`; true when a handler
    /// set Cancel and the close must not proceed.
    pub fn notify_before_close(&mut self) -> bool {
        self.notify_document_event(DocumentEvent::BeforeClose)
    }

    /// Tell the macros and add-ins that a person double-clicked `at`, before the double click does anything. Whether one of
    /// them cancelled that; `None` while a handler waits at a question ([`Self::take_click`] knows later).
    pub fn notify_before_double_click(&mut self, at: CellKey) -> Result<Option<bool>, String> {
        self.notify_click(at.sheet(), DocumentEvent::BeforeDoubleClick { at })
    }

    /// The same for a right click, before its menu opens. `areas` is what is selected by then.
    pub fn notify_before_right_click(&mut self, areas: Vec<GridArea>) -> Result<Option<bool>, String> {
        let sheet = areas.first().ok_or("Nothing was right-clicked")?.sheet();
        self.notify_click(sheet, DocumentEvent::BeforeRightClick { areas })
    }

    fn notify_click(&mut self, sheet: SheetId, event: DocumentEvent) -> Result<Option<bool>, String> {
        let kind = self.host.model().sheet_by_id(sheet).map(|sheet| sheet.kind());
        if kind != Some(calc_doc_model::SheetKind::Worksheet) {
            return Err("The clicked worksheet is unavailable".into());
        }
        self.workbook_events.click = None;
        self.notify_document_event(event);
        Ok(self.take_click().map(|(_, cancelled)| cancelled))
    }

    /// The click whose handlers have ended since it was told, and whether one of them cancelled it.
    pub fn take_click(&mut self) -> Option<(DocumentEvent, bool)> {
        self.workbook_events.click.take()
    }

    /// Whether a macro or an add-in listens to double clicks, or to right clicks. An add-in that may listen counts.
    pub fn hears_clicks(&self, right: bool) -> bool {
        self.workbook_events_enabled()
            && (self.workbook_events.owner.as_ref().is_some_and(|owner| owner.hears_clicks(right))
                || self.workbook_events.observers.values().any(|observer| observer.hears_clicks(right)))
    }

    /// Tell the macros and add-ins that a person followed the link of the cell `at`. `=HYPERLINK()` tells nobody, as in Excel.
    pub fn notify_hyperlink_followed(&mut self, at: CellKey) {
        if self.host.model().definitions().review_links(at.sheet()).iter().any(|link| link.area.contains(at)) {
            self.notify_document_event(DocumentEvent::FollowHyperlink { at });
        }
    }

    /// Whether a macro or an add-in listens to followed links. An add-in that may listen counts.
    pub fn hears_links(&self) -> bool {
        self.workbook_events_enabled()
            && (self.workbook_events.owner.as_ref().is_some_and(|owner| owner.hears_links())
                || self.workbook_events.observers.values().any(|observer| observer.hears_links()))
    }

    /// A person pressed Print. Build the print snapshot after this event returns unless cancelled.
    pub fn notify_before_print(&mut self) -> bool {
        self.notify_document_event(DocumentEvent::BeforePrint)
    }

    /// A macro prints: whether a handler cancelled it. `None` when the handler waits, and this is called again.
    pub(crate) fn notify_before_automation_print(&mut self) -> Option<bool> {
        let before = DocumentEvent::BeforePrint;
        let previous = std::mem::replace(&mut self.workbook_events.automation_print, true);
        let waited = self.workbook_events.paused.last().and_then(VecDeque::front);
        if matches!(waited, Some(Notice::Document(event)) if *event == before) {
            self.resume_events();
        } else {
            self.notify(Notice::Document(before));
        }
        self.workbook_events.automation_print = previous;
        (!self.workbook_events.holding).then_some(self.workbook_events.print_cancelled)
    }

    pub(crate) fn automation_print_active(&self) -> bool {
        self.workbook_events.automation_print
    }
    pub(crate) fn notify_observers_before_save(
        &mut self,
        operation: SaveOperation,
        cancel: &mut bool,
    ) -> Result<(), String> {
        self.notify_observers(
            WorkbookEvent::BeforeSave { operation },
            |observer, session| observer.before_save(session, operation, cancel),
        )
    }
    pub(crate) fn notify_workbook_before_save(
        &mut self,
        operation: SaveOperation,
    ) -> Result<BeforeSaveOutcome, String> {
        let Some(owner) = self.event_owner() else {
            return Ok(BeforeSaveOutcome::default());
        };
        let outcome = owner.before_save(self, operation);
        if let Err(reason) = &outcome {
            self.record_event_failure(WorkbookEvent::BeforeSave { operation }, reason.clone());
        }
        outcome
    }
}
