//! The host's state: the loaded workbook, its current authored revision and the engine state of
//! that revision, owned together.

use crate::recalc::RecalcFailed;
use calc_doc::{
    CalcMode, DateSystem, LoadError, LoadedWorkbook, OpenError, OpenPolicy, PackageRead,
};
use calc_doc_model::value::{CellKey, GridArea, IdAllocator, NumericMode, SheetId};
use calc_doc_model::{AuthoredRevision, ModelRoot, SheetEntry, SheetKind, SheetVisibility};
use calc_engine::{CacheWithoutFormula, EngineState, RecalcWork};
use calc_fml::{CalcEnvironment, DateSystem as FmlDateSystem, FormatProfile};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

/// What a host is opened with besides the package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostOptions {
    /// The numeric mode every calculation of the workbook runs under, for as long as it is open.
    /// [`calc_func::Processor::numeric_mode`] gives the one that calculates as a processor's maker.
    /// A saved file does not hold it, and values read from a file stand until they are recalculated.
    /// By default that of [`calc_func::Processor::Default`].
    pub numeric: NumericMode,
    /// The version of Excel whose answers the workbook's functions give, for as long as it is open. A saved
    /// file does not hold it either.
    pub excel_version: calc_func::ExcelVersion,
    /// The most formula cells an edit may leave the workbook holding when it adds formula cells:
    /// an edit that adds more formula cells than it removes and leaves more than this is refused
    /// before anything commits ([`crate::CommandError::FormulaBudget`]). An edit that adds none
    /// is admitted whatever the count, and opening a workbook is bounded only by the
    /// [`OpenPolicy`] limits. `None` admits every edit the engine reserves node IDs for.
    pub formula_cell_budget: Option<usize>,
    /// The calculation mode [`crate::step`] follows; `None` follows the mode the package's
    /// `calcPr` declares ([`HostState::calc_mode`]).
    pub calc_mode: Option<CalcMode>,
    /// `Application.CalculateBeforeSave` as a macro put it; `None` follows the file's `calcOnSave`.
    pub calculate_before_save: Option<bool>,
    /// `Workbook.PrecisionAsDisplayed` as a macro put it. `None` follows the file's `fullPrecision`.
    pub precision_as_displayed: Option<bool>,
    /// The host's locale profile (decimal and group separators, currency, date order), which
    /// TEXT, VALUE, FIXED, DOLLAR and number text read as a number use. `None` refuses them.
    pub locale: Option<FormatProfile>,
    /// Pad the hour of built-in date-time format 22, independently of the short date.
    pub time_leading_zero: bool,
}

impl Default for HostOptions {
    fn default() -> Self {
        HostOptions {
            numeric: calc_func::Processor::Default.numeric_mode().expect("the default is there on every machine"),
            excel_version: Default::default(),
            formula_cell_budget: None,
            calc_mode: None,
            calculate_before_save: None,
            precision_as_displayed: None,
            locale: None,
            time_leading_zero: false,
        }
    }
}

impl HostOptions {
    /// Only what the application's workbooks share, the regional settings, whose processor they
    /// calculate as and which version of Excel, the others at their defaults: what another workbook of the same application
    /// opens with.
    pub fn regional(&self) -> HostOptions {
        HostOptions {
            numeric: self.numeric.clone(),
            excel_version: self.excel_version,
            locale: self.locale,
            time_leading_zero: self.time_leading_zero,
            ..HostOptions::default()
        }
    }
}

/// The calculation context a host's recalculations apply ([`HostState::recalc_context`]), which
/// is what a comparison names as its run's context. It is not what the package declares: a
/// package's `workbookPr` and `calcPr` may name other settings
/// ([`HostState::declared_date1904`]).
///
/// The numeric mode and the iteration settings vary. calc-doc reads the workbook part's
/// `calcPr` iteration settings (`iterate`, `iterateCount`, `iterateDelta`) into the model, and
/// [`calc_engine::begin_recalc`] applies them (L3, dc-m3u): with iteration on, the formulas on a
/// cycle are calculated in passes up to `max_iterations` until no value changes by `max_change`
/// or more; with it off, each formula on a cycle, and each that reads one, keeps what its cell
/// held by the circular-reference rule (dc-y2o.1, [`calc_engine::Calculation::held_by_circular_rule`]).
/// The date system is the one the
/// package's `workbookPr` declares (`date1904`), which every evaluation reads its serial dates in.
/// Whatever the package declares, every result is published at full precision whatever its
/// number format displays: precision as displayed is not applied (no bead owns it yet; the engine
/// has no number formats of results to round to).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RecalcContext {
    /// Serial dates count in the 1904 date system; `false`: the 1900 date system.
    pub date1904: bool,
    /// Circular references are calculated iteratively; `false`: their formulas keep what their
    /// cells held, by the circular-reference rule.
    pub iteration: bool,
    /// The most passes an iterating recalculation runs (`calcPr`'s `iterateCount`; Excel's
    /// default, 100, when the package declares none).
    pub max_iterations: u32,
    /// The change below which an iterating recalculation stops, as binary64 bits (`calcPr`'s
    /// `iterateDelta`; Excel's default, 0.001, when the package declares none).
    pub max_change_bits: u64,
    /// Results are rounded to the precision their number format displays; `false`: full
    /// precision.
    pub precision_as_displayed: bool,
    /// The numeric mode every recalculation runs under ([`HostOptions::numeric`]).
    pub numeric: NumericMode,
}

/// Why [`HostState::open`] made no host.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenFailure {
    /// calc-doc refused the package.
    Package(OpenError),
    /// calc-doc refused the package's workbook.
    Workbook(LoadError),
    /// calc-doc's loaded records hold a cached result for a cell whose loaded input is not a
    /// formula, which the engine refuses to publish.
    Caches(CacheWithoutFormula),
}

impl fmt::Display for OpenFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenFailure::Package(error) => write!(f, "the package was refused: {error}"),
            OpenFailure::Workbook(error) => write!(f, "the workbook was refused: {error}"),
            OpenFailure::Caches(error) => write!(f, "the file caches were refused: {error}"),
        }
    }
}

impl std::error::Error for OpenFailure {}

/// Repairs made while opening the source. Applications can show the full typed details and
/// counts without treating a repaired workbook as a clean open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenReport<'a> {
    /// Repairs in the order reported by the document loader.
    pub repairs: &'a [calc_doc::LoadRepair],
    /// Number of repairs by diagnostic code.
    pub repair_counts: std::collections::BTreeMap<&'static str, u64>,
}

/// Worksheet window view properties changed by automation and persisted on save (dc-p3rg9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SheetViewOverride {
    pub zooms: calc_doc::SheetZooms,
    pub top_left: Option<(u32, u32)>,
    pub pane_top_left: Option<(u32, u32)>,
    pub show_grid_lines: Option<bool>,
    pub show_row_col_headers: Option<bool>,
    pub show_formulas: Option<bool>,
    pub show_zeros: Option<bool>,
    pub right_to_left: Option<bool>,
    pub show_outline_symbols: Option<bool>,
    /// The color of the gridlines as an index of the workbook's colors; 64 is the automatic one.
    pub grid_color: Option<u8>,
    pub mode: Option<calc_doc::SheetViewMode>,
}

impl SheetViewOverride {
    /// `cell` (row, column) becomes the first one of the window, or with `frozen` panes of the part that scrolls.
    pub(crate) fn scroll_to(&mut self, frozen: bool, cell: (u32, u32)) {
        *if frozen { &mut self.pane_top_left } else { &mut self.top_left } = Some(cell);
    }

    fn apply_zoom(&self, view: &mut calc_doc::SheetView) {
        if let Some(mode) = self.mode {
            view.set_mode(mode);
        }
        for mode in calc_doc::SheetViewMode::ALL {
            if let Some(percent) = self.zooms.get(mode) {
                view.zooms.set(mode, percent);
                if mode == view.active_mode() {
                    view.zoom = Some(percent);
                }
            }
        }
    }
}

/// The version of the calculation engine DNA Calc follows, as a file's `calcId` says it (Excel 16.0.20527).
pub(crate) const CALCULATION_ENGINE: u32 = 191029;

/// The document properties as they are when read: those set since opening, or the file's.
#[derive(Clone, Debug)]
pub(crate) enum LaterProperties {
    Set(std::sync::Arc<calc_doc::DocumentProperties>),
    File(calc_doc::PropertiesOfFile),
}

impl LaterProperties {
    pub(crate) fn read(&self) -> Result<calc_doc::DocumentProperties, calc_doc::PropertiesError> {
        match self {
            Self::Set(properties) => Ok((**properties).clone()),
            Self::File(file) => file.read(),
        }
    }
}

/// The engine's state with the cells whose results are out of date, once a reader has asked for them: a macro reads one
/// cell after the other while nothing changes. Everything that may change the state forgets them.
#[derive(Debug)]
pub(crate) struct HeldEngine {
    state: EngineState,
    stale: std::sync::OnceLock<Arc<[CellKey]>>,
}

impl From<EngineState> for HeldEngine {
    fn from(state: EngineState) -> Self {
        Self { state, stale: std::sync::OnceLock::new() }
    }
}

impl std::ops::Deref for HeldEngine {
    type Target = EngineState;
    fn deref(&self) -> &EngineState {
        &self.state
    }
}

impl std::ops::DerefMut for HeldEngine {
    fn deref_mut(&mut self) -> &mut EngineState {
        self.stale.take();
        &mut self.state
    }
}

impl HeldEngine {
    /// [`EngineState::stale`], worked out once for each state.
    pub(crate) fn stale_cells(&self, model: &ModelRoot) -> Option<Arc<[CellKey]>> {
        if model.revision() != self.state.revision() {
            return None;
        }
        if let Some(stale) = self.stale.get() {
            debug_assert_eq!(Some(&**stale), self.state.stale(model).as_deref(), "the state changed unnoticed");
            return Some(stale.clone());
        }
        let stale: Arc<[CellKey]> = self.state.stale(model)?.into();
        Some(self.stale.get_or_init(|| stale).clone())
    }
}

