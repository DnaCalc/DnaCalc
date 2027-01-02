//! Level-one serving of the authoritative CalcHost workbook through the skin contract.

mod addin_functions;
mod addin_macros;
#[cfg(not(target_arch = "wasm32"))]
mod computer_files;
mod addin_ribbon;
mod addins;
mod agent;
mod application_input;
mod file_grants;
mod batch;
mod calculation;
mod cell_format;
mod chart_design;
mod drawing_edit;
mod column_filter;
mod command_bars;
mod conditional;
mod find;
mod functions;
mod slicers;
mod special_cells;
mod comparison;
mod contributions;
mod customization;
mod dependencies;
mod effects;
mod file;
mod inventory;
mod hyperlinks;
mod issues;
mod macros;
mod names;
mod own_windows;
mod page_setup;
mod pace;
mod palette;
mod properties;
mod pivot_facts;
mod pivot_rule;
mod objects;
mod office_addins;
mod office_connection;
mod form_panes;
mod office_panes;
mod placement;
mod proposal;
mod protection;
mod publication;
mod query;
mod rows;
mod selection_stats;
mod snapshot;
mod structure;
mod style_gallery;
mod surfaces;
mod references;
mod sheet_controls;
mod shown_workbook;
mod sparklines;
mod statistics;
mod survey;
mod tables;
mod validation;
mod validation_rule;
mod waiting_macro;
mod watched;
mod what_if;
mod wire_session;
mod workbook_choices;

pub use addin_functions::AddinFunctions;
pub use addin_macros::{AddinMacros, LendInvocation};
#[cfg(not(target_arch = "wasm32"))]
pub use computer_files::{ComputerFiles, read_linked_file};
pub use addin_ribbon::{LivePress, RibbonPress, RibbonRun, XllRibbon, live_press, ribbon_controls};
pub use addins::{
    AddinChoice, AddinDesk, AddinLoad, AddinLoaded, AddinProvider, AddinUnloaded, PageAddins, addin_kind, guide_says_it_loads, page_addin_routes,
    vba_addin_features,
};
pub use agent::{AgentAddress, AgentMessage, AgentReply, agent_outside};
pub use file::WorkbookFile;
pub use own_windows::OwnWindows;
pub use pace::Pace;
pub use query::{autofit_contents, cells_as_page, object_as_page, print_pages};
pub use macros::{MacroCarrier, RunningProject};
pub use functions::FunctionInfoReader;
pub use office_addins::{LoadedOfficeAddin, OfficeAddins, OfficeEngine, OfficeGives, join_functions};
pub use office_connection::OfficeConnection;
pub use office_panes::OfficePane;
pub use calc_host_vba::FileOrigin;
pub use workbook_choices::{WindowsCompatibility, WorkbookChoice, WorkbookChoices, file_fingerprint, level_of_changed_file};
pub use surfaces::{SurfaceOutcome, SurfaceSpec};
pub use wire_session::{SKIN_HANDSHAKE, WireSession, is_skin_control};

use calc_host::value::{CellKey, GridArea, Selection as HostSelection};
use calc_host::automation::HostRuntime;
use calc_host::{
    CallableTable, CommandJournal, CommandStamp, CopySnapshot, HostProgress, HostSession,
    SkinIntent, ValueChange,
};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::FormulaResultChange;
use calc_skin::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

const TOUCH_HISTORY: usize = 100;
const CALC_HISTORY: usize = 32;
const MAX_CALC_FOOTPRINT: usize = 4096;
/// What one page may follow at a time. A form takes about three watches for each of its fields, and a schedule shown
/// whole one for each part.
const MAX_WATCHES: usize = 128;

fn invalid(reason: impl Into<String>) -> Refusal {
    Refusal::Invalid {
        reason: reason.into(),
    }
}

fn unavailable(owner: &str, what: &str) -> Refusal {
    Refusal::NotModelled {
        owner: owner.into(),
        what: what.into(),
    }
}

fn cell(key: Key) -> Result<CellKey, Refusal> {
    key.cell()
        .ok_or_else(|| invalid("Cell is outside the worksheet"))
}

fn grid_area(area: Area) -> Result<GridArea, Refusal> {
    area.area().ok_or_else(|| invalid("Invalid worksheet area"))
}

struct Touch {
    revision: Revision,
    // A step with no known write footprint invalidates every stale read set.
    areas: Option<Vec<GridArea>>,
    pending: Vec<GridArea>,
}

struct CalcTouch {
    generation: CalcGeneration,
    // A publication can exceed the retained footprint or come from an opaque host operation.
    areas: Option<Vec<GridArea>>,
}

struct CalculationChanges {
    stamp: Stamp,
    coverage: Coverage,
    values: Vec<FormulaResultChange>,
}

struct State {
    /// The runtime's shared handle to the workbook's session (HOST_LAYERS 4.10, 5.8): the skin host holds no
    /// session of its own.
    session: Rc<RefCell<HostSession>>,
    runtime: Rc<HostRuntime>,
    workbook: u64,
    /// The window of the workbook this connection set shows (HOST_LAYERS 5.7).
    window: WindowAttachment,
    feed: Rc<calc_host::automation::Subscription>,
    /// The runtime's `Application.StatusBar` as the feed last reported it, with a change counter.
    status: Option<String>,
    status_seq: u64,
    /// The runtime's marked copy in this workbook as the feed last reported it, with a change counter.
    copy_mark: Option<calc_host::automation::MarkedArea>,
    copy_mark_seq: u64,
    /// The connection and its number of the page copy or cut that is marked, with the model revision a cut was
    /// made at.
    page_mark: Option<PageMark>,
    /// The charts, pictures and shapes a page copied, by its connection and the number it gave them.
    copied_objects: Option<(u64, u64, calc_host::ObjectCopy)>,
    host_profile: calc_host::portability::HostProfile,
    external_functions: Option<CallableTable>,
    /// The application's RTD client (a loaded add-in set's), carried into each workbook this
    /// view opens, behind the model clock when there is one.
    rtd_connector: Option<Rc<dyn calc_host::RtdConnector>>,
    /// The add-ins of the program, when it offers them.
    addins: Option<Rc<AddinDesk>>,
    macros: macros::MacroSession,
    controls: sheet_controls::SheetControls,
    selection_seq: u64,
    selection: HostSelection,
    grouped: Vec<Sheet>,
    chart_sheet: Option<Sheet>,
    // The selected chart and the underlying worksheet cursor remain distinct.
    object_selection: Option<SourceRef>,
    /// The drawing objects that the runtime had selected when this was last looked at.
    runtime_objects: Option<SourceRef>,
    selection_cause: SelectionCause,
    selection_sender: Option<u64>,
    touches: VecDeque<Touch>,
    calc_touches: VecDeque<CalcTouch>,
    calculation_changes: Option<CalculationChanges>,
    execution: Option<(Stamp, calc_skin::query::ExecutionReport)>,
    iteration: Option<(Stamp, IterationFacts)>,
    workbook_census: RefCell<Option<query::SurveyAnswer>>,
    dependency_atlas: RefCell<Option<query::SurveyAnswer>>,
    read_only: bool,
    opened_at: Stamp,
    /// The workbook as its file holds it: as opened, then as last saved.
    saved_at: Stamp,
    /// The last change that the page's recovery journal can bring back; see [`SkinHost::copy_for_recovery`].
    journaled: calc_skin::Revision,
    /// The highest `Book` number given to a new workbook.
    new_books: u32,
    save_revision: u64,
    /// The sheet that code scrolled last in this window, and whether it selected a cell after that.
    scrolled: Option<(calc_host::value::SheetId, bool)>,
    /// Counts the scrolls by code.
    scroll_seq: u64,
    /// What the last Save As wrote; until then the workbook is in the format it was opened in.
    save_format: Option<calc_host::SpreadsheetFormat>,
    baseline: Option<comparison::Baseline>,
    baseline_revision: u64,
    look: Option<LookOffer>,
    look_revision: u64,
    proposals: BTreeMap<ProposalId, proposal::StagedProposal>,
    /// Counts what changed about proposals and the conversation.
    proposal_revision: u64,
    chat: agent::Chat,
    /// The other workbooks this window has shown and may show again, and whether it goes along when one is activated.
    shelf: shown_workbook::Shelf,
    clock: Option<Rc<calc_host::ModelClock>>,
    /// What NOW and TODAY read: the time of day, sampled when a workbook opens and when the person
    /// calculates. Without one the workbook has no time.
    wall_clock: Option<fn() -> Option<f64>>,
    /// What the file beside the workbook says of its functions, and how the program reads that file.
    function_info: RefCell<functions::Beside>,
    function_info_reader: Option<functions::FunctionInfoReader>,
    number_shortcuts: NumberShortcuts,
    /// The surfaces open on this window's views and what each connection has yet to be sent (UI_PLAN U0.02).
    surfaces: surfaces::Surfaces,
    /// The Office Add-in panes among them.
    panes: office_panes::Panes,
    /// The panes in which C API add-ins show forms.
    form_panes: form_panes::FormPanes,
    /// What the page shows of the add-ins' ribbons.
    ribbons: addin_ribbon::ShownRibbons,
    /// Continuations of surfaces that ended while the state was borrowed, run once it is released.
    surface_settled: surfaces::Settled,
    /// The macro paused at a prompt on one of this window's views.
    waiting_macro: Option<waiting_macro::WaitingMacro>,
    /// How the runs that paused ended, until their connections send it.
    macro_results: Vec<waiting_macro::MacroResult>,
    /// Clicks whose macro waited and has ended, by the connection that told of them.
    ended_clicks: Vec<(u64, ViewRequest)>,
    /// The connection whose mouse button is down on what it selects, and the workbook it is in.
    pressed: Option<(u64, Rc<RefCell<HostSession>>)>,
    /// The files macros wrote where a page granted a name to save under, for that page.
    written_files: Vec<file_grants::Written>,
}

#[derive(Clone, Copy)]
struct PageMark {
    connection: u64,
    copy: u64,
    area: Option<calc_host::automation::MarkedArea>,
    /// A cut ends with the next change to the workbook.
    cut_at: Option<calc_skin::Revision>,
}

/// A borrow of the session that shows the connection's window's selection while held and restores the one it
/// showed on drop.
struct WindowSession<G: std::ops::Deref<Target = HostSession>> {
    guard: G,
    saved: Option<calc_host::WindowView>,
}

impl<G: std::ops::Deref<Target = HostSession>> WindowSession<G> {
    fn enter(guard: G, state: &State) -> Self {
        Self::for_window(guard, &state.runtime, state.workbook, state.window_number())
    }

    fn for_window(guard: G, runtime: &HostRuntime, workbook: u64, number: u32) -> Self {
        let saved = (number != 1).then(|| guard.exchange_window_view(runtime.window_selection_view(workbook, number)));
        Self { guard, saved }
    }
}

impl<G: std::ops::Deref<Target = HostSession>> std::ops::Deref for WindowSession<G> {
    type Target = HostSession;
    fn deref(&self) -> &HostSession {
        &self.guard
    }
}

impl<G: std::ops::DerefMut<Target = HostSession>> std::ops::DerefMut for WindowSession<G> {
    fn deref_mut(&mut self) -> &mut HostSession {
        &mut self.guard
    }
}

impl<G: std::ops::Deref<Target = HostSession>> Drop for WindowSession<G> {
    fn drop(&mut self) {
        if let Some(saved) = self.saved.take() {
            self.guard.exchange_window_view(saved);
        }
    }
}

/// Regional formats supplied by the program for worksheet shortcuts only.
#[derive(Clone, Default)]
pub struct NumberShortcuts {
    pub date: Option<String>,
    pub time: Option<String>,
    pub currency: Option<String>,
}

impl State {
    fn window_selection(&self) -> (HostSelection, Option<Sheet>, Vec<Sheet>) {
        let session = self.session();
        (session.selection(), session.active_chart().map(Sheet::of),
            session.grouped_worksheets().into_iter().map(Sheet::of).collect())
    }

    fn selection_moved(&self) -> bool {
        let (selection, chart_sheet, grouped) = self.window_selection();
        self.selection != selection || self.chart_sheet != chart_sheet || self.grouped != grouped
            || self.runtime_objects != self.chosen_objects()
    }

    /// The drawing objects that a macro finds selected now. They are those of the active window.
    fn chosen_objects(&self) -> Option<SourceRef> {
        if self.runtime.active_window(self.workbook) != self.window_number() {
            return None;
        }
        let (sheet, mut names) = self.runtime.selected_objects(&self.session(), self.workbook)?;
        let sheet = Sheet::of(sheet);
        Some(match names.len() {
            1 => SourceRef::Object { sheet, name: names.remove(0) },
            _ => SourceRef::Objects { sheet, names },
        })
    }

    /// The number of the window this connection's view commands act on now.
    fn window_number(&self) -> u32 {
        match self.window {
            WindowAttachment::Window(number) => number,
            WindowAttachment::FollowActive => self.runtime.active_window(self.workbook),
        }
    }

