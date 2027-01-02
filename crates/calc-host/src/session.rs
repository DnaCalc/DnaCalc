//! The session a skin works through: intents in, receipts and deltas out, independent of any UI
//! toolkit. A grid, a notebook, a tree or a canvas skin, a headless tool or a test all drive one
//! [`HostSession`] the same way:
//!
//! - [`HostSession::dispatch`] takes a [`SkinIntent`]: a cell entry, a multi-cell edit, undo,
//!   redo, recalculation, the calculation mode, the selection, or a subscription's interest. Each
//!   edit commits as one transaction ([`crate::dispatch`]) and is one undo step; unless the
//!   host's calculation mode ([`HostState::calc_mode`]) is [`CalcMode::Manual`], the workbook is
//!   recalculated after each commit, an undo's and a redo's included. Every intent gets an [`IntentReceipt`] and is logged as an
//!   [`IntentRecord`], which [`replay`] can dispatch again against another session.
//! - [`HostSession::subscribe`] registers a [`DeltaSink`] for an [`Interest`] (an area, a sheet,
//!   or the selection: "viewing is subscribing"). The sink first gets the interest's cells as
//!   they stand ([`HostDelta::reset`]), then, after each committed transaction and each
//!   recalculation, a [`HostDelta`] holding every cell of the interest whose input, value or
//!   provenance changed ([`crate::ProjectedCell`]); a cell that became empty is delivered as
//!   empty. Moving the interest ([`SkinIntent::SetInterest`], or a new selection for a selection
//!   interest) delivers the new interest's cells as a reset.
//!
//! A delta is computed by projecting the interest's cells ([`crate::project`]) before and after
//! the change and keeping the cells that differ, so it carries exactly what a fresh projection of
//! the interest would show; [`DeltaMirror`] applies the deltas a sink receives.
//!
//! Ported from DnaTreeCalc (commit bf6dfd7): the intent vocabulary, receipts, audited intent log
//! and replay of `src/dnacalc-skin-ir/src/intent.rs` (`WorkspaceIntent`'s grid, undo, redo,
//! recalculation, selection and grid-interest intents; `IntentReceipt`, `IntentRecord`,
//! `ReplayOutcome`, `replay`), the selection of `src/dnacalc-skin-ir/src/selection.rs`, the
//! "viewing is subscribing" grid interest and the before-and-after projection diff of
//! `src/dnacalc-host-core/src/lib.rs` (`SetGridInterest`, `GridChanged`), and the delta mirror of
//! `src/dnacalc-skin-ir/src/session_channel.rs` (`apply_delta`). Left behind: node and tree
//! identities, candidates, scenarios, sweeps, personas and Leptos signals.

use crate::command::{CellEdit, CommandError, CommandReceipt, dispatch_slice};
use crate::entry::{EntryRefusal, interpret_entry_at, interpret_entry_in, read_entry_at};
use crate::entry_format::TypedEntry;
use crate::history::{History, Inverse, Irreversible, MacroCheckpoint, Selection, Shown, Step, Way, inverse};
use crate::project::{ProjectedCell, ProjectedValue, ProjectionRequest, project};
use crate::recalc::{HostProgress, calculate, calculate_full, step};
use crate::save::SaveFailed;
use crate::state::{HostOptions, HostState, OpenFailure};
use calc_doc::{CalcMode, OpenPolicy, PackageRead, PackageWrite, SavePolicy, SaveReceipt};
use calc_doc_model::value::ExcelText;
use calc_doc_model::value::{CellKey, GridArea, SheetId};
use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, AxisEdit, CellInput, FormulaForm, FormulaText,
};
use calc_engine::{CalcTick, Unobserved, WorkBudget};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;
use std::{cell::{Cell, RefCell}, rc::Rc};

/// The number of undo steps a session keeps (Excel's default).
pub const UNDO_LIMIT: usize = 100;

/// The undo steps together keep at most about this many cells, some hundred megabytes: older steps go sooner when they
/// wrote large ranges (dc-9v55h). The latest step always stays.
const UNDO_CELLS: usize = 2_000_000;

/// The intent log keeps at least this many of the latest records and at most twice as many, so
/// the selection and interest moves a skin dispatches as it is used do not grow it without bound
/// (dc-rif): when it reaches twice this many, the older half is dropped. It is kept only when asked for
/// ([`HostSession::record_intents`]).
pub const INTENT_LOG_LIMIT: usize = 10_000;

/// What a subscription watches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Interest {
    /// The cells of one area.
    Area(GridArea),
    /// Several bounded windows of the same projection, such as frozen panes and the scrolling body.
    Areas(Vec<GridArea>),
    /// Every cell of one sheet.
    Sheet(SheetId),
    /// The cells of the session's selection, its active cell and its areas, following it as it
    /// changes.
    Selection,
}

/// A subscription's identity within its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubscriptionId(u64);

impl SubscriptionId {
    /// Returns the numeric subscription identifier within this session.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// What a [`HostDelta`] follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeltaCause {
    /// A provider input changed the projection at the current workbook revision.
    ExternalInputsChanged {
        /// Authored revision at which the new external input became visible.
        revision: AuthoredRevision,
    },
    /// The workbook’s callable registrations or invoking services changed.
    CallablesChanged {
        /// Authored revision after the callable change.
        revision: AuthoredRevision,
    },
    /// The subscription was registered: its interest's cells as they stand.
    Subscribed,
    /// The subscription's interest moved (a new area, or a new selection for a selection
    /// interest): the new interest's cells as they stand.
    InterestMoved,
    /// A transaction committed this revision.
    Committed {
        /// Revision created by the committed transaction.
        revision: AuthoredRevision,
    },
    /// A recalculation of this revision published a generation.
    Recalculated {
        /// Identity of the published calculation unit.
        publication: calc_engine::contract::PublicationUnitId,
        /// Authored revision evaluated by this publication.
        revision: AuthoredRevision,
        /// Calculation generation delivered by this publication.
        tick: CalcTick,
    },
    /// A recalculation of this revision published nothing; the results it would have replaced
    /// are stale ([`crate::StaleCause::RecalcFailed`]).
    RecalcFailed {
        /// Revision whose calculation did not publish replacement results.
        revision: AuthoredRevision,
    },
    /// Cancellation changed the live display of waiting formulas.
    CalculationCancelled {
        /// Authored revision at cancellation.
        revision: AuthoredRevision,
    },
}

/// The cells of a subscription's interest that changed.
#[derive(Clone, Debug, PartialEq)]
pub struct HostDelta {
    /// Identifies the subscriber receiving this delta.
    pub subscription: SubscriptionId,
    /// Counts the deltas of this subscription from 1, so a mirror can see a gap.
    pub seq: u64,
    /// The session change that produced the delta.
    pub cause: DeltaCause,
    /// The authored revision the cells were projected at.
    pub authored: AuthoredRevision,
    /// The cells are the whole interest as it stands: every cell not among them is empty.
    pub reset: bool,
    /// The changed cells (or, on a reset, every cell of the interest that is not empty), in cell
    /// order. A cell that became empty is here with no input and [`ProjectedValue::Empty`].
    pub cells: Vec<ProjectedCell>,
}

/// Where a subscription's deltas go: any closure, so a skin of any toolkit can forward them.
pub type DeltaSink = Box<dyn FnMut(&HostDelta)>;

/// What a skin asks of the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkinIntent {
    /// A typed workbook command, prepared and committed entirely by the host.
    Command(crate::WorkbookCommand),
    /// Text typed into a cell, read as Excel reads a cell entry ([`crate::interpret_entry`]): a
    /// formula, a value, or, for an empty text, a clear. One transaction, one undo step.
    EnterCell {
        /// Cell receiving the edit.
        at: CellKey,
        /// Raw Excel cell entry.
        text: String,
    },
    /// One validated entry and its layout metadata in the same undo group.
    EnterCellAndLayout {
        /// The worksheet cell receiving the entry.
        at: CellKey,
        /// Raw cell entry as typed by the user.
        text: String,
        /// Layout edits committed in the same transaction as the entry.
        layout: Vec<calc_doc_model::SkinLayoutEdit>,
    },
    /// Enter one source across the current selection, relocating formulas from its active cell.
    /// All entries are validated before one transaction and one undo step.
    EnterSelection {
        /// Raw Excel cell entry to apply across the selection.
        text: String,
    },
    /// Entries typed over areas without touching the selection (an Automation `Range.Formula`
    /// put): each text is read and relocated as `EnterSelection` does over its own area, and all
    /// of them are one transaction and one undo step.
    EnterEntries {
        /// Areas and their entries, each interpreted at its own starting cell.
        entries: Vec<(GridArea, ProgramEntry)>,
        /// The dialect selected by the formula property that supplied the entries.
        form: FormulaForm,
        /// Whether texts read under the user's region (Range.Formula2Local), not as US English.
        regional: bool,
    },
    /// Values that a program puts into the cells of `entered`: the edits as one transaction, then what a table does
    /// after an entry there.
    EnterValues {
        /// Authored model edits in application order.
        edits: Vec<CellEdit>,
        /// The cells that got the values.
        entered: GridArea,
    },
    /// Cell edits (values, formulas and clears, over any cells) applied in order as one
    /// transaction and one undo step.
    Edit {
        /// Authored model edits in application order.
        edits: Vec<CellEdit>,
    },
    /// [`Self::Edit`] with formulas that come from the cells of `sources`: under Manual calculation they show the values
    /// of those cells.
    EditFrom {
        /// Authored model edits in application order.
        edits: Vec<CellEdit>,
        /// Where their formulas come from.
        sources: Vec<crate::ShownFrom>,
    },
    /// Inserts or deletes rows or columns of a sheet, as one transaction and one undo step: the
    /// cells and what moves with them shift, and references adjust as Excel's do (a reference
    /// to a deleted cell becomes #REF!). Undo brings back the revision before it.
    EditAxis(AxisEdit),
    /// Takes back the last edit not yet undone, as a new transaction.
    Undo,
    /// Restore the authored state and supported application settings before the last macro.
    RestoreMacroCheckpoint(calc_session_types::EntryId),
    /// Commits again the last edit undone, as a new transaction.
    Redo,
    /// Recalculates the workbook now, whatever the calculation mode ([`crate::calculate`]: what
    /// Excel's Calculate Now does).
    Recalculate,
    /// Force workbook calculation and retain the evaluator entries of this command.
    CalculateObserved,
    /// Rebuild formula bindings/dependencies, then force every workbook formula.
    /// Active cell work blocks admission. A retained name handle expires when
    /// this command resets binding authority, before it can enter more user code.
    Rebuild,
    /// Explicit exact-area calculation. An eligible formula cache outside the areas can supply
    /// a P02 boundary read, with cache provenance and separate coverage.
    CalculateRange {
        /// Explicit worksheet areas to calculate.
        areas: Vec<GridArea>,
    },
    /// Explicit SliceV1 scope and selection. Manual range calculation normalizes to ForceAll
    /// through `CalculateRange`; this request preserves the supplied selection.
    Calculate {
        /// Exact calculation scope requested by the caller.
        scope: calc_engine::CalcScope,
        /// How eligible formulas within the scope are selected.
        selection: calc_engine::EvalSelection,
    },
    /// Sets the host's calculation mode; leaving manual mode recalculates.
    SetCalcMode(CalcMode),
    /// Sets `Application.CalculateBeforeSave` (dc-oxh8w.53).
    SetCalculateBeforeSave(bool),
    /// Calculates under this numeric mode from now on, and every formula again when it is another one.
    SetNumericMode(calc_doc_model::value::NumericMode),
    /// Answers as this version of Excel from now on, and calculates every formula again when it is another one.
    SetExcelVersion(calc_func::ExcelVersion),
    /// Reads and shows numbers and dates in this region from now on, and calculates every formula again when it is another one.
    SetRegion(crate::FormatProfile),
    /// Counts the workbook's dates from 1904, or from 1900, from now on (`Workbook.Date1904`). No formula is calculated for it
    /// and it can't be undone, as in Excel.
    SetDate1904(bool),
    /// Sets `Workbook.PrecisionAsDisplayed` to false.
    SetFullPrecision,
    /// Enables `Workbook.PrecisionAsDisplayed` and rounds the workbook's numeric inputs.
    SetDisplayedPrecision,
    /// Moves the selection. A selection interest follows it.
    Select(Selection),
    /// Moves a subscription's interest.
    SetInterest {
        /// Subscription whose projection should move.
        subscription: SubscriptionId,
        /// The new set of cells to project.
        interest: Interest,
    },
    /// Copies the cells of `from` into `to` as Excel's copy and paste does: values as they are,
    /// formulas relocated, `to` filled by repeating `from` (a fill down or right is the copy of
    /// its first row or column over the rest), a single cell taking `from`'s shape
    /// ([`crate::CopyRefusal`] says what is refused). With `cut`, a move: the source's cells go to
    /// the target, the source is emptied, and every reference to the moved cells follows them, as
    /// Excel's cut and paste does. One transaction, one undo step (dc-09v).
    Copy {
        /// Source cells being copied or moved.
        from: GridArea,
        /// Requested destination of the copy or move.
        to: GridArea,
        /// Whether to move the cells and update references to them.
        cut: bool,
    },
}

/// Why an intent changed nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum IntentError {
    /// A workbook command was refused before committing any edit.
    Workbook(String),
    /// The entered text is refused.
    Entry(EntryRefusal),
    /// The transaction was refused; the workbook is as it was.
    Command(CommandError),
    /// The operation requires an active selection.
    EmptySelection,
    /// The session has no earlier edit to undo.
    NothingToUndo,
    /// The session has no undone edit to redo.
    NothingToRedo,
    /// The step an undo would take back cannot be undone; it stays the last step.
    Irreversible(Irreversible),
    /// The macro left a checkpoint that the operator can restore explicitly.
    MacroCheckpointRequired(String),
    /// No subscription of this session has this identity.
    UnknownSubscription(SubscriptionId),
    /// The workbook holds no sheet with this identity.
    UnknownSheet(SheetId),
    /// The copy was refused; the workbook is as it was.
    Copy(crate::copy::CopyRefusal),
    /// The cell's data validation, a stop rule, does not allow the entry (dc-6yw).
    Validation(crate::validation::ValidationFailure),
}

impl fmt::Display for IntentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IntentError::Workbook(reason) => f.write_str(reason),
            IntentError::Entry(refusal) => write!(f, "the entry was refused: {refusal}"),
            IntentError::Command(error) => write!(f, "the edit was refused: {error}"),
            IntentError::EmptySelection => f.write_str("there is no active selection"),
            IntentError::NothingToUndo => f.write_str("there is nothing to undo"),
            IntentError::NothingToRedo => f.write_str("there is nothing to redo"),
            IntentError::Irreversible(irreversible) => {
                write!(f, "the last edit cannot be undone: {irreversible}")
            }
            IntentError::MacroCheckpointRequired(procedure) => {
                write!(f, "Use Restore workbook before {procedure}.")
            }
            IntentError::UnknownSubscription(id) => {
                write!(f, "the session has no subscription {}", id.get())
            }
            IntentError::UnknownSheet(sheet) => write!(f, "the workbook holds no sheet {sheet:?}"),
            IntentError::Validation(failure) => write!(f, "{failure}"),
            IntentError::Copy(refusal) => write!(f, "the copy was refused: {refusal}"),
        }
    }
}

impl std::error::Error for IntentError {}

/// What one dispatched intent did.
#[derive(Debug, PartialEq)]
pub struct IntentReceipt {
    /// The source of the dispatched command, used for event ordering.
    pub ingress: CommandIngress,
    /// The intent's place in the session's log, from 1.
    pub seq: u64,
    /// The synchronous command whose handler issued this command, if any.
    pub parent: Option<u64>,
    /// The typed refusal if the command was rejected.
    pub error: Option<IntentError>,
    /// The transaction the intent committed, if any.
    pub committed: Option<CommandReceipt>,
    /// The recalculation the intent ran, if any.
    pub recalc: Option<HostProgress>,
    /// The authored revision after the intent.
    pub revision: AuthoredRevision,
    /// The number of deltas delivered to sinks.
    pub deltas: usize,
}

impl IntentReceipt {
    /// Reports whether the session accepted the command.
    pub fn accepted(&self) -> bool {
        self.error.is_none()
    }
}

/// One intent of the session's log, with its outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntentRecord {
    /// The host that recorded the command; replay may rebind only plans from this scope.
    scope: u64,
    /// Sequence number assigned when the intent was dispatched.
    pub seq: u64,
    /// Sequence number of the enclosing command if issued by a synchronous handler.
    pub parent: Option<u64>,
    /// The source of the dispatched command.
    pub ingress: CommandIngress,
    /// The original typed command.
    pub intent: SkinIntent,
    /// Whether the dispatch was accepted.
    pub accepted: bool,
    /// The authored revision after the intent.
    pub revision: AuthoredRevision,
}

/// P22 records ordinary COM writes separately from UI edits. This source is
/// retained in the log because it determines the event observation position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandIngress {
    /// An edit issued by the application’s user interface.
    UserInterface,
    /// A command issued through the Automation interface.
    Automation,
}

/// What [`replay`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplayOutcome {
    /// Number of root commands dispatched during replay.
    pub dispatched: usize,
    /// Number of dispatched root commands that were accepted.
    pub accepted: usize,
    /// Root records whose acceptance or nested command transcript differed, plus
    /// child records whose recorded parent ancestry is missing or cyclic.
    pub mismatches: Vec<u64>,
}

/// Dispatches root intents in order; synchronous handler commands are regenerated by their
/// owner, never replayed a second time. Counts where the root outcome
/// differs from the record's. A rejected record must be rejected again for a faithful replay.
pub fn replay(records: &[IntentRecord], session: &mut HostSession) -> ReplayOutcome {
    session.record_intents();
    let mut outcome = ReplayOutcome::default();
    let parents: BTreeMap<_, _> = records.iter().map(|r| (r.seq, r.parent)).collect();
    let root = |mut seq| {
        for _ in 0..=parents.len() {
            match parents.get(&seq) {
                Some(Some(parent)) => seq = *parent,
                Some(None) => return Some(seq),
                None => return None,
            }
        }
        None
    };
    outcome.mismatches.extend(
        records
            .iter()
            .filter(|r| r.parent.is_some() && root(r.seq).is_none())
            .map(|r| r.seq),
    );
    for record in records.iter().filter(|record| record.parent.is_none()) {
        // Nested commands are regenerated by their owning handlers, once.
        let intent = match record.intent.clone() {
            SkinIntent::Command(crate::WorkbookCommand::Paste(plan)) => SkinIntent::Command(
                crate::WorkbookCommand::Paste(plan.for_replay(session.host(), record.scope)),
            ),
            intent => intent,
        };
        let receipt = session.dispatch_from(record.ingress, intent);
        outcome.dispatched += 1;
        if receipt.accepted() {
            outcome.accepted += 1;
        }
        let expected = records
            .iter()
            .filter(|r| r.parent.is_some() && root(r.seq) == Some(record.seq))
            .map(|r| {
                (
                    r.seq.checked_sub(record.seq),
                    r.parent.and_then(|p| p.checked_sub(record.seq)),
                    r.ingress,
                    &r.intent,
                    r.accepted,
                )
            })
            .collect::<Vec<_>>();
        let observed = session
            .intent_log()
            .iter()
            .filter(|r| r.seq >= receipt.seq && r.parent.is_some())
            .map(|r| {
                (
                    r.seq.checked_sub(receipt.seq),
                    r.parent.and_then(|p| p.checked_sub(receipt.seq)),
                    r.ingress,
                    &r.intent,
                    r.accepted,
                )
            })
            .collect::<Vec<_>>();
        if receipt.accepted() != record.accepted || expected != observed {
            outcome.mismatches.push(record.seq);
        }
    }
    outcome
}

struct Subscription {
    interest: Interest,
    sink: DeltaSink,
    seq: u64,
    /// The interest's cells that are not empty, as last delivered.
    cells: BTreeMap<CellKey, ProjectedCell>,
}

/// An independently undoable unit of one accepted model proposal.
pub struct SkinEditUnit {
    /// The ordinary workbook edits prepared for this unit.
    pub edits: Vec<CellEdit>,
    /// The origin, group and reviewed targets shown in history.
    pub history: calc_session_types::HistoryEntry,
    /// The cut's coordinate change, when this unit moves cells: references, scope and view
    /// anchors follow it exactly as for a single move.
    pub coordinates: Option<calc_fml::reference::StructuralEdit>,
    /// The selection this unit leaves, when it moves the selection.
    pub selection: Option<Selection>,
}

/// The edits, coordinate change and selection of one prepared paste or move, bound to the
/// session that prepared it, for committing inside a proposal group.
#[derive(Clone, Debug)]
pub struct SkinMove {
    /// The cell and view-anchor edits.
    pub edits: Vec<CellEdit>,
    /// The cut's coordinate change.
    pub coordinates: Option<calc_fml::reference::StructuralEdit>,
    /// The selection the paste leaves.
    pub selection: Option<Selection>,
}

/// PivotTables whose columns are to be fitted, by the names of their package parts, as part of the step with this number.
struct PivotFit {
    step: u64,
    parts: Vec<String>,
    /// Cells that are no PivotTable's: those of a new sheet with lists.
    listed: Vec<CellKey>,
    before: BeforePaste,
}

/// A program's paste on its way ([`HostSession::before_program_paste`]).
pub(crate) struct ProgramPaste {
    entered: GridArea,
    room: usize,
    before: BeforePaste,
    outside: Option<Vec<GridArea>>,
}

/// The workbook before a paste, which Undo brings back when a table took in rows of it in the same step.
pub struct BeforePaste {
    model: Arc<calc_doc_model::ModelRoot>,
    way: Way,
}

fn carried_view_part(
    part: &calc_doc_model::ViewPart,
    sheets: &[calc_doc_model::SheetEntry],
    change: &calc_fml::reference::StructuralEdit,
) -> Option<calc_doc_model::ViewPart> {
    part.mapped(sheets, |area, spill| if spill { change.cell(area.first()).map(GridArea::cell) } else { change.area(area) })
}

enum SkinHistory {
    Single(calc_session_types::HistoryEntry),
    /// One entry whose formulas come from other cells.
    From { entry: Option<calc_session_types::HistoryEntry>, sources: Vec<crate::ShownFrom> },
    /// One entry whose edits show `sheet`, a sheet they insert or unhide, with these cells selected or those
    /// it last had.
    Showing {
        entry: calc_session_types::HistoryEntry,
        sheet: SheetId,
        selection: Option<Selection>,
    },
    /// One entry that moves the same cells on several sheets, prepared one sheet after the other.
    Moves {
        entry: calc_session_types::HistoryEntry,
        coordinates: Vec<calc_fml::reference::StructuralEdit>,
    },
    Group {
        units: Vec<SkinEditUnit>,
        trail: Vec<calc_doc_model::ViewTrailEvent>,
    },
}

impl SkinHistory {
    fn single(self) -> Option<calc_session_types::HistoryEntry> {
        match self {
            Self::Single(entry) | Self::Showing { entry, .. } | Self::Moves { entry, .. } => Some(entry),
            Self::From { entry, .. } => entry,
            Self::Group { .. } => None,
        }
    }
}

/// The workbook as it was when a macro began ([`HostSession::begin_macro_history`]).
pub struct MacroHistory {
    stamp: calc_session_types::Stamp,
    before: Shown,
    checkpoint: MacroCheckpoint,
    /// An add-in's code, which keeps no state in the workbook that a restored workbook would lack.
    addin: bool,
}

/// Hears where the workbook's file is and what it holds now.
pub type FileWritten = Rc<dyn Fn(&str, &[u8], bool)>;

/// Gives those of the asked requests that have returned, each once.
pub type AsyncSource = std::rc::Rc<dyn Fn(&[u64]) -> Vec<(u64, calc_doc_model::value::CalcValue)>>;

/// One open workbook as skins see it: the host, its undo history, the selection, the
/// subscriptions and the intent log.
pub struct HostSession {
    pub(crate) workbook_events: crate::events::WorkbookEventState,
    file_location: Option<String>,
    /// The file that the save under way makes the workbook's, and whether that one can hold macros.
    new_file: Option<(String, bool)>,
    /// What the workbook was called before such a save: its name, whether it could hold macros, its place and folder.
    old_file: Option<(Option<String>, bool, Option<String>, Option<std::path::PathBuf>)>,
    /// The file that a new workbook was made from ([`Self::set_template_location`]).
    template_location: Option<String>,
    /// Hears of the workbook's file each time it is written ([`Self::on_file_written`]).
    file_written: Option<FileWritten>,
    /// The folder of the workbook's file, kept while Save As gives the workbook its new name.
    file_folder: Option<std::path::PathBuf>,
    /// The folder that a link's relative address belongs to, for the links that were there before the workbook moved to
    /// another folder. The model and the file it was opened from keep each address as it was.
    link_folders: BTreeMap<String, std::path::PathBuf>,
    /// The links to other workbooks, and what was last read of those that are open.
    pub(crate) followed: crate::linked_books::Followed,
    recalc_budget: WorkBudget,
    async_source: Option<AsyncSource>,
    pub(crate) host: HostState,
    sheet_keys: BTreeSet<crate::SheetKey>,
    /// Formulas that the running command entered under Manual calculation ([`Self::show_entered`]).
    unshown: Vec<CellKey>,
    /// What copied, filled and sorted formulas show when the calculation of their own commit begins.
    brought: (Vec<(CellKey, calc_engine::FormulaResult)>, Vec<calc_engine::Spill>),
    /// Those entered while another calculation ran, by formula, with how many steps could be undone then: they are
    /// calculated when it ends, unless their step was undone.
    owed: BTreeMap<calc_doc_model::value::NodeId, usize>,
    /// The PivotTables that the last step laid out and whose columns take the width of their texts: the page that shows
    /// them measures these.
    pivot_fit: Option<PivotFit>,
    /// The arrays among them that took the place of another formula, whose value their cell may still show.
    replacing: BTreeSet<CellKey>,
    /// The anchors that [`Self::spills_entered_into`] found last whose formula waited for a calculation already.
    waiting_spills: BTreeSet<CellKey>,
    /// The running command moved cells, perhaps into a spill ([`Self::spills_over_content`]).
    moved: bool,
    pub(crate) history: History,
    /// The selection and each sheet's remembered one: the window record's once a runtime adopts the session (dc-gfac4).
    view: RefCell<crate::runtime::window_table::SelectionCell>,
    subscriptions: BTreeMap<SubscriptionId, Subscription>,
    /// The areas the conditional-format rules covered when changes were last delivered: a rule
    /// that is removed or moved still repaints the cells it covered.
    rule_areas: Vec<GridArea>,
    next_subscription: u64,
    /// `None`: nobody asked for it ([`HostSession::record_intents`]).
    log: Option<Vec<IntentRecord>>,
    /// The sequence number of the next intent.
    next_seq: u64,
    active_command: Rc<Cell<Option<ActiveCommand>>>,
    /// A macro or another program edited or calculated the workbook since the last command of a person.
    pub(crate) program_edited: bool,
    /// Its application hears which sheets calculate.
    pub(crate) tells_calculations: bool,
    screen_updating: RefCell<Rc<Cell<bool>>>,
    /// What tables do by themselves after an entry: the runtime's cell once an object model adopts it.
    table_typing: RefCell<Rc<Cell<crate::TableTyping>>>,
    /// The application's MultiThreadedCalculation, once this session belongs to one.
    multithreaded: RefCell<Option<Rc<Cell<crate::runtime::app_state::MultiThreaded>>>>,
    /// `Application.DefaultFilePath`: the runtime's cell once an object model adopts it, until then the session's own.
    default_file_path: RefCell<Rc<RefCell<Option<String>>>>,
    /// Set while [`HostSession::enter_in_break_mode`] commits: VBA is stopped in the debugger.
    in_break_mode: bool,
}

#[derive(Clone, Copy)]
struct ActiveCommand {
    seq: u64,
    cell_entry: bool,
}

struct CommandLoan {
    active: Rc<Cell<Option<ActiveCommand>>>,
    parent: Option<ActiveCommand>,
}
impl Drop for CommandLoan {
    fn drop(&mut self) {
        self.active.set(self.parent);
    }
}

impl fmt::Debug for HostSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostSession")
            .field("revision", &self.host.revision())
            .field("selection", &self.selection())
            .field("mode", &self.host.calc_mode())
            .field("subscriptions", &self.subscriptions.len())
            .field("log", &self.log.as_ref().map(Vec::len))
            .finish()
    }
}

/// What a program puts into a cell through a formula property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramEntry {
    /// The entry as it would be typed.
    pub text: String,
    /// The number, where the program gave one and no text: the cell holds every bit of it, more than the 15 digits that
    /// are read of a text (Excel 16.0.20729).
    pub number: Option<calc_doc_model::FiniteNumber>,
}

impl<T: Into<String>> From<T> for ProgramEntry {
    fn from(text: T) -> Self {
        Self { text: text.into(), number: None }
    }
}

