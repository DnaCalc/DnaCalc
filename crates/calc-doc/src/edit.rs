//! Preparing an authored edit: a batch of cell operations applied to a revision of a loaded
//! workbook's model, refused when the model refuses it or when it sets a formula a save could not
//! write.

use crate::load::FORMULA_MAX_UTF16_CODE_UNITS;
use calc_doc_model::value::{CellKey, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId};
use calc_doc_model::{
    ApplyError, ArrayKind, Axis, AxisChange, AxisEdit, CellInput, FormulaRewriter, FormulaText,
    ModelRoot, OpBatch, WorkbookOp,
};
use std::fmt;
use std::sync::Arc;

/// The revision an edit makes, not yet adopted by anyone: the revision it was prepared against is
/// unchanged, and the caller decides whether this one replaces it.
#[derive(Debug)]
pub struct PreparedEdit {
    model: Arc<ModelRoot>,
}

impl PreparedEdit {
    /// The revision the edit makes.
    pub fn model(&self) -> &Arc<ModelRoot> {
        &self.model
    }

    /// Consume the prepared edit and return the new authored model.
    pub fn into_model(self) -> Arc<ModelRoot> {
        self.model
    }
}

/// Why [`prepare_edit`] refused a batch. Nothing was made, and the revision it was prepared
/// against is unchanged.
#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    /// The requested worksheet operation could not be applied.
    SheetOperation(String),
    /// The model refused the batch: it was prepared against another revision, names a sheet the
    /// model does not hold, or holds a row, column or sheet edit, which this package does not
    /// author yet.
    Model(ApplyError),
    /// The formula the operation at this index sets is longer than
    /// [`FORMULA_MAX_UTF16_CODE_UNITS`], so [`crate::load`] would refuse the saved package.
    FormulaTooLong {
        /// Index of the operation in the batch.
        operation: usize,
        /// Length in UTF-16 code units.
        units: usize,
    },
    /// CalcFml's parser reads the formula the operation at this index sets with a diagnostic:
    /// malformed text, or syntax that parser does not read, such as trim references (`A1.:B10`),
    /// which Microsoft documents as Excel formula syntax (not measured here). A save writes a
    /// formula's text as it was authored, so only text the parser reads without a diagnostic is
    /// admitted; how Excel treats text the parser does not read is not measured.
    FormulaSyntax {
        /// Index of the operation in the batch.
        operation: usize,
        /// Diagnostic from the formula conversion or validation.
        message: String,
    },
    /// The operation at this index changes part of the legacy array formula anchored at
    /// `anchor`: it sets or clears some but not all of the array's cells, which Excel refuses. A
    /// value set into a dynamic array's spill area is admitted: it blocks the spill, and the
    /// engine shows #SPILL! at the anchor. Setting a dynamic array's anchor replaces the array,
    /// and clearing any of its cells is admitted.
    ArrayPart {
        /// Index of the operation in the batch.
        operation: usize,
        /// Cell anchoring the affected array formula.
        anchor: CellKey,
    },
    /// The operation at this index changes some but not all of the results of the what-if data table
    /// whose first cell is `anchor`, which Excel refuses.
    DataTablePart {
        /// Index of the operation in the batch.
        operation: usize,
        /// The table's first cell.
        anchor: CellKey,
    },
    /// The operation at this index sets an error constant a save could not write: #BUSY!, whose value metadata
    /// is not known. A cell holds the other newer errors (#SPILL!, #CALC!, #FIELD!, #BLOCKED!, #CONNECT!,
    /// #GETTING_DATA) once their value is pasted (Excel 16.0.20625, dc-v3ikr.56); typed, #SPILL! and the others
    /// stay text and #GETTING_DATA becomes #N/A (measured, tests/fixtures/d1/excel-errors.json).
    ErrorConstant {
        /// Index of the operation in the batch.
        operation: usize,
        /// Worksheet error encountered while staging the operation.
        code: calc_doc_model::value::WorksheetErrorCode,
    },
    /// The operation at this index of a structural batch ([`prepare_structural_edit`]) is not
    /// an insertion or deletion of rows or columns.
    NotAxisEdit {
        /// Index of the operation in the batch.
        operation: usize,
    },
    /// The axis edit at this index changes the header or totals row of the table `table`,
    /// inserts or deletes columns inside it, or deletes all of it.
    TablePart {
        /// Index of the operation in the batch.
        operation: usize,
        /// Name of the affected table.
        table: String,
    },
    /// The insertion at this index would push cells that hold an input off the grid.
    PushedOffGrid {
        /// Index of the operation in the batch.
        operation: usize,
    },
}

