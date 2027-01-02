//! Commands: translating a cell-editing command into one authored batch, preparing the
//! document's and the engine's share of it against one base revision, and committing both as one
//! transaction (plan 3.3).

use crate::history::Way;
use crate::state::HostState;
use calc_doc::EditError;
use calc_doc_model::value::{CellKey, GridArea};
use calc_doc_model::{
    ArrayFormula, AuthoredRevision, AxisEdit, CellInput, FiniteNumber, FormulaText, ModelRoot, OpBatch,
    WorkbookOp,
};
use calc_engine::{CalcTick, FormulaNode, InputSeed, NodeChange, PrepareError};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::{convert::Infallible, fmt, ops::ControlFlow};

/// One edit of a cell-editing command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellEdit {
    /// The original records of texts with looks of their own, by cell, over those the workbook holds. A
    /// cell loses its record when it is set or cleared, so set the text first.
    TextSources(std::collections::BTreeMap<CellKey, Arc<[u8]>>),
    /// Replace the workbook’s authored table definitions.
    Tables(Vec<calc_doc_model::Table>),
    /// Replace the workbook’s pivot table and pivot cache state.
    Pivots(Arc<calc_doc_model::pivot::PivotState>),
    /// Replace the workbook’s embedded data-model state.
    DataModel(Arc<calc_doc_model::DataModel>),
    /// Replace the authored style table in the same transaction as its cell assignments.
    Styles(Arc<calc_doc_model::StyleTable>),
    /// Replace the worksheet’s print and page setup.
    PageSetup {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The replacement page setup.
        setup: calc_doc_model::PageSetup,
    },
    /// Set the color of the sheet's tab; `None` is No Color.
    TabColor {
        /// The sheet to edit.
        sheet: calc_value::SheetId,
        /// The color as the file states it.
        color: Option<calc_doc_model::StyleColor>,
    },
    /// Replace the worksheet’s chart collection.
    Charts {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete chart collection.
        charts: Vec<calc_doc_model::Chart>,
    },
    /// The sheet's drawing objects other than charts (dc-zjsg.1).
    Shapes {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete shape collection in drawing order.
        shapes: Vec<calc_doc_model::Shape>,
    },
    /// Replace the worksheet's Forms controls.
    Controls {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete collection of Forms controls.
        controls: Vec<calc_doc_model::FormControl>,
    },
    /// Give the worksheet's drawing objects an order, from the bottom to the top.
    Stacking {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// All the objects it has now.
        order: Vec<calc_doc_model::DrawnObject>,
    },
    /// The sheet's sparkline groups (dc-zjsg.7).
    Sparklines {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete collection of sparkline groups.
        groups: Vec<calc_doc_model::SparklineGroup>,
    },
    /// Set or remove the worksheet AutoFilter.
    AutoFilter {
        /// The worksheet to edit.
        sheet: calc_doc_model::value::SheetId,
        /// The replacement filter, or `None` to remove it.
        filter: Option<calc_doc_model::AutoFilter>,
    },
    /// Document layout metadata, independent of cell contents.
    Layout(calc_doc_model::SkinLayoutEdit),
    /// The workbook view part, committed as a presentation edit.
    View(Arc<calc_doc_model::ViewPart>),
    /// Replace the worksheet’s data validation rules.
    Validations {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete collection of validation rules.
        rules: Vec<calc_doc_model::Validation>,
    },
    /// Replace the sheet's native Excel Scenario Manager records.
    Scenarios {
        /// The worksheet that owns the scenarios.
        sheet: calc_value::SheetId,
        /// The restored or edited catalog, or no catalog.
        records: Option<calc_doc_model::WorksheetScenarios>,
    },
    /// Replace the cells of a sheet that Watch Window follows.
    Watches {
        /// Worksheet of the cells.
        sheet: calc_value::SheetId,
        /// Complete replacement set, in the order of the window.
        cells: Vec<CellKey>,
    },
    /// Replace the worksheet’s merged areas.
    Merges {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete set of merged areas.
        areas: Vec<GridArea>,
    },
    /// Replace the worksheet’s hyperlink records.
    ReviewLinks {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The complete collection of hyperlinks.
        links: Vec<calc_doc_model::ReviewLink>,
    },
    /// Replace the worksheet’s note records.
    ReviewNotes {
        /// The worksheet to edit.
        sheet: calc_doc_model::value::SheetId,
        /// The complete collection of notes.
        notes: Vec<calc_doc_model::ReviewNote>,
    },
    /// Replaces authored conditional rules, retaining original XML fields.
    ConditionalRules {
        /// The worksheet to edit.
        sheet: calc_doc_model::value::SheetId,
        /// The complete collection of authored conditional rules.
        rules: Vec<calc_doc_model::ConditionalRuleSource>,
    },
    /// A worksheet lifecycle operation, with reference rewriting and snapshot history.
    Sheet(calc_doc_model::SheetEdit),
    /// Changes a physical row height, column width or hidden flag.
    AxisFormat(calc_doc_model::AxisFormatEdit),
    /// Change the default row height in points, or restore the worksheet's imported default.
    DefaultRowHeight {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The authored height, or no override to the imported default.
        height: Option<calc_doc_model::FiniteNumber>,
    },
    /// Hide or show the rows that have no entry of their own ([`WorkbookOp::SetRowsHiddenByDefault`]); before the
    /// batch's [`CellEdit::AxisFormat`]s.
    RowsHiddenByDefault {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// Whether they are hidden.
        hidden: bool,
    },
    /// Change the width of the columns that have none of their own, or restore the imported default.
    DefaultColumnWidth {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The authored width as the file stores it, or no override to the imported default.
        width: Option<calc_doc_model::FiniteNumber>,
    },
    /// Changes a worksheet window's frozen leading bands without changing cells.
    PaneLayout {
        /// The worksheet to edit.
        sheet: calc_value::SheetId,
        /// The replacement pane layout, or `None` to clear it.
        layout: Option<calc_doc_model::PaneLayout>,
    },
    /// Set or clear frozen panes on a worksheet.
    FrozenPanes {
        /// The worksheet to edit.
        sheet: calc_doc_model::value::SheetId,
        /// The replacement frozen panes, or `None` to clear them.
        panes: Option<calc_doc_model::FrozenPanes>,
    },
    /// Sets a cell of an existing sheet to a value or a formula.
    Set {
        /// The cell to write.
        at: CellKey,
        /// The new authored input.
        input: CellInput,
    },
    /// Removes the contents of every cell of an area of an existing sheet.
    Clear {
        /// The inclusive area to clear.
        area: GridArea,
    },
    /// Authors an array formula: the rest of the array's area is emptied and its anchor holds
    /// the formula ([`calc_doc_model::WorkbookOp::SetArray`]). A dynamic array over its anchor
    /// alone is what Excel stores for a formula entered into one cell that can return an array;
    /// a legacy array is a Ctrl+Shift+Enter formula over its area.
    SetArray {
        /// The anchor, extent and kind of array formula.
        array: ArrayFormula,
        /// The formula text stored at the anchor.
        formula: FormulaText,
    },
    /// Make a what-if data table: its cells calculate from it, and what they held is gone
    /// ([`calc_doc_model::WorkbookOp::SetDataTable`]).
    SetDataTable(calc_doc_model::DataTable),
    /// Inserts or deletes rows or columns of a sheet ([`calc_doc::prepare_structural_edit`]):
    /// the cells and what moves with them shift, and every formula's and defined name's
    /// references adjust as Excel's do. A command holding one holds only axis edits.
    Axis(AxisEdit),
    /// Gives a cell a cell format: an index into the workbook's cell formats (a cell's `s`), or
    /// `None` to return it to the format the file gave it ([`calc_doc_model::WorkbookOp::SetFormat`],
    /// dc-09v). It changes no input and no value.
    SetFormat {
        /// The cell to format.
        at: CellKey,
        /// The style index, or `None` to clear the override.
        format: Option<u32>,
    },
    /// Gives the defined name `name` of `scope` the formula `formula`
    /// ([`calc_doc_model::WorkbookOp::SetNameFormula`], dc-gf0). Scoped graph watches rebind
    /// its users without changing the authored formulas or their generations.
    SetName {
        /// The defined name to edit.
        name: String,
        /// The workbook or worksheet scope of the name.
        scope: calc_doc_model::NameScope,
        /// `None` removes the name; a name the workbook does not hold is defined.
        formula: Option<String>,
    },
    /// The complete scoped records retained by name undo.
    RestoreNames(Vec<calc_doc_model::NameRestoration>),
    /// Amend the workbook's saved descriptions of a VBA function's arguments.
    VbaArgumentHelp {
        /// The public function whose descriptions change.
        procedure: String,
        /// The descriptions in parameter order.
        arguments: Vec<calc_value::ExcelText>,
    },
    /// Change the saved source of a numbered external workbook reference.
    RetargetExternalBook { number: u32, target: String },
    /// Sets the workbook's iterative-calculation settings
    /// ([`calc_doc_model::WorkbookOp::SetIteration`], dc-y2o.2): Excel's "Enable iterative
    /// calculation", "Maximum Iterations" and "Maximum Change", which the workbook saves in its
    /// `calcPr`. The formulas on a circular reference are calculated again under them.
    SetIteration(calc_doc_model::IterationSettings),
}

impl CellEdit {
    /// The sheet whose rows or columns this inserts, deletes, sizes, hides or shows, and with them what stands on it.
    pub(crate) fn moves_objects_of(&self) -> Option<calc_value::SheetId> {
        match self {
            CellEdit::Axis(edit) => Some(edit.sheet()),
            CellEdit::AxisFormat(edit) => Some(edit.sheet()),
            CellEdit::DefaultRowHeight { sheet, .. } | CellEdit::RowsHiddenByDefault { sheet, .. } | CellEdit::DefaultColumnWidth { sheet, .. } => Some(*sheet),
            _ => None,
        }
    }
}

