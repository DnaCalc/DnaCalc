//! The package for CalcHost: the authoritative authored workbook state, transactions, commands and the skin contract.
//!
//! Every caller, a skin, a headless tool or future automation, changes and reads a workbook
//! through the same four calls on one [`HostState`]:
//!
//! - [`HostState::open`] opens a package ([`calc_doc::open`]), loads its workbook
//!   ([`calc_doc::load`]) and builds the [`calc_engine::EngineState`] of the loaded revision, with
//!   the results the file cached for its formulas published as file caches
//!   ([`calc_engine::EngineState::with_file_caches`]). The host is the one owner that changes the
//!   authored revision or the engine state.
//! - [`dispatch`] translates a [`HostCommand`] (cell edits on existing sheets) into one
//!   [`calc_doc_model::OpBatch`] based on the revision the command names, refusing a command with
//!   no edit and a command based on another revision than the current one. It prepares the document's share of the batch
//!   ([`calc_doc::prepare_edit`]) and then the engine's ([`calc_engine::prepare_edit`], which
//!   reserves the IDs of the formula nodes it adds) against that one base, admits the reserved
//!   nodes against the host's formula-cell budget, reserves the receipt it will fill, and only
//!   then commits both: [`calc_engine::commit_edit`], which returns no error, and the adoption of
//!   the prepared revision. A refusal at any step before the commit drops both preparations, so
//!   the authored revision, the engine state and every cell stay as they were. A commit publishes
//!   one authored revision and its dirty set ([`CommandReceipt`]).
//! - [`step`] drives the engine's recalculation ([`calc_engine::begin_recalc`],
//!   [`calc_engine::step`], [`calc_engine::finish`]) a budget at a time. A recalculation is not
//!   part of an edit's transaction: when it fails or is refused, the committed edit stays, nothing
//!   is published, and the calculated results and refusals it would have replaced are projected
//!   as stale; a file cache stays a file cache while no edit since open has changed an input or
//!   a formula.
//! - [`project`] reads requested cells: each one's authored input and its value with the value's
//!   provenance ([`ProjectedValue`]): an authored literal, a file cache (never counted as
//!   calculated, and shown only while no edit since the workbook was opened has changed an input
//!   or a formula), a value the engine calculated that still stands, a typed refusal, or a stale
//!   value.
//!
//! [`HostSession`] is what the applications build on: the session a skin (grid, notebook, tree,
//! canvas), a headless tool or a test drives with [`SkinIntent`]s (cell entries read as Excel
//! reads them, multi-cell edits, undo, redo, recalculation, the calculation mode, the selection),
//! each edit one transaction and one undo step, recalculated after each commit in automatic mode;
//! its subscriptions ([`Interest`]: an area, a sheet or the selection) get a [`HostDelta`] of the
//! cells whose input, value or provenance changed after each committed transaction and each
//! recalculation. It is independent of any UI toolkit: a sink is any closure.
//!
//! [`save`] writes the current revision through calc-doc's save, with each standing calculated
//! formula value as its cached value. A Manual SpreadsheetML save may also retain permitted
//! scalar caches, with dirty flags that distinguish them from current calculated values.
//!
//! [`HostState::used_area`] bounds what a skin shows of a sheet, and [`blank_package`] (calc-doc's)
//! is the package of a new workbook, opened as any other.
//!
//! [`HostState::recalc_context`] reports the calculation context every recalculation applies
//! ([`RecalcContext`]), which a comparison names as its run's context, apart from what the
//! package declares ([`HostState::declared_date1904`]).
//!
//! The types these calls take and return are re-exported here, with calc-value as [`value`];
//! calc-doc, calc-doc-model and calc-engine themselves are not, so calc-host offers its callers
//! no way around these calls to change the authored revision or the engine state.
//!
//! ## Recalculate and save a workbook in memory
//!
//! Give the session the bytes of an Excel workbook. This example starts with a blank package,
//! enters an input and a formula, explicitly calculates, and recalculates the saved package
//! after reopening to verify the result.
//!
//! ```
//! use std::sync::Arc;
//! use calc_host::value::{CalcValue, CellKey};
//! use calc_host::{
//!     CalcMode, CalcScope, EvalSelection, HostOptions, HostProgress, HostSession, MemorySource,
//!     OpenPolicy, ProjectedValue, ProjectionRequest, SavePolicy, SkinIntent, blank_package, project,
//! };
//!
//! fn open(bytes: Vec<u8>) -> HostSession {
//!     HostSession::open(
//!         Arc::new(MemorySource::new(bytes)),
//!         &OpenPolicy::default(),
//!         HostOptions { calc_mode: Some(CalcMode::Manual), ..HostOptions::default() },
//!     ).unwrap()
//! }
//!
//! fn check_result(book: &mut HostSession, result: CellKey) {
//!     assert!(book.dispatch(SkinIntent::Calculate {
//!         scope: CalcScope::Workbook,
//!         selection: EvalSelection::ForceAll,
//!     }).accepted());
//!     while book.has_pending_calculation() {
//!         match book.advance_calculation() {
//!             HostProgress::Calculating { .. } | HostProgress::Published(_) => {}
//!             other => panic!("unexpected calculation progress: {other:?}"),
//!         }
//!     }
//!     let page = project(book.host(), &ProjectionRequest { cells: vec![result] }).unwrap();
//!     match page.cells()[0].value() {
//!         ProjectedValue::Calculated { value, .. } => assert_eq!(value, &CalcValue::number(42.0)),
//!         other => panic!("expected a calculated value, got {other:?}"),
//!     }
//! }
//!
//! let mut book = open(blank_package());
//! let sheet = book.host().sheets()[0].id();
//! let input = CellKey::new(sheet, 1, 1).unwrap();
//! let result = CellKey::new(sheet, 2, 1).unwrap();
//! for (at, text) in [(input, "21"), (result, "=A1*2")] {
//!     assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
//! }
//! check_result(&mut book, result);
//! let mut saved = Vec::new();
//! book.save(&SavePolicy::default(), &mut saved).unwrap();
//!
//! let mut reopened = open(saved);
//! let sheet = reopened.host().sheets()[0].id();
//! check_result(&mut reopened, CellKey::new(sheet, 2, 1).unwrap());
//! ```
//!
//! Worked examples and preview status are also in the [engine guide](https://dnacalc.com/developers/engine/).
//!
//! See the [crate contract](https://github.com/DnaCalc/DnaCalc/blob/master/crates/calc-host/CONTRACT.md).

