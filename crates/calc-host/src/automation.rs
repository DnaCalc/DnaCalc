//! DNA Calc's workbook object-model profile. The projection supplies no member semantics.
//! Worksheet reads use the admitted UserFunctionContext. Events lend their session through a
//! lifetime-scoped loan; commands borrow the application's session for one call. A failed
//! borrow is a typed refusal, and cannot fall through to a different read route.

use crate::{
    HostSession, ModelRoot, ProjectedValue, ProjectionRequest, ReferenceTarget,
    WorkbookEventObserver,
};
use calc_func::{ReferenceHandleError, ReferenceHandles, StoredReference, UserFunctionContext};
use calc_object_model::geometry::{self, AddressOptions, RangeAxis};
use calc_object_model::profile::{
    ApplicationHost,
    values_only::{ValuesOnly, object},
    worksheet_function,
};
use calc_object_model::{
    AutoArray, AutoError, AutoValue, Call, Descriptor, EventSource, Handlers, InvokeKind,
    ObjectKey, ObjectModel, ObjectRef,
};
use calc_value::{
    CalcValue, CellKey, CoreRef, GridArea, ReferenceLike, SheetId, WorksheetErrorCode,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
};

const OWNER: &str = "dc-oxh8w";
type Reply = Result<AutoValue, AutoError>;
mod addin_list;
mod custom_views;
mod recent_files;
mod toolbars;
mod watch_list;
pub use macro_code::macros_of_file;
pub use addin_list::{AddinSource, KnownAddin};
pub use recent_files::RecentFiles;
mod app_members;
mod application;
pub use application::qualified_address;
pub use scheduled::seconds_until;
pub(crate) mod books;
mod registered_macros;
pub use registered_macros::{AddinCommands, CallAddin};
mod scheduled;
mod send_keys;
pub use send_keys::{Sent, SentKey};
pub use calc_object_model::command_bars::{MenuItem as CommandBarMenuItem, PopupMenu as CommandBarPopupMenu};
pub use books::{
    AppCalculate, BookFactory, BookRunner, BookTarget, ChangedCode, MadeBy, Renewed, Told, HostRuntime, PausableMacro, ReadFile, opener_events_enabled, macro_and_book, set_book_factory,
    set_book_read_only,
};

mod cells;
pub(crate) mod clipboard;
mod copy_marks;
pub use crate::automation::clipboard::PageCopy;
pub use crate::automation::find::FindSettings;
pub use crate::runtime::{AppCommand, FeedEvent, MarkedArea, MarkedCopy, MousePointer, RuntimeEvent, Subscription, WrittenCopy};
mod formatting;
pub use formatting::{set_autofit_measurement, with_autofit_measurement};
mod protection;
pub use crate::runtime::{Actor, CallerContext, FileOrigin, Grant, ViewCommand};
mod window;
pub(crate) use protection::{style_formula_hidden, style_locked};
pub(crate) mod advanced_filter;
mod list_rows;
mod autofilter;
mod chart_axes;
mod chart_export;
mod chart_fills;
mod chart_format;
mod chart_labels;
mod chart_sheets;
pub(crate) mod find;
pub(crate) mod formula;
pub(crate) mod custom_xml;
pub(crate) mod sheets_between;
mod workbook_queries;
mod form_design;
pub(crate) mod macro_code;
pub(crate) mod macro_editor;
mod module_text;
pub(crate) mod link_values;
mod local_text;
mod mail_links;
mod more_members;
mod book_settings;
mod themes;
mod query_tables;
mod everyday;
mod small_members;
mod sheet_edit_ranges;
mod table_styles;
pub(crate) mod web_publishing;
mod threads;
mod shape_links;
mod note_shapes;
mod sought_formats;
mod shape_looks;
pub(crate) use shape_looks::two_colours;
mod shape_styles;
mod sparkline_groups;
pub(crate) mod object_clipboard;
mod excel4;
mod mutation;
mod navigation;
mod office_controls;
pub(crate) use office_controls::RibbonState;
mod ownership;
mod header_pictures;
mod pictures;
mod pivot_macros;
mod pivot_calculated_members;
mod pivot_group_members;
mod pivot_cells;
mod pivot_members;
mod pivot_select;
mod plain_facts;
mod pivot_tables;
mod print;
mod print_files;
mod program;
pub use program::{ProgramAutomation, ProgramFiles};
pub use saving::{WorkbookFiles, closing_format};
pub use print::PrintJob;
mod book_facts;
pub(crate) mod information;
pub(crate) mod kept;
mod range_end;
mod range_edits;
mod range_facts;
mod range_rules;
mod chart_groups;
mod axis_details;
mod chart_elements;
mod chart_more;
mod chart_parts;
mod cell_arguments;
mod chart_places;
mod chart_points;
mod chart_settings;
mod chart_shadows;
mod drawing_facts;
mod drawing_objects;
mod active_x;
mod sheet_controls;
pub use sheet_controls::PlacedControl;
pub(crate) mod freeforms;
mod shape_text;
pub(crate) mod chart_layouts;
mod chart_styles;
mod collections;
mod object_sets;
mod scenarios;
pub(crate) mod slicer_objects;
mod built_in_dialogs;
pub(crate) use drawing_facts::{auto_shape_name, name_of_kind};
pub(crate) mod small_objects;
pub(crate) mod sort_object;
mod table_facts;
mod report;
mod report_draw;
mod select;
mod shortcut;
mod saving;
mod sheet_copy;
mod structure;
pub(crate) use chart_sheets::OBJECT_PLACE;
pub(crate) use structure::new_chart_sheet_name;
mod value;

/// The arguments of `Application.InputBox`. An argument the call omits is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct InputBoxQuestion {
    pub prompt: String,
    pub title: Option<String>,
    /// The text the box opens with; a `Range` default is its address.
    pub default: Option<String>,
    /// Points from the left and top of the screen.
    pub position: Option<(f64, f64)>,
    /// The help file and context number.
    pub help: Option<(String, i32)>,
    /// `Type`: the sum of the kinds of value it accepts, 2 (text) when omitted.
    pub type_mask: u16,
}

/// What `Application.InputBox` returns.
#[derive(Clone, Debug)]
pub enum InputBoxAnswer {
    /// Cancel, which VBA gets as False.
    Cancelled,
    Value(AutoValue),
    /// The address of the picked range, with its worksheet.
    Range(String),
}

/// The application supplies access, never a copied value reader. `None` means no admitted
/// worksheet invocation; `Some(Err(..))` must never fall back to the command route.
/// `[Book1]Sheet1!A1` or `'[Book1]Sheet 1'!A1` as the workbook named `own` has it, without its name. `None` where the
/// text does not name that workbook.
fn without_book(text: &str, own: &str) -> Option<String> {
    let (book, rest) = book_in_address(text)?;
    calc_value::workbook_names_equal(&book, own).then_some(rest)
}

/// The workbook that an address such as `'[Book 2]Sheet1'!A1` names, and the address in it.
fn book_in_address(text: &str) -> Option<(String, String)> {
    let text = text.trim_start();
    let (quote, rest) = text.strip_prefix('\'').map_or(("", text), |rest| ("'", rest));
    let (book, rest) = rest.strip_prefix('[')?.split_once(']')?;
    // A structured reference has no sheet after it.
    rest.contains('!').then(|| (book.replace("''", "'"), format!("{quote}{rest}")))
}

pub trait AutomationHost: ApplicationHost {
    /// Whether the code that calls runs at the level Guarded, also where the object model has a level of its own.
    fn runs_guarded(&self) -> bool {
        false
    }

    /// Get a control by its VBA code name on a worksheet owned by this scope.
    fn worksheet_control(&self, _sheet: SheetId, _name: &str) -> Option<Reply> {
        None
    }
    /// Left, top, width and height in points of the running ActiveX control `name` of `sheet`, once code moved or sized it.
    fn moved_control(&self, _sheet: SheetId, _name: &str) -> Option<[f64; 4]> {
        None
    }

    /// The files that `Workbook.Save` and its kin write. `None` where the macro's host has none.
    fn workbook_files(&self) -> Option<&dyn WorkbookFiles> {
        None
    }

    /// `Application.PathSeparator`: a backslash, except where macros name files as Linux does.
    fn path_separator(&self) -> &'static str {
        "\\"
    }

    /// The configured starting directory in the workbook's Windows persona.
    fn default_file_path(&self) -> Option<&str> {
        None
    }

    /// Answer `Application.GetOpenFilename` or `GetSaveAsFilename` with paths in the macro's own file
    /// namespace, Cancel (`None`), or an unavailability or access error.
    fn pick_files(&self, dialog: &calc_object_model::FileDialog) -> Result<Option<Vec<String>>, AutoError> {
        Err(AutoError::NotAvailableHere {
            capability: calc_object_model::descriptor::Need::FileDialog,
            route: Some("DNA Calc desktop"),
            subject: if dialog.save { "_Application.GetSaveAsFilename" } else { "_Application.GetOpenFilename" }.into(),
        })
    }

    /// Whether the person goes on with what `text` says. `accept` is the button that does. `None` where no page
    /// runs the macro. As with a question, the error may be that the answer comes later.
    fn confirm(&self, _text: &str, _accept: &str, _reason: &'static str) -> Option<Result<bool, AutoError>> {
        None
    }

    /// Shows the person a web or mail address that a macro wants to open, and opens it when they agree. `None` where
    /// no page runs the macro. As with a question, the error may be that the answer comes later.
    fn open_address(&self, _address: &str) -> Option<Result<(), AutoError>> {
        None
    }

    /// The sizes `Range.AutoFit` gives the rows or columns of `area`, from a page that measures displayed text:
    /// points for a row, characters for a column. `None` when no page runs the macro. As with a question, the error
    /// may be that the answer comes later.
    fn fit_contents(&self, _area: GridArea, _rows: bool) -> Option<Result<Vec<(u32, f64)>, AutoError>> {
        None
    }

    /// Print or preview sheets, or cells of one, on the page that runs the macro. `begin` raises BeforePrint and says
    /// whether the job goes on. It is called again when a handler of the event waited. `None` when no page runs the macro.
    fn print_sheets(&self, _job: &PrintJob, _begin: &mut dyn FnMut() -> bool) -> Option<Result<(), AutoError>> {
        None
    }

    /// Let the calling macro go on at the local time `time` (a 1900-system serial), which is `seconds` away. As with a
    /// question, the error may be that the run goes on later. `None` when nobody can take the run on: the call then
    /// holds its thread.
    fn wait_until(&self, _time: f64, _seconds: f64) -> Option<Result<(), AutoError>> {
        None
    }

    /// The local date and time, for an application that was given no clock.
    fn local_time(&self) -> Option<f64> {
        None
    }

    /// The date that text stands for in the caller's language.
    fn date_from_text(&self, _text: &str) -> Option<f64> {
        None
    }

    /// Ask the person `Application.InputBox`'s question. An error that is not from the person (the
    /// answer comes later, or nobody can be asked) reaches the caller.
    fn input_box(&self, _question: &InputBoxQuestion) -> Result<InputBoxAnswer, AutoError> {
        Err(AutoError::NotAvailableHere {
            capability: calc_object_model::descriptor::Need::Dialog,
            route: None,
            subject: "_Application.InputBox".into(),
        })
    }

    /// Facilities this application can provide to its object-model callers.
    fn host_profile(&self) -> crate::portability::HostProfile {
        crate::portability::HostProfile::new(crate::portability::HostKind::local())
    }
    /// Run the callback with the currently admitted worksheet invocation, if any.
    fn with_invocation(
        &self,
        call: &mut dyn FnMut(&mut dyn UserFunctionContext) -> Reply,
    ) -> Option<Reply>;
    /// Lend the application session to an Automation command for a read.
    fn with_session(&self, call: &mut dyn FnMut(&HostSession) -> Reply) -> Reply;
    /// A command lends the same session mutably for Automation ingress. Hosts that only
    /// expose reads explicitly refuse writes until they supply this callback.
    fn with_session_mut(&self, _call: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        Err(AutoError::not_modelled(
            "Automation mutable command session",
            "dc-oxh8w",
        ))
    }
    /// The desktop uses this metadata notification to name sheets for the native C API too.
    fn context_changed(&self, _session: &HostSession) {}
}

/// Return the typed refusal used when an Automation call cannot borrow the session.
pub fn busy() -> AutoError {
    AutoError::not_modelled("Automation session is busy", OWNER)
}

scoped_tls_hkt::scoped_thread_local!(static SHAPE_CALLER: for<'a> &'a str);
scoped_tls_hkt::scoped_thread_local!(
    static VALUE_OBSERVATION: for<'a> &'a Cell<Option<std::num::NonZeroU32>>
);

/// The session loan the running event or macro holds for `model`, if any.
fn event_loan<T>(
    model: &WorkbookAutomation,
    use_loan: impl FnOnce(&dyn EventSession) -> T,
) -> Option<T> {
    model.runtime().call_stack.with_loan(model, use_loan)
}

/// A workbook session lent to a running event or macro ([`crate::runtime::call_stack::CallStack`]).
pub(crate) trait EventSession {
    fn read(&self, call: &mut dyn FnMut(&HostSession, bool) -> Reply) -> Reply;
    fn write(&self, call: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply;
}
struct EventLoan<'a>(RefCell<&'a mut HostSession>, bool);
impl EventSession for EventLoan<'_> {
    fn read(&self, call: &mut dyn FnMut(&HostSession, bool) -> Reply) -> Reply {
        let session = self.0.try_borrow().map_err(|_| busy())?;
        call(&session, self.1)
    }
    fn write(&self, call: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        let mut session = self.0.try_borrow_mut().map_err(|_| busy())?;
        call(&mut session)
    }
}

/// Which workbook one automation scope speaks for: the name it holds in the runtime's scope table.
#[derive(Clone)]
struct Scope {
    /// Names the session's workbook to the runtime's scope table.
    identity: Rc<()>,
    workbook: u64,
    from_session: bool,
}

/// What the runtime keeps of one workbook's model for every scope to read (a worksheet-function invocation has
/// no session to read it from); refreshed whenever a session reports in. Lives in the book's [`BookState`].
struct BookView {
    model: Arc<ModelRoot>,
    formats: value::Formats,
    references: Rc<dyn ReferenceHandles>,
    workbook: u64,
    /// The sheets that are chart sheets (dc-oxh8w.23); the rest of a workbook's sheets are worksheets.
    chart_sheets: Rc<Vec<SheetId>>,
    dialog_sheets: Rc<Vec<SheetId>>,
    macro_sheets: Rc<Vec<SheetId>>,
    /// Each chart sheet's chart part.
    chart_parts: Rc<Vec<(SheetId, String)>>,
    document_properties: crate::state::LaterProperties,
}

/// The macro sheets of a workbook, which `Worksheets` leaves out.
fn macro_sheets(host: &crate::HostState) -> Vec<SheetId> {
    let own = |id: &SheetId| host.loaded().sheet(*id).is_some_and(|sheet| sheet.is_macro_sheet());
    host.model().sheets().iter().map(|sheet| sheet.id()).filter(own).collect()
}

/// The sheets of the workbook that open as `kind` (`chart sheet` or `dialog sheet`): a chart sheet is the model's
/// sheet kind (a loaded one and one a macro made), a dialog sheet a preserved part.
fn sheet_kinds(host: &crate::HostState, kind: &str) -> Vec<SheetId> {
    if kind == "chart sheet" {
        return host
            .model()
            .sheets()
            .iter()
            .filter(|sheet| sheet.kind() == calc_doc_model::SheetKind::Chart)
            .map(|sheet| sheet.id())
            .collect();
    }
    host.loaded()
        .sheets()
        .iter()
        .filter(|sheet| sheet.preserved_kind() == Some(kind))
        .map(|sheet| sheet.id())
        .collect()
}

/// The chart part of each chart sheet that has one.
fn chart_parts(host: &crate::HostState) -> Vec<(SheetId, String)> {
    sheet_kinds(host, "chart sheet")
        .into_iter()
        .filter_map(|id| {
            host.model()
                .definitions()
                .charts(id)
                .first()
                .map(|chart| (id, chart.part.clone()))
        })
        .collect()
}

/// Construct once per application. `observer` attaches the session's existing event source;
/// `context_changed` updates file identity and selection even with EnableEvents=False.
pub struct WorkbookAutomation {
    /// The runtime whose open workbooks this one sees. Weak: the runtime owns the runners that own
    /// this workbook's session, so a strong reference would be a cycle.
    runtime: std::rc::Weak<HostRuntime>,
    policy: calc_object_model::policy::PolicyChecker,
    host: Rc<dyn AutomationHost>,
    fallback: ValuesOnly<Rc<dyn AutomationHost>>,
    handlers: &'static Handlers<Self>,
    scope: RefCell<Option<Scope>>,
    /// The shape whose look `Shape.PickUp` took for `Shape.Apply`.
    picked_up: RefCell<Option<Box<calc_doc_model::Shape>>>,
    /// Tracker identities are interned. Every acquired wrapper owns one reference; views own
    /// their own acquisition too. The model drops its lease when the projection releases it.
    /// The leases live in the runtime's one table (HOST_LAYERS 5.4); this is the workbook they are held for.
    lease_owner: std::cell::Cell<Option<u64>>,
    /// Who this scope speaks for (HOST_LAYERS 5.4 `CallerContext`): a COM client by default, a VBA project when set.
    actor: std::cell::Cell<Actor>,
    /// The rest of the scope's `CallerContext`: the grant and the invocation. The checker's level reads `level`.
    grant: std::cell::Cell<crate::runtime::Grant>,
    invocation: std::cell::Cell<Option<CellKey>>,
    level: Rc<std::cell::Cell<calc_object_model::policy::MacroSecurity>>,
}