enum CellEntry<'a> {
    /// What a person typed.
    Typed(&'a str),
    /// A field of plain text from the clipboard.
    Pasted(&'a str),
    /// What a program put through a formula property, read as US English unless `regional`.
    Program { text: &'a str, number: Option<calc_doc_model::FiniteNumber>, form: FormulaForm, regional: bool },
    Literal(CellInput),
}

/// Told of the workbook before each step of its calculation, and of `None` after it.
pub type CalculationWatch = Rc<dyn Fn(Option<&HostSession>)>;

thread_local! {
    static CALCULATIONS: RefCell<Option<CalculationWatch>> = const { RefCell::new(None) };
}

/// Tell `watch` of every workbook of this thread that calculates, in place of an earlier one: a function that a cell
/// calls does not say which workbook it is in.
pub fn watch_calculations(watch: CalculationWatch) {
    CALCULATIONS.set(Some(watch));
}

impl HostSession {
    /// Toggles the native worksheet view's gridlines without editing the authored model.
    pub fn toggle_gridlines(&mut self, sheet: SheetId) -> Result<(), IntentError> {
        let view = self
            .host
            .sheet_view(sheet)
            .ok_or(IntentError::UnknownSheet(sheet))?;
        self.host
            .set_sheet_grid_lines(sheet, !view.show_grid_lines.unwrap_or(true));
        Ok(())
    }

    /// Toggles the worksheet view's row and column headings without editing the authored model.
    pub fn toggle_headings(&mut self, sheet: SheetId) -> Result<(), IntentError> {
        let view = self
            .host
            .sheet_view(sheet)
            .ok_or(IntentError::UnknownSheet(sheet))?;
        self.host
            .set_sheet_headings(sheet, !view.show_row_col_headers.unwrap_or(true));
        Ok(())
    }

    /// Toggle the worksheet view's outline symbols (Ctrl+8) without editing the authored model.
    pub fn toggle_outline_symbols(&mut self, sheet: SheetId) -> Result<(), IntentError> {
        let view = self
            .host
            .sheet_view(sheet)
            .ok_or(IntentError::UnknownSheet(sheet))?;
        self.host
            .set_sheet_outline_symbols(sheet, !view.show_outline_symbols.unwrap_or(true));
        Ok(())
    }

    /// Sets `Workbook.DisplayDrawingObjects`, saved as `workbookPr showObjects`.
    pub fn set_display_objects(&mut self, display: calc_doc::DisplayObjects) {
        self.host.set_display_objects(display);
    }

    /// Sets the document properties. The next save writes them; Undo does not take them back.
    pub fn set_document_properties(&mut self, properties: calc_doc::DocumentProperties) {
        self.host.document_properties = Some(Arc::new(properties));
        self.set_saved(false);
    }

    /// Sets the custom XML items. The next save writes them; Undo does not take them back.
    pub fn set_custom_xml_parts(&mut self, parts: Vec<calc_doc::CustomXmlPart>) {
        self.host.custom_xml_parts = Some(Arc::new(parts));
        self.set_saved(false);
    }

    /// Changes the settings that only macros change. The next save writes them; Undo does not take them back.
    pub fn change_book_settings(&mut self, change: impl FnOnce(&mut calc_doc::BookSettings)) {
        change(Arc::make_mut(&mut self.host.settings));
        self.set_saved(false);
    }

    /// What `read` makes of the cells as `region` shows their values.
    pub(crate) fn shown_in<T>(&mut self, region: Option<crate::FormatProfile>, read: impl FnOnce(&HostState) -> T) -> T {
        self.host.shown_in(region, read)
    }

    /// Sets the worksheet view's mode (Normal, Page Layout, Page Break Preview).
    pub fn set_sheet_view_mode(&mut self, sheet: SheetId, mode: calc_doc::SheetViewMode) -> Result<(), IntentError> {
        self.host.sheet_view(sheet).ok_or(IntentError::UnknownSheet(sheet))?;
        self.host.set_sheet_view_mode(sheet, mode);
        Ok(())
    }

    /// Toggle how the worksheet displays authored formulas.
    pub fn toggle_formulas(&mut self, sheet: SheetId) -> Result<(), IntentError> {
        let view = self
            .host
            .sheet_view(sheet)
            .ok_or(IntentError::UnknownSheet(sheet))?;
        self.host
            .set_sheet_formulas(sheet, !view.show_formulas.unwrap_or(false));
        Ok(())
    }

    /// Steps the worksheet's display scale without editing cells or recalculating formulas.
    pub fn step_worksheet_zoom(&mut self, sheet: SheetId, inward: bool) -> Result<(), IntentError> {
        let view = self
            .host
            .sheet_view(sheet)
            .ok_or(IntentError::UnknownSheet(sheet))?;
        let current = view.display_zoom();
        let ratio = if inward { 1.25 } else { 0.8 };
        let next = (f64::from(current) * ratio).round().clamp(10.0, 400.0) as u16;
        if next != current {
            self.host.set_sheet_zoom(sheet, next);
        }
        Ok(())
    }

    /// Sets the exact display scale of the worksheet's active view.
    pub fn set_worksheet_zoom(&mut self, sheet: SheetId, percent: u16) -> Result<(), IntentError> {
        if !(10..=400).contains(&percent) {
            return Err(IntentError::Workbook("Zoom must be between 10% and 400%.".into()));
        }
        self.host.sheet_view(sheet).ok_or(IntentError::UnknownSheet(sheet))?;
        self.host.set_sheet_zoom(sheet, percent);
        Ok(())
    }

    /// Replaces callable registrations and notifies affected projection subscribers.
    pub fn set_user_functions(&mut self, functions: calc_fml::CallableTable) {
        self.host.set_user_functions(functions);
        self.deliver_changes(
            DeltaCause::CallablesChanged {
                revision: self.host.revision(),
            },
            false,
        );
    }

    /// [`HostState::set_macros_disabled`].
    pub fn set_macros_disabled(&mut self, disabled: bool) {
        self.host.set_macros_disabled(disabled);
    }

    /// Bind IMPORTCSV and IMPORTTEXT to a host's file-read route.
    pub fn set_import_route(&mut self, route: std::rc::Rc<dyn calc_func::ImportRoute>) {
        self.host.set_import_route(route);
        self.deliver_changes(
            DeltaCause::CallablesChanged {
                revision: self.host.revision(),
            },
            false,
        );
    }

    /// Bind WEBSERVICE and IMAGE to a host's fetch route.
    pub fn set_fetch_route(&mut self, route: std::rc::Rc<dyn calc_func::FetchRoute>) {
        self.host.set_fetch_route(route);
        self.deliver_changes(
            DeltaCause::CallablesChanged {
                revision: self.host.revision(),
            },
            false,
        );
    }

    /// The execution policy enforced on formula outside-reach routes (`dc-hk7im`).
    pub fn formula_policy(&self) -> crate::FormulaPolicy {
        self.host.formula_policy()
    }

    /// Install the execution policy enforced on formula outside-reach routes (`RTD`,
    /// `WEBSERVICE`, `IMAGE`, `IMPORTCSV`, `IMPORTTEXT`, and live external workbook links).
    pub fn set_formula_policy(&mut self, policy: crate::FormulaPolicy) {
        self.host.set_formula_policy(policy);
    }

    /// Whether a Guarded macro or add-in changed what the workbook calculates, so that its formulas reach nothing new.
    pub fn formulas_limited(&self) -> bool {
        self.host.formulas_limited()
    }

    /// Whether that holds them back from more than their level does.
    pub fn formulas_held(&self) -> bool {
        self.formulas_limited() && self.formula_policy().level() == calc_object_model::policy::MacroSecurity::Unguarded
    }

    /// Hold the formulas as after such a change, for a file that was saved after one.
    pub fn limit_formulas(&mut self) {
        self.host.limit_formulas();
    }

    /// The person decided about the workbook as it is now. Whether formulas were held back, which then want calculating.
    pub fn lift_formula_limit(&mut self) -> bool {
        self.host.lift_formula_limit()
    }

    /// Snapshot of outside-reach decisions recorded on formula routes since the last drain.
    pub fn formula_audit(&self) -> Vec<crate::FormulaAuditRecord> {
        self.host.formula_audit()
    }

    /// Drain and return outside-reach decisions recorded on formula routes (`dc-hk7im`).
    pub fn drain_formula_audit(&mut self) -> Vec<crate::FormulaAuditRecord> {
        self.host.drain_formula_audit()
    }

    /// The outside-reach targets the current formula policy denied (`ROUTE target`, distinct,
    /// at most eight), for the bar that offers to enable the workbook's content (dc-psyfa).
    pub fn formula_denials(&self) -> Vec<String> {
        self.host.formula_denials()
    }

    /// Publish the file identity of a successful Save As without adding an undo step.
    pub fn set_file_identity(&mut self, name: &str, macro_enabled: bool) {
        if self.host.model.definitions().workbook_name() == Some(name)
            && self.host.model.definitions().macro_enabled() == macro_enabled
        {
            return;
        }
        self.stop_calculation_for_new_context();
        if self.host.model.definitions().workbook_name() != Some(name) {
            self.file_location = None;
            self.host.set_file(None);
        }
        self.host.model = self.host.model.with_file_identity(Some(name), macro_enabled);
        self.host.publish_project(self.file_full_name());
        self.notify_file_identity(name);
        self.host.engine.rebuild_bindings();
        self.host.published = None;
        self.host.last_failure = None;
        self.deliver_changes(
            DeltaCause::CallablesChanged {
                revision: self.host.revision(),
            },
            false,
        );
    }

    /// Native file identity, supplied only after a successful open or save. Browser files
    /// have a name but no local directory. This metadata is independent of cell undo.
    pub fn set_file_location(&mut self, full_name: String) {
        if self.file_location.as_ref() == Some(&full_name) {
            return;
        }
        let name_start = full_name.rfind(['/', '\\']).map_or(0, |index| index + 1);
        let (folder, name) = full_name.split_at(name_start);
        self.stop_calculation_for_new_context();
        self.host.set_file(Some(calc_fml::WorkbookFile {
            folder: (!folder.is_empty()).then(|| folder.to_owned()),
            name: name.to_owned(),
        }));
        let folder = std::path::Path::new(&full_name).parent().map(std::path::Path::to_owned);
        if let Some(old) = std::mem::replace(&mut self.file_folder, folder)
            && self.file_folder.as_ref() != Some(&old)
        {
            let authored = self.host.model.definitions().all_review_links()
                .flat_map(|(_, links)| links).filter_map(|link| link.target.clone());
            for target in self.host.loaded().hyperlink_targets().into_iter().chain(authored) {
                self.link_folders.entry(target).or_insert_with(|| old.clone());
            }
        }
        self.file_location = Some(full_name);
        self.place_links();
        self.host.publish_project(self.file_full_name());
        self.notify_workbook_context();
    }

    /// This new workbook, which has no file yet, was made from the file at `full_name`: what that file may do holds here.
    pub fn set_template_location(&mut self, full_name: String) {
        self.template_location = Some(full_name);
    }

    pub fn template_location(&self) -> Option<&str> {
        self.template_location.as_deref()
    }

    /// Publish the workbook's own VBA project to the other workbooks open in the same runtime,
    /// under the workbook's full name (dc-snz.9): a workbook-qualified call whose link names that
    /// file (`[1]!OtherFunc(2)`) binds its functions. `None` publishes none. The host installing
    /// the project calls this beside [`Self::set_user_functions`].
    pub fn set_project_functions(&mut self, project: Option<calc_fml::CallableTable>) {
        let full_name = self.file_full_name().to_owned();
        self.host.set_project_functions(project, &full_name);
    }

    /// Join the runtime register of open workbooks as workbook `book` (dc-snz.9).
    pub(crate) fn join_open_books(
        &self,
        register: std::rc::Rc<crate::open_books::OpenProviders>,
        book: u64,
    ) {
        self.host.join_open_books(register, book, self.file_full_name());
    }

    /// Update the Windows directory text that INFO reads in this session.
    pub fn set_current_directory(&mut self, directory: Option<String>) {
        let mut application = self.host.application.clone().unwrap_or_default();
        application.directory = directory.map(|mut path| {
            if !path.ends_with('\\') {
                path.push('\\');
            }
            path
        });
        if self.host.application.as_ref() == Some(&application) {
            return;
        }
        self.stop_calculation_for_new_context();
        self.host.set_application(Some(application));
    }

    /// Update the session's configured `Application.DefaultFilePath` in Windows persona form.
    pub fn set_default_file_path(&mut self, directory: Option<String>) {
        *self.default_file_path.borrow().borrow_mut() = directory;
    }
    /// The file the workbook was opened from or last saved to, when the native host gave one
    /// ([`Self::set_file_location`]).
    pub fn file_location(&self) -> Option<&str> {
        self.file_location.as_deref()
    }
    /// `told` hears the place and the bytes of the workbook's file each time DNA Calc has written it, whoever saved, and
    /// whether its formulas are held ([`Self::formulas_held`]).
    pub fn on_file_written(&mut self, told: Option<FileWritten>) {
        self.file_written = told;
    }
    /// The workbook's file, whose place the session knows by now, holds `bytes`.
    pub fn file_was_written(&self, bytes: &[u8]) {
        if let (Some(told), Some(place)) = (&self.file_written, &self.file_location) {
            told(place, bytes, self.formulas_held());
        }
    }
    /// What a save as the file `full_name` does with the links to files, whose addresses are relative to the folder of
    /// the workbook. `None` when the workbook has no file yet.
    pub fn relocation_to(&self, full_name: &str) -> Option<calc_doc::SaveRelocation> {
        let destination = std::path::Path::new(full_name).parent()?;
        calc_doc::SaveRelocation::with_links(self.file_folder.as_deref()?, destination, &self.link_folders)
    }
    /// Whether the workbook has no changes that its file does not have (`Workbook.Saved`).
    pub fn is_saved(&self) -> bool {
        self.host.is_saved()
    }
    /// Take the workbook as it is now as saved, or as having changes.
    pub fn set_saved(&mut self, saved: bool) {
        self.host.saved = saved.then(|| self.host.revision());
    }
    /// Returns the supplied native location, or the workbook name when no location was supplied.
    pub fn file_full_name(&self) -> &str {
        self.file_location.as_deref().unwrap_or_else(|| {
            self.host
                .model
                .definitions()
                .workbook_name()
                .unwrap_or("Book1")
        })
    }

    /// A session over an open host, in the host's calculation mode, with nothing selected.
    pub fn new(host: HostState) -> HostSession {
        let rule_areas = conditional_rule_areas(&host);
        HostSession {
            workbook_events: crate::events::WorkbookEventState::default(),
            file_location: None,
            new_file: None,
            old_file: None,
            template_location: None,
            file_written: None,
            file_folder: None,
            link_folders: BTreeMap::new(),
            followed: Default::default(),
            recalc_budget: WorkBudget::UNLIMITED,
            async_source: None,
            sheet_keys: host.sheets().iter().map(|s| s.key()).collect(),
            unshown: Vec::new(),
            brought: Default::default(),
            owed: BTreeMap::new(),
            pivot_fit: None,
            replacing: BTreeSet::new(),
            waiting_spills: BTreeSet::new(),
            moved: false,
            host,
            history: History::new(UNDO_LIMIT, UNDO_CELLS),
            view: RefCell::default(),
            subscriptions: BTreeMap::new(),
            rule_areas,
            next_subscription: 1,
            log: None,
            next_seq: 1,
            active_command: Rc::new(Cell::new(None)),
            program_edited: false,
            tells_calculations: false,
            screen_updating: RefCell::new(Rc::new(Cell::new(true))),
            default_file_path: RefCell::new(Rc::default()),
            table_typing: RefCell::default(),
            multithreaded: RefCell::default(),
            in_break_mode: false,
        }
    }

    /// Opens a package ([`HostState::open`]) into a new session.
    pub fn open(
        source: Arc<dyn PackageRead>,
        policy: &OpenPolicy,
        options: HostOptions,
    ) -> Result<HostSession, OpenFailure> {
        HostState::open(source, policy, options).map(HostSession::new)
    }

    /// Opens a new session and assigns its file identity before its first calculation.
    ///
    /// The workbook's own calculation mode decides whether it calculates, including deferral of
    /// what-if data tables.
    pub fn open_named(
        source: Arc<dyn PackageRead>,
        policy: &OpenPolicy,
        options: HostOptions,
        name: &str,
    ) -> Result<HostSession, OpenFailure> {
        let mut session = Self::open(source, policy, options)?;
        let macro_enabled = session.host.model.definitions().macro_enabled();
        session.set_file_identity(name, macro_enabled);
        Ok(session)
    }

    /// Each dispatch and continuation performs at most one step under this budget. Zero is
    /// normalized to one evaluation so a worker never schedules an empty busy loop.
    pub fn set_calculation_budget(&mut self, budget: WorkBudget) {
        self.recalc_budget = if budget == WorkBudget::evaluations(0) {
            WorkBudget::evaluations(1)
        } else {
            budget
        };
    }
    /// Reports whether another calculation advance can be scheduled.
    pub fn has_pending_calculation(&self) -> bool {
        self.host.has_pending_calculation()
    }
    /// Includes a command parked on an external provider. This is completion
    /// state, separate from the worker's decision to schedule another task.
    pub fn has_unfinished_calculation(&self) -> bool {
        self.host.work.is_some() || self.has_pending_calculation()
    }
    /// Drains the calculation events recorded since the last drain.
    pub fn take_calculation_events(&mut self) -> Vec<calc_engine::CalcEvent> {
        self.host.take_calculation_events()
    }

    /// The owner's capability to join or start RTD topics while this session evaluates. A
    /// provisional value it returns is admitted by the host before the result is published.
    pub fn set_rtd_connector(&mut self, connector: std::rc::Rc<dyn crate::RtdConnector>) {
        self.host.set_rtd_connector(connector);
    }

    /// Install the local clock alongside the workbook's existing provider.
    pub fn install_model_clock(&mut self) -> std::rc::Rc<crate::ModelClock> {
        let clock = std::rc::Rc::new(crate::ModelClock::default());
        if let Some(provider) = &self.host.rtd_connector {
            clock.set_fallback(provider.clone());
        }
        clock.resume(&self.host);
        self.set_rtd_connector(clock.clone());
        clock
    }

    /// The RTD values admitted since the last call, in admission order.
    pub fn take_rtd_admissions(&mut self) -> Vec<crate::RtdAdmission> {
        self.host.take_rtd_admissions()
    }

    /// Deliver through the same owner as ordinary application commands; resume is budgeted
    /// by advance_calculation, never performed inside the provider return.
    pub fn retire_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
    ) -> crate::RtdDisposition {
        let disposition = self.host.retire_rtd(topic, lease);
        if disposition == crate::RtdDisposition::Accepted {
            self.deliver_changes(
                DeltaCause::ExternalInputsChanged {
                    revision: self.host.revision(),
                },
                false,
            );
        }
        disposition
    }

    /// Submits a sequenced RTD value and updates projections if admitted.
    pub fn update_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
        value: calc_doc_model::value::CalcValue,
    ) -> crate::RtdDisposition {
        let disposition = self.host.update_rtd(topic, lease, sequence, value);
        if disposition == crate::RtdDisposition::Accepted {
            self.deliver_changes(
                DeltaCause::ExternalInputsChanged {
                    revision: self.host.revision(),
                },
                false,
            );
        }
        disposition
    }

    /// Where the returns of asynchronous add-in functions come from, for a call that waits for them.
    pub fn set_async_source(&mut self, source: AsyncSource) {
        self.async_source = Some(source);
    }

    /// Wait until an asynchronous function that this workbook waits for has returned. `false` when there is none, or
    /// when none returned in a minute.
    pub(crate) fn await_async_returns(&mut self) -> bool {
        let Some(source) = self.async_source.clone() else { return false };
        let requests: Vec<u64> = self.host.pending_async().iter().map(|token| token.request).collect();
        if requests.is_empty() {
            return false;
        }
        let began = std::time::Instant::now();
        while began.elapsed().as_secs() < 60 {
            let returned = source(&requests);
            if !returned.is_empty() {
                let waiting = self.host.pending_async();
                for (request, value) in returned {
                    if let Some(token) = waiting.iter().find(|token| token.request == request) {
                        self.host.complete_async(token, value);
                    }
                }
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        false
    }

    /// Delivers a provider’s result to the calculation identified by its async token.
    pub fn complete_async(
        &mut self,
        token: &calc_engine::contract::AsyncToken,
        value: calc_doc_model::value::CalcValue,
    ) -> calc_engine::contract::AsyncDisposition {
        self.host.complete_async(token, value)
    }

    /// Drops the calculation in progress, whose formulas may read the name, folder or directory that is about to
    /// change. It isn't the person's Cancel: under automatic calculation what is left to calculate still is.
    pub(crate) fn stop_calculation_for_new_context(&mut self) {
        let cancelled = self.host.calculation_cancelled;
        let endings = self.host.calculation_endings;
        self.cancel_calculation();
        self.host.calculation_cancelled = cancelled;
        self.host.calculation_endings = endings;
    }

    /// The calculations that ended since the last call, for the native add-ins.
    pub fn take_calculation_endings(&mut self) -> crate::CalculationEndings {
        std::mem::take(&mut self.host.calculation_endings)
    }

    /// Cancels scheduled or retained calculation and revokes its continuation handles.
    pub fn cancel_calculation(&mut self) {
        self.host.revoke_calculation_handles();
        if let Some(mut work) = self.host.work.take() {
            self.host.calculation_endings.cancelled += 1;
            self.host.record_calc_events(work.take_events());
            let receipt = work.completion(
                calc_engine::contract::CompletionOutcome::Cancelled,
                self.host.engine.result_view(),
                None,
            );
            self.host
                .record_calc_events(vec![calc_engine::CalcEvent::Completed(receipt)]);
        }
        self.host.calculate_requested = false;
        self.host.full_calculate_requested = false;
        self.host.requested_calculation = None;
        self.host.workbook_calculation_waits = false;
        self.host.observe_requested_calculation = false;
        self.host.transformed_calculation_scope = None;
        self.host.calculation_source = None;
        self.host.calculation_cancelled = true;
    }

    /// Interrupt a Manual workbook calculation parked on an async return for a keyboard save.
    /// The affected formulas show the cancellation error while the writer retains their caches.
    pub fn cancel_waiting_calculation_for_save(&mut self) {
        if self.host.calc_mode() != CalcMode::Manual {
            return;
        }
        let Some(work) = self.host.work.as_ref() else { return };
        if !matches!(work.admission().scope, calc_engine::CalcScope::Workbook) {
            return;
        }
        let mut waiting: Vec<_> = work.pending_async().map(|token| token.target.locus).collect();
        if waiting.is_empty() {
            return;
        }
        let mut affected = BTreeSet::new();
        while let Some(at) = waiting.pop() {
            if affected.insert(at) {
                waiting.extend(self.host.dependents(at));
            }
        }
        self.cancel_calculation();
        let engine = &self.host.engine;
        let requirement = |at| {
            let node = engine.node_at(at)?;
            let state = engine.requirement_at(at)?;
            (state.required != state.satisfied).then_some((node, state.required))
        };
        self.host.interrupted_async.retain(|at, mark| requirement(*at) == Some(*mark));
        self.host.interrupted_async.extend(
            affected.into_iter().filter_map(|at| Some((at, requirement(at)?))),
        );
        self.deliver_changes(
            DeltaCause::CalculationCancelled { revision: self.host.revision() },
            false,
        );
    }

    /// Continues an already authorized calculation. It creates no authored command or history
    /// entry and never widens its scope.
    pub fn advance_calculation(&mut self) -> HostProgress {
        let mut receipt = IntentReceipt {
            ingress: CommandIngress::UserInterface,
            seq: self.next_seq,
            parent: self.active_command.get().map(|command| command.seq),
            error: None,
            committed: None,
            recalc: None,
            revision: self.host.revision(),
            deltas: 0,
        };
        self.recalculate(&mut receipt);
        receipt.recalc.expect("one step always reports progress")
    }

    /// [`Self::advance_calculation`] under `budget` instead of the session's own.
    pub fn advance_calculation_within(&mut self, budget: WorkBudget) -> HostProgress {
        let own = self.recalc_budget;
        self.set_calculation_budget(budget);
        let progress = self.advance_calculation();
        self.recalc_budget = own;
        progress
    }

    /// Optional bounded physical compaction. No user code runs and no result certificate changes.
    pub fn compact_result_storage(
        &mut self,
        max_slots: usize,
    ) -> Option<calc_engine::ResultStorageStats> {
        self.host.engine.compact_result_storage(max_slots)
    }

    /// Optional authored-source storage compaction at the same revision. No history,
    /// calculation, effect, result view or existing pin is changed.
    pub fn compact_formula_sources(
        &mut self,
        budget: calc_doc::FormulaSourceBudget,
    ) -> Option<calc_doc::RegroupedFormulaSources> {
        let regrouped = calc_doc::regroup_formula_sources(&self.host.model, budget)?;
        self.host.model = regrouped.model.clone();
        Some(regrouped)
    }

    /// The host, to read: its sheets, revision and projections ([`crate::project`]).
    pub fn host(&self) -> &HostState {
        &self.host
    }

    /// Keep bounded before-and-after observations on formula result publication.
    pub fn observe_result_differences(&mut self) {
        self.host.engine.observe_result_differences();
    }

    /// Provide the carrier's clock for source and refresh observations.
    pub fn set_observation_clock(&mut self, clock: fn() -> Option<u64>) {
        self.host.observation_clock = Some(clock);
    }

    /// Borrows the current selection and its active cell.
    pub fn selection(&self) -> Selection {
        self.view.borrow().borrow().current.clone()
    }

    /// The selected worksheets in tab order. An empty list means only the active sheet.
    pub fn grouped_worksheets(&self) -> Vec<SheetId> {
        let view = self.view.borrow();
        let state = view.borrow();
        let Some(active) = state.sheet().filter(|sheet| state.grouped.contains(sheet)) else {
            return Vec::new();
        };
        let tabs = state.selected_tabs(active, self.host().model());
        if tabs.len() < 2 { Vec::new() } else { tabs }
    }

    /// The chart sheet shown in this window. A chart sheet has no cell selection.
    pub fn active_chart(&self) -> Option<SheetId> {
        self.view.borrow().borrow().chart
    }

    pub fn selected_sheet(&self) -> Option<SheetId> {
        self.view.borrow().borrow().sheet()
    }

    /// The visible neighbour to the right, or to the left when there is none to the right.
    pub(crate) fn adjacent_visible_sheet(&self, sheet: SheetId) -> Option<&calc_doc_model::SheetEntry> {
        let sheets = self.host.sheets();
        let position = sheets.iter().position(|tab| tab.id() == sheet)?;
        sheets[position + 1..]
            .iter()
            .chain(sheets[..position].iter().rev())
            .find(|tab| tab.visibility() == calc_doc_model::SheetVisibility::Visible)
    }

    /// Excel selects the whole merged rectangle and uses its anchor as the active cell.
    pub(crate) fn expand_selection_for_merges(&self, mut selection: Selection) -> Selection {
        if let Some(active) = selection.active {
            let merges = self.host.merged_areas(active.sheet());
            let anchor = merges
                .iter()
                .find(|merged| merged.contains(active))
                .map_or(active, |merged| merged.first());
            selection.active = Some(anchor);
            for area in &mut selection.areas {
                *area = calc_session_types::grid::expand_for_merges(*area, merges.iter().copied());
            }
        }
        selection
    }

    /// The selection `sheet` was saved with, or A1.
    fn worksheet_start(&self, sheet: SheetId) -> Selection {
        let stored = self.host.sheet_view(sheet).and_then(|view| {
            let (row, column) = view.active_cell?;
            let active = CellKey::new(sheet, row, column).ok()?;
            let mut selection = Selection::cell(active);
            if let Some((top, left, bottom, right)) = view.selection
                && let (Ok(first), Ok(last)) = (CellKey::new(sheet, top, left), CellKey::new(sheet, bottom, right))
                && let Ok(area) = GridArea::new(first, last)
                && area.contains(active)
            {
                selection.areas = vec![area];
            }
            Some(selection)
        });
        self.expand_selection_for_merges(stored.unwrap_or_else(|| {
            Selection::cell(CellKey::new(sheet, 1, 1).expect("A1 is in the worksheet"))
        }))
    }

    /// What worksheet `sheet` has selected when it becomes the active one: what it had when it was last left, else
    /// what it was saved with.
    pub fn selection_on(&self, sheet: SheetId) -> Selection {
        self.remembered_selection(sheet).unwrap_or_else(|| self.worksheet_start(sheet))
    }

    /// A workbook with no selection opens at the sheet it was saved on, else its first visible worksheet, with
    /// the selection saved there.
    /// It moves the selection and what follows it (the user view, the selection interests) but is not a
    /// selection the user made, so no SelectionChange is raised.
    pub fn select_default(&mut self) {
        if self.selected_sheet().is_some() {
            return;
        }
        let visible = |sheet: &&calc_doc_model::SheetEntry| {
            sheet.visibility() == calc_doc_model::SheetVisibility::Visible
        };
        let sheets = self.host.sheets();
        let saved = self.host.saved_active_sheet();
        let mut worksheets = sheets.iter().filter(visible)
            .filter(|sheet| sheet.kind() == calc_doc_model::SheetKind::Worksheet);
        let worksheet = worksheets.clone().find(|sheet| Some(sheet.id()) == saved).or_else(|| worksheets.next());
        let chart = self.host.saved_active_chart().or_else(|| {
            if worksheet.is_some() {
                return None;
            }
            sheets.iter().filter(visible)
                .find(|sheet| sheet.kind() == calc_doc_model::SheetKind::Chart)
                .map(calc_doc_model::SheetEntry::id)
        });
        if let Some(chart) = chart {
            self.view.borrow().borrow_mut().chart = Some(chart);
            return;
        }
        let Some(sheet) = worksheet else {
            return;
        };
        let start = self.worksheet_start(sheet.id());
        let mut receipt = IntentReceipt {
            ingress: CommandIngress::UserInterface,
            seq: self.next_seq,
            parent: None,
            error: None,
            committed: None,
            recalc: None,
            revision: self.host.revision(),
            deltas: 0,
        };
        self.select_quietly(start, &mut receipt);
    }

    pub(crate) fn set_selection(&self, selection: Selection) {
        let cell = self.view.borrow();
        let mut view = cell.borrow_mut();
        view.current = selection;
        view.embedded_chart = None;
    }

    /// The embedded chart that is still visible on this window's active worksheet.
    pub(crate) fn selected_chart(&self) -> Option<(SheetId, String)> {
        let active = crate::automation::WorkbookAutomation::session_active_sheet(self)?;
        let view = self.view.borrow();
        let state = view.borrow();
        let (sheet, part) = state.embedded_chart.as_ref()?;
        if active != *sheet {
            return None;
        }
        self.host.model().definitions().charts(*sheet).iter()
            .any(|chart| chart.part == *part && !chart.hidden)
            .then(|| (*sheet, part.clone()))
    }

    pub(crate) fn set_selected_chart(&self, selected: Option<(SheetId, String)>) -> bool {
        let cell = self.view.borrow();
        let mut view = cell.borrow_mut();
        if view.embedded_chart == selected {
            return false;
        }
        view.embedded_chart = selected;
        true
    }

    /// Show another window's selection state in this session and return the one it showed (dc-6974d): paste, edit
    /// and fill targets read the session's selection, so a connection on window N exchanges while it acts and
    /// exchanges back when done.
    pub fn exchange_window_view(&self, view: crate::runtime::window_table::WindowView) -> crate::runtime::window_table::WindowView {
        crate::runtime::window_table::WindowView(std::mem::replace(&mut *self.view.borrow_mut(), view.0))
    }

    /// Adopt the selection cell of the window record this session is shown in. A selection made before the
    /// runtime had one seeds it.
    pub(crate) fn share_selection(&self, shared: crate::runtime::window_table::SelectionCell) {
        let mut mine = self.view.borrow_mut();
        if !Rc::ptr_eq(&mine, &shared) {
            if shared.borrow().is_unset() {
                *shared.borrow_mut() = mine.borrow().clone();
            }
            *mine = shared;
        }
    }

    /// Whether workbook presentation frames may be delivered.
    pub fn screen_updating(&self) -> bool {
        self.screen_updating.borrow().get()
    }

    /// Set the application presentation switch for this session.
    pub fn set_screen_updating(&self, enabled: bool) {
        self.screen_updating.borrow().set(enabled);
    }

    /// Adopt the runtime's DefaultFilePath cell. A directory the application set before the runtime had one seeds it.
    pub(crate) fn share_default_file_path(&self, shared: Rc<RefCell<Option<String>>>) {
        let mut mine = self.default_file_path.borrow_mut();
        if !Rc::ptr_eq(&mine, &shared) {
            if shared.borrow().is_none() {
                *shared.borrow_mut() = mine.borrow().clone();
            }
            *mine = shared;
        }
    }

    /// Adopt the runtime's ScreenUpdating cell, so the session and the object model read and write one value.
    pub(crate) fn share_screen_updating(&self, shared: Rc<Cell<bool>>) {
        *self.screen_updating.borrow_mut() = shared;
    }

    /// Adopt the runtime's MultiThreadedCalculation, which every calculation from now on follows.
    pub(crate) fn share_multithreaded(&self, shared: Rc<Cell<crate::runtime::app_state::MultiThreaded>>) {
        *self.multithreaded.borrow_mut() = Some(shared);
    }

    /// Adopt the runtime's choice of what tables do by themselves.
    pub(crate) fn share_table_typing(&self, shared: Rc<Cell<crate::TableTyping>>) {
        *self.table_typing.borrow_mut() = shared;
    }

    /// What tables do by themselves after an entry: one choice for every workbook of the application.
    pub fn table_typing(&self) -> crate::TableTyping {
        self.table_typing.borrow().get()
    }

    pub fn set_table_typing(&self, typing: crate::TableTyping) {
        self.table_typing.borrow().set(typing);
    }

    /// Metadata from the same undo and redo steps used by workbook commands.
    pub fn skin_history(&self) -> (Vec<calc_session_types::HistoryEntry>, Vec<calc_session_types::HistoryEntry>) {
        self.history.skin_entries()
    }

    /// Returns the skin metadata of the exact step Undo or Redo would take.
    pub fn skin_entry_for_restore(&self, redo: bool) -> Option<&calc_session_types::HistoryEntry> {
        self.history.skin_entry_for_restore(redo)
    }

    /// Keep the macro's Excel mutations as they happen, with one pre-run workbook checkpoint.
    /// The caller receives the original result, including a fault after partial writes.
    pub fn with_macro_history<R>(
        &mut self,
        run: String,
        procedure: &str,
        invoke: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let Some(begun) = self.begin_macro_history() else { return invoke(self) };
        let result = invoke(self);
        self.end_macro_history(begun, run, procedure);
        result
    }

    /// [`Self::with_macro_history`] for a command of an add-in, or what a pane of it asks for. When it changed the
    /// content and formats of cells alone, Undo and Redo take its step as they take a person's edit.
    pub fn with_addin_history<R>(&mut self, title: &str, invoke: impl FnOnce(&mut Self) -> R) -> R {
        let Some(mut begun) = self.begin_macro_history() else { return invoke(self) };
        begun.addin = true;
        let result = invoke(self);
        self.end_macro_history(begun, format!("add-in:{title}"), title);
        result
    }

    /// Start the history of a macro that may be paused before it ends ([`Self::with_macro_history`]
    /// in two calls). `None` when a macro of this workbook is running already.
    pub fn begin_macro_history(&mut self) -> Option<MacroHistory> {
        if !self.history.begin_macro(self.host.calc_mode() == CalcMode::Manual) {
            return None;
        }
        Some(MacroHistory {
            stamp: self.host.skin_stamp(),
            before: self.shown(),
            checkpoint: MacroCheckpoint {
                model: self.host.model.clone(),
                deleted: Default::default(),
                way: Way::of(&self.host),
                calc_mode: self.host.options.calc_mode,
                enable_events: self.workbook_events_enabled(),
                screen_updating: self.screen_updating(),
            },
            addin: false,
        })
    }

    /// The macro ended, whether it finished, failed or was given up: what it changed is one step.
    pub fn end_macro_history(&mut self, begun: MacroHistory, run: String, procedure: &str) {
        let MacroHistory { stamp, before, mut checkpoint, addin } = begun;
        // A macro the person started returns ScreenUpdating to True when it ends (Excel 16.0.20625: an OnTime
        // macro does; a COM Application.Run does not, and does not come through here). dc-x13zl.
        self.set_screen_updating(true);
        let mut writes = self.history.end_macro();
        let shown = writes.take_shown();
        let after = self.host.skin_stamp();
        let kind = match (after.model != stamp.model, after.view != stamp.view) {
            (false, false) => return,
            (true, false) => calc_session_types::ChangeKind::Model,
            (false, true) => calc_session_types::ChangeKind::Presentation,
            (true, true) => calc_session_types::ChangeKind::Both,
        };
        let settings_kept = checkpoint.calc_mode == self.host.options.calc_mode
            && checkpoint.enable_events == self.workbook_events_enabled();
        let forward = (addin && settings_kept).then(|| writes.take_cell_edits()).flatten().unwrap_or_default();
        let moved = writes.moves_cells();
        let (cells_touched, targets) = writes.finish();
        let undoes = !forward.is_empty();
        let inverse = if undoes {
            inverse(&checkpoint.model, &checkpoint.way, &forward)
        } else {
            // After cells moved, what a cell shows now can be another cell's value.
            checkpoint.deleted = if moved { shown.clone() } else { shown.clone().without_shown(&self.host.engine) };
            Ok(Inverse::MacroCheckpoint(checkpoint))
        };
        // The add-in's step is an ordinary one, which shows again what its cells showed before the add-in ran.
        let taken = if undoes { shown.within(&crate::history::touched(&forward)) } else { Default::default() };
        self.history.record(Step {
            skin: Some(calc_session_types::HistoryEntry {
                id: calc_session_types::EntryId(0),
                at: after,
                label: procedure.to_owned(),
                origin: calc_session_types::Origin::Macro { run, procedure: procedure.to_owned() },
                kind,
                targets,
                cells_touched,
                reversibility: if undoes {
                    calc_session_types::Reversibility::Reversible
                } else {
                    calc_session_types::Reversibility::Irreversible {
                        reason: "The checkpoint restores the workbook and selected settings. VBA state and outside effects remain.".into(),
                    }
                },
                group: None,
                proposal_unit: None,
                unreviewed: false,
            }),
            forward,
            coordinates: Vec::new(),
            imported: None,
            inverse,
            before,
            after: self.shown(),
            lost: taken.cells().collect(),
            taken,
            rounded: false,
            links: Vec::new(),
        });
    }

    /// The selection `sheet` held when it was last left, if it was ever the active sheet with one.
    pub fn remembered_selection(&self, sheet: SheetId) -> Option<Selection> {
        self.view.borrow().borrow().remembered.get(&sheet).cloned()
    }

    /// The table with a filter that holds the active cell of `sheet`, by its part: `Worksheet.AutoFilter`, `FilterMode` and
    /// `ShowAllData` are about that table's filter, `AutoFilter` also where the sheet has one of its own (Excel 16.0.20729,
    /// engine cases ms-sortkeys-tableagain and shared-again-both).
    pub fn filtered_table_at_active_cell(&self, sheet: SheetId) -> Option<String> {
        let here = self.selection().active.filter(|at| at.sheet() == sheet);
        let left = || self.remembered_selection(sheet).and_then(|selection| selection.active);
        let at = here.or_else(left).or_else(|| self.worksheet_start(sheet).active)?;
        let mut tables = self.host.model().definitions().tables().iter();
        tables.find(|table| table.filter.is_some() && table.area.contains(at)).map(|table| table.part.clone())
    }

    /// The selection `sheet` gets when it is next activated.
    pub(crate) fn remember_selection(&self, sheet: SheetId, selection: Selection) {
        self.view.borrow().borrow_mut().remembered.insert(sheet, selection);
    }

    /// Selects the cell that was active when the file was saved, on the sheet that was, or on the first visible sheet.
    pub fn select_saved(&mut self) {
        let host = self.host();
        let shown = |id: &SheetId| host.sheets().iter().any(|sheet| sheet.id() == *id && sheet.visibility() == crate::SheetVisibility::Visible);
        let at = host.loaded().active_sheet().filter(shown).and_then(|sheet| {
            let (row, column) = host.sheet_view(sheet)?.active_cell.unwrap_or((1, 1));
            CellKey::new(sheet, row, column).ok()
        });
        match at {
            Some(at) => drop(self.dispatch(SkinIntent::Select(Selection::cell(at)))),
            None => self.select_default(),
        }
    }

    /// Sets the clock NOW and TODAY read ([`HostState::set_clock`]).
    pub fn set_clock(&mut self, now: Option<f64>) {
        self.host.set_clock(now);
    }

    /// The host's calculation mode ([`HostState::calc_mode`]).
    pub fn calc_mode(&self) -> CalcMode {
        self.host.calc_mode()
    }

    /// Sets the workbook's VBA project, as the `vbaProject.bin` blob CalcVBA wrote for a module
    /// an edit in the debugger changed (dc-lgrtp): the project [`HostState::vba_project`] reads
    /// from now on and the workbook saved next carries, in the package's project part. It is not
    /// a workbook edit: it makes no revision and no Undo step. The workbook must have a project
    /// part; a save refuses otherwise.
    pub fn set_vba_project(&mut self, project: Vec<u8>) {
        self.host.vba_project = Some(project.into());
    }

    /// Sets the VBA project that a macro wrote, with the names of the modules of the workbook (`None`) and its sheets. The
    /// workbook need not have had one.
    pub(crate) fn set_vba_project_with(&mut self, project: Arc<[u8]>, documents: &[(String, Option<SheetId>)]) {
        let settings = Arc::make_mut(&mut self.host.settings);
        for (name, sheet) in documents {
            match sheet {
                None => {
                    settings.attributes.insert("codeName", Some(name.clone()));
                }
                Some(sheet) => {
                    settings.code_names.insert(*sheet, name.clone());
                }
            }
        }
        self.host.vba_project = Some(project);
        self.set_saved(false);
    }

    /// Sets the state that the next save writes for an ActiveX control, by the part that holds it
    /// ([`calc_doc::SheetActiveXControl::data_part`]). Like [`Self::set_vba_project`] it makes no revision and no Undo step.
    pub fn set_active_x_state(&mut self, part: String, state: Vec<u8>) {
        if self.host.active_x_state(&part) != Some(&state) {
            Arc::make_mut(&mut self.host.active_x).states.insert(part, state);
        }
    }

    /// Adds a control to those that the next save writes. Its drawing object has the same identity
    /// ([`crate::ShapeChange::AddActiveX`]); without one it doesn't count.
    pub(crate) fn add_active_x(&mut self, sheet: SheetId, control: calc_doc::SheetActiveXControl) {
        Arc::make_mut(&mut self.host.active_x).added.push((sheet, control));
    }

    /// Sets where the next save puts the ActiveX control `id` of `sheet`, and whether it hides it.
    pub fn set_active_x_place(&mut self, sheet: SheetId, id: u32, place: calc_doc::ActiveXPlace) {
        if self.host.active_x_place(sheet, id) != Some(&place) {
            Arc::make_mut(&mut self.host.active_x).places.insert((sheet, id), place);
        }
    }

    /// The number of steps an undo can take back and a redo can commit again.
    pub fn history_depth(&self) -> (usize, usize) {
        (self.history.undo_depth(), self.history.redo_depth())
    }

    /// Whether what is written now becomes one step of the history when the macro ends.
    pub(crate) fn macro_history_running(&self) -> bool {
        self.history.macro_running()
    }

    pub(crate) fn discard_undo_history(&mut self) {
        self.history.clear();
    }

    /// The latest intents dispatched, with their outcomes, in order: every one while fewer than
    /// twice [`INTENT_LOG_LIMIT`] have been dispatched, and never fewer than the last
    /// [`INTENT_LOG_LIMIT`]. A record's `seq` counts every intent the session dispatched.
    ///
    /// # Panics
    /// When [`Self::record_intents`] was not called, so that nobody takes an empty log for one without intents.
    pub fn intent_log(&self) -> &[IntentRecord] {
        self.log.as_deref().expect("record_intents was called")
    }

    /// Keeps the intents from now on, for a [`replay`]. No product asks for it: a record holds every cell that its
    /// intent writes, so the log of a program that writes large ranges has no bound (dc-9v55h).
    pub fn record_intents(&mut self) {
        self.log.get_or_insert_default();
    }

    /// Pins the current model and result view without invoking or draining calculation.
    pub fn prepare_calculated_save(
        &mut self,
        policy: &SavePolicy,
    ) -> Result<crate::CalculatingSave, crate::CalculatedSaveError> {
        crate::begin_calculated_save(&mut self.host, policy)
    }
    /// Finishes a calculating save once its retained calculation has completed.
    pub fn finish_calculated_save(
        &mut self,
        save: crate::CalculatingSave,
    ) -> Result<crate::PreparedSave, crate::CalculatedSaveError> {
        save.finish(&mut self.host)
    }
    /// Prepares a save from the current workbook and result view.
    pub fn prepare_save(&self, policy: &SavePolicy) -> Result<crate::PreparedSave, SaveFailed> {
        crate::prepare_save(&self.host, policy)
    }

    /// Ordinary Save(false), including P06's semiautomatic TABLE calculation.
    pub fn save(
        &mut self,
        policy: &SavePolicy,
        out: &mut dyn PackageWrite,
    ) -> Result<SaveReceipt, SaveFailed> {
        match self.save_without_after_event(policy, out) {
            Err(SaveFailed::Cancelled) => Err(SaveFailed::Cancelled),
            result => {
                self.notify_after_save(result.is_ok());
                result
            }
        }
    }

    /// [`Self::save`] that leaves `AfterSave` to the caller, for a save whose file is written afterwards
    /// (the caller raises it with [`Self::notify_after_save`] once the file is written or failed).
    pub fn save_without_after_event(
        &mut self,
        policy: &SavePolicy,
        out: &mut dyn PackageWrite,
    ) -> Result<SaveReceipt, SaveFailed> {
        let save = self.begin_save(policy)?;
        self.finish_save_synchronously(save)
            .and_then(|prepared| prepared.write(out))
    }

    /// [`Self::save_without_after_event`] of Save As, for the file `full_name`, which can hold macros or not. Where
    /// formulas read the name of the workbook's file, the workbook has the new one after its BeforeSave handlers, and
    /// those formulas are calculated, so that the file holds what they give there. The caller gives the workbook the name
    /// where none does. A save that fails takes the name back, and so does [`Self::take_back_file`].
    pub fn save_under(
        &mut self, policy: &SavePolicy, out: &mut dyn PackageWrite, full_name: &str, macro_enabled: bool,
    ) -> Result<SaveReceipt, SaveFailed> {
        self.new_file = Some((full_name.to_owned(), macro_enabled));
        self.old_file = None;
        let saved = self.save_without_after_event(policy, out);
        self.new_file = None;
        if saved.is_err() {
            self.take_back_file();
        }
        saved
    }

    /// The workbook is called as before [`Self::save_under`], whose file could not be written.
    pub fn take_back_file(&mut self) {
        let Some((name, macro_enabled, location, folder)) = self.old_file.take() else { return };
        self.set_file_identity(name.as_deref().unwrap_or("Book1"), macro_enabled);
        if name.is_none() {
            self.host.model = self.host.model.with_file_identity(None, macro_enabled);
        }
        match location {
            Some(location) => self.set_file_location(location),
            None => {
                self.file_location = None;
                self.host.set_file(None);
            }
        }
        self.file_folder = folder;
        if self.calc_mode() != CalcMode::Manual {
            self.dispatch(SkinIntent::Recalculate);
        }
    }

    fn take_new_file(&mut self) {
        /// Steps of calculation that a save waits for. What is left then goes into the file without a value.
        const STEPS: u32 = 2_000;
        let Some((full_name, macro_enabled)) = self.new_file.take() else { return };
        if self.file_location.as_ref() == Some(&full_name) || !self.reads_file_name() {
            return;
        }
        let definitions = self.host.model.definitions();
        self.old_file = Some((
            definitions.workbook_name().map(str::to_owned), definitions.macro_enabled(), self.file_location.clone(), self.file_folder.clone(),
        ));
        self.set_file_identity(full_name.rsplit(['/', '\\']).next().unwrap_or(&full_name), macro_enabled);
        self.set_file_location(full_name);
        if self.calc_mode() != CalcMode::Manual {
            self.dispatch(SkinIntent::Recalculate);
            for _ in 0..STEPS {
                if !self.has_pending_calculation() {
                    break;
                }
                self.advance_calculation();
            }
        }
    }

    /// Whether a formula can give the name of the workbook's file: CELL, or FORMULATEXT of a name after the workbook.
    fn reads_file_name(&self) -> bool {
        let model = &self.host.model;
        let reads = |text: &str| {
            let text = text.to_ascii_uppercase();
            text.contains("CELL(") || text.contains("FORMULATEXT(")
        };
        let cells = self.host.engine.volatile_cone(model).unwrap_or_default();
        !cells.is_empty() && (model.definitions().names().iter().any(|name| reads(&name.formula))
            || cells.iter().any(|at| matches!(model.cell(*at), Some(CellInput::Formula(formula)) if reads(&formula.text().to_string_lossy()))))
    }

    /// Starts an ordinary Save with the session’s active sheet and save settings.
    pub fn begin_save(&mut self, policy: &SavePolicy) -> Result<crate::OrdinarySave, SaveFailed> {
        self.begin_save_for(policy, crate::SaveOperation::Save)
    }

    /// Writes a copy of the workbook with the session's active sheet and view settings.
    pub fn save_copy(&mut self, policy: &SavePolicy, out: &mut dyn PackageWrite) -> Result<SaveReceipt, SaveFailed> {
        let save = self.begin_save_for(policy, crate::SaveOperation::SaveCopyAs)?;
        self.finish_save_synchronously(save)?.write(out)
    }

    fn begin_save_for(
        &mut self, policy: &SavePolicy, operation: crate::SaveOperation,
    ) -> Result<crate::OrdinarySave, SaveFailed> {
        let active_sheet = self.selected_sheet()
            .filter(|sheet| self.host.model.sheet_by_id(*sheet).is_some())
            .or_else(|| {
                self.host
                    .loaded
                    .active_sheet()
                    .filter(|sheet| self.host.model.sheet_by_id(*sheet).is_some())
            })
            .or_else(|| self.host.model.sheets().first().map(|sheet| sheet.id()))
            .ok_or_else(|| crate::save::operation_failed("The save has no active worksheet"))?;
        self.begin_save_with_context(
            policy,
            crate::ExcelSaveContext {
                operation,
                calculate_before_save: self.host.calculate_before_save(),
                active_sheet,
                disabled_sheets: &[],
                before_save: None,
            },
        )
    }

    /// Begins an ordinary live save. Handlers run once before its model pin;
    /// calculations advance only in later budgeted owner calls.
    pub fn begin_save_with_context(
        &mut self,
        policy: &SavePolicy,
        context: crate::ExcelSaveContext<'_>,
    ) -> Result<crate::OrdinarySave, SaveFailed> {
        let demand = self.normalize_save_context(context)?;
        let mut policy = policy.clone();
        if let Some(active) = self.selected_sheet()
            && self.host.loaded.active_sheet() != Some(active)
            && self.host.model.sheet_by_id(active).is_some_and(|sheet| {
                sheet.visibility() == calc_doc_model::SheetVisibility::Visible
            })
        {
            let views = policy.views.get_or_insert_with(|| Arc::new(calc_doc::SaveViews {
                revision: self.host.revision().get(),
                active_sheet: None,
                display_objects: None,
                sheets: BTreeMap::new(),
                protections: BTreeMap::new(),
                edit_ranges: BTreeMap::new(),
                book_protection: None,
            }));
            Arc::make_mut(views).active_sheet.get_or_insert(active);
        }
        crate::OrdinarySave::begin(self, &policy, demand)
    }

    /// Synchronous convenience over the same cooperative save. A provider wait
    /// returns an explicit error; cooperative callers retain the save instead.
    pub fn prepare_save_with_context(
        &mut self,
        policy: &SavePolicy,
        context: crate::ExcelSaveContext<'_>,
    ) -> Result<crate::PreparedSave, SaveFailed> {
        let save = self.begin_save_with_context(policy, context)?;
        self.finish_save_synchronously(save)
    }

    fn finish_save_synchronously(
        &mut self,
        mut save: crate::OrdinarySave,
    ) -> Result<crate::PreparedSave, SaveFailed> {
        loop {
            match save.advance(self, self.recalc_budget) {
                crate::CalculatedSaveProgress::Ready | crate::CalculatedSaveProgress::Failed => {
                    return save.finish();
                }
                crate::CalculatedSaveProgress::Waiting
                | crate::CalculatedSaveProgress::WaitingForLive => {
                    return Err(crate::save::operation_failed(
                        "The save calculation awaits a provider return",
                    ));
                }
                crate::CalculatedSaveProgress::Calculating => {}
            }
        }
    }

    pub(crate) fn normalize_save_context(
        &mut self,
        mut context: crate::ExcelSaveContext<'_>,
    ) -> Result<crate::save::SaveDemand, SaveFailed> {
        use crate::save::operation_failed;
        if self.host.model.sheet_by_id(context.active_sheet).is_none()
            || context
                .disabled_sheets
                .iter()
                .any(|sheet| self.host.model.sheet_by_id(*sheet).is_none())
        {
            return Err(operation_failed(
                "The save context names an unavailable worksheet",
            ));
        }
        if context.operation != crate::SaveOperation::SaveCopyAs && self.workbook_events_enabled() {
            let outcome = if let Some(handler) = context.before_save.as_mut() {
                handler.before_save(&self.host, context.operation)
            } else {
                self.notify_workbook_before_save(context.operation)
            }
            .map_err(operation_failed)?;
            if !outcome.edits.is_empty() {
                let receipt = self.dispatch(SkinIntent::Edit {
                    edits: outcome.edits,
                });
                if let Some(error) = receipt.error {
                    return Err(operation_failed(error.to_string()));
                }
            }
            let mut cancel = outcome.cancel;
            self.notify_observers_before_save(context.operation, &mut cancel)
                .map_err(operation_failed)?;
            if cancel {
                return Err(SaveFailed::Cancelled);
            }
        }
        if self.host.model.sheet_by_id(context.active_sheet).is_none() {
            return Err(operation_failed(
                "The BeforeSave handler removed the active worksheet",
            ));
        }
        self.take_new_file();
        self.keep_controls();
        let enabled = |sheet| !context.disabled_sheets.contains(&sheet);
        let scope = if !enabled(context.active_sheet) {
            None
        } else if context.calculate_before_save && self.calc_mode() == CalcMode::Manual {
            // Excel offers the option, and applies it to Save, only in manual mode (dc-oxh8w.66).
            Some(if context.disabled_sheets.is_empty() {
                calc_engine::CalcScope::Workbook
            } else {
                calc_engine::CalcScope::Range(
                    self.host
                        .model
                        .sheets()
                        .iter()
                        .filter(|sheet| enabled(sheet.id()))
                        .map(|sheet| GridArea::full_sheet(sheet.id()))
                        .collect(),
                )
            })
        } else if self.calc_mode() == CalcMode::AutomaticExceptTables {
            // Ordinary formulas have already had their automatic demand. Save(false)
            // admits the TABLE outputs and their existing dependent cone, not unrelated
            // volatile callbacks. This is the P06 exception to a noncalculating save.
            let mut cells: BTreeSet<_> = self
                .host
                .engine
                .nodes()
                .map(|node| node.anchor())
                .filter(|at| {
                    enabled(at.sheet())
                        && self
                            .host
                            .model
                            .definitions()
                            .data_table_containing(*at)
                            .is_some()
                })
                .collect();
            let mut stack: Vec<_> = cells.iter().copied().collect();
            while let Some(at) = stack.pop() {
                for next in self.host.engine.dependents_at(&self.host.model, at) {
                    if enabled(next.sheet()) && cells.insert(next) {
                        stack.push(next);
                    }
                }
            }
            (!cells.is_empty()).then(|| {
                calc_engine::CalcScope::Range(cells.into_iter().map(GridArea::cell).collect())
            })
        } else {
            None
        };
        let caches = if self.calc_mode() == CalcMode::Manual || !context.disabled_sheets.is_empty()
        {
            crate::SaveCachePolicy::PreservePermittedCaches
        } else {
            crate::SaveCachePolicy::CurrentCalculatedOnly
        };
        Ok(crate::save::SaveDemand {
            scope,
            caches,
            calculate_before_save: context.calculate_before_save,
        })
    }

    /// Registers `sink` for the cells of `interest` and delivers them as they stand.
    ///
    /// Apply the initial snapshot and later edits to the same mirror.
    ///
    /// ```
    /// use std::{cell::RefCell, rc::Rc, sync::Arc};
    /// use calc_host::{
    ///     DeltaMirror, HostOptions, HostSession, Interest, MemorySource, OpenPolicy, SkinIntent,
    ///     blank_package, value::{CellKey, GridArea},
    /// };
    ///
    /// let mut session = HostSession::open(
    ///     Arc::new(MemorySource::new(blank_package())),
    ///     &OpenPolicy::default(),
    ///     HostOptions::default(),
    /// ).unwrap();
    /// let at = CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
    /// let mirror = Rc::new(RefCell::new(DeltaMirror::default()));
    /// let sink = Rc::clone(&mirror);
    /// let id = session.subscribe(
    ///     Interest::Area(GridArea::cell(at)),
    ///     Box::new(move |delta| sink.borrow_mut().apply(delta).unwrap()),
    /// ).unwrap();
    /// assert!(mirror.borrow().cell(at).is_none());
    ///
    /// let entry = SkinIntent::EnterCell { at, text: "42".into() };
    /// assert!(session.dispatch(entry).accepted());
    /// assert!(mirror.borrow().cell(at).unwrap().input().is_some());
    /// assert!(session.unsubscribe(id));
    /// ```
    pub fn subscribe(
        &mut self,
        interest: Interest,
        sink: DeltaSink,
    ) -> Result<SubscriptionId, IntentError> {
        self.check_interest(&interest)?;
        let id = SubscriptionId(self.next_subscription);
        self.next_subscription += 1;
        self.subscriptions.insert(
            id,
            Subscription {
                interest,
                sink,
                seq: 0,
                cells: BTreeMap::new(),
            },
        );
        self.deliver_reset(id, DeltaCause::Subscribed);
        Ok(id)
    }

    /// Removes a subscription; `false` when the session has none with this identity.
    pub fn unsubscribe(&mut self, id: SubscriptionId) -> bool {
        self.subscriptions.remove(&id).is_some()
    }

    /// Carries out `intent` and logs it.
    pub fn dispatch(&mut self, intent: SkinIntent) -> IntentReceipt {
        self.dispatch_from(CommandIngress::UserInterface, intent)
    }

    /// Enters `text` into `at` as the person typed it while VBA is stopped in the debugger outside
    /// a calculation (Excel's break mode at a macro `Stop`, dc-dkxbo): the entry commits as a user
    /// edit, its calculation waits ([`Self::has_pending_calculation`]) and its Change is dropped,
    /// not queued (dba1's VBE answers D3 b and D4).
    pub fn enter_in_break_mode(&mut self, at: CellKey, text: String) -> IntentReceipt {
        let held = std::mem::replace(&mut self.in_break_mode, true);
        let receipt = self.dispatch(SkinIntent::EnterCell { at, text });
        self.in_break_mode = held;
        receipt
    }

    /// Carries out a UI-free [`crate::SessionCommand`] through the same commit path as
    /// [`HostSession::dispatch`], with the embedder's ingress ([`CommandIngress::Automation`]).
    pub fn execute(&mut self, command: crate::SessionCommand) -> IntentReceipt {
        self.dispatch_from(CommandIngress::Automation, command.into())
    }

    /// Automation uses the same authored transaction and evaluator as the UI.
    /// Its synchronous automatic calculation precedes Change (P22, 20527 COM).
    pub fn dispatch_from(&mut self, ingress: CommandIngress, intent: SkinIntent) -> IntentReceipt {
        self.dispatch_with_history(ingress, intent, None)
    }

    /// Commit a prepared skin edit using the workbook's existing transaction and history.
    pub fn dispatch_skin_edit(
        &mut self,
        edits: Vec<CellEdit>,
        history: calc_session_types::HistoryEntry,
    ) -> IntentReceipt {
        self.dispatch_with_history(
            CommandIngress::UserInterface,
            SkinIntent::Edit { edits },
            Some(SkinHistory::Single(history)),
        )
    }

    /// [`Self::dispatch_skin_edit`] for edits whose formulas are copied, filled or sorted from `sources`: under Manual
    /// calculation they show the values of those cells.
    pub fn dispatch_skin_edit_from(
        &mut self,
        edits: Vec<CellEdit>,
        sources: Vec<crate::ShownFrom>,
        entry: calc_session_types::HistoryEntry,
    ) -> IntentReceipt {
        self.dispatch_with_history(CommandIngress::UserInterface, SkinIntent::EditFrom { edits, sources }, Some(SkinHistory::Single(entry)))
    }

    /// Let the table beside `entered` take in the rows or columns of those cells, which held nothing before they were
    /// typed or pasted (Excel's table AutoExpansion). It is a step of its own in the history after the typing, told by `entry`.
    pub fn dispatch_table_growth(
        &mut self,
        entered: GridArea,
        entry: calc_session_types::HistoryEntry,
        typed: &mut IntentReceipt,
    ) -> Option<IntentReceipt> {
        self.grow_table(entered, Some(entry), typed)
    }

    /// Let the table beside `entered` take in those cells, which a program has just given values, as
    /// [`SkinIntent::EnterValues`] does.
    pub fn grow_table_beside(&mut self, entered: GridArea) {
        let mut receipt = IntentReceipt {
            ingress: CommandIngress::Automation,
            seq: self.next_seq,
            parent: None,
            error: None,
            committed: None,
            recalc: None,
            revision: self.host.revision(),
            deltas: 0,
        };
        if self.any_filled(&[entered]) {
            self.grow_table(entered, None, &mut receipt);
        }
    }

    /// The cells of `entered` outside the table it starts in, which a table may take in once something stands there. A
    /// cell typed over is none of them; a paste over filled cells is (Excel 16.0.20625, 25 December 2026).
    pub fn joins_table(&self, entered: GridArea, typed: bool) -> Option<Vec<GridArea>> {
        let outside = crate::tables::outside(&self.host, entered);
        (!outside.is_empty() && !(typed && self.any_filled(&outside))).then_some(outside)
    }

    /// What the data validation of a table says of an entry in the cell `at` beside it, which the table is about to take
    /// in: a new row comes under its columns' rules before the entry is accepted, and an entry that they refuse neither
    /// stands nor lets the table grow (Excel 16.0.20729, 1 January 2027). `after` is the workbook with the entry.
    pub fn check_table_growth(&self, after: &Arc<calc_doc_model::ModelRoot>, at: CellKey) -> Option<crate::ValidationFailure> {
        let entered = GridArea::cell(at);
        if !self.table_typing().grow
            || self.host.model().definitions().validations(at.sheet()).is_empty()
            || self.host.validation(at).is_some()
            || after.cell(at).is_none()
            || self.joins_table(entered, true).is_none()
            || crate::tables::beside(&self.host, entered, false).is_none()
        {
            return None;
        }
        let mut grown = self.host.isolated_at(after.clone());
        let mut edits = crate::tables::auto_expansion(&grown, entered, false)?;
        edits.retain(|edit| matches!(edit, CellEdit::Validations { .. }));
        if edits.is_empty() {
            return None;
        }
        let after = crate::command::preview_slice(&mut grown, &edits).ok()?;
        self.host.check_entries_in(&after, &[(at, after.cell(at))]).into_iter().next().map(|(_, failure)| failure)
    }

    /// Make room under the table that a paste or fill into `entered` starts in, when cells there are in its way. What was
    /// done is part of that paste's step in the history: [`Self::join_room`] once it is made. Returns how many steps
    /// that takes, or why the cells can't move, with nothing changed: the paste would write over them.
    pub fn make_room_under_table(&mut self, entered: GridArea, entry: &calc_session_types::HistoryEntry) -> Result<usize, String> {
        let changes = crate::tables::room_under(&self.host, entered).unwrap_or_default();
        self.make_room(entered, changes, Some(entry))
    }

    fn make_room(&mut self, entered: GridArea, changes: Vec<crate::TableChange>, entry: Option<&calc_session_types::HistoryEntry>) -> Result<usize, String> {
        let mut made = 0;
        if !self.gives_way(entered) {
            return Ok(made);
        }
        for change in changes {
            let command = crate::WorkbookCommand::Table { revision: self.host.revision().get(), change };
            let refused = match entry {
                Some(entry) => match self.prepare_workbook_command(command) {
                    Ok(edits) => self.dispatch_skin_edit(edits, entry.clone()).error.map(|error| error.to_string()),
                    Err(error) => Some(error.to_string()),
                },
                None => self.dispatch(SkinIntent::Command(command)).error.map(|error| error.to_string()),
            };
            if let Some(reason) = refused {
                for _ in 0..made {
                    self.dispatch(SkinIntent::Undo);
                }
                return Err(format!("The cells below the table can't make room for this. {reason}"));
            }
            made += 1;
        }
        Ok(made)
    }

    /// Whether a paste into `entered`, which passes the last row of the table it starts in, moves what stands there. A
    /// total row that is itself pasted over goes down always.
    pub fn gives_way(&self, entered: GridArea) -> bool {
        self.table_typing().grow || crate::tables::in_total_row(&self.host, entered)
    }

    /// Before a program pastes into `entered`: the table there makes room, as for a person's paste.
    pub(crate) fn before_program_paste(&mut self, entered: GridArea) -> Result<ProgramPaste, String> {
        let before = self.before_paste();
        let changes = crate::tables::room_under(&self.host, entered)
            .or_else(|| Some(vec![crate::tables::total_row_lower(&self.host, entered)?]))
            .unwrap_or_default();
        let room = self.make_room(entered, changes, None)?;
        Ok(ProgramPaste { entered, room, before, outside: self.joins_table(entered, false) })
    }

    /// After that paste, or its refusal: the cells beside a table join it, and all of it is one step.
    pub(crate) fn after_program_paste(&mut self, paste: ProgramPaste, done: bool) -> Option<HostProgress> {
        if !done {
            for _ in 0..paste.room {
                self.dispatch(SkinIntent::Undo);
            }
            return None;
        }
        self.join_room(paste.room, &paste.before);
        if !paste.outside.is_some_and(|outside| self.any_filled(&outside)) || !self.table_typing().grow {
            return None;
        }
        let mut progress = None;
        for over in [true, false] {
            if let Some(edits) = crate::tables::auto_expansion(&self.host, paste.entered, over) {
                let grown = self.dispatch(SkinIntent::Edit { edits });
                if over && grown.accepted() {
                    self.history.join_last(paste.before.model.clone(), paste.before.way.clone());
                }
                progress = grown.recalc.or(progress);
            }
        }
        progress
    }

    /// Join the last `steps` steps, made for one paste, and the paste into one that goes back to `before`.
    pub fn join_room(&mut self, steps: usize, before: &BeforePaste) {
        for _ in 0..steps {
            self.history.join_last(before.model.clone(), before.way.clone());
        }
    }

    /// Whether one of the cells of `areas` holds something.
    pub fn any_filled(&self, areas: &[GridArea]) -> bool {
        areas.iter().any(|area| self.host.model().cells(*area).into_iter().flatten().next().is_some())
    }

    /// Let the table that a paste or fill into `entered` started in take in the rows it reached below the last one.
    /// They are part of that paste's step in the history, whose workbook before it was `before`.
    pub fn join_pasted_rows(
        &mut self,
        entered: GridArea,
        before: BeforePaste,
        entry: calc_session_types::HistoryEntry,
        typed: &mut IntentReceipt,
    ) -> Option<IntentReceipt> {
        if !self.table_typing().grow {
            return None;
        }
        let edits = crate::tables::auto_expansion(&self.host, entered, true)?;
        let done = self.follow_entry(edits, Some(entry), typed);
        if done.accepted() {
            self.history.join_last(before.model, before.way);
        }
        Some(done)
    }

    /// The cells that decide the column widths of the PivotTables laid out by the last step, by sheet
    /// (Autofit column widths on update).
    pub fn pivot_cells_to_fit(&self) -> std::collections::BTreeMap<SheetId, Vec<CellKey>> {
        let fit = self.pivot_fit.as_ref().filter(|fit| fit.step == self.history.step() && !self.history.macro_running());
        let mut cells = fit.map(|fit| crate::pivot::fitted_cells(&self.host, &fit.parts)).unwrap_or_default();
        for at in fit.into_iter().flat_map(|fit| &fit.listed) {
            cells.entry(at.sheet()).or_insert_with(Vec::new).push(*at);
        }
        cells
    }

    /// Have the columns of `listed`, cells of the sheet that the last step made, fitted too. `before` is the workbook before it.
    pub(crate) fn fit_listed(&mut self, listed: Vec<CellKey>, before: BeforePaste) {
        self.pivot_fit = Some(PivotFit { step: self.history.step(), parts: Vec::new(), listed, before });
    }

    /// Make the widths just set for [`Self::pivot_cells_to_fit`] part of the step that laid out the PivotTables.
    pub fn join_pivot_fit(&mut self) {
        if let Some(fit) = self.pivot_fit.take() && fit.step + 1 == self.history.step() {
            self.history.join_last(fit.before.model, fit.before.way);
        }
    }

    /// The workbook as it is now, for [`Self::join_pasted_rows`].
    pub fn before_paste(&self) -> BeforePaste {
        BeforePaste { model: self.host.model.clone(), way: Way::of(&self.host) }
    }

    /// Fill the table column of `at` with the formula just entered there, where Excel does. It is a step of its own in
    /// the history, told by `entry`, so that undoing it leaves the entry.
    pub fn dispatch_column_fill(
        &mut self,
        at: CellKey,
        entry: Option<calc_session_types::HistoryEntry>,
        typed: &mut IntentReceipt,
    ) -> Option<IntentReceipt> {
        if !self.table_typing().fill {
            return None;
        }
        let edits = crate::tables::column_fill(&self.host, at)?;
        Some(self.follow_entry(edits, entry, typed))
    }

    /// Commits what a table does after an entry.
    fn follow_entry(
        &mut self,
        edits: Vec<CellEdit>,
        entry: Option<calc_session_types::HistoryEntry>,
        typed: &mut IntentReceipt,
    ) -> IntentReceipt {
        let entered = self.formulas_entered(&edits);
        let intent = SkinIntent::Edit { edits };
        let done = match entry {
            Some(entry) => self.dispatch_with_history(CommandIngress::UserInterface, intent, Some(SkinHistory::Single(entry))),
            None => self.dispatch(intent),
        };
        self.collapse_spills(entered, typed);
        done
    }

    fn grow_table(
        &mut self,
        entered: GridArea,
        entry: Option<calc_session_types::HistoryEntry>,
        typed: &mut IntentReceipt,
    ) -> Option<IntentReceipt> {
        if !self.table_typing().grow {
            return None;
        }
        // The table takes in a header cell that shows something, so a formula typed there is calculated first
        // (dc-v3ikr.13).
        let top = entered.first();
        if crate::tables::beside(&self.host, entered, false).is_some_and(|(table, _)| table.area.first().row() == top.row()) {
            let waits = |host: &HostState| (top.column()..=entered.last().column())
                .filter_map(|column| CellKey::new(top.sheet(), top.row(), column).ok())
                .any(|at| matches!(host.model().cell(at), Some(calc_doc_model::CellInput::Formula(_))) && host.engine.result(at).is_none());
            while waits(&self.host)
                && self.host.has_pending_calculation()
                && !matches!(typed.recalc, Some(HostProgress::Waiting { .. } | HostProgress::Failed(_)))
            {
                self.recalculate(typed);
            }
        }
        let edits = crate::tables::auto_expansion(&self.host, entered, false)?;
        Some(self.follow_entry(edits, entry, typed))
    }

    /// Commit the prepared moves ([`Self::prepare_skin_move`]) of a group of worksheets as one history step.
    pub fn dispatch_skin_moves(
        &mut self,
        moves: Vec<SkinMove>,
        entry: calc_session_types::HistoryEntry,
    ) -> IntentReceipt {
        let coordinates = moves.iter().filter_map(|moved| moved.coordinates.clone()).collect();
        self.dispatch_with_history(
            CommandIngress::UserInterface,
            SkinIntent::Edit { edits: moves.into_iter().flat_map(|moved| moved.edits).collect() },
            Some(SkinHistory::Moves { entry, coordinates }),
        )
    }

    /// Commit a prepared skin edit that inserts or unhides `sheet`, and show that sheet, in one history step:
    /// with `selection` on it (a copied sheet), else with the cells it last had selected.
    pub fn dispatch_skin_edit_showing(
        &mut self,
        edits: Vec<CellEdit>,
        sheet: SheetId,
        selection: Option<Selection>,
        entry: calc_session_types::HistoryEntry,
    ) -> IntentReceipt {
        self.dispatch_with_history(
            CommandIngress::UserInterface,
            SkinIntent::Edit { edits },
            Some(SkinHistory::Showing { entry, sheet, selection }),
        )
    }

    /// Apply a revision-bound paste and its coordinate change under the skin history entry.
    pub fn dispatch_skin_paste(
        &mut self,
        paste: crate::PastePlan,
        history: calc_session_types::HistoryEntry,
    ) -> IntentReceipt {
        self.dispatch_with_history(
            CommandIngress::UserInterface,
            SkinIntent::Command(crate::WorkbookCommand::Paste(paste)),
            Some(SkinHistory::Single(history)),
        )
    }

    fn dispatch_with_history(
        &mut self,
        ingress: CommandIngress,
        intent: SkinIntent,
        history: Option<SkinHistory>,
    ) -> IntentReceipt {
        if let SkinIntent::EditFrom { edits, sources } = intent {
            let entry = history.and_then(SkinHistory::single);
            return self.dispatch_with_history(ingress, SkinIntent::Edit { edits }, Some(SkinHistory::From { entry, sources }));
        }
        if let SkinIntent::EnterValues { edits, entered } = intent {
            // No table grows around an array formula.
            let array = edits.iter().any(|edit| matches!(edit, CellEdit::SetArray { .. }));
            let formulas = self.formulas_entered(&edits);
            let mut receipt = self.dispatch_with_history(ingress, SkinIntent::Edit { edits }, history);
            if receipt.error.is_none() {
                self.collapse_spills(formulas, &mut receipt);
                // Over a cell that held something too (Excel 16.0.20729, engine case entrytable-over).
                if !array && self.any_filled(&[entered]) {
                    let _ = self.grow_table(entered, None, &mut receipt);
                }
                if !array && entered == GridArea::cell(entered.first()) {
                    let _ = self.dispatch_column_fill(entered.first(), None, &mut receipt);
                }
                receipt.revision = self.host.revision();
            }
            return receipt;
        }
        self.followed.by_person = ingress == CommandIngress::UserInterface;
        self.link_entered(&intent);
        let seq = self.next_seq;
        self.next_seq = self
            .next_seq
            .checked_add(1)
            .expect("host command identity exhausted");
        let unrecorded = matches!(history, None | Some(SkinHistory::From { entry: None, .. }));
        let parent_command = self.active_command.replace(Some(ActiveCommand {
            seq,
            cell_entry: ingress == CommandIngress::UserInterface
                && match intent {
                    SkinIntent::EnterCell { .. } => true,
                    // A page's own edit. Only one that is a single cell's entry can be undone.
                    SkinIntent::Edit { .. } => !unrecorded,
                    _ => false,
                },
        }));
        let _loan = CommandLoan {
            active: self.active_command.clone(),
            parent: parent_command,
        };
        let parent = parent_command.map(|command| command.seq);
        if parent.is_none() && ingress == CommandIngress::UserInterface && self.host.editor != crate::Editor::Program {
            self.program_edited = false;
        }
        let mut receipt = IntentReceipt {
            ingress,
            seq,
            parent,
            error: None,
            committed: None,
            recalc: None,
            revision: self.host.revision(),
            deltas: 0,
        };
        let previous_source = self.host.calculation_source;
        let plain = matches!(intent, SkinIntent::Edit { .. }) && unrecorded;
        if !matches!(
            intent,
            SkinIntent::Select(_) | SkinIntent::SetInterest { .. }
        ) {
            self.host.calculation_source = Some(calc_engine::contract::CommandId {
                client_session: self.host.command_scope,
                sequence: seq,
            });
        }
        let recorded = self.log.is_some().then(|| intent.clone());
        let outcome = match intent {
            SkinIntent::Command(crate::WorkbookCommand::InsertTemplate {
                bytes,
                name,
                revision,
            }) => self.insert_template(bytes, name, revision, &mut receipt),
            SkinIntent::Command(command) => {
                let coordinates = self.command_coordinates(&command);
                let after_selection = match &command {
                    crate::WorkbookCommand::Paste(plan) => plan.selection().map(Shown::from),
                    crate::WorkbookCommand::Sheet {
                        sheet: Some(sheet),
                        change: crate::SheetChange::Remove | crate::SheetChange::Hide,
                    } => self.shown_leaving(*sheet),
                    _ => None,
                };
                let copied = match &command {
                    crate::WorkbookCommand::Paste(plan) if self.formulas_bring_values() => plan.copied(),
                    _ => None,
                };
                let (mut held, mut spills) = (Vec::new(), Vec::new());
                // The formulas a longer table takes in its columns are calculated at once, under Manual calculation
                // too (Excel 16.0.20625, dc-v3ikr.25), and so are those a column is given (dc-v3ikr.49).
                let resized = matches!(&command,
                    crate::WorkbookCommand::Table {
                        change: crate::TableChange::Resize { .. } | crate::TableChange::CalculatedColumn { .. },
                        ..
                    });
                // A table given another size calculates twice (Excel 16.0.20729, engine case ms-columncalc-resize).
                let calculates_twice = matches!(&command,
                    crate::WorkbookCommand::Table { change: crate::TableChange::Resize { .. }, .. });
                // Excel calculates once more though these change nothing: a name given the definition it had, rows hidden
                // that are hidden, a filter applied again, and a sort that moves no row, but not over a single row
                // (16.0.20729, engine cases cw-action-name, cw-rowpass-*, ms-pass-sort and ms-sortpass-*).
                let calculates_again = match &command {
                    // Under precision as displayed also a number format that a cell has (engine case showspill-looks).
                    crate::WorkbookCommand::FormatCells { .. } => self.host.precision_as_displayed(),
                    crate::WorkbookCommand::Name(_)
                    | crate::WorkbookCommand::AxisFormat { rows: true, hidden: Some(true), .. } => true,
                    crate::WorkbookCommand::AutoFilter { change, .. } | crate::WorkbookCommand::TableFilter { change, .. } => {
                        !matches!(change, crate::FilterChange::Remove)
                    }
                    crate::WorkbookCommand::SortRows { area, header, .. }
                    | crate::WorkbookCommand::SortRowsWithOptions { area, header, .. } => area.row_count() > 1 + u32::from(*header),
                    _ => false,
                };
                let command = match command {
                    crate::WorkbookCommand::SortRows { area, keys, header, revision } => {
                        let options = crate::SortOptions::default();
                        crate::WorkbookCommand::SortRowsWithOptions { area, keys, header, revision, options }
                    }
                    command => command,
                };
                let filter_again = match &command {
                    crate::WorkbookCommand::AutoFilter { sheet, .. } => self.host.model.definitions().auto_filter(*sheet),
                    crate::WorkbookCommand::TableFilter { part, .. } => {
                        let mut tables = self.host.model.definitions().tables().iter();
                        tables.find(|table| table.part == *part).and_then(|table| table.filter.as_ref())
                    }
                    _ => None,
                };
                let filter_again = filter_again.filter(|filter| !filter.arrows_alone()).map(|filter| filter.area);
                let filter_gone = match &command {
                    crate::WorkbookCommand::AutoFilter { sheet, change: crate::FilterChange::Remove, .. } => {
                        let filter = self.host.model.definitions().auto_filter(*sheet);
                        filter.filter(|filter| !filter.columns.is_empty()).map(|_| *sheet)
                    }
                    _ => None,
                };
                let rows_hidden = match &command {
                    crate::WorkbookCommand::AxisFormat { sheet, rows: true, first, count, hidden: Some(true), .. } => {
                        let last = first.saturating_add(count.saturating_sub(1));
                        let corners = (CellKey::new(*sheet, *first, 1), CellKey::new(*sheet, last, crate::value::MAX_COLUMNS));
                        if let (Ok(top), Ok(bottom)) = corners { GridArea::new(top, bottom).ok() } else { None }
                    }
                    _ => None,
                };
                let filters = matches!(&command, crate::WorkbookCommand::AutoFilter { .. } | crate::WorkbookCommand::TableFilter { .. });
                if let crate::WorkbookCommand::AutoFilter { sheet, .. } | crate::WorkbookCommand::TableFilter { sheet, .. } = &command {
                    let used = self.host.extent_used(*sheet, false, false);
                    self.host.engine.filter_reaches(used.map(|used| (*sheet, used.last().column())));
                }
                let prepared = match &command {
                    crate::WorkbookCommand::SortRowsWithOptions {
                        area,
                        keys,
                        header,
                        revision,
                        options,
                    } if self.formulas_bring_values() => {
                        crate::actions::prepare_sort_rows_moving(
                            &self.host, *area, keys, *header, *revision, options,
                        )
                        .map(|(edits, rows)| {
                            (held, spills) = crate::copy::shown_values_of_moved_rows(&self.host, *area, &rows, &edits);
                            edits
                        })
                    }
                    _ => crate::actions::prepare(&self.host, &mut self.sheet_keys, command),
                };
                if let (Ok(_), Some(rows)) = (&prepared, rows_hidden) {
                    self.host.engine.rows_hidden_again(&self.host.model, rows);
                }
                let outcome = prepared
                    .map_err(IntentError::Workbook)
                    .and_then(|edits| {
                        if edits.is_empty() {
                            if calculates_again {
                                if let Some(list) = filter_again {
                                    self.host.engine.filter_applied_again(&self.host.model, list);
                                }
                                self.calculate_again(&mut receipt);
                                if self.host.calc_mode() == CalcMode::Manual && (rows_hidden.is_some() || filter_again.is_some()) {
                                    // Nothing is calculated, but what reads the rows waits from now on.
                                    let revision = self.host.revision();
                                    receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision }, false);
                                }
                            }
                            return Ok(());
                        }
                        let edits = self.authored_edits(edits);
                        if let Some(copied) = copied {
                            (held, spills) = copied.shown(&self.host, &edits);
                        }
                        self.bring(&mut held, &mut spills);
                        let results = self.data_table_results(&edits);
                        let mut entered = self.spills_entered_into(&edits);
                        if resized {
                            entered.extend(self.formulas_entered(&edits));
                        }
                        if filter_gone.is_some() && self.host.calc_mode() != CalcMode::Manual {
                            self.host.engine.filter_goes(filter_gone);
                        }
                        let done = self.edit_with_history(
                            edits,
                            coordinates,
                            after_selection,
                            history.and_then(SkinHistory::single),
                            &mut receipt,
                        );
                        if filter_gone.is_some() && self.host.work.is_none() {
                            self.host.engine.filter_goes(None);
                        }
                        if done.is_ok() {
                            if calculates_twice {
                                self.calculate_again(&mut receipt);
                            }
                            self.hold_shown(held, spills, &mut receipt);
                            self.show_zeros(results, &mut receipt);
                            self.collapse_spills(entered, &mut receipt);
                        }
                        done
                    });
                if filters {
                    self.host.engine.filter_reaches(None);
                }
                outcome
            }
            SkinIntent::EnterCell { at, text }
                if crate::pivot::prepare_rename_item(&self.host, at, &text).is_some() =>
            {
                // Text typed over a pivot's row label renames the item (dc-8wp.16).
                crate::pivot::prepare_rename_item(&self.host, at, &text)
                    .expect("a pivot label")
                    .map_err(IntentError::Workbook)
                    .and_then(|edits| {
                        let edits = self.authored_edits(edits);
                        self.edit_with_history(
                            edits,
                            None,
                            None,
                            history.and_then(SkinHistory::single),
                            &mut receipt,
                        )
                    })
            }
            SkinIntent::EnterCell { at, text } => {
                let was_blank = self.host.model().cell(at).is_none();
                let done = self
                    .open_to_entry(&[GridArea::cell(at)])
                    .and_then(|()| self.prepare_typed(at, &text, &[GridArea::cell(at)]))
                    .and_then(|mut typed| {
                        self.finish_entry(at, &mut typed)?;
                        self.enter(typed.edits, &mut receipt)
                    });
                if done.is_ok() && was_blank && self.host.model().cell(at).is_some() {
                    let _ = self.grow_table(GridArea::cell(at), None, &mut receipt);
                }
                if done.is_ok() {
                    let _ = self.dispatch_column_fill(at, None, &mut receipt);
                }
                done
            }
            SkinIntent::EnterCellAndLayout { at, text, layout } => self
                .prepare_entries(at, &text, &[GridArea::cell(at)])
                .and_then(|mut edits| {
                    edits.extend(layout.into_iter().map(CellEdit::Layout));
                    self.enter(edits, &mut receipt)
                }),
            SkinIntent::EnterEntries { entries, form, regional } => {
                let mut typed = Vec::new();
                let mut refused = None;
                for (area, ProgramEntry { text, number }) in &entries {
                    match self.prepare_entries_from(
                        area.first(),
                        &[*area],
                        CellEntry::Program { text, number: *number, form, regional },
                    ) {
                        Ok(entry) => typed.push(entry),
                        Err(error) => {
                            refused = Some(error);
                            break;
                        }
                    }
                }
                match refused {
                    Some(error) => Err(error),
                    None => {
                        let entered = crate::tables::entered_area(entries.iter().map(|(area, _)| *area));
                        // All of it was for cells under a merged one.
                        let nothing = typed.iter().all(|entry| entry.edits.is_empty());
                        let entered = entered.filter(|_| !nothing);
                        let done = self.prepare_entry_formats(&typed).and_then(|formats| {
                            let mut edits = typed.into_iter().flat_map(|entry| entry.edits).chain(formats).collect();
                            if self.table_typing().fill {
                                crate::tables::columns_entered(&self.host, &mut edits, entries.iter().map(|(area, _)| *area));
                            }
                            self.enter(edits, &mut receipt)
                        });
                        // What a program enters makes a table grow and fills a column as typing does (Excel
                        // 16.0.20625, 25 December 2026, table-rows.tsv), over a cell that held something too (Excel
                        // 16.0.20729, engine case ms-tableentry-same).
                        if let (Ok(()), Some(area)) = (&done, entered) {
                            if self.any_filled(&[area]) {
                                let _ = self.grow_table(area, None, &mut receipt);
                            }
                            if area.first() == area.last() {
                                let _ = self.dispatch_column_fill(area.first(), None, &mut receipt);
                            }
                        }
                        done
                    }
                }
            }
            SkinIntent::EnterSelection { text } => match self.selection().active {
                Some(at) => self
                    .open_to_entry(&self.selection().areas)
                    .and_then(|()| self.prepare_typed(at, &text, &self.selection().areas))
                    .and_then(|mut typed| {
                        self.finish_entry(at, &mut typed)?;
                        self.enter(typed.edits, &mut receipt)
                    }),
                None => Err(IntentError::EmptySelection),
            },
            SkinIntent::EnterValues { .. } | SkinIntent::EditFrom { .. } => unreachable!("entered above"),
            SkinIntent::Edit { edits } => match history {
                Some(SkinHistory::Moves { entry, coordinates }) => {
                    self.record_edit(edits, coordinates, None, Some(entry), &mut receipt)
                }
                Some(SkinHistory::Group { units, trail }) => {
                    self.edit_skin_group(units, trail, &mut receipt)
                }
                history => {
                    let edits = self.authored_edits(edits);
                    let anchors = self.spills_entered_into(&edits);
                    let results = self.data_table_results(&edits);
                    let (mut held, mut spills) = (Vec::new(), Vec::new());
                    if let Some(SkinHistory::From { sources, .. }) = &history && self.formulas_bring_values() {
                        for source in sources {
                            let (values, areas) = source.values(&self.host, &edits);
                            held.extend(values);
                            spills.extend(areas);
                        }
                        self.bring(&mut held, &mut spills);
                    }
                    let shown = history.as_ref().and_then(|history| {
                        if let SkinHistory::Showing { sheet, selection, .. } = history {
                            // A chart sheet that these edits insert is not in the workbook yet.
                            let new_chart = edits.iter().any(|edit| {
                                matches!(edit, CellEdit::Sheet(calc_doc_model::SheetEdit::InsertChartSheet { .. }))
                            });
                            return Some(match selection {
                                Some(selection) => selection.clone().into(),
                                None if new_chart => Shown { chart: Some(*sheet), ..Shown::default() },
                                None => self.shown_on(*sheet),
                            });
                        }
                        self.selection_after_merge(&edits).map(Shown::from).or_else(|| {
                            // The tab menu's Delete and Hide leave the sheet for the next visible
                            // one, as Excel does (dc-e0v7r).
                            edits.iter().find_map(|edit| match edit {
                                CellEdit::Sheet(
                                    calc_doc_model::SheetEdit::Remove { sheet }
                                    | calc_doc_model::SheetEdit::SetVisibility { sheet, .. },
                                ) if !matches!(edit, CellEdit::Sheet(calc_doc_model::SheetEdit::SetVisibility {
                                    visibility: calc_doc_model::SheetVisibility::Visible, ..
                                })) => self.shown_leaving(*sheet),
                                _ => None,
                            })
                        })
                    });
                    let done = self.edit_with_history(
                        edits,
                        None,
                        shown,
                        history.and_then(SkinHistory::single),
                        &mut receipt,
                    );
                    if done.is_ok() {
                        self.hold_shown(held, spills, &mut receipt);
                        self.show_zeros(results, &mut receipt);
                        self.collapse_spills(anchors, &mut receipt);
                    }
                    done
                }
            },
            SkinIntent::EditAxis(edit) => self.edit(vec![CellEdit::Axis(edit)], &mut receipt),
            SkinIntent::Copy { from, to, cut } => {
                match crate::copy::copy_edits(&self.host, from, to, cut) {
                    Ok(edits) if edits.is_empty() && cut => Ok(()),
                    Ok(edits) => {
                        let edits = self.authored_edits(edits);
                        let coordinates = cut
                            .then(|| crate::copy::move_coordinates(&self.host, from, to.first()));
                        let (mut held, mut spills) = (!cut && self.formulas_bring_values())
                            .then(|| Some(crate::copy::shown_values_of_sources(&self.host, crate::copy::copied_area(&self.host, from)?, to)))
                            .flatten()
                            .unwrap_or_default();
                        self.bring(&mut held, &mut spills);
                        let anchors = self.spills_entered_into(&edits);
                        let done = self.edit_coordinates(edits, coordinates, None, &mut receipt);
                        if done.is_ok() {
                            self.hold_shown(held, spills, &mut receipt);
                            self.collapse_spills(anchors, &mut receipt);
                        }
                        done
                    }
                    Err(refusal) => Err(IntentError::Copy(refusal)),
                }
            }
            SkinIntent::Undo => self.undo(None, &mut receipt),
            SkinIntent::RestoreMacroCheckpoint(id) => self.undo(Some(id), &mut receipt),
            SkinIntent::Redo => self.redo(&mut receipt),
            SkinIntent::Recalculate => {
                calculate(&mut self.host);
                self.recalculate(&mut receipt);
                Ok(())
            }
            SkinIntent::CalculateObserved => self.request_calculation(
                calc_engine::CalcScope::Workbook,
                calc_engine::EvalSelection::ForceAll,
                true,
                &mut receipt,
            ),
            SkinIntent::Rebuild => {
                if self.host.work.is_some() {
                    Err(IntentError::Workbook(
                        "Finish or cancel the active calculation before rebuilding dependencies"
                            .into(),
                    ))
                } else {
                    self.host.engine.rebuild_bindings();
                    self.host.published = None;
                    self.request_calculation(
                        calc_engine::CalcScope::Workbook,
                        calc_engine::EvalSelection::ForceAll,
                        false,
                        &mut receipt,
                    )
                }
            }
            SkinIntent::CalculateRange { areas } if self.divides_array(&areas) => {
                Err(IntentError::Workbook("You can't calculate part of an array".into()))
            }
            // Under automatic calculation nothing of the range waits, and Excel does what F9 does: the volatile formulas
            // and the circles of the whole workbook go on, wherever the range lies, and its other formulas do not run
            // (Excel 16.0.20729, engine case circle-automatic, and a RAND outside the range drew anew; 16.0.20527, probe P02,
            // `auto-range` and `auto-rowmajor`).
            SkinIntent::CalculateRange { areas }
                if self.host.calc_mode() != CalcMode::Manual
                    && areas.iter().all(|area| self.host.model.sheet_by_id(area.sheet()).is_some())
                    && !areas.is_empty() =>
            {
                self.request_calculation(
                    calc_engine::CalcScope::Workbook,
                    calc_engine::EvalSelection::DirtyAndVolatile,
                    false,
                    &mut receipt,
                )
            }
            SkinIntent::CalculateRange { areas } => match self.outside_what_if_tables(&areas) {
                rest if rest.is_empty() && !areas.is_empty() => Ok(()),
                areas => self.request_calculation(
                    calc_engine::CalcScope::Range(areas),
                    calc_engine::EvalSelection::ForceAll,
                    false,
                    &mut receipt,
                ),
            },
            // Under automatic calculation Worksheet.Calculate leaves the formulas that are up to date as they are too
            // (Excel 16.0.20729, engine case ms-filterscope-sheet).
            SkinIntent::Calculate { scope: scope @ calc_engine::CalcScope::Sheet(_), selection: calc_engine::EvalSelection::ForceAll }
                if self.host.calc_mode() != CalcMode::Manual =>
            {
                self.request_calculation(scope, calc_engine::EvalSelection::DirtyAndVolatile, false, &mut receipt)
            }
            SkinIntent::Calculate { scope, selection } => {
                self.request_calculation(scope, selection, false, &mut receipt)
            }
            SkinIntent::SetCalcMode(mode) => {
                if self.host.calc_mode() != mode {
                    self.host.revoke_calculation_handles();
                }
                self.host.mode_followed.get_or_insert(self.host.calc_mode());
                self.host.set_calc_mode(Some(mode));
                if mode == CalcMode::Manual {
                    self.host.mode_followed = Some(mode);
                } else {
                    // What was cancelled, by an interrupt or a new file name, is calculated now (dc-v3ikr.18).
                    self.host.calculation_cancelled = false;
                    // Choosing automatic again calculates once more (Excel 16.0.20729, engine case cw-settings-automatic).
                    self.calculate_again(&mut receipt);
                }
                Ok(())
            }
            SkinIntent::SetCalculateBeforeSave(on) => {
                self.host.options.calculate_before_save = Some(on);
                Ok(())
            }
            SkinIntent::SetNumericMode(mode) => {
                if self.host.options.numeric != mode {
                    self.host.revoke_calculation_handles();
                    self.host.options.numeric = mode;
                    calculate_full(&mut self.host);
                    self.recalculate(&mut receipt);
                }
                Ok(())
            }
            SkinIntent::SetExcelVersion(version) => {
                if self.host.options.excel_version != version {
                    self.host.revoke_calculation_handles();
                    self.host.set_excel_version(version);
                    calculate_full(&mut self.host);
                    self.recalculate(&mut receipt);
                }
                Ok(())
            }
            SkinIntent::SetRegion(region) => {
                if self.host.options.locale != Some(region) {
                    self.host.revoke_calculation_handles();
                    self.host.set_region(region);
                    calculate_full(&mut self.host);
                    self.recalculate(&mut receipt);
                }
                Ok(())
            }
            SkinIntent::SetDate1904(on) => {
                if self.host.declared_date1904() != on {
                    self.host.revoke_calculation_handles();
                    self.host.set_date1904(on);
                    self.discard_undo_history();
                    self.set_saved(false);
                }
                Ok(())
            }
            SkinIntent::SetDisplayedPrecision => self.set_displayed_precision(&mut receipt),
            SkinIntent::SetFullPrecision => {
                if self.host.precision_as_displayed() {
                    self.host.revoke_calculation_handles();
                    self.host.options.precision_as_displayed = Some(false);
                    // Excel recalculates an automatic workbook from the stored rounded inputs
                    // when PrecisionAsDisplayed is turned off (ww36, pad-matrix.tsv).
                    if self.host.calc_mode() == CalcMode::Automatic {
                        calculate_full(&mut self.host);
                        self.recalculate(&mut receipt);
                    }
                }
                Ok(())
            }
            SkinIntent::Select(selection) => self.select(selection, &mut receipt),
            SkinIntent::SetInterest {
                subscription,
                interest,
            } => self.set_interest(subscription, interest, &mut receipt),
        };
        receipt.error = outcome.err();
        if receipt.error.is_some() {
            self.host.calculation_source = previous_source;
        }
        self.show_entered(plain, parent.is_some(), &mut receipt);
        receipt.revision = self.host.revision();
        if let (Some(log), Some(intent)) = (&mut self.log, recorded) {
            log.push(IntentRecord {
                scope: self.host.command_scope,
                seq,
                parent,
                ingress,
                intent,
                accepted: receipt.error.is_none(),
                revision: receipt.revision,
            });
            if log.len() >= 2 * INTENT_LOG_LIMIT {
                log.drain(..INTENT_LOG_LIMIT);
            }
        }
        receipt
    }

    fn set_displayed_precision(&mut self, receipt: &mut IntentReceipt) -> Result<(), IntentError> {
        // Set again it does the same once more (engine cases ms-showspill-again and showspill-manual).
        let mut edits = Vec::new();
        for sheet in self.host.model().sheets() {
            for (at, input) in self.host.model().sheet_cells(sheet.id()).into_iter().flatten() {
                if let calc_doc_model::CellInput::Number(number) = input {
                    let rounded =
                        crate::command::displayed_number(self.host.number_format(at), *number)
                            .map_err(IntentError::Command)?;
                    if rounded != *number {
                        edits.push(CellEdit::Set {
                            at,
                            input: calc_doc_model::CellInput::Number(rounded),
                        });
                    }
                }
            }
        }
        if !edits.is_empty() {
            // Excel permanently changes the stored constants. Keep those changes on
            // the authored document and graph, through the ordinary edit transaction.
            self.commit_coordinates(&edits, None, receipt)?;
        }
        // Also for a number that no cell holds now and an undo would bring back.
        self.history.rounded();
        self.host.revoke_calculation_handles();
        self.host.options.precision_as_displayed = Some(true);
        if self.host.calc_mode() == CalcMode::Manual {
            // Excel rounds what the cells show and leaves what reads them to the next calculation (engine cases
            // showspill-manual and showspill-manual-first).
            let host = &self.host;
            let shown = host.engine.shown_rounded(&|at, number| {
                calc_func::round_displayed_precision(number, host.number_format(at)?)
            });
            for (at, value, spill) in shown {
                self.host.engine.hold_value(at, value);
                if let Some(spill) = spill {
                    self.host.engine.hold_spill(spill);
                }
            }
            receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision: self.host.revision() }, false);
            return Ok(());
        }
        calculate_full(&mut self.host);
        self.recalculate(receipt);
        Ok(())
    }

    /// Whether `areas` hold some cells of an array formula entered over a range and not others. Excel refuses the
    /// calculation of the range then, and calculates none of it (engine case legacy-arrays, state 11; dc-kr876).
    pub(crate) fn divides_array(&self, areas: &[GridArea]) -> bool {
        let holds = |at| areas.iter().any(|area| area.contains(at));
        let meets = |a: GridArea, b: GridArea| {
            let (from, to, first, last) = (a.first(), a.last(), b.first(), b.last());
            a.sheet() == b.sheet()
                && from.row() <= last.row() && first.row() <= to.row()
                && from.column() <= last.column() && first.column() <= to.column()
        };
        self.host.model.definitions().arrays().any(|array| {
            let area = array.area();
            matches!(array.kind(), calc_doc_model::ArrayKind::Legacy)
                && areas.iter().any(|asked| meets(*asked, area))
                && !areas.iter().any(|asked| asked.contains(area.first()) && asked.contains(area.last()))
                && !(area.first().row()..=area.last().row()).all(|row| {
                    (area.first().column()..=area.last().column())
                        .all(|column| holds(CellKey::new(area.sheet(), row, column).expect("a cell of the array")))
                })
        })
    }

    /// `areas` without the cells that what-if tables fill: Range.Calculate leaves those as they are, and the
    /// next calculation of the sheet or the workbook works them out (Excel 16.0.20729, engine cases
    /// creator-trial-one-cell, -one-output, -only-results, -two-models and -header).
    pub(crate) fn outside_what_if_tables(&self, areas: &[GridArea]) -> Vec<GridArea> {
        let tables = self.host.model.definitions().data_tables();
        tables.iter().fold(areas.to_vec(), |rest, table| {
            rest.into_iter().flat_map(|area| area.subtract(table.area())).collect()
        })
    }

    fn request_calculation(
        &mut self,
        scope: calc_engine::CalcScope,
        selection: calc_engine::EvalSelection,
        observe: bool,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        if self.host.work.is_some() {
            return Err(IntentError::Workbook(
                "Finish or cancel the active calculation before starting a scoped calculation"
                    .into(),
            ));
        }
        if selection == calc_engine::EvalSelection::FormulaEntry
            && !matches!(&scope, calc_engine::CalcScope::Range(areas) if areas.len() == 1 && areas[0].cell_count() == 1)
        {
            return Err(IntentError::Workbook(
                "Formula entry must name exactly one assigned cell".into(),
            ));
        }
        let valid = match &scope {
            calc_engine::CalcScope::Workbook => true,
            calc_engine::CalcScope::Sheet(sheet) => self.host.model.sheet_by_id(*sheet).is_some(),
            calc_engine::CalcScope::Range(areas) => {
                !areas.is_empty()
                    && areas
                        .iter()
                        .all(|area| self.host.model.sheet_by_id(area.sheet()).is_some())
            }
        };
        if !valid {
            return Err(IntentError::Workbook(
                "The calculation scope must name existing worksheet cells".into(),
            ));
        }
        crate::recalc::calculate_scope(&mut self.host, scope, selection);
        self.host.observe_requested_calculation = observe;
        self.recalculate(receipt);
        Ok(())
    }

    /// Interpret one raw cell entry using the session's locale, number format and validation.
    /// The result can be combined with other edits in one transaction.
    pub fn prepare_cell_entry(
        &self,
        at: CellKey,
        text: &str,
    ) -> Result<Vec<CellEdit>, IntentError> {
        self.prepare_entries(at, text, &[GridArea::cell(at)])
    }

    /// Prepare Ctrl+Shift+Enter through the same authored formula path as a cell entry.
    pub fn prepare_legacy_array(
        &self,
        area: GridArea,
        text: &str,
    ) -> Result<CellEdit, IntentError> {
        let edit = self.prepare_legacy_array_by_program(area, text)?;
        if let CellEdit::SetArray { formula, .. } = &edit {
            let failures = self.host.check_array_entry(area, &CellInput::Formula(formula.clone()));
            if let Some(failure) = failures.into_iter().find(|failure| failure.style == crate::validation::ErrorStyle::Stop) {
                return Err(IntentError::Validation(failure));
            }
        }
        Ok(edit)
    }

    /// The same for a macro, which writes what it likes: Excel's rules are for what a person enters.
    pub(crate) fn prepare_legacy_array_by_program(
        &self,
        area: GridArea,
        text: &str,
    ) -> Result<CellEdit, IntentError> {
        crate::check_destination(&self.host, area, crate::PasteMode::All)
            .map_err(IntentError::Copy)?;
        let unsupported = |what| {
            IntentError::Command(crate::CommandError::NotModelled {
                owner: "dc-s2xup",
                what,
            })
        };
        let definitions = self.host.model().definitions();
        if definitions
            .tables()
            .iter()
            .any(|table| table.area.intersection(area).is_some())
            || definitions
                .pivots()
                .tables()
                .any(|pivot| pivot.area.intersection(area).is_some())
            || self
                .host
                .merged_areas(area.sheet())
                .iter()
                .any(|merged| merged.intersection(area).is_some())
        {
            return Err(unsupported("Array entry over a merge, table or PivotTable"));
        }
        let Some(input @ CellInput::Formula(_)) =
            interpret_entry_at(text, Some(&self.host.entry_environment()), &self.host.model, area.first())
                .map_err(IntentError::Entry)?
        else {
            return Err(IntentError::Workbook(
                "Enter a formula for the selected array.".into(),
            ));
        };
        if cells_of(Some(area)).any(|at| self.host.number_format(at) == Some("@")) {
            return Err(unsupported("Array entry over cells formatted as text"));
        }
        let CellInput::Formula(formula) = input else {
            unreachable!("checked the entry type")
        };
        Ok(CellEdit::SetArray {
            array: ArrayFormula::new(area, ArrayKind::Legacy),
            formula,
        })
    }

    /// Prepare a Name Manager change for inclusion in a workbook transaction.
    pub fn prepare_name_edit(&self, edit: crate::NameEdit) -> Result<Vec<CellEdit>, IntentError> {
        self.prepare_name_edit_with_comment(edit, None, &[])
    }

    /// Prepare a definition and its optional comment as one history entry.
    /// A missing comment leaves the existing text alone. An empty comment removes it.
    pub fn prepare_name_edit_with_comment(
        &self,
        edit: crate::NameEdit,
        comment: Option<&str>,
        together: &[crate::NameTogether<'_>],
    ) -> Result<Vec<CellEdit>, IntentError> {
        crate::names::prepare_with_comment(&self.host, edit, comment, together).map_err(IntentError::Workbook)
    }

    /// Prepare the existing PivotTable refresh for a workbook transaction.
    pub fn prepare_pivot_refresh(
        &self,
        sheet: calc_value::SheetId,
        part: &str,
    ) -> Result<Vec<CellEdit>, IntentError> {
        crate::pivot::prepare_refresh(&self.host, sheet, self.host.revision().get(), part)
            .map_err(IntentError::Workbook)
    }

    /// How `command` moves the cells after it, when it moves any: references, scope and what a view stands on go along.
    fn command_coordinates(&self, command: &crate::WorkbookCommand) -> Option<calc_fml::reference::StructuralEdit> {
        match command {
            crate::WorkbookCommand::ShiftCells {
                area, down, insert, ..
            } => Some(calc_fml::reference::StructuralEdit::ShiftCells {
                area: *area,
                down: *down,
                insert: *insert,
            }),
            crate::WorkbookCommand::Table {
                change: change @ (crate::TableChange::InsertColumn { cells, .. }
                    | crate::TableChange::DeleteColumn { cells, .. }), ..
            } => Some(calc_fml::reference::StructuralEdit::ShiftCells {
                area: *cells,
                down: false,
                insert: matches!(change, crate::TableChange::InsertColumn { .. }),
            }),
            crate::WorkbookCommand::Table {
                change: crate::TableChange::ShiftRow { part, cells, insert }, ..
            } => self.host.model().definitions().tables().iter().find(|table| table.part == *part)
                .filter(|table| !(*insert && self.host.model().table_is_empty(table)))
                .and_then(|table| crate::tables::shifted_rows(table, *cells, *insert))
                .map(|area| calc_fml::reference::StructuralEdit::ShiftCells { area, down: true, insert: *insert }),
            crate::WorkbookCommand::Paste(plan) => plan.coordinates(),
            crate::WorkbookCommand::PivotMove { sheet, part, destination, .. } => {
                crate::pivot::location_coordinates(&self.host, *sheet, part, destination)
            }
            _ => None,
        }
    }

    /// `part` after `command`, whose edits [`Self::prepare_workbook_command`] gives: what stands on cells that the
    /// command moves goes along. `None` when nothing moves.
    pub fn carried_view_part(&self, part: &calc_doc_model::ViewPart, command: &crate::WorkbookCommand) -> Option<calc_doc_model::ViewPart> {
        carried_view_part(part, self.host.model().sheets(), &self.command_coordinates(command)?)
    }

    /// Plan a workbook command as the edits of one transaction, without changing the workbook.
    /// This is the planning step [`SkinIntent::Command`] runs before it commits.
    pub fn prepare_workbook_command(
        &self,
        command: crate::WorkbookCommand,
    ) -> Result<Vec<CellEdit>, IntentError> {
        let mut keys = self.sheet_keys.clone();
        crate::actions::prepare(&self.host, &mut keys, command).map_err(IntentError::Workbook)
    }

    /// The first step of a new table over `area` that gets a row for its header: the edits that take the worksheet's
    /// filter off these cells, and the workbook as it is then. `None` where no filter is in the way.
    pub fn without_filter_under(&self, area: calc_value::GridArea) -> Result<Option<(Vec<CellEdit>, Self)>, String> {
        if crate::tables::sheet_filter(&self.host, area, true)? == crate::tables::SheetFilter::Stays {
            return Ok(None);
        }
        let edits = vec![CellEdit::AutoFilter { sheet: area.sheet(), filter: None }];
        let model = self.for_staged_edits(self.host.model().clone()).preview_edits(&edits).map_err(|error| error.to_string())?;
        Ok(Some((edits, self.for_staged_edits(model))))
    }

    /// Plan a chart over the selected cells in the middle of the cells the window shows, as Insert > Charts makes one.
    pub fn prepare_new_chart(
        &self,
        selected: calc_value::GridArea,
        kind: &str,
        shown: calc_value::GridArea,
        by_rows: Option<bool>,
    ) -> Result<Vec<CellEdit>, String> {
        crate::chart::prepare_insert(&self.host, selected, kind, shown, by_rows)
    }

    /// Plan Data > Remove Duplicates (see [`crate::find_duplicates`] for the arguments): no edits when no row shows
    /// the same as one above it. Also where the formulas of the edits come from.
    pub fn prepare_remove_duplicates(
        &self,
        selected: calc_value::GridArea,
        columns: &[u32],
        header: Option<bool>,
    ) -> Result<(Vec<CellEdit>, crate::Duplicates, Option<crate::ShownFrom>), String> {
        crate::duplicates::prepare(self, selected, columns, header)
    }

    /// Plan Data > Subtotal.
    pub fn prepare_subtotals(&self, selected: calc_value::GridArea, asked: &crate::Subtotals) -> Result<Vec<CellEdit>, String> {
        crate::subtotals::prepare(self, selected, asked)
    }

    /// Plan Remove All in the Subtotal dialog.
    pub fn prepare_subtotals_removed(&self, selected: calc_value::GridArea) -> Result<Vec<CellEdit>, String> {
        crate::subtotals::remove(self, selected)
    }

    /// Plan Data > Advanced: copy the records of `list` that meet `criteria` to `to`, or hide the other rows without
    /// `to`. Without `criteria` every record meets them.
    pub fn prepare_advanced_filter(
        &self,
        list: calc_value::GridArea,
        criteria: Option<calc_value::GridArea>,
        to: Option<calc_value::GridArea>,
        unique: bool,
    ) -> Result<Vec<CellEdit>, String> {
        crate::automation::advanced_filter::prepare(self, list, criteria, to, unique)
    }

    /// Plan a worksheet insertion without assigning its identity or changing the workbook.
    pub fn prepare_worksheet_insert(
        &self,
        name: String,
    ) -> Result<(calc_value::SheetId, CellEdit), IntentError> {
        self.prepare_worksheet_insert_at(name, None)
    }

    /// The first unused "SheetN" name, counting up from one past the number of worksheets.
    pub fn next_default_sheet_name(&self) -> String {
        let model = self.host.model();
        (model.sheets().len() as u64 + 1..)
            .map(|n| format!("Sheet{n}"))
            .find(|name| {
                !model.sheets().iter().any(|sheet| {
                    calc_value::workbook_names_equal(&sheet.name().text().to_string_lossy(), name)
                })
            })
            .expect("a free sheet name exists")
    }

    /// Plan a worksheet insertion before the worksheet `before`, or at the end when `before` is `None`.
    pub fn prepare_worksheet_insert_at(
        &self,
        name: String,
        before: Option<calc_value::SheetId>,
    ) -> Result<(calc_value::SheetId, CellEdit), IntentError> {
        self.prepare_sheet_insert(crate::SheetChange::Add { name: name.clone() }, name, before)
    }

    /// The new sheet that `change` adds under `name`, a worksheet or a chart sheet.
    pub(crate) fn prepare_sheet_insert(
        &self,
        change: crate::SheetChange,
        name: String,
        before: Option<calc_value::SheetId>,
    ) -> Result<(calc_value::SheetId, CellEdit), IntentError> {
        if self.host.structure_protected() {
            return Err(IntentError::Workbook(
                "Workbook structure is protected".into(),
            ));
        }
        if self.host.model().sheets().iter().any(|sheet| {
            calc_value::workbook_names_equal(&sheet.name().text().to_string_lossy(), &name)
        }) {
            return Err(IntentError::Workbook(
                "A sheet with that name already exists".into(),
            ));
        }
        let sheet = self
            .host
            .sheet_ids
            .next_id()
            .map_err(|error| IntentError::Workbook(error.to_string()))?;
        let mut keys = self.sheet_keys.clone();
        keys.extend(self.host.sheet_identities.keys().copied());
        let mut edits = crate::actions::prepare(
            &self.host,
            &mut keys,
            crate::WorkbookCommand::Sheet {
                sheet: None,
                change,
            },
        )
        .map_err(IntentError::Workbook)?;
        let mut edit = edits.pop().expect("adding a worksheet prepares one edit");
        if let Some(before) = before {
            let index = self
                .host
                .model()
                .sheets()
                .iter()
                .position(|candidate| candidate.id() == before)
                .ok_or_else(|| IntentError::Workbook("The worksheet is unavailable".into()))?;
            if let CellEdit::Sheet(
                calc_doc_model::SheetEdit::Insert { position, .. } | calc_doc_model::SheetEdit::InsertChartSheet { position, .. },
            ) = &mut edit
            {
                *position = std::num::NonZeroU32::new(index as u32 + 1).unwrap();
            }
        }
        Ok((sheet, edit))
    }

    /// Plan a copy of the worksheet `source` before the sheet `before`, or at the end: one batch, whose
    /// insertion comes first. Commit [`crate::SheetCopy::edits`], then call [`HostSession::finish_sheet_copy`].
    pub fn prepare_sheet_copy(
        &self,
        source: calc_value::SheetId,
        before: Option<calc_value::SheetId>,
    ) -> Result<crate::SheetCopy, crate::SheetCopyRefusal> {
        crate::sheet_copy::prepare(self, None, source, before, &[], false)
    }

    /// [`Self::prepare_sheet_copy`] for a sheet of the workbook `from`, or of this one. The sheets `with` of `from` come
    /// at the same time, and `leave` it.
    pub(crate) fn prepare_sheet_copy_from(
        &self, from: Option<&Self>, source: calc_value::SheetId, before: Option<calc_value::SheetId>,
        with: &[calc_value::SheetId], leave: bool,
    ) -> Result<crate::SheetCopy, crate::SheetCopyRefusal> {
        crate::sheet_copy::prepare(self, from, source, before, with, leave)
    }

    /// [`Self::finish_sheet_copy`] for a sheet of the workbook `from`, or of this one.
    pub(crate) fn finish_sheet_copy_from(&mut self, from: Option<&Self>, copy: &crate::SheetCopy) {
        match from {
            Some(from) => crate::sheet_copy::finish_from(self, from.host(), copy),
            None => crate::sheet_copy::finish(self, copy),
        }
    }

    /// Give a committed copy the display settings, the selection and the protection of its source.
    pub fn finish_sheet_copy(&mut self, copy: &crate::SheetCopy) {
        crate::sheet_copy::finish(self, copy);
    }

    /// Stage worksheet insertion, rename, moves, deletion and visibility, cell contents, worksheet properties, PivotTable caches and view-part edits as for commit.
    /// The returned root is for inspection only; the live model, history and calculation stay put.
    pub fn preview_edits(
        &mut self,
        edits: &[CellEdit],
    ) -> Result<Arc<calc_doc_model::ModelRoot>, IntentError> {
        if edits.iter().any(|edit| {
            !matches!(
                edit,
                CellEdit::Set { .. }
                    | CellEdit::SetArray { .. }
                    | CellEdit::SetDataTable(_)
                    | CellEdit::Clear { .. }
                    | CellEdit::Styles(_)
                    | CellEdit::SetFormat { .. }
                    | CellEdit::TextSources(_)
                    | CellEdit::Merges { .. }
                    | CellEdit::Watches { .. }
                    | CellEdit::AutoFilter { .. }
                    | CellEdit::Tables(_)
                    | CellEdit::Pivots(_)
                    | CellEdit::ConditionalRules { .. }
                    | CellEdit::Validations { .. }
                    | CellEdit::Scenarios { .. }
                    | CellEdit::ReviewNotes { .. }
                    | CellEdit::ReviewLinks { .. }
                    | CellEdit::SetName { .. }
                    | CellEdit::RestoreNames(_)
                    | CellEdit::AxisFormat(_)
                    | CellEdit::SetIteration(_)
                    | CellEdit::DefaultRowHeight { .. }
                    | CellEdit::RowsHiddenByDefault { .. }
                    | CellEdit::DefaultColumnWidth { .. }
                    | CellEdit::Axis(_)
                    | CellEdit::PageSetup { .. }
                    | CellEdit::TabColor { .. }
                    | CellEdit::FrozenPanes { .. }
                    | CellEdit::PaneLayout { .. }
                    | CellEdit::Charts { .. }
                    | CellEdit::Sparklines { .. }
                    | CellEdit::Stacking { .. }
                    | CellEdit::Shapes { .. }
                    | CellEdit::View(_)
                    | CellEdit::Sheet(
                        calc_doc_model::SheetEdit::Insert { .. }
                            | calc_doc_model::SheetEdit::InsertChartSheet { .. }
                            | calc_doc_model::SheetEdit::Rename { .. }
                            | calc_doc_model::SheetEdit::Move { .. }
                            | calc_doc_model::SheetEdit::Remove { .. }
                            | calc_doc_model::SheetEdit::SetVisibility { .. }
                    )
            )
        }) {
            return Err(IntentError::Workbook(
                "Preview supports worksheet insertion, rename, moves, deletion and visibility, rows and columns, cell contents, iterative calculation, worksheet properties, page setup, PivotTable caches and view-part edits".into(),
            ));
        }
        let edits = self.authored_edits(edits.to_vec());
        crate::command::preview_slice(&mut self.host, &edits).map_err(IntentError::Command)
    }

    /// Preview a paste, including any view anchors that follow a cut.
    pub fn preview_skin_paste(
        &mut self,
        paste: &crate::PastePlan,
    ) -> Result<Arc<calc_doc_model::ModelRoot>, IntentError> {
        self.preview_edits(&self.prepare_skin_move(paste)?.edits)
    }

    /// The edits a revision-bound paste or move commits on this session, with its coordinate
    /// change and selection, so a proposal group can commit it beside other units.
    pub fn prepare_skin_move(&self, paste: &crate::PastePlan) -> Result<SkinMove, IntentError> {
        let mut edits = paste
            .clone()
            .into_edits(&self.host)
            .map_err(IntentError::Workbook)?;
        self.map_view_part(&mut edits, paste.coordinates().as_ref());
        Ok(SkinMove { edits, coordinates: paste.coordinates(), selection: paste.selection() })
    }

    /// Prepare the same entry at every target, rebasing formulas from the specified origin.
    pub fn prepare_entries(
        &self,
        origin: CellKey,
        text: &str,
        areas: &[GridArea],
    ) -> Result<Vec<CellEdit>, IntentError> {
        Ok(self.authored_edits(self.prepare_typed(origin, text, areas)?.edits))
    }

    /// [`HostSession::prepare_entries`] with what [`HostSession::prepare_entry_formats`] needs. A formula is as it
    /// was typed: committing or previewing the edits writes its file form.
    pub fn prepare_typed(
        &self,
        origin: CellKey,
        text: &str,
        areas: &[GridArea],
    ) -> Result<TypedEntry, IntentError> {
        self.prepare_entries_from(origin, areas, CellEntry::Typed(text))
    }

    /// [`HostSession::prepare_typed`] for one cell of several that go in together. The rules of data validation are not
    /// asked yet: they judge all the entries at once ([`HostState::check_entries_in`]), so that a limit in one field
    /// counts for the amount in another.
    pub fn prepare_typed_together(&self, at: CellKey, text: &str) -> Result<TypedEntry, IntentError> {
        self.prepare_entries_from_with(at, &[GridArea::cell(at)], CellEntry::Typed(text), false)
    }

    /// What Excel makes of `text` typed over the cell `at` (not begun with F2, nor pasted): in a percent cell a text
    /// that starts with a digit, or a sign and a digit, gets a percent sign ([`crate::entry_format::percent_entry`]).
    pub fn typed_over<'a>(&self, at: CellKey, text: &'a str) -> std::borrow::Cow<'a, str> {
        crate::entry_format::percent_entry(text, self.host.number_format(at))
    }

    /// [`HostSession::prepare_typed`] for one field of plain text from the clipboard: read as typed, but a leading
    /// apostrophe is part of the text, and `1/2` is a day also in a number cell.
    pub fn prepare_pasted(&self, at: CellKey, text: &str) -> Result<TypedEntry, IntentError> {
        let forced = text.starts_with('\'').then(|| format!("'{text}"));
        let entry = CellEntry::Pasted(forced.as_deref().unwrap_or(text));
        self.prepare_entries_from(at, &[GridArea::cell(at)], entry)
    }

    /// Refuses an entry in a locked cell of a protected sheet, whoever types it: a page, a command line or a program
    /// that uses the library.
    fn open_to_entry(&self, areas: &[GridArea]) -> Result<(), IntentError> {
        let refuses = |area: &GridArea| self.host.protection_refuses(area.sheet(), crate::ProtectedEdit::Cells(&[*area])).unwrap_or(true);
        if areas.iter().any(refuses) {
            return Err(IntentError::Workbook("The cell is on a protected sheet. To make a change, unprotect the sheet.".into()));
        }
        Ok(())
    }

    /// What an entry in one cell changes beside the cell: its format, or in the header or total row of a table the
    /// table itself.
    fn finish_entry(&self, at: CellKey, typed: &mut TypedEntry) -> Result<(), IntentError> {
        let formats = self.prepare_entry_formats(std::slice::from_ref(typed))?;
        typed.edits.extend(formats);
        crate::tables::follow_edges(&self.host, &mut typed.edits).map_err(IntentError::Workbook)?;
        Ok(())
    }

    /// The formats Excel gives the cells of `typed` ([`crate::entry_format`]).
    pub fn prepare_entry_formats(&self, typed: &[TypedEntry]) -> Result<Vec<CellEdit>, IntentError> {
        crate::entry_format::prepare(&self.host, typed).map_err(IntentError::Workbook)
    }

    /// One field of a text file read as an entry, without the format it gives its cell
    /// ([`Self::prepare_entry_formats`] gives those of all fields at once).
    pub(crate) fn prepare_text_field(&self, at: CellKey, text: &str) -> Result<TypedEntry, IntentError> {
        self.prepare_entries_from(at, &[GridArea::cell(at)], CellEntry::Pasted(text))
    }

    /// The edits that put a program's `text` in the areas, with the formats it gives them.
    pub(crate) fn prepare_program_entries(&self, areas: &[GridArea], text: &str) -> Result<Vec<CellEdit>, IntentError> {
        let mut edits = Vec::new();
        for area in areas {
            let entry = CellEntry::Program { text, number: None, form: FormulaForm::Dynamic, regional: false };
            let typed = self.prepare_entries_from(area.first(), &[*area], entry)?;
            let formats = self.prepare_entry_formats(std::slice::from_ref(&typed))?;
            edits.extend(typed.edits.into_iter().chain(formats));
        }
        Ok(edits)
    }

    /// Prepare an exact literal for the same validated worksheet entry route.
    pub fn prepare_literal_entries(
        &self,
        origin: CellKey,
        input: CellInput,
        areas: &[GridArea],
    ) -> Result<Vec<CellEdit>, IntentError> {
        if matches!(input, CellInput::Formula(_)) {
            return Err(IntentError::Workbook("Choose a literal cell value.".into()));
        }
        Ok(self.prepare_entries_from(origin, areas, CellEntry::Literal(input))?.edits)
    }

    /// The formula of the cell `at` with its links, when `text` is what the cell shows for it. Another formula is read
    /// again, as Excel does, and a Ctrl+Shift+Enter array becomes an ordinary formula.
    fn held_as_shown(&self, at: CellKey, text: &str) -> Option<CellInput> {
        let model = self.host.model();
        let input = model.cell(at).filter(|input| {
            matches!(input, CellInput::Formula(formula)
                if !calc_fml::array_form::numbered_books(&format!("={}", formula.text().to_string_lossy())).is_empty())
        })?;
        let fixed = model.array_containing(at).is_some_and(|array| array.kind() == calc_doc_model::ArrayKind::Legacy);
        (!fixed && self.host.shown_formula(at)? == text).then(|| input.clone())
    }

    /// [`HostSession::prepare_literal_entries`] for one cell of several that go in together, as
    /// [`HostSession::prepare_typed_together`].
    pub fn prepare_literal_together(&self, at: CellKey, input: CellInput) -> Result<Vec<CellEdit>, IntentError> {
        if matches!(input, CellInput::Formula(_)) {
            return Err(IntentError::Workbook("Choose a literal cell value.".into()));
        }
        Ok(self.prepare_entries_from_with(at, &[GridArea::cell(at)], CellEntry::Literal(input), false)?.edits)
    }

    fn prepare_entries_from(
        &self,
        origin: CellKey,
        areas: &[GridArea],
        entry: CellEntry<'_>,
    ) -> Result<TypedEntry, IntentError> {
        // Excel's rules are for what a person enters: a macro writes what it likes, and nothing pasted is judged.
        let checked = !matches!(entry, CellEntry::Program { .. } | CellEntry::Pasted(_));
        self.prepare_entries_from_with(origin, areas, entry, checked)
    }

    fn prepare_entries_from_with(
        &self,
        origin: CellKey,
        areas: &[GridArea],
        entry: CellEntry<'_>,
        checked: bool,
    ) -> Result<TypedEntry, IntentError> {
        let count = areas.iter().map(|area| area.cell_count()).sum::<u64>();
        if count == 0 {
            return Err(IntentError::EmptySelection);
        }
        if count > crate::copy::COPY_LIMIT {
            return Err(IntentError::Copy(crate::copy::CopyRefusal::TooLarge {
                cells: count,
            }));
        }
        let program = matches!(entry, CellEntry::Program { .. });
        let person = matches!(entry, CellEntry::Typed(_));
        let mut edits = Vec::new();
        let mut seen = BTreeSet::new();
        // Ctrl+Enter targets each merged cell once. Exclude covered addresses
        // before relocating formulas or validating inputs, or Unmerge would
        // expose entries the user never saw. What a macro puts into a covered
        // cell is dropped without an error (Excel 16.0.20729).
        if count > 1 || program {
            let merges = self.host.merged_areas(origin.sheet());
            for area in areas {
                for merged in &merges {
                    if let Some(part) = merged.intersection(*area) {
                        seen.extend(cells_of(Some(part)).filter(|&at| at != merged.first()));
                    }
                }
            }
        }
        let mut environment = self.host.entry_environment();
        if let CellEntry::Program { text, regional: false, .. } = entry {
            environment = crate::entry::us_english(text, environment);
        }
        // A Text cell keeps what is typed as text, also where another cell refuses it (`+$5`).
        let kept = |text: &str| {
            !text.is_empty()
                && !text.starts_with('\'')
                && areas.iter().all(|area| cells_of(Some(*area)).all(|at| self.host.number_format(at) == Some("@")))
        };
        let (read, text) = match &entry {
            CellEntry::Typed(text) | CellEntry::Pasted(text) if kept(text) => {
                (read_entry_at(&format!("'{text}"), &environment, &self.host.model, origin), Some(*text))
            }
            CellEntry::Pasted(text) if crate::entry::trailing_minus(text, &environment).is_some() => {
                (read_entry_at(&format!("'{text}"), &environment, &self.host.model, origin), Some(*text))
            }
            CellEntry::Typed(text) | CellEntry::Pasted(text) => {
                (crate::entry::person_entry_at(text, &environment, &self.host.model, origin), Some(*text))
            }
            CellEntry::Program { text, number: Some(number), .. } => {
                (Ok((Some(CellInput::Number(*number)), calc_fml::EntryFormat::General)), Some(*text))
            }
            CellEntry::Program { text, .. } => {
                let read = match read_entry_at(text, &environment, &self.host.model, origin) {
                    Err(EntryRefusal::Signed { .. } | EntryRefusal::EmptyFormula) => crate::entry::program_entry(text, &environment),
                    read => read,
                };
                (read, Some(*text))
            }
            CellEntry::Literal(input) => (Ok((Some(input.clone()), calc_fml::EntryFormat::General)), None),
        };
        // `1/2` is a half in a cell that shows digits, whatever it is in another.
        let route = match entry {
            CellEntry::Pasted(_) => crate::EntryRoute::Pasted,
            _ => crate::EntryRoute::Entered,
        };
        let half = |at: CellKey| {
            let text = crate::entry_format::as_fraction(text?, self.host.number_format(at), route)?;
            match interpret_entry_in(&text, Some(&environment)) {
                Ok(input @ Some(CellInput::Number(_))) => input,
                _ => None,
            }
        };
        let (entry, format) = match (read, &entry) {
            (Ok((Some(CellInput::Formula(formula)), format)), CellEntry::Program { form, .. }) => {
                let formula = match form {
                    calc_doc_model::FormulaForm::Legacy => crate::shown::entered_ordinary(&self.host.model, origin, &formula),
                    form => FormulaText::with_form(formula.text().clone(), *form).expect("entry parser accepted a nonempty formula"),
                };
                (Some(CellInput::Formula(formula)), format)
            }
            // A link that the cell shows stays with its file where two files have one name.
            (Ok((Some(CellInput::Formula(_)), format)), CellEntry::Typed(text)) if self.held_as_shown(origin, text).is_some() => {
                (self.held_as_shown(origin, text), format)
            }
            (Ok((Some(CellInput::Formula(formula)), format)), CellEntry::Typed(_)) => {
                let closed = crate::entry::closed(&formula.text().to_string_lossy())
                    .and_then(|text| {
                        formula.rewritten(ExcelText::from_utf16_code_units(text.encode_utf16().collect())).ok()
                    });
                (Some(CellInput::Formula(closed.unwrap_or(formula))), format)
            }
            (Ok(read), _) => read,
            // `-$1/2` is no formula, but a number in a number cell.
            (Err(_), CellEntry::Typed(_))
                if areas.iter().all(|area| cells_of(Some(*area)).all(|at| half(at).is_some())) =>
            {
                (None, calc_fml::EntryFormat::General)
            }
            (Err(refusal), _) => return Err(IntentError::Entry(refusal)),
        };
        // What was shown and is entered as it was stays the formula that it was: the text shows the @ of an ordinary
        // formula and the name of a linked file, and read again it could be another one. The other cells get that formula
        // for their own place, as they do any other.
        let entry = match text {
            Some(text) if person && matches!(entry, Some(CellInput::Formula(_) | CellInput::Text(_))) => self.host.as_shown(origin, text).or(entry),
            _ => entry,
        };
        for area in areas {
            for at in cells_of(Some(*area)).filter(|at| seen.insert(*at)) {
                let input = match &entry {
                    Some(CellInput::Formula(formula)) if at != origin => Some(CellInput::Formula(
                        calc_engine::relocate_formula(&self.host.model, formula, origin, at)
                            .ok_or(IntentError::Copy(crate::copy::CopyRefusal::Unrelocatable {
                                at: origin,
                            }))?,
                    )),
                    other => other.clone(),
                };
                let input = half(at).or(input);
                // A cell formatted as text (`@`) keeps what is typed as text, a formula's or a
                // number's spelling too (Excel 16.0.20527, 2026-11-16, Touchstone sheet cases:
                // =GROUPBY(...) entered over a text cell reads back as its own text). An entry
                // that begins with an apostrophe keeps its own reading.
                let input = match (input, text) {
                    (
                        input @ Some(
                            CellInput::Formula(_)
                            | CellInput::Number(_)
                            | CellInput::Logical(_)
                            | CellInput::Error(_),
                        ),
                        Some(text),
                    ) if !text.starts_with('\'') && self.host.number_format(at) == Some("@") => {
                        calc_doc_model::CellText::new(ExcelText::from_utf16_code_units(
                            text.encode_utf16().collect(),
                        ))
                        .map(CellInput::Text)
                        .or(input)
                    }
                    (other, _) => other,
                };
                edits.push(match input {
                    // The formula as entered. The commit and the preview write its file form, where the names
                    // that the same edits define are known (dc-62ywo: `=Rate*A1` beside a new name Rate).
                    Some(input) => CellEdit::Set { at, input },
                    None => CellEdit::Clear {
                        area: GridArea::cell(at),
                    },
                });
            }
        }
        let entries: Vec<_> = edits
            .iter()
            .filter_map(|edit| match edit {
                CellEdit::Set { at, input } => Some((*at, Some(input))),
                CellEdit::Clear { area } => Some((area.first(), None)),
                _ => None,
            })
            .collect();
        // Excel's rules are for what a person enters; a macro writes what it likes.
        if program || !checked {
            return Ok(TypedEntry { text: text.unwrap_or_default().to_owned(), format, edits, route, alert: None });
        }
        let mut alert = None;
        for (_, failure) in self.host.check_entries(&entries, &[]) {
            if failure.style == crate::validation::ErrorStyle::Stop {
                return Err(IntentError::Validation(failure));
            }
            alert.get_or_insert(failure);
        }
        Ok(TypedEntry { text: text.unwrap_or_default().to_owned(), format, edits, route, alert })
    }

    /// An edit as the model holds it. A formula's text is put in its file form
    /// ([`calc_doc::file_form`]): a function newer than Excel 2007 takes the `_xlfn.` prefix the
    /// package holds it with, which is how the model and the engine read a loaded formula (without
    /// it, `SEQUENCE(3)` names no function and is #NAME?). A formula set into one cell that can
    /// return an array is authored as a dynamic array over that cell, as Excel stores a formula
    /// typed or pasted into a cell, so the engine spills its result. A formula whose text the
    /// parser does not read is left as typed, for the edit to refuse.
    pub(crate) fn authored(&self, edit: CellEdit) -> CellEdit {
        Self::authored_with_names(&self.host.model, &self.host.functions, edit, &BTreeMap::new(), &mut Default::default())
    }

    /// [`Self::authored`] for a formula entered at `at` in the workbook that `host` holds: its text and form in the model.
    pub(crate) fn authored_formula(host: &HostState, at: CellKey, formula: &FormulaText) -> FormulaText {
        let edit = CellEdit::Set { at, input: CellInput::Formula(formula.clone()) };
        match Self::authored_with_names(&host.model, &host.functions, edit, &BTreeMap::new(), &mut Default::default()) {
            CellEdit::Set { input: CellInput::Formula(formula), .. } | CellEdit::SetArray { formula, .. } => formula,
            _ => formula.clone(),
        }
    }

    fn authored_edits(&self, edits: Vec<CellEdit>) -> Vec<CellEdit> {
        Self::authored_edits_in(&self.host.model, &self.host.functions, edits)
    }

    fn authored_edits_in(
        model: &calc_doc_model::ModelRoot,
        functions: &calc_fml::CallableTable,
        edits: Vec<CellEdit>,
    ) -> Vec<CellEdit> {
        let mut pending =
            BTreeMap::<calc_doc_model::value::NameKey, std::collections::VecDeque<String>>::new();
        for edit in &edits {
            match edit {
                CellEdit::SetName {
                    name,
                    scope,
                    formula,
                } => {
                    let key = calc_doc_model::value::NameKey::new(*scope, name);
                    let queue = pending.entry(key.clone()).or_insert_with(|| {
                        model
                            .definitions()
                            .name_table()
                            .matching(&key)
                            .map(|node| node.definition().formula.clone())
                            .collect()
                    });
                    match formula {
                        Some(formula) => {
                            if let Some(first) = queue.front_mut() {
                                *first = formula.clone();
                            } else {
                                queue.push_back(formula.clone());
                            }
                        }
                        None => {
                            queue.pop_front();
                        }
                    }
                }
                CellEdit::RestoreNames(names) => {
                    for snapshot in names {
                        pending.insert(
                            snapshot.key.clone(),
                            snapshot
                                .records
                                .iter()
                                .map(|record| record.definition.formula.clone())
                                .collect(),
                        );
                    }
                }
                _ => {}
            }
        }
        let names: BTreeMap<_, _> = pending
            .into_iter()
            .map(|(key, mut values)| (key, values.pop_front()))
            .collect();
        let mut as_written = HashMap::new();
        let released = arrays_replaced(model, &edits).into_iter().map(|area| CellEdit::Clear { area });
        released
            .chain(edits)
            .map(|edit| Self::authored_with_names(model, functions, edit, &names, &mut as_written))
            .collect()
    }

    fn authored_with_names(
        model: &calc_doc_model::ModelRoot,
        functions: &calc_fml::CallableTable,
        edit: CellEdit,
        names: &BTreeMap<calc_doc_model::value::NameKey, Option<String>>,
        // The formulas that are stored as they are written, by what their copies share, and whether they are dynamic.
        as_written: &mut HashMap<String, bool>,
    ) -> CellEdit {
        // A formula that only keeps its text while a name changes is not written anew.
        if let CellEdit::Set { at, input: CellInput::Formula(formula) } = &edit
            && formula.has_settled_names()
            && let Some(CellInput::Formula(held)) = model.cell(*at)
            && (held.form(), held.text()) == (formula.form(), formula.text())
        {
            return edit;
        }
        let shared = match &edit {
            CellEdit::Set { at, input: CellInput::Formula(formula) } => {
                let text = String::from_utf16(formula.text().utf16_code_units()).ok();
                text.and_then(|text| calc_fml::reference::written_alike_key(&text, *at)).map(|key| {
                    let form = formula.is_form_explicit().then(|| formula.form());
                    format!("{:?} {form:?} {:?} {key}", at.sheet(), crate::shown::own_table(model, *at))
                })
            }
            _ => None,
        };
        let entered = |at, text: FormulaText, dynamic| match dynamic {
            true => CellEdit::SetArray {
                array: ArrayFormula::new(GridArea::cell(at), ArrayKind::Dynamic { collapsed: false }),
                formula: text,
            },
            false => CellEdit::Set { at, input: CellInput::Formula(text) },
        };
        if let (CellEdit::Set { at, input: CellInput::Formula(formula) }, Some(&dynamic)) =
            (&edit, shared.as_ref().and_then(|key| as_written.get(key)))
        {
            let form = if dynamic { calc_doc_model::FormulaForm::Dynamic } else { calc_doc_model::FormulaForm::Legacy };
            if let Ok(text) = FormulaText::with_form(formula.text().clone(), form) {
                return entered(*at, text, dynamic);
            }
        }
        let file_form = |formula: &FormulaText, sheet| {
            let lookup = |qualifier: Option<&str>, spelling: &str| {
                calc_doc::name_meant(model, Some(sheet), qualifier, spelling, |scope, name| {
                    names.get(&calc_doc_model::value::NameKey::new(scope, name)).map(Option::as_deref)
                })
            };
            let mut links = model.definitions().external_file_names();
            if let Some(own) = model.definitions().workbook_name() {
                links.push((0, own.rsplit(['/', '\\']).next().unwrap_or(own).to_owned()));
            }
            let form = calc_doc::file_form_with_lookup(formula, &lookup, &links).ok()?;
            let dynamic = if formula.is_form_explicit() {
                formula.form() == calc_doc_model::FormulaForm::Dynamic
            } else {
                form.dynamic
            };
            let text = FormulaText::with_form(
                ExcelText::from_utf16_code_units(form.text),
                if dynamic {
                    calc_doc_model::FormulaForm::Dynamic
                } else {
                    calc_doc_model::FormulaForm::Legacy
                },
            )
            .ok()?;
            Some((text, dynamic))
        };
        // The names as the edit leaves them.
        let has = |scope, name: &str| match names.get(&calc_doc_model::value::NameKey::new(scope, name)) {
            Some(changed) => changed.is_some(),
            None => model.definitions().name_table().lookup(scope, name).is_some(),
        };
        let stored = |formula: &FormulaText, at| {
            let written = crate::shown::stored_references(model, at, formula).unwrap_or_else(|| formula.clone());
            let written = String::from_utf16(written.text().utf16_code_units()).ok()
                .and_then(|text| crate::shown::stored_workbook_names(model, &text, &has))
                .and_then(|text| crate::shown::retexted(&written, &text))
                .unwrap_or(written);
            crate::shown::stored_add_in_calls(functions, &written).unwrap_or(written)
        };
        match edit {
            CellEdit::Set {
                at,
                input: CellInput::Formula(formula),
            } => match file_form(&stored(&formula, at), at.sheet()) {
                Some((text, dynamic)) => {
                    if text.text() == formula.text()
                        && let Some(key) = shared
                    {
                        as_written.insert(key, dynamic);
                    }
                    entered(at, text, dynamic)
                }
                None => CellEdit::Set {
                    at,
                    input: CellInput::Formula(formula),
                },
            },
            CellEdit::SetArray { array, formula } => {
                let text =
                    file_form(&stored(&formula, array.anchor()), array.anchor().sheet()).map_or(formula, |(text, _)| text);
                CellEdit::SetArray {
                    array,
                    formula: FormulaText::with_form(
                        text.text().clone(),
                        calc_doc_model::FormulaForm::Dynamic,
                    )
                    .expect("a nonempty array source"),
                }
            }
            CellEdit::SetName { name, scope, formula: Some(formula) } => {
                let (equals, text) = formula.strip_prefix('=').map_or(("", formula.as_str()), |text| ("=", text));
                let numbered = crate::between_books::with_link_numbers(model, text, scope);
                let text = numbered.as_deref().unwrap_or(text);
                let referred = crate::shown::written_references(model, text);
                let own = crate::shown::stored_workbook_names(model, referred.as_deref().unwrap_or(text), &has);
                let written = own.or(referred).or(numbered).map(|text| format!("{equals}{text}"));
                CellEdit::SetName { name, scope, formula: Some(written.unwrap_or(formula)) }
            }
            CellEdit::Controls { sheet, mut controls } => {
                for text in controls.iter_mut().flat_map(|control| [&mut control.link, &mut control.range]).flatten() {
                    if let Some(numbered) = crate::between_books::with_link_numbers(model, text, calc_doc_model::NameScope::Sheet(sheet)) {
                        *text = numbered;
                    }
                }
                CellEdit::Controls { sheet, controls }
            }
            edit => edit,
        }
    }

    fn check_interest(&self, interest: &Interest) -> Result<(), IntentError> {
        if let Interest::Areas(areas) = interest {
            for area in areas {
                self.check_interest(&Interest::Area(*area))?;
            }
            return Ok(());
        }
        let sheet = match interest {
            Interest::Area(area) => area.sheet(),
            Interest::Sheet(sheet) => *sheet,
            Interest::Selection => return Ok(()),
            Interest::Areas(_) => unreachable!("checked above"),
        };
        match self.host.model.sheet_by_id(sheet) {
            Some(_) => Ok(()),
            None => Err(IntentError::UnknownSheet(sheet)),
        }
    }

    /// Commits `edits` as one transaction, records it as an undo step, delivers its deltas and,
    /// in automatic mode, recalculates.
    fn edit(
        &mut self,
        edits: Vec<CellEdit>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        self.edit_coordinates(edits, None, None, receipt)
    }

    /// The anchors of the spills that `edits` put something in the way of: a constant or formula in a
    /// spilled cell, entered or copied there, a data table, or a merge over any cell of the spill. Under Manual
    /// calculation Excel collapses such a spill at once, without a calculation: the anchor shows #SPILL!
    /// and the other spilled cells are emptied, also when the file's values are still shown (Excel
    /// 16.0.20625.20108, engine case manual-spills, dc-sivbk; dc-p9ila, dc-v3ikr.39). An unmerge waits for Calculate.
    /// A spill collapses so too when its formula waits for a calculation that would make it smaller (Excel 16.0.20729, engine cases
    /// ms-stockresize-*), and when a cell it fills is cleared, though nothing is in its way then: the next calculation
    /// shows it again (ms-rankties-solo, -matrix and -check).
    fn spills_entered_into(&mut self, edits: &[CellEdit]) -> Vec<CellKey> {
        if self.host.calc_mode() != CalcMode::Manual {
            return Vec::new();
        }
        let mut areas = Vec::new();
        let mut cleared = Vec::new();
        for edit in edits {
            match edit {
                CellEdit::Set { at, .. } => areas.push(GridArea::cell(*at)),
                CellEdit::Clear { area } => cleared.push(*area),
                CellEdit::SetArray { array, .. } => areas.push(array.area()),
                CellEdit::SetDataTable(table) => areas.push(table.area()),
                CellEdit::Merges { sheet, areas: merges } => {
                    let before = self.host.merged_areas(*sheet);
                    areas.extend(merges.iter().filter(|merge| !before.contains(merge)));
                }
                _ => {}
            }
        }
        let mut anchors: BTreeSet<CellKey> =
            GridArea::join_all(areas).into_iter().flat_map(|area| self.host.engine.spill_anchors_meeting(area)).collect();
        let inside: Vec<CellKey> = cleared.iter().flat_map(|area| self.host.engine.spill_anchors_meeting(*area)).collect();
        anchors.extend(&inside);
        anchors.retain(|at| !cleared.iter().any(|area| area.contains(*at)));
        // An anchor that gets something else holds no spill any more.
        for edit in edits {
            match edit {
                _ if anchors.is_empty() => break,
                CellEdit::Set { at, .. } => anchors.remove(at),
                CellEdit::SetArray { array, .. } => anchors.remove(&array.anchor()),
                _ => false,
            };
        }
        self.waiting_spills =
            anchors.iter().copied().filter(|at| inside.contains(at) || self.host.engine.calculation_required_at(*at)).collect();
        anchors.into_iter().collect()
    }

    /// However a formula comes into the workbook, Excel shows a value in it at once, under Manual calculation too:
    /// calculates those that a command entered and that neither moved with their value nor were calculated yet
    /// (dc-v3ikr.52). One that reads another of them has a value only after it, so those left without one go again.
    /// A `plain` edit, no one's entry on the screen, leaves the calculation to whoever sent it; what it entered within
    /// another command is that command's.
    fn show_entered(&mut self, plain: bool, within: bool, receipt: &mut IntentReceipt) {
        if plain && within {
            return;
        }
        if plain {
            self.unshown.clear();
            self.replacing.clear();
            self.moved = false;
            return;
        }
        let mut entered = std::mem::take(&mut self.unshown);
        let mut replacing = std::mem::take(&mut self.replacing);
        let moved = std::mem::take(&mut self.moved);
        if self.host.calc_mode() != CalcMode::Manual {
            return;
        }
        if moved {
            replacing.extend(self.spills_over_content());
        }
        self.collapse_spills(replacing.into_iter().collect(), receipt);
        self.show_formulas(entered, receipt);
    }

    /// Calculates `entered`, each alone. One that reads another of them has a value only after it.
    fn show_formulas(&mut self, mut entered: Vec<CellKey>, receipt: &mut IntentReceipt) {
        entered.sort();
        entered.dedup();
        let mut left = usize::MAX;
        loop {
            // The value of the formula that stood there before is not the entered one's.
            entered.retain(|at| self.host.engine.permitted_cache(*at).is_none());
            if entered.is_empty() || entered.len() >= left {
                break;
            }
            left = entered.len();
            self.collapse_spills(entered.clone(), receipt);
        }
        // Formulas entered together that wait for one another read 0 in those not calculated yet, as one entered on
        // a circle does.
        if self.host.work.is_none() {
            entered.retain(|at| {
                let held = self.host.engine.result(*at);
                self.host.engine.permitted_cache(*at).is_none()
                    && held.is_none_or(calc_engine::FormulaResult::awaits_another_cell)
            });
            self.show_zeros(entered.clone(), receipt);
            self.collapse_spills(entered, receipt);
        }
        self.unshown.clear();
    }

    /// Calculates each spill anchor alone, as an entry; what depends on it stays as it was.
    fn collapse_spills(&mut self, anchors: Vec<CellKey>, receipt: &mut IntentReceipt) {
        self.unshown.extend(&anchors);
        anchors.iter().for_each(|at| drop(self.replacing.remove(at)));
        if self.host.work.is_some() {
            let steps = self.history.undo_depth();
            self.owed.extend(anchors.iter().filter_map(|at| Some((self.host.engine.node_at(*at)?, steps))));
            return;
        }
        for anchor in anchors {
            let budget = self.recalc_budget;
            self.recalc_budget = WorkBudget::UNLIMITED;
            let requested = self.request_calculation(
                calc_engine::CalcScope::Range(vec![GridArea::cell(anchor)]),
                calc_engine::EvalSelection::FormulaEntry,
                false,
                receipt,
            );
            while requested.is_ok()
                && self.host.work.is_some()
                && !matches!(
                    receipt.recalc,
                    Some(HostProgress::Waiting { .. } | HostProgress::Failed(_) | HostProgress::Cancelled)
                )
            {
                self.recalculate(receipt);
            }
            self.recalc_budget = budget;
            let spill = calc_doc_model::value::CalcValue::error(calc_doc_model::value::WorksheetErrorCode::Spill);
            if self.waiting_spills.remove(&anchor)
                && self.host.work.is_none()
                && !self.host.engine.result(anchor).and_then(|result| result.calculated()).is_some_and(|(value, _)| *value == spill)
            {
                self.host.engine.hold_value(anchor, spill);
                receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision: self.host.revision() }, false);
            }
        }
    }

    /// A cell entry: [`Self::edit`], then the collapse of the spills it entered into.
    fn enter(
        &mut self,
        edits: Vec<CellEdit>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        // A heading entered with them can rename a table's column, which writes other formulas anew; these are entered.
        let entered = self.formulas_entered(&edits);
        let edits = self.authored_edits(edits);
        let mut anchors = self.spills_entered_into(&edits);
        anchors.extend(entered);
        anchors.extend(self.formulas_entered(&edits));
        anchors.sort();
        anchors.dedup();
        self.edit(edits, receipt)?;
        self.collapse_spills(anchors, receipt);
        Ok(())
    }

    /// Under Manual calculation Excel calculates a formula as it is entered, from the values its precedents hold
    /// (stale ones included); what depends on it stays as it was (dc-hpng4; engine cases manual-entry,
    /// manual-range-ops). The cells of the formulas `edits` enter then; none in the other modes, where the
    /// recalculation after the edit has them.
    fn formulas_entered(&self, edits: &[CellEdit]) -> Vec<CellKey> {
        self.formulas_entered_in(&self.host.model, edits)
    }

    /// [`Self::formulas_entered`] for `edits` of `model`, which those of the same command before them made.
    fn formulas_entered_in(&self, model: &calc_doc_model::ModelRoot, edits: &[CellEdit]) -> Vec<CellKey> {
        if self.host.calc_mode() != CalcMode::Manual {
            return Vec::new();
        }
        let renamed = Self::renamed(model, edits);
        // A formula that reads what is renamed only follows it. Another formula in its place is entered.
        let follows = |at: CellKey, now: &calc_doc_model::FormulaText| match model.cell(at) {
            Some(CellInput::Formula(held)) if !renamed.is_empty() => {
                let held = held.text().to_string_lossy();
                let spelled = held.replace('\'', "").to_lowercase();
                renamed.iter().any(|name| spelled.contains(name.as_str()))
                    && (renamed.iter().any(String::is_empty)
                        || Self::after_table_renames(model, edits, at, &held)
                            .is_none_or(|after| after.eq_ignore_ascii_case(&now.text().to_string_lossy())))
            }
            _ => false,
        };
        let entered = edits.iter().filter_map(|edit| match edit {
            CellEdit::Set { at, input: CellInput::Formula(now) } => Some((*at, now)),
            CellEdit::SetArray { array, formula } => Some((array.area().first(), formula)),
            _ => None,
        });
        entered.filter(|(at, now)| !follows(*at, now)).map(|(at, _)| at).collect()
    }

    /// The formula `held` of `at` after `edits`, not made in `model` yet, give tables and their columns other names.
    /// `None` when it can't be told.
    fn after_table_renames(model: &calc_doc_model::ModelRoot, edits: &[CellEdit], at: CellKey, held: &str) -> Option<String> {
        use calc_fml::reference::{change_table_columns, rename_table};
        let mut text = held.to_owned();
        for new in edits.iter().filter_map(|edit| if let CellEdit::Tables(tables) = edit { Some(tables) } else { None }).flatten() {
            let Some(old) = model.definitions().tables().iter().find(|old| old.part == new.part && old.area == new.area) else {
                continue;
            };
            let now = |column: &str| {
                let place = old.columns.iter().position(|name| calc_value::workbook_names_equal(name, column))?;
                let name = new.columns.get(place).filter(|name| **name != old.columns[place])?;
                Some(Some(name.clone()))
            };
            if let Some(next) = change_table_columns(&text, &old.display_name, old.area.contains(at), &now).ok()? {
                text = next;
            }
            if old.display_name != new.display_name && let Some(next) = rename_table(&text, &old.display_name, &new.display_name).ok()? {
                text = next;
            }
        }
        Some(text)
    }

    /// What `edits`, not made in `model` yet, give another name, as formulas may spell it, in lower case and without
    /// apostrophes: a table or a table's column, and the empty text, which every formula has, for a defined name.
    /// The formulas they write then only follow. Empty when they rename nothing.
    fn renamed(model: &calc_doc_model::ModelRoot, edits: &[CellEdit]) -> Vec<String> {
        let held = model.definitions().tables();
        let spelled = |name: &str| name.replace('\'', "").to_lowercase();
        let mut renamed = Vec::new();
        for edit in edits {
            match edit {
                CellEdit::RestoreNames(_) => renamed.push(String::new()),
                // A name defined for formulas that have it already: those only keep their text.
                CellEdit::SetName { .. } => {
                    let settled = edits.iter().any(|edit| {
                        matches!(edit, CellEdit::Set { input: CellInput::Formula(formula), .. } if formula.has_settled_names())
                    });
                    renamed.extend(settled.then(String::new));
                }
                CellEdit::Tables(tables) => {
                    for (new, old) in tables.iter().filter_map(|new| {
                        Some((new, held.iter().find(|old| old.part == new.part && old.area == new.area)?))
                    }) {
                        if old.display_name != new.display_name {
                            renamed.push(spelled(&old.display_name));
                        }
                        if old.columns != new.columns {
                            renamed.extend(old.columns.iter().filter(|name| !new.columns.contains(name)).map(|name| spelled(name)));
                        }
                    }
                }
                _ => {}
            }
        }
        renamed
    }

    /// The anchors of the spills that still show over a merged area or a cell with content of its own, which an edit
    /// put there.
    fn spills_over_content(&self) -> Vec<CellKey> {
        let engine = &self.host.engine;
        let mut anchors = BTreeSet::new();
        for spill in engine.standing_spills().chain(engine.crowded_spills()).filter(|spill| !spill.is_fixed()) {
            let mut held = self.host.model.cells(spill.area()).into_iter().flatten();
            let merges = self.host.model.definitions().merges(spill.area().sheet()).unwrap_or_default();
            if held.any(|(at, _)| at != spill.anchor()) || merges.iter().any(|area| area.intersection(spill.area()).is_some()) {
                anchors.insert(spill.anchor());
            }
        }
        anchors.into_iter().collect()
    }

    /// The cells of the formulas that rows inserted in a table get from its columns, which `edits` do not name; none
    /// but under manual calculation, where they are to show a value too (dc-v3ikr.52).
    fn filled_by_new_rows(&self, edits: &[CellEdit]) -> Vec<CellKey> {
        if self.host.calc_mode() != CalcMode::Manual {
            return Vec::new();
        }
        let axes = edits.iter().filter_map(|edit| match edit {
            CellEdit::Axis(edit) => Some(*edit),
            _ => None,
        });
        let axes: Vec<_> = axes.collect();
        let filled = self.host.model.calculated_cells_of_new_rows(&axes, &calc_engine::ReferenceRewriter);
        filled.into_iter().map(|(at, _)| at).collect()
    }

    /// The result cells of the data tables `edits` make; none under automatic calculation, which has them.
    fn data_table_results(&self, edits: &[CellEdit]) -> Vec<CellKey> {
        // A copy of a worksheet is no new table.
        if self.host.calc_mode() == CalcMode::Automatic || edits.iter().any(|edit| matches!(edit, CellEdit::Sheet(_))) {
            return Vec::new();
        }
        let made = edits.iter().filter_map(|edit| match edit {
            CellEdit::SetDataTable(table) => Some(table.cells()),
            _ => None,
        });
        made.flatten().collect()
    }

    /// The result cells of the data tables that undo or redo brought back while tables wait for Calculate.
    fn data_tables_without_values(&self) -> Vec<CellKey> {
        if self.host.calc_mode() != CalcMode::AutomaticExceptTables {
            return Vec::new();
        }
        let tables = self.host.model.definitions().data_tables().iter();
        tables.flat_map(calc_doc_model::DataTable::cells).filter(|at| self.host.engine.result(*at).is_none()).collect()
    }

    /// A new data table that is not calculated at once shows 0 in its results until Calculate (Excel 16.0.20625,
    /// dc-v3ikr.48).
    fn show_zeros(&mut self, cells: Vec<CellKey>, receipt: &mut IntentReceipt) {
        if cells.is_empty() {
            return;
        }
        let manual = self.host.calc_mode() == CalcMode::Manual;
        for at in cells.into_iter().filter(|at| manual || self.host.engine.result(*at).is_none()).collect::<Vec<_>>() {
            self.host.engine.hold_value(at, calc_doc_model::value::CalcValue::number(0.0));
        }
        // What reads the table waited for its values. The tables themselves go on waiting.
        if !manual && self.host.work.is_none() {
            self.host.engine.mark_valueless_pending();
            self.recalculate(receipt);
        }
        receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision: self.host.revision() }, false);
    }

    /// Shows each result in its cell as a value held from before, and tells the subscribers (dc-v3ikr.12).
    fn hold_shown(
        &mut self,
        held: Vec<(CellKey, calc_engine::FormulaResult)>,
        spills: Vec<calc_engine::Spill>,
        receipt: &mut IntentReceipt,
    ) {
        if held.is_empty() {
            return;
        }
        // What a cell holds stands for the entered formula's value.
        let kept: BTreeSet<CellKey> = held.iter().map(|(at, _)| *at).collect();
        self.unshown.retain(|at| !kept.contains(at));
        for (at, result) in held {
            self.replacing.remove(&at);
            self.host.engine.hold_result(at, result);
        }
        for spill in spills {
            self.host.engine.hold_spill(spill);
        }
        receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision: self.host.revision() }, false);
    }

    fn edit_coordinates(
        &mut self,
        edits: Vec<CellEdit>,
        coordinates: Option<calc_fml::reference::StructuralEdit>,
        after_selection: Option<Selection>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        self.edit_with_history(edits, coordinates, after_selection.map(Shown::from), None, receipt)
    }

    /// Prepare subsequent units over the retained intermediate revision without publishing.
    pub fn for_staged_edits(&self, model: Arc<calc_doc_model::ModelRoot>) -> Self {
        let mut staging = Self::new(self.host.isolated_at(model));
        staging.set_selection(self.selection());
        staging.sheet_keys.extend(self.sheet_keys.iter().copied());
        staging
    }

    /// Commit all units in one authored transaction and record each unit for Undo.
    pub fn dispatch_skin_group(
        &mut self,
        units: Vec<SkinEditUnit>,
        trail: Vec<calc_doc_model::ViewTrailEvent>,
    ) -> IntentReceipt {
        let edits = units
            .iter()
            .flat_map(|unit| unit.edits.iter().cloned())
            .collect();
        self.dispatch_with_history(
            CommandIngress::UserInterface,
            SkinIntent::Edit { edits },
            Some(SkinHistory::Group { units, trail }),
        )
    }

    fn edit_skin_group(
        &mut self,
        units: Vec<SkinEditUnit>,
        trail: Vec<calc_doc_model::ViewTrailEvent>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        for unit in &units {
            self.mark_unread(&unit.edits);
        }
        let mut model = self.host.model.clone();
        let mut all = Vec::new();
        let mut steps = Vec::new();
        let mut moves = Vec::new();
        let mut selection = None;
        // A unit that renames a table's column writes the formulas that follow it; those of the others are entered.
        let mut entered = Vec::new();
        // Each unit's Undo restores the selection the unit before it left, not the group's first.
        let mut running = self.shown();
        for unit in units {
            let mut edits = Self::authored_edits_in(&model, &self.host.functions, unit.edits);
            crate::command::as_displayed(&self.host, &all, &mut edits);
            let inverse = inverse(&model, &Way::of(&self.host), &edits)
                .map_err(IntentError::Irreversible)?;
            let model_before = model.clone();
            entered.extend(self.formulas_entered_in(&model, &edits));
            // A new sheet that begins the group is staged as the commit adds it, so the units after it fill it.
            let mut rest = edits.as_slice();
            if let [insert @ CellEdit::Sheet(
                calc_doc_model::SheetEdit::Insert { .. } | calc_doc_model::SheetEdit::InsertChartSheet { .. },
            ), after @ ..] = rest
                && all.is_empty()
            {
                model = crate::command::with_inserted_sheet(&self.host, insert).map_err(IntentError::Command)?.0.model.clone();
                rest = after;
            }
            if !rest.is_empty() {
                let batch = calc_doc_model::OpBatch {
                    base: model.revision(),
                    operations: rest.iter().map(CellEdit::to_operation).collect(),
                };
                model = calc_doc::prepare_edit(&model, &batch)
                    .map_err(|error| IntentError::Command(crate::CommandError::Document(error)))?
                    .into_model();
            }
            all.extend(edits.iter().cloned());
            // A formula of a unit before it was never calculated: what the cell shows is an older one's value.
            let written: Vec<GridArea> = steps.iter().flat_map(Step::written).collect();
            let taken = crate::history::shown_where(&self.host.engine, &model_before, &edits, &[]).outside(&written);
            steps.push(Step {
                skin: Some(unit.history),
                forward: edits,
                coordinates: unit.coordinates.clone().into_iter().collect(),
                imported: None,
                inverse: Ok(inverse),
                before: running.clone(),
                after: unit.selection.clone().map_or_else(|| running.clone(), Shown::from),
                lost: taken.cells().collect(),
                taken,
                rounded: false,
                links: Vec::new(),
            });
            moves.extend(unit.coordinates);
            if let Some(chosen) = unit.selection {
                running = chosen.clone().into();
                selection = Some(chosen);
            }
        }
        if let Some(part) = Self::trail_part(model.view_part(), trail) {
            all.push(CellEdit::View(part));
        }
        if all.is_empty() {
            return Ok(());
        }
        let blocked = self.spills_entered_into(&all);
        self.commit_moves(&all, &moves, None, receipt)?;
        if self.host.calc_mode() == CalcMode::Manual {
            self.unshown.extend(entered);
            self.replacing.extend(blocked);
        }
        if let Some(selection) = selection {
            self.select_quietly(selection, receipt);
        }
        self.sheet_keys
            .extend(self.host.model.sheets().iter().map(|sheet| sheet.key()));
        for mut step in steps {
            if let Some(entry) = &mut step.skin {
                entry.at = self.host.skin_stamp();
            }
            self.history.record(step);
        }
        self.after_commit(receipt, None);
        Ok(())
    }

    fn trail_part(
        part: &calc_doc_model::ViewPart,
        events: Vec<calc_doc_model::ViewTrailEvent>,
    ) -> Option<Arc<calc_doc_model::ViewPart>> {
        let mut trail = part.trail().cloned().unwrap_or_default();
        if events.is_empty() || part.is_opaque() || !trail.enabled {
            return None;
        }
        trail.record(events);
        Some(Arc::new(part.clone().with_trail(Some(trail))))
    }

    /// Append audit metadata without adding an Undo step.
    pub fn record_trail(
        &mut self,
        events: Vec<calc_doc_model::ViewTrailEvent>,
    ) -> Result<(), IntentError> {
        if let Some(part) = Self::trail_part(self.host.model.view_part(), events) {
            let base = self.host.revision();
            dispatch_slice(&mut self.host, base, &[CellEdit::View(part)])
                .map_err(IntentError::Command)?;
        }
        Ok(())
    }

    // A reverse drag can start in a cell the merge covers. Record the
    // surviving anchor in the same history step so Redo selects it too.
    /// What the window shows when the active sheet is deleted or hidden: the next visible
    /// sheet, as Excel's. None when another sheet is active.
    fn shown_leaving(&self, sheet: SheetId) -> Option<Shown> {
        if self.selected_sheet() != Some(sheet) {
            return None;
        }
        self.adjacent_visible_sheet(sheet).map(|tab| self.shown_on(tab.id()))
    }

    /// What the window shows when `sheet` becomes active: its chart, or the cells it last had selected.
    fn shown_on(&self, sheet: SheetId) -> Shown {
        if self.host.model.sheet_by_id(sheet).is_some_and(|tab| tab.kind() == calc_doc_model::SheetKind::Chart) {
            return Shown { chart: Some(sheet), ..Shown::default() };
        }
        self.selection_on(sheet).into()
    }

    /// What the window shows now, for the history step that has to bring it back.
    fn shown(&self) -> Shown {
        let chart = self.active_chart().filter(|chart| self.host.model.sheet_by_id(*chart).is_some());
        Shown { selection: self.selection(), chart }
    }

    fn selection_after_merge(&self, edits: &[CellEdit]) -> Option<Selection> {
        let (sheet, merges) = edits.iter().rev().find_map(|edit| match edit {
            CellEdit::Merges { sheet, areas } => Some((*sheet, areas)),
            _ => None,
        })?;
        let mut selection = self.selection();
        let active = selection.active.filter(|at| at.sheet() == sheet)?;
        selection.active = Some(merges.iter().find(|area| area.contains(active))?.first());
        for area in &mut selection.areas {
            *area = calc_session_types::grid::expand_for_merges(*area, merges.iter().copied());
        }
        Some(selection)
    }

    fn edit_with_history(
        &mut self,
        edits: Vec<CellEdit>,
        coordinates: Option<calc_fml::reference::StructuralEdit>,
        after_shown: Option<Shown>,
        skin: Option<calc_session_types::HistoryEntry>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        let mut edits = edits;
        self.map_view_part(&mut edits, coordinates.as_ref());
        let done = self.record_edit(edits, coordinates.into_iter().collect(), after_shown, skin, receipt);
        if done.is_err() {
            // Refused before its commit: the next one must not take its values.
            self.brought = Default::default();
        }
        done
    }

    /// Commit `edits`, which already carry the view part through each of `coordinates`, as one history step.
    fn record_edit(
        &mut self,
        mut edits: Vec<CellEdit>,
        coordinates: Vec<calc_fml::reference::StructuralEdit>,
        after_shown: Option<Shown>,
        skin: Option<calc_session_types::HistoryEntry>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        self.mark_unread(&edits);
        let before = self.shown();
        edits.extend(crate::pivot::returning(&self.host, &edits));
        crate::pivot_slicers::follow(&self.host, &mut edits);
        // How many of the edits Excel calculates before it makes the others.
        let mut calculated_first = None;
        if let Some((kept, parts)) = crate::tables::keep_empty_rows(&self.host, &edits) {
            let waits = matches!(edits[..], [CellEdit::Axis(edit)] if crate::tables::emptied_row_waits(&self.host, &parts, edit));
            edits = kept;
            calculated_first = waits.then(|| edits.iter().take_while(|edit| matches!(edit, CellEdit::Axis(_))).count());
            let after = crate::command::preview_slice(&mut self.host, &edits).map_err(IntentError::Command)?;
            let mut tables = after.definitions().tables().to_vec();
            for table in tables.iter_mut().filter(|table| parts.contains(&table.part)) {
                table.insert_row = true;
            }
            edits.push(CellEdit::Tables(tables));
        }
        let filters = crate::filter::without_deleted_columns(&self.host, &edits).map_err(IntentError::Workbook)?;
        if !filters.is_empty() {
            // The other rows come back in the same step.
            let after = crate::command::preview_slice(&mut self.host, &edits).map_err(IntentError::Command)?;
            let mut tables = after.definitions().tables().to_vec();
            for (sheet, part, rows) in filters {
                match part {
                    Some(part) => {
                        if let Some(filter) = tables.iter_mut().find(|table| table.part == part).and_then(|table| table.filter.as_mut()) {
                            filter.filtered_rows = rows;
                        }
                    }
                    None => {
                        if let Some(filter) = after.definitions().auto_filter(sheet) {
                            let filter = calc_doc_model::AutoFilter { filtered_rows: rows, ..filter.clone() };
                            edits.push(CellEdit::AutoFilter { sheet, filter: Some(filter) });
                        }
                    }
                }
            }
            if tables != after.definitions().tables() {
                edits.push(CellEdit::Tables(tables));
            }
        }
        crate::table_formats::follow_formats(&self.host, &mut edits).map_err(IntentError::Workbook)?;
        let moved = coordinates.iter().rev().find_map(|change| match change {
            calc_fml::reference::StructuralEdit::MoveCells { area, to, .. } => Some((*area, *to)),
            _ => None,
        });
        crate::tables::follow_moved(&self.host, &mut edits, moved).map_err(IntentError::Workbook)?;
        if let Some((from, to)) = moved {
            crate::table_formats::left_cells(&self.host, from, to, &mut edits).map_err(IntentError::Workbook)?;
        }
        if coordinates.is_empty() && crate::chart_points::may_move(&self.host, &edits) {
            let after = crate::command::preview_slice(&mut self.host, &edits).map_err(IntentError::Command)?;
            edits.extend(crate::chart_points::follow_visibility(&self.host, &after));
        }
        let rows = if coordinates.is_empty() { crate::row_growth::touched(&self.host, &edits) } else { Default::default() };
        if !rows.is_empty() {
            let after = crate::command::preview_slice(&mut self.host, &edits).map_err(IntentError::Command)?;
            edits.extend(crate::row_growth::follow_letters(&self.host, &after, &rows));
        }
        crate::command::as_displayed(&self.host, &[], &mut edits);
        let mut inverse = inverse(&self.host.model, &Way::of(&self.host), &edits);
        if let Ok(inverse) = &mut inverse {
            inverse.keep_deleted(&self.host.engine, &edits);
        }
        let mut over_a_result = Vec::new();
        if coordinates.is_empty() {
            over_a_result.extend(edits.iter().filter_map(|edit| match edit {
                CellEdit::SetArray { array, .. } => self.host.engine.result(array.anchor()).map(|_| array.anchor()),
                _ => None,
            }));
        }
        let taken = crate::history::shown_where(&self.host.engine, &self.host.model, &edits, &[]);
        let renames = !Self::renamed(&self.host.model, &edits).is_empty();
        // Beside a new name: the formulas that did not follow it.
        let anew = if renames { self.formulas_entered(&edits) } else { Vec::new() };
        let laid_out = if coordinates.is_empty() { crate::pivot::laid_out(&self.host, &edits) } else { Vec::new() };
        let earlier = (!laid_out.is_empty()).then(|| self.before_paste());
        let waits = if let Some(calculated) = calculated_first
            .filter(|_| self.host.calc_mode() != CalcMode::Manual && self.host.work.is_none())
        {
            self.commit_in_two(&edits, calculated, &coordinates, receipt)?
        } else {
            self.commit_moves(&edits, &coordinates, None, receipt)?;
            false
        };
        if self.host.calc_mode() == CalcMode::Manual {
            // Without a move or a new name, a formula in a cell that had one is another formula. What is renamed, a name,
            // a table or its column, calculates nothing (Excel 16.0.20625, dc-v3ikr.57).
            let moved = (renames || !coordinates.is_empty())
                && self.host.engine.hold_moved(&taken, &|at| {
                    if anew.contains(&at) {
                        return None;
                    }
                    coordinates.iter().try_fold(at, |at, change| {
                        // What stood where a cut arrives is gone, its spill too.
                        change.cell(at).filter(|_| !change.overwrites(at))
                    })
                });
            if moved {
                receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision: self.host.revision() }, false);
            }
            if !renames {
                self.unshown.extend(self.formulas_entered(&edits));
                self.replacing.extend(over_a_result);
            }
            self.unshown.extend(anew);
        } else if !coordinates.is_empty() && self.host.model.definitions().iteration().enabled() {
            // A circle whose cells moved iterates on from the values it had (Excel 16.0.20729, engine cases
            // creator-relocate-cycle and creator-shift-cycle).
            self.host.engine.hold_moved(&taken, &|at| {
                coordinates.iter().try_fold(at, |at, change| change.cell(at).filter(|_| !change.overwrites(at)))
            });
        }
        // Keep the inverse with this entry's Change even when recalculation defers delivery.
        let undo_entry = self
            .active_command
            .get()
            .filter(|command| command.cell_entry)
            .filter(|_| self.can_observe_change())
            .and_then(|_| crate::events::EntryUndo::for_entry(&self.host, &edits, &inverse));
        if let Some(CellEdit::Sheet(
            calc_doc_model::SheetEdit::Insert { key, .. } | calc_doc_model::SheetEdit::InsertChartSheet { key, .. },
        )) = edits.first()
        {
            self.sheet_keys.insert(*key);
        }
        if let Some(shown) = after_shown {
            self.show_quietly(shown, receipt);
        }
        let skin = skin.map(|mut entry| {
            entry.at = self.host.skin_stamp();
            if let Err(reason) = &inverse {
                entry.reversibility = calc_session_types::Reversibility::Irreversible {
                    reason: reason.to_string(),
                };
            }
            entry
        });
        self.history.record(Step {
            skin,
            forward: edits,
            imported: None,
            coordinates,
            inverse,
            before,
            after: self.shown(),
            lost: taken.cells().collect(),
            taken,
            rounded: false,
            links: Vec::new(),
        });
        if let Some(before) = earlier {
            let step = self.history.step();
            match &mut self.pivot_fit {
                Some(fit) if fit.step == step => fit.parts.extend(laid_out),
                fit => *fit = Some(PivotFit { step, parts: laid_out, listed: Vec::new(), before }),
            }
        }
        self.host.waits_at = waits.then(|| (self.host.revision(), self.host.engine.pending().count()));
        self.after_commit(receipt, undo_entry);
        Ok(())
    }

    /// Commits the first `calculated` of `edits`, calculates, and commits the others. Where the calculation ended,
    /// what reads those waits for the next one: returns whether it does. So Excel deletes all data rows of a table: all
    /// but one go, and what reads the table still shows that one after it is emptied (Excel 16.0.20729, engine case
    /// list-rows-all-deleted).
    fn commit_in_two(
        &mut self,
        edits: &[CellEdit],
        calculated: usize,
        coordinates: &[calc_fml::reference::StructuralEdit],
        receipt: &mut IntentReceipt,
    ) -> Result<bool, IntentError> {
        let (first, rest) = edits.split_at(calculated);
        if first.is_empty() {
            self.commit_moves(rest, coordinates, None, receipt)?;
            return Ok(true);
        }
        self.commit_moves(first, coordinates, None, receipt)?;
        self.recalculate(receipt);
        while receipt.ingress == CommandIngress::Automation
            && self.has_pending_calculation()
            && !matches!(receipt.recalc, Some(HostProgress::Waiting { .. }))
        {
            self.recalculate(receipt);
        }
        let ended = !self.has_unfinished_calculation();
        let before = receipt.committed.take();
        self.commit_moves(rest, &[], None, receipt)?;
        receipt.committed = match (before, receipt.committed.take()) {
            (Some(before), Some(after)) => Some(after.after(before)),
            (before, after) => after.or(before),
        };
        Ok(ended)
    }

    fn map_view_part(
        &self,
        edits: &mut Vec<CellEdit>,
        coordinates: Option<&calc_fml::reference::StructuralEdit>,
    ) {
        if let Some(change) = coordinates
            && let Some(view_part) = carried_view_part(self.host.model().view_part(), self.host.model().sheets(), change)
        {
            edits.push(CellEdit::View(Arc::new(view_part)));
        }
    }

    fn commit_coordinates(
        &mut self,
        edits: &[CellEdit],
        coordinates: Option<&calc_fml::reference::StructuralEdit>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        self.commit_moves(edits, coordinates.map_or(&[], std::slice::from_ref), None, receipt)
    }

    /// Commit `edits`, then move references and the calculation scope through each of
    /// `coordinates` in order.
    fn commit_moves(
        &mut self,
        edits: &[CellEdit],
        coordinates: &[calc_fml::reference::StructuralEdit],
        shown: Option<&calc_engine::DeletedResults>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        let scope = crate::command::active_scope(&self.host)
            .map(|scope| coordinates.iter().fold(scope, |scope, edit| scope.transformed(edit)))
            .filter(|_| !coordinates.is_empty());
        let refresh_all = edits.iter().any(|edit| {
            matches!(
                edit,
                CellEdit::Tables(_) | CellEdit::Styles(_) | CellEdit::SetFormat { .. }
            )
        });
        self.history.keep_shown(&self.host.engine, edits, self.host.calc_mode() == CalcMode::Manual);
        let filled = self.filled_by_new_rows(edits);
        let base = self.host.revision();
        self.host.replaying = shown.is_some();
        let mut moving: Vec<SheetId> = edits.iter().filter_map(CellEdit::moves_objects_of).collect();
        moving.dedup();
        let committed = self.moving_controls(&moving, |session| dispatch_slice(&mut session.host, base, edits));
        self.host.replaying = false;
        let (brought, spills) = std::mem::take(&mut self.brought);
        let committed = committed.map_err(IntentError::Command)?;
        for (at, result) in brought {
            self.host.engine.hold_result(at, result);
        }
        for spill in spills {
            self.host.engine.hold_spill(spill);
        }
        self.unshown.extend(filled);
        self.moved |= !coordinates.is_empty() || edits.iter().any(|edit| matches!(edit, CellEdit::Axis(_)));
        // Under Automatic calculation the calculation that follows fills them.
        if let Some(shown) = shown.filter(|_| self.formulas_bring_values()) {
            self.host.engine.hold_deleted(shown);
        }
        for edit in coordinates {
            self.host.references.apply(edit);
        }
        self.host.moves.extend_from_slice(coordinates);
        if let Some(scope) = scope {
            self.host.transformed_calculation_scope = Some(scope);
        }
        let revision = committed.revision();
        receipt.committed = Some(committed);
        if revision != base {
            receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision }, refresh_all);
        }
        Ok(())
    }

    /// Whether a copied, filled or sorted formula brings the value it shows along: under Manual calculation it shows that
    /// until it is calculated, and a formula on a circle goes on from it (Excel 16.0.20729, engine cases ms-sortkeys-copy,
    /// -move and others). One that Undo or Redo brings back does too.
    fn formulas_bring_values(&self) -> bool {
        self.host.calc_mode() == CalcMode::Manual || self.host.model.definitions().iteration().enabled()
    }

    /// Keeps what these cells show for the calculation that follows the commit at once. Under Manual calculation there is
    /// none, and [`Self::hold_shown`] shows them afterwards.
    fn bring(&mut self, held: &mut Vec<(CellKey, calc_engine::FormulaResult)>, spills: &mut Vec<calc_engine::Spill>) {
        if self.host.calc_mode() != CalcMode::Manual {
            self.brought = (std::mem::take(held), std::mem::take(spills));
        }
    }

    /// Commits `edits` that are no step of the person's. Whether they were committed.
    pub(crate) fn commit_unrecorded(&mut self, edits: &[CellEdit]) -> bool {
        let mut receipt = IntentReceipt {
            ingress: CommandIngress::Automation,
            seq: self.next_seq,
            parent: self.active_command.get().map(|command| command.seq),
            error: None,
            committed: None,
            recalc: None,
            revision: self.host.revision(),
            deltas: 0,
        };
        self.commit_moves(edits, &[], None, &mut receipt).is_ok()
    }

    fn after_commit(
        &mut self,
        receipt: &mut IntentReceipt,
        undo_entry: Option<crate::events::EntryUndo>,
    ) {
        if receipt
            .committed
            .as_ref()
            .is_some_and(|commit| commit.base() == commit.revision())
        {
            return;
        }
        if self.in_break_mode {
            // VBA is stopped in the debugger: the calculation the commit made pending waits for
            // the next advance, and no Change is raised for this edit (dba1 D3 b, D4).
            return;
        }
        if receipt.ingress == CommandIngress::UserInterface
            && let Some(committed) = &receipt.committed
        {
            if self.host.calc_mode() == CalcMode::Manual {
                // Excel's Manual Change sees the values as they were (ww13 E4).
                self.notify_workbook_change(committed, receipt.ingress, undo_entry);
            } else {
                self.defer_workbook_change(committed, undo_entry);
            }
        }
        if self.host.calc_mode() != CalcMode::Manual && !self.host.calculation_waits() {
            let budget = self.recalc_budget;
            if receipt.ingress == CommandIngress::Automation {
                self.recalc_budget = WorkBudget::UNLIMITED;
            }
            self.recalculate(receipt);
            if receipt.ingress == CommandIngress::Automation {
                // An ordinary COM setter returns after synchronous calculation.
                // Reuse the owner steps, including every prefix publication;
                // restore the caller budget without starting a second command.
                while self.has_pending_calculation()
                    && !matches!(receipt.recalc, Some(HostProgress::Waiting { .. }))
                {
                    self.recalculate(receipt);
                }
            }
            self.recalc_budget = budget;
        }
        if receipt.ingress == CommandIngress::UserInterface && !self.has_unfinished_calculation() {
            // An entry that started no calculation, or whose calculation ended in this step.
            self.raise_pending_changes();
        }
        if receipt.ingress == CommandIngress::Automation
            && let Some(committed) = &receipt.committed
        {
            if self.has_unfinished_calculation()
                || matches!(
                    receipt.recalc,
                    Some(
                        HostProgress::Waiting { .. }
                            | HostProgress::Failed(_)
                            | HostProgress::Cancelled
                    )
                )
            {
                self.refuse_automation_change(committed);
            } else {
                self.notify_workbook_change(committed, receipt.ingress, None);
            }
        }
    }

    fn restore_template_source(
        &mut self,
        source: calc_doc::LoadedWorkbook,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        let committed =
            crate::command::restore_package_source(&mut self.host, source.model(), &source)
                .map_err(IntentError::Command)?;
        self.host.loaded = source;
        self.host.vba_project = None;
        self.host.active_x = Default::default();
        self.host.axis_edits.clear();
        let revision = committed.revision();
        receipt.committed = Some(committed);
        receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision }, true);
        Ok(())
    }
    fn insert_template(
        &mut self,
        bytes: Arc<[u8]>,
        name: Option<String>,
        revision: u64,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        let source =
            crate::templates::prepare(&mut self.host, &self.sheet_keys, bytes, name, revision)
                .map_err(IntentError::Workbook)?;
        let inverse = Ok(Inverse::Restore {
            model: self.host.model.clone(),
            way: Way::of(&self.host),
            source: Some(self.host.loaded.clone()),
            deleted: Default::default(),
        });
        self.restore_template_source(source.clone(), receipt)?;
        for sheet in self.host.model.sheets() {
            self.sheet_keys.insert(sheet.key());
            self.host.sheet_identities.insert(sheet.key(), sheet.id());
        }
        self.history.record(Step {
            skin: None,
            forward: Vec::new(),
            coordinates: Vec::new(),
            imported: Some(source),
            inverse,
            before: self.shown(),
            after: self.shown(),
            taken: Default::default(),
            lost: Vec::new(),
            rounded: false,
            links: Vec::new(),
        });
        self.after_commit(receipt, None);
        Ok(())
    }

    fn retain_trail_on_restore(
        &self,
        part: &Arc<calc_doc_model::ViewPart>,
    ) -> Option<Arc<calc_doc_model::ViewPart>> {
        let current = self.host.model.view_part();
        if current.trail().is_none() || part.is_opaque() {
            return None;
        }
        Some(Arc::new(
            part.as_ref().clone().retaining_trail_events(current),
        ))
    }

    fn retain_trail_in_edits(&self, edits: &mut [CellEdit]) {
        for edit in edits {
            if let CellEdit::View(part) = edit
                && let Some(retained) = self.retain_trail_on_restore(part)
            {
                *part = retained;
            }
        }
    }

    fn undo(
        &mut self,
        checkpoint: Option<calc_session_types::EntryId>,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        if self.history.macro_running() {
            return Err(IntentError::Workbook(
                "Workbook history is unavailable during a macro run.".into(),
            ));
        }
        if let Some(id) = checkpoint
            && !self
                .history
                .skin_entry_for_restore(false)
                .is_some_and(|entry| {
                    entry.id == id && matches!(entry.origin, calc_session_types::Origin::Macro { .. })
                })
        {
            return Err(IntentError::Workbook(
                "The macro checkpoint is no longer the last workbook change.".into(),
            ));
        }
        if self.links_behind() {
            self.follow_links();
        }
        let mut step = self.history.pop_undo().ok_or(IntentError::NothingToUndo)?;
        self.pivot_fit = None;
        let lost: Vec<CellKey> = step.lost.iter().filter_map(|at| step.there(*at)).collect();
        let taken = crate::history::shown_where(&self.host.engine, &self.host.model, &step.forward, &lost);
        let inverse = match &step.inverse {
            Ok(inverse) => inverse.clone(),
            Err(irreversible) => {
                let irreversible = *irreversible;
                self.history.restore_undo(step);
                return Err(IntentError::Irreversible(irreversible));
            }
        };
        let undone = match inverse {
            Inverse::Edits(mut edits) => {
                self.retain_trail_in_edits(&mut edits);
                let coordinates = step.coordinates.iter().rev()
                    .map(crate::history::inverse_coordinates)
                    .collect::<Vec<_>>();
                self.host.numbers_as_they_were = !step.rounded;
                let undone = self.commit_moves(&edits, &coordinates, Some(&step.taken), receipt);
                self.host.numbers_as_they_were = false;
                undone
            }
            Inverse::Restore {
                model,
                way,
                source,
                deleted,
            } => self
                .keeping_rounded(&step, model, &way)
                .and_then(|model| self.restore_history_model(model, way, source, [&deleted, &step.taken], receipt)),
            Inverse::MacroCheckpoint(saved) => {
                if checkpoint.is_none() {
                    let label = step
                        .skin
                        .as_ref()
                        .expect("a macro has a history entry")
                        .label
                        .clone();
                    self.history.restore_undo(step);
                    return Err(IntentError::MacroCheckpointRequired(label));
                }
                self.keeping_rounded(&step, saved.model, &saved.way)
                    .and_then(|model| {
                        self.restore_history_model(model, saved.way, None, [&saved.deleted, &step.taken], receipt)
                    })
                    .map(|()| {
                        self.host.set_calc_mode(saved.calc_mode);
                        self.set_workbook_events_enabled(saved.enable_events);
                        self.set_screen_updating(saved.screen_updating);
                    })
            }
        };
        if let Err(error) = undone {
            self.history.restore_undo(step);
            return Err(error);
        }
        if checkpoint.is_none() {
            self.show_replayed(&step);
        }
        step.taken = taken;
        let shown = step.before.clone();
        if checkpoint.is_none() {
            self.history.undone(step);
            let steps = self.history.undo_depth();
            self.owed.retain(|_, made| *made < steps);
        }
        self.show_again(shown, receipt);
        self.after_commit(receipt, None);
        self.show_zeros(self.data_tables_without_values(), receipt);
        Ok(())
    }

    fn restore_history_model(
        &mut self,
        model: Arc<calc_doc_model::ModelRoot>,
        way: Way,
        source: Option<calc_doc::LoadedWorkbook>,
        shown: [&calc_engine::DeletedResults; 2],
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        let refreshed = source.is_some();
        let model = self
            .retain_trail_on_restore(model.view_part())
            .map_or(model.clone(), |part| model.with_view_part(part));
        let committed = if let Some(source) = &source {
            crate::command::restore_package_source(&mut self.host, &model, source)
        } else {
            let same = self.host.axis_edits.iter().zip(&way.axis_edits).take_while(|(now, then)| now == then).count();
            let apart = self.host.axis_edits[same..].iter().chain(&way.axis_edits[same..]);
            let mut sheets: BTreeSet<SheetId> = apart.map(|edit| edit.sheet()).collect();
            if self.host.model().definitions().axis_layouts() != model.definitions().axis_layouts() {
                sheets.extend(model.sheets().iter().map(|entry| entry.id()));
            }
            let sheets: Vec<SheetId> = sheets.into_iter().collect();
            self.moving_controls(&sheets, |session| crate::command::restore(&mut session.host, &model, way.clone(), shown[0]))
        }
        .map_err(IntentError::Command)?;
        if self.formulas_bring_values() {
            self.host.engine.hold_deleted(shown[1]);
        }
        if let Some(source) = source {
            self.host.loaded = source;
            self.host.vba_project = None;
            self.host.active_x = Default::default();
            self.host.axis_edits = way.axis_edits;
            self.host.moves = way.moves;
        }
        let revision = committed.revision();
        receipt.committed = Some(committed);
        receipt.deltas += self.deliver_changes(DeltaCause::Committed { revision }, refreshed);
        Ok(())
    }

    /// After an undo or a redo of `step` under Manual calculation: has [`Self::show_entered`] calculate the formulas it
    /// brought that never showed a value of their own, and close the spills that what it brought stands in the way of.
    fn show_replayed(&mut self, step: &Step) {
        if self.host.calc_mode() != CalcMode::Manual {
            return;
        }
        let mut held = vec![&step.taken];
        if let Ok(Inverse::Restore { deleted, .. }) = &step.inverse {
            held.push(deleted);
        }
        self.replacing.extend(step.without_value(&self.host.model, &held));
        self.moved = true;
    }

    /// The workbook `earlier` that an undo of `step` brings back, with the constants that displayed precision rounded
    /// for good since then as they are now. `way` led to it.
    fn keeping_rounded(
        &self,
        step: &Step,
        earlier: Arc<calc_doc_model::ModelRoot>,
        way: &Way,
    ) -> Result<Arc<calc_doc_model::ModelRoot>, IntentError> {
        use calc_doc_model::CellInput::Number;
        if !step.rounded {
            return Ok(earlier);
        }
        let moves = crate::command::moves_between(&way.moves, &self.host.moves);
        let written = step.written();
        let mut then = self.host.isolated_at(earlier.clone());
        then.axis_edits = way.axis_edits.clone();
        let mut operations = Vec::new();
        for sheet in earlier.sheets() {
            for (at, input) in earlier.sheet_cells(sheet.id()).into_iter().flatten() {
                let Number(number) = input else { continue };
                let rounded = crate::command::displayed_number(then.number_format(at), *number).ok();
                let now = moves
                    .iter()
                    .try_fold(at, |at, change| change.cell(at))
                    .filter(|at| !written.iter().any(|area| area.contains(*at)))
                    .and_then(|at| self.host.model.cell(at));
                let kept = match now {
                    // A macro's own writes are not known one by one.
                    Some(Number(now)) if !step.forward.is_empty() || rounded == Some(*now) => *now,
                    _ if self.host.precision_as_displayed() => rounded.unwrap_or(*number),
                    _ => *number,
                };
                if kept != *number {
                    operations.push(calc_doc_model::WorkbookOp::SetCell { at, input: Number(kept) });
                }
            }
        }
        if operations.is_empty() {
            return Ok(earlier);
        }
        let batch = calc_doc_model::OpBatch { base: earlier.revision(), operations };
        let kept = calc_doc::prepare_edit(&earlier, &batch)
            .map_err(|error| IntentError::Command(crate::CommandError::Document(error)))?;
        Ok(kept.into_model())
    }

    fn redo(&mut self, receipt: &mut IntentReceipt) -> Result<(), IntentError> {
        if self.history.macro_running() {
            return Err(IntentError::Workbook(
                "Workbook history is unavailable during a macro run.".into(),
            ));
        }
        if self.links_behind() {
            self.follow_links();
        }
        let mut step = self.history.pop_redo().ok_or(IntentError::NothingToRedo)?;
        // The formulas may have been calculated since the step was undone.
        if let Ok(inverse) = &mut step.inverse {
            inverse.keep_deleted(&self.host.engine, &step.forward);
        }
        let taken = crate::history::shown_where(&self.host.engine, &self.host.model, &step.forward, &step.lost);
        let result = if let Some(source) = &step.imported {
            self.restore_template_source(source.clone(), receipt)
        } else if self.host.model.view_part().trail().is_some()
            && step
                .forward
                .iter()
                .any(|edit| matches!(edit, CellEdit::View(_)))
        {
            let mut edits = step.forward.clone();
            self.retain_trail_in_edits(&mut edits);
            self.commit_moves(&edits, &step.coordinates, Some(&step.taken), receipt)
        } else {
            self.commit_moves(&step.forward, &step.coordinates, Some(&step.taken), receipt)
        };
        if let Err(error) = result {
            self.history.restore_redo(step);
            return Err(error);
        }
        self.show_replayed(&step);
        step.taken = taken;
        let shown = step.after.clone();
        self.history.redone(step);
        self.show_again(shown, receipt);
        self.after_commit(receipt, None);
        self.show_zeros(self.data_tables_without_values(), receipt);
        Ok(())
    }

    /// Calculates as after an edit: what waits, the volatile formulas and the circles. Nothing under manual calculation.
    fn calculate_again(&mut self, receipt: &mut IntentReceipt) {
        if self.host.calc_mode() != CalcMode::Manual {
            self.host.published = None;
            self.recalculate(receipt);
        }
    }

    /// Runs one authorized step and delivers any publication it completed.
    fn recalculate(&mut self, receipt: &mut IntentReceipt) {
        let (progress, deltas) = self.advance_observed(self.recalc_budget, &mut Unobserved);
        receipt.deltas += deltas;
        receipt.recalc = Some(progress);
        self.show_owed(receipt);
    }

    /// Calculates the formulas entered while the calculation that has just ended ran, unless it did.
    fn show_owed(&mut self, receipt: &mut IntentReceipt) {
        if self.owed.is_empty() || self.host.work.is_some() {
            return;
        }
        let owed = std::mem::take(&mut self.owed);
        if self.host.calc_mode() != CalcMode::Manual {
            return;
        }
        let engine = &self.host.engine;
        let cells = owed.into_keys().filter_map(|node| Some(engine.node(node)?.anchor()));
        let cells: Vec<_> = cells.filter(|at| engine.calculation_required_at(*at)).collect();
        // A spill entered into still has its old values, which show_formulas takes for its result.
        self.collapse_spills(cells.clone(), receipt);
        self.show_formulas(cells, receipt);
    }

    /// Advances the workbook's calculation by one step under `budget`, reporting reads to
    /// `observer`, and delivers any publication it completed. Returns the progress and the number
    /// of deltas delivered. This is the same step a dispatch or continuation performs.
    pub fn advance(
        &mut self,
        budget: WorkBudget,
        observer: &mut dyn calc_engine::ReadObserver,
    ) -> (HostProgress, usize) {
        self.advance_observed(budget, observer)
    }

    /// The seed RAND, RANDBETWEEN and RANDARRAY draw from (mixed with each recalculation's tick).
    pub fn random_seed(&self) -> u64 {
        self.host.engine.random_seed()
    }

    /// Sets the random seed; a change makes the volatile draws recalculate from the new seed.
    pub fn set_random_seed(&mut self, seed: u64) {
        self.host.engine.set_random_seed(seed);
    }

    pub(crate) fn advance_observed(
        &mut self,
        budget: WorkBudget,
        observer: &mut dyn calc_engine::ReadObserver,
    ) -> (HostProgress, usize) {
        self.host.calculation_interest = self
            .subscriptions
            .values()
            .flat_map(|subscription| self.interest_areas(&subscription.interest))
            .collect();
        if let Some(setting) = &*self.multithreaded.borrow() {
            self.host.set_threads(setting.get().calculation_threads());
        }
        let watch = CALCULATIONS.with_borrow(Clone::clone);
        if let Some(watch) = &watch {
            watch(Some(self));
        }
        let progress = step(&mut self.host, budget, observer);
        if let Some(watch) = &watch {
            watch(None);
        }
        let cause = match &progress {
            HostProgress::Current | HostProgress::Manual | HostProgress::Cancelled => None,
            HostProgress::Calculating { .. } | HostProgress::Waiting { .. } => None,
            HostProgress::Published(delta) => Some(DeltaCause::Recalculated {
                publication: delta
                    .publication()
                    .expect("a published delta names its installed unit"),
                revision: delta.revision(),
                tick: delta.tick(),
            }),
            HostProgress::Failed(_) => Some(DeltaCause::RecalcFailed {
                revision: self.host.revision(),
            }),
        };
        let deltas = cause.map_or(0, |cause| self.deliver_changes(cause, false));
        self.notify_workbook_calculation(&progress);
        (progress, deltas)
    }

    fn select(
        &mut self,
        selection: Selection,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        let sheets = selection
            .active
            .iter()
            .map(|at| at.sheet())
            .chain(selection.areas.iter().map(|area| area.sheet()));
        for sheet in sheets {
            if self.host.model.sheet_by_id(sheet).is_none() {
                return Err(IntentError::UnknownSheet(sheet));
            }
        }
        // The cells that were selected before a chart are, for SelectionChange, still selected (Excel 16.0.20729).
        let moved = self.selection() != selection || self.active_chart().is_some();
        if moved
            || self.view.borrow().borrow().embedded_chart.is_some()
        {
            // A workbook in which nothing was selected yet shows the sheet it was saved with.
            let left = crate::automation::WorkbookAutomation::session_active_sheet(self);
            self.select_quietly(selection, receipt);
            let entered = self.selected_sheet();
            let switched = matches!((left, entered), (Some(old), Some(new)) if old != new);
            if let (Some(old), Some(new)) = (left, entered)
                && old != new
            {
                // Excel: the left sheet's events, then the entered sheet's; sheet level before workbook.
                self.notify_document_event(crate::DocumentEvent::SheetDeactivate { sheet: old });
                self.notify_document_event(crate::DocumentEvent::SheetActivate { sheet: new });
            }
            if moved && !switched {
                let sheet = self.selection()
                    .active
                    .map(|at| at.sheet())
                    .or_else(|| self.selection().areas.first().map(|area| area.sheet()));
                if let Some(sheet) = sheet {
                    let mut target: Vec<_> = self.selection()
                        .areas
                        .iter()
                        .copied()
                        .filter(|area| area.sheet() == sheet)
                        .collect();
                    if target.is_empty()
                        && let Some(at) = self.selection().active
                    {
                        target.push(GridArea::new(at, at).expect("active cell is a valid area"));
                    }
                    self.notify_workbook_selection_changed(sheet, &target);
                }
            }
            self.notify_active_chart(None, false);
        }
        Ok(())
    }

    /// Moves the selection and delivers the selection interests' new cells.
    fn select_quietly(&mut self, selection: Selection, receipt: &mut IntentReceipt) {
        self.show_quietly(selection.into(), receipt);
    }

    /// After Undo or Redo.
    fn show_again(&mut self, shown: Shown, receipt: &mut IntentReceipt) {
        // A change on a hidden sheet, as the Notebook's own, is taken back where it stands: the person stays on the
        // sheet they look at, and the next entry goes there.
        let model = self.host.model.clone();
        let hidden = |sheet: SheetId| model.sheet_by_id(sheet)
            .is_some_and(|entry| entry.visibility() != calc_doc_model::SheetVisibility::Visible);
        let on = |chart: Option<SheetId>, active: Option<CellKey>| chart.or_else(|| active.map(|at| at.sheet()));
        let now = on(self.active_chart(), self.selection().active);
        if on(shown.chart, shown.selection.active).is_some_and(hidden) && now.is_some_and(|sheet| model.sheet_by_id(sheet).is_some() && !hidden(sheet)) {
            return;
        }
        self.show_quietly(shown, receipt);
    }

    fn show_quietly(&mut self, shown: Shown, receipt: &mut IntentReceipt) {
        receipt.deltas += self.set_view_selection(shown.selection, shown.chart);
    }

    pub(crate) fn activate_chart(&mut self, chart: SheetId) {
        if self.active_chart() == Some(chart) {
            return;
        }
        let left = crate::automation::WorkbookAutomation::session_active_sheet(self);
        self.set_view_selection(Selection::default(), Some(chart));
        if let Some(sheet) = left.filter(|sheet| *sheet != chart) {
            self.notify_document_event(crate::DocumentEvent::SheetDeactivate { sheet });
        }
        self.notify_document_event(crate::DocumentEvent::SheetActivate { sheet: chart });
    }

    fn set_view_selection(&mut self, selection: Selection, chart: Option<SheetId>) -> usize {
        if !self.view.borrow().borrow_mut().set(selection, chart) {
            return 0;
        }
        self.notify_workbook_context();
        self.host.user_view = self.selection().active.map(|at| calc_func::UserView {
            active_sheet: at.sheet(),
            selection: at,
            areas: self.selection().areas.as_slice().into(),
            settings: None,
        });
        let following: Vec<SubscriptionId> = self
            .subscriptions
            .iter()
            .filter(|(_, subscription)| subscription.interest == Interest::Selection)
            .map(|(id, _)| *id)
            .collect();
        let count = following.len();
        for id in following {
            self.deliver_reset(id, DeltaCause::InterestMoved);
        }
        count
    }

    fn set_interest(
        &mut self,
        id: SubscriptionId,
        interest: Interest,
        receipt: &mut IntentReceipt,
    ) -> Result<(), IntentError> {
        self.check_interest(&interest)?;
        let subscription = self
            .subscriptions
            .get_mut(&id)
            .ok_or(IntentError::UnknownSubscription(id))?;
        subscription.interest = interest;
        self.deliver_reset(id, DeltaCause::InterestMoved);
        receipt.deltas += 1;
        Ok(())
    }

    /// The areas an interest covers now.
    pub fn interest_areas(&self, interest: &Interest) -> Vec<GridArea> {
        let mut areas = match interest {
            Interest::Area(area) => vec![*area],
            Interest::Areas(areas) => areas.clone(),
            Interest::Sheet(sheet) => vec![GridArea::full_sheet(*sheet)],
            Interest::Selection => self.selection()
                .active
                .iter()
                .map(|at| GridArea::cell(*at))
                .chain(self.selection().areas.iter().copied())
                .collect(),
        };
        // Seeing any part of a merge also observes its source anchor. Resolve this on every
        // snapshot so structural edits cannot publish new merge geometry without its value.
        let sheets: BTreeSet<_> = areas.iter().map(|a| a.sheet()).collect();
        for sheet in sheets {
            let anchors: Vec<_> = self
                .host
                .merged_areas(sheet)
                .into_iter()
                .filter(|merge| areas.iter().any(|a| a.intersection(*merge).is_some()))
                .map(|merge| merge.first())
                .collect();
            for anchor in anchors {
                if !areas.iter().any(|a| a.contains(anchor)) {
                    areas.push(GridArea::cell(anchor));
                }
            }
        }
        areas
    }

    /// The interest's cells that are not empty: every cell holding an input, every cell an array
    /// formula's area holds, every cell a published spill fills, and every unloaded cell,
    /// projected.
    fn snapshot(&self, interest: &Interest) -> BTreeMap<CellKey, ProjectedCell> {
        let mut cells = BTreeSet::new();
        let definitions = self.host.model.definitions();
        let areas = self.interest_areas(interest);
        let bounded = areas.iter().map(|a| a.cell_count()).sum::<u64>() <= 32768;
        let rule_areas = definitions
            .all_conditional_rules()
            .flat_map(|(_, r)| r)
            .flat_map(|r| r.areas.iter().copied())
            .collect::<Vec<_>>();
        for area in areas {
            if self.host.model.sheet_by_id(area.sheet()).is_none() {
                continue;
            }
            cells.extend(
                self.host
                    .model
                    .cells(area)
                    .into_iter()
                    .flatten()
                    .map(|(at, _)| at),
            );
            if bounded {
                cells.extend(cells_of(Some(area)).filter(|at| self.host.cell_style(*at) != 0));
                for rule_area in &rule_areas {
                    cells.extend(cells_of(intersection(*rule_area, area)));
                }
            } else {
                // A sheet-wide observer still receives small authored style-only regions.
                // Large defaults are expanded only by bounded viewport subscriptions.
                let mut remaining = 32768;
                for run in self.host.styles().runs.iter().filter(|r| r.format != 0) {
                    if let Some(part) = intersection(run.area, area)
                        && part.cell_count() <= remaining
                    {
                        remaining -= part.cell_count();
                        cells.extend(
                            cells_of(Some(part)).filter(|at| self.host.cell_style(*at) != 0),
                        );
                    }
                }
            }
            // Explicit pivot outputs have no authored cell inputs. Every skin subscription uses
            // the same sparse engine-owned output map as direct projections and formula reads.
            cells.extend(
                self.host
                    .engine
                    .pivot_results()
                    .cells
                    .range(area.first()..=area.last())
                    .filter(|(at, _)| area.contains(**at))
                    .map(|(at, _)| *at),
            );
            for array in definitions.arrays_meeting(area) {
                cells.extend(cells_of(intersection(array.area(), area)));
            }
            // The cells a published spill fills, which no input or definition names: a dynamic
            // array's result spills past the area the model gives it.
            for spill in self.host.engine.standing_spills() {
                cells.extend(cells_of(intersection(spill.area(), area)));
            }
            cells.extend(definitions.unloaded_in(area).map(|(at, _)| at));
            cells.extend(
                definitions
                    .cell_formats()
                    .filter_map(|(at, style)| (area.contains(at) && style != 0).then_some(at)),
            );
            if let Some(sheet) = self.host.loaded.sheet(area.sheet()) {
                let styled: Vec<CellKey> = sheet
                    .styled_cells()
                    .filter_map(|(row, col, _)| {
                        let at = CellKey::new(area.sheet(), row, col).ok()?;
                        let at = self
                            .host
                            .axis_edits
                            .iter()
                            .try_fold(at, |at, edit| calc_doc_model::moved_cell(*edit, at))?;
                        (area.contains(at) && self.host.cell_style(at) != 0).then_some(at)
                    })
                    .collect();
                // A file holds a formatted rectangle as one record per cell. Like the style runs
                // above, a sheet-wide or large-selection observer receives only small authored
                // style-only regions: publishing 40,000 blank styled cells for a large selection
                // streams them tile by tile, and every later reply waits behind that stream
                // (dc-0f1k.11.3). Bounded viewport subscriptions still receive every one.
                if bounded || styled.len() <= 32768 {
                    cells.extend(styled);
                }
            }
        }
        let page = project(
            &self.host,
            &ProjectionRequest {
                cells: cells.into_iter().collect(),
            },
        )
        .expect("the interest's sheets were checked when it was set");
        page.cells()
            .iter()
            .filter(|cell| {
                cell.value() != &ProjectedValue::Empty
                    || cell.input().is_some()
                    || self.host.cell_style(cell.at()) != 0
                    || rule_areas.iter().any(|a| a.contains(cell.at()))
            })
            .map(|cell| (cell.at(), cell.clone()))
            .collect()
    }

    fn deliver_reset(&mut self, id: SubscriptionId, cause: DeltaCause) {
        let Some(interest) = self.subscriptions.get(&id).map(|s| s.interest.clone()) else {
            return;
        };
        let cells = self.snapshot(&interest);
        let authored = self.host.revision();
        let subscription = self.subscriptions.get_mut(&id).expect("looked up above");
        subscription.seq += 1;
        let delta = HostDelta {
            subscription: id,
            seq: subscription.seq,
            cause,
            authored,
            reset: true,
            cells: cells.values().cloned().collect(),
        };
        subscription.cells = cells;
        (subscription.sink)(&delta);
    }

    /// Delivers each subscription's changed cells; the number of deltas delivered.
    pub(crate) fn deliver_changes(&mut self, cause: DeltaCause, refresh_all: bool) -> usize {
        self.notify_workbook_context();
        // Rule appearance may depend on unchanged cells and statistics over an entire range, and
        // only inside the rule's areas. Reuse each bounded subscription's reset when its interest
        // meets an area a rule covers now or covered at the last delivery (so removing the last
        // rule still repaints its cells). A table, style or format edit, or a restored package, resets
        // every subscription as before. These remain projections of current values, never
        // calculations. Every other subscription takes the ordinary diff path below.
        let now = conditional_rule_areas(&self.host);
        let mut rule_areas = std::mem::replace(&mut self.rule_areas, now.clone());
        rule_areas.extend(now);
        let mut reset = Vec::new();
        if refresh_all {
            reset.extend(self.subscriptions.keys().copied());
        } else if !rule_areas.is_empty() {
            let ids = self.subscriptions.keys().copied().collect::<Vec<_>>();
            for id in ids {
                let interest = self.subscriptions[&id].interest.clone();
                if self
                    .interest_areas(&interest)
                    .iter()
                    .any(|a| rule_areas.iter().any(|r| intersection(*a, *r).is_some()))
                {
                    reset.push(id);
                }
            }
        }
        let mut delivered = reset.len();
        for id in &reset {
            self.deliver_reset(*id, cause.clone());
        }
        let authored = self.host.revision();
        let ids: Vec<SubscriptionId> = self
            .subscriptions
            .keys()
            .copied()
            .filter(|id| !reset.contains(id))
            .collect();
        for id in ids {
            let interest = self.subscriptions[&id].interest.clone();
            let after = self.snapshot(&interest);
            let subscription = self.subscriptions.get_mut(&id).expect("listed above");
            let mut changed: Vec<ProjectedCell> = after
                .iter()
                .filter(|(at, cell)| subscription.cells.get(at) != Some(cell))
                .map(|(_, cell)| cell.clone())
                .collect();
            changed.extend(
                subscription
                    .cells
                    .keys()
                    .filter(|at| !after.contains_key(at))
                    .map(|at| ProjectedCell::empty(*at)),
            );
            changed.sort_by_key(|cell| cell.at());
            subscription.cells = after;
            if changed.is_empty() {
                continue;
            }
            subscription.seq += 1;
            let delta = HostDelta {
                subscription: id,
                seq: subscription.seq,
                cause: cause.clone(),
                authored,
                reset: false,
                cells: changed,
            };
            (subscription.sink)(&delta);
            delivered += 1;
        }
        delivered
    }
}