/// One open workbook: the workbook calc-doc loaded from a package (which keeps the package for a
/// later save), the current authored revision of its model, and the engine state at that
/// revision. The host is the one owner that changes either: [`crate::dispatch`] commits an edit
/// to both, [`crate::step`] drives the engine's recalculation, and [`crate::project`] reads both.
/// The authored revision and the engine state are always at one revision.
#[derive(Debug)]
pub struct HostState {
    /// Identifies this open host for revision-bound prepared commands.
    pub(crate) command_scope: u64,
    pub(crate) skin_view: u64,
    pub(crate) skin_calc: u64,
    pub(crate) sheet_ids: IdAllocator<SheetId>,
    pub(crate) sheet_identities: std::collections::BTreeMap<calc_doc_model::SheetKey, SheetId>,
    /// The workbook as calc-doc loaded it. Its model is the loaded revision, never the current
    /// one, which is `model`.
    pub(crate) loaded: LoadedWorkbook,
    pub(crate) model: Arc<ModelRoot>,
    pub(crate) engine: HeldEngine,
    pub(crate) options: HostOptions,
    /// Regional meanings of undeclared built-ins; authored style records retain their IDs.
    pub(crate) builtin_formats: std::collections::BTreeMap<u32, String>,
    /// The recalculation in progress, between two [`crate::step`] calls.
    pub(crate) work: Option<RecalcWork>,
    pub(crate) async_records: calc_engine::AsyncReturns,
    /// Unmet requirements whose live display was interrupted by a noncalculating keyboard save.
    pub(crate) interrupted_async: std::collections::BTreeMap<CellKey, (calc_value::NodeId, u64)>,
    pub(crate) last_calculation_completion: Option<calc_engine::CompletionReceipt>,
    pub(crate) pinned_calculations: std::rc::Rc<std::cell::Cell<usize>>,
    /// Revokes owner-held continuations even when no cell calculation is active.
    pub(crate) calculation_authority: u64,
    pub(crate) current_facts: Option<Arc<crate::facts::HostFacts>>,
    pub(crate) admitted_model_snapshots:
        std::cell::RefCell<Vec<std::sync::Weak<calc_doc_model::DataModel>>>,
    pub(crate) cube_cache:
        std::cell::RefCell<Option<(Arc<calc_doc_model::DataModel>, calc_func::CubeLookup)>>,
    pub(crate) functions: calc_fml::CallableTable,
    /// The functions the host set ([`HostState::set_user_functions`]), before the projects of the
    /// other open workbooks are added to them (dc-snz.9).
    pub(crate) base_functions: calc_fml::CallableTable,
    /// The workbook's VBA project provides no function ([`HostState::set_macros_disabled`]).
    macros_disabled: bool,
    /// The workbook's own VBA project, as it publishes it to the other open workbooks.
    pub(crate) project_functions: Option<calc_fml::CallableTable>,
    /// The runtime register of open workbooks this one is among, with its identity there.
    pub(crate) open_books:
        std::cell::RefCell<Option<(std::rc::Rc<crate::open_books::OpenProviders>, u64)>>,
    /// The other open workbooks' projects added to `functions`, by full name, with the identity
    /// of the table added; and the register generation they were read at (`None`: not yet read).
    pub(crate) provided: std::collections::BTreeMap<String, u64>,
    pub(crate) provided_generation: Option<u64>,
    /// The host's way to fetch a URL a workbook names; none gives Excel's failed-fetch results.
    pub(crate) fetch_route: Option<std::rc::Rc<dyn calc_func::FetchRoute>>,
    /// The pictures the opened file cached, by wire URL (see `CachedPictureRoute`).
    pub(crate) picture_cache:
        std::rc::Rc<std::collections::BTreeMap<String, calc_doc_model::value::ImageValue>>,
    /// The host's way to read a file IMPORTCSV and IMPORTTEXT name; none gives Excel's unreadable-file result.
    pub(crate) import_route: Option<std::rc::Rc<dyn calc_func::ImportRoute>>,
    /// Execution policy and audit log enforced on formula outside-reach routes (dc-hk7im).
    pub(crate) formula_policy:
        std::rc::Rc<std::cell::RefCell<crate::formula_policy::FormulaPolicyState>>,
    pub(crate) rtd_inputs: std::rc::Rc<calc_fml::rtd::RtdLedger>,
    /// The owner's capability to join or start RTD topics while this host evaluates, and the
    /// provisional values it returned that this host must admit before publishing.
    pub(crate) rtd_connector: Option<std::rc::Rc<dyn calc_fml::RtdConnector>>,
    /// The sheet and cell the person has active (the session's selection), which a VBA
    /// function's `ActiveSheet` and `Selection` answer (dc-hsa5.12). `None` until a session
    /// selects; the workbook's active sheet and its A1 stand in until then.
    pub(crate) user_view: Option<calc_func::UserView>,
    pub(crate) rtd_connected: crate::recalc::ConnectedQueue,
    /// The moves of cells that the RTD connector knows of.
    pub(crate) rtd_moves: std::cell::RefCell<Vec<calc_fml::reference::StructuralEdit>>,
    /// The application's calculation mode, one for all its workbooks (`Application.Calculation`, dc-6jt0v); `None`
    /// in a workbook that no application holds, which goes by its own.
    pub(crate) application_mode: std::cell::RefCell<std::rc::Rc<std::cell::Cell<Option<CalcMode>>>>,
    /// The mode this workbook was last calculated or set under: what tells that it left Manual.
    pub(crate) mode_followed: Option<CalcMode>,
    /// The workbook left Manual calculation since it was last calculated.
    pub(crate) resume_requested: bool,
    /// The RTD values admitted since the owner last asked, in admission order: the latest
    /// [`crate::recalc::MOST_ADMISSIONS`] of them.
    pub(crate) rtd_admissions: std::collections::VecDeque<crate::RtdAdmission>,
    pub(crate) rtd_receipts:
        std::collections::BTreeMap<calc_fml::TopicKey, (calc_fml::RtdLease, crate::RtdReceipt)>,
    pub(crate) observation_clock: Option<fn() -> Option<u64>>,
    pub(crate) pivot_refresh_times:
        std::cell::RefCell<std::collections::VecDeque<crate::pivot::RefreshTime>>,
    pub(crate) references: std::rc::Rc<calc_fml::reference::ReferenceTracker>,
    pub(crate) calculation_interest: Vec<calc_doc_model::value::GridArea>,
    pub(crate) full_calculate_requested: bool,
    pub(crate) transformed_calculation_scope: Option<calc_engine::CalcScope>,
    /// Whether the edits being committed are an undo's or a redo's.
    pub(crate) replaying: bool,
    /// An undo, and a search that is over, bring numbers back as the cells held them, also more exact ones than displayed precision would enter.
    pub(crate) numbers_as_they_were: bool,
    pub(crate) requested_calculation: Option<(calc_engine::CalcScope, calc_engine::EvalSelection)>,
    /// A calculation of the workbook was asked for as well: it begins after the one of `requested_calculation`.
    pub(crate) workbook_calculation_waits: bool,
    pub(crate) observe_requested_calculation: bool,
    pub(crate) calculation_source: Option<calc_engine::contract::CommandId>,
    pub(crate) calculation_cancelled: bool,
    /// The revision whose commit is not calculated, and how many formulas it left ([`HostState::calculation_waits`]).
    pub(crate) waits_at: Option<(AuthoredRevision, usize)>,
    /// The latest [`crate::recalc::MOST_CALC_EVENTS`] at least, and no more than twice as many.
    pub(crate) calc_events: Vec<calc_engine::CalcEvent>,
    pub(crate) last_calculation_admission: Option<calc_engine::contract::AdmissionReceipt>,
    /// The latest revisions that changed only what cells hold, each with those cells ([`Self::cells_written_since`]).
    pub(crate) cell_writes: std::collections::VecDeque<(AuthoredRevision, Vec<GridArea>)>,
    pub(crate) called_values: std::cell::RefCell<crate::conditional::CalledValues>,
    /// What `Worksheet.EnableSelection` keeps a person from selecting while a sheet is protected: locked cells, and
    /// unlocked ones. No file keeps it. The last says that it was set while the sheet was protected.
    pub(crate) unselectable: std::cell::RefCell<std::collections::BTreeMap<SheetId, ([bool; 2], bool)>>,
    /// The revision the last published generation calculated; `None` before the first.
    pub(crate) published: Option<AuthoredRevision>,
    /// The last edit changed only looks, so the formulas that call a volatile function wait for the next entry even
    /// when the clock has gone on.
    pub(crate) volatile_rests: bool,
    /// Why the last recalculation published nothing, with the revision it was of, until one
    /// publishes.
    pub(crate) last_failure: Option<(AuthoredRevision, RecalcFailed)>,
    /// Whether an edit committed since the workbook was opened changed a cell's input or formula.
    /// Until one does, every file cache is the package's result for the inputs it holds.
    pub(crate) inputs_changed_since_open: bool,
    /// The highest drawing, table and table-number identities this session has issued (dc-piw0.10 Q14):
    /// Excel never reuses one within a session; a reopened file starts again at the lowest free.
    pub(crate) issued: crate::shapes::IssuedIds,
    /// Whether [`crate::calculate`] asked for a recalculation that has not begun yet.
    pub(crate) calculate_requested: bool,
    /// Whether the calculation in progress (or last begun) was asked for: Calculate Now, a full
    /// recalculation, an authored change since the last publication or a reload of the callables.
    /// A calculation that was not asked for and calculated no formula did not run for the
    /// workbook's events (`AfterCalculate`).
    pub(crate) calculation_demanded: bool,
    /// The calculations that ended and that nobody told the native add-ins of yet.
    pub(crate) calculation_endings: crate::CalculationEndings,
    /// The serial date and time NOW and TODAY read ([`HostState::set_clock`]); `None` refuses
    /// them.
    pub(crate) clock: Option<f64>,
    /// The row and column insertions and deletions that lead from the workbook as opened to the
    /// current revision, in order: what moves the sizes and formats the file gave
    /// ([`HostState::sheet_geometry`], [`HostState::number_format`]) and what a save moves the
    /// package's rows and columns by.
    pub(crate) axis_edits: Vec<calc_doc_model::AxisEdit>,
    /// Each sheet's last row with an input before the edit of this revision cleared or deleted it: the calculation the
    /// edit starts still takes it for the sheet's last used row (see [`HostState::keep_last_rows`]).
    pub(crate) last_rows_before: Option<(calc_doc_model::AuthoredRevision, BTreeMap<SheetId, u32>)>,
    /// The definitions before the edit of this revision, which hid, showed or filtered rows: the calculation the edit
    /// starts still takes the rows hidden there as used (see [`HostState::keep_hidden_rows`]).
    pub(crate) rows_before: Option<(calc_doc_model::AuthoredRevision, Arc<calc_doc_model::Definitions>)>,
    /// The sheets whose last rows were cleared or deleted since the file was opened. Empty rows the file held count
    /// for the last used row no more.
    pub(crate) last_rows_cleared: BTreeSet<SheetId>,
    /// Those edits together with the cuts and shifts of cells since then, in order: what a range that a program holds
    /// goes back through when an earlier revision comes back whole.
    pub(crate) moves: Vec<calc_fml::reference::StructuralEdit>,
    /// The file the workbook was opened from ([`HostState::set_file`]); `None` refuses what
    /// CELL reads of it.
    pub(crate) file: Option<calc_fml::WorkbookFile>,
    /// The application's facts INFO reads ([`HostState::set_application`]).
    pub(crate) application: Option<calc_fml::ApplicationFacts>,
    /// Worksheet window view overrides changed by automation (dc-p3rg9).
    sheet_view_overrides: std::cell::RefCell<crate::runtime::window_table::ViewCell>,
    /// Sheet protection a macro set (`Some`) or removed (`None`), saved as `sheetProtection` (dc-9b7zd).
    pub(crate) sheet_protection_saves:
        std::collections::BTreeMap<SheetId, Option<crate::sheet_protection::HeldProtection>>,
    /// The ranges that may be changed on a protected sheet, for the sheets where they were changed since the file was
    /// opened, and the ranges whose password was given.
    pub(crate) edit_ranges: std::collections::BTreeMap<SheetId, crate::edit_ranges::HeldRanges>,
    pub(crate) unlocked_ranges: std::collections::BTreeSet<(SheetId, String)>,
    /// Structure protection set (`Some(Some(..))`) or removed (`Some(None)`) since the file was opened.
    pub(crate) book_protection: Option<Option<calc_doc::BookProtection>>,
    /// Who the edit under way comes from (dc-l74t0): a program inside an object-model write, else a person.
    pub(crate) editor: crate::Editor,
    /// Whether that program is a Guarded macro or add-in ([`crate::HostState::formulas_limited`]).
    pub(crate) guarded_code: bool,
    /// `Workbook.DisplayDrawingObjects` as set since the file was opened, saved as `showObjects`.
    pub(crate) display_objects: Option<calc_doc::DisplayObjects>,
    /// The definitions whose names were searched for the macro language's functions. An edit of cells
    /// shares them from one revision to the next, so it causes no new search.
    macro_names_seen: Option<Arc<calc_doc_model::Definitions>>,
    /// The content that is in the workbook's file (`Workbook.Saved`). `None` after `Saved = False`.
    pub(crate) saved: Option<AuthoredRevision>,
    /// The document properties set since opening.
    pub(crate) document_properties: Option<std::sync::Arc<calc_doc::DocumentProperties>>,
    /// The custom XML items since a macro first changed one; `None` while they are the file's.
    pub(crate) custom_xml_parts: Option<std::sync::Arc<Vec<calc_doc::CustomXmlPart>>>,
    /// Settings that macros changed since the file was opened; the next save writes them.
    pub(crate) settings: std::sync::Arc<calc_doc::BookSettings>,
    /// The workbook's VBA project as edited since the file was opened (a module an edit in the
    /// debugger changed, dc-lgrtp), as the `vbaProject.bin` blob CalcVBA wrote: the project
    /// [`HostState::vba_project`] reads and the save writes. It is kept apart from the authored
    /// revisions, so Undo and Redo of workbook edits leave it. `None`: the package's own.
    pub(crate) vba_project: Option<Arc<[u8]>>,
    /// The ActiveX controls that changed since the file was opened.
    pub(crate) active_x: Arc<calc_doc::ActiveXChanges>,
}

/// What a control that is in no file yet keeps goes by this name until the save. No part of a file has such a name.
pub(crate) fn new_active_x_part(sheet: SheetId, id: u32) -> String {
    format!("new control {id} of {sheet:?}")
}

pub(crate) fn next_command_scope() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |current| current.checked_add(1),
    )
    .expect("host command namespace exhausted")
}

/// One parsed workbook package from which a caller can open independent hosts.
pub struct PreparedWorkbook {
    loaded: LoadedWorkbook,
    sheet_slots: usize,
    calc_chain: Vec<CellKey>,
}

fn load_workbook(
    source: Arc<dyn PackageRead>,
    policy: &OpenPolicy,
) -> Result<(LoadedWorkbook, IdAllocator<SheetId>), OpenFailure> {
    let document = calc_doc::open(source, policy).map_err(OpenFailure::Package)?;
    let mut sheet_ids = IdAllocator::new();
    let loaded = calc_doc::load(&document, &mut sheet_ids).map_err(OpenFailure::Workbook)?;
    Ok((loaded, sheet_ids))
}

impl PreparedWorkbook {
    /// Validate and load the package once. The source must retain its original bytes.
    pub fn read(source: Arc<dyn PackageRead>, policy: &OpenPolicy) -> Result<Self, OpenFailure> {
        let (loaded, sheet_ids) = load_workbook(source, policy)?;
        let calc_chain = loaded.calc_chain();
        Ok(Self {
            loaded,
            sheet_slots: sheet_ids.slot_count(),
            calc_chain,
        })
    }

    /// Start a new host with its own identity, graph and calculation state.
    pub fn fresh_host(&self, options: HostOptions) -> Result<HostState, OpenFailure> {
        // The loader issued the initial sheet IDs consecutively from a fresh allocator.
        let mut sheet_ids: IdAllocator<SheetId> = IdAllocator::new();
        for _ in 0..self.sheet_slots {
            sheet_ids
                .issue()
                .expect("a sheet slot issued when loading the package");
        }
        HostState::open_loaded(
            self.loaded.clone(),
            sheet_ids,
            self.calc_chain.clone(),
            options,
        )
    }
}

impl HostState {
    /// Inspect only existing bindings; candidates still need context and an executed read
    /// certificate before any future value memo could reuse them.
    pub fn name_memo_candidates(
        &self,
        caller: CellKey,
    ) -> Option<Vec<calc_fml::NameMemoCandidate>> {
        self.engine
            .name_memo_candidates(&self.model, self.engine.node_at(caller)?)
    }

    /// Returns live and expired entries in the engine’s formula plan interner.
    pub fn plan_cache_stats(&self) -> calc_fml::PlanCacheStats {
        self.engine.plan_cache_stats()
    }

    /// Already-bound volatile formula anchors. This passive query neither binds
    /// nor calculates a formula; callers can follow `dependents` for its readers.
    pub fn volatile_formula_cells(&self) -> Vec<CellKey> {
        self.volatile_formula_anchors().collect()
    }