impl CellEdit {
    pub(crate) fn to_operation(&self) -> WorkbookOp {
        match self {
            CellEdit::VbaArgumentHelp { procedure, arguments } => WorkbookOp::SetVbaArgumentHelp {
                procedure: procedure.clone(),
                arguments: arguments.clone(),
            },
            CellEdit::RetargetExternalBook { number, target } => WorkbookOp::RetargetExternalBook {
                number: *number,
                target: target.clone(),
            },
            CellEdit::TextSources(sources) => WorkbookOp::SetTextSources(sources.clone()),
            CellEdit::DataModel(state) => WorkbookOp::SetDataModel(state.clone()),
            CellEdit::Pivots(state) => WorkbookOp::SetPivots(state.clone()),
            CellEdit::Tables(tables) => WorkbookOp::SetTables(tables.clone()),
            CellEdit::PageSetup { sheet, setup } => WorkbookOp::SetPageSetup {
                sheet: *sheet,
                setup: setup.clone(),
            },
            CellEdit::TabColor { sheet, color } => WorkbookOp::SetTabColor {
                sheet: *sheet,
                color: color.clone(),
            },
            CellEdit::Charts { sheet, charts } => WorkbookOp::SetCharts {
                sheet: *sheet,
                charts: charts.clone(),
            },
            CellEdit::Shapes { sheet, shapes } => WorkbookOp::SetShapes {
                sheet: *sheet,
                shapes: shapes.clone(),
            },
            CellEdit::Controls { sheet, controls } => WorkbookOp::SetControls {
                sheet: *sheet,
                controls: controls.clone(),
            },
            CellEdit::Stacking { sheet, order } => WorkbookOp::SetStacking {
                sheet: *sheet,
                order: order.clone(),
            },
            CellEdit::Sparklines { sheet, groups } => WorkbookOp::SetSparklines {
                sheet: *sheet,
                groups: groups.clone(),
            },
            CellEdit::Styles(styles) => WorkbookOp::SetStyles(styles.clone()),
            CellEdit::AutoFilter { sheet, filter } => WorkbookOp::SetAutoFilter {
                sheet: *sheet,
                filter: filter.clone(),
            },
            CellEdit::Layout(edit) => WorkbookOp::EditSkinLayout(edit.clone()),
            CellEdit::View(part) => WorkbookOp::EditView(part.clone()),
            CellEdit::Watches { sheet, cells } => WorkbookOp::SetWatches { sheet: *sheet, cells: cells.clone() },
            CellEdit::Merges { sheet, areas } => WorkbookOp::SetMerges {
                sheet: *sheet,
                areas: areas.clone(),
            },
            CellEdit::Validations { sheet, rules } => WorkbookOp::SetValidations {
                sheet: *sheet,
                rules: rules.clone(),
            },
            CellEdit::Scenarios { sheet, records } => WorkbookOp::SetScenarios {
                sheet: *sheet,
                records: records.clone(),
            },
            CellEdit::ReviewLinks { sheet, links } => WorkbookOp::SetReviewLinks {
                sheet: *sheet,
                links: links.clone(),
            },
            CellEdit::ReviewNotes { sheet, notes } => WorkbookOp::SetReviewNotes {
                sheet: *sheet,
                notes: notes.clone(),
            },
            CellEdit::ConditionalRules { sheet, rules } => WorkbookOp::SetConditionalRules {
                sheet: *sheet,
                rules: rules.clone(),
            },
            CellEdit::Sheet(edit) => WorkbookOp::EditSheet(edit.clone()),
            CellEdit::AxisFormat(edit) => WorkbookOp::SetAxisFormat(edit.clone()),
            CellEdit::DefaultRowHeight { sheet, height } => WorkbookOp::SetDefaultRowHeight {
                sheet: *sheet,
                height: *height,
            },
            CellEdit::RowsHiddenByDefault { sheet, hidden } => WorkbookOp::SetRowsHiddenByDefault {
                sheet: *sheet,
                hidden: *hidden,
            },
            CellEdit::DefaultColumnWidth { sheet, width } => WorkbookOp::SetDefaultColumnWidth {
                sheet: *sheet,
                width: *width,
            },
            CellEdit::PaneLayout { sheet, layout } => WorkbookOp::SetPaneLayout {
                sheet: *sheet,
                layout: *layout,
            },
            CellEdit::FrozenPanes { sheet, panes } => WorkbookOp::SetFrozenPanes {
                sheet: *sheet,
                panes: *panes,
            },
            CellEdit::Set { at, input } => WorkbookOp::SetCell {
                at: *at,
                input: match input {
                    // Excel's cell writes make -0 and subnormal numbers 0 (NUM.SUBNORMAL.CELL-WRITE, NUM.NEGZERO.CELL).
                    CellInput::Number(number) if number.get() == 0.0 || number.get().is_subnormal() => {
                        CellInput::Number(FiniteNumber::new(0.0).expect("zero is finite"))
                    }
                    input => input.clone(),
                },
            },
            CellEdit::Clear { area } => WorkbookOp::Clear { area: *area },
            CellEdit::SetDataTable(table) => WorkbookOp::SetDataTable(*table),
            CellEdit::SetArray { array, formula } => WorkbookOp::SetArray {
                array: *array,
                input: CellInput::Formula(formula.clone()),
            },
            CellEdit::Axis(edit) => WorkbookOp::EditAxis(edit.clone()),
            CellEdit::SetFormat { at, format } => WorkbookOp::SetFormat {
                at: *at,
                format: format.clone(),
            },
            CellEdit::SetName {
                name,
                scope,
                formula,
            } => WorkbookOp::SetNameFormula {
                name: name.clone(),
                scope: *scope,
                formula: formula.clone(),
            },
            CellEdit::RestoreNames(names) => WorkbookOp::RestoreNames(names.clone()),
            CellEdit::SetIteration(settings) => WorkbookOp::SetIteration(settings.clone()),
        }
    }
}

/// Whether protection refuses inserting or deleting these whole rows or columns.
fn axis_edit_protected(host: &HostState, edit: AxisEdit) -> bool {
    let (first, last) = (edit.first(), edit.last());
    let (top, left, bottom, right) = match edit.axis() {
        calc_doc_model::Axis::Rows => (first, 1, last, calc_value::MAX_COLUMNS),
        calc_doc_model::Axis::Columns => (1, first, calc_value::MAX_ROWS, last),
    };
    let area = CellKey::new(edit.sheet(), top, left)
        .and_then(|first| calc_value::GridArea::new(first, CellKey::new(edit.sheet(), bottom, right)?));
    area.is_ok_and(|area| {
        let insert = edit.change() == calc_doc_model::AxisChange::Insert;
        host.protection_refuses(edit.sheet(), crate::ProtectedEdit::Shift { area, insert }).unwrap_or(true)
    })
}

/// A cell-editing command: its edits, applied in order as one transaction, and the authored
/// revision the caller prepared them against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostCommand {
    /// The authored revision against which these edits were prepared.
    pub base: AuthoredRevision,
    /// The edits in application order.
    pub edits: Vec<CellEdit>,
}

/// What a committed command published: the one authored revision it made and its dirty set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandReceipt {
    base: AuthoredRevision,
    revision: AuthoredRevision,
    changed_cells: Vec<CellKey>,
    cleared_areas: Vec<GridArea>,
    input_writes: Vec<GridArea>,
    pending: Vec<CellKey>,
    superseded_recalc: Option<CalcTick>,
}

impl CommandReceipt {
    /// The receipt of `first` and then this command as one.
    pub(crate) fn after(mut self, first: Self) -> Self {
        fn joined<T>(mut first: Vec<T>, second: Vec<T>) -> Vec<T> {
            first.extend(second);
            first
        }
        self.base = first.base;
        self.changed_cells = joined(first.changed_cells, self.changed_cells);
        self.cleared_areas = joined(first.cleared_areas, self.cleared_areas);
        self.input_writes = joined(first.input_writes, self.input_writes);
        self.superseded_recalc = first.superseded_recalc.or(self.superseded_recalc);
        self
    }

    /// Explicit authored cell writes, including same-value rewrites and clears of blanks.
    /// Formats, calculation results and workbook settings are not worksheet Change targets.
    pub fn input_writes(&self) -> &[GridArea] {
        &self.input_writes
    }
    /// The revision the command was based on.
    pub fn base(&self) -> AuthoredRevision {
        self.base
    }

    /// The authored revision the command made, which the engine state is also at.
    pub fn revision(&self) -> AuthoredRevision {
        self.revision
    }

    /// The cells whose input a set command changed, in the order of the cells (sheet ID, then row,
    /// then column). A cell set to the input it already held is not among them, and the cells a
    /// clear emptied are in [`CommandReceipt::cleared_areas`], not here.
    pub fn changed_cells(&self) -> &[CellKey] {
        &self.changed_cells
    }

    /// The cleared areas that emptied at least one cell holding an input, in command order.
    pub fn cleared_areas(&self) -> &[GridArea] {
        &self.cleared_areas
    }

    /// The formula cells whose results the next recalculation calculates from (the anchors of
    /// the engine's pending nodes after the commit), in the order of the cells: each formula the
    /// command added or replaced, each formula reading a changed cell, and each formula already
    /// pending before it. The formulas reading these are stale too; [`crate::project`] labels
    /// every stale result.
    pub fn pending(&self) -> &[CellKey] {
        &self.pending
    }

    /// The predecessor calculation. Its pure candidates are checked by the successor; only
    /// candidates whose read proofs still hold may be reused.
    pub fn superseded_recalc(&self) -> Option<CalcTick> {
        self.superseded_recalc
    }
}