/// The array formulas of more than one cell whose cells `edits` all write, piece by piece. Excel lets an array go when
/// all of it is replaced; the document refuses each piece as a change to a part, unless the array is cleared first.
fn arrays_replaced(model: &calc_doc_model::ModelRoot, edits: &[CellEdit]) -> Vec<GridArea> {
    let definitions = model.definitions();
    if !definitions.arrays().any(|array| array.kind() == ArrayKind::Legacy && array.area().cell_count() > 1) {
        return Vec::new();
    }
    // What is written of each array; `None` for one that an edit replaces as a whole.
    let mut written = BTreeMap::<CellKey, (GridArea, Option<BTreeSet<CellKey>>)>::new();
    for edit in edits {
        let area = match edit {
            CellEdit::Set { at, .. } => GridArea::cell(*at),
            CellEdit::Clear { area } => *area,
            CellEdit::SetArray { array, .. } => array.area(),
            CellEdit::SetDataTable(table) => table.area(),
            _ => continue,
        };
        for array in definitions.arrays_meeting(area) {
            let whole = array.area();
            if array.kind() != ArrayKind::Legacy || whole.cell_count() < 2 {
                continue;
            }
            let part = area.intersection(whole);
            let cells = &mut written
                .entry(array.anchor())
                .or_insert_with(|| (whole, (part != Some(whole)).then(BTreeSet::new)))
                .1;
            if let (Some(cells), Some(part)) = (cells, part) {
                cells.extend(calc_func::area_cells(part));
            }
        }
    }
    let replaced = |cells: Option<BTreeSet<CellKey>>, whole: GridArea| cells.is_some_and(|cells| cells.len() as u64 == whole.cell_count());
    written.into_values().filter_map(|(whole, cells)| replaced(cells, whole).then_some(whole)).collect()
}