    /// Iterates over bound volatile formula anchors without binding or calculating them.
    pub fn volatile_formula_anchors(&self) -> impl Iterator<Item = CellKey> + '_ {
        self.engine
            .nodes()
            .filter(|node| self.engine.is_volatile(node.id()))
            .map(|node| node.anchor())
    }

    /// The admitted RTD input cut can advance independently of published calculation.
    pub fn rtd_revision(&self) -> u64 {
        calc_fml::RtdCut::version(self.rtd_inputs.as_ref())
    }

    /// Iterates over the latest admitted values without connecting to any provider.
    pub fn rtd_topics(&self) -> impl Iterator<Item = (&calc_fml::TopicKey, &calc_fml::RtdEntry)> {
        self.rtd_inputs.entries()
    }

    /// Read admission counts without consuming the native event stream.
    pub fn rtd_receipt(
        &self,
        topic: &calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
    ) -> Option<crate::RtdReceipt> {
        self.rtd_receipts
            .get(topic)
            .filter(|(held, _)| *held == lease)
            .map(|(_, receipt)| *receipt)
    }

    /// `text`, a formula in A1 notation without its `=`, as it stands at `at` in R1C1 notation, with its `=`.
    pub fn formula_text_r1c1(&self, text: &str, at: CellKey) -> Option<String> {
        use calc_fml::reference::ReferenceNotation::{A1, R1C1};
        calc_engine::convert_formula_notation(&self.model, text, at, A1, R1C1).map(|body| format!("={body}"))
    }

    /// The authored formula at a cell in the workbook context's R1C1 notation.
    pub fn formula_r1c1(&self, at: CellKey) -> Option<String> {
        use calc_fml::reference::ReferenceNotation::{A1, R1C1};

        let calc_doc_model::CellInput::Formula(formula) = self.model.cell(at)? else {
            return None;
        };
        let source = formula.rendered();
        let text = String::from_utf16(source.utf16_code_units()).ok()?;
        calc_engine::convert_formula_notation(&self.model, &text, at, A1, R1C1)
            .map(|body| self.own_add_in_names(format!("={body}")))
    }

    /// A read-only source cut for another workbook's engine context. Imported and
    /// uncertified formula values remain unavailable inside the snapshot.
    pub fn linked_snapshot(&self) -> Arc<calc_engine::LinkedWorkbookSnapshot> {
        self.engine
            .linked_snapshot(self.model.clone())
            .expect("host and engine revisions agree")
    }

    /// Supplies or removes the live snapshot for a numbered external link in this workbook.
    pub fn set_linked_workbook(
        &mut self,
        number: u32,
        source: Option<Arc<calc_engine::LinkedWorkbookSnapshot>>,
    ) -> Result<(), &'static str> {
        let Some(book) = self.model.definitions().external_book(number) else {
            return Err("the workbook has no external link with that number (dc-ylr)");
        };
        if source.is_some() {
            let subject = book
                .target
                .clone()
                .or_else(|| book.absolute_target.clone())
                .or_else(|| book.file_name.clone())
                .unwrap_or_else(|| format!("[{number}]"));
            if !self.formula_policy.borrow_mut().decide_open_workbook(subject) {
                return Err("policy denied external workbook link (dc-hk7im)");
            }
        }
        self.engine.set_linked_workbook(number, source);
        self.published = None;
        self.last_failure = None;
        Ok(())
    }
    /// Physical result rows; this does not claim calculation coverage or freshness.
    pub fn result_storage_stats(&self) -> calc_engine::ResultStorageStats {
        self.engine.result_storage_stats()
    }

    /// Captures the current callable identities and binding-time capabilities.
    pub fn user_function_bindings(&self) -> calc_fml::CallableBindings {
        self.functions.bindings()
    }
    /// The names of the callable user functions (add-in registrations and VBA), in table order.
    pub fn user_function_names(&self) -> Vec<String> {
        self.functions.names().map(str::to_owned).collect()
    }
    /// What the providers of the registered functions (add-ins) documented of them, in name order.
    pub fn user_function_descriptors(&self) -> Vec<calc_fml::CallableDescriptor> {
        self.functions.descriptors().cloned().collect()
    }
    /// The registrations of [`Self::set_user_functions`].
    pub fn user_functions(&self) -> &calc_fml::CallableTable {
        &self.base_functions
    }
    /// Replaces user-function registrations while preserving the host’s installed service routes.
    pub fn set_user_functions(&mut self, functions: calc_fml::CallableTable) {
        self.base_functions = functions.clone();
        self.macro_names_seen = None;
        let functions = if self.macros_disabled { functions.with_macros_disabled() } else { functions };
        let mut functions = self.with_open_books(functions);
        if self.fetch_route.is_some() || !self.picture_cache.is_empty() {
            let mediated: Option<std::rc::Rc<dyn calc_func::FetchRoute>> =
                self.fetch_route.as_ref().map(|route| {
                    std::rc::Rc::new(crate::formula_policy::MediatedFetchRoute::new(
                        route.clone(),
                        self.formula_policy.clone(),
                    )) as std::rc::Rc<dyn calc_func::FetchRoute>
                });
            let route: std::rc::Rc<dyn calc_func::FetchRoute> =
                if self.picture_cache.is_empty() {
                    mediated.expect("a route is bound")
                } else {
                    std::rc::Rc::new(crate::formula_policy::CachedPictureRoute::new(
                        mediated,
                        self.picture_cache.clone(),
                    ))
                };
            functions.register_fetch_route(&route);
        }
        if let Some(route) = &self.import_route {
            let mediated: std::rc::Rc<dyn calc_func::ImportRoute> =
                std::rc::Rc::new(crate::formula_policy::MediatedImportRoute::new(
                    route.clone(),
                    self.formula_policy.clone(),
                ));
            functions.register_import_route(&mediated);
        }
        if self.rtd_connector.is_some() {
            functions.register_rtd();
        }
        crate::uncertain::register(&mut functions);
        self.functions.replace(functions);
        self.engine
            .set_callable_bindings(&self.model, self.functions.bindings());
        self.published = None;
        self.last_failure = None;
    }

    /// Says whether the workbook's own VBA project provides no function, because the file holds none or its macros
    /// are disabled: a call of a name nothing provides is then #NAME? when it is calculated
    /// ([`calc_fml::CallableTable::with_macros_disabled`]). A host that has not settled this leaves such a call
    /// refused.
    pub fn set_macros_disabled(&mut self, disabled: bool) {
        if self.macros_disabled != disabled {
            self.macros_disabled = disabled;
            self.set_user_functions(self.base_functions.clone());
        }
    }

    /// `functions` with the projects the other open workbooks publish, each under its full name
    /// (dc-snz.9), where the workbook is open in a runtime; a provider `functions` already holds
    /// keeps its own registrations.
    fn with_open_books(&mut self, functions: calc_fml::CallableTable) -> calc_fml::CallableTable {
        let Some((register, book)) = self.open_books.borrow().clone() else {
            return functions;
        };
        let mut functions = functions.with_open_workbooks();
        self.provided.clear();
        for (path, project) in register.others(book) {
            if !functions.provides(&path) && functions.add_provided_by(&path, &project).is_ok() {
                self.provided.insert(path, project.identity());
            }
        }
        self.provided_generation = Some(register.generation());
        functions
    }

    /// Bring the other open workbooks' projects up to date before a calculation (dc-snz.9): a
    /// provider that opened, closed or was renamed since the last one replaces only the
    /// registrations under its full name, so only the calls that name it are bound again.
    pub(crate) fn refresh_open_books(&mut self) {
        let Some((register, book)) = self.open_books.borrow().clone() else {
            return;
        };
        register.set_worksheets(book, self.worksheet_count());
        let generation = register.generation();
        if self.provided_generation == Some(generation) {
            return;
        }
        if self.provided_generation.is_none() {
            let functions = std::mem::take(&mut self.functions);
            self.functions = functions.with_open_workbooks();
        }
        let others = register.others(book);
        let paths: std::collections::BTreeSet<String> =
            self.provided.keys().chain(others.keys()).cloned().collect();
        for path in paths {
            let now = others.get(&path);
            if now.map(calc_fml::CallableTable::identity) == self.provided.get(&path).copied()
                || self.base_functions.provides(&path)
            {
                continue;
            }
            if self.functions.set_provided_by(&path, now).is_ok() {
                match now {
                    Some(project) => self.provided.insert(path, project.identity()),
                    None => self.provided.remove(&path),
                };
            }
        }
        self.provided_generation = Some(generation);
        self.engine
            .set_callable_bindings(&self.model, self.functions.bindings());
    }

    /// Let the defined names call Excel's information functions, once one of them does. They need no macros: only a
    /// workbook with a project whose macros are off goes without them.
    pub(crate) fn refresh_macro_functions(&mut self) {
        let definitions = self.model.definitions();
        if self.macros_disabled && self.has_vba_project() || self.macro_names_seen.as_ref().is_some_and(|seen| Arc::ptr_eq(seen, definitions)) {
            return;
        }
        self.macro_names_seen = Some(Arc::clone(definitions));
        if crate::automation::information::add_macro_functions(&mut self.functions, &self.model) {
            self.engine.set_callable_bindings(&self.model, self.functions.bindings());
        }
    }

    /// Join the runtime register `register` as workbook `book`, publishing its project under
    /// `full_name`; the other workbooks' projects are added when it next calculates.
    pub(crate) fn join_open_books(
        &self,
        register: std::rc::Rc<crate::open_books::OpenProviders>,
        book: u64,
        full_name: &str,
    ) {
        register.publish(book, full_name, self.project_functions.as_ref());
        register.set_worksheets(book, self.worksheet_count());
        register.set_links(book, self.model.definitions().external_books().next().is_some());
        *self.open_books.borrow_mut() = Some((register, book));
    }

    fn worksheet_count(&self) -> u32 {
        let worksheets = self.model.sheets().iter().filter(|sheet| sheet.kind() == SheetKind::Worksheet);
        u32::try_from(worksheets.count()).unwrap_or(u32::MAX)
    }

    /// The worksheets of this workbook and, as each last published them, of the others open in the runtime.
    pub(crate) fn open_worksheets(&self) -> u32 {
        let others = self.open_books.borrow().as_ref().map_or(0, |(register, book)| register.other_worksheets(*book));
        self.worksheet_count() + others
    }

    /// Where the workbook's file is, or its name while it has none.
    pub(crate) fn full_name(&self) -> String {
        match &self.file {
            Some(file) => format!("{}{}", file.folder.as_deref().unwrap_or_default(), file.name),
            None => self.model.definitions().workbook_name().unwrap_or("Book1").to_owned(),
        }
    }

    /// Publish this workbook's own VBA project to the other open workbooks under `full_name`
    /// (`None`: it publishes none).
    pub(crate) fn set_project_functions(
        &mut self,
        project: Option<calc_fml::CallableTable>,
        full_name: &str,
    ) {
        self.project_functions = project;
        self.publish_project(full_name);
    }

    /// Publish the project again, as under a new full name.
    pub(crate) fn publish_project(&self, full_name: &str) {
        if let Some((register, book)) = self.open_books.borrow().as_ref() {
            register.publish(*book, full_name, self.project_functions.as_ref());
        }
    }

    /// The execution policy currently enforced on formula outside-reach routes (`dc-hk7im`).
    pub fn formula_policy(&self) -> crate::FormulaPolicy {
        self.formula_policy.borrow().policy.clone()
    }

    /// Install the execution policy for formula outside-reach routes (`RTD`, `WEBSERVICE`,
    /// `IMAGE`, `IMPORTCSV`, `IMPORTTEXT`, and live external workbook links).
    pub fn set_formula_policy(&mut self, policy: crate::FormulaPolicy) {
        let changed = self.formula_policy.borrow_mut().set_policy(policy);
        if changed {
            self.published = None;
            self.last_failure = None;
        }
    }

    /// Whether a Guarded macro or add-in changed what this workbook calculates. Its formulas then reach outside it only
    /// where they did before, whatever the level, until [`Self::lift_formula_limit`].
    pub fn formulas_limited(&self) -> bool {
        self.formula_policy.borrow().limited()
    }

    /// Hold this workbook's formulas as after such a change, for a file that was saved after one.
    pub fn limit_formulas(&mut self) {
        self.formula_policy.borrow_mut().limit();
    }

    /// The person decided about the workbook as it is now. Whether formulas were held back, which then want calculating.
    pub fn lift_formula_limit(&mut self) -> bool {
        let held = self.formula_policy.borrow_mut().lift_limit();
        if held {
            self.published = None;
            self.last_failure = None;
        }
        held
    }

    /// Snapshot of outside-reach decisions recorded on formula routes since the last drain.
    pub fn formula_audit(&self) -> Vec<crate::FormulaAuditRecord> {
        self.formula_policy.borrow().audit.clone()
    }

    /// The outside-reach targets the current formula policy denied (`ROUTE target`, distinct, at
    /// most eight), for the bar that offers to enable the workbook's content; empty when none
    /// was denied or since the policy last changed.
    pub fn formula_denials(&self) -> Vec<String> {
        self.formula_policy.borrow().denied.clone()
    }

    /// Drain and return outside-reach decisions recorded on formula routes (`dc-hk7im`).
    pub fn drain_formula_audit(&mut self) -> Vec<crate::FormulaAuditRecord> {
        std::mem::take(&mut self.formula_policy.borrow_mut().audit)
    }

    /// Bind IMPORTCSV and IMPORTTEXT to `route`, which reads the file a path names.
    pub fn set_import_route(&mut self, route: std::rc::Rc<dyn calc_func::ImportRoute>) {
        self.import_route = Some(route);
        let functions = self.base_functions.clone();
        self.set_user_functions(functions);
    }

    /// Bind WEBSERVICE and IMAGE to `route`. Each fetch then waits on the async path; the host
    /// delivers [`calc_func::FetchReply::into_value`] through the request's token.
    pub fn set_fetch_route(&mut self, route: std::rc::Rc<dyn calc_func::FetchRoute>) {
        self.fetch_route = Some(route);
        let functions = self.base_functions.clone();
        self.set_user_functions(functions);
    }

    /// Opens the package `source` under `policy`, loads its workbook at the document's first
    /// revision, and builds the engine state of that revision with every result the file cached
    /// for a formula published as a file cache. Nothing is calculated: each formula cell projects
    /// its file cache, or as stale when the file cached none, until a recalculation calculates it.
    pub fn open(
        source: Arc<dyn PackageRead>,
        policy: &OpenPolicy,
        options: HostOptions,
    ) -> Result<HostState, OpenFailure> {
        let (loaded, sheet_ids) = load_workbook(source, policy)?;
        let calc_chain = loaded.calc_chain();
        Self::open_loaded(loaded, sheet_ids, calc_chain, options)
    }

    fn open_loaded(
        loaded: LoadedWorkbook,
        sheet_ids: IdAllocator<SheetId>,
        calc_chain: Vec<CellKey>,
        options: HostOptions,
    ) -> Result<HostState, OpenFailure> {
        let model = crate::facts::initial_model(loaded.model());
        let model = crate::facts::with_model_pivots(&model, &options.numeric);
        let date1904 = matches!(loaded.date_system(), DateSystem::Date1904);
        let model = crate::pivot_filter::with_date_texts(model, &options, date1904);
        let caches = loaded.sheets().iter().flat_map(|sheet| {
            sheet
                .formulas()
                .filter_map(move |(row, column, record)| {
                    let cache = record.cache()?;
                    let at = CellKey::new(sheet.id(), row, column)
                        .expect("calc-doc loads only cells inside the grid");
                    Some((at, cache.clone()))
                })
                .chain(sheet.value_caches().filter_map(|(row, column, cache)| {
                    let at = CellKey::new(sheet.id(), row, column)
                        .expect("a loaded cell is on the grid");
                    crate::project::keeps_saved_value(&model, at).then(|| (at, cache.clone()))
                }))
        });
        let caches: Vec<_> = caches.collect();
        let pictures: std::collections::BTreeMap<_, _> = caches
            .iter()
            .filter_map(|(_, cache)| {
                let picture = cache.value().to_value().image_value()?.clone();
                (!picture.bytes.is_empty())
                    .then(|| (calc_func::wire_url(&picture.source), picture))
            })
            .collect();
        let mut engine =
            EngineState::with_file_caches(&model, caches).map_err(OpenFailure::Caches)?;
        // Excel names the first circular cell of the saved calculation chain (dc-y2o.1).
        engine.set_calc_chain(calc_chain);
        let mut host = Self::from_parts(loaded, model, sheet_ids, engine, options);
        host.picture_cache = std::rc::Rc::new(pictures);
        if !host.picture_cache.is_empty() {
            let functions = host.base_functions.clone();
            host.set_user_functions(functions);
        }
        Ok(host)
    }

    pub(crate) fn from_parts(
        loaded: LoadedWorkbook,
        model: Arc<ModelRoot>,
        sheet_ids: IdAllocator<SheetId>,
        engine: EngineState,
        options: HostOptions,
    ) -> Self {
        let saved = loaded.model().revision();
        let initial_snapshot = model.definitions().data_model().map(Arc::downgrade);
        let sheet_identities = model.sheets().iter().map(|s| (s.key(), s.id())).collect();
        let mut host = HostState {
            command_scope: next_command_scope(),
            skin_view: 0,
            skin_calc: 0,
            sheet_ids,
            sheet_identities,
            loaded,
            model,
            engine: engine.into(),
            builtin_formats: crate::format::builtin_formats(&options),
            options,
            work: None,
            async_records: Default::default(),
            interrupted_async: Default::default(),
            last_calculation_completion: None,
            pinned_calculations: Default::default(),
            calculation_authority: 0,
            current_facts: None,
            admitted_model_snapshots: std::cell::RefCell::new(
                initial_snapshot.into_iter().collect(),
            ),
            cube_cache: Default::default(),
            functions: calc_fml::CallableTable::new(),
            base_functions: calc_fml::CallableTable::new(),
            macros_disabled: false,
            project_functions: None,
            open_books: Default::default(),
            provided: Default::default(),
            provided_generation: None,
            fetch_route: None,
            picture_cache: Default::default(),
            import_route: None,
            formula_policy: std::rc::Rc::new(std::cell::RefCell::new(
                crate::formula_policy::FormulaPolicyState::default(),
            )),
            rtd_inputs: Default::default(),
            rtd_connector: None,
            user_view: None,
            rtd_connected: Default::default(),
            rtd_moves: Default::default(),
            rtd_admissions: std::collections::VecDeque::new(),
            rtd_receipts: Default::default(),
            observation_clock: None,
            pivot_refresh_times: Default::default(),
            references: calc_fml::reference::ReferenceTracker::new(),
            calculation_interest: Vec::new(),
            full_calculate_requested: false,
            transformed_calculation_scope: None,
            replaying: false,
            numbers_as_they_were: false,
            calculation_endings: Default::default(),
            requested_calculation: None,
            workbook_calculation_waits: false,
            observe_requested_calculation: false,
            calculation_source: None,
            calculation_cancelled: false,
            waits_at: None,
            application_mode: Default::default(),
            mode_followed: None,
            resume_requested: false,
            calc_events: Vec::new(),
            last_calculation_admission: None,
            cell_writes: Default::default(),
            called_values: Default::default(),
            unselectable: Default::default(),
            published: None,
            volatile_rests: false,
            last_failure: None,
            inputs_changed_since_open: false,
            issued: Default::default(),
            calculate_requested: false,
            calculation_demanded: false,
            clock: None,
            axis_edits: Vec::new(),
            last_rows_before: None,
            rows_before: None,
            last_rows_cleared: BTreeSet::new(),
            moves: Vec::new(),
            file: None,
            application: Some(crate::facts::excel_application()),
            sheet_view_overrides: Default::default(),
            sheet_protection_saves: std::collections::BTreeMap::new(),
            edit_ranges: std::collections::BTreeMap::new(),
            unlocked_ranges: std::collections::BTreeSet::new(),
            book_protection: None,
            editor: crate::Editor::Person,
            guarded_code: false,
            display_objects: None,
            macro_names_seen: None,
            saved: Some(saved),
            document_properties: None,
            custom_xml_parts: None,
            settings: Default::default(),
            vba_project: None,
            active_x: Default::default(),
        };
        // The package's date system, the options' locale profile, and no clock until one is set:
        // NOW, TODAY and a date read without a year are refused.
        let environment = host.entry_environment();
        host.engine.set_environment(Some(environment));
        // What DNA Calc brings itself is there before anyone adds a function.
        crate::uncertain::register(&mut host.functions);
        host.engine.set_callable_bindings(&host.model, host.functions.bindings());
        host
    }

    pub(crate) fn isolated_at(&self, model: Arc<ModelRoot>) -> Self {
        let engine = EngineState::new(&model);
        let mut host = Self::from_parts(
            self.loaded.clone(),
            model,
            IdAllocator::new(),
            engine,
            self.options.clone(),
        );
        host.editor = self.editor;
        host.guarded_code = self.guarded_code;
        host.axis_edits = self.axis_edits.clone();
        host.moves = self.moves.clone();
        host.rtd_moves = self.rtd_moves.clone();
        host.file = self.file.clone();
        host.application = self.application.clone();
        host.formula_policy = std::rc::Rc::new(std::cell::RefCell::new(
            self.formula_policy.borrow().of_copy(),
        ));
        host.sheet_view_overrides = std::cell::RefCell::new(std::rc::Rc::new(std::cell::RefCell::new(self.overrides().borrow().clone())));
        host.sheet_protection_saves = self.sheet_protection_saves.clone();
        host.edit_ranges = self.edit_ranges.clone();
        host.unlocked_ranges = self.unlocked_ranges.clone();
        host.book_protection = self.book_protection.clone();
        host.display_objects = self.display_objects;
        host.document_properties = self.document_properties.clone();
        host.custom_xml_parts = self.custom_xml_parts.clone();
        host.settings = self.settings.clone();
        host.vba_project = self.vba_project.clone();
        host.active_x = self.active_x.clone();
        host
    }

    /// Independent counters for the skin model/view boundary.
    pub fn skin_stamp(&self) -> calc_session_types::Stamp {
        calc_session_types::Stamp {
            workbook: calc_session_types::WorkbookId(self.command_scope),
            model: self.revision().get().into(),
            view: self.skin_view.into(),
            calc: self.skin_calc.into(),
        }
    }

    /// The cells that the edits after revision `before` wrote, whoever made them: `None` when one of them changed
    /// anything else, or is too long ago to tell. Many cells of one sheet count as the area around them.
    pub fn cells_written_since(&self, before: u64) -> Option<Vec<GridArea>> {
        let mut written = Vec::new();
        let mut known = before;
        for (revision, areas) in self.cell_writes.iter().filter(|(revision, _)| revision.get() > before) {
            known += 1;
            if revision.get() != known {
                return None;
            }
            written.extend_from_slice(areas);
        }
        (known == self.revision().get()).then_some(written)
    }

    /// Keeps what the edit that made the present revision wrote, when it wrote nothing but what cells hold.
    pub(crate) fn note_cell_writes(&mut self, operations: &[calc_doc_model::WorkbookOp]) {
        /// As many edits as a program makes while a person types an entry, and as many areas of each.
        const MOST: usize = 256;
        let mut areas: Vec<GridArea> = Vec::new();
        for operation in operations {
            let Some(area) = written_area(operation) else { return };
            if areas.len() < MOST {
                areas.push(area);
                continue;
            }
            // From here on one area for each sheet.
            if areas.len() == MOST {
                let all = std::mem::take(&mut areas);
                all.into_iter().for_each(|area| join_area(&mut areas, area));
            }
            join_area(&mut areas, area);
        }
        self.cell_writes.push_back((self.model.revision(), areas));
        if self.cell_writes.len() > MOST {
            self.cell_writes.pop_front();
        }
    }

    pub(crate) fn install_skin_revision(&mut self, model: Arc<ModelRoot>) {
        if self.model.view_part() != model.view_part() {
            self.skin_view += 1;
        }
        self.model = model;
    }

    /// The current authored revision.
    pub fn revision(&self) -> AuthoredRevision {
        self.model.revision()
    }

    pub(crate) fn is_saved(&self) -> bool {
        self.saved == Some(self.revision())
    }

    /// The current revision's model (dc-1yp: what a document-fidelity run compares).
    pub fn model(&self) -> &Arc<ModelRoot> {
        &self.model
    }

    /// The workbook as calc-doc loaded it: the loaded revision's model and the records it was
    /// loaded with (each sheet's styles and geometry as the file states them).
    pub fn styles(&self) -> &Arc<calc_doc_model::StyleTable> {
        self.model.definitions().styles()
    }

    /// Resolves a workbook style colour for display, preserving indexed colour identity.
    pub fn style_color(&self, color: &calc_doc_model::StyleColor) -> Option<crate::LookColor> {
        crate::conditional::resolve(self, color)
    }

    /// Resolve indexed colours once for display and colour filtering.
    pub fn indexed_color(&self, index: u32) -> Option<String> {
        const BASIC: [&str; 8] = [
            "#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff",
        ];
        match index {
            0..=7 => Some(BASIC[index as usize].into()),
            8..=63 => self
                .palette_color((index - 7) as u8)
                .or_else(|| Some(calc_func::DEFAULT_PALETTE[(index - 8) as usize].into())),
            64 => Some("#000000".into()),
            65 => Some("#ffffff".into()),
            _ => None,
        }
    }
    /// Resolves a style colour, including a palette lookup for an indexed colour.
    pub fn resolved_style_color(&self, color: &calc_doc_model::StyleColor) -> Option<String> {
        match self.style_color(color)? {
            crate::LookColor::Rgb(rgb) => Some(rgb),
            crate::LookColor::Indexed(index) => self.indexed_color(index),
        }
    }

    /// Borrows the workbook package and model as loaded at open.
    pub fn loaded(&self) -> &LoadedWorkbook {
        &self.loaded
    }

    /// The state of an ActiveX control that changed since the file was opened, as the save writes it to `part`
    /// ([`calc_doc::SheetActiveXControl::data_part`]).
    pub fn active_x_state(&self, part: &str) -> Option<&[u8]> {
        self.active_x.states.get(part).map(Vec::as_slice)
    }

    /// The ActiveX controls that `sheet` holds, as the file has them, and those that a macro made; a deleted one is not among them.
    pub fn active_x_controls(&self, sheet: SheetId) -> Vec<calc_doc::SheetActiveXControl> {
        let mut controls = self.loaded.worksheet_active_x_controls(sheet);
        let stands = |shapes: &[calc_doc_model::Shape], id: u32| shapes.iter().any(|shape| shape.id == id);
        // A file may name a control without an object in its drawing; only one that had an object can lose it.
        let opened = self.loaded.model().definitions().shapes(sheet);
        controls.retain(|control| stands(self.shapes(sheet), control.id) || !stands(opened, control.id));
        for (_, control) in self.active_x.added.iter().filter(|(own, _)| *own == sheet) {
            if let Some(shape) = self.shapes(sheet).iter().find(|shape| shape.id == control.id) {
                controls.push(calc_doc::SheetActiveXControl { name: shape.name.clone(), anchor: Some(shape.anchor), ..control.clone() });
            }
        }
        controls
    }

    /// Whether a macro put the ActiveX control `id` on `sheet` since the file was opened.
    pub fn active_x_is_new(&self, sheet: SheetId, id: u32) -> bool {
        self.active_x.added.iter().any(|(own, control)| *own == sheet && control.id == id)
    }

    /// Where the save puts the ActiveX control `id` of `sheet`, as far as that changed since the file was opened.
    pub fn active_x_place(&self, sheet: SheetId, id: u32) -> Option<&calc_doc::ActiveXPlace> {
        self.active_x.places.get(&(sheet, id))
    }

    /// The rows and columns inserted and deleted since the file was opened, each edit counted once.
    pub fn axis_edits(&self) -> &[calc_doc_model::AxisEdit] {
        &self.axis_edits
    }

    /// The edits that lead from the cells as they were after `before` to those of now: what is undone since goes back.
    pub fn axis_edits_from(&self, before: &[calc_doc_model::AxisEdit]) -> Vec<calc_doc_model::AxisEdit> {
        let same = before.iter().zip(&self.axis_edits).take_while(|(then, now)| then == now).count();
        before[same..].iter().rev().map(crate::history::inverse_axis).chain(self.axis_edits[same..].iter().copied()).collect()
    }

    /// The workbook's VBA project part as it now stands, an opaque blob for CalcVBA to read: the
    /// project as edited since the file was opened ([`crate::HostSession::set_vba_project`]),
    /// or else the package's own ([`LoadedWorkbook::vba_project`]). Nothing is compiled or run.
    pub fn vba_project(
        &self,
        policy: &calc_doc::VbaReadPolicy,
    ) -> Result<Option<calc_doc::VbaProjectPart>, calc_doc::VbaReadError> {
        let Some(edited) = &self.vba_project else {
            return self.loaded.vba_project(policy);
        };
        if edited.len() > policy.max_project_bytes {
            return Err(calc_doc::VbaReadError::Limit("project bytes"));
        }
        let part = self.loaded.vba_project_part()?.unwrap_or("xl/vbaProject.bin").to_owned();
        Ok(Some(calc_doc::VbaProjectPart { part, bytes: edited.to_vec() }))
    }

    /// Whether the workbook has a VBA project: the file's, or one that was made since.
    pub fn has_vba_project(&self) -> bool {
        self.vba_project.is_some() || self.loaded.has_vba_project()
    }

    /// The names of the modules of the workbook (`None`) and its sheets, as the file or a change since has them.
    pub fn vba_document_names(&self) -> Result<Vec<(String, Option<SheetId>)>, calc_doc::VbaReadError> {
        let mut names = self.loaded.vba_document_names()?;
        let book = self.settings.attributes.get("codeName").cloned().flatten();
        for (name, sheet) in book.map(|name| (name, None)).into_iter()
            .chain(self.settings.code_names.iter().map(|(id, name)| (name.clone(), Some(*id))))
        {
            match names.iter_mut().find(|(_, own)| *own == sheet) {
                Some(own) => own.0 = name,
                None => names.push((name, sheet)),
            }
        }
        Ok(names)
    }

    /// The sheet the workbook was saved on.
    pub(crate) fn saved_active_sheet(&self) -> Option<SheetId> {
        self.loaded.active_sheet()
    }

    /// The chart sheet selected in the saved workbook view, when it is visible.
    pub fn saved_active_chart(&self) -> Option<SheetId> {
        let id = self.loaded.active_sheet()?;
        self.model
            .sheet_by_id(id)
            .filter(|sheet| {
                sheet.kind() == SheetKind::Chart && sheet.visibility() == SheetVisibility::Visible
            })
            .map(SheetEntry::id)
    }

    /// The successful open's repair diagnostics, retained for the life of this host.
    pub fn open_report(&self) -> OpenReport<'_> {
        let repairs = self.loaded.repairs();
        let mut repair_counts = std::collections::BTreeMap::new();
        for repair in repairs {
            let kind = match repair {
                calc_doc::LoadRepair::SheetRelationshipMissing { .. } => {
                    "sheet_relationship_missing"
                }
                calc_doc::LoadRepair::FormulaInsideArray { .. } => "formula_inside_array",
                calc_doc::LoadRepair::RejectedFormulaValue { .. } => "rejected_formula_value",
                calc_doc::LoadRepair::DuplicateSheetId { .. } => "duplicate_sheet_id",
            };
            *repair_counts.entry(kind).or_default() += 1;
        }
        OpenReport {
            repairs,
            repair_counts,
        }
    }

    /// The current revision's sheets, in workbook order: each one's ID, which the cell keys of
    /// commands and projections carry, and its name.
    pub fn sheets(&self) -> &[SheetEntry] {
        self.model.sheets()
    }

    /// The formula cells the last published recalculation found on a circular reference, in
    /// cell order (dc-y2o.1, [`calc_engine::EngineState::circular_cells`]): what an application
    /// warns of, as Excel's status bar does. Empty when there is none.
    pub fn circular_cells(&self) -> Vec<CellKey> {
        self.engine.circular_cells()
    }

    /// The cell Excel names as the circular reference (Worksheet.CircularReference, dc-y2o.1,
    /// [`calc_engine::EngineState::circular_reported`]), one of [`HostState::circular_cells`].
    pub fn circular_reported(&self) -> Option<CellKey> {
        self.engine.circular_reported()
    }

    /// The environment a cell entry is read in ([`crate::interpret_entry_in`]) and every
    /// evaluation runs in: the package's date system, the options' locale profile and the clock
    /// set ([`HostState::set_clock`]), none at first.
    pub fn entry_environment(&self) -> CalcEnvironment {
        CalcEnvironment {
            compatibility_version: self.loaded.compatibility_version(),
            excel_version: self.options.excel_version,
            date_system: if self.declared_date1904() {
                FmlDateSystem::System1904
            } else {
                FmlDateSystem::System1900
            },
            profile: self.options.locale,
            now: self.clock,
        }
    }

    /// Answers as `version` of Excel from the next recalculation on. The caller has every formula calculated.
    pub(crate) fn set_excel_version(&mut self, version: calc_func::ExcelVersion) {
        self.options.excel_version = version;
        let environment = Some(self.entry_environment());
        self.engine.set_environment(environment);
    }

    /// What `read` makes of the cells as `region` shows their values.
    pub(crate) fn shown_in<T>(&mut self, region: Option<crate::FormatProfile>, read: impl FnOnce(&Self) -> T) -> T {
        let own = std::mem::replace(&mut self.options.locale, region);
        let made = read(self);
        self.options.locale = own;
        made
    }

    /// Reads and shows numbers and dates in `region` from now on. The caller has every formula calculated.
    pub(crate) fn set_region(&mut self, region: crate::FormatProfile) {
        self.options.locale = Some(region);
        let environment = Some(self.entry_environment());
        self.engine.set_environment(environment);
    }

    /// Sets the clock NOW and TODAY read, as a 1900-system serial date and time. The evaluator
    /// converts it to the workbook's declared date system. The application supplies the clock;
    /// calc-host reads no clock of its own. `None` refuses them again. Every recalculation calculates the formulas that call a
    /// volatile function, so the next one reads the clock set here.
    pub fn set_clock(&mut self, now: Option<f64>) {
        self.clock = now;
        let environment = self.entry_environment();
        self.engine.set_environment(Some(environment));
    }

    /// Whether formulas bound from now on show an observer each node they evaluate
    /// ([`calc_engine::EngineState::set_node_tracing`], dc-dnbcq.1). Off by default; set it before
    /// the first calculation.
    pub fn set_node_tracing(&mut self, on: bool) {
        self.engine.set_node_tracing(on);
    }

    /// Whether a worker should schedule another finite task. A fault waits for an explicit
    /// request or edit; it is never retried in a busy loop.
    pub fn has_pending_calculation(&self) -> bool {
        if self.pinned_calculations.get() != 0 {
            return false;
        }
        if let Some(work) = &self.work {
            return work.revision() != self.model.revision()
                || !work.live_inputs_current(&self.engine)
                || !work.callables_current(&self.engine)
                || !work.is_waiting_external();
        }
        self.calculate_requested
            || !self.calculation_cancelled
                && !self.calculation_waits()
                && self.calc_mode() != CalcMode::Manual
                && self.last_failure.is_none()
                && (self.formulas_need_calculation() || self.resumes())
    }

    /// Whether what the last commit made pending is left for the next commit or Calculate, under Automatic calculation too.
    /// Anything else that asks for a calculation, such as a value a server sends, calculates it all.
    pub(crate) fn calculation_waits(&self) -> bool {
        self.waits_at.is_some_and(|(revision, left)| revision == self.model.revision() && left == self.engine.pending().count())
    }

    /// Whether a Calculate Now waits for the calculation that runs: another one asked for meanwhile is the same.
    pub fn calculate_waits(&self) -> bool {
        self.calculate_requested
    }

    /// Whether anything but the clock has changed since the last calculation.
    pub(crate) fn changed_since_calculation(&self) -> bool {
        self.published != Some(self.model.revision()) || self.engine.needs_recalc_beyond_volatile()
    }

    /// Whether the last edit left volatile formulas as they are, or `edited_nothing` says there was none.
    pub(crate) fn volatile_formulas_rest(&self, edited_nothing: bool) -> bool {
        (self.volatile_rests || edited_nothing) && self.engine.always_calculates(&self.model)
    }

    /// Whether automatic calculation has something to calculate.
    pub(crate) fn formulas_need_calculation(&self) -> bool {
        self.engine.needs_recalc(&self.model)
            && !(self.volatile_rests
                && self.published == Some(self.model.revision())
                && !self.engine.needs_recalc_beyond_volatile())
    }
    /// How much of the calculation in progress is done, in percent of its formulas; `None` while none runs. One that
    /// only waits for an outside answer does not run.
    pub fn calculation_percent(&self) -> Option<u8> {
        let work = self.work.as_ref().filter(|_| self.has_pending_calculation())?;
        let scheduled = work.scheduled().max(1);
        Some((scheduled.saturating_sub(work.remaining()) * 100 / scheduled) as u8)
    }
    /// `Application.CalculationState` (XlCalculationState): 2 (xlPending) while a recalculation
    /// waits or dirty formulas remain (including manual mode, after cancel, or after a failure);
    /// also after any calculation with iteration on while a cycle stands, until a calculation with
    /// iteration off (dc-qyaoq); 0 (xlDone) otherwise (dc-oxh8w.40, dc-y7tqj). A data table that waits under
    /// Automatic Except Tables, and a reader on another sheet after the calculation of one, are pending too (Excel
    /// 16.0.20625, dc-r6wjb).
    pub fn calculation_state(&self) -> i32 {
        let has_dirty = self.work.is_none()
            && self.pinned_calculations.get() == 0
            && (self.engine.needs_recalc_for_state(&self.model) || self.engine.formulas_wait());
        if self.has_pending_calculation() || has_dirty || self.engine.iterated_cycles_pending() {
            2
        } else {
            0
        }
    }
    /// Takes the calculation events since the last call. An owner that seldom asks finds the latest ones.
    pub fn take_calculation_events(&mut self) -> Vec<calc_engine::CalcEvent> {
        std::mem::take(&mut self.calc_events)
    }
    pub(crate) fn scoped_calculation_active(&self) -> bool {
        self.work
            .as_ref()
            .is_some_and(|work| !matches!(work.admission().scope, calc_engine::CalcScope::Workbook))
    }

    /// Borrows the workbook’s host options.
    pub fn options(&self) -> &HostOptions {
        &self.options
    }

    /// How many threads a recalculation of this workbook may evaluate formulas on (dc-2m0; see
    /// [`calc_engine::EngineState::set_threads`]): at least 1, which is the default. A
    /// recalculation that several threads evaluate publishes the values one thread would.
    pub fn set_threads(&mut self, threads: usize) {
        self.engine.set_threads(threads);
    }

    /// Returns the current evaluation thread limit.
    pub fn threads(&self) -> usize {
        self.engine.threads()
    }

    /// See [`calc_engine::EngineState::set_parallel_minimum`].
    pub fn set_parallel_minimum(&mut self, wave: usize, level: usize) {
        self.engine.set_parallel_minimum(wave, level);
    }

    /// The calculation mode [`crate::step`] follows: the host's option, or else the mode the
    /// package's `calcPr` declares (automatic when it declares none). Under
    /// [`CalcMode::Manual`] a step begins a recalculation only after [`crate::calculate`] asks for
    /// one. [`CalcMode::AutomaticExceptTables`] recalculates as [`CalcMode::Automatic`] does,
    /// except that the cells of what-if data tables, and the formulas that read only through
    /// them, wait for a recalculation asked for (L3, dc-m3u).
    ///
    /// A workbook of an application follows the application's mode ([`HostState::own_calc_mode`] is its own).
    pub fn calc_mode(&self) -> CalcMode {
        self.application_mode.borrow().get().unwrap_or_else(|| self.own_calc_mode())
    }

    /// The mode the workbook's file is saved with. Excel 16.0.20625 (dc-6jt0v): the first workbook opened sets the
    /// application's mode, and the others follow it but keep their own in their files until the mode is set.
    pub fn own_calc_mode(&self) -> CalcMode {
        self.options
            .calc_mode
            .unwrap_or_else(|| self.loaded.calc_mode())
    }

    /// Sets the workbook's own mode (`None`: its file's), which is the application's too.
    pub(crate) fn set_calc_mode(&mut self, mode: Option<CalcMode>) {
        self.options.calc_mode = mode;
        let own = self.own_calc_mode();
        let shared = self.application_mode.borrow();
        if shared.get().is_some() {
            shared.set(Some(own));
        }
    }

    /// Whether the workbook left Manual calculation and has formulas that every calculation calculates: cycles, which
    /// Excel never holds as calculated with iteration on (Excel 16.0.20625.20108, engine case manual-iteration, state
    /// 22; dc-t6eye), and volatile ones, as INFO("recalc").
    pub(crate) fn resumes(&self) -> bool {
        (self.resume_requested
            || self.mode_followed == Some(CalcMode::Manual) && self.calc_mode() != CalcMode::Manual)
            && self.engine.always_calculates(&self.model)
    }

    /// Whether a value shown waits for a calculation, one that nothing has asked for included: another sheet's after
    /// the calculation of one, a data table's while tables wait, or one whose function has not answered yet.
    /// [`HostState::calculation_state`] is Excel's narrower answer.
    pub fn values_wait(&self) -> bool {
        self.work.is_some() || self.engine.formulas_wait()
    }

    /// Whether the value the file saved for the formula at `at` waits for a calculation. Excel 16.0.20625 opening
    /// a manual workbook (stale-values-calcid, 24 Dec 2026) takes every value for not calculated when an older
    /// engine, or none it knows, calculated the file, and only the volatile cells' when the same engine or a newer
    /// one did.
    pub fn saved_value_is_stale(&self, at: CellKey) -> bool {
        self.loaded.calc_id().is_none_or(|id| id < CALCULATION_ENGINE)
            || self.loaded.sheet(at.sheet()).is_some_and(|sheet| sheet.calculates_always(at.row(), at.column()))
    }

    /// The workbook's CalculateBeforeSave: the `calcOnSave` its file carries, true when it says
    /// nothing (dc-1nbp.14).
    pub fn calculate_before_save(&self) -> bool {
        self.options
            .calculate_before_save
            .unwrap_or_else(|| self.loaded.calc_on_save())
    }

    /// `Workbook.PrecisionAsDisplayed`: `calcPr/@fullPrecision` false (dc-oxh8w.40).
    pub fn precision_as_displayed(&self) -> bool {
        self.options
            .precision_as_displayed
            .unwrap_or_else(|| !self.loaded.full_precision())
    }

    /// The calculation context every recalculation of this host applies: the date system the
    /// package declares, the workbook's precision and iteration settings, and the numeric mode
    /// the host was opened with
    /// ([`RecalcContext`] says why).
    pub fn recalc_context(&self) -> RecalcContext {
        let iteration = self.model.definitions().iteration();
        RecalcContext {
            date1904: self.declared_date1904(),
            iteration: iteration.enabled(),
            max_iterations: iteration.max_iterations(),
            max_change_bits: iteration.max_change().to_bits(),
            precision_as_displayed: self.precision_as_displayed(),
            numeric: self.options.numeric.clone(),
        }
    }

    /// The smallest area of `sheet` that holds every cell a projection of the sheet can show as
    /// not empty: each cell with an authored input, each cell of an array formula's area, each
    /// cell a published spill fills, and each unloaded cell (a rich value, a data table's cell).
    /// `None` when the sheet holds none of them, or the current revision holds no such sheet.
    ///
    /// A skin bounds its scrolling and its first view of a sheet by it (dc-rif). It reads every
    /// occupied cell of the sheet once, so a skin keeps it per revision rather than per frame.
    pub fn used_area(&self, sheet: SheetId) -> Option<GridArea> {
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        let mut take = |top: u32, left: u32, bottom: u32, right: u32| {
            bounds = Some(match bounds {
                None => (top, left, bottom, right),
                Some((t, l, b, r)) => (t.min(top), l.min(left), b.max(bottom), r.max(right)),
            });
        };
        for page in self.model.pages(sheet)? {
            for (row, column, _) in page.iter() {
                take(row, column, row, column);
            }
        }
        let definitions = self.model.definitions();
        let full = GridArea::full_sheet(sheet);
        // A dynamic array's own area is the one its file had; its spill below says what it fills now.
        for array in definitions.arrays_meeting(full).filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy) {
            let area = array.area();
            take(
                area.first().row(),
                area.first().column(),
                area.last().row(),
                area.last().column(),
            );
        }
        for (at, _) in definitions.unloaded_in(full) {
            take(at.row(), at.column(), at.row(), at.column());
        }
        for spill in self
            .engine
            .standing_spills()
            .filter(|spill| spill.anchor().sheet() == sheet)
        {
            let area = spill.area();
            take(
                area.first().row(),
                area.first().column(),
                area.last().row(),
                area.last().column(),
            );
        }
        for table in definitions
            .pivots()
            .tables()
            .filter(|t| t.area.sheet() == sheet)
        {
            let area = table.area;
            take(
                area.first().row(),
                area.first().column(),
                area.last().row(),
                area.last().column(),
            );
        }
        let (top, left, bottom, right) = bounds?;
        let first = CellKey::new(sheet, top, left).expect("an occupied cell is inside the grid");
        let last = CellKey::new(sheet, bottom, right).expect("an occupied cell is inside the grid");
        Some(GridArea::new(first, last).expect("both corners are on the sheet"))
    }

    /// Excel's used range for the object model (`Worksheet.UsedRange`, [`Self::last_cell`]):
    /// [`Self::used_area`] and what the sheet's formatting reaches ([`crate::facts::FormattedExtent`]).
    /// The views keep [`Self::used_area`].
    pub fn used_extent(&self, sheet: SheetId) -> Option<GridArea> {
        self.extent_used(sheet, true, true)
    }

    /// [`Self::used_extent`], in which the formats of whole columns count only with `whole_columns`, and the heights and
    /// hiding of rows only with `heights`.
    pub(crate) fn extent_used(&self, sheet: SheetId, whole_columns: bool, heights: bool) -> Option<GridArea> {
        let formatted =
            crate::facts::extent_of_formats(&self.model, self.loaded.sheet(sheet), &self.axis_edits, sheet, whole_columns, heights);
        let held = self.used_area(sheet);
        if held.is_none() && formatted == crate::facts::FormattedExtent::default() {
            return None;
        }
        // Only rows reach no column, and only columns no row: the first one stands for it.
        let span = |held: Option<(u32, u32)>, formatted: Option<(u32, u32)>| match (held, formatted) {
            (Some((f, l)), Some((f0, l0))) => (f.min(f0), l.max(l0)),
            (one, other) => one.or(other).unwrap_or((1, 1)),
        };
        let (top, bottom) = span(held.map(|a| (a.first().row(), a.last().row())), formatted.rows);
        let (left, right) = span(held.map(|a| (a.first().column(), a.last().column())), formatted.columns);
        GridArea::new(CellKey::new(sheet, top, left).ok()?, CellKey::new(sheet, bottom, right).ok()?).ok()
    }

    /// The last cell of the object model (`SpecialCells(xlCellTypeLastCell)`): the corner of
    /// [`Self::used_extent`], A1 on an empty sheet, gone back past hidden rows and columns, or on
    /// to the first visible one when all before it are hidden; the whole merged area when it lies
    /// in one (Excel 16.0.20625, 2026-12-17: with C5 in use, rows 4:5 hidden give C3, rows 1:5
    /// hidden C6, columns A:C hidden D5; E8:F9 merged gives E8:F9, with rows 8:9 hidden F7).
    pub fn last_cell(&self, sheet: SheetId) -> Option<GridArea> {
        let corner = match self.used_extent(sheet) {
            Some(used) => used.last(),
            None => CellKey::new(sheet, 1, 1).ok()?,
        };
        let at = self.back_to_visible(corner)?;
        let merged = self.merged_areas(sheet).into_iter().find(|area| area.contains(at));
        Some(merged.unwrap_or_else(|| GridArea::cell(at)))
    }

    /// The cell Ctrl+End goes to: the corner of [`Self::used_area`], as [`Self::last_cell`] past hidden rows and
    /// columns (Excel 16.0.20625; dc-pybuk). `None` on an empty sheet.
    pub fn used_end(&self, sheet: SheetId) -> Option<CellKey> {
        self.back_to_visible(self.used_area(sheet)?.last())
    }

    /// `corner`, back past hidden rows and columns, or on to the first visible one.
    fn back_to_visible(&self, corner: CellKey) -> Option<CellKey> {
        self.to_visible(corner, true)
    }

    /// `corner`, on to the first visible row and column. Where all are hidden it stays.
    pub(crate) fn on_to_visible(&self, corner: CellKey) -> Option<CellKey> {
        self.to_visible(corner, false)
    }

    fn to_visible(&self, corner: CellKey, back: bool) -> Option<CellKey> {
        let sheet = corner.sheet();
        let layout = self.sheet_geometry(sheet)?;
        let visible = |at: u32, last: u32, hidden: &dyn Fn(u32) -> bool| {
            let before = if back { at } else { 0 };
            (1..=before).rev().chain(before.max(at - 1) + 1..=last).find(|index| !hidden(*index)).unwrap_or(at)
        };
        let full = GridArea::full_sheet(sheet).last();
        let row = visible(corner.row(), full.row(), &|row| {
            layout.row_hidden(row) || layout.row(row).is_some_and(|row| row.height == Some(0.0))
        });
        let column = visible(corner.column(), full.column(), &|column| {
            layout.column(column).is_some_and(|span| span.hidden || span.width == Some(0.0))
        });
        CellKey::new(sheet, row, column).ok()
    }

    /// Whether `at` is a formula cell as Excel counts them (`Range.HasFormula`), which is the cell
    /// set a comparison's inventory holds: a cell whose input is a formula, every cell of a legacy
    /// (Ctrl+Shift+Enter) array formula's area, and every cell of a what-if data table's results.
    /// The cells a dynamic array spills into beside its anchor are not formula cells (dc-rif).
    /// The area the published result of the array formula anchored at `anchor` fills: its spill
    /// range, a legacy array's area, or the anchor alone; `None` when no array result is
    /// published there (dc-677: what a comparison compares a dynamic array's anchor by).
    /// The anchor of the spill the engine still publishes over `at`, whose anchor is Calculated or
    /// Stale (an anchor that reads its own spill range stays Stale after entry).
    pub fn spill_owner(&self, at: CellKey) -> Option<CellKey> {
        let owner = self.engine.spill_covering(at)?.anchor();
        let page = crate::project(self, &crate::ProjectionRequest { cells: vec![at] }).ok()?;
        matches!(
            page.cells().first()?.value(),
            crate::ProjectedValue::Calculated { .. } | crate::ProjectedValue::Stale(_)
        )
        .then_some(owner)
    }

    /// A blocked extent is available only while the projected #SPILL! is current.
    pub fn blocked_spill_area(&self, at: CellKey) -> Option<GridArea> {
        let page = crate::project(self, &crate::ProjectionRequest { cells: vec![at] }).ok()?;
        match page.cells().first()?.value() {
            crate::ProjectedValue::Calculated { value, .. }
                if matches!(
                    value.core(),
                    crate::value::CoreValue::Error(crate::value::WorksheetErrorCode::Spill)
                ) =>
            {
                self.engine.blocked_spill_area(at)
            }
            _ => None,
        }
    }

    /// Bounded physical blockers in a current attempted extent; no file-cache inference.
    pub fn spill_blockers(&self, at: CellKey, limit: usize) -> (Vec<GridArea>, bool) {
        let Some(extent) = self.blocked_spill_area(at) else {
            return (Vec::new(), false);
        };
        let mut areas = Vec::new();
        for (cell, _) in self.model.cells(extent).into_iter().flatten() {
            if cell != at {
                areas.push(GridArea::cell(cell));
                if areas.len() > limit {
                    areas.truncate(limit);
                    return (areas, true);
                }
            }
        }
        for (cell, _) in self.model.definitions().unloaded_in(extent) {
            let area = GridArea::cell(cell);
            if cell != at && !areas.contains(&area) {
                areas.push(area);
                if areas.len() > limit {
                    areas.truncate(limit);
                    return (areas, true);
                }
            }
        }
        for spill in self
            .engine
            .spills()
            .filter(|s| s.anchor() != at && s.anchor().sheet() == at.sheet())
        {
            let area = spill.area();
            let top = extent.first().row().max(area.first().row());
            let left = extent.first().column().max(area.first().column());
            let bottom = extent.last().row().min(area.last().row());
            let right = extent.last().column().min(area.last().column());
            if top <= bottom && left <= right {
                let area = GridArea::new(
                    CellKey::new(at.sheet(), top, left).unwrap(),
                    CellKey::new(at.sheet(), bottom, right).unwrap(),
                )
                .unwrap();
                if !areas.contains(&area) {
                    areas.push(area);
                }
            }
            if areas.len() > limit {
                areas.truncate(limit);
                return (areas, true);
            }
        }
        (areas, false)
    }

    /// Returns the area of the spill at this anchor: the published one or, while the formula keeps the values of its
    /// file, the one these fill.
    pub fn spill_area(&self, anchor: CellKey) -> Option<GridArea> {
        let of_file = || {
            let kept = self.engine.cached_array_covering(anchor)?;
            (kept.anchor() == anchor && !kept.is_fixed() && kept.area().cell_count() > 1).then_some(kept)
        };
        self.engine.spill(anchor).or_else(of_file).map(|spill| spill.area())
    }

    /// The cells that `array` fills: those of its definition where it is fixed, and those it fills now where it is dynamic,
    /// for then the definition tells how far it reached in the file.
    pub(crate) fn array_extent(&self, array: &calc_doc_model::ArrayFormula) -> GridArea {
        if array.kind() == calc_doc_model::ArrayKind::Legacy {
            return array.area();
        }
        let anchor = array.anchor();
        let area = self.spill_area(anchor).unwrap_or_else(|| match self.engine.result(anchor) {
            Some(calc_engine::FormulaResult::Calculated { .. }) => GridArea::cell(anchor),
            _ => array.area(),
        });
        // What was entered there since stands in its way.
        let entered = self.model.cells(area).into_iter().flatten().any(|(at, _)| at != anchor);
        if entered { GridArea::cell(anchor) } else { area }
    }

    /// What the formula in the cell `at` reads (dc-gf0, a skin's dependency trace): each placed
    /// reference and each area its last evaluation computed (INDIRECT's, OFFSET's, a spill's),
    /// as areas in the order the engine holds them, each once. Whole rows or columns are the
    /// areas of those rows or columns; a reference over several sheets (`Jan:Mar!A1`) is its area
    /// on its first sheet. `None` when the cell holds no formula, or holds one the engine has not
    /// bound yet (a workbook opened and not calculated).
    pub fn precedents(&self, at: CellKey) -> Option<Vec<GridArea>> {
        let node = self.engine.node(self.engine.node_at(at)?)?;
        let placed = node.prerequisites()?;
        let mut areas: Vec<GridArea> = Vec::new();
        // The cells it fills itself: the calculation asks whether they are empty, the formula does not read them.
        let own = self.spill_area(at);
        for prerequisite in placed.iter().chain(node.dynamic_prerequisites()) {
            let area = match *prerequisite {
                calc_engine::Prerequisite::Name(_) => continue,
                calc_engine::Prerequisite::Cell(cell) => GridArea::cell(cell),
                calc_engine::Prerequisite::Area(area) => area,
                calc_engine::Prerequisite::AxisValue(interval) => interval.area(),
                calc_engine::Prerequisite::SheetSpan(span) => span.target(),
            };
            if !areas.contains(&area) && !own.is_some_and(|own| own.contains(area.first()) && own.contains(area.last()) && !area.contains(at)) {
                areas.push(area);
            }
        }
        Some(areas)
    }

    /// The cells whose formulas read the cell `at` (dc-gf0): those the engine's graph finds, in
    /// cell order. A formula not bound yet is not among them.
    pub fn dependents(&self, at: CellKey) -> Vec<CellKey> {
        self.engine.dependents_at(&self.model, at)
    }

    pub(crate) fn async_interrupted_at(&self, at: CellKey) -> bool {
        self.interrupted_async.get(&at).is_some_and(|&(node, required)| {
            self.engine.node_at(at) == Some(node)
                && self.engine.requirement_at(at).is_some_and(|state| {
                    state.required == required && state.satisfied != required
                })
        })
    }

    /// The existing graph's placed and dynamic input edges, kept apart for inspection.
    /// An unbound formula has no graph evidence yet.
    pub fn dependency_inputs(
        &self,
        at: CellKey,
    ) -> Option<(&[calc_engine::Prerequisite], &[calc_engine::Prerequisite])> {
        let node = self.engine.node(self.engine.node_at(at)?)?;
        Some((node.prerequisites()?, node.dynamic_prerequisites()))
    }

    /// The first cells of the spilled results that reach into `area` from outside.
    pub fn spills_outside(&self, area: GridArea) -> impl Iterator<Item = CellKey> + '_ {
        self.engine.spill_anchors_meeting(area).into_iter().filter(move |at| !area.contains(*at))
    }

    /// Formula anchors in a reference, without expanding its blank coordinates.
    pub fn dependency_anchors(&self, area: GridArea) -> impl Iterator<Item = CellKey> + '_ {
        self.engine.anchors_in(area)
    }

    /// The areas a bound formula names only to ask where they are (`=ROW(D1)`), which are among its
    /// [`Self::dependency_inputs`] though what they hold does not reach its value.
    pub fn place_only_inputs(&self, at: CellKey) -> Vec<GridArea> {
        let Some(instance) = self.engine.node_at(at).and_then(|node| self.engine.instance(node)) else {
            return Vec::new();
        };
        let place = instance.plan().place_only_references();
        let area = |index: usize| instance.areas()[index].ok();
        let read: Vec<_> = (0..instance.areas().len()).filter(|index| !place.contains(index)).filter_map(area).collect();
        place.iter().filter_map(|index| area(*index)).filter(|area| !read.contains(area)).collect()
    }

    /// Whether a bound formula works out references while it calculates, so that its other
    /// values can make it read other cells: it calls INDIRECT or OFFSET, in a name it uses included.
    pub fn chooses_references(&self, at: CellKey) -> bool {
        self.engine.node_at(at).and_then(|node| self.engine.instance(node)).is_some_and(|instance| {
            instance.plan().calls().any(|call| matches!(call.spelling(), "INDIRECT" | "OFFSET"))
        })
    }

    /// Every formula whose result fills a cell of an area: those in it, and those outside it whose
    /// spill or array formula reaches into it. One can be named twice.
    pub fn dependency_producers(&self, area: GridArea) -> impl Iterator<Item = CellKey> + '_ {
        let spills = self.engine.standing_spills().filter(move |spill| spill.area().intersection(area).is_some());
        let arrays = self.model.definitions().arrays_meeting(area).map(|array| array.area().first());
        self.engine.anchors_in(area).chain(spills.map(|spill| spill.anchor())).chain(arrays)
    }

    /// The cells of `area` that show a result without an input of their own: those that a spill, a what-if table
    /// or a PivotTable fills. One can be named twice.
    pub(crate) fn filled_cells(&self, area: GridArea) -> Vec<CellKey> {
        let spills = self.engine.standing_spills().map(|spill| spill.area());
        let tables = self.model.definitions().data_tables().iter().map(|table| table.area());
        let mut cells = Vec::new();
        for part in spills.chain(tables).filter_map(|filled| filled.intersection(area)) {
            for row in part.first().row()..=part.last().row() {
                let columns = part.first().column()..=part.last().column();
                cells.extend(columns.filter_map(|column| CellKey::new(part.sheet(), row, column).ok()));
            }
        }
        cells.extend(self.engine.pivot_results().cells.keys().copied().filter(|at| area.contains(*at)));
        cells
    }

    /// Formula anchors with reverse edges touching an area. Multiple edges can name one reader.
    pub fn dependency_readers(&self, area: GridArea) -> impl Iterator<Item = CellKey> + '_ {
        self.engine.readers_of_area(&self.model, area)
    }

    /// Defined-name dependencies retained by callers that have bound this name's body.
    pub fn dependency_name_children(&self, name: calc_value::NameId) -> Vec<calc_value::NameId> {
        self.engine.name_prerequisites(name)
    }

    /// Bound formula anchors that read the named participant.
    pub fn dependency_name_readers(
        &self,
        name: calc_value::NameId,
    ) -> impl Iterator<Item = CellKey> + '_ {
        self.engine
            .name_dependents(name)
            .into_iter()
            .filter_map(|id| self.engine.node(id).map(calc_engine::FormulaNode::anchor))
    }

    /// The cells of `sheet` that hold an input, in cell order, read from the document without
    /// projecting them (dc-gf0: the tree's outline of a sheet, cheap enough to read again after
    /// every change); empty for a sheet the workbook does not hold. A dynamic array's spilled
    /// cells hold no input and are not among them.
    pub fn input_cells(&self, sheet: SheetId) -> Vec<CellKey> {
        self.model
            .sheet_cells(sheet)
            .into_iter()
            .flatten()
            .map(|(at, _)| at)
            .collect()
    }

    /// Sparse occupied rectangles for navigation, including published spills and unloaded cells.
    /// Formula text occupies its cell even when its calculated result is an empty string.
    pub fn occupied_areas(&self, sheet: SheetId) -> Vec<GridArea> {
        let mut areas: Vec<_> = self
            .input_cells(sheet)
            .into_iter()
            .map(GridArea::cell)
            .collect();
        let definitions = self.model.definitions();
        let full = GridArea::full_sheet(sheet);
        areas.extend(
            definitions
                .pivots()
                .tables()
                .filter(|t| t.area.sheet() == sheet)
                .map(|t| t.area),
        );
        let legacy = definitions.arrays_meeting(full).filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy);
        areas.extend(legacy.map(|array| array.area()));
        areas.extend(
            definitions
                .data_tables()
                .iter()
                .map(|table| table.area())
                .filter(|area| area.sheet() == sheet),
        );
        areas.extend(
            definitions
                .unloaded_in(full)
                .map(|(at, _)| GridArea::cell(at)),
        );
        areas.extend(
            self.engine
                .standing_spills()
                .filter(|spill| spill.anchor().sheet() == sheet)
                .map(|spill| spill.area()),
        );
        areas
    }

    /// The cells of `sheet` that hold a formula as [`HostState::holds_formula`] counts them (a
    /// formula input, a legacy array's cells, a data table's cells), in cell order, read without
    /// projecting them (dc-gf0: the ledger's rows).
    pub fn formula_cells(&self, sheet: SheetId) -> Vec<CellKey> {
        let inputs: Vec<CellKey> = self
            .model
            .sheet_cells(sheet)
            .into_iter()
            .flatten()
            .filter(|(_, input)| matches!(input, calc_doc_model::CellInput::Formula(_)))
            .map(|(at, _)| at)
            .collect();
        let definitions = self.model.definitions();
        let legacy = definitions
            .arrays()
            .filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy)
            .map(|array| array.area());
        let tables = definitions.data_tables().iter().map(|table| table.area());
        let filled: Vec<GridArea> = legacy
            .chain(tables)
            .filter(|area| area.sheet() == sheet)
            .collect();
        if filled.is_empty() {
            return inputs;
        }
        let mut cells: std::collections::BTreeSet<CellKey> = inputs.into_iter().collect();
        for area in filled {
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    if let Ok(at) = CellKey::new(sheet, row, column) {
                        cells.insert(at);
                    }
                }
            }
        }
        cells.into_iter().collect()
    }

    /// Reports whether the cell has an authored formula, including legacy-array and data-table members.
    pub fn holds_formula(&self, at: CellKey) -> bool {
        if matches!(
            self.model.cell(at),
            Some(calc_doc_model::CellInput::Formula(_))
        ) {
            return true;
        }
        let definitions = self.model.definitions();
        definitions
            .array_containing(at)
            .is_some_and(|array| array.kind() == calc_doc_model::ArrayKind::Legacy)
            || definitions.data_table_containing(at).is_some()
    }

    /// The workbook's defined names at the current revision, their formulas as the file form
    /// holds them (a structural edit adjusts their references).
    pub fn defined_names(&self) -> &[calc_doc_model::DefinedName] {
        self.model.definitions().names()
    }

    /// Address, range and name lookup through the existing engine snapshot catalogue.
    pub fn resolve_reference_text(
        &self,
        at: CellKey,
        text: &str,
    ) -> calc_fml::reference::TextReference {
        calc_engine::resolve_reference_text(&self.model, at, text)
    }

    /// The session's existing tracked reference view, shared by native projections and UDFs.
    pub fn reference_view(&self) -> std::rc::Rc<dyn calc_func::ReferenceHandles> {
        self.references.pin()
    }

    /// Current physical row heights, column widths and hidden flags from the authored model,
    /// with the worksheet's imported defaults. Structural edits move these same dimensions;
    /// `None` for a sheet the file did not hold.
    pub fn sheet_geometry(&self, sheet: SheetId) -> Option<calc_doc::SheetGeometry> {
        self.geometry_with(sheet, &self.model.definitions().visible_axis_layouts_for(sheet))
    }

    /// [`Self::sheet_geometry`] without the rows that only a filter hides.
    pub(crate) fn own_sheet_geometry(&self, sheet: SheetId) -> Option<calc_doc::SheetGeometry> {
        self.geometry_with(sheet, &self.model.definitions().axis_layouts().outlined_sheet(sheet))
    }

    fn geometry_with(&self, sheet: SheetId, layouts: &calc_doc_model::AxisLayouts) -> Option<calc_doc::SheetGeometry> {
        self.model.sheet_by_id(sheet)?;
        let loaded = self.loaded.sheet(sheet).map(|s| s.geometry());
        Some(
            loaded
                .unwrap_or(&calc_doc::SheetGeometry::default())
                .authored(sheet, layouts),
        )
    }

    /// The sheet's merged ranges: the authored set once one is authored, else the imported ranges transformed through the current structural axis history.
    pub fn merged_areas(&self, sheet: SheetId) -> Vec<GridArea> {
        crate::facts::merged_areas(&self.model, self.loaded.sheet(sheet), &self.axis_edits, sheet)
    }

    /// The number format code of the cell at `at`: the code of the cell format the file gave the
    /// cell when the workbook was opened (`General` when it gave none), or `None` when the file
    /// names a format the styles part neither declares nor builds in (dc-09v). A cell an edit
    /// sets keeps the format of its place; a cell moved by an inserted or deleted row or column
    /// keeps its own, and an inserted one takes the format of the cell before the inserted band.
    /// A format set by an edit ([`crate::CellEdit::SetFormat`]) takes precedence.
    pub fn number_format(&self, at: CellKey) -> Option<&str> {
        self.style_number_format(self.styles(), self.cell_style(at))
    }

    /// The ID of the number format of the cell at `at`: a built-in one up to 163, a workbook's own above.
    pub fn number_format_id(&self, at: CellKey) -> Option<u32> {
        let format = self.styles().cell_formats.get(self.cell_style(at) as usize)?;
        Some(format.number_format_id.unwrap_or(0))
    }

    /// Whether the text of the cell at `at` was entered with an apostrophe (`Range.PrefixCharacter`).
    pub fn quote_prefix(&self, at: CellKey) -> bool {
        self.style_quote_prefix(self.cell_style(at))
    }

    pub(crate) fn style_quote_prefix(&self, style: u32) -> bool {
        self.styles().cell_formats.get(style as usize).is_some_and(|format| format.quote_prefix)
    }

    /// Whether the cell at `at` shows its TRUE or FALSE as a checkbox.
    pub fn checkbox(&self, at: CellKey) -> bool {
        self.style_checkbox(self.cell_style(at))
    }

    /// Whether the cell format `style` has a checkbox.
    pub fn style_checkbox(&self, style: u32) -> bool {
        self.styles().cell_formats.get(style as usize).is_some_and(|format| format.checkbox)
    }

    /// The code of a number format that no file needs to declare, as the region has it.
    pub(crate) fn builtin_format(&self, id: u32) -> Option<&str> {
        self.builtin_formats.get(&id).map(String::as_str).or_else(|| calc_doc_model::builtin_number_format(id))
    }

    /// The same format resolution for an uncommitted Format Cells preview table.
    pub fn style_number_format<'a>(
        &'a self,
        table: &'a calc_doc_model::StyleTable,
        style: u32,
    ) -> Option<&'a str> {
        table.number_format_code_with(style, |id| {
            self.builtin_formats.get(&id).map(String::as_str)
        })
    }

    /// The cell format (an index into the workbook's cell formats, a cell's `s`) of the cell at
    /// `at`: the one an edit gave it, or else the one the file gave its place
    /// ([`HostState::number_format`]).
    pub fn cell_style(&self, at: CellKey) -> u32 {
        self.cell_style_after(self.styles(), None, at)
    }

    /// The cell format `at` will have after an edit that leaves the workbook the styles `styles` and gives
    /// the cell the format `given`, when it gives it one ([`crate::CellEdit::SetFormat`]).
    pub(crate) fn cell_style_after(
        &self,
        styles: &calc_doc_model::StyleTable,
        given: Option<Option<u32>>,
        at: CellKey,
    ) -> u32 {
        if let Some(format) = given.unwrap_or_else(|| self.model.definitions().cell_format(at)) {
            return format;
        }
        if let Some(format) = styles.runs.get(at) {
            return format;
        }
        crate::facts::imported_style(self.loaded.sheet(at.sheet()), &self.axis_edits, at)
    }

    /// The source of a cell in the workbook as opened, excluding rows and columns inserted later.
    pub fn source_at_open(&self, at: CellKey) -> Option<CellKey> {
        self.loaded.model().sheet_by_id(at.sheet())?;
        let (mut row, mut column) = (at.row(), at.column());
        for edit in self
            .axis_edits
            .iter()
            .rev()
            .filter(|edit| edit.sheet() == at.sheet())
        {
            let position = match edit.axis() {
                calc_doc_model::Axis::Rows => &mut row,
                calc_doc_model::Axis::Columns => &mut column,
            };
            if edit.change() == calc_doc_model::AxisChange::Insert
                && (edit.first()..=edit.last()).contains(position)
            {
                return None;
            }
            *position = calc_doc_model::source_position(*edit, *position)?;
        }
        CellKey::new(at.sheet(), row, column).ok()
    }

    /// A literal plain number stored as text, with the worksheet's ignored-error ranges applied.
    pub fn number_as_text_warning(&self, cell: &crate::ProjectedCell) -> bool {
        let Some(calc_doc_model::CellInput::Text(text)) = cell.input() else {
            return false;
        };
        let text = text.text().to_string_lossy();
        let text = text.trim();
        if !crate::entry::is_plain_number(text) || !text.parse::<f64>().is_ok_and(f64::is_finite) {
            return false;
        }
        let at = cell.at();
        !self.loaded.sheet(at.sheet()).is_some_and(|sheet| {
            sheet.ignored_number_text().iter().any(|&area| {
                self.axis_edits
                    .iter()
                    .try_fold(area, |area, edit| calc_doc_model::moved_area(*edit, area))
                    .is_some_and(|area| area.contains(at))
            })
        })
    }

    /// The effective workbook alignment, through the same resolver CELL("prefix") uses.
    /// Absent horizontal/vertical values mean General/Bottom; the stored record also carries
    /// wrapping, rotation and indentation for consumers of that same alignment.
    pub fn cell_alignment(&self, at: CellKey) -> Option<&calc_doc_model::Alignment> {
        crate::facts::alignment(self.styles(), self.cell_style(at))
    }

    /// The RGB (`#rrggbb`) of entry `index` (1 to 56) of the workbook's color palette when the file
    /// redefines it (`<indexedColors>`, whose entry `index + 7` it is); `None` when it does not,
    /// and the default palette applies (dc-09v).
    pub fn palette_color(&self, index: u8) -> Option<String> {
        let entry = self.styles().colors.indexed.get(usize::from(index) + 7)?;
        let argb = entry.rgb.as_deref()?;
        let rgb = argb.get(argb.len().checked_sub(6)?..)?;
        rgb.chars()
            .all(|c| c.is_ascii_hexdigit())
            .then(|| format!("#{}", rgb.to_ascii_lowercase()))
    }

    /// Counts the workbook's dates from 1904 or from 1900. No formula is calculated for it.
    pub(crate) fn set_date1904(&mut self, on: bool) {
        std::sync::Arc::make_mut(&mut self.settings).attributes.insert("date1904", on.then(|| "1".to_owned()));
        let environment = self.entry_environment();
        self.engine.set_environment_from_now_on(environment);
    }

    /// Whether the workbook counts its dates from 1904 (`workbookPr`'s `date1904`): as set since opening, else as the
    /// file says. Every recalculation applies it
    /// ([`HostState::recalc_context`]). calc-doc reads `calcPr`'s iteration settings, which the
    /// host applies, and not its precision as displayed.
    pub fn declared_date1904(&self) -> bool {
        match self.settings.attributes.get("date1904") {
            Some(set) => set.is_some(),
            None => self.loaded.date_system() == DateSystem::Date1904,
        }
    }
}