    /// The session, showing this connection's window's selection (dc-6974d): a connection on window 2 pastes,
    /// edits and fills at window 2's selection, not window 1's.
    fn session(&self) -> WindowSession<std::cell::Ref<'_, HostSession>> {
        WindowSession::enter(self.session.borrow(), self)
    }

    fn session_mut(&self) -> WindowSession<std::cell::RefMut<'_, HostSession>> {
        WindowSession::enter(self.session.borrow_mut(), self)
    }

    fn stamp(&self) -> Stamp {
        self.session().host().skin_stamp()
    }

    fn has_objects(&self, sheet: Sheet, names: &[String]) -> bool {
        let held = self.session(); let host = held.host();
        let charts = host.model().definitions().charts(sheet.id());
        let shapes = host.shapes(sheet.id());
        let controls = host.model().definitions().controls(sheet.id());
        let mut seen = BTreeSet::new();
        !names.is_empty() && names.iter().all(|name| {
            seen.insert(name) && (charts.iter().any(|chart| chart.name == *name)
                || shapes.iter().any(|shape| shape.name == *name && !shape.name.is_empty())
                || controls.iter().any(|control| !control.name.is_empty() && control.name == *name))
        })
    }

    fn update_selection(&mut self, cause: SelectionCause) {
        (self.selection, self.chart_sheet, self.grouped) = self.window_selection();
        self.runtime_objects = self.chosen_objects();
        self.object_selection = self.runtime_objects.clone();
        self.selection_seq += 1;
        self.selection_cause = cause;
        self.selection_sender = None;
    }

    /// Take in what other faces did to this workbook through the runtime: a selection change an actor other
    /// than a page made becomes one selection event, with the actor as its cause.
    fn follow_runtime(&mut self) {
        use calc_host::automation::{Actor, AppCommand, RuntimeEvent};
        let (mut cause, mut marked) = (None, None);
        if self.page_mark.and_then(|mark| mark.cut_at).is_some_and(|at| at != self.stamp().model) {
            self.page_mark = None;
            let _ = self.runtime.execute_app(Actor::User, AppCommand::Unmark);
        }
        for entry in self.feed.next_batch() {
            if let RuntimeEvent::StatusBar(text) = &entry.event {
                self.status = text.clone();
                self.status_seq += 1;
            }
            if let RuntimeEvent::CopyMark(mark) = &entry.event {
                self.copy_mark = *mark;
                self.copy_mark_seq += 1;
                marked = Some(*mark);
            }
            if let RuntimeEvent::Selection { workbook, window } = entry.event
                && workbook == self.workbook
                && window == self.window_number()
            {
                cause = Some(match entry.actor {
                    Actor::Agent => SelectionCause::Agent { agent: "agent".into() },
                    Actor::User => SelectionCause::Open,
                    Actor::Macro | Actor::Face | Actor::Hosting => SelectionCause::Macro { procedure: String::new() },
                });
                if let Some((_, selected)) = &mut self.scrolled {
                    *selected = true;
                }
            }
            if let RuntimeEvent::Scroll { workbook, window, sheet } = entry.event
                && workbook == self.workbook
                && window == self.window_number()
            {
                self.scrolled = Some((sheet, false));
                self.scroll_seq += 1;
            }
            if let RuntimeEvent::Saved { workbook } = entry.event {
                self.saved_by_code(workbook);
            }
        }
        // A macro can mark the very cells the page did.
        let held = self.runtime.page_copy_id_of(self.workbook);
        if marked.is_some_and(|now| self.page_mark.is_some_and(|page| page.area != now || held != Some(page.copy))) {
            self.page_mark = None;
        }
        if self.selection_moved() {
            self.update_selection(cause.unwrap_or(SelectionCause::Open));
        }
    }

    fn selection(&self) -> Selection {
        let active = self.selection.active;
        Selection {
            seq: self.selection_seq,
            target: self.object_selection.clone().unwrap_or_else(|| {
                match (self.chart_sheet, active) {
                    (Some(chart), _) => SourceRef::Sheet(chart),
                    (None, Some(at)) => SourceRef::Cells {
                        sheet: Sheet::of(at.sheet()),
                        areas: self.selection.areas.iter().copied().map(Area::of).collect(),
                    },
                    (None, None) => SourceRef::Workbook,
                }
            }),
            active: active.map(Key::of),
            grouped: self.grouped.clone(),
            item: None,
        }
    }

    fn record_touch(&mut self, before: Stamp, areas: Option<Vec<GridArea>>, pending: Vec<CellKey>) {
        let revision = self.stamp().model;
        if revision != before.model {
            if self.object_selection.as_ref().and_then(SourceRef::object_names)
                .is_some_and(|(sheet, names)| !self.has_objects(sheet, names))
            {
                self.update_selection(SelectionCause::History);
            }
            self.touches.push_back(Touch {
                revision,
                areas: if revision.0 == before.model.0 + 1 {
                    areas
                } else {
                    None
                },
                pending: pending.into_iter().map(|at| self.result_area(at)).collect(),
            });
            if self.touches.len() > TOUCH_HISTORY {
                self.touches.pop_front();
            }
        }
    }

    fn result_area(&self, at: CellKey) -> GridArea {
        self.session()
            .host()
            .spill_area(at)
            .unwrap_or_else(|| GridArea::cell(at))
    }

    fn record_calculation(&mut self, before: Stamp, progress: Option<&HostProgress>) {
        let stamp = self.stamp();
        let generation = stamp.calc;
        if generation == before.calc {
            return;
        }
        self.execution = match progress {
            Some(HostProgress::Published(delta)) if generation.0 == before.calc.0 + 1 => {
                delta.events().iter().find_map(|event| {
                    let calc_host::CalcEvent::ExecutionObserved(trace) = event else { return None };
                    Some((stamp, calc_skin::query::ExecutionReport {
                        total_entries: trace.total_entries,
                        finished: delta.completion().is_some(),
                        bands: trace.bands.iter().map(|band| calc_skin::query::ExecutionBand {
                            pass: band.pass,
                            workers: band.workers,
                            cells: band.cells.iter().copied().map(Key::of).collect(),
                        }).collect(),
                    }))
                })
            }
            _ => None,
        };
        self.iteration = match progress {
            Some(HostProgress::Published(delta)) if generation.0 == before.calc.0 + 1 => {
                delta.events().iter().rev().find_map(|entry| {
                    let calc_host::CalcEvent::IterationObserved(observed) = entry else { return None };
                    let stop = match observed.stop {
                        calc_host::IterationStop::MaximumIterations => IterationStop::MaximumIterations,
                        calc_host::IterationStop::Converged => IterationStop::Converged,
                        calc_host::IterationStop::NoNumericSample => IterationStop::NoNumericSample,
                    };
                    let mut clock_delays = Vec::new();
                    let held = self.session(); let host = held.host();
                    if let Some(clock) = &self.clock
                        && observed.passes == 1
                        && host.model().definitions().iteration().max_iterations() == 1
                    {
                        for read in &observed.reads {
                            if read.reader == read.source
                                && read.kind == calc_host::IterationReadKind::PriorPass
                                && let Some((source, tick)) = clock.observed_balance(host, read.reader)
                            {
                                clock_delays.push(ClockDelay {
                                    state: Key::of(read.reader), clock: Key::of(source), tick,
                                });
                            }
                        }
                    }
                    Some((stamp, IterationFacts {
                        members: observed.members.iter().copied().map(Key::of).collect(),
                        omitted_members: observed.omitted_members,
                        passes: observed.passes,
                        residual_bits: observed.residual_bits,
                        max_change_bits: observed.max_change_bits,
                        stop,
                        reads: observed.reads.iter().map(|read| IterationRead {
                            reader: Key::of(read.reader),
                            source: Key::of(read.source),
                            current_pass: read.kind == calc_host::IterationReadKind::CurrentPass,
                        }).collect(),
                        reads_limited: observed.reads_limited,
                        clock_delays,
                    }))
                })
            }
            _ => None,
        };
        self.calculation_changes = match progress {
            Some(HostProgress::Published(delta)) if generation.0 == before.calc.0 + 1 => {
                delta.differences().map(|differences| CalculationChanges {
                    stamp,
                    coverage: if !differences.followers_limited && differences.changes.len() as u64 == differences.total {
                        Coverage::Complete
                    } else {
                        Coverage::Partial {
                            done: differences.changes.len() as u64,
                            total: (!differences.followers_limited).then_some(differences.total),
                            why: PartialWhy::Budget,
                        }
                    },
                    values: differences
                        .changes
                        .iter()
                        .map(|change| FormulaResultChange {
                            at: Key::of(change.at),
                            before: query::result_observation(change.before.as_ref()),
                            after: query::result_observation(change.after.as_ref()),
                            spill_anchor: change.spill_anchor.map(Key::of),
                            aliases: Vec::new(),
                        })
                        .collect(),
                })
            }
            _ => None,
        };
        let areas = match progress {
            Some(HostProgress::Published(delta))
                if generation.0 == before.calc.0 + 1
                    && delta.changes().len() + 2 * delta.spill_changes().len()
                        <= MAX_CALC_FOOTPRINT
                    && self
                        .session()
                        .host()
                        .model()
                        .definitions()
                        .pivots()
                        .tables()
                        .next()
                        .is_none() =>
            {
                let changed = delta.changes().iter().map(|change| match *change {
                    ValueChange::Published { at, .. } | ValueChange::Removed { at, .. } => {
                        self.result_area(at)
                    }
                });
                let shapes = delta
                    .spill_changes()
                    .iter()
                    .flat_map(|change| [change.before, change.after].into_iter().flatten());
                Some(changed.chain(shapes).collect())
            }
            _ => None,
        };
        self.calc_touches.push_back(CalcTouch { generation, areas });
        if self.calc_touches.len() > CALC_HISTORY {
            self.calc_touches.pop_front();
        }
    }

    fn check_base(&self, request: &Batch) -> Result<(), Refusal> {
        if request
            .workbook
            .is_some_and(|workbook| workbook != self.stamp().workbook)
        {
            return Err(invalid("This edit belongs to a different workbook"));
        }
        let Some(base) = request.base else {
            return Ok(());
        };
        let current = self.stamp().model;
        if base == current {
            return Ok(());
        }
        // Another program or a macro may have written cells that are no step of ours (dc-rzbl7).
        let written = self.session().host().cells_written_since(base.0);
        if base > current
            || written.is_none() && self
                .touches
                .front()
                .is_none_or(|oldest| oldest.revision.0 > base.0 + 1)
        {
            return Err(Refusal::Conflict {
                base,
                conflicts: vec![Target::Source(SourceRef::Workbook)],
                diffs: Vec::new(),
            });
        }

        let mut expects = request.expects.clone();
        for change in &request.changes {
            match change {
                Change::Model(
                    ModelChange::Enter { at, .. } | ModelChange::PasteText { at, .. } | ModelChange::EnterStyled { at, .. } | ModelChange::RewriteFormula { at, .. },
                ) => {
                    expects.push(batch::source_area(GridArea::cell(cell(*at)?)));
                }
                Change::Model(ModelChange::EnterBound { bound, .. }) => {
                    // A name with no cell has no area to watch: its change needs the current revision.
                    if let query::BoundSlot::Cell(at) = query::bound_slot(self, bound)? {
                        expects.push(batch::source_area(GridArea::cell(at)));
                    }
                }
                Change::Model(ModelChange::ClearContents { areas }
                    | ModelChange::Clear { areas, .. }
                    | ModelChange::Checkboxes { areas, .. }
                    | ModelChange::EnterSelection { areas, .. }
                    | ModelChange::EnterLiteral { areas, .. }) => {
                    for area in areas {
                        expects.push(batch::source_area(grid_area(*area)?));
                    }
                }
                Change::Model(ModelChange::EnterLegacyArray { area, .. }) => {
                    expects.push(batch::source_area(grid_area(*area)?));
                }
                Change::Model(ModelChange::RewriteFormulaRun { extent, .. }) => {
                    expects.push(batch::source_area(grid_area(*extent)?));
                }
                _ => {}
            }
        }
        let mut conflicts = Vec::new();
        for source in expects {
            let areas = query::source_areas(self, &source).ok();
            let meet = |writes: Option<&Vec<GridArea>>| match (writes, &areas) {
                (Some(writes), Some(reads)) => reads.iter().any(|read| {
                    writes
                        .iter()
                        .any(|write| write.intersection(*read).is_some())
                }),
                _ => true,
            };
            let intersects = match &written {
                Some(_) => meet(written.as_ref()),
                None => self
                    .touches
                    .iter()
                    .filter(|touch| touch.revision > base)
                    .any(|touch| meet(touch.areas.as_ref())),
            };
            let target = Target::Source(source);
            if intersects && !conflicts.contains(&target) {
                conflicts.push(target);
            }
        }
        if conflicts.is_empty() {
            Ok(())
        } else {
            Err(Refusal::Conflict { base, conflicts, diffs: Vec::new() })
        }
    }
}

/// Which window of its workbook a page connection shows: one window by number, or whichever the workbook's
/// `ActiveWindow` is when the page acts (HOST_LAYERS 5.7 `attach(window)` and `follow_active`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAttachment {
    Window(u32),
    FollowActive,
}

pub struct SkinHost {
    state: Rc<RefCell<State>>,
    next_connection: Cell<u64>,
    /// The contract version and features new connections speak (UI_PLAN U0.01).
    offer: RefCell<calc_skin::Offer>,
}

/// A number for a runtime's incarnation that differs between two runs of a host and between two runtimes of one
/// run: the time in milliseconds, then a count. It stays below 2^53, so a page can hold it as a number.
fn issue_incarnation() -> u64 {
    static ISSUED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let count = ISSUED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    (snapshot::captured_unix_ms().unwrap_or(0) & ((1 << 43) - 1)) << 10 | (count & 1023)
}

impl SkinHost {
    /// The runtime this host is a face of: what a macro or COM client of the same workbook must join (dc-uhw52).
    pub fn runtime(&self) -> Rc<HostRuntime> {
        self.state.borrow().runtime.clone()
    }

    pub fn new(session: HostSession) -> Self {
        Self::with_read_only(session, false)
    }

    pub fn with_read_only(session: HostSession, read_only: bool) -> Self {
        use calc_host::portability::{HostKind, HostProfile};
        Self::with_host_profile(session, read_only, HostProfile::new(HostKind::local()))
    }