/// Whether a cell can hold `code` as a constant.
fn error_constant_held(code: calc_doc_model::value::WorksheetErrorCode) -> bool {
    error_constant_writable(code) || crate::save::rich_error(code)
}

/// Whether a file holds `code` by its name, without value metadata: the seven classic errors.
pub(crate) fn error_constant_writable(code: calc_doc_model::value::WorksheetErrorCode) -> bool {
    use calc_doc_model::value::WorksheetErrorCode::*;
    matches!(code, Null | Div0 | Value | Ref | Name | Num | NA)
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SheetOperation(reason) => f.write_str(reason),
            Self::Model(error) => write!(f, "the model refused the batch: {error}"),
            Self::FormulaTooLong { operation, units } => write!(
                f,
                "operation {operation} sets a formula of {units} UTF-16 code units, more than {FORMULA_MAX_UTF16_CODE_UNITS}"
            ),
            Self::FormulaSyntax { operation, message } => write!(
                f,
                "operation {operation} sets a formula the parser reads with a diagnostic: {message}"
            ),
            Self::ErrorConstant { operation, code } => write!(
                f,
                "operation {operation} sets the error {code:?} as a constant, which a file can't hold"
            ),
            Self::ArrayPart { operation, anchor } => write!(
                f,
                "operation {operation} changes part of the array formula anchored at row {} column {}",
                anchor.row(),
                anchor.column()
            ),
            Self::DataTablePart { .. } => f.write_str("Can't change part of a data table."),
            Self::NotAxisEdit { operation } => write!(
                f,
                "operation {operation} of a structural batch is not a row or column edit"
            ),
            Self::TablePart { operation, table } => write!(
                f,
                "operation {operation} changes the header, totals or columns of the table {table}"
            ),
            Self::PushedOffGrid { operation } => write!(
                f,
                "operation {operation} would push cells that hold an input off the grid"
            ),
        }
    }
}

impl std::error::Error for EditError {}

/// Why a formula's text is not one a save writes: what [`prepare_edit`] and
/// [`crate::prepare_save`] each refuse.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FormulaCheck {
    /// Longer than [`FORMULA_MAX_UTF16_CODE_UNITS`]: this many UTF-16 code units.
    TooLong(usize),
    /// CalcFml's parser reads it with this diagnostic.
    Syntax(String),
}

/// Checks a formula's text as the text of an `<f>` element, without the `=` that marks a formula
/// entry, so a text that itself starts with `=` is refused: at most
/// [`FORMULA_MAX_UTF16_CODE_UNITS`] UTF-16 code units, and read by CalcFml's parser without a
/// diagnostic.
pub(crate) fn check_formula(formula: &FormulaText) -> Result<(), FormulaCheck> {
    let rendered = formula.rendered();
    let units = rendered.utf16_code_units();
    if units.len() > FORMULA_MAX_UTF16_CODE_UNITS {
        return Err(FormulaCheck::TooLong(units.len()));
    }
    // An unpaired surrogate can only stand inside a quoted text, where the replacement character
    // it reads as here is as acceptable to the parser.
    let source = format!("={}", String::from_utf16_lossy(units));
    match calc_fml::parse_formula(&source).diagnostics().first() {
        Some(diagnostic) => Err(FormulaCheck::Syntax(diagnostic.message.clone())),
        None => Ok(()),
    }
}

