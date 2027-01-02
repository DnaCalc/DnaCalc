//! The package for CalcEngine: the one dependency graph and the derived calculation state.
//!
//! Dependency rule: it may depend on calc-doc-model and calc-fml, never on the calc-doc codec, the applications or the skins.
//!
//! - State: an [`EngineState`] is owned by its caller and holds one graph for the whole workbook.
//!   Each formula participant is a [`FormulaNode`] with a [`calc_value::NodeId`] the state issues
//!   and interns by the node's anchor cell, whose key carries its sheet, so two sheets' cells at
//!   equal rows and columns are two nodes of the same graph. [`EngineState::new`] adopts the
//!   formula cells of a [`calc_doc_model::ModelRoot`]. The state holds no authored input, source
//!   bytes or formatting: literal inputs are read through the snapshot's `Arc`-shared pages,
//!   borrowed, never copied.
//! - Edges: a node's [`Prerequisite`]s say what it reads: a cell, a rectangle, whole rows or
//!   columns ([`AxisInterval`]), or a [`SheetSpan`] across sheets. Each is one edge, filed in
//!   reverse indexes that find the nodes reading a changed cell; a span's sheets are read from
//!   the snapshot's current sheet order. [`begin_recalc`] states them from each formula's placed
//!   references. A 3-D reference needs the workbook's sheet order.
//! - Edits: [`prepare_edit`] stages an authored [`calc_doc_model::OpBatch`]'s effects against the
//!   base snapshot and reserves the IDs of the nodes it adds, changing no node or edge: formula
//!   nodes added, replaced or removed ([`NodeChange`]) and the changed inputs, each with its prior
//!   input borrowed from the snapshot's page and the nodes that read it ([`InputSeed`]).
//!   [`commit_edit`] applies a [`PreparedEngineChange`], returns no error, and makes the added and
//!   replaced nodes and the seeds' readers pending; [`EngineState::stale`] lists the dirty
//!   closure of the pending nodes.
//! - Recalculation: [`begin_recalc`] compiles each unbound formula once through CalcFml (one plan
//!   per normal form, in the state's plan cache), places it at its anchor and files its
//!   prerequisites, then orders the dirty closure of the pending nodes, or every node when the
//!   numeric mode differs from the published generation's; [`step`] evaluates the ordered nodes
//!   through CalcFml's evaluator, reading literal inputs from the snapshot's pages and formula
//!   values from the results it staged or the calculated published ones, and shows every run it
//!   reads to the caller's [`ReadObserver`], which cannot change them, together with what the
//!   evaluator itself reports of each call it ran and each outcome it returned
//!   ([`ObservedEvaluation`]: the instrument on the evaluation route, apart from publication, that
//!   a verdict's evaluation record is made from, carrying CalcFml's own report of each outcome,
//!   which the engine cannot make or change); [`finish`] publishes the
//!   staged results as one generation and returns the [`ValueDelta`]. Each published
//!   [`FormulaResult`] is calculated (with its [`Calculation`]: revision, tick and numeric mode),
//!   a file cache ([`EngineState::with_file_caches`]) that is never read or counted as calculated,
//!   or a typed refusal ([`NotModeled`]).
//! - Dynamic dependencies, spills and volatile functions (work package L2, dc-0k9): INDIRECT's
//!   text is bound against the snapshot's sheets and names; a formula that reads a cell the
//!   recalculation has yet to evaluate waits for it, and the areas an evaluation read beyond its
//!   placed references are filed as dynamic prerequisites ([`FormulaNode::dynamic_prerequisites`]);
//!   a dynamic-array formula spills ([`Spill`], [`EngineState::spill`], #SPILL! when blocked), a
//!   legacy array formula fills its fixed area, and a change of a spill's area recalculates its
//!   readers in a further wave; formulas that call a volatile function are calculated by every
//!   recalculation; RAND draws from [`EngineState::random_seed`]; SUBTOTAL and AGGREGATE leave out
//!   nested subtotals and the snapshot's hidden rows. A formula's template
//!   ([`calc_fml::reference::template_key`]) lets the copies of a filled formula share one plan
//!   without each being parsed.
//!
//! ## Calculate a formula in an authored snapshot
//!
//! Give the engine a snapshot from the document model, advance calculation, and publish the
//! value. The document model and its revision stay with the caller.
//!
//! ```
//! use calc_doc_model::{
//!     AuthoredRevision, CellInput, FormulaText, ModelRoot, SheetEntry, SheetKey, SheetName,
//!     SheetVisibility,
//! };
//! use calc_engine::{
//!     EngineState, FormulaResult, RecalcProgress, Unobserved, WorkBudget, begin_recalc, finish,
//!     step,
//! };
//! use calc_value::{CellKey, ExcelText, IdAllocator, NumericMode, SheetId};
//!
//! let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
//! let entry = SheetEntry::new(
//!     sheet,
//!     SheetKey::new(1),
//!     SheetName::new(ExcelText::from_interop_assignment("Sheet1")).unwrap(),
//!     SheetVisibility::Visible,
//! );
//! let cell = CellKey::new(sheet, 1, 1).unwrap();
//! let formula = FormulaText::new(ExcelText::from_interop_assignment("=6*7")).unwrap();
//! let root = ModelRoot::with_cells(
//!     AuthoredRevision::INITIAL,
//!     vec![entry],
//!     [(cell, CellInput::Formula(formula))],
//! ).unwrap();
//!
//! let mut engine = EngineState::new(&root);
//! let mut work = begin_recalc(&mut engine, &root, NumericMode::Fast).unwrap();
//! let progress = step(&engine, &root, &mut work, WorkBudget::UNLIMITED, &mut Unobserved);
//! assert_eq!(progress, RecalcProgress::Complete);
//! finish(&mut engine, &root, work).unwrap();
//! match engine.result(cell) {
//!     Some(FormulaResult::Calculated { value, .. }) => assert_eq!(value.as_number(), Some(42.0)),
//!     other => panic!("expected a calculated value, got {other:?}"),
//! }
//! ```
//!
//! See the [crate contract](https://github.com/DnaCalc/DnaCalc/blob/master/crates/calc-engine/CONTRACT.md).