/// Why [`dispatch`] committed nothing. The authored revision, the engine state and every cell are
/// as they were before the command.
#[derive(Debug, PartialEq, Eq)]
pub enum CommandError {
    /// The command holds no edit, so it would make no change to commit.
    NoEdits,
    /// The command was prepared against another revision than the current one.
    StaleBase {
        /// The base revision supplied with the command.
        command: AuthoredRevision,
        /// The workbook revision at dispatch.
        current: AuthoredRevision,
    },
    /// The document refused the batch (calc-doc's [`calc_doc::prepare_edit`]): a sheet the
    /// workbook does not hold, or a formula a save could not write.
    Document(EditError),
    /// Completing the command requires behaviour the host does not model yet.
    NotModelled {
        /// The operation the host cannot complete.
        what: &'static str,
        /// The open bead that owns the missing behaviour.
        owner: &'static str,
    },
    /// The layout cannot be saved without replacing unread metadata or a user name.
    LayoutSave(calc_doc::SaveRefusal),
    /// The engine refused the batch after the document prepared it.
    Engine(PrepareError),
    /// The batch adds formula cells and would leave `formula_cells` of them, more than the host's
    /// [`crate::HostOptions::formula_cell_budget`]; the node IDs the engine reserved for them are
    /// released.
    FormulaBudget {
        /// The number of formula cells the workbook would hold after the edit.
        formula_cells: usize,
        /// The maximum number of formula cells admitted by the host.
        budget: usize,
    },
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::NoEdits => f.write_str("the command holds no edit"),
            CommandError::StaleBase { command, current } => write!(
                f,
                "the command was prepared against revision {}, the workbook is at {}",
                command.get(),
                current.get()
            ),
            CommandError::LayoutSave(error) => write!(f, "the layout cannot be saved: {error}"),
            CommandError::Document(error) => write!(f, "the document refused the edit: {error}"),
            CommandError::NotModelled { what, owner } => {
                write!(f, "{what} is not modelled ({owner})")
            }
            CommandError::Engine(error) => write!(f, "the engine refused the edit: {error}"),
            CommandError::FormulaBudget {
                formula_cells,
                budget,
            } => write!(
                f,
                "the edit would leave {formula_cells} formula cells, more than the budget of {budget}"
            ),
        }
    }
}

impl std::error::Error for CommandError {}

/// Commits `command` to the workbook as one transaction, or refuses it with nothing changed.
///
/// 1. A command with no edit is refused, and so is a command based on another revision than the
///    current one.
/// 2. Its edits become one batch, in order, based on the current revision.
/// 3. The document's share is prepared ([`calc_doc::prepare_edit`]): the next revision, made
///    beside the current one, which stays as it is.
/// 4. The engine's share is prepared against the same base ([`calc_engine::prepare_edit`]): its
///    node changes and input seeds, with the IDs of the nodes it adds reserved.
/// 5. The reserved nodes are admitted against the host's formula-cell budget, and the receipt's
///    dirty set is reserved.
/// 6. Both are committed: the engine's change ([`calc_engine::commit_edit`], which returns no
///    error) and the adoption of the prepared revision. From here on nothing returns an error or
///    grows a host buffer past what step 5 reserved. The next owner step supersedes a running
///    recalculation from the previous revision. When the batch changed a cell's input or
///    formula (the engine staged a seed or a node change), the host records that the inputs
///    changed since the workbook was opened, which [`crate::project`] reads for file caches.
///
/// A refusal at steps 1 to 5 drops whatever was prepared; dropping the engine's change releases
/// its reserved node IDs.
///
/// ```
/// use std::sync::Arc;
/// use calc_host::value::CellKey;
/// use calc_host::{
///     CellEdit, CellInput, HostCommand, HostOptions, HostState, MemorySource, OpenPolicy,
///     blank_package, dispatch,
/// };
///
/// let mut host = HostState::open(
///     Arc::new(MemorySource::new(blank_package())),
///     &OpenPolicy::default(),
///     HostOptions::default(),
/// ).unwrap();
/// let base = host.revision();
/// let at = CellKey::new(host.sheets()[0].id(), 1, 1).unwrap();
/// let receipt = dispatch(&mut host, HostCommand {
///     base,
///     edits: vec![CellEdit::Set { at, input: CellInput::Logical(true) }],
/// }).unwrap();
/// assert_eq!(receipt.base(), base);
/// assert_eq!(receipt.revision(), host.revision());
/// assert_eq!(receipt.changed_cells(), &[at]);
/// ```
pub fn dispatch(
    host: &mut HostState,
    command: HostCommand,
) -> Result<CommandReceipt, CommandError> {
    dispatch_slice(host, command.base, &command.edits)
}

/// Commit a borrowed list of edits against the supplied authored revision.
///
/// Applies the same transaction and validation rules as [`dispatch`].
pub fn dispatch_slice(
    host: &mut HostState,
    base: AuthoredRevision,
    edits: &[CellEdit],
) -> Result<CommandReceipt, CommandError> {
    match stage_slice(host, base, edits, |_| {
        ControlFlow::<Infallible>::Continue(())
    })? {
        ControlFlow::Continue(receipt) => Ok(receipt),
        ControlFlow::Break(never) => match never {},
    }
}

/// Prepare a transaction and release the engine reservation on return.
pub(crate) fn preview_slice(
    host: &mut HostState,
    edits: &[CellEdit],
) -> Result<Arc<ModelRoot>, CommandError> {
    let base = host.revision();
    match stage_slice(host, base, edits, |model| ControlFlow::Break(model.clone()))? {
        ControlFlow::Break(model) => Ok(model),
        ControlFlow::Continue(_) => unreachable!("preview stops before installation"),
    }
}

/// A scratch host at the revision `insert` alone would make, and the sheet it adds there under the
/// identity the commit will give it.
pub(crate) fn with_inserted_sheet(
    host: &HostState,
    insert: &CellEdit,
) -> Result<(HostState, calc_value::SheetId), CommandError> {
    let refuse = |message: String| CommandError::Document(EditError::SheetOperation(message));
    let CellEdit::Sheet(
        calc_doc_model::SheetEdit::Insert { key, .. } | calc_doc_model::SheetEdit::InsertChartSheet { key, .. },
    ) = insert
    else {
        return Err(refuse("A new sheet begins with its insertion".to_owned()));
    };
    let sheet = match host.sheet_identities.get(key) {
        Some(&sheet) => sheet,
        None => host.sheet_ids.next_id().map_err(|error| refuse(error.to_string()))?,
    };
    let batch = OpBatch {
        base: host.model.revision(),
        operations: vec![insert.to_operation()],
    };
    let document = calc_doc::prepare_sheet_edit(
        &host.model,
        &batch,
        &calc_engine::ReferenceRewriter,
        &mut || sheet,
    )
    .map_err(CommandError::Document)?;
    let mut staged = host.isolated_at(document.into_model());
    // Redo of a copied sheet fills it again, under the protection it was given after the first commit.
    staged.sheet_protection_saves.remove(&sheet);
    staged.edit_ranges.remove(&sheet);
    Ok((staged, sheet))
}

/// The number formats cells have after a batch of edits.
pub(crate) struct FormatsAfter<'a> {
    host: &'a HostState,
    styles: &'a calc_doc_model::StyleTable,
    given: BTreeMap<CellKey, Option<u32>>,
}

impl<'a> FormatsAfter<'a> {
    pub(crate) fn new(host: &'a HostState, edits: &'a [CellEdit]) -> Self {
        let styles = edits.iter().rev().find_map(|edit| match edit {
            CellEdit::Styles(styles) => Some(styles.as_ref()),
            _ => None,
        });
        let given = edits.iter().filter_map(|edit| match edit {
            CellEdit::SetFormat { at, format } => Some((*at, *format)),
            _ => None,
        });
        Self { host, styles: styles.unwrap_or_else(|| host.styles().as_ref()), given: given.collect() }
    }

    pub(crate) fn number_format(&self, at: CellKey) -> Option<&str> {
        let style = self.host.cell_style_after(self.styles, self.given.get(&at).copied(), at);
        self.host.style_number_format(self.styles, style)
    }
}

/// Gives the numbers `edits` set the value they get under precision as displayed, when that is on, in the formats that
/// `before` and `edits` leave: what is committed, so that history commits it again whatever the setting is then. One
/// whose format rounds in no known way stays, and the commit refuses it.
pub(crate) fn as_displayed(host: &HostState, before: &[CellEdit], edits: &mut [CellEdit]) {
    use calc_doc_model::SheetEdit::{Insert, InsertChartSheet};
    // The cells of a copied sheet hold what their source displayed already.
    let copies = |edit: &CellEdit| matches!(edit, CellEdit::Sheet(Insert { .. } | InsertChartSheet { .. }));
    if !host.precision_as_displayed() || host.numbers_as_they_were || before.iter().chain(&*edits).any(copies) {
        return;
    }
    let all: Vec<CellEdit> = before.iter().chain(&*edits).cloned().collect();
    let formats = FormatsAfter::new(host, &all);
    for edit in edits {
        if let CellEdit::Set { at, input: CellInput::Number(number) } = edit
            && let Ok(rounded) = displayed_number(formats.number_format(*at), *number)
        {
            *number = rounded;
        }
    }
}

pub(crate) fn displayed_number(
    code: Option<&str>,
    value: calc_doc_model::FiniteNumber,
) -> Result<calc_doc_model::FiniteNumber, CommandError> {
    code
        .and_then(|code| calc_func::round_displayed_precision(value.get(), code))
        .and_then(calc_doc_model::FiniteNumber::new)
        .ok_or(CommandError::NotModelled {
            what: "PrecisionAsDisplayed for this cell number format",
            owner: "dc-oxh8w.64",
        })
}