/// Prepares the next model revision. Refuses invalid edits and formulas with unreadable text,
/// syntax diagnostics or more than [`FORMULA_MAX_UTF16_CODE_UNITS`] UTF-16 code units.
pub fn prepare_edit(model: &ModelRoot, batch: &OpBatch) -> Result<PreparedEdit, EditError> {
    check_arrays(model, batch)?;
    check_data_tables(model, batch)?;
    let edited = model.apply(batch).map_err(EditError::Model)?;
    // What the copies of a formula share, for those that read well.
    let mut read = std::collections::HashSet::new();
    for (operation, op) in batch.operations.iter().enumerate() {
        if let WorkbookOp::SetCell {
            input: CellInput::Error(code),
            ..
        } = op
            && !error_constant_held(*code)
        {
            return Err(EditError::ErrorConstant {
                operation,
                code: *code,
            });
        }
        let (formula, at) = match op {
            WorkbookOp::SetCell { input: CellInput::Formula(formula), at } => (formula, *at),
            WorkbookOp::SetArray { input: CellInput::Formula(formula), array } => (formula, array.anchor()),
            _ => continue,
        };
        let text = formula.rendered();
        if text.utf16_code_units().len() <= FORMULA_MAX_UTF16_CODE_UNITS
            && let Some(key) = String::from_utf16(text.utf16_code_units()).ok()
                .and_then(|text| calc_fml::reference::written_alike_key(&text, at))
            && !read.insert(key)
        {
            continue;
        }
        check_formula(formula).map_err(|check| match check {
            FormulaCheck::TooLong(units) => EditError::FormulaTooLong { operation, units },
            FormulaCheck::Syntax(message) => EditError::FormulaSyntax { operation, message },
        })?;
    }
    Ok(PreparedEdit { model: edited })
}

/// Refuse a partial edit of a legacy array. A whole-array Clear releases its cells
/// for later writes in this batch (for example, a permutation of complete rows).
fn check_arrays(model: &ModelRoot, batch: &OpBatch) -> Result<(), EditError> {
    let mut cleared = std::collections::BTreeSet::new();
    let definitions = model.definitions();
    for (operation, op) in batch.operations.iter().enumerate() {
        let area = match op {
            WorkbookOp::SetCell { at, .. } => GridArea::cell(*at),
            WorkbookOp::Clear { area } => *area,
            WorkbookOp::SetArray { array, .. } => array.area(),
            WorkbookOp::SetDataTable(table) => table.area(),
            _ => continue,
        };
        for array in definitions.arrays_meeting(area) {
            let whole = array.area();
            let covers = area.contains(whole.first()) && area.contains(whole.last());
            let refused = match array.kind() {
                ArrayKind::Legacy => whole.cell_count() > 1 && !covers && !cleared.contains(&array.anchor()),
                ArrayKind::Dynamic { .. } => false,
            };
            if covers && matches!(op, WorkbookOp::Clear { .. }) {
                cleared.insert(array.anchor());
            } else if matches!(op, WorkbookOp::SetArray { array, .. } if array.kind() == ArrayKind::Legacy && array.area().cell_count() > 1) {
                // Its cells belong to the new array now.
                cleared.remove(&array.anchor());
            }
            if refused {
                return Err(EditError::ArrayPart {
                    operation,
                    anchor: array.anchor(),
                });
            }
        }
    }
    Ok(())
}

/// Refuse a partial edit of a data table's results. A Clear of all of them removes the table and
/// releases its cells for later writes of the batch.
fn check_data_tables(model: &ModelRoot, batch: &OpBatch) -> Result<(), EditError> {
    let mut standing: Vec<GridArea> = model.definitions().data_tables().iter().map(|table| table.area()).collect();
    if standing.is_empty() {
        return Ok(());
    }
    for (operation, op) in batch.operations.iter().enumerate() {
        let (area, clears) = match op {
            WorkbookOp::SetCell { at, .. } => (GridArea::cell(*at), false),
            WorkbookOp::Clear { area } => (*area, true),
            WorkbookOp::SetArray { array, .. } => (array.area(), true),
            WorkbookOp::SetDataTable(table) => (table.area(), true),
            _ => continue,
        };
        for table in &standing {
            let whole = clears && area.contains(table.first()) && area.contains(table.last());
            if area.intersection(*table).is_some() && !whole {
                return Err(EditError::DataTablePart { operation, anchor: table.first() });
            }
        }
        standing.retain(|table| area.intersection(*table).is_none());
    }
    Ok(())
}

/// No sheet is issued by an axis edit.
fn no_sheet() -> SheetId {
    unreachable!("an axis edit issues no sheet")
}