/// What the runtime keeps for one open workbook, whichever scope (COM client, VBA project) asks (HOST_LAYERS 5.4).
#[derive(Default)]
pub(super) struct BookState {
    /// The rows an in-place `AdvancedFilter` hid, by sheet, with the sheet's row and column insertions and deletions
    /// counted then (dc-hduqd): FilterMode and ShowAllData read it; a structural edit since drops it.
    in_place: HashMap<SheetId, (usize, std::collections::BTreeSet<u32>)>,
    /// The last Consolidate on each sheet: XlConsolidationFunction, the sources, and whether the top row, the left column
    /// and links were asked for.
    consolidated: HashMap<SheetId, (i32, Vec<String>, [bool; 3])>,
    /// Stable handles for `ObjectKey::Style { index }`: each entry is `(xf_id, folded_name)` so
    /// deleting an earlier style neither shifts live handles nor aliases a deleted handle.
    style_handles: Vec<(u32, String)>,
    /// The workbook's file name (`Workbook.FullName`): one value for every scope, set by Save As and by the session.
    full_name: String,
    /// How many caches `PivotCaches.Create` has given out, and which cache of the workbook each became (dc-2y7n7.1).
    pivot_records: u32,
    pivot_caches: HashMap<u32, u32>,
    /// An add-in workbook remains available by name without appearing in the visible workbook list.
    is_addin_package: bool,
    /// An Automation override of the package's initial workbook presentation.
    is_addin_override: Option<bool>,
    /// The active cell the workbook's session last reported.
    active: Option<CellKey>,
    /// The model, formats and sheet kinds the workbook's session last reported.
    view: Option<Rc<BookView>>,
}

pub(super) struct RangeLeases {
    count: usize,
    references: Rc<dyn ReferenceHandles>,
    reference: StoredReference,
}
impl Drop for RangeLeases {
    /// A lease table that goes away (its runtime, or the workbook it was held for) gives every held
    /// lease back to the session's reference tracker.
    fn drop(&mut self) {
        for _ in 0..self.count {
            self.references.release(&self.reference);
        }
    }
}