/// Whether Excel leaves its volatile formulas as they are after an edit under automatic calculation (Excel 16.0.20729,
/// 113 actions of macros: calc-host-vba tests/fixtures/real-macros-6). A formula that reads the format itself, as CELL
/// does, is pending after the edit and calculates anyway.
fn changes_only_looks(before: &ModelRoot, op: &WorkbookOp) -> bool {
    let definitions = before.definitions();
    // A criterion calculates also where every row meets it (engine case cw-rowpass-all).
    let arrows_alone = |filter: Option<&calc_doc_model::AutoFilter>| filter.is_none_or(calc_doc_model::AutoFilter::arrows_alone);
    match op {
        WorkbookOp::SetAxisFormat(edit) if edit.axis() == calc_doc_model::Axis::Rows => {
            let row = definitions.axis_layouts().get(edit.sheet(), edit.axis(), edit.index());
            row.hidden() == edit.format().hidden() && row.collapsed() == edit.format().collapsed() && edit.summary_after().is_none()
        }
        // The other settings of a page calculate, a page break doesn't.
        WorkbookOp::SetPageSetup { sheet, setup } => {
            let mut now = definitions.page_setup(*sheet);
            now.row_breaks.clone_from(&setup.row_breaks);
            now.column_breaks.clone_from(&setup.column_breaks);
            now == *setup
        }
        WorkbookOp::SetAutoFilter { sheet, filter } => arrows_alone(definitions.auto_filter(*sheet)) && arrows_alone(filter.as_ref()),
        WorkbookOp::SetTables(next) => {
            let now = definitions.tables();
            calc_engine::same_table_bindings(now, next) && now.iter().chain(next).all(|table| arrows_alone(table.filter.as_ref()))
        }
        WorkbookOp::RestoreNames(names) => names.iter().all(|name| {
            let mut shown = name.clone();
            for record in &mut shown.records {
                record.definition.hidden = !record.definition.hidden;
            }
            !definitions.name_table().restoration_changes(&shown)
        }),
        _ => matches!(
            op,
            WorkbookOp::SetStyles(_)
                | WorkbookOp::SetFormat { .. }
                | WorkbookOp::SetAxisFormat(_)
                | WorkbookOp::SetDefaultColumnWidth { .. }
                | WorkbookOp::SetTabColor { .. }
                | WorkbookOp::SetShapes { .. }
                | WorkbookOp::SetCharts { .. }
                | WorkbookOp::SetReviewNotes { .. }
                | WorkbookOp::SetReviewLinks { .. }
                | WorkbookOp::SetValidations { .. }
                | WorkbookOp::SetConditionalRules { .. }
                | WorkbookOp::SetFrozenPanes { .. }
                | WorkbookOp::SetPaneLayout { .. }
                | WorkbookOp::EditSkinLayout(_)
                | WorkbookOp::EditView(_)
                | WorkbookOp::EditSheet(calc_doc_model::SheetEdit::SetVisibility { .. })
        ),
    }
}

/// The most conditional rules, or validation rules, that one worksheet takes from a command. Excel names no limit.
pub(crate) const MOST_RULES: usize = 65_536;