/// [`prepare_edit`] for a batch of row and column insertions and deletions
/// ([`WorkbookOp::EditAxis`]): the next revision as [`ModelRoot::apply_structural`] makes it,
/// moving the cells, array formulas, tables, hidden rows and unloaded cells, and with `rewriter`
/// rewriting every formula's and defined name's references (calc-engine's
/// `ReferenceRewriter`). Refused, with nothing made, as Excel refuses the same edit:
///
/// - a sheet edit, or an axis edit after an operation of another kind ([`EditError::NotAxisEdit`]):
///   the rows and columns move first, and what follows fills the worksheet they leave;
/// - an edit that changes part of a legacy array formula, inserting inside it or deleting some but
///   not all of its rows or columns ([`EditError::ArrayPart`]), or part of a data table
///   ([`EditError::DataTablePart`]);
/// - an edit that changes a table's header or totals row, deletes the whole table, or inserts or
///   deletes columns inside a table whose columns this layer cannot follow ([`EditError::TablePart`]):
///   the table part records its columns and those rows, which this edit would contradict. Columns of a
///   plain table (one header row, no totals row, no calculated column or other retained column
///   metadata) are followed as Excel follows them: a deleted column leaves the table, an inserted one
///   joins it as `Column1`, `Column2`, ... (dc-8wp.16, measured in the pivot m5 capture);
/// - an insertion that would push cells holding an input off the grid
///   ([`EditError::PushedOffGrid`]).
///
/// Each edit is checked against the revision the batch's earlier edits leave.
pub fn prepare_structural_edit(
    model: &ModelRoot,
    batch: &OpBatch,
    rewriter: &dyn FormulaRewriter,
) -> Result<PreparedEdit, EditError> {
    let mut current: Option<Arc<ModelRoot>> = None;
    for (operation, op) in batch.operations.iter().enumerate() {
        let WorkbookOp::EditAxis(edit) = op else {
            let filling = &batch.operations[operation..];
            if let Some(at) = filling.iter().position(|op| matches!(op, WorkbookOp::EditAxis(_) | WorkbookOp::EditSheet(_))) {
                return Err(EditError::NotAxisEdit { operation: operation + at });
            }
            let root: &ModelRoot = current.as_deref().unwrap_or(model);
            prepare_edit(root, &OpBatch { base: root.revision(), operations: filling.to_vec() })?;
            break;
        };
        let next = {
            let root: &ModelRoot = current.as_deref().unwrap_or(model);
            check_axis_edit(root, operation, *edit)?;
            let single = OpBatch {
                base: root.revision(),
                operations: vec![op.clone()],
            };
            root.apply_structural(&single, rewriter, &mut no_sheet)
                .map_err(EditError::Model)?
        };
        current = Some(next);
    }
    let edited = model
        .apply_structural(batch, rewriter, &mut no_sheet)
        .map_err(EditError::Model)?;
    Ok(PreparedEdit { model: edited })
}

/// The first and last positions of an area on an axis.
fn span(area: GridArea, axis: Axis) -> (u32, u32) {
    match axis {
        Axis::Rows => (area.first().row(), area.last().row()),
        Axis::Columns => (area.first().column(), area.last().column()),
    }
}

/// Whether columns can be inserted into or deleted from `table` with its part kept consistent: at most one header
/// row, and no columns of a query or of XML.
fn columns_followed(table: &calc_doc_model::Table) -> bool {
    !table.axis_opaque && table.header_rows <= 1
}