#![warn(missing_docs)]

mod actions;
mod between_books;
mod blend;
mod control_cells;
mod runtime;
pub mod automation;
pub mod c_api_commands;
mod c_api_dialog;
pub mod dialog_page;
pub mod c_api_macros;
mod formula_policy;
mod navigation;
mod page_setup;
mod chart_shapes;
pub(crate) mod chart_quick;
pub(crate) mod chart_styles;
mod rich_text;
mod sort_columns;
pub mod page_export;
pub mod portability;
pub mod print_members;
pub mod print_plan;
pub mod printing;
pub use calc_doc_model::{PageBreak, PageSetup};
pub use formula_policy::{FormulaAuditRecord, FormulaPolicy};
pub use page_setup::{PageSetupChange, print_name, print_references};
mod outline;
pub use blend::{blend_of_cell, cell_blend, drawn_blend};
mod templates;
pub use outline::OutlineChange;
mod filter;
mod function_docs;
mod format;
mod format_edges;
pub use filter::current_region;
pub use filter::{
    AutoFilter, FilterChange, FilterCriteria, FilterOperator, FilterPredicate, MarkKind,
    SelectedCellFilter, ColumnColor, ColumnContent, ColumnIcon, FilterMenu, FilterValue, filter_header_area, filter_menu, filter_operand, filter_protected,
    filter_values, filter_values_for, prepare_filter_criteria, shown_filter_operand,
    prepare_filter_by_cell, prepare_filter_by_icon, prepare_filter_clear, prepare_filter_header, prepare_filter_reapply, prepare_filter_reapply_from,
    prepare_filter_toggle,
};
mod clear;
mod duplicates;
mod slicers;
mod pivot_slicers;
pub use pivot_slicers::{pivot_part_at, pivot_slicer_items, pivot_slicer_tables, pivots_for_slicer, prepare_slicer_choice, prepare_slicer_connection};
pub use slicers::{SlicerItem, SlicerItems, slicer_items};
mod special_cells;
pub mod text_file;
pub mod watches;
pub mod custom_views;
pub use special_cells::{SpecialKind, SpecialLimits, SpecialRefusal, ValueKinds, current_array, rectangles, special_cells};
mod consolidate;
pub use consolidate::Consolidation;
mod split_text;
pub use split_text::SplitField;
mod subtotals;
mod apply_names;
pub use apply_names::{name_of_cell, prepare_apply_names};
mod data_table;
pub use data_table::prepare_data_table;
mod checkboxes;
pub use checkboxes::{CheckboxChange, prepare_checkboxes, prepare_delete_checkboxes};
mod fill_across;
pub use fill_across::{across, prepare_fill_across};
pub use subtotals::Subtotals;
pub use duplicates::{Duplicates, find_duplicates, shown_text};
pub use clear::{ClearWhat, prepare_clear};
mod merge;
pub use merge::{merge_discards, prepare_block_merges};
mod model_clock;
mod name_calculation;
mod names;
pub use calc_engine::DependencySpelling;
pub use facts::alignment as style_alignment;
pub use format::{
    BorderPatch, FillColor, FormatPatch, InteriorPatch, RangeEdges, border_affected_areas,
    border_for_style, currency_format, currency_format_of, format_regions, format_samples, indent_step, patched_style, prepare_all_borders,
    prepare_cell_style, prepare_format_cells, prepare_horizontal_borders, prepare_no_borders, prepare_outline_border,
    prepare_side_border, prepare_thick_outline_border,
};
pub use format_edges::{EdgeChange, EdgeLine, EdgeWeight, EdgesPatch, decompose as decompose_edge};
pub use model_clock::{ClockBalance, ModelClock, ModelClockTick};
pub use name_calculation::{NameCalculation, NameCalculationProgress, NameCalculationResult};
pub use calc_engine::{
    Change, Domain, FastCalc, FormulaInspection, Input, InspectionRefusal, Obstacle, Point, Slope, SlopeSources, Source, Survey, Work,
};
pub use calc_fml::{Warning, Why};
pub use names::{calculation_reason, inspection_reason, NameDiagnosticEvaluation, NameEdit, NameTogether, NameInvocationView, lambda_parameters};
pub mod chart;
mod chart_design;
mod drawing_edit;
pub mod picture_size;
mod object_copy;
pub use object_copy::{ChartDestination, ObjectCopy};
pub use drawing_edit::{DrawingChange, NewObject, ShapeFontChange};
pub use chart_quick::{laid_out as chart_laid_out, layouts_of as chart_layouts_of};
pub use chart_styles::{is_color as is_chart_color, is_style as is_chart_style, restyle as restyle_chart, shown_colors as shown_chart_colors, style_of as chart_style_of, styles_of as chart_styles_of};
pub use chart_design::{Automatic, ShownColor, ShownLook, chart_looks, FontChange, ShownFont, chart_font, ChartDesign, ChartPiece, ObjectsChange, PartLook, AxisSettings, SeriesSettings, SeriesEntry, SeriesPlot, label_places, on_secondary, plot_lines, primary_axis, series_lines};
mod chart_source;
mod command;
mod domain;
mod link_positions;
mod linked_books;
mod open_books;
pub use domain::{CalculationDomain, DomainError, DomainProgress, DomainSaveId, DomainWorkbookId};
mod envelope;
mod events;
pub use envelope::{CommandJournal, CommandRefusal, CommandStamp};
pub use events::{
    CalculationEndings,
    ChartEvent, DocumentEvent, MacroObservation, ObservedProvenance, WorkbookEvent, WorkbookEventFailure,
    WorkbookEventFailures, WorkbookEventHandler, WorkbookEventObserver, WorkbookEventObserverId,
};
pub use navigation::{adjacent_column_area, data_edge, sheet_boundary};
mod flash_fill;
mod paste;
pub mod search;
pub use actions::{
    ChartSeriesSource, ConditionalChange, PivotValueField, SheetChange, SortKey, SortMark, SortOptions,
    StyleChange, WorkbookCommand, conditional_fill, prepare_axis_sizes, prepare_column_visibility, prepare_default_column_width,
    prepare_row_visibility, prepare_sort_on_top, prepare_sort_rows, prepare_sort_rows_from, sorted_within_table, stored_axis_size,
};
pub use calc_session_types::FillHandleChoice;
pub use paste::{
    PasteArithmetic, PasteCellOptions, PasteOptionsRefusal, PastePlan, PasteSource, SeriesRefusal,
    SeriesStep, matrix_shape, prepare_fill, prepare_fill_handle, prepare_fill_handle_choice,
    prepare_numeric_series, prepare_paste, prepare_paste_column_widths, prepare_paste_oriented,
};
pub mod conditional;
mod chart_points;
mod number_width;
mod row_growth;
mod row_major;
pub use number_width::{sample_text, widen_for_number};
mod copy;
mod entry;
mod entry_format;
mod facts;
mod font_measures;
pub use font_measures::{CALIBRI_WIDTHS, row_points};
mod text_reach;
mod solver;
pub use solver::{Aim as SolverAim, Relation as SolverRelation, SolverAnswer, SolverConstraint, SolverEnd, SolverMethod, SolverMust, SolverRight, SolverSetUp};
mod goal_seek;
pub use goal_seek::{slower_goal_seek, SearchReport, SearchTurn, TurnEnd, Way as SearchWay};
mod query;
mod history;
mod project;
mod recalc;
mod response;
mod reset;
pub use reset::reset_inputs;
mod trials;
mod save;
mod save_calculation;
mod sheet_copy;
mod shift;
pub use sheet_copy::{SheetCopy, SheetCopyRefusal};
pub use shift::shift_cell_edits;
mod session;
mod shown;
mod session_command;
mod state;
mod trial;
mod uncertain;
pub mod trendline;
pub use trial::{CalculationTrial, TrialError, TrialGraph, TrialUnavailable};
pub mod validation;

