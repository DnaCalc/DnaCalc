//! One open workbook as DNA Calc holds it: the calc-host session every skin drives, the document's
//! name, whether it changed since it was opened or saved, and the deltas its subscriptions
//! received, waiting for the skins to take them.
//!
//! Nothing here reaches the engine or the document except through [`HostSession`]: opening is
//! [`HostSession::open`], every change is a [`SkinIntent`], every value read is a projection
//! ([`calc_host::project`]) or a subscription's [`HostDelta`], and saving is
//! [`HostSession::save`]. A subscription's sink only queues its deltas ([`Workbook::take_deltas`]),
//! so a skin applies them after the intent returns, never while the session is still working.
//!
//! The application's document lifecycle is ported from DnaTreeCalc (commit bf6dfd7)
//! `src/dnacalc-app/src/document.rs` (`DocumentController`: the document's name, open from bytes,
//! save to bytes, the dirty mark and the status line) onto calc-host; the legacy dispatcher, the
//! in-memory demo workbook and the desktop file bridge are left behind.

use crate::cells;
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    CalcMode, FormatProfile, HostDelta, HostOptions, HostProgress, HostSession, HostState,
    IntentError, IntentReceipt, Interest, MemorySource, OpenPolicy, PackageRead, ProjectedCell,
    ProjectionRequest, SavePolicy, SaveReceipt, SkinIntent, SubscriptionId,
};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Native embeddings' fallback locale. Browser workbooks use the browser's regional profile.
pub const LOCALE: &str = "en-US";

/// The name a new workbook gets until it is saved under another.
pub const NEW_WORKBOOK_NAME: &str = "Book1.xlsx";

/// Every workbook uses the same regional context for entry, formulas and displayed values.
/// An unsupported browser locale retains the en-US fallback; native callers keep that default.
pub fn host_options() -> HostOptions {
    #[cfg(target_arch = "wasm32")]
    let locale = browser_profile().or_else(|| FormatProfile::for_culture(LOCALE));
    #[cfg(not(target_arch = "wasm32"))]
    let locale = FormatProfile::for_culture(LOCALE);
    HostOptions {
        locale,
        ..HostOptions::default()
    }
}

#[cfg(target_arch = "wasm32")]
fn browser_profile() -> Option<FormatProfile> {
    use wasm_bindgen::{JsCast, JsValue};
    let get =
        |value: &JsValue, key: &str| js_sys::Reflect::get(value, &JsValue::from_str(key)).ok();
    let location = get(&js_sys::global(), "location")?;
    let url = web_sys::Url::new(&get(&location, "href")?.as_string()?).ok()?;
    let settings = url.search_params();
    let navigator = get(&js_sys::global(), "navigator")?;
    let language = settings
        .get("locale")
        .or_else(|| get(&navigator, "language")?.as_string())?;
    let profile = FormatProfile::for_culture(&language)?;
    let intl = get(&js_sys::global(), "Intl")?;
    let constructor = get(&intl, "NumberFormat")?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    let formatter = js_sys::Reflect::construct(
        &constructor,
        &js_sys::Array::of1(&JsValue::from_str(&language)),
    )
    .ok()?;
    let parts = get(&formatter, "formatToParts")?
        .dyn_into::<js_sys::Function>()
        .ok()?
        .call1(&formatter, &JsValue::from_f64(12345.6))
        .ok()?;
    let mut decimal = None;
    let mut group = None;
    for part in js_sys::Array::from(&parts).iter() {
        match get(&part, "type")?.as_string()?.as_str() {
            "decimal" => decimal = get(&part, "value")?.as_string(),
            "group" => group = get(&part, "value")?.as_string(),
            _ => {}
        }
    }
    let decimal = decimal?;
    let mut group = group?;
    // Excel's measured en-ZA number-format codes use ordinary-space grouping.
    if profile.id == calc_func::locale::LocaleId::EnZa && group.chars().all(char::is_whitespace) {
        group = " ".into();
    }
    let decimal = settings.get("decimal-separator").unwrap_or(decimal);
    let group = settings.get("thousands-separator").unwrap_or(group);
    profile.with_separators(&decimal, &group)
}

// A stable clock snapshot belongs to opening or Calculate Now. Sampling during
// filtering, selection, saves or continuations would invalidate values they are reading or
// preserving. Scoped, rebuild, automatic edit and VBA passes keep the last sampled clock.
fn sample_browser_clock(session: &mut HostSession) {
    #[cfg(target_arch = "wasm32")]
    session.set_clock(dna_formula_ui::web::serial_clock());
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(source) = NATIVE_CLOCK.with(|c| c.get()) {
        // A native embedding that hosts the page (the desktop) supplies the wall clock a browser
        // would; one that supplies none keeps the clock it set itself.
        session.set_clock(source());
    }
}

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static NATIVE_CLOCK: std::cell::Cell<Option<fn() -> Option<f64>>> = const { std::cell::Cell::new(None) };
}

/// A native embedding's wall clock (a 1900-system Excel serial), sampled where the browser worker
/// samples `Date`: when a workbook opens and on Calculate Now. The thread that runs the worker sets it.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_native_clock(source: fn() -> Option<f64>) {
    NATIVE_CLOCK.with(|c| c.set(Some(source)));
}

/// The linear memory reserved before a workbook is opened in the browser, per byte of its
/// package, and at most (dc-26q). The allocator a wasm module brings (dlmalloc) grows linear memory
/// in small steps as the open allocates, and Chrome's memory growth is slow enough that, before
/// this reservation, it took about half of the default tariff cap workbook's open (4.2 of 8.4
/// seconds in a CPU profile). One allocation of the expected size, freed at once, grows the
/// memory in one step and leaves it to the allocator. That workbook (5.3 MB) used 276 MB.
pub const OPEN_RESERVE_PER_BYTE: usize = 64;
pub const OPEN_RESERVE_MAX: usize = 1 << 30;

/// Grows the browser's linear memory for opening a package of `bytes` bytes
/// ([`OPEN_RESERVE_PER_BYTE`]); nothing when the memory cannot grow that far, and nothing off the
/// browser, whose allocator gets memory from the system.
pub fn reserve_for_open(bytes: usize) {
    #[cfg(target_arch = "wasm32")]
    {
        let want = bytes
            .saturating_mul(OPEN_RESERVE_PER_BYTE)
            .min(OPEN_RESERVE_MAX);
        let mut reserve: Vec<u8> = Vec::new();
        let _ = reserve.try_reserve_exact(want);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = bytes;
    }
}

/// A template creates an unpathed workbook from its file stem, even when the supplied name
/// contains a desktop path. The server owns the session counter for that stem.
pub(crate) fn template_basename(name: &str) -> &str {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    if stem.is_empty() { "Book" } else { stem }
}

/// Why a workbook did not open.
#[derive(Debug)]
pub enum OpenRefused {
    Package(calc_host::OpenFailure),
}
impl std::fmt::Display for OpenRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Package(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for OpenRefused {}

/// Where the opened file came from, which decides whether its VBA project may be enabled.
pub use calc_host_vba::FileOrigin;

/// Whether the workbook's own VBA project runs (dc-0f1k.22). Opening never runs it: a macro
/// workbook opens [`Macros::Disabled`] or [`Macros::Blocked`], and only
/// [`Workbook::enable_macros`] (the person's action) compiles it and raises `Workbook_Open`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Macros {
    /// The workbook has no VBA project.
    None,
    /// Held and saved back, not compiled, not run; the origin is kept for the grant.
    Disabled(FileOrigin),
    /// Held, not run, and not to be enabled.
    Blocked(calc_host_vba::MacroBlock),
    /// The person enabled macros; the project compiled and its events run.
    Enabled,
}

/// Who enables the project of a held workbook (dc-15dk).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnableMode {
    /// The person clicked Enable macros: refused for a marked or network file.
    Person(dna_calc_model::VbaPolicy),
    /// The person clicked Unblock and enable behind the warning: any file.
    Unblock(dna_calc_model::VbaPolicy),
    /// The macro security level Unguarded, or `--trust-macros` or `DNACALC_TRUST_ALL_MACROS=1`
    /// (`by` says which): any file, with an information notice for a marked or network one.
    Trusted {
        by: &'static str,
        policy: dna_calc_model::VbaPolicy,
    },
}