    /// Open a skin connection using the embedder's provisions. The host makes a runtime of its own and
    /// adopts `session` into it, so the one route is [`SkinHost::attach`].
    pub fn with_host_profile(
        session: HostSession,
        read_only: bool,
        host_profile: calc_host::portability::HostProfile,
    ) -> Self {
        let mut session = session;
        // The connection's macro mode starts at Off, and its formulas' outside reach with it
        // (dc-psyfa): denied until the person chooses a level that allows it.
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(calc_skin::MacroSecurity::default()));
        let runtime = HostRuntime::new();
        let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
        Self::attach(runtime, workbook, read_only, host_profile).expect("the session was just adopted")
    }

    /// Attach to workbook `workbook` of `runtime` (HOST_LAYERS 4.10, 5.7): the host holds the runtime's own
    /// session handle and subscribes to its feed. A change another face makes (a macro's `Range.Select`, a
    /// COM client) reaches the page connections as the same events a page edit raises. `None` when the runtime
    /// holds no such workbook.
    pub fn attach(
        runtime: Rc<HostRuntime>,
        workbook: u64,
        read_only: bool,
        host_profile: calc_host::portability::HostProfile,
    ) -> Option<Self> {
        Self::attach_window(runtime, workbook, WindowAttachment::Window(1), read_only, host_profile)
    }

    /// [`SkinHost::attach`] to a named window of the workbook, or to whichever window is its active one when the
    /// page acts. `None` when the runtime holds no such workbook or the window is not open.
    pub fn attach_window(
        runtime: Rc<HostRuntime>,
        workbook: u64,
        window: WindowAttachment,
        read_only: bool,
        host_profile: calc_host::portability::HostProfile,
    ) -> Option<Self> {
        // Macros ask where the parts of a chart stand.
        calc_host::chart::set_chart_measurer(calc_chart_render::places);
        if let WindowAttachment::Window(number) = window
            && !runtime.window_numbers(workbook).contains(&number)
        {
            return None;
        }
        let session = runtime.session_of(workbook)?;
        {
            let mut held = session.borrow_mut();
            held.observe_result_differences();
            held.set_observation_clock(snapshot::captured_unix_ms);
            held.select_default();
        }
        let (opened_at, selection, chart_sheet, grouped) = {
            let number = match window {
                WindowAttachment::Window(number) => number,
                WindowAttachment::FollowActive => runtime.active_window(workbook),
            };
            let held = WindowSession::for_window(session.borrow(), &runtime, workbook, number);
            (held.host().skin_stamp(), held.selection(), held.active_chart().map(Sheet::of),
                held.grouped_worksheets().into_iter().map(Sheet::of).collect())
        };
        let feed = runtime.subscribe();
        let status = runtime.status_bar();
        let copy_mark = runtime.marked_copy();
        Some(Self {
            next_connection: Cell::new(1),
            offer: RefCell::default(),
            state: Rc::new(RefCell::new(State {
                selection,
                grouped,
                chart_sheet,
                object_selection: None,
                runtime_objects: None,
                session,
                runtime,
                workbook,
                window,
                feed,
                status,
                status_seq: 0,
                copy_mark,
                copy_mark_seq: 0,
                page_mark: None,
                copied_objects: None,
                host_profile,
                external_functions: None,
                rtd_connector: None,
                addins: None,
                macros: Default::default(),
                controls: Default::default(),
                selection_seq: 1,
                selection_cause: SelectionCause::Open,
                selection_sender: None,
                touches: VecDeque::new(),
                calc_touches: VecDeque::new(),
                calculation_changes: None,
                execution: None,
                iteration: None,
                workbook_census: RefCell::new(None),
                dependency_atlas: RefCell::new(None),
                read_only,
                opened_at,
                saved_at: opened_at,
                journaled: opened_at.model,
                new_books: 0,
                save_revision: 0,
                scrolled: None,
                scroll_seq: 0,
                save_format: None,
                baseline: None,
                baseline_revision: 0,
                look: None,
                look_revision: 0,
                proposals: BTreeMap::new(),
                proposal_revision: 0,
                chat: agent::Chat::default(),
                shelf: Default::default(),
                clock: None,
                wall_clock: None,
                function_info: RefCell::default(),
                function_info_reader: None,
                number_shortcuts: NumberShortcuts::default(),
                surfaces: Default::default(),
                panes: Default::default(),
                form_panes: Default::default(),
                ribbons: Default::default(),
                surface_settled: Vec::new(),
                waiting_macro: None,
                macro_results: Vec::new(),
                ended_clicks: Vec::new(),
                pressed: None,
                written_files: Vec::new(),
            })),
        })
    }

    /// Have connections made from now on speak `offer` in place of this build's version and features: how a
    /// test stands in for an older or a newer host.
    pub fn set_offer(&self, offer: calc_skin::Offer) {
        *self.offer.borrow_mut() = offer;
    }

    pub fn connect(&self, origin: Origin, policy: WritePolicy) -> Connection {
        let id = self.next_connection.get();
        self.next_connection.set(id + 1);
        let state = self.state.borrow();
        Connection {
            id,
            host: self.state.clone(),
            origin,
            policy,
            offer: self.offer.borrow().clone(),
            agreement: RefCell::new(None),
            formula: RefCell::default(),
            serving: Cell::new(false),
            local: RefCell::new(Local {
                journal: CommandJournal::new(128, 1024 * 1024),
                watches: BTreeMap::new(),
                last_stamp: None,
                last_selection: 0,
                last_chart_sheet: None,
                last_status: state.status.is_none().then_some(state.status_seq),
                last_copy_mark: state.copy_mark.is_none().then_some(state.copy_mark_seq),
                last_written: None,
                last_rtd: 0,
                last_controls: 0,
                last_baseline: 0,
                last_save: 0,
                last_scroll: 0,
                last_look: state.look_revision,
                last_proposal: 0,
                last_addins: 0,
                last_functions: 0,
                last_keys: 0,
                last_macro: 0,
                next_watch: 1,
                next_publication: 1,
                awaiting_tiles: None,
                previewed: None,
                last_client_seq: 0,
                last_scroll_seq: 0,
                macro_review: Default::default(),
                macro_views: Vec::new(),
                macro_ended: false,
                customization: None,
                secret: None,
                last_secret: 0,
            }),
        }
    }

    /// Whether the workbook still has pending calculation slices to advance.
    /// None is due while a macro waits at a prompt or for a time. A macro that runs in slices is such work too.
    pub fn has_pending_calculation(&self) -> bool {
        let state = self.state.borrow();
        state.macro_runs()
            || !state.runtime.macro_waits() && (state.session().has_pending_calculation() || state.calculating_beside().is_some())
    }

    /// Whether the calculation in progress calculates every formula again. A new value from a live data server would
    /// start it from the beginning, with every add-in function in it, so the servers keep theirs until it ends.
    pub fn calculates_everything(&self) -> bool {
        self.state.borrow().session().host().calculates_everything()
    }

    /// What the calculation in progress is at, in words for a diagnostic log; empty while there is none. The
    /// part after `;` changes as it goes on.
    pub fn describe_calculation(&self) -> String {
        let state = self.state.borrow();
        let session = state.session();
        if !session.has_unfinished_calculation() {
            return String::new();
        }
        let host = session.host();
        let yes = |held: bool| if held { "yes" } else { "no" };
        format!(
            "active, can go on: {}, a macro waits: {}, waits for outside answers: {}; {}%",
            yes(host.has_pending_calculation()),
            yes(state.runtime.macro_waits()),
            yes(!host.pending_async().is_empty()),
            host.calculation_percent().map_or("?".into(), |percent| percent.to_string()),
        )
    }

    /// Drive one host calculation slice. A carrier calls this while work remains.
    pub fn advance(&self) -> bool {
        self.advance_within(None)
    }

    /// [`Self::advance`] with at most `formulas` evaluated, for a carrier that measures how long they take.
    pub fn advance_at_most(&self, formulas: usize) -> bool {
        self.advance_within(Some(calc_host::WorkBudget::evaluations(formulas)))
    }

    fn advance_within(&self, budget: Option<calc_host::WorkBudget>) -> bool {
        let mut state = self.state.borrow_mut();
        if state.take_turn() {
            drop(state);
            self.show_waiting_prompt();
            return self.has_pending_calculation();
        }
        if state.runtime.macro_waits() {
            return false;
        }
        if state.session().has_pending_calculation() {
            let before = state.stamp();
            let progress = {
                let mut session = state.session_mut();
                match budget {
                    Some(budget) => session.advance_calculation_within(budget),
                    None => session.advance_calculation(),
                }
            };
            state.record_calculation(before, Some(&progress));
        } else if let Some(session) = state.calculating_beside() {
            session.borrow_mut().advance_calculation();
        }
        let pending = state.session().has_pending_calculation() || state.calculating_beside().is_some();
        drop(state);
        self.show_waiting_prompt();
        pending
    }

    /// Show the page the prompt of an event handler, or of a macro the application started, that waits now. A
    /// carrier calls this after it runs a due `Application.OnTime` macro.
    pub fn show_waiting_prompt(&self) {
        waiting_macro::show_started(&self.state, None);
    }

    /// A UserForm's window has input for its form. The macro of a modal form that waits for it goes on; otherwise
    /// the modeless forms take theirs. Whether the page may have news of it.
    pub fn form_input_came(&self) -> Result<bool, String> {
        if waiting_macro::resume_form(&self.state) {
            self.show_waiting_prompt();
            return Ok(true);
        }
        // The project of a macro that waits for something else runs nothing meanwhile, and neither do its forms.
        let before = {
            // A message can come while a call of this workbook's waits: the form takes its input at the next one.
            let Ok(state) = self.state.try_borrow() else { return Ok(false) };
            if state.runtime.macro_waits() {
                return Ok(false);
            }
            state.stamp()
        };
        let taken = calc_host_vba::calcforms::serve_modeless();
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.record_macro_changes(before, "UserForm");
        }
        self.show_waiting_prompt();
        taken.map(|()| true)
    }

    /// The file dialog that a macro waits for, in a program that shows its own
    /// ([`HostRuntime::show_file_dialogs`](calc_host::automation::HostRuntime::show_file_dialogs)). It is given once, and
    /// the macro waits until [`Self::choose_files`].
    pub fn wanted_files(&self) -> Option<calc_object_model::FileDialog> {
        waiting_macro::wanted_files(&self.state)
    }

    /// The macro that waits for [`Self::wanted_files`] goes on with the paths that the person chose; `None` when they
    /// cancelled. Whether the page may have news of it.
    pub fn choose_files(&self, chosen: Option<Vec<String>>) -> bool {
        let went = waiting_macro::choose_files(&self.state, chosen);
        if went {
            self.show_waiting_prompt();
        }
        went
    }

    /// The program's keyboard formats apply to each workbook opened on this connection.
    pub fn set_number_shortcuts(&self, shortcuts: NumberShortcuts) {
        self.state.borrow_mut().number_shortcuts = shortcuts;
    }

    /// Gives NOW and TODAY of this workbook, and of each one this view opens, the time `source`
    /// tells (a 1900-system serial date and time).
    pub fn set_wall_clock(&self, source: fn() -> Option<f64>) {
        let mut state = self.state.borrow_mut();
        state.wall_clock = Some(source);
        state.session_mut().set_clock(source());
    }

    /// How this program reads the file that stands beside a workbook and describes its functions.
    pub fn set_function_info_reader(&self, read: FunctionInfoReader) {
        self.state.borrow_mut().function_info_reader = Some(read);
    }

    /// Adds the local RTD clock for this workbook and subsequent opens on the carrier.
    pub fn enable_model_clock(&self) {
        let mut state = self.state.borrow_mut();
        if state.clock.is_none() {
            let clock = state.session_mut().install_model_clock();
            state.clock = Some(clock);
        }
    }

    /// Publish due values through the workbook's ordinary sequenced RTD input, and go on with a macro whose
    /// `Application.Wait` is over. Whether the page has news of either.
    pub fn advance_model_clock(&self, elapsed: std::time::Duration) -> bool {
        let resumed = waiting_macro::resume_due(&self.state);
        if resumed {
            self.show_waiting_prompt();
        }
        let mut state = self.state.borrow_mut();
        let Some(clock) = state.clock.as_ref().filter(|_| !state.runtime.macro_waits()) else {
            return resumed;
        };
        let idle = !state.session().has_unfinished_calculation();
        let over = if idle {
            let session = state.session();
            clock.release(elapsed, &|topic, lease| session.host().reads_rtd_topic(topic, lease))
        } else {
            Vec::new()
        };
        let updates = clock.advance(elapsed, idle);
        for (topic, lease) in over {
            state.session_mut().retire_rtd(topic, lease);
        }
        let mut changed = resumed;
        for update in updates {
            changed |= state.session_mut().update_rtd(
                update.topic, update.lease, update.sequence, update.value,
            ) == calc_host::RtdDisposition::Accepted;
        }
        changed
    }

    /// Publish the application's add-in registry to this workbook and carry it into the next
    /// workbook this view opens. The application keeps the add-in providers alive.
    pub fn set_external_functions(&self, functions: CallableTable) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        let mut registry = functions.clone();
        if let Some(project) = state.macros.installed_functions() {
            registry.put_over(&project)?;
        }
        state.external_functions = Some(functions);
        state.shelf.new_functions();
        drop(state);
        self.with_session(SelectionCause::Open, |session| session.set_user_functions(registry));
        Ok(())
    }

    /// Connect this workbook's RTD reads, and those of the next workbook this view opens, to the
    /// application's RTD client (a loaded add-in set's). The model clock, when installed, keeps
    /// its own topic and passes the others on.
    pub fn set_rtd_connector(&self, connector: Rc<dyn calc_host::RtdConnector>) {
        let mut state = self.state.borrow_mut();
        state.rtd_connector = Some(connector.clone());
        state.shelf.new_functions();
        match state.clock.clone() {
            Some(clock) => clock.set_fallback(connector),
            None => state.session_mut().set_rtd_connector(connector),
        }
    }

    /// A whole sheet as it prints, for a program that writes the pages to a file. A window asks for its preview through
    /// a query, whose limits are narrower.
    pub fn print_sheet(&self, sheet: Sheet) -> Result<calc_skin::WorksheetPrint, Refusal> {
        query::print_sheet(&self.state.borrow(), sheet)
    }

    /// The calculations that ended since the last call, for the program's native add-ins.
    pub fn take_calculation_endings(&self) -> calc_host::CalculationEndings {
        self.state.borrow_mut().session_mut().take_calculation_endings()
    }

    /// Lets the native application perform its existing file or automation operation on this session.
    /// Look at the workbook. `None` while something else changes it.
    pub fn read_session<R>(&self, read: impl FnOnce(&HostSession) -> R) -> Option<R> {
        self.state.try_borrow().ok().map(|state| read(&state.session()))
    }

    pub fn with_session<R>(
        &self,
        cause: SelectionCause,
        apply: impl FnOnce(&mut HostSession) -> R,
    ) -> R {
        let mut state = self.state.borrow_mut();
        let before = state.stamp();
        let result = apply(&mut state.session_mut());
        if state.selection_moved() {
            state.update_selection(cause);
        }
        state.record_touch(before, None, Vec::new());
        state.record_calculation(before, None);
        drop(state);
        self.show_waiting_prompt();
        result
    }
}

type AnswerResult = Result<Answer<serde_json::Value>, Refusal>;

struct Watch {
    query: WorkbookQuery,
    budget: Budget,
    answer: Option<AnswerResult>,
    footprint: Option<GridArea>,
}

impl Watch {
    /// The answer now. A cold start or a busy computer can make a short answer late, and nothing in the workbook need
    /// change after that, so a refusal for time alone would stand for good: it is asked again with twice the
    /// time, up to 64 times what the page allowed.
    fn answer_now(&self, state: &State) -> AnswerResult {
        let mut budget = self.budget;
        loop {
            let answer = query::answer(state, &self.query, budget);
            let late = matches!(&answer, Err(Refusal::OverBudget { counts, .. })
                if counts.millis > budget.millis && counts.cells <= budget.cells && counts.nodes <= budget.nodes
                    && counts.edges <= budget.edges && counts.bytes <= budget.bytes);
            if !late || budget.millis == 0 || budget.millis >= self.budget.millis.saturating_mul(64) {
                return answer;
            }
            budget.millis = budget.millis.saturating_mul(2);
        }
    }
}

struct Local {
    journal: CommandJournal<Result<Stamp, Refusal>>,
    watches: BTreeMap<WatchId, Watch>,
    last_stamp: Option<Stamp>,
    last_selection: u64,
    last_chart_sheet: Option<Sheet>,
    /// The changes of the application's status and marked copy this connection was told, or `None` when the
    /// first frame is still to say what they are.
    last_status: Option<u64>,
    last_copy_mark: Option<u64>,
    /// What this connection was told is on the system clipboard.
    last_written: Option<calc_host::automation::WrittenCopy>,
    last_rtd: u64,
    last_controls: u64,
    last_baseline: u64,
    last_save: u64,
    last_scroll: u64,
    last_look: u64,
    last_proposal: u64,
    last_addins: u64,
    last_functions: u64,
    last_keys: u64,
    last_macro: u64,
    next_watch: u64,
    next_publication: u64,
    awaiting_tiles: Option<u64>,
    last_client_seq: u64,
    last_scroll_seq: u64,
    macro_review: macros::PendingReview,
    macro_views: Vec<ViewRequest>,
    macro_ended: bool,
    /// The ribbon settings file this connection read or wrote last.
    customization: Option<customization::Kept>,
    /// A password for the next operation that names it ([`WorkbookRequest::HoldSecret`]), and the last handle given.
    secret: Option<(calc_skin::SecretHandle, protection::Secret)>,
    last_secret: u64,
    /// What the last preview prepared, for the commit of the same change. Any request that can change what a
    /// preparation reads lets it go.
    previewed: Option<Previewed>,
}

/// A change as a preview prepared it, and what that was made from.
struct Previewed {
    request: Batch,
    base: Stamp,
    selection_seq: u64,
    copied: Option<CopiedCells>,
    prepared: batch::Prepared,
}

impl Previewed {
    /// The preparation, if `request` is the same change of the same workbook, selection and copy.
    fn of(self, request: &Batch, state: &State, copied: Option<&CopiedCells>) -> Option<batch::Prepared> {
        let same_copy = match (&self.copied, copied) {
            (None, None) => true,
            (Some(then), Some(now)) => {
                (then.workbook, then.id) == (now.workbook, now.id) && Rc::ptr_eq(&then.snapshots, &now.snapshots)
            }
            _ => false,
        };
        let same = same_copy
            && self.base == state.stamp()
            && self.selection_seq == state.selection_seq
            && (self.request.workbook, self.request.base) == (request.workbook, request.base)
            && (&self.request.expects, self.request.selection_seq) == (&request.expects, request.selection_seq)
            && self.request.changes == request.changes;
        same.then_some(self.prepared)
    }
}

struct CopiedCells {
    workbook: WorkbookId,
    id: u64,
    snapshots: Rc<[CopySnapshot]>,
}

/// Carries out one command of the page and records what it touched, for the connections to hear.
fn dispatch(state: &mut State, intent: SkinIntent) -> Result<Stamp, Refusal> {
    let before = state.stamp();
    let definitions = state.session().host().model().definitions().clone();
    let audit = match &intent {
        SkinIntent::Undo => proposal::history_trail_event(state, false),
        SkinIntent::Redo => proposal::history_trail_event(state, true),
        _ => None,
    };
    if let Some(source) = state.wall_clock
        && matches!(intent, SkinIntent::Recalculate | SkinIntent::Calculate { .. } | SkinIntent::Rebuild)
    {
        state.session_mut().set_clock(source());
    }
    let steps = audit.is_some() || matches!(intent, SkinIntent::Undo | SkinIntent::Redo);
    let receipt = state.session_mut().dispatch(intent);
    if let Some(error) = receipt.error {
        return Err(batch::refusal(error));
    }
    if let Some(audit) = audit {
        state.session_mut().record_trail(vec![audit]).map_err(batch::refusal)?;
    }
    if state.selection_moved() {
        // A chart or a shape whose change is undone stays selected; a step in the cells shows these.
        let kept = state.object_selection.clone().filter(|target| steps
            && receipt.committed.as_ref().is_none_or(|commit| commit.input_writes().is_empty())
            && target.object_names().is_some_and(|(sheet, names)| {
                state.session().selection().active.is_some_and(|at| Sheet::of(at.sheet()) == sheet) && state.has_objects(sheet, names)
            }));
        if let Some((sheet, names)) = kept.as_ref().and_then(SourceRef::object_names)
            && state.runtime.active_window(state.workbook) == state.window_number()
        {
            state.session_mut().hold_chart_events(true);
            state.runtime.select_objects(&mut state.session_mut(), state.workbook, sheet.id(), names);
            state.session_mut().hold_chart_events(false);
        }
        state.update_selection(SelectionCause::History);
        if kept.is_some() {
            state.object_selection = kept;
        }
    }
    let pending = receipt
        .committed
        .as_ref()
        .map_or_else(Vec::new, |commit| commit.pending().to_vec());
    state.record_calculation(before, receipt.recalc.as_ref());
    // Undo can restore names and cells together, so a cell-only footprint would hide the name change.
    let same_definitions = Arc::ptr_eq(&definitions, state.session().host().model().definitions());
    state.record_touch(
        before,
        receipt.committed.and_then(|change| {
            (same_definitions && !change.input_writes().is_empty())
                .then(|| change.input_writes().to_vec())
        }),
        pending,
    );
    Ok(state.stamp())
}

/// What a page's Copy left on the runtime's clipboard (the one owner of the marked copy): `None` once anything cleared it
/// or a macro's own `Range.Copy` replaced it.
fn copied_cells(state: &State) -> Option<CopiedCells> {
    state.runtime.renew_page_copy(state.workbook, &state.session());
    let (page, snapshots) = state.runtime.page_copy(state.workbook)?;
    Some(CopiedCells { workbook: state.stamp().workbook, id: page.id, snapshots })
}

impl State {
    /// Whether `batch` pastes cells that were copied in another workbook.
    fn pastes_from_elsewhere(&self, batch: &Batch) -> bool {
        batch.changes.iter().any(|change| matches!(change, Change::Model(ModelChange::PasteCopied { .. })))
            && copied_cells(self).is_some_and(|copied| {
                copied.snapshots.iter().any(|snapshot| !snapshot.is_of(self.session().host()))
            })
    }
}

fn capture_copy(state: &State, areas: &[GridArea], cut: bool) -> Result<Vec<CopySnapshot>, Refusal> {
    let first = areas.first().ok_or_else(|| invalid("Select cells to copy."))?;
    let session = state.session();
    let take = if cut { CopySnapshot::capture_areas } else { CopySnapshot::capture_copy };
    let capture = |ranges: &[GridArea]| take(session.host(), ranges)
        .map_err(|error| Refusal::Excel { reason: error.to_string() });
    if areas.iter().all(|area| area.sheet() == first.sheet()) {
        return Ok(vec![capture(areas)?]);
    }
    // Recovery replays the explicit sheets, independently of the current selection.
    let per_sheet = cell_format::areas_per_sheet(areas, None)?;
    let mut copies = Vec::new();
    for ranges in areas.chunks(per_sheet) {
        let copy = capture(ranges)?;
        batch::check_group_size(copy.area(), areas.len())?;
        copies.push(copy);
    }
    Ok(copies)
}