pub use chart::{ChartCorner, ChartKind, ChartPlace, ChartView, PlotView, SeriesView, amounts_text, series_texts, sizes_text};
pub use command::{CellEdit, CommandError, CommandReceipt, HostCommand, dispatch, dispatch_slice};
pub use conditional::{BarLook, CellLook, ConditionalFormats, IconLook, LookColor, LookUnderline};
pub use copy::{COPY_LIMIT, CopyRefusal, CopySnapshot, PasteMode, ShownFrom, check_destination, keep_locks, shows_date};
pub use shown::{shown_formula, shown_formula_text, shown_name};
pub use entry_format::{entered, shows_percent, EntryRoute, TypedEntry};
pub use entry::{EntryRefusal, interpret_entry, interpret_entry_in};
pub use history::{Irreversible, IrreversibleReason, Selection};
pub use runtime::window_table::WindowView;
pub use project::{
    ProjectedCell, ProjectedSpill, ProjectedValue, ProjectionError, ProjectionPage,
    ProjectionRequest, StaleCause, StaleValue, project, project_values,
};
#[cfg(feature = "schedule-trace")]
pub use calc_engine::{ScheduleRecord, ScheduleStep, record_schedule, take_schedule};
#[cfg(feature = "growth-counts")]
pub use recalc::{RecalcBoundary, step_measured};
pub use recalc::{
    HostProgress, RecalcFailed, RtdAdmission, RtdDisposition, RtdReceipt, calculate,
    calculate_full, step,
};
pub use save::{
    BeforeSaveHandler, BeforeSaveOutcome, ExcelSaveContext, PreparedSave, SaveCachePolicy,
    SaveFailed, SaveOperation, SavePin, prepare_save, prepare_save_with_cache_policy, save,
};
pub use save_calculation::{
    CalculatedSaveError, CalculatedSaveProgress, CalculatingSave, OrdinarySave,
    begin_calculated_save,
};
pub use session::{
    AsyncSource, BeforePaste, CalculationWatch, CommandIngress, DeltaCause, DeltaGap, DeltaMirror, DeltaSink, FileWritten, HostDelta, HostSession,
    INTENT_LOG_LIMIT, IntentError, IntentReceipt, IntentRecord, Interest, MacroHistory, ProgramEntry, ReplayOutcome,
    SkinEditUnit, SkinIntent, SkinMove, SubscriptionId, UNDO_LIMIT, replay, watch_calculations,
};
pub use session_command::SessionCommand;
pub use control_cells::ActiveXCellsState;
pub use state::{HostOptions, HostState, OpenFailure, OpenReport, PreparedWorkbook, RecalcContext};
pub use validation::{
    ErrorStyle, ValidationFailure, ValidationRule, ValidationScan, ValidationStatus,
    editable_validation_list, validation_areas, validation_editable, validation_formula_shown,
};