enum Access<'a> {
    Invocation(&'a mut dyn UserFunctionContext),
    Session(&'a HostSession, bool),
}

/// `Range("NoSuchName")` fails as a member, a text that is no name as an argument (Excel 16.0.20729: `Range("A1;B2")`).
fn no_range(text: &str) -> AutoError {
    let name = text.chars().all(|c| c.is_alphanumeric() || "_.:\\?!'$ ".contains(c));
    AutoError::excel(1004, if name { "" } else { "Application-defined or object-defined error" })
}

impl WorkbookAutomation {
    /// Run a shape's assigned macro with its name as Application.Caller.
    pub fn with_shape_caller<T>(name: &str, call: impl FnOnce() -> T) -> T {
        SHAPE_CALLER.set(name, call)
    }

    /// Build a workbook Automation profile with the default member policy.
    pub fn new(host: Rc<dyn AutomationHost>) -> Self {
        Self::with_policy(host, Default::default())
    }

    /// Build a workbook Automation profile that joins `runtime` instead of the thread's default one.
    pub fn with_runtime(host: Rc<dyn AutomationHost>, runtime: &Rc<HostRuntime>) -> Self {
        let mut automation = Self::with_policy(host, Default::default());
        automation.runtime = Rc::downgrade(runtime);
        automation
    }

    /// A scope of `runtime`'s workbook that speaks as `context` (HOST_LAYERS 5.4, dc-s5etu): its actor, its grant
    /// (the checker enforces the grant's effective level, so a downloaded file stays Guarded) and the cell it is
    /// calculating for. Two scopes of one runtime with different grants do not share reach.
    pub fn with_caller(host: Rc<dyn AutomationHost>, runtime: &Rc<HostRuntime>, context: crate::runtime::CallerContext) -> Self {
        let level = Rc::new(std::cell::Cell::new(context.grant.effective()));
        let checker = calc_object_model::policy::PolicyChecker::new(
            {
                let level = level.clone();
                move || level.get()
            },
            |_| {},
        );
        let mut automation = Self::with_policy(host, checker);
        automation.runtime = Rc::downgrade(runtime);
        automation.level = level;
        automation.set_context(context);
        automation
    }
    /// This scope's caller context.
    pub fn context(&self) -> crate::runtime::CallerContext {
        crate::runtime::CallerContext { actor: self.actor.get(), grant: self.grant.get(), invocation: self.invocation.get() }
    }
    /// Replace the scope's caller context. The enforced level follows the grant for a scope made by `with_caller`.
    pub fn set_context(&self, context: crate::runtime::CallerContext) {
        self.actor.set(context.actor);
        self.grant.set(context.grant);
        self.invocation.set(context.invocation);
        self.level.set(context.grant.effective());
    }

    /// The runtime this workbook joined; the thread's default one when that runtime has been dropped.
    pub fn runtime(&self) -> Rc<HostRuntime> {
        self.runtime
            .upgrade()
            .unwrap_or_else(HostRuntime::thread_default)
    }

    /// Build a workbook Automation profile with an explicit member policy.
    pub fn with_policy(
        host: Rc<dyn AutomationHost>,
        policy: calc_object_model::policy::PolicyChecker,
    ) -> Self {
        let profile = host.host_profile();
        let policy = policy.with_default_provisions(move |need| profile.provision(need));
        let fallback = ValuesOnly::new(host.clone());
        Self {
            runtime: Rc::downgrade(&HostRuntime::thread_default()),
            handlers: Self::member_table(fallback.handlers()),
            fallback,
            policy,
            host,
            scope: RefCell::new(None),
            picked_up: RefCell::new(None),
            lease_owner: std::cell::Cell::new(None),
            actor: std::cell::Cell::new(Actor::Face),
            grant: std::cell::Cell::new(crate::runtime::Grant::default()),
            invocation: std::cell::Cell::new(None),
            level: Rc::new(std::cell::Cell::new(calc_object_model::policy::MacroSecurity::Unguarded)),
        }
    }
    /// The members this profile answers. They are the same for every workbook, so they are looked up in the descriptor
    /// once for the program: each open workbook has a profile of its own, and so has each project.
    fn member_table(fallback: &Handlers<ValuesOnly<Rc<dyn AutomationHost>>>) -> &'static Handlers<Self> {
        static TABLE: std::sync::OnceLock<Handlers<WorkbookAutomation>> = std::sync::OnceLock::new();
        TABLE.get_or_init(|| Self::register_members(fallback))
    }
    fn register_members(fallback: &Handlers<ValuesOnly<Rc<dyn AutomationHost>>>) -> Handlers<Self> {
        let mut handlers = Handlers::new();
        handlers.on(
            "Application",
            "Range",
            InvokeKind::Get,
            Self::application_range,
        );
        handlers.on("Application", "Caller", InvokeKind::Get, Self::caller);
        handlers.on("Application", "ThisCell", InvokeKind::Get, Self::this_cell);
        handlers.on(
            "Application",
            "ThisWorkbook",
            InvokeKind::Get,
            Self::current_book,
        );
        handlers.on(
            "Application",
            "ActiveSheet",
            InvokeKind::Get,
            Self::app_active_sheet,
        );
        handlers.on(
            "Application",
            "Worksheets",
            InvokeKind::Get,
            Self::app_worksheets,
        );
        handlers.on("Application", "Sheets", InvokeKind::Get, Self::app_sheets);
        handlers.on("Application", "Names", InvokeKind::Get, Self::app_names);
        handlers.on("Application", "Cells", InvokeKind::Get, Self::app_cells);
        handlers.on(
            "Application",
            "ActiveChart",
            InvokeKind::Get,
            Self::app_active_chart,
        );
        handlers.on(
            "Application",
            "Selection",
            InvokeKind::Get,
            Self::app_selection,
        );
        handlers.on(
            "Application",
            "ActiveCell",
            InvokeKind::Get,
            Self::app_active_cell,
        );
        handlers.on(
            "Application",
            "Volatile",
            InvokeKind::Method,
            Self::app_volatile,
        );
        handlers.on("Application", "Workbooks", InvokeKind::Get, Self::delegate);
        handlers.on("Application", "EnableEvents", InvokeKind::Get, Self::events);
        handlers.on("Application", "Run", InvokeKind::Method, Self::application_run);
        handlers.on("Workbooks", "Application", InvokeKind::Get, Self::delegate);
        handlers.on("Workbooks", "Parent", InvokeKind::Get, Self::delegate);
        handlers.on("Workbook", "Name", InvokeKind::Get, Self::workbook_name);
        handlers.on("Workbook", "FullName", InvokeKind::Get, Self::full_name);
        handlers.on("Workbook", "Path", InvokeKind::Get, Self::path);
        handlers.on("Workbook", "LinkSources", InvokeKind::Method, Self::link_sources);
        handlers.on("Workbook", "ChangeLink", InvokeKind::Method, Self::change_link);
        handlers.on(
            "Workbook",
            "ActiveSheet",
            InvokeKind::Get,
            Self::get_active_sheet,
        );
        handlers.on(
            "Workbook",
            "ActiveChart",
            InvokeKind::Get,
            Self::own_active_chart,
        );
        handlers.on("Workbook", "Application", InvokeKind::Get, Self::delegate);
        handlers.on("Workbook", "Parent", InvokeKind::Get, Self::delegate);
        handlers.on("Worksheet", "Name", InvokeKind::Get, Self::worksheet_name);
        handlers.on("DialogSheet", "Name", InvokeKind::Get, Self::worksheet_name);
        handlers.on("Worksheet", "Application", InvokeKind::Get, Self::delegate);
        handlers.on("Worksheet", "Parent", InvokeKind::Get, Self::current_book);
        handlers.on("Window", "Parent", InvokeKind::Get, Self::current_book);
        handlers.on("Range", "Value", InvokeKind::Get, Self::range_value);
        handlers.on("Range", "Value2", InvokeKind::Get, Self::range_value2);
        handlers.on("Range", "Table", InvokeKind::Method, Self::range_table);
        handlers.on("Range", "GoalSeek", InvokeKind::Method, Self::range_goal_seek);
        handlers.on("Range", "Address", InvokeKind::Get, Self::range_address);
        handlers.on("Range", "Row", InvokeKind::Get, Self::range_row);
        handlers.on("Range", "Column", InvokeKind::Get, Self::range_column);
        handlers.on("Range", "Count", InvokeKind::Get, Self::range_count);
        handlers.on("Range", "Rows", InvokeKind::Get, Self::range_rows);
        handlers.on("Range", "Columns", InvokeKind::Get, Self::range_columns);
        handlers.on("Range", "Worksheet", InvokeKind::Get, Self::range_sheet);
        handlers.on(
            "Range",
            "Application",
            InvokeKind::Get,
            Self::range_application,
        );
        handlers.on("Range", "Parent", InvokeKind::Get, Self::range_sheet);
        handlers.on("Application", "Union", InvokeKind::Method, Self::union);
        handlers.on("Application", "Intersect", InvokeKind::Method, Self::intersect);
        worksheet_function::register(
            &mut handlers,
            Self::worksheet_functions,
            Self::fallback_member,
            Self::fallback_member,
        );
        Self::register_navigation(&mut handlers);
        Self::register_select(&mut handlers);
        Self::register_mutation(&mut handlers);
        Self::register_structure(&mut handlers);
        Self::register_chart_sheets(&mut handlers);
        Self::register_sheet_copy(&mut handlers);
        Self::register_cells(&mut handlers);
        Self::register_formula(&mut handlers);
        Self::register_find(&mut handlers);
        Self::register_advanced_filter(&mut handlers);
        Self::register_list_rows(&mut handlers);
        Self::register_autofilter(&mut handlers);
        Self::register_range_end(&mut handlers);
        Self::register_range_facts(&mut handlers);
        Self::register_range_edits(&mut handlers);
        Self::register_range_rules(&mut handlers);
        Self::register_small_objects(&mut handlers);
        Self::register_drawing_facts(&mut handlers);
        Self::register_pictures(&mut handlers);
        Self::register_header_pictures(&mut handlers);
        Self::register_built_in_dialogs(&mut handlers);
        Self::register_chart_parts(&mut handlers);
        Self::register_chart_elements(&mut handlers);
        Self::register_chart_shadows(&mut handlers);
        Self::register_axis_details(&mut handlers);
        Self::register_chart_more(&mut handlers);
        Self::register_chart_groups(&mut handlers);
        Self::register_chart_points(&mut handlers);
        Self::register_chart_settings(&mut handlers);
        Self::register_chart_places(&mut handlers);
        Self::register_saving(&mut handlers);
        Self::register_sort_object(&mut handlers);
        Self::register_table_facts(&mut handlers);
        Self::register_kept(&mut handlers);
        Self::register_print_files(&mut handlers);
        Self::register_addin_list(&mut handlers);
        Self::register_recent_files(&mut handlers);
        Self::register_toolbars(&mut handlers);
        Self::register_watch_list(&mut handlers);
        Self::register_custom_views(&mut handlers);
        Self::register_app_members(&mut handlers);
        Self::register_more_members(&mut handlers);
        Self::register_plain_facts(&mut handlers);
        Self::register_mail_links(&mut handlers);
        Self::register_link_values(&mut handlers);
        Self::register_book_settings(&mut handlers);
        Self::register_themes(&mut handlers);
        Self::register_query_tables(&mut handlers);
        Self::register_sparklines(&mut handlers);
        Self::register_shape_looks(&mut handlers);
        Self::register_shape_styles(&mut handlers);
        Self::register_everyday(&mut handlers);
        Self::register_small_members(&mut handlers);
        Self::register_sheet_edit_ranges(&mut handlers);
        Self::register_table_styles(&mut handlers);
        Self::register_web_publishing(&mut handlers);
        Self::register_threads(&mut handlers);
        Self::register_drawing_objects(&mut handlers);
        Self::register_active_x(&mut handlers);
        Self::register_sheet_controls(&mut handlers);
        Self::register_chart_layouts(&mut handlers);
        Self::register_chart_styles(&mut handlers);
        Self::register_object_sets(&mut handlers);
        Self::register_collections(&mut handlers);
        Self::register_scenarios(&mut handlers);
        Self::register_slicer_objects(&mut handlers);
        Self::register_freeforms(&mut handlers);
        Self::register_shape_text(&mut handlers);
        Self::register_shape_links(&mut handlers);
        Self::register_sought_formats(&mut handlers);
        Self::register_object_clipboard(&mut handlers);
        Self::register_excel4(&mut handlers);
        Self::register_book_facts(&mut handlers);
        Self::register_clipboard(&mut handlers);
        Self::register_application(&mut handlers);
        Self::register_books(&mut handlers);
        Self::register_protection(&mut handlers);
        Self::register_formatting(&mut handlers);
        // Report objects register where the committed descriptor describes them (dc-piw0).
        let _ = Self::register_report(&mut handlers);
        Self::register_pivot_tables(&mut handlers);
        Self::register_pivot_macros(&mut handlers);
        Self::register_custom_xml(&mut handlers);
        Self::register_workbook_queries(&mut handlers);
        Self::register_macro_code(&mut handlers);
        Self::register_send_keys(&mut handlers);
        // Printing registers likewise (dc-oxh8w.8).
        let _ = Self::register_print(&mut handlers);
        let _ = Self::register_window(&mut handlers);
        handlers.on(
            "Application",
            "EnableEvents",
            InvokeKind::Put,
            Self::put_events,
        );
        Self::register_ownership(&mut handlers, fallback);
        handlers
    }
    /// Read the workbook profile's registered member handlers.
    pub fn handlers(&self) -> &Handlers<Self> {
        self.handlers
    }
    /// The workbook profile includes values-only fallback members.
    pub fn coverage(&self) -> String {
        self.handlers
            .coverage("workbook", &self.fallback.handlers().implemented())
    }
    fn worksheet_functions(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let dates = self.dates_of_active_book();
        self.with_access(|access| {
            // File add-ins can pass a range from another open workbook. Its
            // session supplies the worksheet function's reference services.
            if matches!(access, Access::Session(..)) {
                let range = call.args.iter().find_map(|value| match value {
                    AutoValue::Object(ObjectRef {
                        key: ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. },
                        ..
                    }) => Some(held),
                    _ => None,
                });
                if let Some(result) = range.and_then(|held| self.range_book_call(held, target, call)) {
                    return result;
                }
            }
            let access = RefCell::new(access);
            // Index, Offset and the like give a Range, not its values. (dc-jiaqa)
            let given = RefCell::new(None);
            let keep = |result: Result<CalcValue, AutoError>| {
                result.map(|value| match value.as_reference() {
                    Some(reference) => {
                        *given.borrow_mut() = Some(reference.clone());
                        CalcValue::empty()
                    }
                    None => value,
                })
            };
            let reply = worksheet_function::dispatch(
                call,
                |value| match value {
                    AutoValue::Object(ObjectRef {
                        key:
                            ObjectKey::Range(held)
                            | ObjectKey::RangeView {
                                reference: held, ..
                            },
                        ..
                    }) => self
                        .resolve(&mut access.borrow_mut(), held)
                        .map(CalcValue::reference),
                    _ => worksheet_function::to_calc(value),
                },
                |name, args| keep(match &mut *access.borrow_mut() {
                    Access::Invocation(context) => {
                        context.worksheet_function(name, args).map_err(|why| {
                            AutoError::not_modelled(
                                format!("WorksheetFunction.{}: {why}", call.member.name),
                                "dc-oxh8w",
                            )
                        })
                    }
                    Access::Session(session, strict) => {
                        let target = calc_func::catalogue()
                            .resolve_surface(calc_func::Notation::Call, name)
                            .map_err(|_| AutoError::not_modelled(call.label(), "dc-oxh8w"))?;
                        let args = args
                            .iter()
                            .enumerate()
                            .map(|(i, v)| {
                                if target.parameter_class(i)
                                    == Some(calc_func::ParameterClass::Value)
                                {
                                    if let Some(r) = v.as_reference() {
                                        if r.area_count() != 1 || r.areas()[0].cell_count() != 1 {
                                            return Err(AutoError::not_modelled(
                                                "WorksheetFunction scalar Range argument",
                                                "dc-1nbp.6",
                                            ));
                                        }
                                        return read_session(session, r.areas()[0], *strict);
                                    }
                                }
                                Ok(v.clone())
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        function_on(session, *strict, target, name, &args, None, dates)
                    }
                }),
            );
            match given.into_inner() {
                Some(reference) if reply.is_ok() => self.acquire(&mut access.into_inner(), &reference, RangeAxis::Cells),
                _ => reply,
            }
        })
    }
    /// How the active workbook counts dates, where that is another workbook: `WorksheetFunction` counts them so.
    fn dates_of_active_book(&self) -> Option<calc_func::locale::DateSystem> {
        let runtime = self.runtime();
        let books = runtime.open_beside(None);
        if books.len() < 2 {
            return None;
        }
        let own = self.workbook_identity().ok()?;
        let active = self.active_book_id(own).ok().filter(|active| *active != own)?;
        books.iter().find(|book| book.id == active)?.look(|session| session.host().entry_environment().date_system)
    }
    /// Create a session observer that forwards workbook events to `events`.
    pub fn observer(self: &Rc<Self>, events: Rc<dyn EventSource>) -> Rc<dyn WorkbookEventObserver> {
        Rc::new(AutomationObserver { model: self.clone(), events, from_start: Cell::new(false), open_told: Cell::new(false) })
    }

    /// As [`Self::observer`], for a workbook that is being made: `events` hears NewWorkbook too, once.
    pub fn observer_from_start(self: &Rc<Self>, events: Rc<dyn EventSource>) -> Rc<dyn WorkbookEventObserver> {
        Rc::new(AutomationObserver { model: self.clone(), events, from_start: Cell::new(true), open_told: Cell::new(false) })
    }

    /// As [`Self::observer`], for a workbook that `events` was told of with [`Self::announce`]. The session tells of
    /// its opening once more, when the macros of its file have started.
    pub fn observer_after_open(self: &Rc<Self>, events: Rc<dyn EventSource>) -> Rc<dyn WorkbookEventObserver> {
        Rc::new(AutomationObserver { model: self.clone(), events, from_start: Cell::new(false), open_told: Cell::new(true) })
    }

    /// Tell `events` that this workbook is open now: Excel's `WorkbookOpen` for a file, and `NewWorkbook` for one that has none.
    pub fn announce(self: &Rc<Self>, session: &mut HostSession, events: &dyn EventSource) -> Result<(), AutoError> {
        let event = if session.file_full_name().contains(['/', '\\']) { "WorkbookOpen" } else { "NewWorkbook" };
        self.with_event_session(session, false, || {
            events.raise(&self.application(), "AppEvents", event, &[AutoValue::Object(self.workbook_object()?)])
        })
    }

    /// Tell `observer` that this workbook and its window are the active ones, when a person opened it or made it new.
    pub fn announce_active(&self, session: &mut HostSession, observer: &dyn WorkbookEventObserver) -> Result<(), String> {
        let window = self.runtime().windows.active(self.workbook_identity().map_err(|why| why.description())?);
        let book = observer.document_event(session, &crate::DocumentEvent::WorkbookActivation { active: true, told: true }, &mut false);
        let window = crate::DocumentEvent::WindowActivation { window, active: true, told: true };
        book.and(observer.document_event(session, &window, &mut false))
    }

    /// The answer of this workbook to a member of one of its objects.
    fn answer(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let valued = self.with_cell_values(target, call)?;
        let call = valued.as_ref().unwrap_or(call);
        if let Some(answer) = self.sought_member(target, call) {
            return answer;
        }
        if let Some(answer) = self.note_member(target, call) {
            return answer;
        }
        if let Some(answer) = self.shapes_part_member(target, call).or_else(|| self.several_member(target, call)) {
            return answer;
        }
        if let Some(answer) = self.old_look_member(target, call) {
            return answer;
        }
        if let Some(answer) = self.shape_link_member(target, call) {
            return answer;
        }
        if let Some(answer) = self.chart_shadow_member(target, call).or_else(|| self.chart_fill_member(target, call)).or_else(|| self.chart_element_member(target, call)) {
            return answer;
        }
        if let Some(handler) = self.handlers.get(call.interface, call.member) {
            handler(self, target, call)
        } else {
            self.fallback_member(target, call)
        }
    }

    /// Forward this workbook's ordinary session events to the application's VBA subscribers.
    pub fn application_event_source(self: &Rc<Self>) -> Rc<dyn WorkbookEventObserver> {
        Rc::new(ApplicationEventSource(self.clone()))
    }
    /// Lend `session` synchronously for a VBA document event callback. When
    /// `strict_file_provenance` is true (file projects, dc-snz.15), reading a cached
    /// or uncertified cell refuses explicitly so VBA `On Error` cannot hide it.
    pub fn with_event_session<T>(
        self: &Rc<Self>,
        session: &mut HostSession,
        strict_file_provenance: bool,
        call: impl FnOnce() -> T,
    ) -> T {
        let runtime = self.runtime();
        let _cancel_key_scope = runtime.app.cancel_key_scope();
        self.context_changed(session);
        let loan = EventLoan(RefCell::new(session), strict_file_provenance);
        // Changed macros that run beside the project they come from: what they ask of the application is about this loan.
        if let Ok(own) = self.workbook_identity() && runtime.runs_beside(own) {
            let handle: Rc<dyn crate::runtime::BookHandle> = self.clone();
            return runtime.standing_in(own, &handle, || runtime.call_stack.lend(self, &loan, call));
        }
        runtime.call_stack.lend(self, &loan, call)
    }
    /// Whether this workbook's session is lent to a running macro or event, so other workbooks'
    /// macros reach it through that loan.
    pub fn is_lent(&self) -> bool {
        event_loan(self, |_| ()).is_some()
    }
    /// Run `call` on the session a running macro or event lent this workbook ([`Self::is_lent`]):
    /// `None` when nothing is lent or the loan is in use (VBA stopped inside a calculation or a
    /// write). While VBA is stopped in the debugger the host takes the person's entries this way
    /// (dc-dkxbo).
    pub fn with_lent_session<T>(&self, call: impl FnOnce(&mut HostSession) -> T) -> Option<T> {
        let mut call = Some(call);
        let mut value = None;
        crate::runtime::BookHandle::with_loaned_session(self, &mut |session| {
            if let Some(call) = call.take() {
                value = Some(call(session));
            }
            Ok(())
        })?
        .ok()?;
        value
    }
    /// The workbook's active window: the `Wn` of `Workbook_WindowActivate`.
    pub fn active_window_object(&self) -> Result<ObjectRef, AutoError> {
        let workbook = self.workbook_identity()?;
        self.workbook_window_object(self.runtime().windows.active(workbook))
    }
    /// The window of this workbook with the given WindowNumber.
    pub fn workbook_window_object(&self, number: u32) -> Result<ObjectRef, AutoError> {
        let workbook = self.workbook_identity()?;
        Ok(object("Window", ObjectKey::BookWindow { workbook, number }))
    }
    /// The workbook object identity for the current scope.
    pub fn workbook_object(&self) -> Result<ObjectRef, AutoError> {
        let meta = self.metadata()?;
        Ok(object("Workbook", ObjectKey::Workbook(meta.workbook)))
    }
    /// Match an explicit macro workbook qualifier against the current workbook identity.
    pub fn matches_workbook_name(&self, name: &str) -> Result<bool, AutoError> {
        let meta = self.metadata()?;
        Ok(!name.is_empty()
            && (calc_value::workbook_names_equal(&self.book_full_name(&meta), name)
                || calc_value::workbook_names_equal(book_name(&self.book_full_name(&meta)), name)))
    }
    /// The macro a file assigns to a button or shape, with this workbook's name in place of `[0]`, as Excel shows it.
    pub fn shown_assignment(&self, stored: &str) -> String {
        let book = self.metadata().map(|meta| book_name(&self.book_full_name(&meta)).to_owned());
        book.map_or_else(|_| stored.to_owned(), |book| drawing_facts::shown_macro(Some(stored), &book))
    }
    /// The worksheet object identity for `sheet` in the current snapshot.
    pub fn worksheet_object(&self, sheet: SheetId) -> Result<ObjectRef, AutoError> {
        let meta = self.metadata()?;
        sheet_name(&meta, sheet)?;
        Ok(object(
            "Worksheet",
            ObjectKey::Worksheet {
                workbook: meta.workbook,
                sheet,
            },
        ))
    }
    /// The object identity and interface for a workbook tab.
    pub fn sheet_object(&self, sheet: SheetId) -> Result<ObjectRef, AutoError> {
        let meta = self.metadata()?;
        sheet_name(&meta, sheet)?;
        match Self::project_sheet(&meta, sheet)? {
            AutoValue::Object(obj) => Ok(obj),
            _ => unreachable!("a workbook tab projects to an object"),
        }
    }
    /// Acquire a tracked Range identity for an event Target on `session`.
    pub fn acquire_event_range(
        &self,
        session: &HostSession,
        reference: &ReferenceLike,
    ) -> Result<ObjectRef, AutoError> {
        self.context_changed(session);
        match self.acquire(
            &mut Access::Session(session, false),
            reference,
            RangeAxis::Cells,
        )? {
            AutoValue::Object(obj) => Ok(obj),
            _ => unreachable!("acquire always returns an Object"),
        }
    }
    /// Seed the workbook view from a `HostState` before a `HostSession` installs the handler.
    pub fn context_changed_from_host(&self, host: &crate::HostState, full_name: &str) {
        self.context_changed_from_host_in(host, full_name, None);
    }
    /// [`Self::context_changed_from_host`] joining workbook `bound` of this runtime (the identity
    /// [`HostRuntime::adopt`] issued for the session) instead of making a new one (dc-uhw52).
    pub fn context_changed_from_host_in(&self, host: &crate::HostState, full_name: &str, bound: Option<u64>) {
        let previous = self.scope.borrow().clone();
        let (workbook, identity) = match previous.as_ref() {
            Some(old) => (old.workbook, old.identity.clone()),
            None => {
                let identity = Rc::new(());
                let runtime = self.runtime();
                match bound.filter(|id| runtime.join_existing_scope(*id)) {
                    Some(id) => (id, identity),
                    None => (runtime.join_scope(&identity), identity),
                }
            }
        };
        let active = host
            .loaded()
            .active_sheet()
            .or_else(|| host.sheets().first().map(|s| s.id()))
            .and_then(|sheet| CellKey::new(sheet, 1, 1).ok());
        let view = Rc::new(BookView {
            model: host.model().clone(),
            formats: value::Formats::new(host),
            references: host.reference_view(),
            workbook,
            chart_sheets: Rc::new(sheet_kinds(host, "chart sheet")),
            dialog_sheets: Rc::new(sheet_kinds(host, "dialog sheet")),
            macro_sheets: Rc::new(macro_sheets(host)),
            chart_parts: Rc::new(chart_parts(host)),
            document_properties: host.document_properties_later(),
        });
        self.runtime().with_book(workbook, |book| {
            book.full_name = full_name.to_owned();
            book.is_addin_package = host.loaded().spreadsheet_format() == crate::SpreadsheetFormat::Xlam;
            book.active = active;
            book.view = Some(view);
        });
        *self.scope.borrow_mut() = Some(Scope { identity, workbook, from_session: false });
    }
    /// Update the workbook's file identity (e.g. Save As) without replacing workbook identity.
    pub fn set_full_name(&self, full_name: &str) {
        let previous = self.scope.borrow().clone();
        if let Some(old) = previous {
            self.runtime()
                .with_book(old.workbook, |book| book.full_name = full_name.to_owned());
        }
    }
    /// Refresh the workbook identity and selection used by the Automation profile.
    pub fn context_changed(&self, session: &HostSession) {
        // EnableEvents, like ScreenUpdating, is the runtime's cell: one value, whoever sets it.
        session.share_events_switch(self.runtime().app.enable_events.clone());
        let identity = session.events_identity();
        // The session's ScreenUpdating is the runtime's cell: one value, whoever sets it.
        session.share_screen_updating(self.runtime().app.screen_updating.clone());
        session.share_multithreaded(self.runtime().app.multithreaded.clone());
        session.share_table_typing(self.runtime().app.table_typing.clone());
        session.share_default_file_path(self.runtime().app.default_file_path.clone());
        let previous = self.scope.borrow().clone();
        let same_workbook = matches!(
            previous.as_ref(),
            Some(old) if Rc::ptr_eq(&old.identity, &identity) || !old.from_session
        );
        let workbook = if same_workbook {
            let workbook = previous.as_ref().expect("previous scope").workbook;
            self.runtime().name_scope(workbook, &identity);
            workbook
        } else {
            if let Some(old) = previous.as_ref() {
                self.runtime().leave_scope(old.workbook);
            }
            self.runtime().join_scope(&identity)
        };
        session.share_open_books(&self.runtime().open_providers, workbook);
        // The session's selection is its window's: the table's cell for the workbook's first window.
        session.share_selection(self.runtime().windows.selection_cell(crate::runtime::window_table::WindowId::first(workbook)));
        self.runtime().windows.retain_visible_tabs(workbook, session.host().model());
        session.host().share_view_overrides(self.runtime().windows.view_cell(crate::runtime::window_table::WindowId::first(workbook)));
        let session_name = session.file_full_name();
        let active = session.selection().active.or_else(|| {
            CellKey::new(Self::session_active_sheet(session)?, 1, 1).ok()
        });
        let view = Rc::new(BookView {
            model: session.host().model().clone(),
            formats: value::Formats::new(session.host()),
            references: session.host().reference_view(),
            workbook,
            chart_sheets: Rc::new(sheet_kinds(session.host(), "chart sheet")),
            dialog_sheets: Rc::new(sheet_kinds(session.host(), "dialog sheet")),
            macro_sheets: Rc::new(macro_sheets(session.host())),
            chart_parts: Rc::new(chart_parts(session.host())),
            document_properties: session.host().document_properties_later(),
        });
        self.runtime().with_book(workbook, |book| {
            book.is_addin_package = session.host().loaded().spreadsheet_format() == crate::SpreadsheetFormat::Xlam;
            if !session_name.is_empty() {
                book.full_name = self.host.workbook_files().map_or_else(|| session_name.to_owned(), |files| files.shown_path(session_name));
            }
            book.active = active;
            book.view = Some(view);
        });
        *self.scope.borrow_mut() = Some(Scope { identity, workbook, from_session: true });
        self.host.context_changed(session);
    }
    /// The workbook's file name, from the runtime's record of it.
    fn book_full_name(&self, meta: &BookView) -> String {
        self.runtime().with_book(meta.workbook, |book| book.full_name.clone())
    }
    /// The workbook's active cell, from the runtime's record of it.
    fn book_active(&self, meta: &BookView) -> Option<CellKey> {
        self.runtime().with_book(meta.workbook, |book| book.active)
    }
    fn metadata(&self) -> Result<Rc<BookView>, AutoError> {
        let workbook = self.scope.borrow().as_ref().map(|scope| scope.workbook);
        workbook
            .and_then(|workbook| self.runtime().with_book(workbook, |book| book.view.clone()))
            .ok_or(AutoError::Disconnected)
    }
    fn with_access<T>(
        &self,
        mut call: impl FnMut(Access<'_>) -> Result<T, AutoError>,
    ) -> Result<T, AutoError> {
        let mut value = None;
        self.access_with(&mut |access| value = Some(call(access)))?;
        value.expect("an access that did not fail calls its callback once")
    }
    /// One function for all callers of [`Self::with_access`], as in `write_with`.
    fn access_with(&self, call: &mut dyn FnMut(Access<'_>)) -> Result<(), AutoError> {
        let attempted = self.host.with_invocation(&mut |context| {
            call(Access::Invocation(context));
            Ok(AutoValue::Empty)
        });
        if let Some(status) = attempted {
            return status.map(|_| ());
        }
        // With no worksheet invocation, an event reads its borrowed session. The scoped
        // loan cannot survive the callback, including unwinding and nested delivery.
        let result = event_loan(self, |loan| {
            loan.read(&mut |session, strict| {
                self.context_changed(session);
                call(Access::Session(session, strict));
                Ok(AutoValue::Empty)
            })
        });
        let status = result.unwrap_or_else(|| self.host.with_session(&mut |session| {
            self.context_changed(session);
            call(Access::Session(session, false));
            Ok(AutoValue::Empty)
        }));
        status.map(|_| ())
    }
    /// Call a member of an object by its name, as a macro would.
    pub(super) fn invoke_named(&self, target: &ObjectRef, name: &str, kind: InvokeKind, args: &[AutoValue]) -> Reply {
        let interface = target.interface;
        let member = Descriptor::get().member(interface, name, kind).ok_or_else(|| AutoError::excel(438, "Object doesn't support this property or method"))?;
        self.invoke(target, &Call { interface, member, args: args.to_vec(), lcid: 0 })
    }

    fn validate(&self, target: &ObjectRef, meta: &BookView) -> Result<(), AutoError> {
        let workbook = match target.key {
            ObjectKey::Windows(0) => None,
            ObjectKey::Workbook(id)
            | ObjectKey::Sheets(id)
            | ObjectKey::Worksheets(id)
            | ObjectKey::Charts(id)
            | ObjectKey::DialogSheets(id)
            | ObjectKey::MacroSheets(id)
            | ObjectKey::Names(id)
            | ObjectKey::Styles(id)
            | ObjectKey::BookWindow { workbook: id, .. }
            | ObjectKey::Windows(id)
            | ObjectKey::SheetGroup { workbook: id, .. }
            | ObjectKey::PivotCache { workbook: id, .. }
            | ObjectKey::Style { workbook: id, .. }
            | ObjectKey::StyleEdge { workbook: id, .. }
            | ObjectKey::BookPart { workbook: id, .. }
            | ObjectKey::Name { workbook: id, .. } => Some(id),
            ObjectKey::Worksheet { workbook, sheet } => {
                if meta.model.sheet_by_id(sheet).is_none() {
                    return Err(AutoError::excel(424, "Object required"));
                }
                Some(workbook)
            }
            ObjectKey::SheetNames { workbook, sheet }
            | ObjectKey::Report {
                workbook, sheet, ..
            } => {
                if meta.model.sheet_by_id(sheet).is_none() {
                    return Err(AutoError::not_modelled("Worksheet was deleted", OWNER));
                }
                Some(workbook)
            }
            _ => None,
        };
        if workbook.is_some_and(|id| id != meta.workbook) {
            return Err(AutoError::Disconnected);
        }
        Ok(())
    }
    fn resolve(
        &self,
        access: &mut Access<'_>,
        reference: &StoredReference,
    ) -> Result<ReferenceLike, AutoError> {
        // An add-in's own reference, as it stands in the arguments of a call.
        if let StoredReference::Inline(reference) = reference {
            sheet_name(&*self.metadata()?, reference.sheet())?;
            return Ok(reference.clone());
        }
        let result = match access {
            Access::Invocation(context) => context.resolve_reference(reference),
            Access::Session(session, _) => session.host().reference_view().resolve(reference),
        };
        result.map_err(|e| match e {
            ReferenceHandleError::Deleted => AutoError::excel(424, "Object required"),
            ReferenceHandleError::ForeignWorkbook | ReferenceHandleError::ClosedWorkbook => {
                AutoError::Disconnected
            }
            _ => AutoError::not_modelled(format!("Range reference {e}"), OWNER),
        })
    }
    fn acquire(&self, access: &mut Access<'_>, range: &ReferenceLike, axis: RangeAxis) -> Reply {
        let reference = self.retain_range(access, range)?;
        Ok(AutoValue::Object(object(
            "Range",
            if axis == RangeAxis::Cells {
                ObjectKey::Range(reference)
            } else {
                ObjectKey::RangeView { reference, axis, selection_window: None }
            },
        )))
    }
    fn retain_range(
        &self,
        access: &mut Access<'_>,
        range: &ReferenceLike,
    ) -> Result<StoredReference, AutoError> {
        let reference = match access {
            Access::Invocation(context) => context.retain_reference(range),
            Access::Session(session, _) => session.host().reference_view().retain(range),
        }
        .map_err(|e| AutoError::not_modelled(format!("Range reference {e}"), OWNER))?;
        let meta = self.metadata()?;
        let references = meta.references.clone();
        self.lease_owner.set(Some(meta.workbook));
        self.runtime()
            .leases
            .borrow_mut()
            .entry((meta.workbook, reference.clone()))
            .and_modify(|entry| entry.count += 1)
            .or_insert_with(|| RangeLeases {
                count: 1,
                references,
                reference: reference.clone(),
            });
        Ok(reference)
    }
    /// Another object about the cells of `target`. It holds them for itself: each object that a macro lets go gives its own
    /// hold back.
    pub(super) fn about_same_cells(&self, target: &ObjectRef, class: &'static str, key: impl Fn(StoredReference) -> ObjectKey) -> Reply {
        self.with_range(target, |access, _, range, _| Ok(AutoValue::Object(object(class, key(self.retain_range(access, range)?)))))
    }
    pub(super) fn release_stored(&self, reference: &StoredReference) {
        let Some(owner) = self.lease_owner.get() else { return };
        self.release_stored_of(owner, reference);
    }
    /// Give back one lease of `reference` held for workbook `owner`.
    pub(super) fn release_stored_of(&self, owner: u64, reference: &StoredReference) {
        let runtime = self.runtime();
        let mut leases = runtime.leases.borrow_mut();
        let key = (owner, reference.clone());
        if let Some(entry) = leases.get_mut(&key) {
            entry.references.release(reference);
            entry.count -= 1;
            if entry.count == 0 {
                leases.remove(&key);
            }
        }
    }
    fn range_argument(
        &self,
        access: &mut Access<'_>,
        meta: &BookView,
        value: &AutoValue,
        sheet: Option<SheetId>,
    ) -> Result<ReferenceLike, AutoError> {
        match value {
            AutoValue::Object(ObjectRef {
                key: ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. },
                ..
            }) => self.resolve(access, reference),
            AutoValue::Text(_) => {
                let text = value.as_text().unwrap();
                // `Range("A1,C1:C2")`: a comma outside quotes separates the areas of a union.
                let mut parts = Vec::new();
                // Within brackets it is part of a table reference: `Range("Parts[[#Data],[Qty]]")`.
                let (mut quoted, mut depth, mut start) = (false, 0, 0);
                for (i, c) in text.char_indices() {
                    match c {
                        '\'' => quoted = !quoted,
                        '[' if !quoted => depth += 1,
                        ']' if !quoted => depth -= 1,
                        ',' if !quoted && depth == 0 => {
                            parts.push(&text[start..i]);
                            start = i + 1;
                        }
                        _ => {}
                    }
                }
                if !parts.is_empty() {
                    parts.push(&text[start..]);
                    let mut ranges = Vec::new();
                    for part in parts {
                        ranges.push(self.range_argument(
                            access,
                            meta,
                            &AutoValue::text(part.trim()),
                            sheet,
                        )?);
                    }
                    // As written: `Union` joins what touches, a text does not (Excel 16.0.20729).
                    let areas = ranges.iter().flat_map(|range| range.areas().iter().copied()).collect();
                    return ReferenceLike::from_areas(areas).map_err(|_| AutoError::excel(1004, ""));
                }
                let text = without_book(&text, book_name(&self.book_full_name(meta))).map_or(text, Into::into);
                let at = sheet
                    .and_then(|sheet| CellKey::new(sheet, 1, 1).ok())
                    .or_else(|| match access {
                        Access::Invocation(context) => context
                            .user_view()
                            .map(|view| view.selection)
                            .or(self.book_active(&meta)),
                        _ => self.book_active(&meta),
                    })
                    .ok_or_else(|| {
                        AutoError::not_modelled(
                            "Application.Range without an active worksheet",
                            OWNER,
                        )
                    })?;
                let target = match access {
                    Access::Session(session, _) => session.host().resolve_reference_text(at, &text),
                    _ => crate::resolve_reference_text(&meta.model, at, &text),
                };
                if let ReferenceTarget::Area(area) = target {
                    return Ok(ReferenceLike::area(area));
                }
                // `Range("Print_Area")`: a name that Excel makes itself has a prefix in the file. It may hold several areas.
                if let Some(stored) = navigation::stored_built_in_name(&text) {
                    return self.range_argument(access, meta, &AutoValue::text(&stored), sheet);
                }
                // Any formula that gives a reference names a range: a table's column, a name defined with OFFSET, an
                // intersection. (dc-jiaqa)
                if let Access::Session(session, _) = access
                    && let Ok(open) = session.host().inspect_formula(at)
                    && let Ok(value) = open.evaluate_reference(&format!("={}", text.trim().trim_start_matches('=')))
                {
                    return value.as_reference().cloned().ok_or_else(|| no_range(&text));
                }
                match target {
                    ReferenceTarget::Invalid => Err(no_range(&text)),
                    _ => Err(AutoError::not_modelled(
                        "Application.Range address form",
                        OWNER,
                    )),
                }
            }
            _ => Err(geometry::type_mismatch()),
        }
    }
    fn get_range(
        &self,
        access: &mut Access<'_>,
        meta: &BookView,
        sheet: Option<SheetId>,
        call: &Call<'_>,
    ) -> Reply {
        if call.args.is_empty() || call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let mut axis = RangeAxis::Cells;
        let mut range = self.range_argument(access, meta, call.arg(0), sheet)?;
        if sheet.is_some_and(|sheet| range.sheet() != sheet) {
            return Err(AutoError::excel(1004, ""));
        }
        if !call.arg(1).is_missing() {
            if matches!(
                call.arg(1),
                AutoValue::Empty | AutoValue::Null | AutoValue::Error(_) | AutoValue::Bool(_)
            ) {
                return Err(AutoError::excel(1004, ""));
            }
            let second = self.range_argument(access, meta, call.arg(1), sheet)?;
            if range.sheet() != second.sheet()
                || range.area_count() != 1
                || second.area_count() != 1
            {
                return Err(AutoError::excel(1004, ""));
            }
            let a = range.areas()[0];
            let b = second.areas()[0];
            let first = CellKey::new(
                a.sheet(),
                a.first().row().min(b.first().row()),
                a.first().column().min(b.first().column()),
            )
            .expect("valid endpoints");
            let last = CellKey::new(
                a.sheet(),
                a.last().row().max(b.last().row()),
                a.last().column().max(b.last().column()),
            )
            .expect("valid endpoints");
            range = ReferenceLike::area(GridArea::new(first, last).expect("same worksheet"));
            // From one row to another it is the rows between them.
            if let AutoValue::Object(first) = call.arg(0) {
                axis = first.range_axis();
            }
        }
        self.acquire(access, &range, axis)
    }
    /// Member-independent access and lifetime validation, shared by workbook handlers.
    fn with_target(
        &self,
        target: &ObjectRef,
        mut f: impl FnMut(&mut Access<'_>, &BookView) -> Reply,
    ) -> Reply {
        self.target_with(target, &mut f)
    }
    fn target_with(&self, target: &ObjectRef, f: &mut dyn FnMut(&mut Access<'_>, &BookView) -> Reply) -> Reply {
        self.with_access(|mut access| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            f(&mut access, &meta)
        })
    }

    /// `Range.Table`: the range becomes a what-if data table (learn.microsoft.com, Range.Table).
    fn range_table(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let invalid = || AutoError::excel(1004, "Input cell reference is not valid.");
        let range = |object: &ObjectRef| match &object.key {
            ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. } | ObjectKey::RangeEdge { reference, .. } => {
                Ok(reference.clone())
            }
            _ => Err(invalid()),
        };
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let mut access = Access::Session(session, false);
            let mut inputs = [None, None];
            for (input, given) in inputs.iter_mut().zip(&call.args) {
                *input = match given {
                    AutoValue::Missing | AutoValue::Empty => None,
                    AutoValue::Object(object) => {
                        self.validate(object, &meta)?;
                        let held = self.resolve(&mut access, &range(object)?)?;
                        match held.areas() {
                            [area] if area.cell_count() == 1 => Some(area.first()),
                            _ => return Err(invalid()),
                        }
                    }
                    _ => return Err(invalid()),
                };
            }
            let held = self.resolve(&mut access, &range(target)?)?;
            let [area] = held.areas() else {
                return Err(AutoError::excel(1004, "Table method of Range class failed"));
            };
            let area = *area;
            self.guard_area(session, area)?;
            let edits = crate::prepare_data_table(session.host(), area, inputs[0], inputs[1])
                .map_err(|reason| AutoError::excel(1004, reason))?;
            match session.execute(crate::SessionCommand::Edit { edits }).error {
                Some(error) => Err(AutoError::excel(1004, error.to_string())),
                None => Ok(AutoValue::Bool(true)),
            }
        })
    }

    fn range_goal_seek(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [goal, changing] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let invalid = || AutoError::excel(1004, "Reference isn't valid.");
        let goal = match goal {
            AutoValue::Text(value) => value
                .to_string_lossy()
                .trim()
                .parse()
                .map_err(|_| AutoError::excel(1004, "Unable to get the GoalSeek property of the Range class"))?,
            value => self::report_draw::number(value).map_err(|_| invalid())?,
        };
        if !goal.is_finite() {
            return Err(invalid());
        }
        let AutoValue::Object(changing) = changing else {
            return Err(invalid());
        };
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            self.validate(changing, &meta)?;
            let mut access = Access::Session(session, false);
            let mut cell = |object: &ObjectRef| {
                let held = match &object.key {
                    ObjectKey::Range(reference)
                    | ObjectKey::RangeView { reference, .. }
                    | ObjectKey::RangeEdge { reference, .. } => reference,
                    _ => return Err(invalid()),
                };
                let range = self.resolve(&mut access, held)?;
                match range.areas() {
                    [area] if area.cell_count() == 1 => Ok(area.first()),
                    _ => Err(invalid()),
                }
            };
            let target = cell(target)?;
            let changing = cell(changing)?;
            self.guard_area(session, GridArea::cell(changing))?;
            let result = session.goal_seek(target, changing, goal);
            self.context_changed(session);
            result.map(|(found, _)| AutoValue::Bool(found))
        })
    }

    /// Access for the application-level collections (`Workbooks`, `Application.Windows`): they need no workbook, so
    /// the workbook this object model holds is `None` when it holds none (a runtime with no workbook open).
    fn with_app_target<T>(
        &self,
        target: &ObjectRef,
        f: impl FnOnce(Option<&BookView>) -> Result<T, AutoError>,
    ) -> Result<T, AutoError> {
        let mut once = Some(f);
        let reached = self.with_access(|_| {
            let meta = self.metadata().ok();
            if let Some(meta) = &meta {
                self.validate(target, meta)?;
            }
            let run = once.take().expect("one call");
            run(meta.as_deref())
        });
        match (reached, once) {
            // No session to reach: the object model holds no workbook.
            (Err(AutoError::Disconnected), Some(run)) => run(None),
            (reached, _) => reached,
        }
    }
    fn fallback_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let interface = Descriptor::get().ty(call.interface).name.as_str();
        let owner = match (interface, call.member.name.as_str()) {
            ("Series", "Points")
            | ("Points", "Count" | "Item" | "_Default")
            | ("Point", "HasDataLabel" | "DataLabel")
            | ("DataLabels", "Font")
            | (
                "DataLabel",
                "Font" | "NumberFormat" | "NumberFormatLinked" | "Text" | "Caption" | "Left"
                | "Top",
            ) => chart_labels::POINTS,
            ("DialogSheet", _) => "dc-oxh8w.57",
            _ => OWNER,
        };
        self.fallback
            .handlers()
            .dispatch(&self.fallback, target, call, owner)
    }
    fn delegate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_app_target(target, |_| self.fallback_member(target, call))
    }
    /// `Application.Run`. In a worksheet function it calls another function, as part of the same calculation.
    fn application_run(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let mut access = None;
        let attempted = self.host.with_invocation(&mut |context| {
            let mut own = Access::Invocation(context);
            let name = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
            let given = &call.args[1..];
            let given = &given[..given.iter().rposition(|value| !value.is_missing()).map_or(0, |last| last + 1)];
            let arguments = given
                .iter()
                .map(|value| match value {
                    AutoValue::Object(ObjectRef { key: ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. }, .. }) => {
                        self.resolve(&mut own, held).map(CalcValue::reference)
                    }
                    _ => calc_object_model::profile::worksheet_function::to_calc(value),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let Access::Invocation(context) = own else { unreachable!("it was made above") };
            let answer = context.call_user_function(&name, &arguments).map_err(|why| AutoError::not_modelled(why, OWNER))?;
            access = answer.as_reference().cloned();
            match &access {
                Some(_) => Ok(AutoValue::Empty),
                None => calc_object_model::profile::worksheet_function::from_calc(&answer),
            }
        });
        match (attempted, access) {
            (Some(Ok(_)), Some(reference)) => self.with_target(target, |access, _| self.acquire(access, &reference, RangeAxis::Cells)),
            (Some(answer), _) => answer,
            (None, _) => self.fallback_member(target, call),
        }
    }
    fn application_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let AutoValue::Object(ObjectRef {
            key: ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. },
            ..
        }) = call.arg(0)
        {
            if let Some(routed) = self.range_book_call(reference, target, call) {
                return routed;
            }
            if let AutoValue::Object(ObjectRef {
                key:
                    ObjectKey::Range(second)
                    | ObjectKey::RangeView {
                        reference: second, ..
                    },
                ..
            }) = call.arg(1)
                && !self.owns_range(second)
            {
                return Err(AutoError::excel(1004, ""));
            }
        } else if let Some(book) = call.arg(0).as_text().and_then(|text| self.book_named_in(&text)) {
            // `Range("[Other]Sheet1!A1")` is that workbook's, whichever is active.
            if let Some(routed) = self.call_other_book(book, target, call) {
                return routed;
            }
        } else if let Some(routed) = self.active_book_call(target, call) {
            return routed;
        }
        self.with_target(target, |access, meta| {
            self.get_range(access, meta, None, call)
        })
    }
    fn caller(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.calling_cell(target, call, false)
    }
    fn this_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.calling_cell(target, call, true)
    }
    fn calling_cell(&self, target: &ObjectRef, call: &Call<'_>, this_cell: bool) -> Reply {
        self.with_target(target, |access, _| {
            if (this_cell && !call.args.is_empty()) || call.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            if !call.arg(0).is_missing() {
                return Err(AutoError::not_modelled("_Application.Caller Index", OWNER));
            }
            let caller = match access {
                Access::Invocation(_) if this_cell => {
                    return Err(AutoError::excel(
                        1004,
                        "Application.ThisCell has no cell in an add-in function",
                    ));
                }
                // An array formula entered over a range calls from all of its cells.
                Access::Invocation(context) => context.caller_area(),
                _ if !this_cell && SHAPE_CALLER.is_set() => {
                    return Ok(SHAPE_CALLER.with(AutoValue::text));
                }
                Access::Session(session, _) => self.invocation.get().map(|at| {
                    let array = session.host().model().array_containing(at);
                    let array = array.filter(|array| !this_cell && array.kind() == calc_doc_model::ArrayKind::Legacy);
                    array.map_or(GridArea::cell(at), |array| array.area())
                }),
            };
            match caller {
                Some(area) => self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells),
                None => Ok(AutoValue::Error(2023)),
            }
        })
    }
    fn current_book(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::Object(object(
                "Workbook",
                ObjectKey::Workbook(meta.workbook),
            )))
        })
    }
    fn app_active_sheet(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(routed) = self.active_book_call(target, call) {
            return routed;
        }
        self.get_active_sheet(target, call)
    }
    fn get_active_sheet(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, meta| {
            no_args(call)?;
            if let Access::Session(..) = access {
                let window = self.selection_window(target, meta);
                if let Some(sheet) = self.runtime().windows.selection_cell(window).borrow().sheet() {
                    return Self::project_sheet(meta, sheet);
                }
            }
            self.active_sheet(access, meta)
        })
    }
    fn app_worksheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let id = self.active_book_id(meta.workbook)?;
            Ok(AutoValue::Object(object(
                "Sheets",
                ObjectKey::Worksheets(id),
            )))
        })
    }
    fn app_sheets(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let id = self.active_book_id(meta.workbook)?;
            Ok(AutoValue::Object(object("Sheets", ObjectKey::Sheets(id))))
        })
    }
    fn app_names(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let id = self.active_book_id(meta.workbook)?;
            Ok(AutoValue::Object(object("Names", ObjectKey::Names(id))))
        })
    }
    fn app_cells(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(routed) = self.active_book_call(target, call) {
            return routed;
        }
        self.with_target(target, |access, meta| {
            no_args(call)?;
            let sheet = match access {
                Access::Invocation(context) => context
                    .user_view()
                    .map(|v| v.active_sheet)
                    .or_else(|| self.book_active(&meta).map(|at| at.sheet())),
                _ => self.book_active(&meta).map(|at| at.sheet()),
            }
            .ok_or_else(|| {
                AutoError::not_modelled("_Application.Cells without an active worksheet", OWNER)
            })?;
            sheet_name(meta, sheet)?;
            self.acquire(
                access,
                &ReferenceLike::area(GridArea::full_sheet(sheet)),
                RangeAxis::Cells,
            )
        })
    }
    fn app_active_chart(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(routed) = self.active_book_call(target, call) {
            return routed;
        }
        self.own_active_chart(target, call)
    }
    fn own_active_chart(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, meta| {
            no_args(call)?;
            let Access::Session(session, _) = access else {
                return Ok(AutoValue::Empty);
            };
            if let Some(sheet) = Self::session_active_sheet(session) {
                if meta.chart_sheets.contains(&sheet) {
                    return Self::chart_of_sheet(&meta, sheet);
                }
                if let Some((_, part)) = session.selected_chart() {
                    return Ok(report::report(
                        meta.workbook,
                        sheet,
                        "Chart",
                        calc_object_model::ReportItem::Chart(part),
                    ));
                }
            }
            Ok(AutoValue::Empty)
        })
    }
    fn app_selection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(routed) = self.active_book_call(target, call) {
            return routed;
        }
        self.own_selection(target, call)
    }
    /// Only a live selection carries the window. An equal Worksheet.Range keeps its own
    /// acquisition, even when the reference tracker reuses the very same slot.
    fn acquire_selection(&self, access: &mut Access<'_>, target: &ObjectRef, meta: &BookView, range: &ReferenceLike) -> Reply {
        if let Access::Session(..) = access {
            let window = self.selection_window(target, meta);
            let cell = self.runtime().windows.selection_cell(window);
            if cell.borrow().grouped.contains(&range.sheet()) {
                let reference = self.retain_range(access, range)?;
                return Ok(AutoValue::Object(object("Range", ObjectKey::RangeView {
                    reference,
                    axis: RangeAxis::Cells,
                    selection_window: Some(window.number),
                })));
            }
        }
        self.acquire(access, range, RangeAxis::Cells)
    }

    fn selection_window(&self, target: &ObjectRef, meta: &BookView) -> crate::runtime::window_table::WindowId {
        let workbook = meta.workbook;
        let number = match target.key {
            ObjectKey::BookWindow { number, .. } => number,
            _ => self.runtime().active_window(workbook),
        };
        crate::runtime::window_table::WindowId { workbook, number }
    }

    fn own_selection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, meta| {
            no_args(call)?;
            // ww24 c/ case7: a chart sheet is active, so nothing is selected (Nothing).
            if let Access::Session(session, _) = access
                && Self::session_active_sheet(session)
                    .is_some_and(|sheet| meta.chart_sheets.contains(&sheet))
            {
                return Ok(AutoValue::Empty);
            }
            if let Access::Session(session, _) = access
                && let Some(drawing) = self.selected_drawing(session, meta.workbook)
            {
                return Ok(AutoValue::Object(drawing));
            }
            if let Access::Session(session, _) = access
                && let Some((active, part)) = session.selected_chart()
            {
                return Ok(report::report(
                    meta.workbook,
                    active,
                    "ChartObject",
                    calc_object_model::ReportItem::ChartObject(part),
                ));
            }
            if let Access::Session(..) = access {
                let window = self.selection_window(target, meta);
                let areas = self.runtime().windows.selection_cell(window).borrow().current.areas.clone();
                if !areas.is_empty() {
                    let selection = ReferenceLike::from_areas(areas)
                        .map_err(|error| AutoError::excel(1004, error.to_string()))?;
                    return self.acquire_selection(access, target, meta, &selection);
                }
            }
            if let Access::Invocation(context) = access
                && let Some(view) = context.user_view()
                && !view.areas.is_empty()
            {
                // A worksheet function reads the user's whole selection, as the hidden Excel does.
                sheet_name(meta, view.selection.sheet())?;
                let selection = ReferenceLike::from_areas(view.areas.to_vec())
                    .map_err(|error| AutoError::excel(1004, error.to_string()))?;
                return self.acquire(access, &selection, RangeAxis::Cells);
            }
            self.active_cell_range(access, target, meta, "_Application.Selection without a user view")
        })
    }
    fn app_active_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(routed) = self.active_book_call(target, call) {
            return routed;
        }
        self.own_active_cell(target, call)
    }
    fn own_active_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, meta| {
            no_args(call)?;
            // ww24 c/ case7: with a chart sheet active there is no active cell (91).
            if let Access::Session(session, _) = access
                && Self::session_active_sheet(session)
                    .is_some_and(|sheet| meta.chart_sheets.contains(&sheet))
            {
                return Err(AutoError::excel(
                    91,
                    "Object variable or With block variable not set",
                ));
            }
            self.active_cell_range(access, target, meta, "_Application.ActiveCell without a user view")
        })
    }
    fn active_cell_range(&self, access: &mut Access<'_>, target: &ObjectRef, meta: &BookView, refusal: &str) -> Reply {
        let at = match access {
            Access::Invocation(context) => context.user_view().map(|v| v.selection),
            Access::Session(..) => {
                let window = self.selection_window(target, meta);
                self.runtime().windows.selection_cell(window).borrow().current.active.or_else(|| self.book_active(meta))
            }
        }
        .ok_or_else(|| AutoError::not_modelled(refusal, OWNER))?;
        sheet_name(meta, at.sheet())?;
        self.acquire_selection(access, target, meta, &ReferenceLike::cell(at))
    }
    fn app_volatile(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, _| {
            if call.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            let enabled = if call.arg(0).is_missing() {
                true
            } else {
                geometry::boolean(call.arg(0))?
            };
            if let Access::Invocation(context) = access {
                context.set_volatile(enabled);
            }
            Ok(AutoValue::Empty)
        })
    }
    fn events(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, _| {
            no_args(call)?;
            Ok(AutoValue::Bool(self.runtime().app.enable_events.get()))
        })
    }
    fn workbook_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::text(book_name(&self.book_full_name(&meta))))
        })
    }
    fn full_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::text(&self.book_full_name(&meta)))
        })
    }
    fn path(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            Ok(AutoValue::text(book_path(&self.book_full_name(&meta))))
        })
    }
    /// Excel's xlExcelLinks returns a one-based list of saved workbook sources or Empty.
    fn link_sources(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |access, meta| {
            let broken = match access {
                Access::Session(session, _) => Self::broken_links(session),
                Access::Invocation(_) => Vec::new(),
            };
            if call.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            // Type defaults to xlExcelLinks (Microsoft's own example calls LinkSources with no argument; mvr1
            // finding 11).
            let unavailable = || {
                AutoError::not_modelled("Workbook.LinkSources external reference", OWNER)
            };
            let definitions = meta.model.definitions();
            if definitions.has_unread_external_books() {
                return Err(unavailable());
            }
            match call.arg(0) {
                AutoValue::Missing | AutoValue::I2(1) | AutoValue::I4(1) | AutoValue::R4(1.0) | AutoValue::R8(1.0) => {}
                // xlOLELinks, xlPublishers and xlSubscribers: Empty where the workbook has none. A link to a program is the
                // only one that is read without a file.
                kind if geometry::integer(kind).is_ok_and(|kind| matches!(kind, 2 | 5 | 6))
                    && definitions.external_books().all(|(_, book)| book.target.is_some() || book.absolute_target.is_some()) =>
                {
                    return Ok(AutoValue::Empty);
                }
                _ => return Err(AutoError::not_modelled("Workbook.LinkSources link type", OWNER)),
            }

            let full_name = self.book_full_name(meta);
            let mut paths = Vec::new();
            for (number, book) in definitions.external_books() {
                if broken.contains(&number) {
                    continue;
                }
                // In BIFF, a single space marks an unused supporting link (MS-XLS SupBook).
                if book.target.as_deref() == Some(" ") && book.absolute_target.is_none() {
                    continue;
                }
                // A workbook that was never saved has its name only.
                let unsaved = || book.target.clone().filter(|name| {
                    let open = self.runtime().open_beside(None);
                    open.iter().any(|open| open.look(|open| calc_value::workbook_names_equal(open.file_full_name(), name)) == Some(true))
                });
                let path = external_book_path(book, &full_name).or_else(unsaved).ok_or_else(unavailable)?;
                paths.push(AutoValue::text(&path));
            }
            if paths.is_empty() {
                Ok(AutoValue::Empty)
            } else {
                Ok(AutoValue::Array(Box::new(AutoArray::vector(1, paths))))
            }
        })
    }

    fn change_link(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let changed = self.retarget_link(target, call)?;
        let Some(replacement) = call.arg(1).as_text() else { return Ok(changed) };
        self.with_write(|session| {
            let path = crate::linked_books::full_path(&replacement, session.file_full_name()).unwrap_or_else(|| replacement.clone());
            if let Some(receipt) = session.join_links(&path) {
                Self::settle(session, receipt.recalc, call)?;
                self.context_changed(session);
            }
            Ok(AutoValue::Empty)
        })?;
        Ok(changed)
    }

    fn retarget_link(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(2..=3).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let refusal = || AutoError::not_modelled("Workbook.ChangeLink external workbook reference", "dc-q6ynq");
        if !matches!(call.arg(2), AutoValue::Missing | AutoValue::I2(1) | AutoValue::I4(1)
            | AutoValue::R4(1.0) | AutoValue::R8(1.0))
        {
            return Err(refusal());
        }
        let old = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        let replacement = call.arg(1).as_text().ok_or_else(geometry::type_mismatch)?;
        // A link that has values takes those of the other workbook with it.
        let values = self.with_target(target, |access, meta| {
            let own = self.book_full_name(meta);
            let _ = &access;
            Ok(AutoValue::Bool(meta.model.definitions().external_books().any(|(_, book)| {
                let target = book.target.as_deref().or(book.absolute_target.as_deref());
                book.sheets.iter().any(|sheet| !sheet.cells.is_empty() || sheet.refresh_error)
                    && target.and_then(|target| crate::linked_books::full_path(target, &own)).is_some_and(|path| calc_value::workbook_names_equal(&path, &old))
            })))
        })?;
        if matches!(values, AutoValue::Bool(true)) {
            return self.take_link_values(target, call, &|path| calc_value::workbook_names_equal(path, &old), Some(&replacement));
        }
        let changed = self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let full_name = self.book_full_name(&meta);
            let source = windows_link_path(&old, &full_name).ok_or_else(refusal)?;
            let destination = windows_link_path(&replacement, &full_name).ok_or_else(refusal)?;
            if destination.starts_with("\\\\") {
                return Err(refusal());
            }
            let destination = format!("file:///{}", destination.trim_start_matches('\\').replace('\\', "/"));
            let edits: Vec<_> = meta.model.definitions().external_books()
                .filter_map(|(number, book)| {
                    let current = external_book_path(book, &full_name)?;
                    calc_value::workbook_names_equal(&source, &current).then(|| {
                        crate::CellEdit::RetargetExternalBook { number, target: destination.clone() }
                    })
                }).collect();
            if edits.is_empty() {
                return Err(AutoError::excel(1004, "Unable to change this workbook link"));
            }
            let receipt = session.dispatch_from(
                crate::CommandIngress::Automation, crate::SkinIntent::Edit { edits },
            );
            if receipt.error.is_some() {
                return Err(refusal());
            }
            let result = Self::settle(session, receipt.recalc, call);
            self.context_changed(session);
            result.map(|()| AutoValue::Empty).map_err(|cause| AutoError::AfterCommit {
                revision: session.host().revision().get(),
                cause: Box::new(cause),
            })
        })?;
        // The values come along where the file can be read.
        let _ = self.take_link_values(target, call, &|path| calc_value::workbook_names_equal(path, &replacement), None);
        Ok(changed)
    }
    fn worksheet_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            Ok(AutoValue::text(&sheet_name(meta, sheet)?))
        })
    }
    fn active_sheet(&self, access: &mut Access<'_>, meta: &BookView) -> Reply {
        let sheet = match access {
            Access::Invocation(context) => context.user_view().map(|v| v.active_sheet),
            Access::Session(session, _) => session.active_chart()
                .or_else(|| self.book_active(meta).map(|at| at.sheet())),
        }
        .ok_or_else(|| {
            AutoError::not_modelled("_Application.ActiveSheet without a user view", OWNER)
        })?;
        sheet_name(meta, sheet)?;
        Self::project_sheet(meta, sheet)
    }
    fn with_range(
        &self,
        target: &ObjectRef,
        mut f: impl FnMut(&mut Access<'_>, &BookView, &ReferenceLike, RangeAxis) -> Reply,
    ) -> Reply {
        self.range_with(target, &mut f)
    }
    fn range_with(
        &self,
        target: &ObjectRef,
        f: &mut dyn FnMut(&mut Access<'_>, &BookView, &ReferenceLike, RangeAxis) -> Reply,
    ) -> Reply {
        self.with_target(target, |access, meta| {
            let (held, axis) = match &target.key {
                ObjectKey::Range(held)
                | ObjectKey::RangeFormat(held)
                | ObjectKey::ShownFormat(held)
                | ObjectKey::Characters { reference: held, .. }
                | ObjectKey::RangeEdge {
                    reference: held, ..
                }
                | ObjectKey::Areas(held) => (held, RangeAxis::Cells),
                ObjectKey::RangeView { reference, axis, .. } => (reference, *axis),
                _ => return Err(geometry::type_mismatch()),
            };
            let range = self.resolve(access, held)?;
            f(access, meta, &range, axis)
        })
    }
    fn range_address(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, view| {
            let mut options = AddressOptions::from_call(call)?;
            if options.style == geometry::ReferenceStyle::R1C1
                && (!options.row_absolute || !options.column_absolute)
                && !geometry::address_default(call.arg(4))
            {
                let AutoValue::Object(ObjectRef {
                    key: ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. },
                    ..
                }) = call.arg(4)
                else {
                    return Err(geometry::type_mismatch());
                };
                options.relative_to = Some(self.resolve(access, reference)?.areas()[0].first());
            }
            let qualifier = if options.external {
                Some(match access {
                    Access::Invocation(context) => context
                        .reference_qualifier(range.sheet())
                        .map_err(|_| AutoError::not_modelled("Range.Address qualifier", OWNER))?,
                    _ => calc_fml::reference::format_workbook_sheet_qualifier(
                        book_name(&self.book_full_name(&meta)),
                        &sheet_name(meta, range.sheet())?,
                    ),
                })
            } else {
                None
            };
            Ok(AutoValue::text(&geometry::address_of_view(
                range,
                options,
                qualifier.as_deref(),
                view,
            )?))
        })
    }
    fn range_value(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, _| {
            if call.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            if matches!(call.arg(0), AutoValue::Null | AutoValue::Error(_)) {
                return Err(geometry::type_mismatch());
            }
            if matches!(call.arg(0), AutoValue::Bool(_)) {
                return Err(AutoError::excel(1004, ""));
            }
            // 10 is xlRangeValueDefault.
            if !matches!(call.arg(0), AutoValue::Missing | AutoValue::Empty | AutoValue::I4(10)) {
                return Err(AutoError::not_modelled(
                    "Range.Value RangeValueDataType",
                    "dc-1nbp.6",
                ));
            }
            self.read(access, meta, range, false)
        })
    }
    fn range_value2(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, _| {
            no_args(call)?;
            self.read(access, meta, range, true)
        })
    }
    fn range_row(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            Ok(AutoValue::I4(geometry::row(range) as i32))
        })
    }
    fn range_column(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            Ok(AutoValue::I4(geometry::column(range) as i32))
        })
    }
    fn range_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            Ok(geometry::count_value(geometry::count(range, axis)))
        })
    }
    fn range_rows(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            self.acquire(access, range, RangeAxis::Rows)
        })
    }
    fn range_columns(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            self.acquire(access, range, RangeAxis::Columns)
        })
    }
    fn range_sheet(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            Ok(AutoValue::Object(object(
                "Worksheet",
                ObjectKey::Worksheet {
                    workbook: meta.workbook,
                    sheet: range.sheet(),
                },
            )))
        })
    }
    fn range_application(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_range(target, |access, meta, range, axis| {
            let _ = (&access, meta, range, axis);
            no_args(call)?;
            self.fallback.application_member(target, call)
        })
    }
    fn read(
        &self,
        access: &mut Access<'_>,
        meta: &BookView,
        reference: &ReferenceLike,
        value2: bool,
    ) -> Reply {
        // Excel reads the first area; all areas remain part of Address/Count/Union.
        let area = reference.areas()[0];
        if area.cell_count() > 1_048_576 {
            return Err(AutoError::not_modelled(
                "Range.Value materialization limit",
                OWNER,
            ));
        }
        let value =
            match access {
                Access::Invocation(context) => context
                    .values_of(&ReferenceLike::area(area))
                    .map_err(|why| {
                        AutoError::not_modelled(format!("Range.Value read: {why}"), OWNER)
                    })?,
                Access::Session(session, strict) => read_session(session, area, *strict)?,
            };
        let cells = value
            .as_array()
            .map(|a| a.iter_row_major().collect::<Vec<_>>())
            .unwrap_or_else(|| vec![&value]);
        if cells.len() as u64 != area.cell_count() {
            return Err(AutoError::not_modelled("Range.Value read shape", OWNER));
        }
        let mut values = Vec::with_capacity(cells.len());
        for (index, value) in cells.into_iter().enumerate() {
            let at = || CellKey::new(
                area.sheet(),
                area.first().row() + index as u32 / area.column_count(),
                area.first().column() + index as u32 % area.column_count(),
            ).expect("cell in valid area");
            values.push(match value.core_ref() {
                CoreRef::Number(number) if !value2 => meta.formats.number(&meta.model, at(), number)?,
                CoreRef::Error(WorksheetErrorCode::Calc)
                    if matches!(access, Access::Session(session, _) if session.host().async_interrupted_at(at())) =>
                {
                    AutoValue::Error(2051)
                }
                _ => auto_value(value)?,
            });
        }
        if area.cell_count() == 1 {
            return Ok(values.pop().expect("one cell"));
        }
        Ok(AutoValue::Array(Box::new(AutoArray::matrix(
            area.row_count(),
            area.column_count(),
            (1, 1),
            values,
        ))))
    }
    fn union(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.combine_ranges(target, call, |ranges| geometry::union(ranges).map(Some))
    }

    fn intersect(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.combine_ranges(target, call, |ranges| {
            let sheet = ranges[0].sheet();
            if ranges.iter().any(|range| range.sheet() != sheet) {
                return Err(AutoError::excel(1004, "Intersect method of Application class failed"));
            }
            if let Some(cell) = ranges.iter().find_map(|range| match range.areas() {
                [area] if area.cell_count() == 1 => Some(area.first()),
                _ => None,
            }) {
                let contained = ranges
                    .iter()
                    .all(|range| range.areas().iter().any(|area| area.contains(cell)));
                return Ok(contained.then_some(ReferenceLike::cell(cell)));
            }
            // Every area of a range meets every area of the next one.
            let areas = ranges[1..].iter().fold(ranges[0].areas().to_vec(), |areas, next| {
                areas.iter().flat_map(|area| next.areas().iter().filter_map(|other| area.intersection(*other))).collect()
            });
            // An area within another one, or the same as one before it, is left out (Excel 16.0.20729).
            let inside = |at: usize, area: &GridArea| areas.iter().enumerate().any(|(other, held)| {
                other != at && held.contains(area.first()) && held.contains(area.last()) && (held != area || other < at)
            });
            let areas: Vec<_> = areas.iter().enumerate().filter(|(at, area)| !inside(*at, area)).map(|(_, area)| *area).collect();
            if areas.is_empty() {
                return Ok(None);
            }
            ReferenceLike::from_areas(areas).map(Some)
                .map_err(|_| AutoError::excel(1004, "Intersect method of Application class failed"))
        })
    }

    fn combine_ranges(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        combine: impl Fn(&[ReferenceLike]) -> Result<Option<ReferenceLike>, AutoError>,
    ) -> Reply {
        if call.args.len() < 2
            || call.args.len() > 30
            || call.arg(0).is_missing()
            || call.arg(1).is_missing()
        {
            return Err(geometry::bad_count());
        }
        if let AutoValue::Object(ObjectRef {
            key:
                ObjectKey::Range(held)
                | ObjectKey::RangeView {
                    reference: held, ..
                },
            ..
        }) = call.arg(0)
            && let Some(routed) = self.range_book_call(held, target, call)
        {
            return routed;
        }
        self.with_access(|mut access| {
            let mut ranges = Vec::new();
            for arg in &call.args {
                if arg.is_missing() {
                    continue;
                }
                let AutoValue::Object(ObjectRef {
                    key:
                        ObjectKey::Range(held)
                        | ObjectKey::RangeView {
                            reference: held, ..
                        },
                    ..
                }) = arg
                else {
                    return Err(geometry::type_mismatch());
                };
                if !self.owns_range(held) {
                    // Like Application.Range's two ranges, the arguments must share a workbook.
                    return Err(AutoError::excel(1004, ""));
                }
                ranges.push(self.resolve(&mut access, held)?);
            }
            match combine(&ranges)? {
                Some(reference) => self.acquire(&mut access, &reference, RangeAxis::Cells),
                None => Ok(AutoValue::Empty),
            }
        })
    }
    fn put_events(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        self.with_access(|_| {
            self.metadata()?;
            self.runtime().app.enable_events.set(geometry::boolean(call.arg(0))?);
            Ok(AutoValue::Empty)
        })
    }
}