pub struct Connection {
    id: u64,
    host: Rc<RefCell<State>>,
    origin: Origin,
    policy: WritePolicy,
    /// What this end speaks, and what it settled with the client's Hello (UI_PLAN U0.01). Packets are refused
    /// until there is an agreement; the typed [`WorkbookPort`] calls of the same program need none.
    offer: calc_skin::Offer,
    agreement: RefCell<Option<calc_skin::Agreement>>,
    formula: RefCell<Option<calc_formula_host::FormulaHost>>,
    local: RefCell<Local>,
    /// Set while a packet is being served on this connection (dc-svebc): a call that arrives under it, from an event
    /// handler the runtime raised, is refused instead of borrowing what the outer call holds.
    serving: Cell<bool>,
}

impl Drop for Connection {
    /// A connection that is gone can answer nothing: whoever waits on one of its surfaces is told once.
    fn drop(&mut self) {
        let settled = self.host.try_borrow_mut().map(|mut state| {
            state.client_left(self.id);
            state.surfaces.detach(self.id)
        }).unwrap_or_default();
        surfaces::run(settled);
    }
}

/// Held while one packet is served; it releases the connection when dropped.
struct Serving<'a>(&'a Cell<bool>);
impl Drop for Serving<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl Connection {
    /// Whether the objects the batch pastes are those this page copied: every page numbers its own copies.
    fn holds_objects(&self, state: &State, request: &Batch) -> Result<(), Refusal> {
        let pastes = request.changes.iter().any(|change| matches!(change, Change::Model(ModelChange::PasteObjects { .. })));
        if pastes && state.copied_objects.as_ref().is_none_or(|(connection, ..)| *connection != self.id) {
            return Err(invalid("Copy the objects again before pasting."));
        }
        Ok(())
    }

    fn formula_request(
        &self,
        request: impl FnOnce(&mut calc_formula_host::FormulaHost) -> Result<FormulaAnswer, Refusal>,
    ) -> Result<WorkbookReply, Refusal> {
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        let mut host = self.formula.borrow_mut();
        request(host.get_or_insert_with(Default::default)).map(WorkbookReply::Formula)
    }

    fn check_write(&self, state: &State) -> Result<(), Refusal> {
        if state.runtime.macro_waits() {
            Err(state.macro_waits())
        } else if state.read_only {
            Err(Refusal::ReadOnly)
        } else if matches!(self.policy, WritePolicy::Look | WritePolicy::Propose) {
            Err(Refusal::PolicyRefused)
        } else {
            Ok(())
        }
    }

    fn select_source(
        &self,
        state: &mut State,
        target: SourceRef,
        active: Option<Key>,
        cause: SelectionCause,
    ) -> Result<(), Refusal> {
        let objects = target.object_names();
        let (mut areas, active) = if let Some((owner, names)) = objects {
            let sheet = query::checked_sheet(state.session().host(), owner)?;
            if !state.has_objects(owner, names)
                || matches!(target, SourceRef::Objects { .. }) && names.len() < 2
            {
                return Err(invalid("Choose available worksheet objects"));
            }
            let cell = active.map(cell).transpose()?
                .or_else(|| state.selection.active.filter(|cell| cell.sheet() == sheet))
                .unwrap_or_else(|| CellKey::new(sheet, 1, 1).expect("A1 is in every worksheet"));
            if cell.sheet() != sheet {
                return Err(invalid("The active cell is outside the object's worksheet"));
            }
            let areas = if state.selection.active == Some(cell) && !state.selection.areas.is_empty() {
                state.selection.areas.clone()
            } else {
                vec![GridArea::cell(cell)]
            };
            (areas, Some(Key::of(cell)))
        } else {
            (query::source_areas(state, &target)?, active)
        };
        let first = areas.first().ok_or_else(|| invalid("Selection is empty"))?;
        if areas.iter().any(|area| area.sheet() != first.sheet()) {
            return Err(invalid("Selection areas must share one worksheet"));
        }
        let mut active = active
            .map(cell)
            .transpose()?
            .unwrap_or_else(|| first.first());
        if !areas.iter().any(|area| area.contains(active)) {
            return Err(invalid("The active cell is outside selection"));
        }
        // A navigation destination (including Go To and the Name Box) can be
        // inside a merge. Resolve it before publishing the new active cell.
        // Client echoes already carry the selection made by the gesture.
        if matches!(target, SourceRef::Cells { .. } | SourceRef::Name { .. }) && !matches!(cause, SelectionCause::ClientEcho { .. }) {
            let merges = state.session().host().merged_areas(active.sheet());
            if let Some(merged) = merges.iter().find(|area| area.contains(active)) {
                active = merged.first();
            }
            for area in &mut areas {
                *area = calc_skin::grid::expand_for_merges(*area, merges.iter().copied());
            }
        }
        if objects.is_some() {
            state.session_mut().hold_chart_events(true);
        }
        // A page's own gesture is a runtime command like any other face's (HOST_LAYERS 4.10, 5.5).
        let selected = state
            .runtime
            .execute_view(
                calc_host::automation::Actor::User,
                calc_host::automation::ViewCommand::Select {
                    workbook: state.workbook,
                    window: state.window_number(),
                    selection: HostSelection { active: Some(active), areas },
                },
            )
            .map_err(|error| Refusal::Excel { reason: error.description() });
        if let Some((sheet, names)) = objects
            && selected.is_ok()
            && state.runtime.active_window(state.workbook) == state.window_number()
        {
            state.runtime.select_objects(&mut state.session_mut(), state.workbook, sheet.id(), names);
        }
        if objects.is_some() {
            state.session_mut().hold_chart_events(false);
        }
        selected?;
        state.update_selection(cause);
        if objects.is_some() {
            state.object_selection = Some(target);
        }
        Ok(())
    }
}

impl WorkbookPort for Connection {
    fn capabilities(&self) -> Capabilities {
        query::capabilities(&self.host.borrow())
    }

    fn ask(&self, query: WorkbookQuery, budget: Budget) -> AnswerResult {
        if matches!(query, WorkbookQuery::Objects { .. } | WorkbookQuery::PrintPreview { .. }) {
            self.host.borrow_mut().draw_sheet_controls();
        }
        query::answer(&self.host.borrow(), &query, budget)
    }

    fn watch(&self, query: WorkbookQuery, budget: Budget) -> Result<WatchId, Refusal> {
        let mut local = self.local.borrow_mut();
        if local.watches.len() >= MAX_WATCHES {
            return Err(invalid("Too many workbook watches"));
        }
        let id = WatchId(local.next_watch);
        local.next_watch += 1;
        local.watches.insert(
            id,
            Watch {
                query,
                budget,
                answer: None,
                footprint: None,
            },
        );
        Ok(id)
    }

    fn unwatch(&self, watch: WatchId) {
        self.local.borrow_mut().watches.remove(&watch);
    }

    fn select(&self, selection: Selection, client_seq: u64) -> Result<(), Refusal> {
        if selection.item.is_some() {
            return Err(unavailable("dc-s2xup", "Presentation-item selection"));
        }
        let mut local = self.local.borrow_mut();
        if client_seq <= local.last_client_seq {
            return Err(Refusal::StaleSelection);
        }
        local.last_client_seq = client_seq;
        let mut state = self.host.borrow_mut();
        let cause = SelectionCause::ClientEcho { client_seq };
        if selection.grouped != state.grouped {
            // A tab gesture changes the group around the same cell selection. A delayed
            // request cannot put a different range or another sheet into that group.
            let shown = state.selection();
            if !matches!(selection.target, SourceRef::Cells { .. })
                || selection.target != shown.target || selection.active != shown.active
            {
                return Err(Refusal::StaleSelection);
            }
            let sheets = selection.grouped.iter().map(|sheet| sheet.id()).collect::<Vec<_>>();
            state.runtime.select_worksheets(
                calc_host::automation::Actor::User, state.workbook, state.window_number(), &sheets,
            ).map_err(|error| Refusal::Excel { reason: error.description() })?;
            state.update_selection(cause);
        } else if let (SourceRef::Sheet(sheet), None) = (&selection.target, selection.active) {
            state.runtime.execute_view(
                calc_host::automation::Actor::User,
                calc_host::automation::ViewCommand::Activate {
                    workbook: state.workbook,
                    window: state.window_number(),
                    sheet: sheet.id(),
                },
            ).map_err(|error| Refusal::Excel { reason: error.description() })?;
            state.update_selection(cause);
        } else {
            self.may_select(&state, &selection.target)?;
            self.select_source(&mut state, selection.target, selection.active, cause)?;
        }
        state.selection_sender = Some(self.id);
        Ok(())
    }

    fn navigate(&self, target: Target) -> Result<(), Refusal> {
        let mut state = self.host.borrow_mut();
        // Excel 16.0.20729 stays where it is when a name leads to a hidden sheet.
        if let Target::Typed(SourceRef::Cells { sheet, .. }) = &target {
            let held = state.session();
            let host = held.host();
            let id = query::checked_sheet(host, *sheet)?;
            let hidden = host.model().sheet_by_id(id).filter(|tab| tab.visibility() != calc_doc_model::SheetVisibility::Visible);
            if let Some(tab) = hidden {
                return Err(Refusal::Excel {
                    reason: format!("These cells are on the hidden sheet {}. Unhide the sheet to go there.", tab.name().text().to_string_lossy()),
                });
            }
        }
        // A sheet comes back with its own selection, a key goes where protection lets it, and the Name Box anywhere.
        let checked = !matches!(target, Target::Sheet(_) | Target::LimitedKey(_) | Target::Typed(_));
        let (source, active) = match target {
            Target::LimitedKey(key) => {
                let Some(at) = protection::key_destination(&state, key)? else { return Ok(()) };
                (batch::source_area(GridArea::cell(at)), None)
            }
            Target::ReturnToCells => {
                // Object selection overlays the window's cells. They already
                // contain the right areas and active cell, even after Tab.
                if state.object_selection.is_some() {
                    state.runtime.select_no_object(&mut state.session_mut());
                    state.update_selection(SelectionCause::Open);
                }
                return Ok(());
            }
            Target::Source(source) | Target::Typed(source) => (source, None),
            Target::Sheet(sheet) => {
                let id = query::checked_sheet(state.session().host(), sheet)?;
                let selection = state.session().selection_on(id);
                (SourceRef::Cells { sheet, areas: selection.areas.iter().copied().map(Area::of).collect() },
                    selection.active.map(Key::of))
            }
            Target::Anchor(id) => (query::anchor_source(&state, id)?, None),
            Target::Item(_) => {
                return Err(unavailable("dc-aje2v", "Navigation to presentation items"));
            }
            Target::Boundary(boundary) => {
                let active = state.selection.active.ok_or_else(|| invalid("No worksheet cell is selected"))?;
                let at = calc_host::sheet_boundary(state.session().host(), active, boundary)
                    .ok_or_else(|| invalid("Navigation destination is outside the worksheet"))?;
                (batch::source_area(GridArea::cell(at)), None)
            }
            Target::ExtendToBoundary(boundary) => {
                let active = state.selection.active.ok_or_else(|| invalid("No worksheet cell is selected"))?;
                // A row boundary moves the free corner horizontally. Keep the
                // rows already selected, including the far edge of a merge.
                let from = match (boundary, state.selection.areas.as_slice()) {
                    (SheetBoundary::RowStart | SheetBoundary::RowEnd, [selected]) => {
                        cell(Area::of(*selected).opposite(Key::of(active)))?
                    }
                    _ => active,
                };
                let to = calc_host::sheet_boundary(state.session().host(), from, boundary)
                    .ok_or_else(|| invalid("Navigation destination is outside the worksheet"))?;
                let area = GridArea::new(active, to).expect("navigation stays on the source worksheet");
                (batch::source_area(area), Some(Key::of(active)))
            }
            Target::DataEdge { direction, extend } => {
                let active = state.selection.active.ok_or_else(|| invalid("No worksheet cell is selected"))?;
                let from = if extend {
                    let [selected] = state.selection.areas.as_slice() else {
                        return Err(unavailable("dc-s2xup", "Extending multiple selection areas to a data edge"));
                    };
                    let (rectangle, anchor) = (Area::of(*selected), Key::of(active));
                    let Area(first, last) = rectangle;
                    // Extending left or up leaves a merged anchor's top-left
                    // address inside the selection. Its far edges still mark
                    // the active corner, just as they do for Shift+Arrow.
                    let corner = |end: Key| {
                        (first.2 == anchor.2 || last.2 == end.2) && (first.3 == anchor.3 || last.3 == end.3)
                    };
                    if !corner(anchor) && !state.session().host().merged_areas(active.sheet()).iter().any(|area| {
                        area.first() == active && selected.contains(area.last())
                            && corner(Key::of(area.last()))
                    }) {
                        return Err(unavailable("dc-s2xup", "Extending from inside a selection to a data edge"));
                    }
                    cell(rectangle.opposite(anchor))?
                } else {
                    active
                };
                let to = calc_host::data_edge(state.session().host(), from, direction);
                let area = if extend {
                    GridArea::new(active, to).expect("navigation stays on the source worksheet")
                } else {
                    GridArea::cell(to)
                };
                (
                    batch::source_area(area),
                    Some(Key::of(if extend { active } else { to })),
                )
            }
        };
        let cause = match &self.origin {
            Origin::Agent { agent, .. } => SelectionCause::Agent {
                agent: agent.clone(),
            },
            Origin::Macro { procedure, .. } => SelectionCause::Macro {
                procedure: procedure.clone(),
            },
            _ => SelectionCause::Open,
        };
        if checked {
            self.may_select(&state, &source)?;
        }
        self.select_source(&mut state, source, active, cause)
    }

    fn preview(&self, request: &Batch, depth: PreviewDepth) -> Result<Preview, Refusal> {
        let mut state = self.host.borrow_mut();
        let base = state.stamp();
        let mut local = self.local.borrow_mut();
        local.previewed = None;
        let access = if !state.read_only && self.policy == WritePolicy::Propose
            && matches!(self.origin, Origin::Agent { .. })
        {
            Ok(())
        } else {
            self.check_write(&state)
        };
        let copied = copied_cells(&state);
        let staged = match access.and_then(|()| self.holds_objects(&state, request)).and_then(|()| {
            batch::prepare(&mut state, request, copied.as_ref())
        }) {
            Ok(staged) => staged,
            Err(refusal) => return Ok(Preview {
                base,
                writes: Vec::new(),
                properties: Vec::new(),
                effects: Vec::new(),
                presentation: Vec::new(),
                warnings: Vec::new(),
                refusal: Some(refusal),
            }),
        };
        let mut preview = staged.preview.clone();
        if let PreviewDepth::WithEffects { budget } = depth {
            effects::append(state.session().host(), &mut preview, staged.after.clone(), budget);
        }
        local.previewed = Some(Previewed {
            request: request.clone(), base, selection_seq: state.selection_seq, copied, prepared: staged,
        });
        Ok(preview)
    }