impl HostState {
    /// Review content follows physical axis edits, without inheriting notes on inserted cells.
    /// The current first window's imported origins. Authored freeze commands use leading bands.
    pub fn sheet_view(&self, sheet: SheetId) -> Option<calc_doc::SheetView> {
        self.sheet_view_with(sheet, &self.overrides())
    }

    /// The view of `sheet` as the window holding `overrides` shows it.
    pub(crate) fn sheet_view_with(
        &self,
        sheet: SheetId,
        overrides: &crate::runtime::window_table::ViewCell,
    ) -> Option<calc_doc::SheetView> {
        self.model.sheet_by_id(sheet)?;
        let mut view = self
            .loaded
            .sheet(sheet)
            .map(|s| s.view())
            .unwrap_or_default();
        for edit in self.axis_edits.iter().filter(|e| e.sheet() == sheet) {
            let move_at = |(row, col): (u32, u32)| {
                let old = if edit.axis() == calc_doc_model::Axis::Rows {
                    row
                } else {
                    col
                };
                let next = calc_doc_model::moved_position(*edit, old).unwrap_or_else(|| {
                    if edit.change() == calc_doc_model::AxisChange::Delete {
                        edit.first().min(edit.axis().size())
                    } else {
                        edit.axis().size()
                    }
                });
                if edit.axis() == calc_doc_model::Axis::Rows {
                    (next, col)
                } else {
                    (row, next)
                }
            };
            view.top_left = view.top_left.map(move_at);
            view.pane_top_left = view.pane_top_left.map(move_at);
            view.active_cell = view.active_cell.map(move_at);
        }
        if self.model.definitions().pane_layout(sheet)
            != self.loaded.model().definitions().pane_layout(sheet)
        {
            view = view.with_pane_layout(self.model.definitions().pane_layout(sheet));
        }
        if let Some(o) = overrides.borrow().get(&sheet) {
            o.apply_zoom(&mut view);
            if let Some(top_left) = o.top_left {
                view.top_left = Some(top_left);
            }
            if view.frozen.is_some() && let Some(origin) = o.pane_top_left {
                view.pane_top_left = Some(origin);
            }
            if let Some(v) = o.show_grid_lines {
                view.show_grid_lines = Some(v);
            }
            if let Some(v) = o.show_row_col_headers {
                view.show_row_col_headers = Some(v);
            }
            if let Some(v) = o.show_formulas {
                view.show_formulas = Some(v);
            }
            if let Some(v) = o.show_zeros {
                view.show_zeros = Some(v);
            }
            if let Some(v) = o.right_to_left {
                view.right_to_left = Some(v);
            }
            if let Some(v) = o.show_outline_symbols {
                view.show_outline_symbols = Some(v);
            }
            if let Some(v) = o.grid_color {
                view.grid_color = Some(v);
            }
        }
        Some(view)
    }