#![warn(missing_docs)]

pub mod contract;
mod data_table;
mod detached;
mod edit;
mod external;
mod graph;
mod lines;
mod linked;
pub use linked::{LinkedInputStamp, LinkedWorkbookSnapshot, file_of, shown_books};
mod name_change;
pub use name_change::{
    NameChangeFailure, NameChangeRequest, cell_name_uses, mentions_name, valid_defined_name,
};
mod pinned;
mod random;
#[cfg(test)]
mod random_workbook;
mod read;
mod recalc;
mod result;
mod results;
pub use results::ResultStorageStats;
#[cfg(feature = "schedule-trace")]
mod schedule_trace;
mod slots;
mod span_memo;
mod spill;
mod state;
mod structural;
mod table_waits;
mod work_count;
mod written;
#[cfg(feature = "schedule-trace")]
pub use schedule_trace::{ScheduleRecord, ScheduleStep, record_schedule, take_schedule};
#[cfg(feature = "growth-counts")]
pub use work_count::{GrowthWork, take_growth_work};
pub use work_count::{SpillWork, take_spill_work};

pub use detached::{
    DependencySpelling, DetachedEvaluationContext, DetachedFormula, DetachedNameEvaluation,
    DetachedReadPolicy, FormulaInspection, InspectionRefusal,
};
pub use detached::{NameCalculationProgress, NameCalculationResult, NameCalculationWork};
pub use edit::{
    CommitReceipt, InputSeed, NodeChange, PrepareError, PreparedEngineChange, commit_edit,
    prepare_edit, prepare_edit_showing,
};
pub use data_table::{
    Change, Domain, FastCalc, Input, Obstacle, Point, Slope, SlopeSources, Source, Survey, Work, shown_call,
};
pub use external::AsyncReturns;
pub use graph::{AxisInterval, Prerequisite, SheetSpan};
pub use pinned::PinnedCalculation;
pub use random::{MAX_RECORDED_RANDOM_DRAWS, RandomDrawEvidence};
pub use read::{
    CachedReadLease, ObservedEvaluation, ReadObserver, Unobserved, resolve_reference_text, same_table_bindings,
    unbound_sheet_names,
};
pub use recalc::{
    RecalcFailure, RecalcProgress, RecalcWork, StartError, WorkBudget, begin_recalc,
    begin_recalc_scoped, begin_recalc_scoped_with_poststate, finish, finish_or_keep, publish_ready, step,
    supersede_recalc, supersede_recalc_scoped,
};
pub use result::{
    CacheWithoutFormula, CalcTick, Calculation, FormulaResult, NotModeled, SpillChange,
    ValueChange, ValueDelta,
};
pub use spill::Spill;
pub use state::{CalculationInputVersion, DeletedResults, EngineState, FormulaNode, PrerequisiteError, Validation};
pub use structural::{
    ReferenceRewriter, convert_defined_name_r1c1, copied_sheet_formula, copied_sheet_text, convert_formula_notation, convert_formula_reference_type, read_entry_in_r1c1,
    move_edit, move_name, move_references, relocate_formula, relocate_formula_among, relocate_formula_sorted, relocate_formula_transposed, formula_for_workbook, name_for_workbook,
    reach_new_rows, reading_breaks, reference_sites, refers_to, relocate_formula_losslessly, shift_formula, with_own_sheet,
};

pub use contract::{
    AdmissionReceipt, CalcCommandId, CalcEvent, CalcPassId, CalcScope, CompletionReceipt,
    EvalSelection, InvocationId, ReadCertificate, ResultStamp,
};

pub mod pivot;
pub mod text_match;