fn stage_slice<T>(
    host: &mut HostState,
    base: AuthoredRevision,
    edits: &[CellEdit],
    prepared: impl FnOnce(&Arc<ModelRoot>) -> ControlFlow<T>,
) -> Result<ControlFlow<T, CommandReceipt>, CommandError> {
    if edits.is_empty() {
        return Err(CommandError::NoEdits);
    }
    let current = host.model.revision();
    if base != current {
        return Err(CommandError::StaleBase {
            command: base,
            current,
        });
    }
    let mut batch = OpBatch {
        base,
        operations: edits.iter().map(CellEdit::to_operation).collect(),
    };
    // A batch that inserts a sheet and fills it (a copied sheet, dc-e0v7r.1): what follows the insertion
    // is staged on a revision that holds the empty sheet, so each check below finds that sheet there. A
    // single entry with view parts keeps the shorter route.
    let filled = if matches!(
        batch.operations.first(),
        Some(WorkbookOp::EditSheet(
            calc_doc_model::SheetEdit::Insert { .. } | calc_doc_model::SheetEdit::InsertChartSheet { .. },
        ))
    ) && batch.operations[1..].iter().any(|op| {
        !matches!(op, WorkbookOp::SetCell { .. } | WorkbookOp::SetArray { .. } | WorkbookOp::EditView(_))
    }) {
        let (mut staged, added) = with_inserted_sheet(host, &edits[0])?;
        // The sheet's visibility changes nothing the other edits are checked against.
        let contents: Vec<CellEdit> = edits[1..]
            .iter()
            .filter(|edit| {
                !matches!(edit, CellEdit::Sheet(calc_doc_model::SheetEdit::SetVisibility { sheet, .. }) if *sheet == added)
            })
            .cloned()
            .collect();
        if !contents.is_empty() {
            preview_slice(&mut staged, &contents)?;
        }
        Some(staged)
    } else {
        None
    };
    // A formula that names the sheet its own batch inserts reads that sheet.
    let named = match (&filled, edits) {
        (None, [insert @ CellEdit::Sheet(calc_doc_model::SheetEdit::Insert { .. }), rest @ ..])
            if rest.iter().any(|edit| {
                matches!(
                    edit,
                    CellEdit::Set { input: CellInput::Formula(_), .. } | CellEdit::SetArray { .. }
                )
            }) =>
        {
            Some(with_inserted_sheet(host, insert)?.0)
        }
        _ => None,
    };
    let formulas_in = filled.as_ref().or(named.as_ref()).map_or(&host.model, |staged| &staged.model);
    // A formula set into a cell (typed, pasted, filled or written by a macro) whose qualifier
    // names a sheet the workbook does not hold keeps that qualifier unbound: Excel reads it as
    // another workbook's sheet, so a sheet of that name added later does not bind it (dc-s2nf4).
    for operation in &mut batch.operations {
        let (at, formula) = match operation {
            WorkbookOp::SetCell {
                at,
                input: CellInput::Formula(formula),
            } => (*at, formula),
            WorkbookOp::SetArray {
                array,
                input: CellInput::Formula(formula),
            } => (array.area().first(), formula),
            _ => continue,
        };
        let names = calc_engine::unbound_sheet_names(formulas_in, at, formula);
        if !names.is_empty() {
            *formula = formula.clone().with_unbound_sheets(names);
        }
    }
    // The cells of a copied sheet hold what their source displayed already.
    if host.precision_as_displayed() && filled.is_none() && !host.numbers_as_they_were {
        let formats = FormatsAfter::new(host, edits);
        for operation in &mut batch.operations {
            if let WorkbookOp::SetCell {
                at,
                input: CellInput::Number(number),
            } = operation
            {
                *number = displayed_number(formats.number_format(*at), *number)?;
            }
        }
    }

    let filling = if filled.is_some() {
        batch.operations.split_off(1)
    } else {
        Vec::new()
    };

    // Presentation history shares the authored root, while an active calculation keeps its
    // model revision and continues to read the same worksheet data.
    if batch
        .operations
        .iter()
        .all(|op| matches!(op, WorkbookOp::EditView(_)))
    {
        let document =
            calc_doc::prepare_edit(&host.model, &batch).map_err(CommandError::Document)?;
        if let ControlFlow::Break(value) = prepared(document.model()) {
            return Ok(ControlFlow::Break(value));
        }
        host.install_skin_revision(document.into_model());
        return Ok(ControlFlow::Continue(CommandReceipt {
            base,
            revision: base,
            changed_cells: Vec::new(),
            cleared_areas: Vec::new(),
            input_writes: Vec::new(),
            pending: Vec::new(),
            superseded_recalc: None,
        }));
    }

    // Under automatic calculation Excel calculates its volatile formulas after an entry, not after such an edit.
    // Under precision as displayed a format calculates them too, of any cell (engine case showspill-looks).
    let formats = batch.operations.iter().any(|op| matches!(op, WorkbookOp::SetStyles(_) | WorkbookOp::SetFormat { .. }));
    let only_looks = !(formats && host.precision_as_displayed())
        && batch.operations.iter().all(|op| changes_only_looks(&host.model, op));
    let pivot_change = batch
        .operations
        .iter()
        .any(|op| matches!(op, WorkbookOp::SetPivots(_)));
    let refuse = |message: &str| {
        CommandError::Document(EditError::SheetOperation(format!("{message} (dc-8wp)")))
    };
    // Clearing all of a pivot's output, with its report filters, removes the pivot; its cache stays (m5
    // out-clear-all, out-clear-pivot-table).
    let current_pivots = host.model.definitions().pivots().clone();
    let removed: Vec<String> = if pivot_change {
        Vec::new()
    } else {
        crate::pivot::cleared_outputs(
            &current_pivots,
            batch.operations.iter().filter_map(|op| match op {
                WorkbookOp::Clear { area } => Some(*area),
                _ => None,
            }),
        )
    };
    if !pivot_change {
        let kept = || {
            current_pivots
                .tables()
                .filter(|t| !removed.contains(&t.part))
        };
        for op in &batch.operations {
            let touched = match op {
                WorkbookOp::SetCell { at, .. } => {
                    if let Some(table) = kept().find(|t| t.area.contains(*at)) {
                        if crate::pivot::in_data_body(table, *at) {
                            // Excel's refusal of a value typed into a data cell (m5 out-set-data-cell).
                            return Err(CommandError::Document(EditError::SheetOperation(
                                "We can't change this part of the PivotTable.".into(),
                            )));
                        }
                        true
                    } else {
                        false
                    }
                }
                WorkbookOp::Clear { area } => kept().any(|t| t.area.intersection(*area).is_some()),
                WorkbookOp::SetArray { array, .. } => {
                    kept().any(|t| t.area.intersection(array.area()).is_some())
                }
                WorkbookOp::SetDataTable(table) => {
                    kept().any(|t| t.area.intersection(table.area()).is_some())
                }
                _ => false,
            };
            if touched {
                return Err(refuse(
                    "Pivot output is owned by its table; edit its source data and refresh",
                ));
            }
        }
    }
    if !removed.is_empty() {
        let mut next = (*current_pivots).clone();
        for tables in next.sheets.values_mut() {
            tables.tables.retain(|t| !removed.contains(&t.part));
        }
        batch
            .operations
            .push(WorkbookOp::SetPivots(std::sync::Arc::new(next)));
    }
    for op in &batch.operations {
        if let WorkbookOp::SetDataModel(next) = op {
            let Some(current) = host.model.definitions().data_model() else {
                return Err(refuse("No data model to refresh"));
            };
            let mut expected = (**current).clone();
            expected.snapshot = next.snapshot.clone();
            if !host
                .admitted_model_snapshots
                .borrow()
                .iter()
                .filter_map(std::sync::Weak::upgrade)
                .any(|model| model.snapshot == next.snapshot)
                || expected != **next
                || next.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot.tables.iter().any(|table| {
                        table
                            .rows
                            .iter()
                            .any(|row| row.len() != table.columns.len())
                    })
                })
            {
                return Err(refuse("Invalid data model snapshot"));
            }
        }
    }
    let next_model = batch
        .operations
        .iter()
        .rev()
        .find_map(|op| match op {
            WorkbookOp::SetDataModel(model) => Some(model.as_ref()),
            _ => None,
        })
        .or_else(|| host.model.definitions().data_model().map(Arc::as_ref));
    let numeric = host.recalc_context().numeric;
    for op in &batch.operations {
        if let WorkbookOp::SetPivots(state) = op {
            for (id, cache) in &state.caches.caches {
                if let Some(snapshot) = cache.snapshot.as_deref() {
                    let previous = host.model.definitions().pivots()
                        .caches
                        .caches
                        .get(id)
                        .and_then(|cache| cache.snapshot.as_deref());
                    if !calc_engine::pivot::valid_model_snapshot(
                        snapshot,
                        next_model,
                        previous,
                        Some(&numeric),
                    ) {
                        return Err(refuse("Invalid model-pivot snapshot"));
                    }
                }
            }
            host.loaded
                .check_pivot_state(state)
                .map_err(|e| refuse(&e.to_string()))?;
        }
    }
    let transformed_scope = if batch
        .operations
        .iter()
        .any(|op| matches!(op, WorkbookOp::EditAxis(_) | WorkbookOp::EditSheet(_)))
    {
        active_scope(host).map(|mut scope| {
            for op in &batch.operations {
                match op {
                    WorkbookOp::EditAxis(edit) => scope = axis_scope(scope, *edit),
                    WorkbookOp::EditSheet(calc_doc_model::SheetEdit::Remove { sheet }) => {
                        scope =
                            scope.transformed(&calc_fml::reference::StructuralEdit::RemoveSheet {
                                sheet: *sheet,
                                order: Vec::new(),
                            })
                    }
                    _ => {}
                }
            }
            scope
        })
    } else {
        None
    };

    host.loaded
        .check_layout_save(&batch.operations)
        .map_err(CommandError::LayoutSave)?;
    let axis_edits: Vec<AxisEdit> = batch
        .operations
        .iter()
        .filter_map(|op| match op {
            WorkbookOp::EditAxis(edit) => Some(*edit),
            _ => None,
        })
        .collect();
    let mut outline_layouts = std::borrow::Cow::Borrowed(host.model.definitions().axis_layouts());
    let mut filter_areas = host
        .model
        .definitions()
        .auto_filters()
        .map(|(s, f)| (s, f.area))
        .collect::<std::collections::BTreeMap<_, _>>();
    for edit in &axis_edits {
        // A program's Insert or Delete has met Range.Insert/Delete's protection rule (guard_shift) already.
        if host.editor() == crate::Editor::Person && axis_edit_protected(host, *edit) {
            return Err(CommandError::Document(EditError::SheetOperation(
                "You cannot use this command on a protected sheet. To use this command, you must first unprotect the \
                 sheet (Review tab, Protect group, Unprotect Sheet button). You may be prompted for a password."
                    .into(),
            )));
        }
        if host.model.definitions().scenarios(edit.sheet()).is_some() {
            return Err(CommandError::NotModelled {
                what: "Moving native Excel scenarios",
                owner: "dc-zh096",
            });
        }
        if crate::review::has_sorted_imported_notes(host, edit.sheet()) {
            return Err(CommandError::Document(EditError::SheetOperation(
                "Row or column edits with sorted notes are not modelled (dc-971p); save and reopen first; nothing changed"
                    .into(),
            )));
        }
    }
    for edit in &axis_edits {
        if host
            .loaded
            .sheet(edit.sheet())
            .is_some_and(|s| s.geometry().outline_unsupported)
        {
            return Err(CommandError::Document(EditError::SheetOperation(
                "Structural edits of imported outline metadata are not modelled (dc-971p); nothing changed"
                    .into(),
            )));
        }
        let next_outlines = outline_layouts.moved(*edit);
        let next_groups = next_outlines.outline_groups(edit.sheet(), edit.axis());
        if next_groups
            .iter()
            .any(|g| g.summary < 1 || g.summary > edit.axis().size())
        {
            return Err(CommandError::Document(EditError::SheetOperation(
                "This edit moves an outline summary outside the worksheet (dc-971p); nothing changed"
                    .into(),
            )));
        }
        for group in outline_layouts
            .outline_groups(edit.sheet(), edit.axis())
            .into_iter()
            .filter(|g| g.collapsed)
        {
            if let Some((first, mut last)) =
                calc_doc_model::moved_run(*edit, group.first, group.last)
            {
                if edit.change() == calc_doc_model::AxisChange::Insert
                    && edit.first() == group.last + 1
                {
                    last = last.saturating_add(edit.count()).min(edit.axis().size());
                }
                if !next_groups.iter().any(|g| {
                    g.first == first && g.last == last && g.level == group.level && g.collapsed
                }) {
                    return Err(CommandError::Document(EditError::SheetOperation(
                        "This edit merges or clips collapsed outline groups (dc-971p); expand them first; nothing changed"
                            .into(),
                    )));
                }
            }
        }
        outline_layouts = std::borrow::Cow::Owned(next_outlines);
        if edit.axis() == calc_doc_model::Axis::Rows
            && host
                .model
                .definitions()
                .auto_filter(edit.sheet())
                .is_some_and(|f| {
                    f.unsupported
                        && host
                            .model
                            .definitions()
                            .axis_layouts()
                            .bands(edit.sheet(), calc_doc_model::Axis::Rows)
                            .any(|(r, v)| {
                                r > f.area.first().row() && r <= f.area.last().row() && v.hidden()
                            })
                })
        {
            return Err(CommandError::Document(EditError::SheetOperation(
                "Row edits with independent manual hiding in an imported filter are not modelled (dc-971p); nothing changed"
                    .into(),
            )));
        }
        if let Some(area) = filter_areas.get(&edit.sheet()).copied() {
            if edit.axis() == calc_doc_model::Axis::Rows
                && edit.change() == calc_doc_model::AxisChange::Delete
                && edit.first() <= area.first().row()
                && edit.last() >= area.first().row()
            {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Remove AutoFilter before deleting its header (dc-971p); nothing changed"
                        .into(),
                )));
            }
            let next = calc_doc_model::moved_area(*edit, area).ok_or_else(|| {
                CommandError::Document(EditError::SheetOperation(
                    "Remove AutoFilter before deleting or moving its entire range outside the grid (dc-971p); nothing changed"
                        .into(),
                ))
            })?;
            filter_areas.insert(edit.sheet(), next);
        }
    }
    for edit in &axis_edits {
        if host
            .model
            .definitions()
            .review_notes(edit.sheet())
            .iter()
            .any(|n| {
                n.source.as_ref().is_some_and(|source| {
                    host.loaded
                        .sheets()
                        .iter()
                        .filter(|s| {
                            s.review().notes.iter().any(|n| {
                                n.source
                                    .as_ref()
                                    .is_some_and(|other| other.part() == source.part())
                            })
                        })
                        .count()
                        > 1
                })
            })
        {
            return Err(CommandError::Document(EditError::SheetOperation(
                "Structural edits with shared review parts are unavailable (dc-971p); nothing changed"
                    .into(),
            )));
        }
    }
    for edit in &axis_edits {
        if let Some(view) = host.sheet_view(edit.sheet())
            && let Some(p) = view.frozen
        {
            let origin = if edit.axis() == calc_doc_model::Axis::Rows {
                view.top_left.unwrap_or((1, 1)).0
            } else {
                view.top_left.unwrap_or((1, 1)).1
            };
            let count = if edit.axis() == calc_doc_model::Axis::Rows {
                p.rows()
            } else {
                p.columns()
            };
            if origin > 1
                && count > 0
                && edit.first() <= origin.saturating_add(count).saturating_sub(1)
            {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Unfreeze this imported view before inserting or deleting these bands (dc-971p.16)"
                        .into(),
                )));
            }
        }
    }
    for op in &batch.operations {
        if let WorkbookOp::SetAxisFormat(edit) = op {
            if edit.axis() == calc_doc_model::Axis::Rows
                && host.model.definitions().tables().iter().any(|t| {
                    t.sheet == edit.sheet()
                        && t.filter.as_ref().is_some_and(|f| {
                            f.unsupported
                                && edit.index() > f.area.first().row()
                                && edit.index() <= f.area.last().row()
                        })
                })
            {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Row visibility with this imported table filter is not modelled (dc-971p); nothing changed"
                        .into(),
                )));
            }
        }
    }
    // What undo and redo bring back stood in the workbook once.
    if !host.replaying {
        crate::tables::validate_cells(host, &batch)
            .map_err(|s| CommandError::Document(EditError::SheetOperation(s)))?;
    }
    for op in &batch.operations {
        if let WorkbookOp::SetTables(tables) = op {
            crate::tables::validate(host, tables, &crate::tables::proposed_merges(&batch.operations))
                .map_err(|s| CommandError::Document(EditError::SheetOperation(s)))?;
        }
        if let WorkbookOp::SetValidations { sheet, rules } = op {
            let invalid = host.model.sheet_by_id(*sheet).is_none()
                || host.loaded.sheet(*sheet).is_some_and(|s| s.is_macro_sheet())
                || !host.edited_by_a_program() && host.sheet_edit_refused(*sheet)
                || rules.len() > MOST_RULES
                || rules.iter().any(|rule| {
                    rule.areas.is_empty()
                        || rule.areas.iter().any(|&(t, l, b, r)| {
                            let (Ok(first), Ok(last)) =
                                (CellKey::new(*sheet, t, l), CellKey::new(*sheet, b, r))
                            else {
                                return true;
                            };
                            calc_value::GridArea::new(first, last).is_err() || t > b || l > r
                        })
                        || rule.source.as_ref().is_some_and(|source| {
                            // A rule that DNA Calc can write anew may change in every way. Any other keeps what the
                            // file says, but for its cells and formulas.
                            !host
                                .loaded
                                .sheets()
                                .iter()
                                .flat_map(|s| s.validations())
                                .any(|old| {
                                    if old.source.as_ref() == Some(source) && crate::validation_editable(old) {
                                        // A rule between two limits keeps both.
                                        return old.formula2.is_none() || rule.formula2.is_some() || old.operator != rule.operator || old.kind != rule.kind;
                                    }
                                    if old.source.as_ref() != Some(source)
                                        || old.formula1.is_some() != rule.formula1.is_some()
                                        || old.formula2.is_some() != rule.formula2.is_some()
                                    {
                                        return false;
                                    }
                                    let mut expected = old.clone();
                                    expected.authored_copy = rule.authored_copy;
                                    expected.areas = rule.areas.clone();
                                    expected.formula1 = rule.formula1.clone();
                                    expected.formula2 = rule.formula2.clone();
                                    &expected == rule
                                })
                        })
                });
            if invalid {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Validation edits need valid ranges on an editable sheet and must retain imported alert attributes (dc-971p)"
                        .into(),
                )));
            }
        }
    }
    for op in &batch.operations {
        if let WorkbookOp::SetPageSetup { sheet, setup } = op {
            if host.model.sheet_by_id(*sheet).is_none()
                || host.loaded.sheet(*sheet).is_some_and(|s| s.is_macro_sheet())
                || !host.edited_by_a_program() && host.sheet_edit_refused(*sheet)
            {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Page setup needs an editable worksheet (dc-971p)".into(),
                )));
            }
            host.loaded
                .check_page_setup(*sheet, crate::chart::is_chart_sheet(host, *sheet), &host.model.definitions().page_setup(*sheet), setup)
                .map_err(|e| CommandError::Document(EditError::SheetOperation(e.to_string())))?;
        }
        if let WorkbookOp::SetTabColor { sheet, .. } = op {
            let refusal = if host.model.sheet_by_id(*sheet).is_none() {
                Some("The sheet is unavailable")
            } else if host.structure_protected() {
                // Protection of the sheet itself does not refuse it (measured in Excel, dc-e0v7r.2).
                Some("Workbook structure is protected")
            } else if host.loaded.sheet(*sheet).is_some_and(|s| s.is_macro_sheet()) {
                Some("The tab color of a macro sheet cannot be saved (dc-e0v7r.2)")
            } else {
                None
            };
            if let Some(reason) = refusal {
                return Err(CommandError::Document(EditError::SheetOperation(reason.into())));
            }
        }
        if let WorkbookOp::SetCharts { sheet, charts } = op {
            // A sheet added in this session has no loaded record; a save writes its drawing part too.
            if host.model.sheet_by_id(*sheet).is_none()
                || host.loaded.sheet(*sheet).is_some_and(|s| s.is_macro_sheet())
                || host.objects_are_protected(*sheet)
            {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Chart editing requires an editable worksheet (dc-zjsg)".into(),
                )));
            }
            let mut parts = std::collections::BTreeSet::new();
            for chart in charts.iter().chain(
                host.model
                    .definitions()
                    .all_charts()
                    // A chart moved between sheets by one batch (`Chart.Location`) is on the sheet that receives it.
                    .filter(|(s, _)| {
                        s != sheet
                            && !batch.operations.iter().any(|o| matches!(o, WorkbookOp::SetCharts { sheet: other, .. } if other == s))
                    })
                    .flat_map(|(_, cs)| cs),
            ) {
                if !parts.insert(chart.part.as_str()) {
                    return Err(CommandError::Document(EditError::SheetOperation(
                        "Chart frames need distinct part identities (dc-zjsg)".into(),
                    )));
                }
            }
            host.loaded
                .check_chart_set_on(
                    *sheet,
                    charts,
                    host.model
                        .sheet_by_id(*sheet)
                        .is_some_and(|s| s.kind() == calc_doc_model::SheetKind::Chart),
                )
                .map_err(|e| CommandError::Document(EditError::SheetOperation(e.to_string())))?;
        }
        if let WorkbookOp::SetReviewLinks { sheet, links } = op {
            if host.loaded.sheet(*sheet).is_some_and(|s| s.is_macro_sheet())
                // What a macro may change of links depends on the member (automation/range_rules.rs).
                || !host.edited_by_a_program() && host.protection_refuses(*sheet, crate::ProtectedEdit::Links).unwrap_or(true)
            {
                return Err(CommandError::Document(EditError::SheetOperation(
                    "Hyperlinks require an editable worksheet (dc-971p)".into(),
                )));
            }
            host.loaded
                .check_sorted_links(host.model(), *sheet, links)
                .map_err(|e| CommandError::Document(EditError::SheetOperation(e.to_string())))?;
        }
    }
    if batch
        .operations
        .iter()
        .any(|op| matches!(op, WorkbookOp::SetReviewNotes { .. }))
    {
        crate::review::validate_batch(host, &batch)
            .map_err(|message| CommandError::Document(EditError::SheetOperation(message)))?;
    }
    for op in &batch.operations {
        if let WorkbookOp::SetConditionalRules { sheet, rules } = op {
            let read = |rule: &calc_doc_model::ConditionalRuleSource| calc_doc::conditional_rule(rule).err();
            let refused = if host.loaded.sheet(*sheet).is_some_and(|s| s.conditional_formats().iter().any(|b| b.unread_container)) {
                Some("the worksheet's file has rules that were not read".to_owned())
            } else if host.loaded.sheet(*sheet).is_some_and(|s| s.is_macro_sheet())
                || !host.edited_by_a_program() && host.protection_refuses(*sheet, crate::ProtectedEdit::Format).unwrap_or(true)
            {
                Some("the worksheet cannot be edited".to_owned())
            } else if rules.len() > MOST_RULES {
                Some(format!("{} rules, more than 65,536", rules.len()))
            } else if rules.iter().any(|r| r.areas.is_empty() || r.areas.iter().any(|a| a.sheet() != *sheet)) {
                Some("a rule without cells of the worksheet".to_owned())
            } else if rules.iter().any(|r| r.priority < 1) {
                Some("a rule with a priority below 1".to_owned())
            } else {
                rules.iter().find_map(read)
            };
            if let Some(reason) = refused {
                return Err(CommandError::Document(EditError::SheetOperation(format!("Conditional rules: {reason} (dc-971p)"))));
            }
        }
    }
    if batch
        .operations
        .iter()
        .any(|op| matches!(op, WorkbookOp::EditAxis(_)))
        && (host
            .loaded
            .sheets()
            .iter()
            .any(|s| s.conditional_formats().iter().any(|b| b.unread_container))
            || host
                .model
                .definitions()
                .all_conditional_rules()
                .flat_map(|(_, r)| r)
                .any(|source| {
                    calc_doc::conditional_rule(source).is_ok_and(|r| r.has_unheld_extension())
                }))
    {
        return Err(CommandError::Document(EditError::SheetOperation(
            "Axis edits with extension-backed conditional rules are unavailable (dc-971p); nothing changed"
                .into(),
        )));
    }
    batch.operations.extend(filling);
    let filled = host.model.calculated_cells_of_new_rows(&axis_edits, &calc_engine::ReferenceRewriter);
    batch.operations.splice(axis_edits.len()..axis_edits.len(), filled.into_iter()
        .map(|(at, formula)| WorkbookOp::SetCell { at, input: CellInput::Formula(formula) }));
    let sheet_edit = batch.operations.iter().find_map(|op| match op {
        WorkbookOp::EditSheet(edit) => Some(edit),
        _ => None,
    });
    let initializes_sheet = batch.operations.len() > 1
        && matches!(
            batch.operations.first(),
            Some(WorkbookOp::EditSheet(
                calc_doc_model::SheetEdit::Insert { .. } | calc_doc_model::SheetEdit::InsertChartSheet { .. }
            ))
        );
    let accompanied = calc_doc::accompanies_sheet(&batch);
    let names_go = accompanied && batch.operations.iter().any(|op| !matches!(op, WorkbookOp::EditView(_) | WorkbookOp::EditSheet(_)));
    // The sheet's own operation comes last, and the engine stages that one.
    let vacates_sheet = accompanied || calc_doc::vacates_chart_sheet(&host.model, &batch);
    let mut next_identity = None;
    let mut inserted = None;
    let document = if let Some(edit) = sheet_edit {
        if batch.operations.len() != 1 && !initializes_sheet && !vacates_sheet {
            return Err(CommandError::Document(EditError::SheetOperation("Submit one worksheet operation per command".to_owned())));
        }
        if host.structure_protected() {
            return Err(CommandError::Document(EditError::SheetOperation("Workbook structure is protected".to_owned())));
        }
        if let calc_doc_model::SheetEdit::Rename { sheet, .. } | calc_doc_model::SheetEdit::Remove { sheet } = edit {
            // Rules, tables, charts and layout blocks that other sheets own follow a rename or removal
            // (dc-1nbp.17): their formulas and series are rewritten with the cells'. What stays
            // refused is what the save cannot rewrite: extension-backed rules, unread charts, charts
            // authored since the load, and (for a removal) objects that live on the removed sheet.
            let is_remove = matches!(edit, calc_doc_model::SheetEdit::Remove { .. });
            // In a macro-enabled workbook the sheet's code module stays in the VBA project. Excel opens and saves such a
            // workbook as usual, with the module without a sheet (docs/plan/windows-evidence/ww22, dc-2g5fn).
            if let Some(cause) = keeps_the_sheet_name(host, *sheet, is_remove) {
                return Err(CommandError::Document(EditError::SheetOperation(format!(
                    "{} (dc-971p); nothing changed",
                    cause
                ))));
            }
        }
        let identity = if let calc_doc_model::SheetEdit::Insert { key, .. } | calc_doc_model::SheetEdit::InsertChartSheet { key, .. } = edit {
            let identity = match host.sheet_identities.get(key) {
                Some(&id) => id,
                None => {
                    let id = host.sheet_ids.next_id().map_err(|error| {
                        CommandError::Document(EditError::SheetOperation(error.to_string()))
                    })?;
                    next_identity = Some((*key, id));
                    id
                }
            };
            inserted = Some(identity);
            Some(identity)
        } else { None };
        calc_doc::prepare_sheet_edit(&host.model, &batch, &calc_engine::ReferenceRewriter,
            &mut || identity.expect("only an insertion issues a sheet"))
    } else if axis_edits.is_empty() {
        calc_doc::prepare_edit(&host.model, &batch)
    } else {
        calc_doc::prepare_structural_edit(&host.model, &batch, &calc_engine::ReferenceRewriter)
    }
    .map_err(CommandError::Document)?;

    let formula_cells_before = host.engine.node_count();
    let pending_before = host.engine.pending().count();
    // The structural edit invalidates bindings. After installing the whole authored root,
    // rebuild against it so its first cells bind on the new worksheet at the same revision.
    // The engine stages only the structural part of a batch that also fills the worksheet.
    let fills_rows = !axis_edits.is_empty() && axis_edits.len() < batch.operations.len();
    let moved_first = if initializes_sheet { 1 } else { axis_edits.len() };
    let insertion = (initializes_sheet || fills_rows).then(|| &batch.operations[..moved_first])
        .or_else(|| vacates_sheet.then(|| &batch.operations[batch.operations.len() - 1..]))
        .map(|operations| OpBatch { base, operations: operations.to_vec() });
    // Under precision as displayed a cell whose number format stays, as General assigned to one that has it, keeps
    // its value (engine case ms-showspill-general).
    let shown_anew: BTreeSet<CellKey> = if host.precision_as_displayed() && formats {
        let after = FormatsAfter::new(host, edits);
        let anchors = host.engine.nodes().map(FormulaNode::anchor);
        anchors.filter(|at| after.number_format(*at) != host.number_format(*at)).collect()
    } else {
        BTreeSet::new()
    };
    let engine = calc_engine::prepare_edit_showing(
        &mut host.engine,
        &host.model,
        insertion.as_ref().unwrap_or(&batch),
        &|at| shown_anew.contains(&at),
    )
    .map_err(CommandError::Engine)?;

    let table_filter_changed = batch.operations.iter().any(|op| match op {
        WorkbookOp::SetTables(next) => {
            let old = host.model.definitions().tables();
            old.iter().zip(next).any(|(a, b)| a.filter != b.filter)
        }
        _ => false,
    });
    // A filter alone is none of what formulas are bound to: only the readers of its rows are calculated (Excel
    // 16.0.20729, engine cases ms-filterscope-table and filterhide-table-before).
    let tables_changed = batch.operations.iter().any(|op| match op {
        WorkbookOp::SetTables(next) => {
            let old = host.model.definitions().tables();
            old.len() != next.len()
                || old.iter().zip(next).any(|(a, b)| {
                    a.name != b.name
                        || a.display_name != b.display_name
                        || a.sheet != b.sheet
                        || a.area != b.area
                        || a.header_rows != b.header_rows
                        || a.totals_rows != b.totals_rows
                        || a.columns != b.columns
                })
        }
        _ => false,
    });
    let facts_changed = batch.operations.iter().any(|op| {
        matches!(
            op,
            WorkbookOp::SetAxisFormat(_)
                | WorkbookOp::SetDefaultRowHeight { .. }
                | WorkbookOp::SetRowsHiddenByDefault { .. }
                | WorkbookOp::SetDefaultColumnWidth { .. }
                | WorkbookOp::SetAutoFilter { .. }
        )
    });
    // A cell rewritten with its own literal changes no input; its readers are still pending.
    let changes_inputs = tables_changed
        || table_filter_changed
        || facts_changed
        || engine
            .seeds()
            .iter()
            .any(|seed| !matches!(seed, InputSeed::Rewrite { .. }))
        || !engine.node_changes().is_empty();
    let (mut added, mut replaced, mut removed) = (0usize, 0usize, 0usize);
    for change in engine.node_changes() {
        match change {
            NodeChange::Added { .. } => added += 1,
            NodeChange::Replaced { .. } => replaced += 1,
            NodeChange::Removed { .. } => removed += 1,
        }
    }
    let initialized = inserted.filter(|_| initializes_sheet);
    if let Some(sheet) = initialized {
        added += document
            .model()
            .sheet_cells(sheet)
            .into_iter()
            .flatten()
            .filter(|(_, input)| matches!(input, CellInput::Formula(_)))
            .count();
    }
    let formula_cells = formula_cells_before - removed + added;
    if let Some(budget) = host.options.formula_cell_budget
        && added > removed
        && formula_cells > budget
    {
        return Err(CommandError::FormulaBudget {
            formula_cells,
            budget,
        });
    }

    if let ControlFlow::Break(value) = prepared(document.model()) {
        return Ok(ControlFlow::Break(value));
    }
    if host.guarded_code && !only_looks {
        host.formula_policy.borrow_mut().limit();
    }
    if let Some((key, identity)) = next_identity {
        assert_eq!(host.sheet_ids.issue(), Ok(identity));
        host.sheet_identities.insert(key, identity);
    }

    let mut changed_cells = Vec::new();
    let mut cleared_areas = Vec::new();
    let mut seeded = 0usize;
    for seed in engine.seeds() {
        match seed {
            InputSeed::Cell { at, dependents, .. } => {
                changed_cells.push(*at);
                seeded += dependents.len();
            }
            InputSeed::Area { area, dependents } => {
                cleared_areas.push(*area);
                seeded += dependents.len();
            }
            // The cells a removed array formula filled change though no input of theirs did;
            // the anchor's own cell is among the changed or cleared cells already.
            InputSeed::Spill { dependents, .. }
            | InputSeed::Name { dependents, .. }
            | InputSeed::Rewrite { dependents, .. } => seeded += dependents.len(),
        }
    }
    // After the commit the pending nodes are those pending before, the added and replaced nodes
    // and the seeds' dependents, less the removed ones: at most this many.
    // A structural edit leaves every node pending.
    let mut pending = Vec::with_capacity(
        if axis_edits.is_empty() && sheet_edit.is_none() && !facts_changed && !tables_changed {
            pending_before + added + replaced + seeded
        } else {
            formula_cells
        },
    );

    let table_users_bound = engine.binds_table_users_alone();
    let committed = calc_engine::commit_edit(engine);
    let before = Arc::clone(&host.model);
    host.install_skin_revision(document.into_model());
    let touched = changed_cells.iter().map(|at| at.sheet()).chain(cleared_areas.iter().map(|area| area.sheet()));
    host.keep_last_rows(&before, touched.chain(axis_edits.iter().map(|edit| edit.sheet())).collect());
    host.keep_hidden_rows(&before, axis_edits.is_empty() && batch.operations.iter().any(|op| match op {
        WorkbookOp::SetAxisFormat(edit) => edit.axis() == calc_doc_model::Axis::Rows,
        WorkbookOp::SetAutoFilter { .. } => true,
        WorkbookOp::SetTables(_) => table_filter_changed,
        _ => false,
    }));
    if tables_changed && !table_users_bound || initializes_sheet || fills_rows || names_go {
        host.engine = host
            .engine
            .rebuilt_holding_results(&host.model, &|at| Some(at))
            .into();
    }
    if let Some(sheet) = initialized {
        changed_cells.extend(
            host.model
                .sheet_cells(sheet)
                .into_iter()
                .flatten()
                .map(|(at, _)| at),
        );
    }
    for edit in &axis_edits {
        host.references.apply(&axis_transform(*edit));
    }
    if let Some(calc_doc_model::SheetEdit::Remove { sheet }) = sheet_edit {
        host.references
            .apply(&calc_fml::reference::StructuralEdit::RemoveSheet {
                sheet: *sheet,
                order: Vec::new(),
            });
    }
    if transformed_scope.is_some() {
        host.transformed_calculation_scope = transformed_scope;
    }
    host.calculation_cancelled = false;
    host.keep_calc_events([calc_engine::CalcEvent::Committed { revision: host.model.revision() }]);
    host.note_cell_writes(&batch.operations);
    let superseded_recalc = host.work.as_ref().map(|work| work.tick());
    if changes_inputs
        || batch.operations.iter().any(|op| matches!(op, WorkbookOp::RetargetExternalBook { .. }))
        || !axis_edits.is_empty()
        || sheet_edit
            .is_some_and(|edit| !matches!(edit, calc_doc_model::SheetEdit::SetVisibility { .. }))
    {
        host.inputs_changed_since_open = true;
    }
    host.moves.extend(axis_edits.iter().copied().map(axis_transform));
    host.axis_edits.extend(axis_edits);
    host.note_issued_ids();
    let calculated = host.published == Some(base) && host.work.is_none();
    host.volatile_rests = only_looks && calculated && !host.engine.needs_recalc_beyond_volatile();
    if host.volatile_rests {
        host.published = Some(host.model.revision());
    }

    for node in host.engine.pending() {
        if let Some(record) = host.engine.node(node) {
            pending.push(FormulaNode::anchor(record));
        }
    }
    pending.sort_unstable();
    Ok(ControlFlow::Continue(CommandReceipt {
        base,
        revision: committed.revision(),
        changed_cells,
        cleared_areas,
        input_writes: batch
            .operations
            .iter()
            .filter_map(crate::state::written_area)
            .collect(),
        pending,
        superseded_recalc,
    }))
}