/// Why [`Workbook::enable_macros`] did not run the project.
#[derive(Debug)]
pub enum EnableRefused {
    NoProject,
    Blocked(calc_host_vba::MacroBlock),
    /// The project did not read or compile; it stays held and saved back.
    Project(calc_host_vba::FileProjectError),
}
impl std::fmt::Display for EnableRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoProject => f.write_str("This workbook has no VBA project"),
            Self::Blocked(block) => block.fmt(f),
            Self::Project(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for EnableRefused {}

pub use dna_calc_model::projection::SheetTab;

/// An open workbook.
pub struct Workbook {
    session: Rc<RefCell<HostSession>>,
    name: String,
    changed: bool,
    unsaved: bool,
    output_format: calc_host::SpreadsheetFormat,
    inbox: Rc<RefCell<Vec<HostDelta>>>,
    /// The workbook's redefined palette entries 1 to 56, read once at open; `None` when it
    /// redefines none.
    palette: Option<Vec<Option<String>>>,
    /// How long opening recalculated the workbook, in milliseconds of the browser's clock;
    /// `None` for manual mode or when the admitted calculation is still pending.
    calculated_on_open: Option<f64>,
    /// The functions of the workbook's own VBA project, when it runs: a host's add-in functions
    /// are published beside them, never instead of them.
    project_functions: Option<calc_host::CallableTable>,
    /// The installed VBA project's event owner, which holds the files its macros wrote.
    macro_events: Option<std::rc::Rc<calc_host_vba::WorkbookEvents>>,
    /// Optional page/host file-store loader for `Workbooks.Open` from macros (dc-oxh8w.75).
    macro_file_loader: Option<Rc<dyn Fn(&str) -> Result<Vec<u8>, String>>>,
    /// The runtime and identity the server's page holds this workbook under; its macros join them (dc-uhw52).
    /// `None` until a server adopts the workbook: its project then lives in a runtime of its own.
    placement: Option<calc_host_vba::Placement>,
    /// Whether that project runs ([`Macros`]).
    macros: Macros,
    /// The permission the file's project was enabled under, kept to compile it again for the
    /// debugger and back ([`Workbook::begin_debugging`]).
    grant: Option<calc_host_vba::ProjectGrant>,
    /// Whether the enabled project is loaded for the VBA debugger (dc-21icn).
    debugging: bool,
    /// An information notice about macros that ran for a marked or network file (dc-15dk).
    macro_note: Option<String>,
    /// Cached static analysis of the project saved in this workbook.
    portability: OnceCell<Option<crate::wire::PortabilityBadge>>,
    /// The host's add-in functions, kept so that enabling macros publishes the project's functions
    /// beside them.
    addin_functions: Option<calc_host::CallableTable>,
    /// Each sheet's conditional formats, prepared for the values as they stand; emptied when an
    /// intent commits an edit or recalculates (dc-6yw).
    display_metrics:
        RefCell<std::collections::BTreeMap<SheetId, Rc<dna_calc_model::geometry::GridMetrics>>>,
    conditional: RefCell<std::collections::BTreeMap<SheetId, Rc<calc_host::ConditionalFormats>>>,
}

impl std::fmt::Debug for Workbook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workbook")
            .field("name", &self.name)
            .field("changed", &self.changed)
            .field("session", &self.session.borrow())
            .finish()
    }
}

impl Workbook {
    /// A new workbook: calc-host's blank package, one empty sheet.
    pub fn new_blank() -> Workbook {
        Workbook::open(NEW_WORKBOOK_NAME, calc_host::blank_package())
            .expect("the blank package opens")
    }

    /// Opens a package's bytes. Unless the package declares manual calculation, the workbook is
    /// then recalculated, so every formula shows what the engine calculates for it (or its
    /// refusal) rather than the value the file stored.
    pub fn open(name: &str, bytes: Vec<u8>) -> Result<Workbook, OpenRefused> {
        Self::open_with_budget(name, bytes, calc_host::WorkBudget::UNLIMITED)
    }

    pub fn open_with_budget(
        name: &str,
        bytes: Vec<u8>,
        budget: calc_host::WorkBudget,
    ) -> Result<Workbook, OpenRefused> {
        Self::open_with_project_policy(name, bytes, budget, FileOrigin::Unknown)
    }

    pub fn open_with_project_policy(
        name: &str,
        bytes: Vec<u8>,
        budget: calc_host::WorkBudget,
        origin: FileOrigin,
    ) -> Result<Workbook, OpenRefused> {
        Self::open_with_template_mode(name, bytes, budget, origin, false)
    }

    pub fn open_with_template_mode(
        name: &str,
        bytes: Vec<u8>,
        budget: calc_host::WorkBudget,
        origin: FileOrigin,
        edit_template: bool,
    ) -> Result<Workbook, OpenRefused> {
        Self::open_with_template_counter(name, bytes, budget, origin, edit_template, 1)
    }

    pub(crate) fn open_with_template_counter(
        name: &str,
        bytes: Vec<u8>,
        budget: calc_host::WorkBudget,
        origin: FileOrigin,
        edit_template: bool,
        template_counter: u64,
    ) -> Result<Workbook, OpenRefused> {
        Self::open_with_observer(
            name,
            bytes,
            budget,
            origin,
            edit_template,
            template_counter,
            None,
            None,
        )
    }

    pub(crate) fn open_with_observer(
        name: &str,
        bytes: Vec<u8>,
        budget: calc_host::WorkBudget,
        origin: FileOrigin,
        edit_template: bool,
        template_counter: u64,
        observer: Option<Rc<dyn calc_host::WorkbookEventObserver>>,
        location: Option<String>,
    ) -> Result<Workbook, OpenRefused> {
        let memory = MemorySource::new(bytes);
        let source: Arc<dyn PackageRead> = Arc::new(memory.clone().named(name));
        let mut session = HostSession::open(source, &OpenPolicy::default(), host_options())
            .map_err(OpenRefused::Package)?;
        let input_format = session.host().loaded().spreadsheet_format();
        let unsaved = input_format.is_template() && !edit_template;
        let output_format = if unsaved {
            if input_format.macro_enabled() {
                calc_host::SpreadsheetFormat::Xlsm
            } else {
                calc_host::SpreadsheetFormat::Xlsx
            }
        } else {
            input_format
        };
        let name = if unsaved {
            format!(
                "{}{template_counter}.{}",
                template_basename(name),
                output_format.extension()
            )
        } else {
            name.to_owned()
        };
        if unsaved {
            session = HostSession::open(
                Arc::new(memory.named(name.as_str())),
                &OpenPolicy::default(),
                host_options(),
            )
            .map_err(OpenRefused::Package)?;
        }
        if !unsaved && let Some(location) = location {
            session.set_file_location(location);
        } else {
            // Unsaved workbooks (new blank or template instances) and browser opens without a
            // local directory carry a file name with no folder so CELL("filename") returns ""
            // as Excel does (dc-xy16l, ww27).
            session.set_file_location(name.clone());
        }
        session.set_workbook_event_observer(observer);
        sample_browser_clock(&mut session);
        session.set_calculation_budget(budget);
        // Opening never compiles or runs the file's project (dc-0f1k.22): it is held and saved
        // back until the person enables macros, and a blocked file cannot be enabled.
        let macros = if session.host().loaded().has_vba_project() {
            match origin.block() {
                Some(block) => Macros::Blocked(block),
                None => Macros::Disabled(origin),
            }
        } else {
            Macros::None
        };
        let mut workbook = Self::for_session(Rc::new(RefCell::new(session)), name, output_format, unsaved, macros);
        if workbook.session.borrow().calc_mode() != CalcMode::Manual {
            let started = crate::services::now_ms();
            workbook.session.borrow_mut().dispatch(SkinIntent::Recalculate);
            if !workbook.session.borrow().has_pending_calculation() {
                workbook.calculated_on_open = Some(crate::services::now_ms() - started);
            }
        }
        Ok(workbook)
    }

    fn for_session(
        session: Rc<RefCell<HostSession>>,
        name: String,
        output_format: calc_host::SpreadsheetFormat,
        unsaved: bool,
        macros: Macros,
    ) -> Self {
        let palette = Self::read_palette(session.borrow().host());
        Self {
            session,
            name,
            changed: false,
            unsaved,
            output_format,
            inbox: Rc::default(),
            calculated_on_open: None,
            project_functions: None,
            macro_events: None,
            macro_file_loader: None,
            placement: None,
            macros,
            grant: None,
            debugging: false,
            macro_note: None,
            portability: OnceCell::new(),
            addin_functions: None,
            palette,
            conditional: RefCell::default(),
            display_metrics: RefCell::default(),
        }
    }

    pub(crate) fn for_addin(
        session: Rc<RefCell<HostSession>>,
        project: Rc<calc_host_vba::WorkbookEvents>,
    ) -> Self {
        let (name, format, changed) = {
            let session = session.borrow();
            let name = session.file_full_name().rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
            let host = session.host();
            (name, host.loaded().spreadsheet_format(), host.revision().get() != 0)
        };
        let mut book = Self::for_session(session, name, format, false, Macros::Enabled);
        book.macro_events = Some(project);
        book.changed = changed;
        book
    }

    pub(crate) fn notify_workbook_open(&mut self) {
        self.session.borrow_mut().notify_workbook_open();
    }