    /// Adopt the view cell of the window record this workbook's first window holds. Views set before the
    /// runtime had one seed it.
    pub(crate) fn share_view_overrides(&self, shared: crate::runtime::window_table::ViewCell) {
        let mine = self.overrides();
        if !std::rc::Rc::ptr_eq(&mine, &shared) {
            if shared.borrow().is_empty() {
                *shared.borrow_mut() = mine.borrow().clone();
            }
            *self.sheet_view_overrides.borrow_mut() = shared;
        }
    }

    /// The view cell this workbook's first window holds (scroll, zoom and display settings per sheet).
    pub(crate) fn overrides(&self) -> crate::runtime::window_table::ViewCell {
        self.sheet_view_overrides.borrow().clone()
    }

    /// Show the sheet `added` as this workbook's first window shows `source`: view mode, zooms, scroll position and
    /// display settings.
    pub(crate) fn copy_sheet_view(&mut self, source: SheetId, added: SheetId) {
        let view = self.sheet_view(source);
        self.set_copied_view(view, added);
    }

    /// The same for a sheet of the workbook `from`.
    pub(crate) fn take_sheet_view(&mut self, from: &Self, source: SheetId, added: SheetId) {
        self.set_copied_view(from.sheet_view(source), added);
    }

    pub(crate) fn set_copied_view(&mut self, view: Option<crate::SheetView>, added: SheetId) {
        let Some(view) = view else {
            return;
        };
        let mut zooms = view.zooms;
        if zooms.get(view.active_mode()).is_none()
            && let Some(zoom) = view.zoom
        {
            zooms.set(view.active_mode(), zoom);
        }
        let shown = SheetViewOverride {
            zooms,
            top_left: view.top_left,
            pane_top_left: view.pane_top_left,
            show_grid_lines: view.show_grid_lines,
            show_row_col_headers: view.show_row_col_headers,
            show_formulas: view.show_formulas,
            show_zeros: view.show_zeros,
            right_to_left: view.right_to_left,
            show_outline_symbols: view.show_outline_symbols,
            grid_color: view.grid_color,
            mode: view.mode,
        };
        if shown != SheetViewOverride::default() {
            self.overrides().borrow_mut().insert(added, shown);
            self.skin_view += 1;
        }
    }