pub use calc_doc::{
    CalcMode, CellError, EditError, FormulaSourceBudget, LoadError, LoadRepair, MemorySource,
    OpenError, OpenPolicy, PackageRead, PackageWrite, RegroupedFormulaSources, SaveFormat,
    SavePolicy, SaveReceipt, SaveRefusal, SaveRelocation, SaveViews, SpreadsheetFormat, VbaProjectPart,
    VbaReadError, VbaReadPolicy, WriteError,
};
pub use calc_doc::{
    ColumnSpan, CustomProperty, DisplayObjects, DocumentProperties, PropertiesError, PropertyKind, LoadedSheet, LoadedWorkbook, RowFormat, SheetGeometry, SheetView,
    SheetViewMode,
};
/// An add-in file's (`.xlam`) VBA project part, for a desktop host that loads VBA add-ins.
pub use calc_doc::{SessionVba, read_vba_file};
pub use calc_doc::{
    blank_package, conditional_rule, convert_binary_workbook, file_form_on_sheet,
    new_conditional_rule, BarFill, VisualRule, VisualThreshold,
};
pub use calc_doc_model::pivot::PivotSnapshotOrigin;
pub use calc_doc_model::value;
pub use calc_doc_model::{
    ArrayFormula, ArrayKind, AuthoredRevision, Axis, AxisChange, AxisEdit, AxisEditError,
    AxisFormat, AxisFormatEdit, AxisLayouts, BlockId, BlockKind, CachedValue, CellInput, CellText,
    DefinedName, Definitions, FileCached, FiniteNumber, FormulaForm, FormulaText, FrozenPanes,
    IterationSettings, ModelRoot, NameScope, NoteStyle, PaneLayout, PlacementId, ReviewNote, ReviewSource,
    RowHidden, SheetEdit, SheetEntry, SheetKey, SheetName, SheetVisibility, SkinLayoutEdit,
    SourcePart, SplitPanes, Spot, StyleColor, StyleTable, UnloadedCell, Validation, ViewKind,
};
pub use calc_engine::FormulaResult;