    /// The saved source report is computed once per open workbook and never runs VBA.
    pub(crate) fn portability(&self) -> Option<&crate::wire::PortabilityBadge> {
        self.portability.get_or_init(|| {
            use crate::wire::{DormantReference, PortabilityBadge};
            if !self.host().loaded().has_vba_project() {
                return None;
            }
            let host = calc_host::portability::HostKind::local();
            let analysis = match calc_host_vba::file_portability(&self.host(), &[host]) {
                Ok(mut reports) => reports.pop().flatten()?,
                Err(error) => {
                    return Some(PortabilityBadge {
                        host: host.key().to_owned(),
                        review: "unavailable".to_owned(),
                        unknown_references: Vec::new(),
                        runs: 0,
                        may_stop: 0,
                        cannot_run: 0,
                        error: Some(error.to_string()),
                    });
                }
            };
            let (runs, may_stop, cannot_run) = calc_host_vba::portability_counts(Some(&analysis));
            Some(PortabilityBadge {
                host: host.key().to_owned(),
                review: calc_host_vba::portability_review(Some(&analysis)).to_owned(),
                unknown_references: calc_host_vba::dormant_references(&analysis.vba)
                    .map(|reference| DormantReference {
                        project: reference.project.clone(),
                        name: reference.name.clone(),
                        guid: reference.guid.clone(),
                    })
                    .collect(),
                runs,
                may_stop,
                cannot_run,
                error: None,
            })
        })
        .as_ref()
    }

    /// How long opening recalculated the workbook, in milliseconds (0 off the browser); `None`
    /// for a file that calculates manually, whose formulas show the values the file stored, as
    /// file caches, until Calculate.
    pub fn calculated_on_open(&self) -> Option<f64> {
        self.calculated_on_open
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The name a save is offered under: the workbook's, but an Excel binary workbook's (`.xlsb`),
    /// which is saved as SpreadsheetML (dc-5sr), with `.xlsm` when it is macro-enabled and
    /// `.xlsx` otherwise.
    pub fn save_name(&self) -> String {
        let stem = self
            .name
            .rsplit_once('.')
            .map_or(self.name.as_str(), |(stem, _)| stem);
        format!("{stem}.{}", self.output_format.extension())
    }
    pub fn unsaved(&self) -> bool {
        self.unsaved
    }
    pub fn output_format(&self) -> calc_host::SpreadsheetFormat {
        self.output_format
    }
    pub fn saved_as(&mut self, name: String, format: calc_host::SpreadsheetFormat) {
        self.session.borrow_mut()
            .set_file_identity(&name, format.macro_enabled());
        self.name = name;
        self.output_format = format;
        self.unsaved = false;
        self.conditional.borrow_mut().clear();
        self.display_metrics.borrow_mut().clear();
        if self.session.borrow().calc_mode() != CalcMode::Manual {
            self.session.borrow_mut().dispatch(SkinIntent::Recalculate);
        }
    }
    pub fn save_policy(&self) -> SavePolicy {
        SavePolicy {
            format: calc_host::SaveFormat::Spreadsheet(self.output_format),
            ..Default::default()
        }
    }

    /// Whether an edit committed since the workbook was opened or last saved.
    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn host(&self) -> std::cell::Ref<'_, HostState> {
        std::cell::Ref::map(self.session.borrow(), |s| s.host())
    }

    pub fn set_workbook_event_observer(
        &mut self,
        observer: Option<Rc<dyn calc_host::WorkbookEventObserver>>,
    ) {
        self.session.borrow_mut().set_workbook_event_observer(observer);
    }
    pub fn set_file_location(&mut self, full_name: String) {
        let name = full_name.rsplit(['/', '\\']).next().unwrap_or(&full_name);
        let renamed = self.name != name;
        if renamed {
            self.session.borrow_mut().set_file_identity(name, self.output_format.macro_enabled());
            self.name = name.to_owned();
        }
        self.session.borrow_mut().set_file_location(full_name);
        if renamed && self.session.borrow().calc_mode() != CalcMode::Manual {
            self.session.borrow_mut().dispatch(SkinIntent::Recalculate);
        }
    }
    pub fn set_default_file_path(&mut self, directory: Option<String>) {
        self.session.borrow_mut().set_default_file_path(directory);
    }
    pub fn set_current_directory(&mut self, directory: Option<String>) {
        self.session.borrow_mut().set_current_directory(directory);
    }
    pub(crate) fn vba_procedures(&self) -> Result<Vec<String>, String> {
        self.enabled_project().map(|project| project.public_macro_names())
    }

    /// Run a public VBA Sub or Function in the enabled workbook project through the command route.
    pub fn run_vba_procedure(
        &mut self,
        procedure: &str,
        answers: Option<&calc_host_vba::DialogAnswers>,
    ) -> Result<calc_host_vba::InvocationRecord, String> {
        self.run_vba(|events, session| Ok(match answers {
            Some(answers) => {
                events.run_procedure_with_dialog_answers(session, procedure, &[], answers)
            }
            None => events.run_procedure(session, procedure, &[]),
        }))
    }

    /// Deliver a drawing click through the workbook's change feed and enabled VBA project.
    pub fn click_shape(
        &mut self,
        sheet: SheetId,
        id: u32,
        answers: Option<&calc_host_vba::DialogAnswers>,
    ) -> Result<Option<calc_host_vba::InvocationRecord>, String> {
        let toggle = self.host().toggle_assigned_forms_checkbox(sheet, id);
        if let Some(toggle) = toggle {
            if let Some(error) = self.dispatch(toggle).error {
                return Err(error.to_string());
            }
            if self.macro_events.is_none() {
                return Ok(None);
            }
        }
        self.run_vba(|events, session| events.click_shape(session, sheet, id, answers)).map(Some)
    }

    /// Send a key press to the application's registered procedure.
    pub fn press_shortcut(
        &mut self,
        runtime: &calc_host::automation::HostRuntime,
        key: &str,
    ) -> Result<bool, String> {
        sample_browser_clock(&mut self.session.borrow_mut());
        let before = self.session.borrow().host().revision();
        let result = runtime.press_shortcut(key).map_err(|why| why.description());
        self.finish_vba_edits(before);
        result
    }

    /// Resolve a workbook Undo command through the application's VBA registration.
    pub fn run_custom_undo(
        &mut self,
        runtime: &calc_host::automation::HostRuntime,
    ) -> Result<bool, String> {
        if self.session.borrow().history_depth().0 != 0 {
            return Ok(false);
        }
        let before = self.host().revision();
        let result = runtime.run_custom_undo().map_err(|why| why.description());
        self.finish_vba_edits(before);
        result
    }

    fn run_vba(
        &mut self,
        call: impl FnOnce(
            &Rc<calc_host_vba::WorkbookEvents>,
            &mut HostSession,
        ) -> Result<calc_host_vba::InvocationRecord, String>,
    ) -> Result<calc_host_vba::InvocationRecord, String> {
        let events = self.enabled_project()?;
        sample_browser_clock(&mut self.session.borrow_mut());
        let before = self.session.borrow().host().revision();
        let record = call(events, &mut self.session.borrow_mut())?;
        self.finish_vba_edits(before);
        Ok(record)
    }

    fn enabled_project(&self) -> Result<&Rc<calc_host_vba::WorkbookEvents>, String> {
        self.macro_events.as_ref().ok_or_else(||
            "No VBA project is active for this workbook; enable macros first".into())
    }

    fn finish_vba_edits(&mut self, before: calc_host::AuthoredRevision) {
        if self.session.borrow().host().revision() != before {
            self.changed = true;
            self.conditional.borrow_mut().clear();
            self.display_metrics.borrow_mut().clear();
            if self.session.borrow().calc_mode() != CalcMode::Manual {
                self.session.borrow_mut().dispatch(SkinIntent::Recalculate);
            }
        }
    }
    /// The session handle a runtime window holds (HOST_LAYERS 8.2).
    /// Name the runtime and workbook identity the server holds this workbook under (see [`Self::placement`]).
    pub fn set_placement(&mut self, placement: calc_host_vba::Placement) {
        self.placement = Some(placement);
        if self.macro_file_loader.is_some() {
            self.install_application_factory();
        }
    }

    fn placement(&self) -> calc_host_vba::Placement {
        self.placement.clone().unwrap_or_else(|| {
            let runtime = calc_host::automation::HostRuntime::new();
            runtime.set_regional_options(self.session.borrow().host().options());
            calc_host_vba::Placement::new_book_in(&runtime)
        })
    }

    pub fn shared_session(&self) -> Rc<RefCell<HostSession>> {
        self.session.clone()
    }

    pub(crate) fn macro_events(&self) -> Option<&Rc<calc_host_vba::WorkbookEvents>> {
        self.macro_events.as_ref()
    }