/// Whether a worksheet function that uses this member still works on its arguments: it finds places, calls functions, or
/// reads the values of cells, which the read itself tells apart ([`calc_func::BeyondArguments::Cells`]).
fn works_on_arguments(call: &Call<'_>) -> bool {
    if call.member.invoke != InvokeKind::Get && call.member.invoke != InvokeKind::Method {
        return false;
    }
    let member = call.member.name.as_str();
    match Descriptor::get().ty(call.interface).name.trim_start_matches('_') {
        "WorksheetFunction" | "Areas" => true,
        "Application" => matches!(
            member,
            "Application" | "Caller" | "Cells" | "Intersect" | "Name" | "Parent" | "Range" | "Run" | "ThisCell" | "ThisWorkbook"
                | "Union" | "Version" | "Volatile" | "WorksheetFunction"
        ),
        "Range" => matches!(
            member,
            "_Default" | "_NewEnum" | "Address" | "AddressLocal" | "Application" | "Areas" | "Cells" | "Column" | "Columns"
                | "Count" | "CountLarge" | "EntireColumn" | "EntireRow" | "Item" | "Offset" | "Parent" | "Range" | "Resize"
                | "Row" | "Rows" | "Value" | "Value2" | "Worksheet"
        ),
        "Worksheet" => matches!(member, "Application" | "Cells" | "Columns" | "Name" | "Parent" | "Range" | "Rows"),
        "Workbook" => matches!(member, "Application" | "Name" | "Sheets" | "Worksheets"),
        "Worksheets" | "Sheets" => matches!(member, "_Default" | "Item"),
        _ => false,
    }
}