/// The areas the workbook's conditional-format rules cover.
fn conditional_rule_areas(host: &HostState) -> Vec<GridArea> {
    host.model
        .definitions()
        .all_conditional_rules()
        .flat_map(|(_, rules)| rules)
        .flat_map(|rule| rule.areas.iter().copied())
        .collect()
}

/// The cells two areas share, as an area; `None` when they share none.
fn intersection(a: GridArea, b: GridArea) -> Option<GridArea> {
    if a.sheet() != b.sheet() {
        return None;
    }
    let top = a.first().row().max(b.first().row());
    let left = a.first().column().max(b.first().column());
    let bottom = a.last().row().min(b.last().row());
    let right = a.last().column().min(b.last().column());
    if top > bottom || left > right {
        return None;
    }
    GridArea::new(
        CellKey::new(a.sheet(), top, left).ok()?,
        CellKey::new(a.sheet(), bottom, right).ok()?,
    )
    .ok()
}

/// Every cell of an area, in cell order; none for `None`.
fn cells_of(area: Option<GridArea>) -> impl Iterator<Item = CellKey> {
    area.into_iter().flat_map(|area| {
        let (first, last) = (area.first(), area.last());
        (first.row()..=last.row()).flat_map(move |row| {
            (first.column()..=last.column())
                .filter_map(move |column| CellKey::new(area.sheet(), row, column).ok())
        })
    })
}