    pub(crate) fn set_sheet_zoom(&mut self, sheet: SheetId, zoom: u16) {
        let view = self.sheet_view(sheet).unwrap_or_default();
        if view.display_zoom() != zoom {
            self.skin_view += 1;
        }
        self.overrides().borrow_mut().entry(sheet).or_default().zooms.set(view.active_mode(), zoom);
    }

    pub(crate) fn set_sheet_grid_lines(&mut self, sheet: SheetId, show: bool) {
        if self.sheet_view(sheet).and_then(|view| view.show_grid_lines) != Some(show) {
            self.skin_view += 1;
        }
        self.overrides()
            .borrow_mut()
            .entry(sheet)
            .or_default()
            .show_grid_lines = Some(show);
    }

    /// What the workbook shows of its drawing objects: the setting made since opening, else the file's.
    pub fn display_objects(&self) -> calc_doc::DisplayObjects {
        self.display_objects.unwrap_or_else(|| self.loaded.display_objects())
    }

    /// The document properties: those set since opening, else the file's.
    pub fn document_properties(&self) -> Result<calc_doc::DocumentProperties, calc_doc::PropertiesError> {
        self.document_properties.as_deref().map_or_else(|| self.loaded.document_properties(), |set| Ok(set.clone()))
    }

    /// The custom XML items: those set since opening, else the file's.
    pub fn custom_xml_parts(&self) -> Result<Vec<calc_doc::CustomXmlPart>, calc_doc::PartReadError> {
        self.custom_xml_parts.as_deref().map_or_else(|| self.loaded.custom_xml_parts(), |set| Ok(set.clone()))
    }