impl ObjectModel for WorkbookAutomation {
    fn application(&self) -> ObjectRef {
        self.fallback.application()
    }
    fn take_changed_arguments(&self) -> Vec<(usize, AutoValue)> {
        std::mem::take(&mut *self.runtime().app.changed_arguments.borrow_mut())
    }
    fn identity_space(&self) -> usize {
        Rc::as_ptr(&self.runtime()).cast::<()>() as usize
    }
    fn command_bars(&self) -> Option<Rc<calc_object_model::command_bars::CommandBars>> {
        Some(self.runtime().command_bars.clone())
    }
    fn get_dynamic_property(&self, target: &ObjectRef, name: &str) -> Option<Reply> {
        let ObjectKey::Worksheet { workbook, sheet } = target.key else { return None };
        if self.scope.borrow().as_ref()?.workbook != workbook {
            return None;
        }
        self.host.worksheet_control(sheet, name)
    }
    fn own_members(&self, target: &ObjectRef) -> &'static [calc_object_model::Member] {
        form_design::extender_members(target)
    }
    fn runs_written_code(&self, workbook: &ObjectRef) -> bool {
        self.runs_code_written_into(workbook)
    }
    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let newest = if self.handlers.implements(call.interface, call.member) { None } else { call.newest() };
        let extended = form_design::as_extender(target, call);
        let call = extended.as_ref().or(newest.as_ref()).unwrap_or(call);
        self.policy.check(call)?;
        let _ = self.host.with_invocation(&mut |context| {
            if !works_on_arguments(call) {
                context.asks_workbook();
            }
            Ok(AutoValue::Empty)
        });
        // Also where another workbook, with a level of its own, answers.
        let code = matches!(target.key, ObjectKey::BookPart { part: calc_object_model::BookPart::Code(_), .. });
        if code || matches!(call.member.name.as_str(), "VBProject" | "VBE") && call.member.invoke == InvokeKind::Get {
            self.may_reach_code()?;
        }
        if !code && call.member.invoke != InvokeKind::Get {
            self.run_changed_code();
        }
        self.follow_open_links(call);
        if calc_object_model::command_bars::CommandBars::handles(target, call) {
            if let Some(refusal) = self.host.with_invocation(&mut |_| {
                Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    "dc-1r82v",
                ))
            }) {
                return refusal;
            }
            if let Some(answer) = self.ribbon_bar(target, call) {
                return answer;
            }
            // An add-in asks this at its start too, when no workbook may be open yet.
            if calc_object_model::command_bars::CommandBars::is_collection(target)
                && call.member.name.starts_with("Get")
                && !call.arg(0).as_text().is_some_and(|id| id.eq_ignore_ascii_case("FocusActiveCell"))
                && let Some(answer) = self.office_control(call)
            {
                return answer;
            }
            let workbook = self.workbook_identity()?;
            let runtime = self.runtime();
            let member = call.member.name.as_str();
            if member == "Execute" && call.member.invoke == InvokeKind::Method
                && let Some((action, enabled)) = runtime.command_bars.selected_cell_filter(target)
            {
                if !call.args.is_empty() {
                    return Err(geometry::bad_count());
                }
                if !enabled {
                    return Err(AutoError::Status(0x8000_4005_u32 as i32));
                }
                return self.active_book_call(target, call)
                    .unwrap_or_else(|| self.execute_selected_cell_filter(call, action));
            }
            if member == "Execute" && call.member.invoke == InvokeKind::Method {
                return self.execute_command_bar_control(target);
            }
            if calc_object_model::command_bars::CommandBars::is_collection(target)
                && call.member.invoke == InvokeKind::Method
                && matches!(member, "GetPressedMso" | "ExecuteMso")
                && call.arg(0).as_text().is_some_and(|id| id.eq_ignore_ascii_case("FocusActiveCell"))
            {
                if call.args.len() != 1 {
                    return Err(geometry::bad_count());
                }
                if member == "GetPressedMso" {
                    return Ok(AutoValue::Bool(runtime.focus_cell()));
                }
                runtime.execute_app(self.actor(), AppCommand::SetFocusCell(!runtime.focus_cell()))?;
                return Ok(AutoValue::Empty);
            }
            if calc_object_model::command_bars::CommandBars::is_collection(target)
                && call.member.invoke == InvokeKind::Method
                && member == "ExecuteMso"
                && call.arg(0).as_text().is_some_and(|id| id.eq_ignore_ascii_case("SortClear"))
            {
                if call.args.len() != 1 {
                    return Err(geometry::bad_count());
                }
                return self.execute_sort_clear(call.lcid);
            }
            if calc_object_model::command_bars::CommandBars::is_collection(target)
                && member == "ExecuteMso"
                && let Some(answer) = self.office_control(call)
            {
                return answer;
            }
            return runtime.command_bars.invoke(self.application(), target, call, Some(workbook));
        }
        let renewed = self.of_renewed_chart(target);
        let target = renewed.as_ref().unwrap_or(target);
        if let Some(routed) = self.foreign_call(target, call) {
            return routed;
        }
        self.guard_objects(target, call)?;
        let answer = self.answer(target, call)?;
        self.end_marks_after(target, call);
        Ok(answer)
    }
    fn invoke_with_observation(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Result<(AutoValue, Option<std::num::NonZeroU32>), AutoError> {
        let tag = Cell::new(None);
        let value = VALUE_OBSERVATION.set(&tag, || self.invoke(target, call))?;
        Ok((value, tag.get()))
    }
    fn record_observation_tag(&self, tag: std::num::NonZeroU32) {
        let check_other_books = self
            .with_access(|access| {
                Ok(matches!(access, Access::Session(session, true)
                    if !session.record_reused_observation(tag)))
            })
            .unwrap_or(false);
        if !check_other_books {
            return;
        }
        // A foreign Range read stores its tag with the source workbook. CellKey identifies
        // a cell within a workbook, so its observation stays in that workbook's report.
        let Ok(books) = self.open_books() else {
            return;
        };
        let runtime = self.runtime();
        for book in books {
            if let Some(handle) = book.automation.filter(|handle| handle.is_lent()) {
                let mut recorded = false;
                let _ = handle.with_loaned_session(&mut |session| {
                    recorded = session.record_reused_observation(tag);
                    Ok(())
                });
                if recorded {
                    return;
                }
            } else if runtime
                .domain
                .try_borrow()
                .ok()
                .and_then(|domain| domain.shared(crate::DomainWorkbookId::of_book(book.id)))
                .is_some_and(|session| {
                    session.try_borrow().is_ok_and(|session| session.record_reused_observation(tag))
                })
            {
                return;
            }
        }
    }
    fn resume_events(&self) {
        let _ = self.with_lent_session(HostSession::resume_events);
    }
    fn released(&self, target: &ObjectRef) {
        if self.foreign_release(target) {
            return;
        }
        if let ObjectKey::Range(reference)
        | ObjectKey::RangeFormat(reference)
        | ObjectKey::ShownFormat(reference)
        | ObjectKey::Characters { reference, .. }
        | ObjectKey::RangeEdge { reference, .. }
        | ObjectKey::RangeView { reference, .. }
        | ObjectKey::Areas(reference)
        | ObjectKey::Report { item: calc_object_model::ReportItem::ListRow(_, reference), .. } = &target.key
        {
            self.release_stored(reference);
        }
    }
    fn record_refusal(&self, error: &AutoError) {
        let (reason, owner) = match error {
            AutoError::NotModelled { owner, .. } => ("Automation member is not modelled", *owner),
            AutoError::NotAvailableHere { .. } => {
                ("Automation facility is not available here", "dc-x8vql")
            }
            AutoError::AfterCommit { cause, .. } => return self.record_refusal(cause),
            _ => return,
        };
        let _ = self.host.with_invocation(&mut |context| {
            context.refuse_by(reason, owner);
            Ok(AutoValue::Empty)
        });
    }
}