/// Refuses an axis edit Excel refuses on `root` (see [`prepare_structural_edit`]).
fn check_axis_edit(root: &ModelRoot, operation: usize, edit: AxisEdit) -> Result<(), EditError> {
    let (first, last) = (edit.first(), edit.last());
    let definitions = root.definitions();
    let on_sheet = |area: GridArea| area.sheet() == edit.sheet();
    // Whether the edit changes part of the span [top, bottom]: an insertion strictly inside it,
    // or a deletion that meets it without covering it.
    let splits = |(top, bottom): (u32, u32)| match edit.change() {
        AxisChange::Insert => top < first && first <= bottom,
        AxisChange::Delete => first <= bottom && top <= last && !(first <= top && bottom <= last),
    };
    for array in definitions.arrays() {
        if on_sheet(array.area())
            && array.kind() == ArrayKind::Legacy
            && splits(span(array.area(), edit.axis()))
        {
            return Err(EditError::ArrayPart {
                operation,
                anchor: array.anchor(),
            });
        }
    }
    // The row and the column of the values and the formulas count too, but the results can be deleted without them
    // (Excel 16.0.20625, dc-v3ikr.46).
    for table in definitions.data_tables() {
        let (top, bottom) = span(table.area(), edit.axis());
        let results = edit.change() == AxisChange::Delete && first <= top && bottom <= last;
        if on_sheet(table.area()) && !results && splits(span(table.whole(), edit.axis())) {
            return Err(EditError::DataTablePart { operation, anchor: table.area().first() });
        }
    }
    for table in definitions.tables() {
        if !on_sheet(table.area) {
            continue;
        }
        let (top, bottom) = span(table.area, Axis::Rows);
        let (left, right) = span(table.area, Axis::Columns);
        let refused = match (edit.axis(), edit.change()) {
            (Axis::Columns, AxisChange::Insert) => {
                left < first && first <= right && !columns_followed(table)
            }
            (Axis::Columns, AxisChange::Delete) => {
                first <= right
                    && left <= last
                    && (!columns_followed(table)
                        || (first <= left && right <= last))
            }
            (Axis::Rows, AxisChange::Insert) => {
                // Inside the data rows the table grows; a row inserted at its header or between
                // its data and its totals row would change those rows.
                let header = top + table.header_rows;
                let totals = bottom + 1 - table.totals_rows;
                top < first
                    && (first < header
                        || (table.totals_rows > 0 && first > totals - 1 && first <= bottom))
            }
            (Axis::Rows, AxisChange::Delete) => {
                let header_last = top + table.header_rows - 1;
                let totals_first = bottom + 1 - table.totals_rows;
                let meets = |a: u32, b: u32| a <= b && first <= b && a <= last;
                (table.header_rows > 0 && meets(top, header_last))
                    || (table.totals_rows > 0 && meets(totals_first, bottom))
                    || (first <= top && bottom <= last)
            }
        };
        if refused {
            return Err(EditError::TablePart {
                operation,
                table: table.display_name.clone(),
            });
        }
    }
    if edit.change() == AxisChange::Insert {
        let size = edit.axis().size();
        let band_first = size - edit.count() + 1;
        let band = match edit.axis() {
            Axis::Rows => GridArea::new(
                CellKey::new(edit.sheet(), band_first, 1).expect("in the grid"),
                CellKey::new(edit.sheet(), size, MAX_COLUMNS).expect("in the grid"),
            ),
            Axis::Columns => GridArea::new(
                CellKey::new(edit.sheet(), 1, band_first).expect("in the grid"),
                CellKey::new(edit.sheet(), MAX_ROWS, size).expect("in the grid"),
            ),
        }
        .expect("one sheet");
        if root.cells(band).into_iter().flatten().next().is_some() {
            return Err(EditError::PushedOffGrid { operation });
        }
        // A table keeps all its columns, a row of data and its total row; its empty last rows can give way.
        let pushed = root.definitions().tables().iter().filter(|table| table.sheet == edit.sheet()).any(|table| {
            let (first, last) = (table.area.first(), table.area.last());
            match edit.axis() {
                Axis::Columns => edit.first() <= last.column() && last.column() >= band_first,
                Axis::Rows => edit.first() <= last.row() && last.row() >= band_first && {
                    let top = if edit.first() <= first.row() { first.row() + edit.count() } else { first.row() };
                    table.totals_rows > 0 || top + table.header_rows > size
                },
            }
        });
        if pushed {
            return Err(EditError::PushedOffGrid { operation });
        }
    }
    Ok(())
}

/// Whether the batch moves the chart of a chart sheet to another sheet and then removes the chart sheet.
pub fn vacates_chart_sheet(model: &ModelRoot, batch: &OpBatch) -> bool {
    let Some((WorkbookOp::EditSheet(calc_doc_model::SheetEdit::Remove { sheet }), moves)) = batch.operations.split_last() else {
        return false;
    };
    !moves.is_empty()
        && moves.iter().all(|op| matches!(op, WorkbookOp::SetCharts { .. }))
        && model.sheet_by_id(*sheet).is_some_and(|entry| entry.kind() == calc_doc_model::SheetKind::Chart)
}

/// Whether the batch takes a worksheet away, hides it or shows it, after the names and the view documents that go with
/// it: a view that keeps its formulas on a worksheet of its own goes with that worksheet in one step.
pub fn accompanies_sheet(batch: &OpBatch) -> bool {
    let Some((
        WorkbookOp::EditSheet(calc_doc_model::SheetEdit::Remove { .. } | calc_doc_model::SheetEdit::SetVisibility { .. }),
        beside,
    )) = batch.operations.split_last() else {
        return false;
    };
    !beside.is_empty()
        && beside.iter().all(|op| matches!(op, WorkbookOp::EditView(_) | WorkbookOp::SetNameFormula { .. } | WorkbookOp::RestoreNames(_)))
}