    fn commit(&self, request: Batch) -> Result<Stamp, Refusal> {
        let mut state = self.host.borrow_mut();
        self.check_write(&state)?;
        let id = request
            .id
            .parse::<u64>()
            .ok()
            .filter(|id| *id > 0 && id.to_string() == request.id)
            .ok_or_else(|| invalid("A command ID must be a positive serial number"))?;
        let payload =
            serde_json::to_string(&request).map_err(|error| invalid(error.to_string()))?;
        let before = state.stamp();
        let mut local = self.local.borrow_mut();
        let command = CommandStamp {
            id,
            workbook: before.workbook.0,
            base_revision: before.model.0,
        };
        if let Some(receipt) = local
            .journal
            .admit(command, before.workbook.0, before.model.0, &payload)
            .map_err(|error| invalid(error.to_string()))?
        {
            return receipt;
        }
        let copied = copied_cells(&state);
        let previewed = local.previewed.take().and_then(|previewed| previewed.of(&request, &state, copied.as_ref()));
        let result =
            (|| {
                self.holds_objects(&state, &request)?;
                let mut prepared = match previewed {
                    Some(prepared) => prepared,
                    None => batch::prepare(&mut state, &request, copied.as_ref())?,
                };
                let Some(kind) = prepared.preview.kind() else {
                    return Ok(before);
                };
                // A client of contract 1.2 or before asks its person and cannot say so.
                if prepared.unconfirmed && self.agreement.borrow().as_ref().is_none_or(|agreed| agreed.minor >= 3) {
                    return Err(invalid("Confirm that this sheet and what it holds are to be deleted."));
                }
                let mut targets = Vec::new();
                let mut cells_touched = BTreeSet::new();
                for write in &prepared.preview.writes {
                    cells_touched.insert(write.at);
                    targets.push(Target::Source(batch::source_area(GridArea::cell(cell(
                        write.at,
                    )?))));
                }
                let mut formatted = Vec::new();
                let mut scope_changed = false;
                for property in &prepared.preview.properties {
                    let source = match property {
                        ModelPropertyDiff::CellMoved { from, to } => {
                            for at in [*from, *to] {
                                let target = Target::Source(batch::source_area(GridArea::cell(cell(at)?)));
                                if !targets.contains(&target) {
                                    targets.push(target);
                                }
                            }
                            continue;
                        }
                        ModelPropertyDiff::DefinedName { scope, before, after } => {
                            scope_changed = true;
                            for name in before.iter().chain(after) {
                                let target = Target::Source(SourceRef::Name {
                                    scope: scope.clone(), name: name.name.clone(),
                                });
                                if !targets.contains(&target) {
                                    targets.push(target);
                                }
                            }
                            continue;
                        }
                        ModelPropertyDiff::WorksheetInserted { sheet, .. }
                        | ModelPropertyDiff::WorksheetRenamed { sheet, .. } => SourceRef::Sheet(*sheet),
                        ModelPropertyDiff::CellFormat { at, .. } => {
                            let area = GridArea::cell(cell(*at)?);
                            formatted.push(area);
                            if cells_touched.insert(*at) {
                                targets.push(Target::Source(batch::source_area(area)));
                            }
                            continue;
                        }
                        ModelPropertyDiff::Scope { source, .. } => source.clone(),
                        // The style table's own entry stands for it.
                        ModelPropertyDiff::NumberFormat { .. } => continue,
                        ModelPropertyDiff::AddedScenario { scenario, .. }
                        | ModelPropertyDiff::EditedScenario { scenario, .. } => SourceRef::Sheet(scenario.sheet),
                    };
                    scope_changed = true;
                    let target = Target::Source(source);
                    if !targets.contains(&target) {
                        targets.push(target);
                    }
                }
                for change in &prepared.preview.presentation {
                    let anchor = match change {
                        PresentationChange::Bind { anchor, .. }
                        | PresentationChange::RemoveAnchor { anchor }
                        | PresentationChange::PutNote { anchor, .. } => Some(*anchor),
                        PresentationChange::RemoveNote { id } => state
                            .session()
                            .host()
                            .model()
                            .view_part()
                            .note(*id)
                            .map(|note| note.anchor),
                        _ => None,
                    };
                    if let Some(anchor) = anchor {
                        let target = Target::Anchor(anchor);
                        if !targets.contains(&target) {
                            targets.push(target);
                        }
                    }
                }
                let label = request.label.clone().unwrap_or_else(|| {
                    match prepared.preview.writes.as_slice() {
                        [write] => format!(
                            "Entered {}{}",
                            address::column_letters(write.at.3),
                            write.at.2
                        ),
                        [] => "Edited layout".into(),
                        writes => format!("Edited {} cells", writes.len()),
                    }
                });
                let entry = HistoryEntry {
                    id: EntryId(0),
                    at: before,
                    label,
                    origin: self.origin.clone(),
                    kind,
                    targets,
                    cells_touched: cells_touched.len() as u64,
                    reversibility: Reversibility::Reversible,
                    group: None,
                    proposal_unit: None,
                    unreviewed: self.policy == WritePolicy::ApplyThenReview,
                };
                // The cells typed in or pasted, where they held nothing: a table beside them takes their rows or columns in.
                let entered = match &request.changes[..] {
                    [Change::Model(ModelChange::Enter { at, .. })] => cell(*at).ok(),
                    _ => None,
                };
                let before_paste = state.session().before_paste();
                let mut room = 0;
                if let Some(area) = prepared.pasted {
                    room = state.session_mut().make_room_under_table(area, &entry)
                        .map_err(|reason| Refusal::Excel { reason })?;
                }
                if room > 0 {
                    scope_changed = true;
                    let moved = Batch { base: Some(state.stamp().model), ..request.clone() };
                    prepared = match batch::prepare(&mut state, &moved, copied.as_ref()) {
                        Ok(prepared) => prepared,
                        Err(refusal) => {
                            for _ in 0..room {
                                state.session_mut().dispatch(calc_host::SkinIntent::Undo);
                            }
                            return Err(refusal);
                        }
                    };
                }
                let joins = entered.map(GridArea::cell).or(prepared.pasted)
                    .and_then(|area| Some((area, state.session().joins_table(area, entered.is_some())?, state.session().before_paste())));
                let fill = HistoryEntry { label: "Fill".into(), ..entry.clone() };
                let growth = HistoryEntry { label: "Table AutoExpansion".into(), ..entry.clone() };
                let shows = prepared.show.map(|sheet| {
                    let session = state.session();
                    let there = session.host().sheets().iter().any(|held| held.id() == sheet);
                    (session.sheet_in_front(), !there && prepared.copied.is_none())
                });
                state.session_mut().set_agent_edits(!matches!(self.origin, Origin::User { .. }));
                let mut receipt = match prepared.change {
                    batch::PreparedChange::Paste(paste, _) => state.session_mut().dispatch_skin_paste(paste, entry),
                    batch::PreparedChange::Moves(moves) => state.session_mut().dispatch_skin_moves(moves, entry),
                    batch::PreparedChange::Edits(edits) => match prepared.show {
                        Some(sheet) => {
                            state.session_mut().dispatch_skin_edit_showing(edits, sheet, prepared.selection, entry)
                        }
                        None => state.session_mut().dispatch_skin_edit_from(edits, prepared.shown_from, entry),
                    },
                };
                if let Some(error) = receipt.error {
                    return Err(batch::refusal(error));
                }
                if request.changes.iter().all(|change| matches!(change, Change::Model(ModelChange::FitPivotColumns { .. }))) {
                    state.session_mut().join_pivot_fit();
                }
                if let Some(copy) = &prepared.copied {
                    state.session_mut().finish_sheet_copy(copy);
                }
                if room > 0 {
                    state.session_mut().join_room(room, &before_paste);
                }
                if let [Change::Model(ModelChange::ListPivotFormulas { .. })] = request.changes.as_slice() && let Some(sheet) = prepared.show {
                    state.session_mut().fit_formula_list(sheet, before_paste);
                }
                if let Some((area, outside, before)) = joins
                    && state.session().any_filled(&outside)
                {
                    let joined = state.session_mut().join_pasted_rows(area, before, growth.clone(), &mut receipt);
                    let grown = state.session_mut().dispatch_table_growth(area, growth, &mut receipt);
                    for grown in [joined, grown].into_iter().flatten().filter(calc_host::IntentReceipt::accepted) {
                        scope_changed = true;
                        receipt.recalc = grown.recalc.or(receipt.recalc);
                    }
                }
                if let Some(at) = entered
                    && let Some(filled) = state.session_mut().dispatch_column_fill(at, Some(fill), &mut receipt)
                    && filled.accepted()
                {
                    scope_changed = true;
                    receipt.recalc = filled.recalc.or(receipt.recalc);
                }
                let pending = receipt
                    .committed
                    .as_ref()
                    .map_or_else(Vec::new, |commit| commit.pending().to_vec());
                state.record_calculation(before, receipt.recalc.as_ref());
                let touched = if scope_changed {
                    None
                } else {
                    receipt.committed.map(|commit| {
                        formatted.extend_from_slice(commit.input_writes());
                        formatted
                    })
                };
                state.record_touch(before, touched, pending);
                if let Some((left, inserted)) = shows {
                    state.session_mut().notify_sheet_in_front(left, inserted);
                }
                if state.selection_moved() {
                    state.update_selection(SelectionCause::History);
                }
                Ok(state.stamp())
            })();
        local.journal.remember(id, payload, result.clone(), 512);
        result
    }