    pub fn session(&self) -> std::cell::Ref<'_, HostSession> {
        self.session.borrow()
    }

    /// A native Automation command uses the same session and invalidates the view caches
    /// even if its calculation or event delivery fails after an authored edit commits.
    pub fn with_automation_session<R>(&mut self, call: impl FnOnce(&mut HostSession) -> R) -> R {
        sample_browser_clock(&mut *self.session.borrow_mut());
        let before = self.session.borrow().host().revision();
        let result = call(&mut *self.session.borrow_mut());
        if self.session.borrow().host().revision() != before {
            self.changed = true;
        }
        self.conditional.borrow_mut().clear();
        self.display_metrics.borrow_mut().clear();
        result
    }

    pub(crate) fn begin_name_calculation(
        &mut self,
        id: calc_host::value::NameId,
        version: u64,
        caller: CellKey,
    ) -> Result<calc_host::NameCalculation, String> {
        self.session.borrow_mut().begin_name_calculation(id, version, caller)
    }
    pub(crate) fn advance_name_calculation(
        &mut self,
        work: &mut calc_host::NameCalculation,
        quantum: usize,
    ) -> calc_host::NameCalculationProgress {
        work.advance(&mut *self.session.borrow_mut(), quantum)
    }

    /// Whether the workbook's own VBA project runs.
    pub fn macros(&self) -> &Macros {
        &self.macros
    }

    /// An information notice about the project's macros: set when a marked or network file's
    /// project ran because it was unblocked or the macro security level trusts every file.
    pub fn macro_note(&self) -> Option<&str> {
        self.macro_note.as_deref()
    }

    /// Records a notice about the project's macros (a project that did not run on open).
    pub fn set_macro_note(&mut self, note: String) {
        self.macro_note = Some(note);
    }

    /// The person enabled macros for this workbook ([`EnableMode::Person`]).
    pub fn enable_macros(&mut self) -> Result<(), EnableRefused> {
        self.enable_macros_as(EnableMode::Person(dna_calc_model::VbaPolicy::Full))
    }

    /// Enables the workbook's macros: its project is compiled, its functions are published beside
    /// the host's add-ins', `Workbook_Open` is raised and the workbook is recalculated. A blocked
    /// file is refused unless unblocked or trusted; a workbook without a project and a project
    /// that does not compile are refused, and the project stays held. Enabling twice does nothing
    /// more.
    pub fn enable_macros_as(&mut self, mode: EnableMode) -> Result<(), EnableRefused> {
        let (origin, block) = match &self.macros {
            Macros::None => return Err(EnableRefused::NoProject),
            Macros::Enabled => return Ok(()),
            Macros::Blocked(block) => (
                match block {
                    calc_host_vba::MacroBlock::Zone(zone) => FileOrigin::Zone(*zone),
                    calc_host_vba::MacroBlock::Network => FileOrigin::Network,
                    calc_host_vba::MacroBlock::Unknown => FileOrigin::Unknown,
                },
                Some(*block),
            ),
            Macros::Disabled(origin) => (*origin, None),
        };
        let grant = match mode {
            EnableMode::Person(policy) => {
                calc_host_vba::ProjectGrant::person_enabled_under(origin, policy)
                    .map_err(EnableRefused::Blocked)?
            }
            EnableMode::Unblock(policy) => {
                calc_host_vba::ProjectGrant::person_unblocked_under(origin, policy)
            }
            EnableMode::Trusted { by, policy } => {
                calc_host_vba::ProjectGrant::trust_all(by, policy)
            }
        };
        let note = block.map(|block| {
            let source = block.origin_description();
            match mode {
                EnableMode::Trusted { by, .. } => {
                    format!("{source}; its macros run because of {by}")
                }
                _ => format!("{source}; its macros run because you unblocked it"),
            }
        });
        let placement = self.placement();
        let project = self
            .prepare_file_project(&placement, &grant, false)
            .map_err(EnableRefused::Project)?
            .ok_or(EnableRefused::NoProject)?;
        self.macros = Macros::Enabled;
        self.grant = Some(grant);
        self.macro_note = note;
        self.install_file_project(&placement, project);
        self.session.borrow_mut().notify_workbook_open();
        if self.session.borrow().calc_mode() != CalcMode::Manual {
            self.session.borrow_mut().dispatch(SkinIntent::Recalculate);
        }
        Ok(())
    }

    /// The file's project as it now stands (with the edits the debugger took,
    /// [`Self::take_debugger_edit`]), compiled to run or, with `debug`, for the VBA debugger.
    fn prepare_file_project(
        &self,
        placement: &calc_host_vba::Placement,
        grant: &calc_host_vba::ProjectGrant,
        debug: bool,
    ) -> Result<Option<Rc<calc_host_vba::WorkbookEvents>>, calc_host_vba::FileProjectError> {
        let session = self.session.borrow();
        let events = session.workbook_events_enabled();
        if debug {
            calc_host_vba::prepare_file_project_for_debugging(
                placement,
                grant,
                session.host(),
                &self.name,
                calc_vba::DEFAULT_STEP_BUDGET,
                events,
            )
        } else {
            calc_host_vba::prepare_file_project_with_events(
                placement,
                grant,
                session.host(),
                &self.name,
                calc_vba::DEFAULT_STEP_BUDGET,
                None,
                events,
            )
        }
    }

    /// Installs the file's prepared project: its functions are published beside the host's
    /// add-ins' and its events run.
    fn install_file_project(
        &mut self,
        placement: &calc_host_vba::Placement,
        project: Rc<calc_host_vba::WorkbookEvents>,
    ) {
        let own = project.functions();
        let mut functions = own.clone();
        if let Some(addins) = &self.addin_functions {
            functions = addins.clone();
            if let Err(why) = functions.add_from(&own) {
                eprintln!("dna-calc: the workbook's VBA functions are not published: {why}");
            }
        }
        self.project_functions = Some(own);
        self.macro_events = Some(project.clone());
        calc_host_vba::install_application_in(placement.runtime(), calc_host_vba::ApplicationOptions {
            context: placement.context().clone(),
            max_steps: calc_vba::DEFAULT_STEP_BUDGET,
            backend: None,
            loader: self.macro_file_loader.clone(),
            saver: None,
            grant: None,
        });
        project.install_with_registry(&mut *self.session.borrow_mut(), functions);
    }

    /// What takes the person's entries while VBA is stopped in the debugger, for the project that
    /// runs ([`StoppedEntries`]); the host keeps it while the stopped call holds this workbook.
    pub fn stopped_entries(&self) -> Option<StoppedEntries> {
        self.macro_events.clone().map(StoppedEntries)
    }

    /// Debug VBA on (dc-21icn): the enabled project, as it now stands, is compiled again for
    /// CalcVBA's debugger (VM3 with a source map) and installed in place of the running one, with
    /// the same functions. Its module-level and Static variables start empty, as after the VBE's
    /// Reset; no event is raised and nothing recalculates. The host gives the returned session to
    /// its debug agent (`calc-vba-debug`), on the thread that owns this workbook. Refused unless
    /// the person enabled the file's macros, and while debugging.
    pub fn begin_debugging(&mut self) -> Result<calc_vba::debug::DebugSession, String> {
        if self.debugging {
            return Err("VBA is already being debugged".into());
        }
        let (Macros::Enabled, Some(grant)) = (&self.macros, self.grant.clone()) else {
            return Err("Enable the workbook's macros to debug them".into());
        };
        let placement = self.placement();
        let project = self
            .prepare_file_project(&placement, &grant, true)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| EnableRefused::NoProject.to_string())?;
        let session = project
            .debugger()
            .ok_or("the project was not loaded for the debugger")?;
        self.install_file_project(&placement, project);
        self.debugging = true;
        Ok(session)
    }

    /// Debug VBA off, once the host dropped its debug agent: the project, as it now stands, is
    /// compiled to run again and installed, as [`Self::begin_debugging`] installed it.
    pub fn end_debugging(&mut self) -> Result<(), String> {
        if !std::mem::take(&mut self.debugging) {
            return Ok(());
        }
        let grant = self.grant.clone().ok_or("the project has no grant")?;
        let placement = self.placement();
        let project = self
            .prepare_file_project(&placement, &grant, false)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| EnableRefused::NoProject.to_string())?;
        self.install_file_project(&placement, project);
        Ok(())
    }

    /// Whether the project is loaded for the VBA debugger ([`Self::begin_debugging`]).
    pub fn debugging(&self) -> bool {
        self.debugging
    }

    /// Takes an edit the debugger's run took into the workbook's VBA project
    /// (`calc_host_vba::take_debugger_edit`): `code` is the module's code as the VBE shows it.
    /// The project read from now on (by Debug VBA on and off, and by the save) is the edited
    /// one, and the workbook has changes to save. Call it after the call into the workbook that
    /// ran the edit returned.
    pub fn take_debugger_edit(&mut self, module: &str, code: &str) -> Result<(), String> {
        calc_host_vba::take_debugger_edit(&mut self.session.borrow_mut(), module, code)
            .map_err(|error| error.to_string())?;
        self.changed = true;
        Ok(())
    }

    /// Native composition installs XLL/VBA/WIT adapters through one callable table.
    pub fn set_user_functions(&mut self, mut functions: calc_host::CallableTable) {
        self.addin_functions = Some(functions.clone());
        if let Some(project) = &self.project_functions
            && let Err(why) = functions.add_from(project)
        {
            // A name both the add-ins and the project register: the add-ins' table stands.
            eprintln!("dna-calc: the workbook's VBA functions are not published: {why}");
        }
        self.session.borrow_mut().set_user_functions(functions);
    }
    /// A native host's capability to join or start RTD topics while this workbook evaluates.
    pub fn set_rtd_connector(&mut self, connector: std::rc::Rc<dyn calc_host::RtdConnector>) {
        self.session.borrow_mut().set_rtd_connector(connector);
    }
    pub fn update_rtd(
        &mut self,
        topic: calc_host::TopicKey,
        lease: calc_host::RtdLease,
        sequence: u64,
        value: calc_host::value::CalcValue,
    ) -> calc_host::RtdDisposition {
        self.session.borrow_mut().update_rtd(topic, lease, sequence, value)
    }
    pub fn set_fetch_route(&mut self, route: std::rc::Rc<dyn calc_func::FetchRoute>) {
        self.session.borrow_mut().set_fetch_route(route);
    }
    pub fn set_import_route(&mut self, route: std::rc::Rc<dyn calc_func::ImportRoute>) {
        self.session.borrow_mut().set_import_route(route);
    }
    pub fn set_formula_policy(&mut self, policy: calc_host::FormulaPolicy) {
        self.session.borrow_mut().set_formula_policy(policy);
    }
    pub fn drain_formula_audit(&mut self) -> Vec<calc_host::FormulaAuditRecord> {
        self.session.borrow_mut().drain_formula_audit()
    }

    pub fn complete_async(
        &mut self,
        token: &calc_host::AsyncToken,
        value: calc_host::value::CalcValue,
    ) -> calc_host::AsyncDisposition {
        self.session.borrow_mut().complete_async(token, value)
    }

    pub fn load_vba_module(
        &mut self,
        name: &str,
        source: &str,
        max_steps: u64,
    ) -> Result<(), String> {
        if source.len() > 1_048_576 {
            return Err("VBA module source exceeds one MiB".into());
        }
        let functions = calc_vba::load_module_in(
            self.placement().context(), name, source, max_steps, None, calc_vba::Profile::Full,
        )?;
        self.session.borrow_mut().set_user_functions(functions);
        self.session.borrow_mut().set_workbook_event_handler(None);
        Ok(())
    }
    pub fn load_vba_project(
        &mut self,
        modules: &[crate::wire::VbaModule],
        max_steps: u64,
    ) -> Result<(), String> {
        self.load_vba_project_with_backend(modules, max_steps, None)
    }
    pub fn load_vba_project_with_backend(
        &mut self,
        modules: &[crate::wire::VbaModule],
        max_steps: u64,
        backend: Option<calc_vba::Backend>,
    ) -> Result<(), String> {
        let modules = modules
            .iter()
            .map(|module| calc_host_vba::ModuleSource {
                name: module.name.clone(),
                source: module.source.clone(),
                target: match module.target {
                    crate::wire::VbaModuleTarget::Standard => calc_host_vba::ModuleTarget::Standard,
                    crate::wire::VbaModuleTarget::Workbook => calc_host_vba::ModuleTarget::Workbook,
                    crate::wire::VbaModuleTarget::Worksheet(sheet) => {
                        calc_host_vba::ModuleTarget::Worksheet(sheet.id())
                    }
                },
            })
            .collect::<Vec<_>>();
        let placement = self.placement();
        let owner = calc_host_vba::prepare(
            &placement,
            self.session.borrow().host(),
            &self.name,
            &modules,
            max_steps,
            backend,
        )?;
        self.macro_events = Some(owner.clone());
        calc_host_vba::install_application_in(placement.runtime(), calc_host_vba::ApplicationOptions {
            context: placement.context().clone(),
            max_steps,
            backend,
            loader: self.macro_file_loader.clone(),
            saver: None,
            grant: None,
        });
        owner.install(&mut *self.session.borrow_mut());
        Ok(())
    }
    /// Supplies the page/host file loader for `Workbooks.Open` from macros (dc-oxh8w.75).
    pub fn set_macro_file_loader(
        &mut self,
        loader: Option<Rc<dyn Fn(&str) -> Result<Vec<u8>, String>>>,
    ) {
        self.macro_file_loader = loader;
        self.install_application_factory();
    }
    /// `Workbooks.Add`/`Open` factory in the runtime the server holds this workbook in, once it has one.
    fn install_application_factory(&self) {
        let options = calc_host_vba::ApplicationOptions {
            context: self.placement.as_ref().map(|placement| placement.context().clone()).unwrap_or_default(),
            max_steps: calc_vba::DEFAULT_STEP_BUDGET,
            backend: None,
            loader: self.macro_file_loader.clone(),
            saver: None,
            grant: None,
        };
        match &self.placement {
            Some(placement) => calc_host_vba::install_application_in(placement.runtime(), options),
            None => calc_host_vba::install_application(options),
        }
    }
    /// The files macros wrote since the last call (Chart.Export), oldest first: the path the macro
    /// named and the bytes. The server offers them to the page as downloads (dc-oxh8w.54).
    pub fn take_macro_output_files(&mut self) -> Vec<(String, Vec<u8>)> {
        self.macro_events.as_ref().map(|events| events.take_output_files()).unwrap_or_default()
    }
    pub fn set_vba_events_enabled(&mut self, enabled: bool) {
        self.session.borrow_mut().set_workbook_events_enabled(enabled);
    }
    pub fn take_workbook_event_failures(&mut self) -> calc_host::WorkbookEventFailures {
        self.session.borrow_mut().take_workbook_event_failures()
    }
    pub fn set_calculation_budget(&mut self, budget: calc_host::WorkBudget) {
        self.session.borrow_mut().set_calculation_budget(budget);
    }
    pub fn has_pending_calculation(&self) -> bool {
        self.session.borrow().has_pending_calculation()
    }
    pub fn take_calculation_events(&mut self) -> Vec<calc_host::CalcEvent> {
        self.session.borrow_mut().take_calculation_events()
    }
    pub fn cancel_calculation(&mut self) {
        self.session.borrow_mut().cancel_calculation();
    }
    pub fn advance_calculation(&mut self) -> HostProgress {
        let progress = self.session.borrow_mut().advance_calculation();
        if matches!(progress, HostProgress::Published(_)) {
            self.conditional.borrow_mut().clear();
            self.display_metrics.borrow_mut().clear();
        }
        progress
    }

    pub fn profile(&self) -> Option<FormatProfile> {
        self.session.borrow().host().options().locale
    }

    /// The sheets, in workbook order.
    pub fn sheets(&self) -> Vec<SheetTab> {
        self.host()
            .sheets()
            .iter()
            .map(|entry| SheetTab {
                id: entry.id(),
                name: entry.name().text().to_string_lossy(),
            })
            .collect()
    }

    /// Carries out an intent; an intent that committed an edit marks the workbook changed.
    pub fn dispatch(&mut self, intent: SkinIntent) -> IntentReceipt {
        if matches!(&intent, SkinIntent::Recalculate) {
            sample_browser_clock(&mut *self.session.borrow_mut());
            self.conditional.borrow_mut().clear();
        }
        let receipt = self.session.borrow_mut().dispatch(intent);
        if receipt.committed.is_some() {
            self.changed = true;
        }
        if receipt.committed.is_some() || receipt.recalc.is_some() {
            self.conditional.borrow_mut().clear();
            self.display_metrics.borrow_mut().clear();
        }
        receipt
    }

    pub fn display_metrics(&self, sheet: SheetId) -> Rc<dna_calc_model::geometry::GridMetrics> {
        let mut cache = self.display_metrics.borrow_mut();
        Rc::clone(cache.entry(sheet).or_insert_with(|| {
            Rc::new(dna_calc_model::geometry::sheet_metrics(
                self.host()
                    .sheet_geometry(sheet)
                    .as_ref()
                    .map(crate::wire::geometry_of)
                    .as_ref(),
            ))
        }))
    }
    /// The conditional formats of a sheet, prepared once for the values as they stand.
    pub fn conditional_formats(&self, sheet: SheetId) -> Rc<calc_host::ConditionalFormats> {
        Rc::clone(
            self.conditional
                .borrow_mut()
                .entry(sheet)
                .or_insert_with(|| Rc::new(self.host().conditional_formats(sheet))),
        )
    }

    pub(crate) fn read_palette(host: &HostState) -> Option<Vec<Option<String>>> {
        let palette: Vec<_> = (1..=56u8).map(|index| host.palette_color(index)).collect();
        palette.iter().any(Option::is_some).then_some(palette)
    }

    pub(crate) fn wire_cell(&self, projected: &ProjectedCell, shown: &cells::CellShown) -> crate::wire::Cell {
        Self::project_wire_cell(&self.host(), projected, shown)
    }

    pub(crate) fn project_wire_cell(host: &HostState, projected: &ProjectedCell, shown: &cells::CellShown) -> crate::wire::Cell {
        let mut cell = crate::wire::cell_of(
            shown,
            cells::input_text(projected.input()),
            cells::provenance_text(host, projected),
            projected,
        );
        cell.number_as_text = host.number_as_text_warning(projected);
        cell
    }

    /// A projected cell as a skin shows it, in its number format and with what its sheet's
    /// conditional formats give it (dc-6yw): a rule's number format in place of the cell's, its
    /// fill, font, data bar and icon.
    pub fn shown(&self, cell: &calc_host::ProjectedCell) -> cells::CellShown {
        let at = cell.at();
        Self::show_cell(
            &self.host(),
            cell,
            &self.conditional_formats(at.sheet()),
            self.palette.as_deref(),
            self.display_metrics(at.sheet()).width(at.column()),
        )
    }

    pub(crate) fn show_cell(
        host: &HostState,
        cell: &ProjectedCell,
        formats: &calc_host::ConditionalFormats,
        palette: Option<&[Option<String>]>,
        width: f64,
    ) -> cells::CellShown {
        let at = cell.at();
        let look = if formats.rule_count() == 0 {
            None
        } else {
            formats.look(host, at)
        };
        let profile = host.options().locale;
        let style = || crate::autofit::text_style(host, at, width);
        let Some(look) = look else {
            let mut shown = cells::shown(cell, profile.as_ref(), Self::format_at(host, at, palette));
            shown.style = style();
            return shown;
        };
        let format = match look.number_format.as_deref() {
            Some(code) => Some(cells::CellFormat {
                code,
                date1904: host.declared_date1904(),
                palette,
            }),
            None => Self::format_at(host, at, palette),
        };
        let mut shown = cells::shown(cell, profile.as_ref(), format);
        shown.style = style();
        let look_color = |color: &Option<calc_host::LookColor>| match color.as_ref()? {
            calc_host::LookColor::Rgb(text) => Some(text.clone()),
            calc_host::LookColor::Indexed(index) => cells::indexed_color(host, *index),
        };
        let font_color = look_color(&look.font_color);
        let bar = look.bar.as_ref().map(|bar| {
            (
                bar.fraction,
                look_color(&bar.color)
                    .unwrap_or_else(|| "#638ec6".to_owned()),
                bar.gradient,
            )
        });
        let hide_value = look.bar.as_ref().is_some_and(|bar| !bar.show_value)
            || look.icon.as_ref().is_some_and(|icon| !icon.show_value);
        shown.conditional = Some(cells::ConditionalShown {
            fill: look_color(&look.fill),
            font_color,
            bold: look.bold.unwrap_or(false),
            italic: look.italic.unwrap_or(false),
            underline: look.underline.unwrap_or(false),
            strike: look.strike.unwrap_or(false),
            bar,
            icon: look
                .icon
                .as_ref()
                .map(|icon| (icon.set.clone(), icon.index)),
            hide_value,
        });
        shown
    }

    /// The data validation rule of a cell (dc-6yw): its drop-down and input message.
    pub fn validation(&self, at: CellKey) -> Option<calc_host::ValidationRule> {
        self.session.borrow().host().validation(at)
    }

    /// The items a cell's list drop-down offers, as text to enter (dc-6yw).
    pub fn validation_items(&self, at: CellKey) -> Vec<String> {
        let Some(items) = self.session.borrow().host().validation_list(at) else {
            return Vec::new();
        };
        items
            .iter()
            .map(calc_host::chart::text_of)
            .filter(|text| !text.is_empty())
            .collect()
    }

    pub fn validation_failure(
        &self,
        at: CellKey,
        text: &str,
    ) -> Option<calc_host::ValidationFailure> {
        let session = self.session.borrow();
        let host = session.host();
        let input = calc_host::interpret_entry_in(text, Some(&host.entry_environment())).ok()?;
        host.check_entry(at, input.as_ref()).err()
    }

    /// What a warning or information rule of the cell says about `text` as its entry, which the
    /// session takes (a stop rule's refusal comes back as the intent's error).
    pub fn validation_note(&self, at: CellKey, text: &str) -> Option<calc_host::ValidationFailure> {
        let session = self.session.borrow();
        let host = session.host();
        let input = calc_host::interpret_entry_in(text, Some(&host.entry_environment())).ok()?;
        host.check_entry(at, input.as_ref())
            .err()
            .filter(|failure| failure.style != calc_host::ErrorStyle::Stop)
    }

    /// Text typed into a cell, read as Excel reads a cell entry: one undoable edit.
    pub fn enter(&mut self, at: CellKey, text: &str) -> IntentReceipt {
        self.dispatch(SkinIntent::EnterCell {
            at,
            text: text.to_owned(),
        })
    }

    /// Registers a subscription whose deltas wait in the workbook's inbox.
    pub fn subscribe(&mut self, interest: Interest) -> Result<SubscriptionId, IntentError> {
        let inbox = Rc::clone(&self.inbox);
        self.session.borrow_mut().subscribe(
            interest,
            Box::new(move |delta: &HostDelta| inbox.borrow_mut().push(delta.clone())),
        )
    }

    pub fn unsubscribe(&mut self, id: SubscriptionId) -> bool {
        self.session.borrow_mut().unsubscribe(id)
    }

    /// The deltas received since the last call, in the order they were delivered.
    pub fn take_deltas(&mut self) -> Vec<HostDelta> {
        std::mem::take(&mut *self.inbox.borrow_mut())
    }

    /// The cells requested, projected (empty for a sheet the workbook does not hold).
    pub fn project(&self, cells: Vec<CellKey>) -> Vec<ProjectedCell> {
        calc_host::project(&self.host(), &ProjectionRequest { cells })
            .map(|page| page.cells().to_vec())
            .unwrap_or_default()
    }

    /// One cell, projected.
    pub fn cell(&self, at: CellKey) -> Option<ProjectedCell> {
        self.project(vec![at]).into_iter().next()
    }

    /// The number format of the cell at `at`, with the workbook's date system.
    pub fn cell_format<'a>(&'a self, host: &'a HostState, at: CellKey) -> Option<cells::CellFormat<'a>> {
        Self::format_at(host, at, self.palette.as_deref())
    }

    fn format_at<'a>(host: &'a HostState, at: CellKey, palette: Option<&'a [Option<String>]>) -> Option<cells::CellFormat<'a>> {
        Some(cells::CellFormat {
            code: host.number_format(at)?,
            date1904: host.declared_date1904(),
            palette,
        })
    }

    /// The used area of a sheet ([`HostState::used_area`]).
    pub fn used_area(&self, sheet: SheetId) -> Option<GridArea> {
        self.host().used_area(sheet)
    }

    /// Saves the current revision as a package's bytes; the workbook is unchanged since.
    pub fn begin_calculated_save(&mut self) -> Result<calc_host::CalculatingSave, String> {
        self.session.borrow_mut()
            .prepare_calculated_save(&self.save_policy())
            .map_err(|error| error.to_string())
    }
    /// Whether an ordinary save with no explicit setting recalculates first: the workbook's
    /// CalculateBeforeSave (`calcOnSave`, true when the file is silent), in Manual mode only.
    pub fn calculates_before_save(&self) -> bool {
        self.session.borrow().calc_mode() == calc_host::CalcMode::Manual
            && self.session.borrow().host().calculate_before_save()
    }
    pub fn begin_ordinary_save(
        &mut self,
        calculate_before_save: bool,
        policy: &SavePolicy,
    ) -> Result<calc_host::OrdinarySave, String> {
        self.begin_ordinary_save_operation(calculate_before_save, policy, false)
    }
    pub fn begin_ordinary_save_operation(
        &mut self,
        calculate_before_save: bool,
        policy: &SavePolicy,
        save_as: bool,
    ) -> Result<calc_host::OrdinarySave, String> {
        let active_sheet = self
            .session
            .borrow()
            .selection()
            .active
            .map(|at| at.sheet())
            .or_else(|| self.host().sheets().first().map(|s| s.id()))
            .ok_or("No active worksheet")?;
        let begun = self.session.borrow_mut()
            .begin_save_with_context(
                policy,
                calc_host::ExcelSaveContext {
                    operation: if save_as {
                        calc_host::SaveOperation::SaveAsDialog
                    } else {
                        calc_host::SaveOperation::Save
                    },
                    calculate_before_save,
                    active_sheet,
                    disabled_sheets: &[],
                    before_save: None,
                },
            );
        begun.map_err(|error| {
            if !matches!(error, calc_host::SaveFailed::Cancelled) {
                self.session.borrow_mut().notify_after_save(false);
            }
            error.to_string()
        })
    }
    pub fn advance_ordinary_save(
        &mut self,
        save: &mut calc_host::OrdinarySave,
        budget: calc_host::WorkBudget,
    ) -> calc_host::CalculatedSaveProgress {
        save.advance(&mut *self.session.borrow_mut(), budget)
    }
    pub fn finish_ordinary_save(
        &mut self,
        save: calc_host::OrdinarySave,
    ) -> Result<(Vec<u8>, SaveReceipt), String> {
        self.finish_ordinary_save_as(save, None)
    }
    /// Finishes an ordinary save; a Save As `target` (name, format) is applied once the package is written and
    /// before `AfterSave` is raised, so the handler sees the new name.
    pub fn finish_ordinary_save_as(
        &mut self,
        save: calc_host::OrdinarySave,
        target: Option<(String, calc_host::SpreadsheetFormat)>,
    ) -> Result<(Vec<u8>, SaveReceipt), String> {
        let result = save
            .finish()
            .map_err(|error| error.to_string())
            .and_then(|prepared| self.write_prepared_save(prepared));
        self.settle_save(result, target)
    }
    pub fn finish_calculated_save(
        &mut self,
        save: calc_host::CalculatingSave,
    ) -> Result<(Vec<u8>, SaveReceipt), String> {
        self.finish_calculated_save_as(save, None)
    }
    /// [`Self::finish_ordinary_save_as`] for a calculated save.
    pub fn finish_calculated_save_as(
        &mut self,
        save: calc_host::CalculatingSave,
        target: Option<(String, calc_host::SpreadsheetFormat)>,
    ) -> Result<(Vec<u8>, SaveReceipt), String> {
        let finished = self
            .session
            .borrow_mut()
            .finish_calculated_save(save);
        let result = finished
            .map_err(|error| error.to_string())
            .and_then(|prepared| self.write_prepared_save(prepared));
        self.settle_save(result, target)
    }
    fn settle_save(
        &mut self,
        result: Result<(Vec<u8>, SaveReceipt), String>,
        target: Option<(String, calc_host::SpreadsheetFormat)>,
    ) -> Result<(Vec<u8>, SaveReceipt), String> {
        if let (Ok(_), Some((name, format))) = (&result, target) {
            self.saved_as(name, format);
        }
        self.session.borrow_mut().notify_after_save(result.is_ok());
        result
    }
    fn write_prepared_save(
        &mut self,
        prepared: calc_host::PreparedSave,
    ) -> Result<(Vec<u8>, SaveReceipt), String> {
        let revision = prepared.pin().model;
        let mut bytes = Vec::new();
        let receipt = prepared
            .write(&mut bytes)
            .map_err(|error| error.to_string())?;
        if self.host().revision() == revision {
            self.changed = false;
            self.unsaved = false;
        }
        Ok((bytes, receipt))
    }
    /// Saves the current revision as a package's bytes; the workbook is unchanged since.
    pub fn save(&mut self) -> Result<(Vec<u8>, SaveReceipt), String> {
        let mut bytes = Vec::new();
        let policy = self.save_policy();
        let receipt = self
            .session
            .borrow_mut()
            .save(&policy, &mut bytes)
            .map_err(|failure| failure.to_string())?;
        self.changed = false;
        self.unsaved = false;
        Ok((bytes, receipt))
    }

    /// The non-empty cells of a sheet as they stand, projected: what a subscription to the whole
    /// sheet is first given ([`Interest::Sheet`]), taken through a subscription that ends here.
    pub fn sheet_cells(&mut self, sheet: SheetId) -> Vec<ProjectedCell> {
        let waiting = self.take_deltas();
        let cells = match self.subscribe(Interest::Sheet(sheet)) {
            Ok(id) => {
                let delta = self.take_deltas();
                self.unsubscribe(id);
                delta.into_iter().flat_map(|delta| delta.cells).collect()
            }
            Err(_) => Vec::new(),
        };
        self.inbox.borrow_mut().extend(waiting);
        cells
    }

    /// The workbook's formula cells by provenance, per sheet, and the refusals by reason. A
    /// formula cell is one Excel counts as holding a formula ([`HostState::holds_formula`]: legacy
    /// array members and data-table cells included, a dynamic array's spilled cells not), the set
    /// `cargo xtask compare`'s inventory holds.
    pub fn census(&mut self) -> Census {
        let mut census = Census::default();
        for tab in self.sheets() {
            let mut sheet = SheetCensus {
                used: self
                    .used_area(tab.id)
                    .map(|area| cells::area_label(&self.host(), area)),
                identity: Some(crate::wire::Sheet::of(tab.id)),
                name: tab.name,
                ..SheetCensus::default()
            };
            for cell in self.sheet_cells(tab.id) {
                if cell.input().is_some() {
                    sheet.inputs += 1;
                }
                let shown = cells::shown(&cell, None, None);
                if !self.host().holds_formula(cell.at()) {
                    continue;
                }
                sheet.formulas += 1;
                match shown.provenance {
                    cells::Provenance::Calculated => sheet.calculated += 1,
                    cells::Provenance::Refused => {
                        sheet.refused += 1;
                        if let calc_host::ProjectedValue::NotModeled { refusal, .. } = cell.value()
                        {
                            let reason = cells::refusal_text(&self.host(), refusal);
                            *census.refusals.entry(reason).or_default() += 1;
                        }
                    }
                    cells::Provenance::FileCache => sheet.file_cached += 1,
                    cells::Provenance::Stale => sheet.stale += 1,
                    cells::Provenance::Empty | cells::Provenance::Literal => {}
                }
            }
            census.sheets.push(sheet);
        }
        census
    }

    /// Project through the same host route as the census; no cached value becomes a result.
    pub fn refusal_cells(&self, reason: &str, page: usize) -> crate::wire::RefusalCells {
        let mut found = crate::wire::RefusalCells {
            page,
            ..Default::default()
        };
        let start = page.saturating_mul(50);
        for tab in self.sheets() {
            for cell in self.project(self.host().formula_cells(tab.id).into_iter().collect()) {
                let calc_host::ProjectedValue::NotModeled { refusal, .. } = cell.value() else {
                    continue;
                };
                if cells::refusal_text(&self.host(), refusal) != reason {
                    continue;
                }
                if found.total >= start && found.cells.len() < 50 {
                    found.cells.push((
                        crate::wire::Key::of(cell.at()),
                        cells::cell_label(&self.host(), cell.at()),
                    ));
                }
                found.total += 1;
            }
        }
        found
    }

    /// The outcome of the last recalculation an intent ran, in words.
    pub fn recalc_text(progress: &HostProgress) -> String {
        match progress {
            HostProgress::Current => "nothing to recalculate".to_owned(),
            HostProgress::Cancelled => "calculation cancelled".to_owned(),
            HostProgress::Manual => "manual calculation: press Calculate".to_owned(),
            HostProgress::Calculating { .. } => "calculating".to_owned(),
            HostProgress::Waiting { .. } => "waiting for a provider".to_owned(),
            HostProgress::Published(delta) if delta.completion().is_none() => {
                "calculating".to_owned()
            }
            HostProgress::Published(_) => "recalculated".to_owned(),
            HostProgress::Failed(failure) => format!("the recalculation failed: {failure:?}"),
        }
    }
}