/// Brings back the revision `earlier` (of this host's lineage) as the next revision
/// ([`calc_doc_model::ModelRoot::restored`]), with the engine state built afresh for it
/// ([`calc_engine::EngineState::rebuilt`]: every formula pending, nothing published) and
/// `way` as the moves of cells since the workbook was opened that lead to it. This undoes an
/// edit no batch inverts, a structural one. The formulas it brings back show what `deleted` holds for them. A recalculation in progress is superseded on its next step.
pub(crate) fn restore(
    host: &mut HostState,
    earlier: &Arc<ModelRoot>,
    way: Way,
    deleted: &calc_engine::DeletedResults,
) -> Result<CommandReceipt, CommandError> {
    let receipt = restore_inner(host, earlier, way, None)?;
    host.engine.hold_deleted(deleted);
    Ok(receipt)
}

/// Source rebasing leaves live coordinates unchanged and retains honest held values.
pub(crate) fn restore_package_source(
    host: &mut HostState,
    earlier: &Arc<ModelRoot>,
    source: &calc_doc::LoadedWorkbook,
) -> Result<CommandReceipt, CommandError> {
    let caches = source
        .sheets()
        .iter()
        .filter(|s| host.model.sheet_by_id(s.id()).is_none())
        .flat_map(|sheet| {
            sheet
                .formulas()
                .filter_map(move |(r, c, record)| {
                    record
                        .cache()
                        .map(|cache| (CellKey::new(sheet.id(), r, c).unwrap(), cache.clone()))
                })
                .chain(sheet.value_caches().filter_map(|(r, c, cache)| {
                    let at = CellKey::new(sheet.id(), r, c).unwrap();
                    crate::project::keeps_saved_value(earlier, at).then(|| (at, cache.clone()))
                }))
        })
        .collect();
    restore_inner(host, earlier, Way::of(host), Some(caches))
}
fn restore_inner(
    host: &mut HostState,
    earlier: &Arc<ModelRoot>,
    way: Way,
    caches: Option<Vec<(CellKey, calc_doc_model::FileCached)>>,
) -> Result<CommandReceipt, CommandError> {
    // Back through the moves being undone, then forward through those of the branch restored.
    let back = moves_between(&host.moves, &way.moves);
    let transformed_scope = if host.scoped_calculation_active() {
        let mut before: Vec<_> = host.model.sheets().iter().map(|sheet| sheet.id()).collect();
        let mut after: Vec<_> = earlier.sheets().iter().map(|sheet| sheet.id()).collect();
        before.sort();
        after.sort();
        // Restoring authored sheets never revives locations removed from an active command.
        // Only sheets present on both sides keep their scope identity. A fresh explicit
        // calculation may target restored sheets after this successor completes.
        let removed: Vec<_> = before
            .iter()
            .chain(&after)
            .copied()
            .filter(|sheet| {
                before.binary_search(sheet).is_err() || after.binary_search(sheet).is_err()
            })
            .collect();
        active_scope(host).map(|mut scope| {
            for sheet in &removed {
                scope = scope.transformed(&calc_fml::reference::StructuralEdit::RemoveSheet {
                    sheet: *sheet,
                    order: Vec::new(),
                });
            }
            for edit in &back {
                scope = scope.transformed(edit);
            }
            scope
        })
    } else {
        None
    };
    let mut reference_edits = Vec::new();
    for sheet in host.model.sheets() {
        if earlier.sheet_by_id(sheet.id()).is_none() {
            reference_edits.push(calc_fml::reference::StructuralEdit::RemoveSheet {
                sheet: sheet.id(),
                order: Vec::new(),
            });
        }
    }
    reference_edits.extend(back);
    let axis_edits = way.axis_edits;
    let common = host.axis_edits.iter().zip(&axis_edits).take_while(|(a, b)| a == b).count();
    let base = host.model.revision();
    let model = host
        .model
        .restored(earlier)
        .map_err(|error| CommandError::Document(EditError::Model(error)))?;
    let engine = if let Some(caches) = caches {
        host.engine
            .rebuilt_with_held_caches(&host.model, &model, caches)
            .map_err(|e| CommandError::Document(EditError::SheetOperation(e.to_string())))?
    } else {
        // The results the cells showed move with the cells: back through the edits being undone,
        // then forward through those of the branch restored.
        let mut moves: Vec<AxisEdit> =
            host.axis_edits[common..].iter().rev().map(crate::history::inverse_axis).collect();
        moves.extend(axis_edits[common..].iter().copied());
        host.engine.rebuilt_holding_results(&model, &|at| {
            moves
                .iter()
                .try_fold(at, |at, edit| calc_doc_model::moved_cell(*edit, at))
        })
    };
    host.install_skin_revision(model);
    for edit in reference_edits {
        host.references.apply(&edit);
    }
    if transformed_scope.is_some() {
        host.transformed_calculation_scope = transformed_scope;
    }
    host.engine = engine.into();
    host.calculation_cancelled = false;
    host.keep_calc_events([calc_engine::CalcEvent::Committed { revision: host.model.revision() }]);
    let superseded_recalc = host.work.as_ref().map(|work| work.tick());
    host.inputs_changed_since_open = true;
    host.axis_edits = axis_edits;
    host.moves = way.moves;
    let mut pending: Vec<CellKey> = host
        .engine
        .pending()
        .filter_map(|node| host.engine.node(node).map(FormulaNode::anchor))
        .collect();
    pending.sort_unstable();
    Ok(CommandReceipt {
        base,
        revision: host.model.revision(),
        changed_cells: Vec::new(),
        cleared_areas: Vec::new(),
        input_writes: Vec::new(),
        pending,
        superseded_recalc,
    })
}