/// Call this on a thread that has a stack of 256 MB or more, before it recalculates: the evaluator
/// recurses on the native stack, and this lifts the thread's LAMBDA and name depth limit to the
/// depth Excel's own recursion budget ends at (a named LAMBDA 5,460 levels, a tail call 8,190), so
/// the answer past it is Excel's #NUM! and not a not-modelled refusal (dc-gvau3). Native threads only.
pub fn use_deep_stack_evaluation() {
    calc_fml::set_call_depth_limit(calc_fml::EXCEL_CALL_DEPTH);
}
pub use calc_engine::{
    CacheWithoutFormula, CalcTick, Calculation, LinkedWorkbookSnapshot, NotModeled, PrepareError,
    Prerequisite, ReadObserver, RecalcFailure, ResultStorageStats, SheetSpan, SpillWork, StartError,
    Unobserved, ValueChange, ValueDelta, WorkBudget, resolve_reference_text, take_spill_work,
};
pub use calc_fml::reference::CellRun;
pub use calc_xll_values::function_info;
pub use calc_fml::{
    CallableDescriptor, CallableDocs, CallableHandle, CallableParameter, CallableProvider, CallableTable, FormatProfile, NameResultKind, RtdConnection, RtdConnector,
    RtdLease, TopicKey,
};

/// The existing reference-text binder's typed result, exposed to host consumers.
pub use calc_fml::reference::TextReference as ReferenceTarget;

mod presentation_commands;
mod edit_ranges;
pub use edit_ranges::{EditRangeTo, RangePassword};
mod sheet_protection;
pub use sheet_protection::{Allow, Editor, ProtectSheet, ProtectedEdit, ProtectionRefusal, SheetProtection};
pub use calc_engine::{
    AdmissionReceipt, CalcCommandId, CalcEvent, CalcPassId, CalcScope, CompletionReceipt,
    EvalSelection, ResultStamp,
};
pub use presentation_commands::{
    AUTOFIT_CELLS, autofit_band_cells, autofit_cells, can_edit, merge_counts, prepare_notebook_link, prepare_notebook_order,
};

pub use calc_engine::contract::{
    CompletionOutcome, IterationReadKind, IterationStop, RangePostState,
};

pub use calc_engine::contract::{AsyncDisposition, AsyncRejection, AsyncToken, ResultDestination};