/// Applies worksheet lifecycle operations using the canonical model reference rewriter.
/// Sheet identities are supplied by the host and retained across Undo and Redo.
///
/// A batch that begins with an insertion may go on to fill the new sheet: cells and array formulas
/// on that sheet only, then its visibility, layout, rules, names and styles, all in the one revision. The host
/// checks those further operations against a revision that holds the empty sheet. A batch that moves a PivotTable there
/// clears its old cells too, and the formulas and names that read it follow.
pub fn prepare_sheet_edit(
    model: &ModelRoot,
    batch: &OpBatch,
    rewriter: &dyn FormulaRewriter,
    issue: &mut dyn FnMut() -> SheetId,
) -> Result<PreparedEdit, EditError> {
    let initializing = (batch.operations.len() > 1
        && matches!(
            batch.operations.first(),
            Some(WorkbookOp::EditSheet(
                calc_doc_model::SheetEdit::Insert { .. } | calc_doc_model::SheetEdit::InsertChartSheet { .. }
            ))
        ))
    .then(|| issue());
    let moves_pivot = initializing.is_some() && batch.operations.iter().any(|op| matches!(op, WorkbookOp::SetPivots(_)));
    for (operation, op) in batch.operations.iter().enumerate() {
        let allowed = match op {
            WorkbookOp::EditSheet(calc_doc_model::SheetEdit::SetVisibility { sheet, .. })
                if initializing == Some(*sheet) =>
            {
                true
            }
            WorkbookOp::EditSheet(_) => initializing.is_none() || operation == 0,
            WorkbookOp::SetCell { at, input } if moves_pivot || initializing == Some(at.sheet()) => {
                if let CellInput::Error(code) = input && !error_constant_held(*code) {
                    return Err(EditError::ErrorConstant { operation, code: *code });
                }
                true
            }
            WorkbookOp::SetCell { .. } => false,
            WorkbookOp::SetArray { array, .. } => moves_pivot || initializing == Some(array.area().sheet()),
            WorkbookOp::SetDataTable(table) => initializing == Some(table.area().sheet()),
            WorkbookOp::Clear { area } => moves_pivot || initializing == Some(area.sheet()),
            WorkbookOp::EditAxis(_) => false,
            WorkbookOp::SetCharts { .. } => initializing.is_some() || vacates_chart_sheet(model, batch),
            _ => initializing.is_some() || accompanies_sheet(batch),
        };
        if !allowed {
            return Err(EditError::NotAxisEdit { operation });
        }
    }
    let edited = model
        .apply_structural(batch, rewriter, &mut || initializing.unwrap_or_else(&mut *issue))
        .map_err(EditError::Model)?;
    if !edited
        .sheets()
        .iter()
        .any(|s| s.visibility() == calc_doc_model::SheetVisibility::Visible)
    {
        return Err(EditError::SheetOperation(
            "Keep at least one visible worksheet".to_owned(),
        ));
    }
    let mut keys = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for entry in edited.sheets() {
        if !keys.insert(entry.key())
            || !names.insert(calc_doc_model::value::fold_workbook_name(
                &entry.name().text().to_string_lossy(),
            ))
        {
            return Err(EditError::SheetOperation(
                "A worksheet with that name or key already exists".to_owned(),
            ));
        }
    }
    for sheet in edited
        .sheets()
        .iter()
        .filter(|sheet| initializing.is_none_or(|id| sheet.id() == id))
    {
        for (at, input) in edited.sheet_cells(sheet.id()).into_iter().flatten() {
            if model.cell(at) == Some(input) {
                continue;
            }
            if let CellInput::Formula(formula) = input {
                check_formula(formula).map_err(|check| match check {
                    FormulaCheck::TooLong(units) => EditError::FormulaTooLong {
                        operation: 0,
                        units,
                    },
                    FormulaCheck::Syntax(message) => EditError::FormulaSyntax {
                        operation: 0,
                        message,
                    },
                })?;
            }
        }
    }
    Ok(PreparedEdit { model: edited })
}