    /// The connections and query tables: those set since opening, else the file's.
    pub fn queries(&self) -> Result<calc_doc::Queries, calc_doc::PartReadError> {
        self.settings.queries.as_ref().map_or_else(|| self.loaded.queries(), |set| Ok(set.clone()))
    }

    /// The custom views: those set since opening, else the file's.
    pub fn custom_views(&self) -> Result<Vec<calc_doc::CustomView>, calc_doc::PartReadError> {
        self.settings.custom_views.as_ref().map_or_else(|| self.loaded.custom_views(), |set| Ok(set.clone()))
    }

    /// An attribute of the workbook's `workbookPr`: as set since opening, else the file's.
    pub fn workbook_setting(&self, name: &str) -> Option<String> {
        self.settings.attributes.get(name).cloned().unwrap_or_else(|| self.loaded.workbook_attribute("workbookPr", name))
    }

    /// The custom properties of a sheet: those set since opening, else the file's.
    pub fn sheet_custom_properties(&self, sheet: SheetId) -> Result<Vec<(String, String)>, calc_doc::PartReadError> {
        self.settings.sheets.get(&sheet).map_or_else(|| self.loaded.sheet_custom_properties(sheet), |set| Ok(set.clone()))
    }

    /// [`Self::document_properties`] for a worksheet function, which has no session to read them from.
    pub(crate) fn document_properties_later(&self) -> LaterProperties {
        self.document_properties.clone()
            .map_or_else(|| LaterProperties::File(self.loaded.document_properties_later()), LaterProperties::Set)
    }