mod table_formats;
mod tables;
pub use tables::{TableChange, TableTyping, follow_edges, in_total_row, new_row_calculates, new_row_follows, total_choices, totals_give_way};
/// DrawingML colour modifiers.
pub mod shape_colour;
mod shapes;
pub use calc_doc_model::preset_geometry;
mod sparkline_styles;
mod sparklines;
pub use calc_doc_model::{
    ChartAnchor, ChartErrorBars, ChartLabels, label_with_fields, ChartTrendline, CustomGeometry, DrawingNode, FormControl,
    GeometryCommand, GeometryPath, LineEnd, PictureMedia, Shape, ShapeBody, ShapeColour, ShapeFill,
    ShapeGradient, ShapeKind, ShapeLine, ShapePattern, ShapePicture, ShapeEffects, ShapeEquation, ShapeShadow, ShapeStyle,
    DEFAULT_TEXT_SIZE, ParagraphLook, RunLook, ShapeStyleRef, ShapeTextRun, TextSpace, Sparkline, SparklineGroup,
};
pub use shapes::{DrawingItem, Points, ShapeChange, ShapeOrder, shape_layers};
pub use sparkline_styles::{SPARKLINE_COLORS, SparklineStyle, sparkline_style_of, sparkline_styles};
pub use sparklines::{ControlUse, DisplayedFormControl, FormControlView, SparklineChange, SparklineSources, SparklineView};
mod review;
pub use calc_doc_model::NoteStylePatch;
pub use review::{ReviewAction, note_frame, prepare_convert_notes, prepare_show_notes};

mod copy_metadata;

pub use calc_doc_model::note_segments;

mod pivot;
mod pivot_cell;
mod pivot_design;
mod pivot_detail;
mod pivot_expand;
mod pivot_calculated;
mod pivot_groups;
mod pivot_items;
mod pivot_sheets;
pub use pivot_sheets::pivot_filter_pages;
mod pivot_filter;
mod pivot_style;
pub use pivot_cell::{PivotCell, PivotCellSort, PivotValueSort, pivot_cell, pivot_value_sorts, prepare_pivot_sort_across, prepare_pivot_sort_from};
pub use calc_doc_model::pivot_groups::GroupUnit;
pub use pivot_calculated::{PivotCalculatedEdit, PivotCalculatedField, PivotItemFormulas, pivot_item_formulas, prepare_pivot_calculated, prepare_pivot_calculated_fields, prepare_pivot_calculated_items, prepare_pivot_solve_order};
pub use pivot_groups::{PivotGroupEdit, PivotGrouping, PivotRanges, pivot_grouping, prepare_pivot_group, pivot_bound_text, typed_pivot_bound};
pub use pivot_items::{PivotItemEdit, PivotItemLabel, PivotItemMove, pivot_item_label, prepare_pivot_items};
pub use pivot_expand::{PivotButton, PivotLabel, pivot_button, pivot_label, prepare_pivot_expand, prepare_pivot_inner_field};
pub use pivot_design::{
    PivotBaseItem, PivotDesign, PivotFieldLook, PivotFieldSubtotals, PivotForm, PivotLook, PivotSettings, PivotShowAs, PivotSubtotals, PivotValueChange, PivotValueLook, pivot_field_is_numeric, pivot_field_look, pivot_look, prepare_pivot_field, pivot_value_at,
    pivot_value_look, prepare_pivot_design, prepare_pivot_rename, pivot_settings, prepare_pivot_settings, prepare_pivot_source, prepare_pivot_value,
};
pub use pivot_detail::{DetailRefusal, DetailSheet, PivotDetail, PivotDetailSheet, SHORT_DATE, pivot_detail};
pub use calc_doc_model::pivot::{PivotCondition, PivotTest, PivotTop};
pub use pivot_filter::{PivotArrow, PivotFieldChoices, PivotRule, PivotSort, pivot_arrows, pivot_field_choices, pivot_cache_at, prepare_pivot_filter, prepare_pivot_rule, prepare_pivot_sort};
pub use pivot_style::PivotStyleLook;
mod table_look;
pub use table_look::{StyleLook, TableLooks};

pub use pivot::{
    PivotCacheInspection, PivotDataReference, PivotFields, PivotRecords, PivotSheet, data_reference as pivot_data_reference,
    inspect_cache as inspect_pivot_cache,
    prepare_pivot_delete, source_fields as pivot_source_fields,
};