/// What takes a cell from where the moves `from` led to where the moves `to` lead.
pub(crate) fn moves_between(
    from: &[calc_fml::reference::StructuralEdit],
    to: &[calc_fml::reference::StructuralEdit],
) -> Vec<calc_fml::reference::StructuralEdit> {
    let common = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let back = from[common..].iter().rev().map(crate::history::inverse_coordinates);
    back.chain(to[common..].iter().cloned()).collect()
}

pub(crate) fn active_scope(host: &HostState) -> Option<calc_engine::CalcScope> {
    host.transformed_calculation_scope
        .clone()
        .or_else(|| {
            host.work
                .as_ref()
                .map(|work| work.admission().scope.clone())
        })
        .or_else(|| {
            host.requested_calculation
                .as_ref()
                .map(|(scope, _)| scope.clone())
        })
        .filter(|scope| !matches!(scope, calc_engine::CalcScope::Workbook))
}

fn axis_scope(scope: calc_engine::CalcScope, edit: AxisEdit) -> calc_engine::CalcScope {
    scope.transformed(&axis_transform(edit))
}
fn axis_transform(edit: AxisEdit) -> calc_fml::reference::StructuralEdit {
    use calc_fml::reference::{EditAxis, StructuralEdit};
    let axis = match edit.axis() {
        calc_doc_model::Axis::Rows => EditAxis::Rows,
        calc_doc_model::Axis::Columns => EditAxis::Columns,
    };
    match edit.change() {
        calc_doc_model::AxisChange::Insert => StructuralEdit::Insert {
            sheet: edit.sheet(),
            axis,
            first: edit.first(),
            count: edit.count(),
        },
        calc_doc_model::AxisChange::Delete => StructuralEdit::Delete {
            sheet: edit.sheet(),
            axis,
            first: edit.first(),
            count: edit.count(),
        },
    }
}