    fn run(&self, operation: Operation) -> Result<Stamp, Refusal> {
        let mut state = self.host.borrow_mut();
        let before = state.stamp();
        let intent = match operation {
            Operation::EnableFileMacros { workbook } => {
                self.enable_file_macros(&mut state, workbook)?;
                return Ok(state.stamp());
            }
            Operation::SetWorkbookMacros { workbook, level, unblock } => {
                self.choose_workbook_macros(&mut state, workbook, level, unblock)?;
                return Ok(state.stamp());
            }
            Operation::SwitchWorkbook { to } => {
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                state.switch_to(to)?;
                return Ok(state.stamp());
            }
            Operation::CloseWorkbook { workbook } => {
                if !matches!(self.origin, Origin::User { .. }) || !matches!(self.policy, WritePolicy::Commit) {
                    return Err(Refusal::PolicyRefused);
                }
                if state.closes_last(workbook) {
                    drop(state);
                    // A page has no window without a workbook.
                    let (name, bytes) = self.blank_workbook()?;
                    return self.open_at(name, bytes, shown_workbook::Place::Shown);
                }
                state.close_workbook(workbook)?;
                return Ok(state.stamp());
            }
            Operation::SetWindowsCompatibility { workbook, on } => {
                self.choose_windows_compatibility(&mut state, workbook, on)?;
                return Ok(state.stamp());
            }
            Operation::SetMacroSecurity(mode) => {
                self.choose_macro_mode(&mut state, mode)?;
                return Ok(before);
            }
            Operation::SetMacroCodeAccess(allowed) => {
                self.allow_macro_code(&state, allowed)?;
                return Ok(before);
            }
            Operation::Addin(command) => {
                if let AddinCommand::Run { id, command } = command {
                    self.check_write(&state)?;
                    self.ask_addins(&state, |desk, _| desk.ask_run(id, command, before.workbook))?;
                } else {
                    self.ask_addins(&state, |desk, mode| desk.ask(command, mode))?;
                }
                return Ok(before);
            }
            Operation::RunMacro { approval } => {
                let receipt = self.run_macro(&mut state, approval, None)?.expect("a run nobody can answer later ends");
                return receipt.error.map_or(Ok(receipt.stamp), Err);
            }
            Operation::ControlInput { workbook, sheet, control, input } => {
                self.check_write(&state)?;
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                if workbook != before.workbook {
                    return Err(invalid("This control belongs to another workbook."));
                }
                state.sheet_control_input(sheet, &control, input)?;
                return Ok(state.stamp());
            }
            Operation::PressMacroKey { key } => {
                self.check_write(&state)?;
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                if !state.runtime.ask_shortcut(&key) {
                    return Err(invalid("No macro has this key now."));
                }
                return Ok(before);
            }
            Operation::UseObject { workbook, sheet, object, how } => {
                self.check_write(&state)?;
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                if workbook != before.workbook {
                    return Err(invalid("This object belongs to another workbook."));
                }
                let views = state.use_object(sheet, object, how)?;
                let mut local = self.local.borrow_mut();
                local.macro_ended = true;
                local.macro_views.extend(views);
                return Ok(state.stamp());
            }
            Operation::RestoreCheckpoint { workbook, entry } => {
                self.check_write(&state)?;
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                if workbook != before.workbook {
                    return Err(invalid("This macro checkpoint belongs to another workbook."));
                }
                SkinIntent::RestoreMacroCheckpoint(entry)
            }
            Operation::Propose(declaration) => {
                return proposal::offer(&mut state, &self.origin, self.policy, declaration);
            }
            Operation::Decide { proposal, accept, reject } => {
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                self.check_write(&state)?;
                return proposal::decide(&mut state, &proposal, &accept, &reject);
            }
            Operation::Say { text } => {
                agent::say(&mut state, &self.origin, &text)?;
                return Ok(before);
            }
            Operation::AdmitAgent { admit } => {
                agent::admit(&mut state, &self.origin, admit)?;
                return Ok(before);
            }
            Operation::SetAgentRules { rules } => {
                agent::set_rules(&mut state, &self.origin, rules)?;
                return Ok(before);
            }
            Operation::CloseAgentPage => {
                agent::close_page(&mut state, &self.origin)?;
                return Ok(before);
            }
            Operation::TryOn { expected, look } => {
                let Origin::Agent { agent, proposal } = &self.origin else {
                    return Err(Refusal::PolicyRefused);
                };
                if expected.workbook != before.workbook
                    || expected.model != before.model
                    || expected.view != before.view
                {
                    return Err(invalid("The workbook changed. Submit the look again."));
                }
                match &look {
                    TryOnPayload::Skin(skin) => {
                        if skin.level != Level::Workbook {
                            return Err(invalid("Choose a workbook skin"));
                        }
                        for page in skin.pages.values() {
                            query::verify_page_bindings(&state, page)?;
                        }
                    }
                    TryOnPayload::Page(page) => query::verify_page_bindings(&state, page)?,
                }
                state.look_revision += 1;
                state.look = Some(LookOffer {
                    at: before,
                    agent: agent.clone(),
                    proposal: proposal.clone(),
                    look,
                });
                return Ok(before);
            }
            Operation::PinBaseline { expected, bounds, budget } => {
                if expected != before {
                    return Err(Refusal::StaleSelection);
                }
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(invalid("A workbook user can pin a baseline"));
                }
                state.baseline = Some(comparison::Baseline::capture(&state, &bounds, budget)?);
                state.baseline_revision += 1;
                return Ok(before);
            }
            Operation::Undo => {
                self.check_write(&state)?;
                if self.custom_undo_is_next(&state) {
                    return self.run_custom_undo(&mut state);
                }
                SkinIntent::Undo
            }
            Operation::Redo => {
                self.check_write(&state)?;
                SkinIntent::Redo
            }
            Operation::CancelCalculation => {
                state.session_mut().cancel_calculation();
                return Ok(state.stamp());
            }
            Operation::Calculate {
                scope: SourceRef::Workbook,
            } => SkinIntent::Recalculate,
            Operation::Calculate {
                scope: SourceRef::Sheet(sheet),
            } => SkinIntent::Calculate {
                scope: calc_host::CalcScope::Sheet(sheet.id()),
                selection: calc_host::EvalSelection::ForceAll,
            },
            Operation::Calculate { scope } => SkinIntent::CalculateRange {
                areas: query::source_areas(&state, &scope)?,
            },
            Operation::CalculateFull => SkinIntent::Calculate {
                scope: calc_host::CalcScope::Workbook,
                selection: calc_host::EvalSelection::ForceAll,
            },
            Operation::SetCalculation(mode) => {
                self.check_write(&state)?;
                SkinIntent::SetCalcMode(match mode {
                    CalculationMode::Automatic => calc_host::CalcMode::Automatic,
                    CalculationMode::ExceptTables => calc_host::CalcMode::AutomaticExceptTables,
                    CalculationMode::Manual => calc_host::CalcMode::Manual,
                })
            }
            Operation::SetProcessor(chosen) => {
                self.check_write(&state)?;
                let chosen = query::own_processor(chosen);
                let refused = |why: calc_func::ProcessorUnavailable| Refusal::Excel { reason: why.to_string() };
                let numeric = chosen.numeric_mode().map_err(refused)?;
                let stamp = dispatch(&mut state, SkinIntent::SetNumericMode(numeric))?;
                // The application's other workbooks, and those it opens later.
                state.runtime.set_processor(chosen).map_err(refused)?;
                return Ok(stamp);
            }
            Operation::SetExcelVersion(name) => {
                self.check_write(&state)?;
                let Some(version) = calc_func::ExcelVersion::named(name) else {
                    return Err(Refusal::Excel { reason: format!("DNA Calc does not know Excel version {name}") });
                };
                let stamp = dispatch(&mut state, SkinIntent::SetExcelVersion(version))?;
                // The application's other workbooks, and those it opens later.
                state.runtime.set_excel_version(version);
                return Ok(stamp);
            }
            Operation::SetTableTyping(typing) => {
                self.check_write(&state)?;
                state.session().set_table_typing(calc_host::TableTyping { grow: typing.grow, fill: typing.fill });
                return Ok(before);
            }
            Operation::RefreshAll { workbook } => {
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                // The PivotTables that share a cache are refreshed with the first of them. Each cache is a step of Undo.
                let mut caches = std::collections::BTreeSet::new();
                let tables: Vec<_> = state.session().host().model().definitions().pivots().tables()
                    .filter(|table| caches.insert(table.cache_id)).map(|table| (table.area, table.part.clone())).collect();
                let mut refused = Ok(());
                for (area, part) in tables {
                    let allowed = batch::allowed(state.session().host(), area, calc_host::ProtectedEdit::Sheet);
                    let done = allowed.and_then(|()| {
                        let revision = state.session().host().revision().get();
                        dispatch(&mut state, SkinIntent::Command(calc_host::WorkbookCommand::PivotRefresh { sheet: area.sheet(), revision, part }))
                    });
                    // One that cannot be refreshed does not hold the others up.
                    refused = refused.and(done.map(|_| ()));
                }
                return refused.map(|()| state.stamp());
            }
            Operation::CalculateRebuild => SkinIntent::Rebuild,
            Operation::CalculateObserved => SkinIntent::CalculateObserved,
            Operation::Revert(_) => {
                return Err(unavailable("dc-zh096", "Reverting an earlier edit"));
            }
            Operation::ToggleGridlines { workbook, sheet }
            | Operation::ToggleHeadings { workbook, sheet }
            | Operation::ToggleFormulas { workbook, sheet }
            | Operation::ToggleOutlineSymbols { workbook, sheet } => {
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                if matches!(operation, Operation::ToggleHeadings { .. }) {
                    state.session_mut().toggle_headings(sheet.id()).map_err(batch::refusal)?;
                } else if matches!(operation, Operation::ToggleOutlineSymbols { .. }) {
                    state.session_mut().toggle_outline_symbols(sheet.id()).map_err(batch::refusal)?;
                } else if matches!(operation, Operation::ToggleFormulas { .. }) {
                    state.session_mut().toggle_formulas(sheet.id()).map_err(batch::refusal)?;
                } else {
                    state.session_mut().toggle_gridlines(sheet.id()).map_err(batch::refusal)?;
                }
                return Ok(state.stamp());
            }
            Operation::SetSheetView { workbook, sheet, mode } => {
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                let mode = match mode {
                    calc_skin::SheetViewMode::Normal => calc_host::SheetViewMode::Normal,
                    calc_skin::SheetViewMode::PageLayout => calc_host::SheetViewMode::PageLayout,
                    calc_skin::SheetViewMode::PageBreakPreview => calc_host::SheetViewMode::PageBreakPreview,
                };
                state.session_mut().set_sheet_view_mode(sheet.id(), mode).map_err(batch::refusal)?;
                return Ok(state.stamp());
            }
            Operation::Protect { workbook, target, allowed, credential } => {
                let secret = self.take_secret(credential)?;
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                if let Some(at) = protection::protect(&mut state, target, allowed, secret)? {
                    self.select_source(&mut state, batch::source_area(GridArea::cell(at)), None, SelectionCause::Open)?;
                }
                return Ok(state.stamp());
            }
            Operation::ChangeEditRange { workbook, sheet, range, to, credential } => {
                let secret = self.take_secret(credential)?;
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                protection::change_edit_range(&mut state, sheet, range, to, secret)?;
                return Ok(state.stamp());
            }
            Operation::UnlockRange { workbook, sheet, range, credential } => {
                let secret = self.take_secret(Some(credential))?.ok_or_else(|| invalid("Enter the password."))?;
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                protection::unlock_range(&mut state, sheet, &range, &secret)?;
                return Ok(state.stamp());
            }
            Operation::Unprotect { workbook, target, credential } => {
                let secret = self.take_secret(credential)?;
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                protection::unprotect(&mut state, target, secret)?;
                return Ok(state.stamp());
            }
            Operation::CheckStructurePassword { workbook, credential } => {
                let secret = self.take_secret(credential)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                protection::check_structure(&state, secret.as_ref())?;
                return Ok(state.stamp());
            }
            Operation::StepWorksheetZoom { workbook, sheet, inward } => {
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                state.session_mut().step_worksheet_zoom(sheet.id(), inward).map_err(batch::refusal)?;
                return Ok(state.stamp());
            }
            Operation::SetWorksheetZoom { workbook, sheet, percent } => {
                self.check_write(&state)?;
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                state.session_mut().set_worksheet_zoom(sheet.id(), percent).map_err(batch::refusal)?;
                return Ok(state.stamp());
            }
            Operation::ToggleFreezePanes { workbook, at, off_origin }
            | Operation::FreezeLeadingBand { workbook, at, off_origin, .. } => {
                self.check_write(&state)?;
                let at = cell(at)?;
                if workbook != before.workbook || state.selection.active != Some(at) {
                    return Err(Refusal::StaleSelection);
                }
                let sheet = at.sheet();
                let view = state.session().host().sheet_view(sheet)
                    .ok_or_else(|| invalid("The worksheet is unavailable"))?;
                let band = match operation {
                    Operation::FreezeLeadingBand { band, .. } => Some(band),
                    _ => None,
                };
                let (rows, columns) = match band {
                    None if view.frozen.is_some() => (0, 0),
                    _ if off_origin || view.top_left.is_some_and(|origin| origin != (1, 1)) => {
                        return Err(unavailable(
                            "dc-s2xup",
                            "Freezing from a scrolled worksheet (Return to the top-left before freezing)",
                        ));
                    }
                    Some(_) if view.split_window => {
                        return Err(unavailable("dc-s2xup", "Freezing a leading band in a split worksheet"));
                    }
                    Some(FreezeBand::TopRow) => (1, 0),
                    Some(FreezeBand::FirstColumn) => (0, 1),
                    None if (at.row(), at.column()) == (1, 1) => {
                        return Err(unavailable("dc-s2xup", "Freezing at the first cell using the window midpoint"));
                    }
                    None => (at.row() - 1, at.column() - 1),
                };
                SkinIntent::Command(calc_host::WorkbookCommand::FreezePanes { sheet, rows, columns })
            }
            Operation::WroteCopy { workbook, written } => {
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                state.runtime.wrote_copy(calc_host::automation::WrittenCopy { id: written.copy, text: written.text, cut: written.cut });
                return Ok(before);
            }
            Operation::ClearCopyMark { workbook, all } => {
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                let end = if all { calc_host::automation::AppCommand::ClearMark } else { calc_host::automation::AppCommand::Unmark };
                state
                    .runtime
                    .execute_app(calc_host::automation::Actor::User, end)
                    .map_err(|error| Refusal::Excel { reason: format!("{error:?}") })?;
                return Ok(before);
            }
            Operation::CopyObjects { workbook, copy, sheet, names } => {
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                let id = query::checked_sheet(state.session().host(), sheet)?;
                let objects = state.session().copy_objects(id, &names).map_err(|reason| Refusal::Excel { reason })?;
                state.copied_objects = Some((self.id, copy, objects));
                return Ok(before);
            }
            Operation::TakeMarkedCopy { workbook, copy, from, elsewhere } => {
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                state.follow_runtime();
                let area = grid_area(from)?;
                let bounds = (area.sheet(), area.first().row(), area.first().column(), area.last().row(), area.last().column());
                let marked = state.runtime.marked_copy().filter(|mark| {
                    !mark.cut
                        && (mark.workbook != state.workbook) == elsewhere
                        && (mark.sheet, mark.top, mark.left, mark.bottom, mark.right) == bounds
                });
                let page = calc_host::automation::PageCopy { workbook: state.workbook, id: copy, areas: vec![area] };
                if marked.is_none() || !state.runtime.give_copy_to_page(page) {
                    return Err(invalid("The copied cells are no longer marked. Copy them again."));
                }
                let mine = PageMark { connection: self.id, copy, area: marked, cut_at: None };
                if state.page_mark.replace(mine).is_some_and(|held| held.connection != self.id) {
                    // The page that made it hears that it is no longer its own.
                    state.copy_mark_seq += 1;
                }
                self.local.borrow_mut().last_copy_mark = None;
                return Ok(before);
            }
            Operation::PasteCut { workbook, to } => {
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                let to = grid_area(to)?;
                let entry = HistoryEntry {
                    id: EntryId(0),
                    at: before,
                    label: "Cut and Paste".into(),
                    origin: self.origin.clone(),
                    kind: ChangeKind::Model,
                    targets: vec![Target::Source(batch::source_area(to))],
                    cells_touched: to.cell_count(),
                    reversibility: Reversibility::Reversible,
                    group: None,
                    proposal_unit: None,
                    unreviewed: self.policy == WritePolicy::ApplyThenReview,
                };
                let runtime = Rc::clone(&state.runtime);
                let receipt = runtime.paste_cut_of_another(state.workbook, to, entry).map_err(|reason| Refusal::Excel { reason })?;
                let pending = receipt.committed.as_ref().map_or_else(Vec::new, |commit| commit.pending().to_vec());
                state.record_calculation(before, receipt.recalc.as_ref());
                state.record_touch(before, None, pending);
                return Ok(state.stamp());
            }
            operation @ (Operation::CopyCells { .. } | Operation::CopyAreas { .. } | Operation::CutCells { .. }) => {
                let cut = matches!(operation, Operation::CutCells { .. });
                let (workbook, copy, from) = match operation {
                    Operation::CutCells { workbook, copy, from } => (workbook, copy, vec![from]),
                    Operation::CopyCells { workbook, copy, from } => (workbook, copy, vec![from]),
                    Operation::CopyAreas { workbook, copy, from } => (workbook, copy, from),
                    _ => unreachable!("only clipboard capture enters this arm"),
                };
                if workbook != before.workbook {
                    return Err(Refusal::StaleSelection);
                }
                let areas = from.into_iter().map(grid_area).collect::<Result<Vec<_>, _>>()?;
                if let Some((previous, _)) = state.runtime.page_copy(state.workbook) {
                    if copy == previous.id && areas == previous.areas {
                        return Ok(before);
                    }
                    // Each page counts on its own.
                    if copy <= previous.id && state.page_mark.is_none_or(|mark| mark.connection == self.id) {
                        return Err(invalid("The clipboard request has expired."));
                    }
                }
                let snapshots = capture_copy(&state, &areas, cut)?;
                let page = calc_host::automation::PageCopy { workbook: state.workbook, id: copy, areas };
                let mark = calc_host::automation::MarkedCopy::from_page(state.workbook, snapshots, page, cut)
                    .ok_or_else(|| invalid("Select cells to copy."))?;
                // What other faces did first is taken in first, so it cannot end this mark.
                state.follow_runtime();
                state
                    .runtime
                    .execute_app(
                        calc_host::automation::Actor::User,
                        calc_host::automation::AppCommand::MarkCopy(mark),
                    )
                    .map_err(|error| Refusal::Excel { reason: format!("{error:?}") })?;
                state.page_mark = Some(PageMark {
                    connection: self.id,
                    copy,
                    area: state.runtime.marked_copy(),
                    cut_at: cut.then_some(before.model),
                });
                return Ok(before);
            }
        };
        // These are the application's commands: they act on every open workbook.
        let application = matches!(
            intent,
            SkinIntent::Recalculate
                | SkinIntent::Rebuild
                | SkinIntent::SetCalcMode(_)
                | SkinIntent::Calculate { scope: calc_host::CalcScope::Workbook, .. }
        );
        let beside = application.then(|| intent.clone());
        let joins = matches!(intent, SkinIntent::Recalculate) && state.session().host().calculate_waits();
        let stamp = dispatch(&mut state, intent)?;
        if let Some(command) = beside {
            let clock = state.wall_clock.and_then(|source| source());
            if joins {
                state.runtime.calculate_changed_beside(state.workbook, &command, clock);
            } else {
                state.runtime.calculate_beside(state.workbook, &command, clock);
            }
        }
        Ok(stamp)
    }

    fn next_frame(&self) -> Result<Option<Frame>, Refusal> {
        let settled = {
            let mut state = self.host.borrow_mut();
            state.follow_active_workbook();
            std::mem::take(&mut state.surface_settled)
        };
        surfaces::run(settled);
        {
            let mut state = self.host.borrow_mut();
            state.follow_changed_code();
            state.follow_linked_books();
            state.follow_runtime();
            state.draw_sheet_controls();
        }
        let state = self.host.borrow();
        let mut local = self.local.borrow_mut();
        let stamp = state.stamp();
        // `ScreenUpdating = False` holds the picture back, not the status (HOST_LAYERS 5.6). A page that has no
        // picture yet gets its first one all the same, and so does each part it newly watches.
        let held = !state.session().screen_updating() && !local.macro_ended && local.last_stamp.is_some();
        local.macro_ended = false;
        let mut updates = Vec::new();
        let mut events: Vec<_> = if held { Vec::new() } else { local.macro_views.drain(..).map(Event::MacroView).collect() };
        // A macro that waits at a prompt or has ended leaves its keys to the page; nothing is drawn for them.
        if state.runtime.has_sent_keys() && self.presses_keys() {
            use calc_host::automation::{Sent, SentKey};
            let runs_commands = self.agreement.borrow().as_ref().is_some_and(|agreed| agreed.minor >= 111);
            for sent in state.runtime.take_sent_keys() {
                match sent {
                    Sent::Key(SentKey { key, ctrl, alt, shift }) => {
                        let key = calc_skin::PressedKey { key, ctrl, alt, shift };
                        if let Some(Event::MacroView(ViewRequest::PressKeys { keys })) = events.last_mut() {
                            keys.push(key);
                        } else {
                            events.push(Event::MacroView(ViewRequest::PressKeys { keys: vec![key] }));
                        }
                    }
                    Sent::Command(id) if runs_commands => events.push(Event::MacroView(ViewRequest::RunOfficeCommand { id })),
                    Sent::Command(_) => {}
                }
            }
        }
        let prior = local.last_stamp;
        let selection_changed = local.last_selection != state.selection_seq;
        let chart_changed = local.last_chart_sheet != state.chart_sheet;
        let rtd = state.session().host().rtd_revision();
        let rtd_changed = local.last_rtd != rtd;
        let controls_changed = local.last_controls != state.controls.revision;
        let baseline_changed = local.last_baseline != state.baseline_revision;
        let saved = local.last_save != state.save_revision;
        let macro_changed = local.last_macro != state.macros.epoch;
        let addins = state.addins.as_ref().map_or(0, |desk| desk.revision());
        let addins_changed = local.last_addins != addins;
        let functions_changed = local.last_functions != state.shelf.functions();
        let keys = state.runtime.shortcut_generation();
        let keys_changed = local.last_keys != keys;
        let proposals_changed = local.last_proposal != state.proposal_revision;
        for (&watch, slot) in &mut local.watches {
            if held && slot.answer.is_some() {
                continue;
            }
            let completed_snapshot = matches!(slot.query, WorkbookQuery::ConsistentBindings { .. })
                && !state.session().has_unfinished_calculation()
                && slot.answer.as_ref().is_some_and(|result| matches!(
                    result,
                    Ok(answer) if matches!(answer.coverage, Coverage::Partial {
                        why: PartialWhy::Pending, ..
                    })
                ));
            if slot.answer.is_some()
                && !completed_snapshot
                && !((chart_changed || macro_changed || keys_changed) && matches!(slot.query, WorkbookQuery::Summary))
                && !(saved && matches!(slot.query, WorkbookQuery::Summary | WorkbookQuery::CloseSummary))
                && !(proposals_changed && matches!(slot.query, WorkbookQuery::Proposals | WorkbookQuery::AgentChat | WorkbookQuery::AgentPage { .. } | WorkbookQuery::Summary))
                && !(controls_changed && matches!(slot.query, WorkbookQuery::Objects { .. }))
                && !(addins_changed && matches!(slot.query, WorkbookQuery::Addins))
                && !((functions_changed || macro_changed) && matches!(slot.query, WorkbookQuery::Functions))
                && !(baseline_changed && matches!(
                    slot.query,
                    WorkbookQuery::NumericComparison { .. }
                        | WorkbookQuery::ChartImage { comparison: Some(_), .. }
                        | WorkbookQuery::ConsistentBindings { .. }
                ))
                && !query::invalidated(
                    &state,
                    &slot.query,
                    slot.footprint,
                    prior,
                    selection_changed,
                    rtd_changed,
                )
            {
                continue;
            }
            let answer = slot.answer_now(&state);
            let same = prior.is_some_and(|previous| previous.workbook == stamp.workbook)
                // A page sends the view revision of this answer back with its next edit.
                && !(matches!(slot.query, WorkbookQuery::ViewPart)
                    && prior.is_some_and(|previous| previous.view != stamp.view))
                && match (slot.answer.as_ref(), &answer) {
                    (Some(Ok(old)), Ok(new)) => {
                        old.coverage == new.coverage && old.body == new.body
                    }
                    (Some(Err(old)), Err(new)) => old == new,
                    _ => false,
                };
            if !same {
                updates.push(match &answer {
                    Ok(answer) => Update::Ready {
                        watch,
                        coverage: answer.coverage.clone(),
                        body: answer.body.clone(),
                    },
                    Err(reason) => Update::Refused {
                        watch,
                        reason: reason.clone(),
                    },
                });
            }
            slot.answer = Some(answer);
            slot.footprint = query::footprint(&state, &slot.query);
        }
        if local.last_status != Some(state.status_seq) {
            local.last_status = Some(state.status_seq);
            events.push(Event::StatusBar { text: state.status.clone() });
        }
        if held {
            let stamp = prior.unwrap_or(stamp);
            return Ok((!updates.is_empty() || !events.is_empty()).then_some(Frame { stamp, events, updates }));
        }
        let written = state.runtime.written_copy();
        if local.last_written != written {
            local.last_written.clone_from(&written);
            events.push(Event::ClipboardWritten {
                written: written.map(|held| calc_skin::WrittenCopy { copy: held.id, text: held.text, cut: held.cut }),
            });
        }
        if local.last_copy_mark != Some(state.copy_mark_seq) {
            local.last_copy_mark = Some(state.copy_mark_seq);
            let own = state.page_mark.filter(|mark| mark.connection == self.id).map(|mark| mark.copy);
            let elsewhere = state.copy_mark.is_some_and(|mark| mark.workbook != state.workbook) && own.is_none();
            let copy = if elsewhere { state.runtime.page_copy_id() } else { own };
            events.push(Event::CopyMark {
                mark: state.copy_mark.map(|m| CopyMarkArea {
                    sheet: Sheet::of(m.sheet),
                    top: m.top,
                    left: m.left,
                    bottom: m.bottom,
                    right: m.right,
                    cut: m.cut,
                    copy,
                    elsewhere,
                }),
            });
        }
        if selection_changed {
            let cause = if state
                .selection_sender
                .is_some_and(|sender| sender != self.id)
            {
                SelectionCause::Open
            } else {
                state.selection_cause.clone()
            };
            events.push(Event::Selection {
                selection: state.selection(),
                cause,
            });
        }
        // The first frame needs none: a new page asks where its window stands.
        if local.last_stamp.is_some()
            && local.last_scroll != state.scroll_seq
            && self.follows_scrolls()
            && let Some((sheet, show_active)) = state.scrolled
            && let Some((_, (row, column))) = state.runtime.window_view(state.workbook, state.window_number(), sheet)
        {
            events.push(Event::MacroView(ViewRequest::ScrollTo { sheet: Sheet::of(sheet), row, column, show_active }));
        }
        if local.last_look != state.look_revision {
            local.last_look = state.look_revision;
            if matches!(self.origin, Origin::User { .. })
                && let Some(look) = &state.look
            {
                events.push(Event::TryOn(look.clone()));
            }
        }
        local.last_stamp = Some(stamp);
        local.last_selection = state.selection_seq;
        local.last_chart_sheet = state.chart_sheet;
        local.last_rtd = rtd;
        local.last_controls = state.controls.revision;
        local.last_baseline = state.baseline_revision;
        local.last_save = state.save_revision;
        local.last_scroll = state.scroll_seq;
        local.last_proposal = state.proposal_revision;
        local.last_addins = addins;
        local.last_functions = state.shelf.functions();
        local.last_keys = keys;
        local.last_macro = state.macros.epoch;
        if updates.is_empty() && events.is_empty() && prior == Some(stamp) {
            return Ok(None);
        }
        Ok(Some(Frame {
            stamp,
            events,
            updates,
        }))
    }
}