    pub(crate) fn set_display_objects(&mut self, display: calc_doc::DisplayObjects) {
        if self.display_objects() != display {
            self.skin_view += 1;
        }
        self.display_objects = Some(display);
    }

    pub(crate) fn set_sheet_view_mode(&mut self, sheet: SheetId, mode: calc_doc::SheetViewMode) {
        let current = self
            .sheet_view(sheet)
            .and_then(|view| view.mode)
            .unwrap_or(calc_doc::SheetViewMode::Normal);
        if current != mode {
            self.skin_view += 1;
        }
        self.overrides().borrow_mut().entry(sheet).or_default().mode = Some(mode);
    }

    pub(crate) fn set_sheet_headings(&mut self, sheet: SheetId, show: bool) {
        if self.sheet_view(sheet).and_then(|view| view.show_row_col_headers) != Some(show) {
            self.skin_view += 1;
        }
        self.overrides()
            .borrow_mut()
            .entry(sheet)
            .or_default()
            .show_row_col_headers = Some(show);
    }

    pub(crate) fn set_sheet_outline_symbols(&mut self, sheet: SheetId, show: bool) {
        if self.sheet_view(sheet).and_then(|view| view.show_outline_symbols) != Some(show) {
            self.skin_view += 1;
        }
        self.overrides()
            .borrow_mut()
            .entry(sheet)
            .or_default()
            .show_outline_symbols = Some(show);
    }

    pub(crate) fn set_sheet_formulas(&mut self, sheet: SheetId, show: bool) {
        if self.sheet_view(sheet).and_then(|view| view.show_formulas) != Some(show) {
            self.skin_view += 1;
        }
        self.overrides()
            .borrow_mut()
            .entry(sheet)
            .or_default()
            .show_formulas = Some(show);
    }

    /// Returns current review notes and hyperlinks with the loaded review metadata.
    pub fn sheet_review(&self, sheet: SheetId) -> calc_doc::SheetReview {
        let mut review = self
            .loaded
            .sheet(sheet)
            .map(|s| s.review().clone())
            .unwrap_or_default();
        review.notes = self.model.definitions().review_notes(sheet).to_vec();
        review.links = self.model.definitions().review_links(sheet).to_vec();
        review
    }
}

impl Drop for HostState {
    fn drop(&mut self) {
        self.references.close();
    }
}

/// The cells whose content `operation` sets, when it does nothing else.
pub(crate) fn written_area(operation: &calc_doc_model::WorkbookOp) -> Option<GridArea> {
    use calc_doc_model::WorkbookOp as Op;
    match operation {
        Op::SetCell { at, .. } => Some(GridArea::cell(*at)),
        Op::Clear { area } => Some(*area),
        Op::SetArray { array, .. } => Some(array.area()),
        Op::SetDataTable(table) => Some(table.area()),
        _ => None,
    }
}

/// Widens the area that `areas` has on the sheet of `area`, or adds the first.
fn join_area(areas: &mut Vec<GridArea>, area: GridArea) {
    let Some(held) = areas.iter_mut().find(|held| held.sheet() == area.sheet()) else {
        areas.push(area);
        return;
    };
    let corner = |row, column| CellKey::new(area.sheet(), row, column).expect("between cells of the sheet");
    let first = corner(held.first().row().min(area.first().row()), held.first().column().min(area.first().column()));
    let last = corner(held.last().row().max(area.last().row()), held.last().column().max(area.last().column()));
    *held = GridArea::new(first, last).expect("one sheet");
}