/// Why renaming or deleting `sheet` would leave its old name in the file, as a sentence for the person; `None` when
/// everything that names it follows. The model rewrites the references of cells, names, tables, rules and the charts
/// this session made, and the save those of the file's charts. The rest of the file keeps what it says, so only what
/// names this very sheet stands in the way.
fn keeps_the_sheet_name(host: &HostState, sheet: calc_value::SheetId, removes: bool) -> Option<String> {
    let edit = if removes { "deleted" } else { "renamed" };
    let model = &host.model;
    let held = |id| model.sheet_by_id(id).map(|entry| entry.name().text().to_string_lossy());
    let mut names: Vec<String> = held(sheet).into_iter().collect();
    if let Some(before) = host.loaded.model().sheet_by_id(sheet) {
        names.push(before.name().text().to_string_lossy());
        names.dedup();
    }
    if host.loaded.defined_names_outside_model() != 0 {
        return Some(format!("The sheet can't be {edit}: the workbook has a name that belongs to no sheet"));
    }
    if !host.loaded.layout_warnings().is_empty() {
        return Some(format!("The sheet can't be {edit}: the workbook's layout could not be read"));
    }
    if removes && model.layout().blocks().iter().any(|block| block.anchor().is_some_and(|at| at.sheet() == sheet)) {
        return Some("The sheet can't be deleted: a layout block stands on it".to_owned());
    }
    if removes && let Some(table) = model.definitions().pivots().sheet(sheet).and_then(|held| held.tables.iter().find(|table| host.loaded.unread_pivot_filter(&table.name))) {
        return Some(format!("The sheet can't be deleted: a timeline or a slicer of a data model filters its PivotTable {}", table.name));
    }
    for loaded in host.loaded.sheets() {
        let id = loaded.id();
        if removes && id == sheet || model.sheet_by_id(id).is_none() {
            continue;
        }
        if loaded.is_macro_sheet()
            || loaded.preserved_kind().is_some_and(|kind| !matches!(kind, "chart sheet" | "dialog sheet"))
        {
            return Some(format!("The sheet can't be {edit}: the formulas of a macro sheet may name it"));
        }
        let rules = model.definitions().conditional_rules(id).iter().any(|source| {
            calc_doc::conditional_rule(source).is_ok_and(|rule| rule.has_unheld_extension())
                && source
                    .formulas
                    .iter()
                    .chain(&source.threshold_formulas)
                    .any(|formula| calc_doc::names_a_sheet(formula, &names))
        });
        let what = if rules { Some("a rule") } else { host.loaded.unread_sheet_reference(id, &names) };
        if let Some(what) = what {
            let on = held(id).unwrap_or_default();
            return Some(format!("The sheet can't be {edit}: {what} on the sheet '{on}' names it"));
        }
    }
    host.loaded
        .unread_workbook_sheet_reference(&names)
        .map(|what| format!("The sheet can't be {edit}: {what} names it"))
}