impl Connection {
    /// Take the connection for one packet. A packet that arrives while this connection, the shared host state or the
    /// workbook's session is already in use (a handler the runtime raised during an earlier packet, a nested pump) is
    /// refused as busy, never a panic (HOST_LAYERS 5.8, review F5).
    fn enter(&self) -> Result<Serving<'_>, Refusal> {
        let busy = || Refusal::NotModelled { owner: "dc-svebc".into(), what: "The workbook is busy serving another request".into() };
        if self.serving.replace(true) {
            return Err(busy());
        }
        let guard = Serving(&self.serving);
        let free = self.host.try_borrow_mut().is_ok_and(|state| state.session.try_borrow_mut().is_ok());
        if free { Ok(guard) } else { Err(busy()) }
    }

    /// A settled scroll report goes to the runtime as a view command by the person; stale reports are refused.
    fn report_scroll(&self, sheet: Sheet, row: u32, column: u32, client_seq: u64, workbook: Option<WorkbookId>) -> Result<(), Refusal> {
        let mut local = self.local.borrow_mut();
        if client_seq <= local.last_scroll_seq {
            return Err(invalid("The scroll report is older than one already taken"));
        }
        local.last_scroll_seq = client_seq;
        let state = self.host.borrow();
        if workbook.is_some_and(|workbook| workbook != state.stamp().workbook) {
            return Err(invalid("The scroll report is for a workbook that is no longer open here"));
        }
        state
            .runtime
            .execute_view(
                calc_host::automation::Actor::User,
                calc_host::automation::ViewCommand::Scroll { workbook: state.workbook, window: state.window_number(), sheet: sheet.id(), row, column },
            )
            .map_err(|error| Refusal::Excel { reason: error.description() })
    }

    /// Answer a Hello: settle the version and features, start the connection's conversation afresh and say what
    /// the connection can do. A refused Hello leaves the connection without an agreement.
    fn hello(&self, major: u32, minor: u32, features: &[String]) -> Result<WorkbookReply, Refusal> {
        *self.agreement.borrow_mut() = None;
        {
            let mut state = self.host.borrow_mut();
            state.client_left(self.id);
            drop(self.macro_replies(&mut state));
        }
        let agreement = match self.offer.agree(major, minor, features) {
            Ok(agreement) => agreement,
            Err(reason) => {
                let settled = self.host.borrow_mut().surfaces.detach(self.id);
                surfaces::run(settled);
                return Err(reason);
            }
        };
        let state = self.host.borrow();
        {
            // What the last client watched, was told and had in flight is gone with it.
            let mut local = self.local.borrow_mut();
            local.watches.clear();
            local.last_stamp = None;
            local.last_selection = 0;
            local.last_chart_sheet = None;
            local.last_status = None;
            local.last_copy_mark = None;
            local.last_written = None;
            local.last_look = state.look_revision;
            local.awaiting_tiles = None;
            local.last_client_seq = 0;
            local.last_scroll_seq = 0;
            local.secret = None;
        }
        let mut capabilities = query::capabilities(&state);
        capabilities.supported.retain(|capability| agreement.admits(capability).is_ok());
        capabilities.origin = Some(self.origin.clone());
        capabilities.write = Some(self.policy);
        let reply = WorkbookReply::Welcome {
            major: agreement.major,
            minor: agreement.minor,
            features: agreement.features.clone(),
            capabilities,
            incarnation: state.runtime.incarnation(issue_incarnation),
            window: state.window_number(),
        };
        drop(state);
        // The client before this Hello is gone: what waited on it ends, and what persists is sent again.
        let person = matches!(self.origin, Origin::User { .. });
        let settled = self.host.borrow_mut().surfaces.attach(self.id, agreement.has(SURFACES), person);
        *self.agreement.borrow_mut() = Some(agreement);
        if self.presses_keys() {
            self.host.borrow().runtime.takes_sent_keys();
        }
        surfaces::run(settled);
        Ok(reply)
    }

    /// A person's page, which presses the keys that macros send.
    fn presses_keys(&self) -> bool {
        matches!(self.origin, Origin::User { .. }) && self.agreement.borrow().as_ref().is_some_and(|agreed| agreed.minor >= 96)
    }

    /// Whether this connection's page shows the window and knows [`ViewRequest::ScrollTo`].
    fn follows_scrolls(&self) -> bool {
        matches!(self.origin, Origin::User { .. }) && self.agreement.borrow().as_ref().is_some_and(|agreed| agreed.minor >= 107)
    }

    /// Settle this build's own version and features on the connection, exactly as a client's Hello with them
    /// would: for a caller of the same build that hands the connection packets it makes itself.
    pub fn welcome(&self) -> Result<WorkbookReply, Refusal> {
        let calc_skin::Offer { major, minor, features } = calc_skin::Offer::current();
        let _serving = self.enter()?;
        self.hello(major, minor, &features)
    }

    /// The agreement this connection's client settled with its Hello, when it has.
    pub fn agreement(&self) -> Option<calc_skin::Agreement> {
        self.agreement.borrow().clone()
    }

    /// Whether `message` is the person acting in this page's workbook, which makes it the active one. A page in
    /// the background still asks, watches and acknowledges.
    fn acts(&self, message: &Message) -> bool {
        use WorkbookRequest as R;
        matches!(self.origin, Origin::User { .. })
            && matches!(message, Message::WorkbookRequest(
                R::Open { .. } | R::Select { .. } | R::Navigate(_) | R::ReviewMacro { .. } | R::Commit(_) | R::Run(_)
            ))
    }

    /// Dispatch one control packet on this connection. The origin and write policy stay at the host.
    ///
    /// The reply is here, so a macro this starts cannot wait for an answer: its prompts are refused to it. A
    /// carrier that delivers [`Self::next_packets`] calls [`Self::handle_later`].
    pub fn handle(&self, packet: Packet) -> Packet {
        self.serve(packet, false).expect("only a run that may pause replies later")
    }

    /// [`Self::handle`] for a carrier whose reply can come later. `None` when the packet started a macro that waits
    /// at a prompt: the prompt is in [`Self::next_packets`] now, and the reply once the macro has ended.
    pub fn handle_later(&self, packet: Packet) -> Option<Packet> {
        self.serve(packet, true)
    }

    fn serve(&self, packet: Packet, later: bool) -> Option<Packet> {
        let request = packet.envelope.request;
        let entered = self.enter();
        let agreed = self.agreement.borrow().clone();
        let hello = matches!(packet.envelope.message, Message::WorkbookRequest(WorkbookRequest::Hello { .. }));
        // Nothing reaches the workbook before the two sides agree, or outside what they agreed.
        let gate = match &agreed {
            _ if hello => Ok(()),
            None => Err(Refusal::HelloRequired { major: self.offer.major, minor: self.offer.minor }),
            Some(agreed) => agreed.admits(&packet.envelope.message),
        };
        let gate = gate.and_then(|()| {
            let held = entered.is_ok()
                && !Self::passes_waiting_macro(&packet.envelope.message)
                && self.host.borrow().runtime.macro_waits();
            if held { Err(self.host.borrow().macro_waits()) } else { Ok(()) }
        });
        if entered.is_ok() && gate.is_ok() && self.acts(&packet.envelope.message) {
            self.host.borrow().focus_scope();
        }
        if !matches!(packet.envelope.message, Message::WorkbookRequest(
            WorkbookRequest::Preview { .. } | WorkbookRequest::Commit(_) | WorkbookRequest::Ask { .. } | WorkbookRequest::Watch { .. }
            | WorkbookRequest::Unwatch(_) | WorkbookRequest::AcknowledgeTiles { .. } | WorkbookRequest::ReportScroll { .. }
        )) && let Ok(mut local) = self.local.try_borrow_mut() {
            local.previewed = None;
        }
        let result = match (packet.envelope.message, packet.bytes) {
            _ if entered.is_err() => Err(entered.as_ref().err().cloned().expect("refused")),
            _ if gate.is_err() => gate.map(|()| unreachable!("refused")),
            (Message::WorkbookRequest(WorkbookRequest::Hello { major, minor, features }), None) => {
                self.hello(major, minor, &features).map(|reply| (reply, None))
            }
            (Message::WorkbookRequest(WorkbookRequest::Open { name }), Some(bytes)) => {
                self.open(name, bytes).map(|stamp| (WorkbookReply::Stamp(stamp), None))
            }
            (Message::WorkbookRequest(WorkbookRequest::GrantFile { id, incarnation, revision, name }), content) => {
                let key = (id, incarnation, revision);
                let granted = self.host.borrow_mut().surfaces.grant(self.id, key, name, content);
                granted.map(|file| (WorkbookReply::Granted(file), None))
            }
            (Message::WorkbookRequest(WorkbookRequest::HoldSecret), Some(bytes)) => {
                self.hold_secret(bytes).map(|handle| (WorkbookReply::SecretHeld(handle), None))
            }
            (Message::WorkbookRequest(WorkbookRequest::OfferAddin { name }), Some(bytes)) => self
                .ask_addins(&self.host.borrow(), |desk, mode| desk.offer(name, bytes, mode))
                .map(|()| (WorkbookReply::Accepted, None)),
            (Message::WorkbookRequest(WorkbookRequest::PaneContent { id, incarnation }), None) => self
                .pane_content(id, incarnation)
                .map(|(content, bytes)| (WorkbookReply::PaneContent(content), Some(bytes))),
            (Message::WorkbookRequest(WorkbookRequest::SaveCopy { workbook }), None) => {
                self.save_copy(workbook).map(|(name, bytes)| (WorkbookReply::SaveCopy { name }, Some(bytes)))
            }
            (Message::WorkbookRequest(WorkbookRequest::BlankWorkbook), None) => {
                self.blank_workbook().map(|(name, bytes)| (WorkbookReply::SaveCopy { name }, Some(bytes)))
            }
            (Message::WorkbookRequest(WorkbookRequest::ReadCustomization { format: _ }), Some(bytes)) => {
                // A refused file leaves the one kept before as it was.
                customization::read(&bytes).map(|(kept, said)| {
                    self.local.borrow_mut().customization = Some(kept);
                    (WorkbookReply::Customization(said), None)
                })
            }
            (Message::WorkbookRequest(WorkbookRequest::WriteCustomization { base, edits, format }), None) => {
                let mut local = self.local.borrow_mut();
                match local.customization.as_ref() {
                    None => Err(invalid("No settings file has been read on this connection")),
                    Some(kept) => customization::write(kept, &base, &edits, format).map(|(kept, bytes)| {
                        let revision = kept.revision.clone();
                        local.customization = Some(kept);
                        (WorkbookReply::CustomizationFile { name: format.file_name().to_owned(), revision }, Some(bytes))
                    }),
                }
            }
            (Message::WorkbookRequest(WorkbookRequest::Run(Operation::RunMacro { approval })), None) if later => {
                let run = self.run_macro(&mut self.host.borrow_mut(), approval, Some(request));
                match run {
                    Ok(Some(run)) => Ok((WorkbookReply::MacroRun(run), None)),
                    Ok(None) => return None,
                    Err(reason) => Err(reason),
                }
            }
            (Message::WorkbookRequest(message), None) => self.request(message).map(|reply| (reply, None)),
            _ => Err(invalid("Unexpected workbook packet")),
        };
        waiting_macro::show_started(&self.host, Some(self.id));
        let (message, bytes) = match result {
            Ok((reply, bytes)) => (Message::WorkbookReply(reply), bytes),
            Err(reason) => (Message::Failure(reason), None),
        };
        // A reply holding something the client did not negotiate is not sent as it stands.
        let (message, bytes) = match agreed.as_ref().map(|agreed| agreed.admits(&message)) {
            Some(Err(reason)) => (Message::Failure(reason), None),
            _ => (message, bytes),
        };
        Some(Packet {
            envelope: Envelope::new(request, message),
            bytes,
        })
    }

    /// An empty workbook under the next free `Book` number of this host, as Excel counts them in one run.
    fn blank_workbook(&self) -> Result<(String, Vec<u8>), Refusal> {
        if !matches!(self.policy, WritePolicy::Commit) || !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        let mut state = self.host.borrow_mut();
        Ok((state.next_book_name(), calc_host::blank_package()))
    }

    fn save_copy(&self, workbook: WorkbookId) -> Result<(String, Vec<u8>), Refusal> {
        use calc_host::{SaveFailed, SaveFormat, SavePolicy, SaveRefusal};
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        let state = self.host.borrow();
        if state.stamp().workbook != workbook {
            return Err(Refusal::StaleSelection);
        }
        let mut book = state.session_mut();
        let format = book.host().loaded().spreadsheet_format();
        let source = book.host().model().definitions().workbook_name().unwrap_or("Book1");
        let stem = source.rsplit_once('.').map_or(source, |(stem, _)| stem);
        let name = format!("{stem} (copy).{}", format.extension());
        let policy = SavePolicy { format: SaveFormat::Spreadsheet(format), ..SavePolicy::default() };
        let mut bytes = Vec::new();
        book.save_copy(&policy, &mut bytes).map_err(|error| match &error {
            SaveFailed::Refused(
                SaveRefusal::PivotNotModelled { owner, .. }
                | SaveRefusal::ChartNotModelled { owner, .. }
                | SaveRefusal::TemplateNotModelled { owner, .. }
                | SaveRefusal::MacroLoss { owner }
                | SaveRefusal::OutlineNotModelled { owner, .. }
                | SaveRefusal::WindowView { owner, .. }
                | SaveRefusal::StyleExpansionNotModelled { owner, .. }
                | SaveRefusal::BinaryChangesNotModelled { owner, .. },
            ) | SaveFailed::Operation { owner, .. } => unavailable(owner, &error.to_string()),
            _ => Refusal::Excel { reason: error.to_string() },
        })?;
        Ok((name, bytes))
    }

    /// Whether a carrier tick can publish a change without advancing calculation.
    fn has_pending_frame(&self) -> bool {
        let (Ok(state), Ok(local)) = (self.host.try_borrow(), self.local.try_borrow()) else {
            return false;
        };
        if self.agreement.borrow().is_some() && (state.surfaces.pending(self.id) || state.has_macro_result(self.id) || state.has_written_file(self.id)) {
            return true;
        }
        if local.awaiting_tiles.is_some() {
            return false;
        }
        let Ok(session) = state.session.try_borrow() else { return false };
        if !session.screen_updating() && !local.macro_ended && local.last_stamp.is_some() {
            return state.feed.has_pending() || local.last_status != Some(state.status_seq);
        }
        if state.feed.has_pending() || local.macro_ended || !local.macro_views.is_empty() || state.runtime.has_sent_keys() && self.presses_keys() || state.should_show().is_some() || state.links_behind() {
            return true;
        }
        let Some(last) = local.last_stamp else { return false };
        last != session.host().skin_stamp()
            || local.last_selection != state.selection_seq
            || local.last_status != Some(state.status_seq)
            || local.last_copy_mark != Some(state.copy_mark_seq)
            || local.last_written != state.runtime.written_copy()
            || state.controls.due
            || local.last_controls != state.controls.revision
            || local.last_rtd != session.host().rtd_revision()
            || local.last_baseline != state.baseline_revision
            || local.last_save != state.save_revision
            || local.last_scroll != state.scroll_seq
            || local.last_look != state.look_revision
            || local.last_macro != state.macros.epoch
            || local.last_proposal != state.proposal_revision
            || local.last_functions != state.shelf.functions()
            || local.last_addins != state.addins.as_ref().map_or(0, |desk| desk.revision())
            || local.last_keys != state.runtime.shortcut_generation()
    }

    /// What there is to send: surface messages first, which wait for nothing, then one atomic update. A
    /// connection has one binary publication in flight.
    pub fn next_packets(&self) -> Result<Vec<Packet>, Refusal> {
        self.show_addin_ribbons();
        let agreed = self.agreement.borrow().clone();
        let mut packets: Vec<Packet> = match (&agreed, self.host.try_borrow_mut()) {
            // Prompts and their cancellation pass while frames are held: with screen updating off, with tiles
            // unacknowledged.
            (Some(agreed), Ok(mut state)) => {
                state.post_pane_events();
                self.take_ended_clicks(&mut state);
                state
                    .surfaces
                    .take(self.id)
                    .into_iter()
                    .filter(|message| agreed.admits(message).is_ok())
                    .map(|message| Packet { envelope: Envelope::new(0, Message::Surface(message)), bytes: None })
                    .chain(self.written_files(&mut state))
                    .chain(self.macro_replies(&mut state))
                    .collect()
            }
            _ => Vec::new(),
        };
        match self.frame_packets() {
            Ok(frame) => packets.extend(frame),
            Err(reason) if packets.is_empty() => return Err(reason),
            Err(_) => {}
        }
        Ok(packets)
    }

    fn frame_packets(&self) -> Result<Vec<Packet>, Refusal> {
        let _serving = self.enter()?;
        // Nothing is published to a client before it says Hello.
        let Some(agreed) = self.agreement.borrow().clone() else {
            return Ok(Vec::new());
        };
        if self.local.borrow().awaiting_tiles.is_some() {
            return Ok(Vec::new());
        }
        let Some(mut frame) = self.next_frame()? else {
            return Ok(Vec::new());
        };
        // The client is sent only what it negotiated: another event is left out, another update is refused.
        frame.events.retain(|event| agreed.admits(event).is_ok());
        for update in &mut frame.updates {
            if let Err(reason) = agreed.admits(update) {
                let (Update::Ready { watch, .. }
                | Update::Tiles { watch, .. }
                | Update::Outdated { watch, .. }
                | Update::Refused { watch, .. }) = update;
                *update = Update::Refused { watch: *watch, reason };
            }
        }
        let mut local = self.local.borrow_mut();
        let sequence = local.next_publication;
        let mut packets = Vec::new();
        let mut remaining = calc_skin::tiles::MAX_PUBLICATION_BYTES;
        for update in &mut frame.updates {
            let Update::Ready {
                watch,
                coverage,
                body,
            } = update
            else {
                continue;
            };
            if !matches!(
                local.watches.get(watch).map(|slot| &slot.query),
                Some(WorkbookQuery::Cells { .. })
            ) {
                continue;
            }
            let result = serde_json::from_value(body.take())
                .map_err(|error| error.to_string())
                .and_then(|window| {
                    publication::window(frame.stamp, *watch, sequence, window, remaining)
                });
            match result {
                Ok((mut batch, retained)) => {
                    remaining -= retained;
                    let Some(Message::Tile(stamp)) =
                        batch.last().map(|part| &part.envelope.message)
                    else {
                        return Err(Refusal::Transport("No binary window completion".into()));
                    };
                    *update = Update::Tiles {
                        watch: *watch,
                        coverage: coverage.clone(),
                        barrier: stamp.barrier(),
                    };
                    packets.append(&mut batch);
                }
                Err(reason) => {
                    *update = Update::Refused {
                        watch: *watch,
                        reason: Refusal::Transport(reason),
                    }
                }
            }
        }
        if !packets.is_empty() {
            local.awaiting_tiles = Some(sequence);
            local.next_publication += 1;
        }
        packets.push(Packet {
            envelope: Envelope::new(0, Message::Frame(frame)),
            bytes: None,
        });
        Ok(packets)
    }

    fn open(&self, name: String, bytes: Vec<u8>) -> Result<Stamp, Refusal> {
        if !matches!(self.policy, WritePolicy::Commit)
            || !matches!(self.origin, Origin::User { .. })
        {
            return Err(Refusal::PolicyRefused);
        }
        let place = self.host.borrow().place_for(&name, &bytes)?;
        if let shown_workbook::Place::Of(id) = place
            && self.host.borrow().shelf.siblings().is_some()
        {
            let mut state = self.host.borrow_mut();
            state.go_to(id)?;
            return Ok(state.stamp());
        }
        self.open_at(name, bytes, place)
    }

    fn open_at(&self, name: String, bytes: Vec<u8>, place: shown_workbook::Place) -> Result<Stamp, Refusal> {
        let (options, use_clock, wall_clock, external_functions, rtd_connector) = {
            let state = self.host.borrow();
            (
                state.session().host().options().regional(),
                state.clock.is_some(),
                state.wall_clock,
                state.external_functions.clone(),
                state.rtd_connector.clone(),
            )
        };
        let source = calc_host::MemorySource::new(bytes.clone());
        let source = match self.take_open_password() {
            Some(password) => source.with_password(password),
            None => source,
        };
        let mut session = calc_host::HostSession::open_named(
            std::sync::Arc::new(source),
            &calc_host::OpenPolicy::default(),
            options,
            &name,
        )
        .map_err(|error| match error {
            calc_host::OpenFailure::Package(calc_host::OpenError::PasswordRequired) => Refusal::PasswordNeeded,
            calc_host::OpenFailure::Package(calc_host::OpenError::WrongPassword) => Refusal::WrongPassword,
            error => Refusal::Excel { reason: format!("{error:?}") },
        })?;
        let file = self.host.borrow_mut().macros.take_file(&name, &bytes);
        let origin = file.as_ref().map(|(_, origin)| *origin).unwrap_or_default();
        let has_project = session.host().has_vba_project();
        let choice = self.host.borrow().choice_for(
            file.as_ref().map(|(path, _)| path.as_str()),
            origin,
            has_project,
            has_project.then(|| file_fingerprint(&bytes)),
        );
        if let Some((path, _)) = &file {
            session.set_file_location(path.clone());
        }
        session.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
        if let Some(source) = wall_clock {
            session.set_clock(source());
        }
        if let Some(functions) = external_functions {
            session.set_user_functions(functions);
        }
        // The opened workbook's formulas reach outside it as its macro security allows
        // (dc-psyfa), from its first calculation.
        choice.limit_formulas(&mut session);
        if let Some(connector) = rtd_connector {
            session.set_rtd_connector(connector);
        }
        session.observe_result_differences();
        session.set_observation_clock(snapshot::captured_unix_ms);
        let clock = use_clock.then(|| session.install_model_clock());
        session.select_default();
        let stamp = session.host().skin_stamp();
        let mut state = self.host.borrow_mut();
        match place {
            shown_workbook::Place::Shown => {}
            // Unchanged, and read again: it takes its own place.
            shown_workbook::Place::Of(id) => state.go_to(id)?,
            shown_workbook::Place::Beside => {
                let settled = state.show_opened(session, clock, choice, origin, (name, bytes));
                let mut local = self.local.borrow_mut();
                local.macro_views.clear();
                local.macro_ended = false;
                drop(local);
                let stamp = state.stamp();
                drop(state);
                surfaces::run(settled);
                return Ok(stamp);
            }
        }
        // The runtime keeps the workbook's handle and identity, so a COM client or a macro of this
        // workbook goes on reaching the file just opened (dc-7e5b6).
        if !state.runtime.replace_session(state.workbook, session) {
            return Err(invalid("The workbook has closed"));
        }
        state.clock = clock;
        state.opened_at = stamp;
        state.saved_at = stamp;
        state.journaled = stamp.model;
        state.save_format = None;
        state.look = None;
        state.proposals.clear();
        state.chat.replace_workbook();
        state.proposal_revision += 1;
        state.touches.clear();
        state.calc_touches.clear();
        state.calculation_changes = None;
        state.execution = None;
        state.iteration = None;
        *state.workbook_census.get_mut() = None;
        *state.dependency_atlas.get_mut() = None;
        state.baseline = None;
        state.update_selection(SelectionCause::Open);
        // A reload ends what the page copied and any mark on the workbook it replaced; one in another workbook stays.
        state.page_mark = None;
        state.copied_objects = None;
        let replaced = state.workbook;
        if state.runtime.page_copy(replaced).is_some()
            || state.runtime.marked_copy().is_some_and(|mark| mark.workbook == replaced)
        {
            let _ = state.runtime.execute_app(calc_host::automation::Actor::User, calc_host::automation::AppCommand::ClearMark);
        }
        let mut local = self.local.borrow_mut();
        local.macro_views.clear();
        local.macro_ended = false;
        drop(local);
        state.take_choice(choice);
        state.open_file_macros(origin);
        state.take_as_starter();
        // Nothing shown for the workbook that was here stands for the one that is.
        let settled = state.surfaces.replace_workbook();
        let stamp = state.stamp();
        drop(state);
        surfaces::run(settled);
        Ok(stamp)
    }

    /// What a committed change to the sheets left this window on, for a client that knows the reply. A macro that
    /// turned screen updating off holds selections back, here too.
    fn receipt(&self, stamp: Stamp, notice: Option<String>) -> Option<EditReceipt> {
        let state = self.host.borrow();
        if !state.session().screen_updating() {
            return None;
        }
        let selection = state.selection();
        let sheet = state.chart_sheet.or_else(|| state.selection.active.map(|at| Sheet::of(at.sheet())));
        let receipt = EditReceipt { stamp, sheet, selection, notice };
        let agreed = self.agreement.borrow();
        agreed.as_ref()?.admits(&WorkbookReply::Receipt(receipt.clone())).ok()?;
        Some(receipt)
    }

    fn request(&self, message: WorkbookRequest) -> Result<WorkbookReply, Refusal> {
        Ok(match message {
            WorkbookRequest::Hello { .. } => return Err(invalid("A Hello carries no binary payload")),
            WorkbookRequest::AnswerSurface { id, incarnation, revision, answer } => {
                self.answer_surface((id, incarnation, revision), answer)?;
                WorkbookReply::Accepted
            }
            WorkbookRequest::SurfaceInput { id, incarnation, revision, input } => {
                self.surface_input((id, incarnation, revision), input)?;
                WorkbookReply::Accepted
            }
            WorkbookRequest::Open { .. } => return Err(invalid("The workbook file is missing")),
            WorkbookRequest::GrantFile { .. } => return Err(invalid("A granted file needs a binary carrier")),
            WorkbookRequest::HoldSecret => return Err(invalid("A password needs a binary carrier")),
            WorkbookRequest::OfferAddin { .. } => return Err(invalid("The add-in file is missing")),
            WorkbookRequest::BlankWorkbook => return Err(invalid("A new workbook needs a binary carrier")),
            WorkbookRequest::ReadCustomization { .. } => return Err(invalid("The settings file is missing")),
            WorkbookRequest::WriteCustomization { .. } => return Err(invalid("A settings file needs a binary carrier")),
            WorkbookRequest::SaveCopy { .. } => return Err(invalid("A workbook copy needs a binary carrier")),
            WorkbookRequest::PaneContent { .. } => return Err(invalid("A pane's files need a binary carrier")),
            WorkbookRequest::Ask { query, budget } => {
                WorkbookReply::Answer(self.ask(query, budget)?)
            }
            WorkbookRequest::Watch { query, budget } => {
                WorkbookReply::Watching(self.watch(query, budget)?)
            }
            WorkbookRequest::Unwatch(id) => {
                self.unwatch(id);
                WorkbookReply::Accepted
            }
            WorkbookRequest::AcknowledgeTiles { transaction } => {
                let mut local = self.local.borrow_mut();
                if local.awaiting_tiles == Some(transaction) {
                    local.awaiting_tiles = None;
                }
                WorkbookReply::Accepted
            }
            WorkbookRequest::ResetTiles => {
                let mut local = self.local.borrow_mut();
                local.awaiting_tiles = None;
                for watch in local.watches.values_mut() {
                    if matches!(watch.query, WorkbookQuery::Cells { .. }) {
                        watch.answer = None;
                    }
                }
                WorkbookReply::Accepted
            }
            WorkbookRequest::Select {
                selection,
                client_seq,
            } => {
                self.select(selection, client_seq)?;
                WorkbookReply::Accepted
            }
            WorkbookRequest::ReportScroll { sheet, row, column, client_seq, workbook } => {
                self.report_scroll(sheet, row, column, client_seq, workbook)?;
                WorkbookReply::Accepted
            }
            WorkbookRequest::AskScroll { sheet } => {
                let state = self.host.borrow();
                let (zoom, (row, column)) = state
                    .runtime
                    .window_view(state.workbook, state.window_number(), sheet.id())
                    .ok_or_else(|| invalid("The window is not open"))?;
                WorkbookReply::Scroll { sheet, row, column, zoom }
            }
            WorkbookRequest::Navigate(target) => {
                self.navigate(target)?;
                WorkbookReply::Accepted
            }
            WorkbookRequest::TellClick { workbook, areas, right } => {
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                let mut state = self.host.borrow_mut();
                self.check_write(&state)?;
                if workbook != state.stamp().workbook {
                    return Err(invalid("This click was in another workbook."));
                }
                let goes_on = state.tell_click(areas, right)?;
                self.local.borrow_mut().macro_ended = true;
                WorkbookReply::Clicked { goes_on }
            }
            WorkbookRequest::Press { down } => {
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                self.host.borrow_mut().press(self.id, down);
                WorkbookReply::Accepted
            }
            WorkbookRequest::TellLinkFollowed { workbook, at } => {
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                let mut state = self.host.borrow_mut();
                self.check_write(&state)?;
                if workbook != state.stamp().workbook {
                    return Err(invalid("This link was in another workbook."));
                }
                let before = state.stamp();
                state.session_mut().notify_hyperlink_followed(at.cell().ok_or_else(|| invalid("Invalid worksheet cell"))?);
                state.record_macro_changes(before, "FollowHyperlink");
                self.local.borrow_mut().macro_ended = true;
                WorkbookReply::Accepted
            }
            WorkbookRequest::ReviewMacro { procedure } => {
                WorkbookReply::MacroReview(self.review_macro(procedure)?)
            }
            WorkbookRequest::Preview { batch, depth } => {
                WorkbookReply::Preview(self.preview(&batch, depth)?)
            }
            WorkbookRequest::PreviewProposal { proposal, units, depth } => {
                if !matches!(self.origin, Origin::User { .. }) {
                    return Err(Refusal::PolicyRefused);
                }
                let mut state = self.host.borrow_mut();
                WorkbookReply::Preview(proposal::preview(&mut state, &proposal, &units, depth)?)
            }
            WorkbookRequest::Commit(batch) => {
                let sheets = batch::changes_sheets(&batch);
                let before = self.host.borrow().stamp();
                let elsewhere = self.host.borrow().pastes_from_elsewhere(&batch);
                let stamp = self.commit(batch)?;
                // The journal alone cannot bring back what another workbook held.
                if !elsewhere {
                    self.host.borrow_mut().journals(before, stamp);
                }
                let notice = self.host.borrow_mut().session_mut().take_unread_link();
                match (sheets || notice.is_some()).then(|| self.receipt(stamp, notice)).flatten() {
                    Some(receipt) => WorkbookReply::Receipt(receipt),
                    None => WorkbookReply::Stamp(stamp),
                }
            }
            WorkbookRequest::Run(Operation::RunMacro { approval }) => {
                let run = self.run_macro(&mut self.host.borrow_mut(), approval, None)?;
                WorkbookReply::MacroRun(run.expect("a run nobody can answer later ends"))
            }
            WorkbookRequest::Run(operation) => {
                let before = self.host.borrow().stamp();
                let replays = operation.replays() == Some(true);
                let stamp = self.run(operation)?;
                if replays {
                    self.host.borrow_mut().journals(before, stamp);
                }
                WorkbookReply::Stamp(stamp)
            }
            WorkbookRequest::FormulaQuery(query) => self.formula_request(|host| host.handle(query))?,
            WorkbookRequest::FormulaOperation(operation) => {
                self.formula_request(|host| host.operate(operation))?
            }
        })
    }
}