pub use dna_calc_model::projection::{Census, SheetCensus};

/// The person's entries while VBA is stopped in the debugger (dc-dkxbo), taken through the session
/// the stopped macro or event lent: committed with the calculation pending and no Change raised,
/// as Excel's break mode at a macro `Stop` takes them (dba1's VBE answers D3 b, D4). Stopped inside
/// a calculation nothing is lent free and the entry is refused: Excel ignores the typing (D1 b).
#[derive(Clone)]
pub struct StoppedEntries(Rc<calc_host_vba::WorkbookEvents>);

impl StoppedEntries {
    /// Enter `text` into `at`, as the page's entry would. A cell whose data validation would ask
    /// the person (a warning or information rule) is refused: that question waits for VBA.
    pub fn enter(&self, at: CellKey, text: String) -> Result<(), String> {
        self.0
            .with_lent_session(|session| {
                let host = session.host();
                if let Ok(input) =
                    calc_host::interpret_entry_in(&text, Some(&host.entry_environment()))
                    && let Err(failure) = host.check_entry(at, input.as_ref())
                    && failure.style != calc_host::ErrorStyle::Stop
                {
                    return Err(
                        "This cell's data validation asks about the entry; it is not modelled \
                         while VBA is stopped (dc-dkxbo)"
                            .to_owned(),
                    );
                }
                match session.enter_in_break_mode(at, text).error {
                    None => Ok(()),
                    Some(error) => Err(error.to_string()),
                }
            })
            .unwrap_or_else(|| Err(crate::message::VBA_STOPPED_IN_CALCULATION.to_owned()))
    }