impl Drop for WorkbookAutomation {
    fn drop(&mut self) {
        // The last scope of a workbook takes the leases and the state record it still holds with it.
        let workbook = self.scope.get_mut().as_ref().map(|scope| scope.workbook);
        if let Some(workbook) = workbook {
            self.runtime().leave_scope(workbook);
        }
    }
}

impl WorkbookAutomation {
    /// The actor this scope's commands run as.
    pub fn actor(&self) -> Actor {
        self.actor.get()
    }
    /// Make this scope speak for `actor` (a VBA project is `Actor::Macro`).
    pub fn set_actor(&self, actor: Actor) {
        self.actor.set(actor);
    }
    /// This workbook's state record in the runtime (HOST_LAYERS 5.4), made on first use. The record is the workbook's,
    /// not this scope's: every object-model scope of the workbook reads and writes the same one.
    pub(super) fn with_book_state<T>(&self, use_state: impl FnOnce(&mut BookState) -> T) -> T {
        let workbook = self.workbook_identity().unwrap_or(0);
        let runtime = self.runtime();
        let mut records = runtime.book_state.borrow_mut();
        use_state(records.entry(workbook).or_default())
    }
}

/// Application events forwarded from the workbook that produced them.
#[derive(Clone, Copy)]
pub enum ApplicationEvent<'a> {
    /// The originating workbook was made new.
    NewWorkbook,
    /// An existing workbook opened.
    WorkbookOpen,
    /// The user or a macro selected new areas on a worksheet.
    SheetSelectionChange { sheet: SheetId, target: &'a [GridArea] },
    /// Entries of a worksheet changed.
    SheetChange { sheet: SheetId, target: &'a [GridArea] },
    /// A worksheet calculated.
    SheetCalculate { sheet: SheetId },
    /// A sheet became the active one of its workbook, or was it until now.
    SheetActivation { sheet: SheetId, active: bool },
    /// A cell was double-clicked; a handler may cancel its default action.
    SheetBeforeDoubleClick { target: &'a [GridArea] },
    /// Cells were right-clicked; a handler may keep the menu from opening.
    SheetBeforeRightClick { target: &'a [GridArea] },
    /// A person followed the link of a cell.
    SheetFollowHyperlink { at: CellKey },
    /// A sheet was added to the originating workbook.
    WorkbookNewSheet { sheet: SheetId },
    /// The originating workbook is about to be saved; a handler may cancel it.
    WorkbookBeforeSave { save_as_ui: bool },
    /// A save of the originating workbook finished.
    WorkbookAfterSave { success: bool },
    /// The originating workbook is about to print; a handler may cancel it.
    WorkbookBeforePrint,
    /// The originating workbook is about to close; a handler may cancel it.
    WorkbookBeforeClose,
    /// A calculation ended.
    AfterCalculate,
    /// A window of the originating workbook became active or inactive.
    WindowActivation { window: u32, active: bool },
    /// The originating workbook became the application's active one, or was it until now.
    WorkbookActivation { active: bool },
    /// An event of an object of Office or of the VBA editor, for the variables that hold the object.
    OfObject(&'a crate::DocumentEvent),
}

/// A workbook project that owns subscriptions to its application's events.
pub trait ApplicationEventObserver {
    /// Run a subscriber while the workbook that produced the event is available for a loan.
    fn deliver(
        &self,
        origin: &Rc<WorkbookAutomation>,
        session: &mut HostSession,
        event: ApplicationEvent<'_>,
        cancel: &mut bool,
    ) -> Result<(), String>;

    /// Whether it listens to `event` of the application, `SheetBeforeRightClick` for one.
    fn hears(&self, _event: &str) -> bool {
        true
    }
}

impl HostRuntime {
    /// Register the current project's event receiver for a workbook without extending its lifetime.
    pub fn register_application_event_observer(
        &self,
        workbook: u64,
        session: &HostSession,
        observer: std::rc::Weak<dyn ApplicationEventObserver>,
    ) {
        let registration = session.workbook_event_handler_registration();
        self.application_event_observers.borrow_mut().insert(workbook, ApplicationObserverRegistration { registration, observer });
    }
}

struct ApplicationObserverRegistration {
    registration: std::rc::Weak<()>,
    observer: std::rc::Weak<dyn ApplicationEventObserver>,
}

struct ApplicationEventSource(Rc<WorkbookAutomation>);

impl ApplicationEventSource {
    fn deliver(&self, session: &mut HostSession, event: ApplicationEvent<'_>, cancel: &mut bool) -> Result<(), String> {
        let runtime = self.0.runtime();
        let recipients: Vec<_> = runtime.application_event_observers.borrow().keys().copied().collect();
        let mut failure = None;
        for workbook in recipients {
            if !session.workbook_events_enabled() && !matches!(event, ApplicationEvent::OfObject(_)) {
                break;
            }
            let observer = runtime.application_event_observers.borrow().get(&workbook)
                .filter(|entry| entry.registration.strong_count() > 0)
                .and_then(|entry| entry.observer.upgrade());
            if let Some(observer) = observer
                && let Err(reason) = observer.deliver(&self.0, session, event, cancel)
            {
                failure.get_or_insert(reason);
            }
        }
        failure.map_or(Ok(()), Err)
    }
}

impl ApplicationEventSource {
    fn hears(&self, event: &str) -> bool {
        self.0.runtime().application_event_observers.borrow().values()
            .filter(|entry| entry.registration.strong_count() > 0)
            .filter_map(|entry| entry.observer.upgrade())
            .any(|observer| observer.hears(event))
    }
}

impl WorkbookEventObserver for ApplicationEventSource {
    fn hears_clicks(&self, right: bool) -> bool {
        self.hears(if right { "SheetBeforeRightClick" } else { "SheetBeforeDoubleClick" })
    }

    fn hears_links(&self) -> bool {
        self.hears("SheetFollowHyperlink")
    }

    fn workbook_open(&self, session: &mut HostSession) -> Result<(), String> {
        self.deliver(session, ApplicationEvent::WorkbookOpen, &mut false)
    }

    fn selection_changed(&self, session: &mut HostSession, sheet: SheetId, target: &[GridArea]) -> Result<(), String> {
        self.deliver(session, ApplicationEvent::SheetSelectionChange { sheet, target }, &mut false)
    }

    fn worksheet_change(&self, session: &mut HostSession, sheet: SheetId, target: &[GridArea]) -> Result<(), String> {
        self.deliver(session, ApplicationEvent::SheetChange { sheet, target }, &mut false)
    }

    fn worksheet_calculate(&self, session: &mut HostSession, sheet: SheetId) -> Result<(), String> {
        self.deliver(session, ApplicationEvent::SheetCalculate { sheet }, &mut false)
    }

    fn after_calculate(&self, session: &mut HostSession) -> Result<(), String> {
        self.deliver(session, ApplicationEvent::AfterCalculate, &mut false)
    }

    fn before_save(&self, session: &mut HostSession, operation: crate::SaveOperation, cancel: &mut bool) -> Result<(), String> {
        let save_as_ui = operation == crate::SaveOperation::SaveAsDialog;
        self.deliver(session, ApplicationEvent::WorkbookBeforeSave { save_as_ui }, cancel)
    }

    fn document_event(&self, session: &mut HostSession, event: &crate::DocumentEvent, cancel: &mut bool) -> Result<(), String> {
        use crate::DocumentEvent as E;
        let at;
        let event = match *event {
            E::NewWorkbook => ApplicationEvent::NewWorkbook,
            E::AfterSave { success } => ApplicationEvent::WorkbookAfterSave { success },
            E::BeforeClose => ApplicationEvent::WorkbookBeforeClose,
            E::BeforePrint => ApplicationEvent::WorkbookBeforePrint,
            E::BeforeDoubleClick { at: cell } => {
                at = [GridArea::cell(cell)];
                ApplicationEvent::SheetBeforeDoubleClick { target: &at }
            }
            E::BeforeRightClick { ref areas } => ApplicationEvent::SheetBeforeRightClick { target: areas },
            // The application has no event of a chart or a query table.
            E::Chart { .. } | E::QueryTable { .. } => return Ok(()),
            E::BarPressed { .. } | E::Reference { .. } => ApplicationEvent::OfObject(event),
            E::FollowHyperlink { at } => ApplicationEvent::SheetFollowHyperlink { at },
            E::NewSheet { sheet } => ApplicationEvent::WorkbookNewSheet { sheet },
            E::SheetActivate { sheet } => ApplicationEvent::SheetActivation { sheet, active: true },
            E::SheetDeactivate { sheet } => ApplicationEvent::SheetActivation { sheet, active: false },
            E::WindowActivation { window, active, .. } => ApplicationEvent::WindowActivation { window, active },
            E::WorkbookActivation { active, .. } => ApplicationEvent::WorkbookActivation { active },
        };
        self.deliver(session, event, cancel)
    }
}

/// Adapter that forwards session events through the workbook Automation profile.
pub struct AutomationObserver {
    model: Rc<WorkbookAutomation>,
    events: Rc<dyn EventSource>,
    from_start: Cell<bool>,
    /// The listeners know already that the workbook opened.
    open_told: Cell<bool>,
}
impl AutomationObserver {
    /// An event of the workbook: `name` on the workbook, and `whole`, with the workbook first, on the Application.
    fn book_event(
        &self,
        session: &mut HostSession,
        name: &str,
        whole: &str,
        args: impl FnOnce(&Rc<WorkbookAutomation>) -> Result<Vec<AutoValue>, AutoError>,
        mut cancel: Option<&mut bool>,
    ) -> Result<(), String> {
        let events_enabled = session.workbook_events_switch();
        let mut raise = |source: &ObjectRef, interface, event, args: &[AutoValue]| match cancel.as_deref_mut() {
            Some(cancel) => self.events.raise_with_cancel(source, interface, event, args, cancel),
            None => self.events.raise(source, interface, event, args),
        };
        self.model
            .with_event_session(session, false, || {
                let workbook = self.model.workbook_object()?;
                let mut args = args(&self.model)?;
                let document = raise(&workbook, "WorkbookEvents", name, &args);
                if !events_enabled.get() {
                    return document;
                }
                args.insert(0, AutoValue::Object(workbook));
                document.and(raise(&self.model.application(), "AppEvents", whole, &args))
            })
            .map_err(|error: AutoError| error.description())
    }

    /// A sheet that became the active one, or was it until now.
    fn sheet_shown(&self, session: &mut HostSession, sheet: SheetId, own: &str, whole: &str) -> Result<(), String> {
        let events_enabled = session.workbook_events_switch();
        self.model
            .with_event_session(session, false, || {
                // A chart sheet has events of another interface.
                let mut told = match self.model.worksheet_object(sheet) {
                    Ok(worksheet) if self.model.sheet_object(sheet)? == worksheet => self.events.raise(&worksheet, "DocEvents", own, &[]),
                    _ => self.events.raise(&self.model.sheet_object(sheet)?, "ChartEvents", own, &[]),
                };
                let args = [AutoValue::Object(self.model.sheet_object(sheet)?)];
                for (source, interface) in [(self.model.workbook_object()?, "WorkbookEvents"), (self.model.application(), "AppEvents")] {
                    if events_enabled.get() {
                        told = told.and(self.events.raise(&source, interface, whole, &args));
                    }
                }
                told
            })
            .map_err(|error: AutoError| error.description())
    }

    /// A click that can be cancelled: `own` on the worksheet, `whole` on the workbook and the application.
    fn before_click(&self, session: &mut HostSession, areas: &[GridArea], [own, whole]: [&str; 2], cancel: &mut bool) -> Result<(), String> {
        let sheet = areas.first().ok_or("Nothing was clicked")?.sheet();
        let target = ReferenceLike::from_areas(areas.to_vec()).map_err(|error| error.to_string())?;
        self.model.context_changed(session);
        let sources = || Ok::<_, AutoError>([
            (self.model.worksheet_object(sheet)?, "DocEvents", own),
            (self.model.workbook_object()?, "WorkbookEvents", whole),
            (self.model.application(), "AppEvents", whole),
        ]);
        let mut told = Ok(());
        for (source, interface, event) in sources().map_err(|error| error.description())? {
            if !session.workbook_events_enabled() {
                break;
            }
            let raised = self.model.acquire_event_range(session, &target).and_then(|range| {
                let mut args = vec![AutoValue::Object(range)];
                if interface != "DocEvents" {
                    args.insert(0, AutoValue::Object(self.model.worksheet_object(sheet)?));
                }
                self.model.with_event_session(session, false, || self.events.raise_with_cancel(&source, interface, event, &args, cancel))
            });
            told = told.and(raised);
        }
        told.map_err(|error| error.description())
    }

    /// `FollowHyperlink(Target)` of the worksheet, then `SheetFollowHyperlink(Sh, Target)` of the workbook and the Application.
    fn link_followed(&self, session: &mut HostSession, at: CellKey) -> Result<(), AutoError> {
        self.model.context_changed(session);
        let worksheet = self.model.worksheet_object(at.sheet())?;
        let mut told = Ok(());
        for (source, interface, event) in [
            (worksheet.clone(), "DocEvents", "FollowHyperlink"),
            (self.model.workbook_object()?, "WorkbookEvents", "SheetFollowHyperlink"),
            (self.model.application(), "AppEvents", "SheetFollowHyperlink"),
        ] {
            if !session.workbook_events_enabled() {
                break;
            }
            let mut args = vec![AutoValue::Object(self.model.event_hyperlink(session, at)?)];
            if interface != "DocEvents" {
                args.insert(0, AutoValue::Object(worksheet.clone()));
            }
            told = told.and(self.model.with_event_session(session, false, || self.events.raise(&source, interface, event, &args)));
        }
        told
    }

    fn before_close(&self, session: &mut HostSession, cancel: &mut bool) -> Result<(), String> {
        let events_enabled = session.workbook_events_switch();
        self.model
            .with_event_session(session, false, || {
                let workbook = self.model.workbook_object()?;
                let document = self.events.raise_with_cancel(&workbook, "WorkbookEvents", "BeforeClose", &[], cancel);
                if !events_enabled.get() {
                    return document;
                }
                let args = [AutoValue::Object(workbook)];
                let application = self.model.application();
                document.and(self.events.raise_with_cancel(&application, "AppEvents", "WorkbookBeforeClose", &args, cancel))
            })
            .map_err(|error: AutoError| error.description())
    }
    fn sheet_target_event(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        target: &[GridArea],
        document_event: &str,
        sheet_event: &str,
    ) -> Result<(), AutoError> {
        let reference = ReferenceLike::from_areas(target.to_vec())
            .map_err(|error| AutoError::not_modelled(error.to_string(), "dc-17spk"))?;
        self.model.context_changed(session);
        let worksheet = self.model.worksheet_object(sheet)?;
        let workbook = self.model.workbook_object()?;
        let application = self.model.application();
        let mut first_failure = None;
        for (source, interface, event) in [
            (&worksheet, "DocEvents", document_event),
            (&workbook, "WorkbookEvents", sheet_event),
            (&application, "AppEvents", sheet_event),
        ] {
            if !session.workbook_events_enabled() {
                break;
            }
            // Each delivery owns one acquisition of the Range argument.
            let target = AutoValue::Object(self.model.acquire_event_range(session, &reference)?);
            let mut args = Vec::with_capacity(2);
            if interface != "DocEvents" {
                args.push(AutoValue::Object(worksheet.clone()));
            }
            args.push(target);
            let result = self.model.with_event_session(session, false, || {
                self.events.raise(source, interface, event, &args)
            });
            if let Err(error) = result {
                first_failure.get_or_insert(error);
            }
        }
        first_failure.map_or(Ok(()), Err)
    }
}

impl WorkbookEventObserver for AutomationObserver {
    fn hears_clicks(&self, _right: bool) -> bool {
        true
    }

    fn hears_links(&self) -> bool {
        true
    }

    fn context_changed(&self, session: &HostSession) {
        self.model.context_changed(session);
    }

    fn workbook_open(&self, session: &mut HostSession) -> Result<(), String> {
        if self.open_told.take() {
            return Ok(());
        }
        let events_enabled = session.workbook_events_switch();
        self.model
            .with_event_session(session, false, || {
                let workbook = self.model.workbook_object()?;
                let document = self.events.raise(&workbook, "WorkbookEvents", "Open", &[]);
                if !events_enabled.get() {
                    return document;
                }
                let application = self.events.raise(
                    &self.model.application(),
                    "AppEvents",
                    "WorkbookOpen",
                    &[AutoValue::Object(workbook)],
                );
                document.and(application)
            })
            .map_err(|error: AutoError| error.description())
    }

    fn worksheet_change(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        self.sheet_target_event(session, sheet, target, "Change", "SheetChange")
            .map_err(|error| error.description())
    }

    fn selection_changed(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        target: &[GridArea],
    ) -> Result<(), String> {
        self.sheet_target_event(
            session,
            sheet,
            target,
            "SelectionChange",
            "SheetSelectionChange",
        )
        .map_err(|error| error.description())
    }

    fn document_event(&self, session: &mut HostSession, event: &crate::DocumentEvent, cancel: &mut bool) -> Result<(), String> {
        let (window, active) = match *event {
            crate::DocumentEvent::WindowActivation { window, active, .. } => (window, active),
            // Otherwise whoever makes the workbook tells the program or add-in, which hears of no workbook before it has one
            // (`announce`, automation/program.rs).
            crate::DocumentEvent::NewWorkbook if self.from_start.take() => {
                return self.model.announce(session, self.events.as_ref()).map_err(|error| error.description());
            }
            crate::DocumentEvent::NewWorkbook => return Ok(()),
            crate::DocumentEvent::BeforeClose => return self.before_close(session, cancel),
            crate::DocumentEvent::WorkbookActivation { active, .. } => {
                let (own, whole) = if active { ("Activate", "WorkbookActivate") } else { ("Deactivate", "WorkbookDeactivate") };
                return self.book_event(session, own, whole, |_| Ok(Vec::new()), None);
            }
            crate::DocumentEvent::BeforePrint => {
                return self.book_event(session, "BeforePrint", "WorkbookBeforePrint", |_| Ok(Vec::new()), Some(cancel));
            }
            crate::DocumentEvent::AfterSave { success } => {
                return self.book_event(session, "AfterSave", "WorkbookAfterSave", |_| Ok(vec![AutoValue::Bool(success)]), None);
            }
            crate::DocumentEvent::NewSheet { sheet } => {
                return self.book_event(session, "NewSheet", "WorkbookNewSheet", |model| Ok(vec![AutoValue::Object(model.sheet_object(sheet)?)]), None);
            }
            crate::DocumentEvent::SheetActivate { sheet } => return self.sheet_shown(session, sheet, "Activate", "SheetActivate"),
            crate::DocumentEvent::SheetDeactivate { sheet } => return self.sheet_shown(session, sheet, "Deactivate", "SheetDeactivate"),
            crate::DocumentEvent::BeforeDoubleClick { at } => {
                return self.before_click(session, &[GridArea::cell(at)], ["BeforeDoubleClick", "SheetBeforeDoubleClick"], cancel);
            }
            crate::DocumentEvent::Chart { sheet, ref part, event } => {
                return self.model.with_event_session(session, false, || {
                    let (name, args) = event.parts();
                    let args: Vec<_> = args.iter().map(|value| AutoValue::I4(*value)).collect();
                    self.events.raise(&self.model.event_chart(sheet, part)?, "ChartEvents", name, &args)
                }).map_err(|error: AutoError| error.description());
            }
            crate::DocumentEvent::QueryTable { sheet, key, success } => {
                return self.model.with_event_session(session, false, || {
                    let query = self.model.event_query(sheet, key)?;
                    match success {
                        None => self.events.raise_with_cancel(&query, "RefreshEvents", "BeforeRefresh", &[], cancel),
                        Some(success) => self.events.raise(&query, "RefreshEvents", "AfterRefresh", &[AutoValue::Bool(success)]),
                    }
                }).map_err(|error: AutoError| error.description());
            }
            crate::DocumentEvent::BarPressed { .. } | crate::DocumentEvent::Reference { .. } => {
                let told = self.model.object_events(event);
                return self.model.with_event_session(session, false, || {
                    for own in told {
                        let mut args: Vec<_> = own.about.into_iter().map(AutoValue::Object).collect();
                        // `handled` of the VBA editor's Click comes before CancelDefault.
                        args.extend((1..own.flags).map(|_| AutoValue::Bool(false)));
                        match own.flags {
                            0 => self.events.raise(&own.source, own.interface, own.name, &args)?,
                            _ => self.events.raise_with_cancel(&own.source, own.interface, own.name, &args, cancel)?,
                        }
                    }
                    Ok(())
                }).map_err(|error: AutoError| error.description());
            }
            crate::DocumentEvent::FollowHyperlink { at } => {
                return self.link_followed(session, at).map_err(|error| error.description());
            }
            crate::DocumentEvent::BeforeRightClick { ref areas } => {
                return self.before_click(session, areas, ["BeforeRightClick", "SheetBeforeRightClick"], cancel);
            }
        };
        let name = if active { "WindowActivate" } else { "WindowDeactivate" };
        let events_enabled = session.workbook_events_switch();
        self.model.with_event_session(session, false, || {
            let workbook = self.model.workbook_object()?;
            let window = AutoValue::Object(self.model.workbook_window_object(window)?);
            let document = self.events.raise(&workbook, "WorkbookEvents", name, std::slice::from_ref(&window));
            if !events_enabled.get() {
                return document;
            }
            let application = self.events.raise(&self.model.application(), "AppEvents", name, &[AutoValue::Object(workbook), window]);
            document.and(application)
        }).map_err(|error: AutoError| error.description())
    }

    fn worksheet_calculate(&self, session: &mut HostSession, sheet: SheetId) -> Result<(), String> {
        let events_enabled = session.workbook_events_switch();
        self.model
            .with_event_session(session, false, || {
                let worksheet = self.model.worksheet_object(sheet)?;
                let workbook = self.model.workbook_object()?;
                let document = self.events.raise(&worksheet, "DocEvents", "Calculate", &[]);
                if !events_enabled.get() {
                    return document;
                }
                let args = [AutoValue::Object(worksheet)];
                let book = self
                    .events
                    .raise(&workbook, "WorkbookEvents", "SheetCalculate", &args);
                if !events_enabled.get() {
                    return document.and(book);
                }
                let application = self.events.raise(
                    &self.model.application(),
                    "AppEvents",
                    "SheetCalculate",
                    &args,
                );
                document.and(book).and(application)
            })
            .map_err(|error: AutoError| error.description())
    }

    fn after_calculate(&self, session: &mut HostSession) -> Result<(), String> {
        self.model
            .with_event_session(session, false, || {
                self.events.raise(
                    &self.model.application(),
                    "AppEvents",
                    "AfterCalculate",
                    &[],
                )
            })
            .map_err(|error| error.description())
    }

    fn before_save(
        &self,
        session: &mut HostSession,
        operation: crate::SaveOperation,
        cancel: &mut bool,
    ) -> Result<(), String> {
        let events_enabled = session.workbook_events_switch();
        self.model
            .with_event_session(session, false, || {
                let workbook = self.model.workbook_object()?;
                let save_as_ui = AutoValue::Bool(operation == crate::SaveOperation::SaveAsDialog);
                let document = self.events.raise_with_cancel(
                    &workbook,
                    "WorkbookEvents",
                    "BeforeSave",
                    &[save_as_ui.clone()],
                    cancel,
                );
                if !events_enabled.get() {
                    return document;
                }
                let application = self.events.raise_with_cancel(
                    &self.model.application(),
                    "AppEvents",
                    "WorkbookBeforeSave",
                    &[AutoValue::Object(workbook), save_as_ui],
                    cancel,
                );
                document.and(application)
            })
            .map_err(|error: AutoError| error.description())
    }
}

fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() {
        Ok(())
    } else {
        Err(geometry::bad_count())
    }
}
fn book_name(full: &str) -> &str {
    full.rsplit(['/', '\\']).next().unwrap_or(full)
}
fn book_path(full: &str) -> &str {
    match full.rfind(['/', '\\']) {
        Some(n) if n == 0 || (n == 2 && full.as_bytes()[1] == b':') => &full[..n + 1],
        Some(n) => &full[..n],
        None => "",
    }
}

fn windows_drive(path: &str) -> Option<&str> {
    match path.as_bytes() {
        [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic() => Some(&path[..2]),
        _ => None,
    }
}

fn external_book_path(book: &calc_doc_model::ExternalBook, workbook: &str) -> Option<String> {
    [book.target.as_deref(), book.absolute_target.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|target| windows_link_path(target, workbook))
}

/// Interpret saved Windows workbook paths without opening the link or consulting the filesystem.
fn windows_link_path(saved: &str, workbook: &str) -> Option<String> {
    let file_url = saved
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:///"));
    let path = if file_url {
        let path = &saved[8..];
        if path.contains('%') {
            return None;
        }
        path
    } else {
        saved
    };
    if path
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '|' | '<' | '>' | '?'))
    {
        return None;
    }
    let path = path.replace('/', "\\");
    if windows_drive(&path).is_some() || path.starts_with(r"\\") {
        Some(path)
    } else if file_url || path.starts_with('\\') {
        let rooted = format!("\\{}", path.trim_start_matches('\\'));
        if let Some(drive) = windows_drive(workbook) {
            Some(format!("{drive}{rooted}"))
        } else {
            Some(rooted)
        }
    } else {
        None
    }
}
fn sheet_name(meta: &BookView, sheet: SheetId) -> Result<String, AutoError> {
    meta.model
        .sheet_by_id(sheet)
        .map(|s| s.name().text().to_string_lossy())
        .ok_or_else(|| AutoError::not_modelled("Range worksheet was deleted", OWNER))
}
fn auto_value(value: &CalcValue) -> Reply {
    Ok(match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => AutoValue::Empty,
        CoreRef::Number(n) => AutoValue::R8(n),
        CoreRef::Logical(v) => AutoValue::Bool(v),
        CoreRef::Text(v) => AutoValue::Text(v.clone()),
        CoreRef::Error(e) => AutoValue::Error(match e {
            WorksheetErrorCode::Null => 2000,
            WorksheetErrorCode::Div0 => 2007,
            WorksheetErrorCode::Value => 2015,
            WorksheetErrorCode::Ref => 2023,
            WorksheetErrorCode::Name => 2029,
            WorksheetErrorCode::Num => 2036,
            WorksheetErrorCode::NA => 2042,
            WorksheetErrorCode::GettingData => 2043,
            WorksheetErrorCode::Spill => 2045,
            _ => return Err(AutoError::not_modelled("Range.Value error code", OWNER)),
        }),
        _ => return Err(AutoError::not_modelled("Range.Value cell kind", OWNER)),
    })
}
// A macro read of a cache or an uncertified value is admitted, as Excel returns the loaded cache;
// the host records the observation with its provenance so the use stays traceable.
fn observed_provenance(value: &ProjectedValue) -> Option<crate::ObservedProvenance> {
    use crate::ObservedProvenance as P;
    match value {
        ProjectedValue::FileCached(_) => Some(P::FileCache),
        ProjectedValue::Stale(_) => Some(P::Stale),
        ProjectedValue::Calculated { calculation, .. } => {
            if calculation.reads_external_links() {
                Some(P::ExternalLink)
            } else if calculation.held_by_circular_rule() {
                Some(P::CircularHeld)
            } else {
                match calculation.stamp() {
                    None => Some(P::Uncertified),
                    Some(stamp)
                        if stamp.reads.uses_imported_cache
                            || stamp.reads.uses_boundary_cache
                            || stamp.reads.legacy_boundary
                            || !stamp.reads.observations.is_empty() =>
                    {
                        Some(P::CachedInputs)
                    }
                    Some(_) => None,
                }
            }
        }
        _ => None,
    }
}

fn observe_macro_value(session: &HostSession, observation: crate::MacroObservation, scalar: bool) {
    session.record_macro_observation(observation);
    if scalar && VALUE_OBSERVATION.is_set() {
        VALUE_OBSERVATION.with(|tag| tag.set(session.tag_macro_observation(observation)));
    }
}

fn read_session(
    session: &HostSession,
    area: GridArea,
    strict_provenance: bool,
) -> Result<CalcValue, AutoError> {
    if area.cell_count() > 1_048_576 {
        return Err(AutoError::not_modelled(
            "Automation range materialization limit",
            OWNER,
        ));
    }
    let mut cells = Vec::with_capacity(area.cell_count() as usize);
    for row in area.first().row()..=area.last().row() {
        for col in area.first().column()..=area.last().column() {
            cells.push(CellKey::new(area.sheet(), row, col).expect("cell in valid area"));
        }
    }
    let page = crate::project(session.host(), &ProjectionRequest { cells })
        .map_err(|e| AutoError::not_modelled(e.to_string(), OWNER))?;
    let values = page
        .cells()
        .iter()
        .map(|cell| match cell.value() {
            value if strict_provenance && observed_provenance(value).is_some() => {
                observe_macro_value(
                    session,
                    crate::MacroObservation {
                        at: cell.at(),
                        provenance: observed_provenance(value).expect("checked"),
                    },
                    area.cell_count() == 1,
                );
                match value {
                    ProjectedValue::Calculated { value: v, .. } => Ok(v.clone()),
                    ProjectedValue::FileCached(cache) => Ok(cache.value().to_value()),
                    ProjectedValue::Stale(stale) => Ok(stale.displayed_value().unwrap_or_else(CalcValue::empty)),
                    _ => unreachable!("only cached or calculated values carry provenance"),
                }
            }
            ProjectedValue::Empty => Ok(CalcValue::empty()),
            ProjectedValue::Literal(v) | ProjectedValue::Calculated { value: v, .. } => {
                Ok(v.clone())
            }
            // Automation observes Excel's current cache. This is never counted as a calculation;
            // invocation reads above always go through the evaluator's admitted read service.
            ProjectedValue::FileCached(cache) => Ok(cache.value().to_value()),
            ProjectedValue::Stale(stale) => Ok(stale.displayed_value().unwrap_or_else(CalcValue::empty)),
            ProjectedValue::NotModeled { .. } => Err(AutoError::not_modelled(
                "Range.Value read an unmodelled formula",
                OWNER,
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() == 1 {
        return Ok(values.into_iter().next().expect("one cell"));
    }
    calc_value::CalcArray::new(
        calc_value::ArrayShape {
            rows: area.row_count() as usize,
            cols: area.column_count() as usize,
        },
        values,
    )
    .map(CalcValue::array)
    .ok_or_else(|| AutoError::not_modelled("Range.Value array shape", OWNER))
}

/// One worksheet function on the cells of `session`. `now` is the time it reads, or else that of the last calculation,
/// and `dates` how it counts dates, or else as the workbook does.
fn function_on(
    session: &HostSession,
    strict: bool,
    target: calc_func::FunctionCallTarget<'_>,
    name: &str,
    args: &[CalcValue],
    now: Option<f64>,
    dates: Option<calc_func::locale::DateSystem>,
) -> Result<CalcValue, AutoError> {
    let mut environment = session.host().entry_environment();
    environment.date_system = dates.unwrap_or(environment.date_system);
    environment.now = now.or(environment.now);
    let numeric = session.host().recalc_context().numeric;
    let mut random = target
        .uses_context(calc_catalogue::ContextFacility::Random)
        .then(|| session.host().engine.direct_function_random());
    let mut reader = SessionCells(session, strict);
    let mut services = calc_func::EvalServices::with_cells(&numeric, &mut reader).with_environment(&environment);
    if let Some(random) = &mut random {
        services = services.with_random(random);
    }
    worksheet_function::catalogue_call(name, args, &mut services)
}
struct SessionCells<'a>(&'a HostSession, bool);
/// The part of a large area that holds anything, in bands of rows from the top down, none of them larger than one read allows.
fn held_bands(host: &crate::HostState, area: GridArea) -> Vec<GridArea> {
    const MOST: u64 = 1_048_576;
    let sheet = area.sheet();
    let rectangle = |(top, left, bottom, right): (u32, u32, u32, u32)| {
        let key = |row, column| CellKey::new(sheet, row, column).expect("a cell of the area");
        GridArea::new(key(top, left), key(bottom, right)).expect("corners in order")
    };
    let mut held: Vec<_> = host.occupied_areas(sheet).into_iter()
        .filter_map(|part| part.intersection(area))
        .map(|part| (part.first().row(), part.first().column(), part.last().row(), part.last().column()))
        .collect();
    held.sort_unstable();
    let mut bands: Vec<(u32, u32, u32, u32)> = Vec::new();
    for part in held {
        if let Some(band) = bands.last_mut() {
            let both = (band.0, band.1.min(part.1), band.2.max(part.2), band.3.max(part.3));
            let small = u64::from(both.2 - both.0 + 1) * u64::from(both.3 - both.1 + 1) <= MOST;
            if part.0 <= band.2 || (part.0 == band.2 + 1 && small) {
                *band = both;
                continue;
            }
        }
        bands.push(part);
    }
    bands.into_iter()
        .flat_map(|(top, left, bottom, right)| {
            let rows = (MOST / u64::from(right - left + 1)) as u32;
            (top..=bottom).step_by(rows as usize).map(move |from| (from, left, bottom.min(from.saturating_add(rows - 1)), right))
        })
        .map(rectangle)
        .collect()
}

impl calc_func::CellReader for SessionCells<'_> {
    fn read_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> std::ops::ControlFlow<()>,
    ) -> Result<(), calc_func::Unreadable> {
        // Beyond what the sheet holds there are only blanks, which nobody waits for: `CountA(Cells)`.
        let bands = if area.cell_count() > 1024 { held_bands(self.0.host(), area) } else { vec![area] };
        for area in bands {
            let value = read_session(self.0, area, self.1).map_err(|_| calc_func::Unreadable)?;
            let Some(array) = value.as_array() else {
                if visit(area.first(), &value).is_break() {
                    return Ok(());
                }
                continue;
            };
            for (index, value) in array.iter_row_major().enumerate() {
                let at = CellKey::new(
                    area.sheet(),
                    area.first().row() + index as u32 / area.column_count(),
                    area.first().column() + index as u32 % area.column_count(),
                )
                .expect("area cell");
                if visit(at, value).is_break() {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<calc_func::SubtotalExclusions> {
        let host = self.0.host();
        let mut left_out = calc_func::SubtotalExclusions {
            nested_subtotals: host.engine.subtotal_cells_in(area),
            ..Default::default()
        };
        let rows = (area.first().row(), area.last().row());
        for (row, why) in host.model().definitions().hidden_rows(area.sheet(), rows.0, rows.1) {
            match why {
                crate::RowHidden::Manual => left_out.hidden_rows.push(row),
                crate::RowHidden::Filtered => left_out.filtered_rows.push(row),
            }
        }
        left_out.hidden_rows.extend(host.engine.rows_hidden_by_default(host.model(), area));
        if host.model().definitions().hidden_rows_count_as_filtered(area.sheet()) {
            left_out.filtered_rows.append(&mut left_out.hidden_rows);
            left_out.filtered_rows.sort_unstable();
        }
        Some(left_out)
    }
}

impl crate::runtime::BookHandle for WorkbookAutomation {
    fn into_automation(self: Rc<Self>) -> Option<Rc<WorkbookAutomation>> {
        Some(self)
    }
    fn book_identity(&self) -> Result<u64, AutoError> {
        self.workbook_identity()
    }
    fn book_full_name(&self) -> Result<String, AutoError> {
        { let meta = self.metadata()?; Ok(self.book_full_name(&meta)) }
    }
    fn is_lent(&self) -> bool {
        WorkbookAutomation::is_lent(self)
    }
    fn invoke_in(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        calc_object_model::ObjectModel::invoke(self, target, call)
    }
    fn release_held(&self, target: &ObjectRef) {
        calc_object_model::ObjectModel::released(self, target)
    }
    fn session_changed(&self, session: &HostSession) {
        self.context_changed(session)
    }
    fn with_loaned_session(
        &self,
        call: &mut dyn FnMut(&mut HostSession) -> Result<(), AutoError>,
    ) -> Option<Result<(), AutoError>> {
        let mut outcome = None;
        let status = event_loan(self, |loan| {
            loan.write(&mut |session| {
                outcome = Some(call(session));
                Ok(AutoValue::Empty)
            })
        })?;
        Some(status.and_then(|_| outcome.take().expect("the loan ran the call once")))
    }
}