/// A skin's copy of a subscription's cells, kept by applying the deltas its sink receives
/// (ported from DnaTreeCalc's `apply_delta`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeltaMirror {
    seq: u64,
    cells: BTreeMap<CellKey, ProjectedCell>,
}

/// Why [`DeltaMirror::apply`] refused a delta: it does not follow the last one applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeltaGap {
    /// Sequence number the mirror expected next.
    pub expected: u64,
    /// Sequence number supplied by the delta.
    pub received: u64,
}

impl DeltaMirror {
    /// Applies a delta: a reset replaces every cell, any other delta replaces the cells it holds
    /// and drops those it delivers as empty. A delta that is not the next of the subscription is
    /// refused unless it is a reset.
    pub fn apply(&mut self, delta: &HostDelta) -> Result<(), DeltaGap> {
        if !delta.reset && delta.seq != self.seq + 1 {
            return Err(DeltaGap {
                expected: self.seq + 1,
                received: delta.seq,
            });
        }
        if delta.reset {
            self.cells.clear();
        }
        for cell in &delta.cells {
            if cell.input().is_none() && cell.value() == &ProjectedValue::Empty {
                self.cells.remove(&cell.at());
            } else {
                self.cells.insert(cell.at(), cell.clone());
            }
        }
        self.seq = delta.seq;
        Ok(())
    }

    /// The cell as the mirror holds it; `None` for an empty cell.
    pub fn cell(&self, at: CellKey) -> Option<&ProjectedCell> {
        self.cells.get(&at)
    }

    /// Every cell the mirror holds, in cell order.
    pub fn cells(&self) -> impl Iterator<Item = &ProjectedCell> {
        self.cells.values()
    }
}