    /// Whether VBA stopped inside a calculation: the stopped macro or event lent nothing free
    /// (or nothing runs that could lend), so an entry is refused, as Excel ignores the typing
    /// (dba1 D1 b), and the desktop turns down external COM calls, which Excel rejects there
    /// (D1 a, dc-kimh9).
    pub fn in_calculation(&self) -> bool {
        self.0.with_lent_session(|_| ()).is_none()
    }
}

#[cfg(test)]
mod template_tests {
    use super::*;
    fn convert(bytes: &[u8], kind: calc_host::SpreadsheetFormat) -> Vec<u8> {
        let doc = calc_doc::open(
            Arc::new(MemorySource::new(bytes.to_vec())),
            &Default::default(),
        )
        .unwrap();
        let mut output = Vec::new();
        calc_doc::write(
            calc_doc::prepare_save(
                &doc.snapshot(),
                &SavePolicy {
                    format: calc_host::SaveFormat::Spreadsheet(kind),
                    ..Default::default()
                },
            )
            .unwrap(),
            &mut output,
        )
        .unwrap();
        output
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bctq__opening_template_creates_unsaved_workbook_while_editing_preserves_file_kind() {
        use calc_host::SpreadsheetFormat as F;
        let template = convert(
            include_bytes!("../../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsx"),
            F::Xltx,
        );
        let mut created = Workbook::open("personal.xltx", template.clone()).unwrap();
        assert_eq!(created.name(), "personal1.xlsx");
        assert!(created.unsaved());
        assert_eq!(created.save_name(), "personal1.xlsx");
        assert_eq!(
            created.host().model().definitions().workbook_name(),
            Some("personal1.xlsx")
        );
        assert!(created.calculated_on_open().is_some());
        let (output, _) = created.save().unwrap();
        assert!(!created.unsaved());
        let reopened = Workbook::open("personal1.xlsx", output).unwrap();
        assert_eq!(reopened.host().loaded().spreadsheet_format(), F::Xlsx);
        assert_eq!(reopened.sheets().len(), created.sheets().len());
        let mut editing = Workbook::open_with_template_mode(
            "personal.xltx",
            template,
            calc_host::WorkBudget::UNLIMITED,
            FileOrigin::Local,
            true,
        )
        .unwrap();
        assert_eq!(editing.name(), "personal.xltx");
        assert!(!editing.unsaved());
        assert_eq!(editing.output_format(), F::Xltx);
        let (saved, _) = editing.save().unwrap();
        assert_eq!(
            Workbook::open("personal.xltx", saved)
                .unwrap()
                .output_format(),
            F::Xlsx
        );
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bctq__macro_template_retains_actual_vba_and_rejects_macro_free_output() {
        use calc_host::SpreadsheetFormat as F;
        let original =
            include_bytes!("../../../crates/calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
        let template = convert(original, F::Xltm);
        let mut book = Workbook::open("macro.xltm", template).unwrap();
        assert_eq!(book.name(), "macro1.xlsm");
        assert!(book.unsaved());
        let source = calc_doc::open(
            Arc::new(MemorySource::new(original.to_vec())),
            &Default::default(),
        )
        .unwrap();
        let (saved, _) = book.save().unwrap();
        let output =
            calc_doc::open(Arc::new(MemorySource::new(saved)), &Default::default()).unwrap();
        for part in source
            .package()
            .parts()
            .iter()
            .filter(|p| p.name().ends_with(".bin"))
        {
            assert_eq!(
                source.package().read_part(part.name()).unwrap(),
                output.package().read_part(part.name()).unwrap()
            );
        }
        for kind in [F::Xlsx, F::Xltx] {
            let save = book
                .begin_ordinary_save(
                    false,
                    &SavePolicy {
                        format: calc_host::SaveFormat::Spreadsheet(kind),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(save.progress(), calc_host::CalculatedSaveProgress::Failed);
            assert!(
                book.finish_ordinary_save(save)
                    .unwrap_err()
                    .contains("would be lost")
            );
        }
    }
}

#[cfg(test)]
#[allow(dead_code)] // The shared fixture kit also serves other test targets.
#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
pub(crate) mod zip_fixture_kit;

#[cfg(test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn browser_clock_open_and_explicit_calculate_preserve_manual_file_caches() {
    use calc_host::ProjectedValue;
    use zip_fixture_kit::{RawEntry, build_zip, parse_zip};
    let original = calc_host::blank_package();
    let archive = parse_zip(&original);
    let value = |book: &Workbook, row| {
        let at = CellKey::new(book.host().sheets()[0].id(), row, 1).unwrap();
        calc_host::project(&book.host(), &ProjectionRequest { cells: vec![at] })
            .unwrap()
            .cells()[0]
            .value()
            .clone()
    };
    let check_calculated = |book: &Workbook, first: Option<f64>, last: Option<f64>| {
        let offset = if book.host().declared_date1904() {
            1462.0
        } else {
            0.0
        };
        let ProjectedValue::Calculated { value: now, .. } = value(book, 1) else {
            panic!("NOW must be calculated: {:?}", value(book, 1));
        };
        let ProjectedValue::Calculated { value: today, .. } = value(book, 2) else {
            panic!("TODAY must be calculated: {:?}", value(book, 2));
        };
        let now = now.as_number().expect("NOW produces a numeric clock value");
        assert_eq!(today.as_number(), Some(now.floor()));
        if let (Some(first), Some(last)) = (first, last) {
            assert!(
                (first.min(last)..=first.max(last)).contains(&(now + offset)),
                "{first} <= {now} + {offset} <= {last}"
            );
        } else {
            assert_eq!(now, 45000.25 - offset);
        }
    };
    // Manual workbooks here opt out of calcOnSave: since dc-oxh8w.66 a manual save recalculates (Excel), and the test is about caches kept.
    for date1904 in [false, true] {
        for manual in [false, true] {
            let entries = archive.entries.iter().map(|part| {
                let payload = part.payload(&original);
                let bytes = if part.method == 0 { payload.to_vec() } else { miniz_oxide::inflate::decompress_to_vec(payload).unwrap() };
                let bytes = match part.name.as_str() {
                    "xl/workbook.xml" => String::from_utf8(bytes).unwrap().replace("<sheets>", &format!("<workbookPr date1904=\"{}\"/><sheets>", u8::from(date1904))).replace("<calcPr", &format!("<calcPr calcMode=\"{}\" calcOnSave=\"{}\"", if manual { "manual" } else { "auto" }, u8::from(!manual))).into_bytes(),
                    "xl/worksheets/sheet1.xml" => String::from_utf8(bytes).unwrap().replace("<sheetData/>", "<sheetData><row r=\"1\"><c r=\"A1\"><f>NOW()</f><v>1.25</v></c></row><row r=\"2\"><c r=\"A2\"><f>TODAY()</f><v>1</v></c></row></sheetData>").into_bytes(),
                    _ => bytes,
                };
                RawEntry::stored(&part.name, &bytes)
            }).collect::<Vec<_>>();
            let bytes = build_zip(&entries);
            let first = dna_formula_ui::web::serial_clock();
            let mut book = Workbook::open("clock.xlsx", bytes).unwrap();
            let last = dna_formula_ui::web::serial_clock();
            assert_eq!(book.host().declared_date1904(), date1904);
            if manual {
                assert!(
                    matches!(value(&book, 1), ProjectedValue::FileCached(cache) if cache.value().to_value().as_number() == Some(1.25))
                );
                let clock = book.host().entry_environment().now;
                let (saved, _) = book.save().unwrap();
                assert_eq!(book.host().entry_environment().now, clock);
                let reopened = Workbook::open("clock.xlsx", saved).unwrap();
                assert!(
                    matches!(value(&reopened, 1), ProjectedValue::FileCached(cache) if cache.value().to_value().as_number() == Some(1.25))
                );
            } else if first.is_some() {
                check_calculated(&book, first, last);
            } else {
                assert!(matches!(value(&book, 1), ProjectedValue::NotModeled { .. }));
            }
            book.session.borrow_mut().set_clock(Some(45000.25));
            let first = dna_formula_ui::web::serial_clock();
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            let last = dna_formula_ui::web::serial_clock();
            check_calculated(&book, first, last);
            let clock = book.host().entry_environment().now;
            let before = value(&book, 1);
            let refused = book.dispatch(SkinIntent::Calculate {
                scope: calc_host::CalcScope::Workbook,
                selection: calc_host::EvalSelection::FormulaEntry,
            });
            assert!(!refused.accepted());
            assert_eq!(book.host().entry_environment().now, clock);
            assert_eq!(value(&book, 1), before);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{server::Server, wire::Request};
    use dna_calc_model::{MacroSecurity, VbaPolicy};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn approval_of_a_held_workbook_uses_the_selected_macro_policy() {
        let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
            name: "Probe",
            kind: calc_doc::SourceModuleKind::Standard,
            source: "Public Sub RunProbe()\n    Range(\"A1\").Value2 = 42\nEnd Sub",
        }]).unwrap();
        for (origin, approve) in [
            (FileOrigin::Local, Request::EnableMacros),
            (FileOrigin::Unknown, Request::UnblockMacros),
        ] {
            for (level, policy) in [
                (MacroSecurity::Off, VbaPolicy::Full),
                (MacroSecurity::Guarded, VbaPolicy::Guarded),
                (MacroSecurity::Unguarded, VbaPolicy::Full),
            ] {
                let mut server = Server::new();
                server.set_open_origin(origin);
                server.execute_current(
                    Request::Open { name: "Approval.xlsm".into() }, Some(bytes.clone()),
                ).reply.unwrap();
                assert!(server.book().grant.is_none());
                server.execute_current(Request::SetMacroSecurity { level }, None).reply.unwrap();
                server.execute_current(approve.clone(), None).reply.unwrap();
                assert_eq!(
                    server.book().grant.as_ref().map(|grant| grant.policy()),
                    Some(policy),
                    "{origin:?} at {level:?}",
                );
            }
        }
    }
}
