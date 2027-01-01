//! Structural edits of a model root (L3, dc-m3u): rows and columns inserted or deleted, sheets
//! inserted, renamed, moved and removed, as [`ModelRoot::apply_structural`] applies them.
//!
//! The model moves what it holds with the cells: each cell's input, array formulas, tables,
//! unloaded cells, hidden rows and the anchors of the skin layout's blocks. It does not parse
//! formulas: a [`FormulaRewriter`] the caller gives (CalcEngine's, over CalcFml) rewrites the
//! references of every formula and defined name, so this package keeps depending on no formula
//! language.

use crate::cells::SheetPages;
use crate::chart::{ChartAnchor, DrawingPoint};
use crate::definitions::{ArrayFormula, DefinedName, Definitions, NameScope};
use crate::input::{CellInput, FormulaText};
use crate::op::{Axis, AxisChange, AxisEdit, OpBatch, SheetEdit, WorkbookOp};
use crate::root::{ApplyError, ModelRoot, SheetEntry};
use crate::sheet::{SheetName, SheetVisibility};
use calc_value::{CellKey, ExcelText, GridArea, SheetId, column_letters};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A structural change whose effect on references a [`FormulaRewriter`] computes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructuralChange {
    /// Rows or columns inserted or deleted.
    Axis(AxisEdit),
    /// A sheet renamed.
    RenameSheet { sheet: SheetId, name: SheetName },
    /// A sheet removed.
    RemoveSheet { sheet: SheetId },
    /// A sheet moved to the zero-based position `to` of the order after the move.
    MoveSheet { sheet: SheetId, to: usize },
}

/// Rewrites the references of formulas for a structural change: what a formula language knows
/// and the model does not. Each method is given the root before the change.
pub trait FormulaRewriter {
    /// Copy a relative rule from one formula origin to another before a structural edit.
    fn relocate(
        &self,
        root: &ModelRoot,
        formula: &FormulaText,
        from: CellKey,
        to: CellKey,
    ) -> Option<FormulaText>;

    /// The text `change` leaves of `formula`, in the cell `at` of `root`; `None` when the change
    /// leaves it as it is.
    fn formula(
        &self,
        root: &ModelRoot,
        formula: &FormulaText,
        at: CellKey,
        change: &StructuralChange,
    ) -> Option<FormulaText>;

    /// The text `change` leaves of a defined name's formula `formula` (as the file stores it,
    /// without `=`), of scope `scope`; `None` when it is left as it is.
    fn name(
        &self,
        root: &ModelRoot,
        formula: &str,
        scope: NameScope,
        change: &StructuralChange,
    ) -> Option<String>;
}

/// Where a 1-based position goes when `edit` inserts or deletes on its axis: `None` when it is
/// deleted or pushed past the grid's edge.
pub fn moved_position(edit: AxisEdit, index: u32) -> Option<u32> {
    let max = edit.axis().size();
    match edit.change() {
        AxisChange::Insert => {
            if index < edit.first() {
                Some(index)
            } else {
                index
                    .checked_add(edit.count())
                    .filter(|moved| *moved <= max)
            }
        }
        AxisChange::Delete => {
            if index < edit.first() {
                Some(index)
            } else if index <= edit.last() {
                None
            } else {
                Some(index - edit.count())
            }
        }
    }
}

/// Where a 1-based position goes, or the nearest one that is left when it is deleted or pushed past the grid's edge.
pub(crate) fn kept_position(edit: AxisEdit, index: u32) -> u32 {
    moved_position(edit, index).unwrap_or_else(|| match edit.change() {
        AxisChange::Delete => edit.first().min(edit.axis().size()),
        AxisChange::Insert => edit.axis().size(),
    })
}

/// A drawing object's anchor after `edit` on its sheet, as Excel moves an object with its cells: a two-cell anchor's
/// corners each with their cell; a one-cell anchor, or a two-cell one whose `editAs` is `oneCell`, by its top-left
/// corner with its span kept; an absolute one not at all. A corner whose cell is deleted goes to where the deleted
/// cells were. `None` where the edit deletes both corners' cells.
pub fn moved_anchor(edit: AxisEdit, anchor: &ChartAnchor, edit_as: Option<&str>) -> Option<ChartAnchor> {
    let rows = edit.axis() == Axis::Rows;
    let index = |point: &DrawingPoint| if rows { point.row } else { point.column };
    let deleted = |point: &DrawingPoint| edit.change() == AxisChange::Delete && moved_position(edit, index(point) + 1).is_none();
    let at = |point: &DrawingPoint, index: u32| DrawingPoint {
        row: if rows { index } else { point.row },
        column: if rows { point.column } else { index },
        ..*point
    };
    let moved = |point: &DrawingPoint| {
        at(point, kept_position(edit, index(point) + 1) - 1)
    };
    Some(match anchor {
        ChartAnchor::Absolute { .. } => anchor.clone(),
        ChartAnchor::TwoCell { .. } if edit_as == Some("absolute") => anchor.clone(),
        ChartAnchor::TwoCell { from, to } if deleted(from) && deleted(to) => return None,
        ChartAnchor::TwoCell { from, to } if edit_as == Some("oneCell") => {
            let start = moved(from);
            let end = at(to, index(&start) + index(to).saturating_sub(index(from)));
            ChartAnchor::TwoCell { from: start, to: end }
        }
        ChartAnchor::TwoCell { from, to } => ChartAnchor::TwoCell { from: moved(from), to: moved(to) },
        ChartAnchor::OneCell { from, width, height } => ChartAnchor::OneCell { from: moved(from), width: *width, height: *height },
    })
}

/// The position before `edit` whose format the position `index` after it has: the position it
/// moved from, or, for a position `edit` inserted, the position just before the inserted band
/// (Excel's default for an insertion: the format of the row above or the column to the left;
/// measured, calc-host's tests/fixtures/d2/structural-excel.json). `None` for a position inserted
/// at the start of the axis, which takes no format.
pub fn source_position(edit: AxisEdit, index: u32) -> Option<u32> {
    match edit.change() {
        AxisChange::Insert => {
            if index < edit.first() {
                Some(index)
            } else if index <= edit.last() {
                (edit.first() > 1).then(|| edit.first() - 1)
            } else {
                Some(index - edit.count())
            }
        }
        AxisChange::Delete => {
            if index < edit.first() {
                Some(index)
            } else {
                index.checked_add(edit.count())
            }
        }
    }
}

/// Where a run of positions goes: grown by positions inserted inside it, shrunk by those deleted
/// from it, cut at the grid's edge; `None` when all of it is deleted or pushed past the edge.
pub fn moved_run(edit: AxisEdit, start: u32, end: u32) -> Option<(u32, u32)> {
    let max = edit.axis().size();
    match edit.change() {
        AxisChange::Insert => {
            let before = edit.first();
            if before > end {
                Some((start, end))
            } else if before <= start {
                let moved = start.checked_add(edit.count())?;
                (moved <= max).then(|| (moved, end.saturating_add(edit.count()).min(max)))
            } else {
                Some((start, end.saturating_add(edit.count()).min(max)))
            }
        }
        AxisChange::Delete => {
            let (first, last) = (edit.first(), edit.last());
            if last < start {
                return Some((start - edit.count(), end - edit.count()));
            }
            if first > end {
                return Some((start, end));
            }
            let overlap = end.min(last) - start.max(first) + 1;
            let length = end - start + 1;
            if overlap == length {
                return None;
            }
            let new_start = start.min(first);
            Some((new_start, new_start + (length - overlap) - 1))
        }
    }
}

/// The cell `at` moves to under `edit`, `None` when it is deleted or pushed off the grid.
pub fn moved_cell(edit: AxisEdit, at: CellKey) -> Option<CellKey> {
    if at.sheet() != edit.sheet() {
        return Some(at);
    }
    let (row, column) = match edit.axis() {
        Axis::Rows => (moved_position(edit, at.row())?, at.column()),
        Axis::Columns => (at.row(), moved_position(edit, at.column())?),
    };
    CellKey::new(at.sheet(), row, column).ok()
}

/// The cell that `edit` moves to `at`, `None` for a cell it inserts.
fn source_cell(edit: AxisEdit, at: CellKey) -> Option<CellKey> {
    if at.sheet() != edit.sheet() {
        return Some(at);
    }
    let (row, column) = match edit.axis() {
        Axis::Rows => (source_position(edit, at.row())?, at.column()),
        Axis::Columns => (at.row(), source_position(edit, at.column())?),
    };
    CellKey::new(at.sheet(), row, column).ok()
}

/// The area `area` covers under `edit`, `None` when all of it is deleted.
pub fn moved_area(edit: AxisEdit, area: GridArea) -> Option<GridArea> {
    if area.sheet() != edit.sheet() {
        return Some(area);
    }
    let (first, last) = (area.first(), area.last());
    let ((top, bottom), (left, right)) = match edit.axis() {
        Axis::Rows => (
            moved_run(edit, first.row(), last.row())?,
            (first.column(), last.column()),
        ),
        Axis::Columns => (
            (first.row(), last.row()),
            moved_run(edit, first.column(), last.column())?,
        ),
    };
    GridArea::new(
        CellKey::new(area.sheet(), top, left).ok()?,
        CellKey::new(area.sheet(), bottom, right).ok()?,
    )
    .ok()
}

/// A root's contents taken apart for a structural change.
pub(crate) struct Parts {
    pub(crate) sheets: Vec<SheetEntry>,
    /// Each sheet's pages of cells, by sheet ID.
    pub(crate) cells: BTreeMap<SheetId, SheetPages>,
    pub(crate) layout: crate::layout::SkinLayout,
    pub(crate) view_part: Arc<crate::ViewPart>,
    pub(crate) definitions: Definitions,
}

impl ModelRoot {
    /// The root that applying `batch` makes when it holds structural edits: as
    /// [`ModelRoot::apply`] does for cell and layout edits, and also inserting and deleting rows
    /// and columns ([`WorkbookOp::EditAxis`]) and inserting, renaming, moving, removing and showing
    /// or hiding sheets ([`WorkbookOp::EditSheet`]). Every formula's and defined name's references
    /// are rewritten by `rewriter`, against the root each operation applies to; cells, array
    /// formulas, tables, unloaded cells, hidden rows and the layout's block anchors move with the
    /// cells, and those of a removed sheet go. A sheet an insert adds takes the ID `issue_sheet`
    /// gives.
    ///
    /// Refused, with nothing made, as [`ModelRoot::apply`] refuses, and when a sheet edit names a
    /// sheet the root does not hold. A batch with no structural edit gives the root `apply`
    /// gives.
    pub fn apply_structural(
        &self,
        batch: &OpBatch,
        rewriter: &dyn FormulaRewriter,
        issue_sheet: &mut dyn FnMut() -> SheetId,
    ) -> Result<Arc<ModelRoot>, ApplyError> {
        let structural = batch
            .operations
            .iter()
            .any(|op| matches!(op, WorkbookOp::EditAxis(_) | WorkbookOp::EditSheet(_)));
        if !structural {
            return self.apply(batch);
        }
        if batch.base != self.revision() {
            return Err(ApplyError::StaleBase {
                batch: batch.base,
                root: self.revision(),
            });
        }
        let revision = self
            .revision()
            .checked_next()
            .ok_or(ApplyError::RevisionExhausted)?;
        let mut current: Arc<ModelRoot> = self.pin();
        let mut operation = 0;
        while let Some(op) = batch.operations.get(operation) {
            let mut applied = 1;
            let next = match op {
                WorkbookOp::EditAxis(edit) => {
                    current.require_sheet(operation, edit.sheet())?;
                    let pivots = current.pivots_after_axis_edit(*edit).map_err(|reason| {
                        ApplyError::PivotStructural {
                            operation,
                            reason: reason.message(),
                        }
                    })?;
                    current.axis_edit(*edit, rewriter, pivots)
                }
                WorkbookOp::EditSheet(edit) => {
                    current.sheet_edit(operation, edit, rewriter, issue_sheet)?
                }
                _ => {
                    // The cell and layout edits up to the next structural edit, applied together
                    // as `apply` applies them, at this revision.
                    let run: Vec<WorkbookOp> = batch.operations[operation..]
                        .iter()
                        .take_while(|op| {
                            !matches!(op, WorkbookOp::EditAxis(_) | WorkbookOp::EditSheet(_))
                        })
                        .cloned()
                        .collect();
                    applied = run.len();
                    let edits = OpBatch {
                        base: current.revision(),
                        operations: run,
                    };
                    let next = current
                        .apply(&edits)
                        .map_err(|error| error.after(operation))?;
                    next.at_revision(current.revision())
                }
            };
            current = next;
            operation += applied;
        }
        Ok(current.at_revision(revision))
    }

    /// The PivotTables' records under a new name of `sheet`: a source that names the sheet follows, as a formula's
    /// reference does. `None` when no source names it.
    fn pivots_after_rename(&self, sheet: SheetId, to: &str) -> Option<Arc<crate::pivot::PivotState>> {
        let from = calc_value::fold_workbook_name(&self.sheet_by_id(sheet)?.name().text().to_string_lossy());
        let mut next = (**self.definitions().pivots()).clone();
        let mut changed = false;
        for cache in next.caches.caches.values_mut() {
            if cache.source_part.is_none()
                && cache.source_sheet.as_ref().is_some_and(|source| calc_value::fold_workbook_name(source) == from)
            {
                Arc::make_mut(cache).source_sheet = Some(to.to_owned());
                changed = true;
            }
        }
        changed.then(|| Arc::new(next))
    }

    fn require_sheet(&self, operation: usize, sheet: SheetId) -> Result<(), ApplyError> {
        match self.sheet_by_id(sheet) {
            Some(_) => Ok(()),
            None => Err(ApplyError::UnknownSheet { operation, sheet }),
        }
    }

    /// Every formula of the root rewritten for `change`.
    fn rewritten_cells(
        &self,
        rewriter: &dyn FormulaRewriter,
        change: &StructuralChange,
        cells: BTreeMap<SheetId, SheetPages>,
    ) -> BTreeMap<SheetId, SheetPages> {
        cells
            .into_iter()
            .map(|(sheet, pages)| {
                let pages = pages.with_formulas(|row, column, text| {
                    rewriter.formula(self, text, CellKey::new(sheet, row, column).ok()?, change)
                });
                (sheet, pages)
            })
            .collect()
    }

    /// Every defined name's formula rewritten for `change`.
    fn rewritten_names(
        &self,
        rewriter: &dyn FormulaRewriter,
        change: &StructuralChange,
        names: &[DefinedName],
    ) -> Vec<DefinedName> {
        names
            .iter()
            .map(|name| {
                let mut name = name.clone();
                if let Some(formula) = rewriter.name(self, &name.formula, name.scope, change) {
                    name.formula = formula;
                }
                name
            })
            .collect()
    }

    /// The formulas that `table` keeps for its columns after `edit`: their references follow it, and each formula is
    /// the one of the first data row that `edit` leaves. `table` still has its place from before.
    fn column_formulas_follow(&self, edit: AxisEdit, rewriter: &dyn FormulaRewriter, table: &mut crate::definitions::Table) {
        let change = StructuralChange::Axis(edit);
        let (sheet, first, last) = (table.sheet, table.area.first(), table.area.last());
        let top = first.row() + table.header_rows;
        let end = last.row() - table.totals_rows;
        let Some(after) = moved_area(edit, table.area) else { return };
        let after_top = after.first().row() + table.header_rows;
        // The first data row that the edit leaves.
        let kept = if edit.sheet() == sheet && edit.axis() == Axis::Rows && edit.change() == AxisChange::Delete && edit.first() <= top && top <= edit.last() {
            edit.last() + 1
        } else {
            top
        };
        let cell = |row, column| CellKey::new(sheet, row, column).ok();
        let follow = |source: &str, from: CellKey, kept: CellKey, anchor: Option<u32>| -> Option<String> {
            let text = FormulaText::with_form(ExcelText::from_utf16_code_units(source.encode_utf16().collect()), crate::FormulaForm::Legacy).ok()?;
            // A formula without a relative reference says the same in every row.
            let relocated = |formula: &FormulaText, from: CellKey, to: CellKey| {
                if from == to {
                    return None;
                }
                let next = rewriter.relocate(self, formula, from, to)?;
                (rewriter.relocate(self, formula, from, from).as_ref() != Some(&next)).then_some(next)
            };
            let moved = relocated(&text, from, kept);
            let text = moved.clone().unwrap_or(text);
            let rewritten = rewriter.formula(self, &text, kept, &change);
            let text = rewritten.clone().unwrap_or(text);
            // A hidden total stays as it reads, also where the row it is kept for is deleted.
            let home = anchor.and_then(|row| {
                let now = moved_cell(edit, kept)?;
                relocated(&text, now, cell(row, now.column())?)
            });
            if moved.is_none() && rewritten.is_none() && home.is_none() {
                return None;
            }
            Some(home.unwrap_or(text).text().to_string_lossy().trim_start_matches('=').to_owned())
        };
        if kept <= end {
            for (index, slot) in table.column_formulas.iter_mut().enumerate() {
                let Some(source) = slot else { continue };
                let column = first.column() + index as u32;
                let (Some(from), Some(kept)) = (cell(top, column), cell(kept, column)) else { continue };
                if let Some(next) = follow(source, from, kept, Some(after_top)) {
                    *source = next;
                }
            }
        }
        // The cells of a total row that shows have its formulas; those of a hidden one stand under the table's last row.
        for (index, slot) in table.totals_formulas.iter_mut().enumerate().filter(|_| table.totals_rows == 0) {
            let Some(source) = slot else { continue };
            let Some(under) = cell(last.row(), first.column() + index as u32) else { continue };
            if let Some(next) = follow(source, under, under, None) {
                *source = next;
            }
        }
    }

    /// The cells of calculated columns in the rows that `edits` insert into tables, with their formulas: Excel fills
    /// them when a worksheet row is inserted inside a table. The cells are where the edits leave them.
    pub fn calculated_cells_of_new_rows(&self, edits: &[AxisEdit], rewriter: &dyn FormulaRewriter) -> Vec<(CellKey, FormulaText)> {
        let mut out = Vec::new();
        for table in self.definitions().tables().iter().filter(|table| table.column_formulas.iter().any(Option::is_some)) {
            let mut table = table.clone();
            let mut new: Vec<u32> = Vec::new();
            for &edit in edits {
                if edit.sheet() != table.sheet {
                    self.column_formulas_follow(edit, rewriter, &mut table);
                    continue;
                }
                let before = table.area;
                let Some(area) = moved_area(edit, before) else {
                    new.clear();
                    break;
                };
                if edit.axis() == Axis::Rows {
                    new = new.into_iter().filter_map(|row| moved_position(edit, row)).collect();
                    if edit.change() == AxisChange::Insert && before.first().row() < edit.first() && edit.first() <= before.last().row() {
                        new.extend(edit.first()..=edit.last());
                    }
                }
                self.column_formulas_follow(edit, rewriter, &mut table);
                if edit.axis() == Axis::Columns {
                    edit_table_columns(edit, before, &mut table);
                }
                table.area = area;
            }
            let top = table.area.first().row() + table.header_rows;
            for (index, source) in table.column_formulas.iter().enumerate() {
                let Some(source) = source else { continue };
                let column = table.area.first().column() + index as u32;
                let Ok(first) = CellKey::new(table.sheet, top, column) else { continue };
                let Ok(formula) = FormulaText::with_form(ExcelText::from_utf16_code_units(source.encode_utf16().collect()), crate::FormulaForm::Legacy) else { continue };
                for &row in &new {
                    let Ok(at) = CellKey::new(table.sheet, row, column) else { continue };
                    let filled = if at == first { Some(formula.clone()) } else { rewriter.relocate(self, &formula, first, at) };
                    out.extend(filled.map(|formula| (at, formula)));
                }
            }
        }
        out
    }

    fn axis_edit(
        &self,
        edit: AxisEdit,
        rewriter: &dyn FormulaRewriter,
        pivots: Option<Arc<crate::pivot::PivotState>>,
    ) -> Arc<ModelRoot> {
        let change = StructuralChange::Axis(edit);
        let parts = self.parts();
        let mut cells = self.rewritten_cells(rewriter, &change, parts.cells);
        if let Some(pages) = cells.remove(&edit.sheet()) {
            let from = match edit.axis() {
                Axis::Rows => (edit.first(), 1),
                Axis::Columns => (1, edit.first()),
            };
            let moved = pages.with_cells_moved(from, |row, column| moved_cell(edit, CellKey::new(edit.sheet(), row, column).ok()?));
            cells.insert(edit.sheet(), moved);
        }
        let definitions = &parts.definitions;
        let arrays = definitions.arrays().filter_map(|array| {
            moved_cell(edit, array.anchor())?;
            Some(ArrayFormula::new(
                moved_area(edit, array.area())?,
                array.kind(),
            ))
        });
        let names = self.rewritten_names(rewriter, &change, definitions.names());
        let mut headers: Vec<(CellKey, String)> = Vec::new();
        let tables = definitions
            .tables()
            .iter()
            .filter_map(|table| {
                let area = moved_area(edit, table.area)?;
                let before = table.area;
                let mut table = table.clone();
                self.column_formulas_follow(edit, rewriter, &mut table);
                table.area = area;
                if edit.axis() == Axis::Columns && table.sheet == edit.sheet() {
                    let inserted = edit_table_columns(edit, before, &mut table);
                    for (position, name) in inserted.into_iter().filter(|_| table.header_rows > 0) {
                        headers.push((
                            CellKey::new(table.sheet, table.area.first().row(), position)
                                .expect("a header cell"),
                            name,
                        ));
                    }
                }
                if table.sheet == edit.sheet() {
                    if let Some(f) = &mut table.filter {
                        f.area = moved_area(edit, f.area)?;
                        if edit.axis() == Axis::Rows {
                            f.filtered_rows = f
                                .filtered_rows
                                .iter()
                                .filter_map(|r| moved_position(edit, *r))
                                .collect();
                        } else {
                            f.move_columns(|column| moved_position(edit, column));
                        }
                    }
                }
                Some(table)
            })
            .collect();
        // The header cell of a column inserted into a table holds its name.
        for (at, name) in headers {
            if let Some(text) = crate::input::CellText::new(ExcelText::from_utf16_code_units(
                name.encode_utf16().collect(),
            )) {
                cells.entry(at.sheet()).or_default().put(at, CellInput::Text(text));
            }
        }
        let unloaded: Vec<_> = definitions
            .unloaded_cells()
            .filter_map(|(at, why)| Some((moved_cell(edit, at)?, why.clone())))
            .collect();
        let hidden = definitions
            .hidden_rows_all()
            .filter_map(|(sheet, row, why)| {
                if sheet == edit.sheet() && edit.axis() == Axis::Rows {
                    Some((sheet, moved_position(edit, row)?, why))
                } else {
                    Some((sheet, row, why))
                }
            });
        let mut next = Definitions::new(arrays, vec![], tables, unloaded)
            .with_names_of(definitions, names)
            .with_unmoved(definitions)
            .with_pivots(pivots.unwrap_or_else(|| Arc::clone(definitions.pivots())))
            .with_styles(if definitions.styles().runs.iter().next().is_some() {
                let mut styles = (**definitions.styles()).clone();
                styles.runs = styles.runs.moved(edit).into();
                Arc::new(styles)
            } else {
                Arc::clone(definitions.styles())
            })
            .with_pane_layouts(definitions.pane_layouts().filter_map(|(sheet, panes)| {
                Some((
                    sheet,
                    if sheet == edit.sheet() {
                        panes.moved(edit)?
                    } else {
                        panes
                    },
                ))
            }))
            .with_axis_layouts(definitions.axis_layouts().moved(edit))
            .with_hidden_rows(hidden.collect::<Vec<_>>())
            .with_macro_enabled(definitions.macro_enabled())
            .with_iteration(definitions.iteration())
            .with_workbook_name(definitions.workbook_name().map(str::to_owned))
            .with_data_tables(
                definitions
                    .data_tables()
                    .iter()
                    .filter_map(|table| {
                        table.moved(|area| moved_area(edit, area), |at| moved_cell(edit, at))
                    })
                    .collect(),
            )
            .with_formats(
                definitions
                    .cell_formats()
                    .filter_map(|(at, format)| Some((moved_cell(edit, at)?, format)))
                    .collect::<Vec<_>>(),
            );
        next = next.with_text_sources(
            definitions
                .text_sources()
                .iter()
                .filter_map(|(at, source)| Some((moved_cell(edit, *at)?, source.clone())))
                .collect(),
        );
        // Chart anchors and references keep their source coordinate basis; the host and save
        // apply the existing structural transforms when they project or write them.
        for (sheet, setup) in definitions.page_setups() {
            let mut setup = setup.clone();
            if sheet == edit.sheet() {
                let same = if edit.axis() == Axis::Rows {
                    &mut setup.row_breaks
                } else {
                    &mut setup.column_breaks
                };
                *same = same
                    .iter()
                    .filter_map(|b| {
                        let mut b = *b;
                        b.id = if b.id == 0 {
                            0
                        } else {
                            moved_position(edit, b.id)?
                        };
                        Some(b)
                    })
                    .collect();
            }
            next = next.with_page_setup(sheet, setup);
        }
        for (sheet, charts) in definitions.all_charts() {
            let charts = charts.iter().cloned().filter_map(|mut chart| {
                // A chart of this session has no source to keep to: it moves here, and goes with its cells.
                if chart.made {
                    if sheet == edit.sheet() {
                        chart.anchor = moved_anchor(edit, &chart.anchor, chart.edit_as.as_deref())?;
                    }
                    for text in chart.formulas_mut() {
                        if let Some(moved) = rewriter.name(self, text, NameScope::Sheet(sheet), &change) {
                            *text = moved;
                        }
                    }
                }
                Some(chart)
            });
            next = next.with_charts(sheet, charts.collect());
        }
        // Drawing objects and sparklines keep their stored anchors and references: what the page shows moves them
        // through the session's axis edits, and the save moves them in their parts (dc-zjsg.4, dc-zjsg.7). An object of
        // this session moves here (dc-nje6x).
        for (sheet, shapes) in definitions.all_shapes() {
            let mut shapes = shapes.to_vec();
            for shape in &mut shapes {
                for text in shape.current_text_links_mut() {
                    if let Some(moved) = rewriter.name(self, text, NameScope::Sheet(sheet), &change) {
                        *text = moved;
                    }
                }
                if shape.made
                    && sheet == edit.sheet()
                    && let Some(anchor) = moved_anchor(edit, &shape.anchor, shape.edit_as.as_deref())
                {
                    shape.anchor = anchor;
                }
            }
            next = next.with_shapes(sheet, shapes);
        }
        for (sheet, controls) in definitions.all_controls() {
            next = next.with_controls(sheet, controls.to_vec());
        }
        for (sheet, groups) in definitions.all_sparklines() {
            next = next.with_sparklines(sheet, groups.to_vec());
        }
        for (sheet, filter) in definitions.auto_filters() {
            let mut filter = filter.clone();
            if sheet == edit.sheet() {
                let Some(area) = moved_area(edit, filter.area) else {
                    continue;
                };
                let given = moved_area(edit, filter.given_area());
                filter.taken_in = given.map_or(0, |given| area.last().row().saturating_sub(given.last().row()));
                filter.area = area;
                if edit.axis() == Axis::Rows {
                    filter.filtered_rows = filter
                        .filtered_rows
                        .iter()
                        .filter_map(|r| moved_position(edit, *r))
                        .filter(|r| *r > area.first().row() && *r <= area.last().row())
                        .collect();
                } else {
                    filter.move_columns(|column| moved_position(edit, column));
                }
            }
            next = next.with_auto_filter(sheet, Some(filter));
        }

        if edit.axis() == Axis::Rows {
            let edits: Vec<_> = next
                .axis_layouts()
                .bands(edit.sheet(), Axis::Rows)
                .map(|(i, f)| crate::AxisFormatEdit::new(edit.sheet(), Axis::Rows, i, f).unwrap())
                .collect();
            next = next.with_axis_formats(edits);
        }
        for (sheet, rules) in definitions.all_validations() {
            let rules = rules
                .iter()
                .filter_map(|rule| {
                    let &(t, l, _, _) = rule.areas.first()?;
                    let old = CellKey::new(sheet, t, l).ok()?;
                    let mut rule = rule.clone();
                    rule.areas = rule
                        .areas
                        .iter()
                        .filter_map(|&(t, l, b, r)| {
                            let area = GridArea::new(
                                CellKey::new(sheet, t, l).ok()?,
                                CellKey::new(sheet, b, r).ok()?,
                            )
                            .ok()?;
                            let area = moved_area(edit, area)?;
                            Some((
                                area.first().row(),
                                area.first().column(),
                                area.last().row(),
                                area.last().column(),
                            ))
                        })
                        .collect();
                    if rule.areas.is_empty() {
                        return None;
                    }
                    let &(t, l, _, _) = rule.areas.first()?;
                    let new = CellKey::new(sheet, t, l).ok()?;
                    let survivor = source_cell(edit, new)?;
                    for formula in [&mut rule.formula1, &mut rule.formula2]
                        .into_iter()
                        .flatten()
                    {
                        if let Ok(mut text) = FormulaText::new(ExcelText::from_utf16_code_units(
                            formula.encode_utf16().collect(),
                        )) {
                            if survivor != old {
                                text = rewriter
                                    .relocate(self, &text, old, survivor)
                                    .unwrap_or(text);
                            }
                            text = rewriter
                                .formula(self, &text, survivor, &change)
                                .unwrap_or(text);
                            *formula = text
                                .text()
                                .to_string_lossy()
                                .trim_start_matches('=')
                                .to_owned();
                        }
                    }
                    Some(rule)
                })
                .collect();
            next = next.with_validations(sheet, rules);
        }
        let watched = definitions.watches(edit.sheet());
        if !watched.is_empty() {
            next = next.with_watches(edit.sheet(), watched.iter().filter_map(|at| moved_cell(edit, *at)).collect());
        }
        for (sheet, areas) in definitions.all_merges() {
            next = next.with_merges(
                sheet,
                areas.iter().filter_map(|a| moved_area(edit, *a)).collect(),
            );
        }
        for (sheet, links) in definitions.all_review_links() {
            next = next.with_review_links(
                sheet,
                links
                    .iter()
                    .filter_map(|l| {
                        let mut l = l.clone();
                        l.area = moved_area(edit, l.area)?;
                        Some(l)
                    })
                    .collect(),
            );
        }
        for (sheet, notes) in definitions.all_review_notes() {
            let notes = notes
                .iter()
                .filter_map(|n| {
                    let mut n = n.clone();
                    let to = moved_cell(edit, n.at)?;
                    n.frame = n.frame.map(|frame| frame.moved(edit, n.at, to));
                    n.at = to;
                    Some(n)
                })
                .collect();
            next = next.with_review_notes(sheet, notes);
        }
        for (sheet, rules) in definitions.all_conditional_rules() {
            let rules = rules
                .iter()
                .filter_map(|rule| {
                    let old = rule.origin()?;
                    let mut rule = rule.clone();
                    rule.areas = rule
                        .areas
                        .iter()
                        .filter_map(|a| moved_area(edit, *a))
                        .collect();
                    // The first cell may go: the formulas are then those of the first one that stays.
                    let survivor = source_cell(edit, rule.origin()?)?;
                    for formula in rule.formulas.iter_mut().chain(&mut rule.threshold_formulas) {
                        // A file can hold an empty formula, which stays as it is.
                        let Ok(text) = FormulaText::new(ExcelText::from_utf16_code_units(
                            formula.encode_utf16().collect(),
                        )) else {
                            continue;
                        };
                        let copied = if survivor == old { None } else { rewriter.relocate(self, &text, old, survivor) };
                        let text = copied.as_ref().unwrap_or(&text);
                        if let Some(next) = rewriter.formula(self, text, survivor, &change).or_else(|| copied.clone()) {
                            *formula = next
                                .text()
                                .to_string_lossy()
                                .trim_start_matches('=')
                                .to_owned();
                        }
                    }
                    Some(rule)
                })
                .collect();
            next = next.with_conditional_rules(sheet, rules);
        }
        let layout = parts.layout.with_anchors(|area| moved_area(edit, area));
        let view_part = parts.view_part.mapped(self.sheets(), |area, spill| {
            if spill {
                moved_cell(edit, area.first()).map(GridArea::cell)
            } else {
                moved_area(edit, area)
            }
        }).map(Arc::new).unwrap_or(parts.view_part);
        let view_part = view_part.without_gone_tables(definitions.tables(), next.tables()).map(Arc::new).unwrap_or(view_part);
        self.rebuilt(
            Parts {
                sheets: parts.sheets,
                cells,
                layout,
                view_part,
                definitions: next,
            },
            self.revision(),
        )
    }

    fn rewritten_rules(
        &self,
        rewriter: &dyn FormulaRewriter,
        change: &StructuralChange,
        mut definitions: Definitions,
    ) -> Definitions {
        let formula = |text: &mut String, at: CellKey| {
            if let Ok(f) = FormulaText::new(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            )) && let Some(next) = rewriter.formula(self, &f, at, change)
            {
                *text = next
                    .text()
                    .to_string_lossy()
                    .trim_start_matches('=')
                    .to_owned();
            }
        };
        for (sheet, rules) in self.definitions().all_validations() {
            let mut rules = rules.to_vec();
            for rule in &mut rules {
                if let Some(&(r, c, _, _)) = rule.areas.first() {
                    let at = CellKey::new(sheet, r, c).expect("validation origin");
                    for text in [&mut rule.formula1, &mut rule.formula2]
                        .into_iter()
                        .flatten()
                    {
                        formula(text, at);
                    }
                }
            }
            definitions = definitions.with_validations(sheet, rules);
        }
        for (sheet, rules) in self.definitions().all_conditional_rules() {
            let mut rules = rules.to_vec();
            for rule in &mut rules {
                if let Some(at) = rule.origin() {
                    for text in rule.formulas.iter_mut().chain(&mut rule.threshold_formulas) {
                        formula(text, at);
                    }
                }
            }
            definitions = definitions.with_conditional_rules(sheet, rules);
        }
        definitions
    }

    /// Chart series formulas and table column formulas rewritten for a sheet rename or removal:
    /// the formulas Excel keeps beside the cells (`c:f`, `calculatedColumnFormula`) name sheets
    /// as a defined name's formula does.
    fn rewritten_objects(
        &self,
        rewriter: &dyn FormulaRewriter,
        change: &StructuralChange,
        mut definitions: Definitions,
    ) -> Definitions {
        let text = |text: &mut String| {
            if let Some(next) = rewriter.name(self, text, NameScope::Workbook, change) {
                *text = next;
            }
        };
        for (sheet, charts) in self.definitions().all_charts() {
            let mut charts = charts.to_vec();
            for chart in &mut charts {
                chart.formulas_mut().for_each(&text);
            }
            definitions = definitions.with_charts(sheet, charts);
        }
        for (sheet, shapes) in self.definitions().all_shapes().filter(|(_, shapes)| shapes.iter().any(crate::Shape::shows_a_cell)) {
            let mut shapes = shapes.to_vec();
            shapes.iter_mut().flat_map(crate::Shape::text_links_mut).for_each(&text);
            definitions = definitions.with_shapes(sheet, shapes);
        }
        // What a control is linked to and a sparkline shows is on its own sheet where it names none.
        let own = |text: &mut String, sheet: SheetId| {
            if let Some(next) = rewriter.name(self, text, NameScope::Sheet(sheet), change) {
                *text = next;
            }
        };
        for sheet in self.sheets().iter().map(SheetEntry::id) {
            let mut controls = self.definitions().controls(sheet).to_vec();
            for text in controls.iter_mut().flat_map(|control| [&mut control.link, &mut control.range]).flatten() {
                own(text, sheet);
            }
            if controls != self.definitions().controls(sheet) {
                definitions = definitions.with_controls(sheet, controls);
            }
            let mut groups = self.definitions().sparklines(sheet).to_vec();
            for text in groups.iter_mut().flat_map(|group| group.sparklines.iter_mut().map(|line| &mut line.data).chain(&mut group.dates)) {
                own(text, sheet);
            }
            if groups != self.definitions().sparklines(sheet) {
                definitions = definitions.with_sparklines(sheet, groups);
            }
        }
        let mut tables = self.definitions().tables().to_vec();
        for table in &mut tables {
            for formula in table.column_formulas.iter_mut().chain(&mut table.totals_formulas).flatten() {
                text(formula);
            }
        }
        definitions.with_tables(tables)
    }

    fn sheet_edit(
        &self,
        operation: usize,
        edit: &SheetEdit,
        rewriter: &dyn FormulaRewriter,
        issue_sheet: &mut dyn FnMut() -> SheetId,
    ) -> Result<Arc<ModelRoot>, ApplyError> {
        let mut parts = self.parts();
        let position_of = |parts: &Parts, sheet: SheetId| {
            parts
                .sheets
                .iter()
                .position(|entry| entry.id() == sheet)
                .ok_or(ApplyError::UnknownSheet { operation, sheet })
        };
        match edit {
            SheetEdit::Insert {
                key,
                name,
                position,
            }
            | SheetEdit::InsertChartSheet {
                key,
                name,
                position,
            } => {
                let id = issue_sheet();
                let at = (position.get() as usize - 1).min(parts.sheets.len());
                let kind = if matches!(edit, SheetEdit::InsertChartSheet { .. }) {
                    crate::SheetKind::Chart
                } else {
                    crate::SheetKind::Worksheet
                };
                parts.sheets.insert(
                    at,
                    SheetEntry::new(id, *key, name.clone(), SheetVisibility::Visible).with_kind(kind),
                );
                parts.cells.insert(id, SheetPages::default());
            }
            SheetEdit::Rename { sheet, name } => {
                let at = position_of(&parts, *sheet)?;
                if let Some(pivots) = self.pivots_after_rename(*sheet, &name.text().to_string_lossy()) {
                    parts.definitions = parts.definitions.with_pivots(pivots);
                }
                let change = StructuralChange::RenameSheet {
                    sheet: *sheet,
                    name: name.clone(),
                };
                parts.cells = self.rewritten_cells(rewriter, &change, parts.cells);
                let names = self.rewritten_names(rewriter, &change, parts.definitions.names());
                parts.definitions = self.rewritten_objects(
                    rewriter,
                    &change,
                    self.rewritten_rules(rewriter, &change, parts.definitions.with_names(names)),
                );
                let entry = &parts.sheets[at];
                let old = entry.name().text().to_string_lossy();
                if let Some(view_part) = parts.view_part.with_sheet_renamed(&old, &name.text().to_string_lossy()) {
                    parts.view_part = Arc::new(view_part);
                }
                parts.sheets[at] =
                    SheetEntry::new(entry.id(), entry.key(), name.clone(), entry.visibility()).with_kind(entry.kind()).with_lotus_evaluation(entry.lotus_evaluation());
            }
            SheetEdit::Move { sheet, position } => {
                let at = position_of(&parts, *sheet)?;
                let to = (position.get() as usize - 1).min(parts.sheets.len() - 1);
                // A 3-D span with the moved sheet at an end, moved across its other end, is
                // rewritten (dc-6u6r3); the rewriter reads the order before the move.
                let change = StructuralChange::MoveSheet { sheet: *sheet, to };
                parts.cells = self.rewritten_cells(rewriter, &change, parts.cells);
                let names = self.rewritten_names(rewriter, &change, parts.definitions.names());
                parts.definitions = self.rewritten_objects(
                    rewriter,
                    &change,
                    self.rewritten_rules(rewriter, &change, parts.definitions.with_names(names)),
                );
                let entry = parts.sheets.remove(at);
                parts.sheets.insert(to, entry);
            }
            SheetEdit::Remove { sheet } => {
                let at = position_of(&parts, *sheet)?;
                let change = StructuralChange::RemoveSheet { sheet: *sheet };
                parts.cells = self.rewritten_cells(rewriter, &change, parts.cells);
                parts.cells.remove(sheet);
                let names = self.rewritten_names(rewriter, &change, parts.definitions.names());
                parts.definitions = self
                    .rewritten_objects(
                        rewriter,
                        &change,
                        self.rewritten_rules(
                            rewriter,
                            &change,
                            parts.definitions.with_names(names),
                        ),
                    )
                    .without_sheet(*sheet);
                parts.sheets.remove(at);
                if let Some(view_part) = parts.view_part.mapped(self.sheets(), |area, _| (area.sheet() != *sheet).then_some(area)) {
                    parts.view_part = Arc::new(view_part);
                }
                for table in self.definitions().tables().iter().filter(|table| table.sheet == *sheet) {
                    if let Some(view_part) = parts.view_part.with_table_gone(&table.display_name) {
                        parts.view_part = Arc::new(view_part);
                    }
                }
                parts.layout = parts
                    .layout
                    .with_anchors(|area| (area.sheet() != *sheet).then_some(area));
            }
            SheetEdit::SetVisibility { sheet, visibility } => {
                let at = position_of(&parts, *sheet)?;
                let entry = &parts.sheets[at];
                parts.sheets[at] =
                    SheetEntry::new(entry.id(), entry.key(), entry.name().clone(), *visibility).with_kind(entry.kind()).with_lotus_evaluation(entry.lotus_evaluation());
            }
        }
        Ok(self.rebuilt(parts, self.revision()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::{RowHidden, Table, UnloadedCell};
    use crate::layout::SkinLayout;
    use crate::op::AxisChange;
    use crate::revision::AuthoredRevision;
    use crate::sheet::{SheetKey, SheetName};
    use calc_value::{ExcelText, IdAllocator};

    /// Leaves every formula as it is.
    struct Unchanged;

    impl FormulaRewriter for Unchanged {
        fn relocate(
            &self,
            _: &ModelRoot,
            formula: &FormulaText,
            _: CellKey,
            _: CellKey,
        ) -> Option<FormulaText> {
            Some(formula.clone())
        }

        fn formula(
            &self,
            _: &ModelRoot,
            _: &FormulaText,
            _: CellKey,
            _: &StructuralChange,
        ) -> Option<FormulaText> {
            None
        }

        fn name(
            &self,
            _: &ModelRoot,
            _: &str,
            _: NameScope,
            _: &StructuralChange,
        ) -> Option<String> {
            None
        }
    }

    /// Inserted and deleted rows and columns move the cells across the edges of the pages, and the pages before them
    /// stay shared with the workbook before the edit.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pages_before_an_edit_stay_shared() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheets = [ids.issue().unwrap(), ids.issue().unwrap()];
        let at = |sheet: usize, row, column| CellKey::new(sheets[sheet], row, column).unwrap();
        let number = |x: u32| CellInput::Number(crate::input::FiniteNumber::new(f64::from(x)).unwrap());
        let entry = |sheet: usize, name: &str| {
            SheetEntry::new(
                sheets[sheet],
                SheetKey::new(sheet as u32 + 1),
                SheetName::new(ExcelText::from_interop_assignment(name)).unwrap(),
                SheetVisibility::Visible,
            )
        };
        let places: Vec<(u32, u32)> = [1, 255, 256, 257, 300, 512, 513, 1000].into_iter().flat_map(|row| [1, 16, 17, 40].map(|column| (row, column))).collect();
        let cells = |sheet| places.iter().map(move |&(row, column)| (at(sheet, row, column), number(row * 100 + column)));
        let root = ModelRoot::with_definitions(
            AuthoredRevision::new(0),
            vec![entry(0, "One"), entry(1, "Two")],
            cells(0).chain(cells(1)),
            SkinLayout::default(),
            Definitions::default(),
        )
        .unwrap();
        for (axis, change, first, count, shared) in [
            (Axis::Rows, AxisChange::Insert, 300, 2, 3),
            (Axis::Rows, AxisChange::Insert, 257, 256, 3),
            (Axis::Rows, AxisChange::Delete, 256, 2, 0),
            (Axis::Rows, AxisChange::Delete, 513, 600, 6),
            (Axis::Columns, AxisChange::Insert, 17, 1, 4),
            (Axis::Columns, AxisChange::Delete, 16, 1, 0),
        ] {
            let edit = AxisEdit::new(sheets[0], axis, change, first, count).unwrap();
            let batch = OpBatch { base: AuthoredRevision::new(0), operations: vec![WorkbookOp::EditAxis(edit)] };
            let next = root.apply_structural(&batch, &Unchanged, &mut || unreachable!()).unwrap();
            let expected: BTreeMap<CellKey, CellInput> = cells(0).filter_map(|(at, input)| Some((moved_cell(edit, at)?, input))).collect();
            let held: BTreeMap<CellKey, CellInput> = next.sheet_cells(sheets[0]).unwrap().map(|(at, input)| (at, input.clone())).collect();
            assert_eq!(held, expected, "{edit:?}");
            let same = |sheet: usize| {
                let old: Vec<_> = root.pages(sheets[sheet]).unwrap().collect();
                next.pages(sheets[sheet]).unwrap().filter(|page| old.iter().any(|own| Arc::ptr_eq(own, page))).count()
            };
            assert_eq!((same(0), same(1)), (shared, root.pages(sheets[1]).unwrap().count()), "{edit:?}");
        }
    }

    /// Rows inserted move the cells, the table, the array formula, the unloaded cell and the
    /// hidden rows below them; rows deleted remove those inside them.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn definitions_move_with_the_rows() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let s = ids.issue().unwrap();
        let at = |row, column| CellKey::new(s, row, column).unwrap();
        let area = |a, b| GridArea::new(a, b).unwrap();
        let number = |x: f64| CellInput::Number(crate::input::FiniteNumber::new(x).unwrap());
        let formula = CellInput::Formula(
            FormulaText::new(ExcelText::from_interop_assignment("{1;2}")).unwrap(),
        );
        let table = Table {
            insert_row: false,
            id: 1,
            style: Default::default(),
            filter: None,
            totals_functions: vec![],
            totals_labels: vec![],
            opaque: false,
            axis_opaque: false,
            column_formulas: vec![],
            column_formats: vec![],
            column_ids: vec![],
            words: Default::default(),
            last_column_id: 0,
            source: None,
            totals_formulas: vec![],
            sorted: vec![],
            name: "T".into(),
            display_name: "T".into(),
            part: "t".into(),
            sheet: s,
            area: area(at(5, 1), at(7, 2)),
            header_rows: 1,
            totals_rows: 0,
            columns: vec!["A".into(), "B".into()],
        };
        let definitions = Definitions::new(
            [crate::definitions::ArrayFormula::new(
                area(at(10, 1), at(11, 1)),
                crate::definitions::ArrayKind::Legacy,
            )],
            vec![],
            vec![table],
            [(at(12, 1), UnloadedCell::DataTable)],
        )
        .with_hidden_rows([(s, 6, RowHidden::Manual), (s, 2, RowHidden::Manual)]);
        let root = ModelRoot::with_definitions(
            AuthoredRevision::new(0),
            vec![SheetEntry::new(
                s,
                SheetKey::new(1),
                SheetName::new(ExcelText::from_interop_assignment("S")).unwrap(),
                SheetVisibility::Visible,
            )],
            [
                (at(1, 1), number(1.0)),
                (at(6, 1), number(6.0)),
                (at(10, 1), formula),
            ],
            SkinLayout::default(),
            definitions,
        )
        .unwrap();
        let insert = AxisEdit::new(s, Axis::Rows, AxisChange::Insert, 3, 2).unwrap();
        let batch = OpBatch {
            base: AuthoredRevision::new(0),
            operations: vec![WorkbookOp::EditAxis(insert)],
        };
        let next = root
            .apply_structural(&batch, &Unchanged, &mut || unreachable!())
            .unwrap();
        assert_eq!(next.revision(), AuthoredRevision::new(1));
        assert_eq!(next.cell(at(8, 1)), Some(&number(6.0)));
        assert_eq!(next.cell(at(1, 1)), Some(&number(1.0)));
        let moved = next.definitions();
        assert_eq!(moved.tables()[0].area, area(at(7, 1), at(9, 2)));
        assert_eq!(
            moved.array(at(12, 1)).map(|a| a.area()),
            Some(area(at(12, 1), at(13, 1)))
        );
        assert!(moved.unloaded(at(14, 1)).is_some());
        assert_eq!(
            moved
                .hidden_rows_all()
                .map(|(_, row, _)| row)
                .collect::<Vec<_>>(),
            [2, 8]
        );
        // Rows 7 to 9 deleted: the table goes with them, and the hidden row 8.
        let delete = AxisEdit::new(s, Axis::Rows, AxisChange::Delete, 7, 3).unwrap();
        let batch = OpBatch {
            base: AuthoredRevision::new(1),
            operations: vec![WorkbookOp::EditAxis(delete)],
        };
        let after = next
            .apply_structural(&batch, &Unchanged, &mut || unreachable!())
            .unwrap();
        assert!(after.definitions().tables().is_empty());
        assert_eq!(
            after
                .definitions()
                .hidden_rows_all()
                .map(|(_, row, _)| row)
                .collect::<Vec<_>>(),
            [2]
        );
        assert_eq!(
            after
                .cell(at(9, 1))
                .map(|input| matches!(input, CellInput::Formula(_))),
            Some(true)
        );
    }
}

/// A table's column lists after columns are inserted into (strictly inside its span) or deleted from it. Returns the
/// columns inserted, as (worksheet column, name); `check_axis_edit` in calc-doc admits these edits only for tables
/// whose columns are plain.
fn edit_table_columns(
    edit: AxisEdit,
    before: GridArea,
    table: &mut crate::definitions::Table,
) -> Vec<(u32, String)> {
    let (left, right) = (before.first().column(), before.last().column());
    let mut inserted = Vec::new();
    match edit.change() {
        crate::op::AxisChange::Delete => {
            let (from, to) = (edit.first().max(left), edit.last().min(right));
            if from > to {
                return inserted;
            }
            let (a, b) = ((from - left) as usize, (to - left) as usize);
            fn cut<T>(list: &mut Vec<T>, a: usize, b: usize) {
                if a < list.len() {
                    list.drain(a..=b.min(list.len() - 1));
                }
            }
            cut(&mut table.columns, a, b);
            cut(&mut table.totals_functions, a, b);
            cut(&mut table.totals_labels, a, b);
            let calculated = table.column_formulas.iter().any(Option::is_some);
            cut(&mut table.column_formulas, a, b);
            // The table's last calculated column is gone, and with it what its source was kept for.
            if calculated && !table.axis_opaque && table.column_formulas.iter().all(Option::is_none) {
                table.opaque = false;
            }
            cut(&mut table.column_formats, a, b);
            cut(&mut table.column_ids, a, b);
            cut(&mut table.totals_formulas, a, b);
            table.sorted.retain(|key| !(a as u32..=b as u32).contains(&key.column));
            for key in table.sorted.iter_mut().filter(|key| key.column > b as u32) {
                key.column -= (b - a + 1) as u32;
            }
        }
        crate::op::AxisChange::Insert => {
            if !(left < edit.first() && edit.first() <= right) {
                return inserted;
            }
            let at = (edit.first() - left) as usize;
            for key in table.sorted.iter_mut().filter(|key| key.column >= at as u32) {
                key.column += edit.count();
            }
            for k in 0..edit.count() as usize {
                // Excel names a new table column after the column on its left (measured, m7-names).
                let name = crate::table_names::added_column_name(&table.columns, at + k);
                table.columns.insert(at + k, name.clone());
                fn pad<T: Default>(list: &mut Vec<T>, at: usize) {
                    if at <= list.len() {
                        list.insert(at, T::default());
                    }
                }
                pad(&mut table.totals_functions, at + k);
                pad(&mut table.totals_labels, at + k);
                pad(&mut table.column_formulas, at + k);
                pad(&mut table.column_formats, at + k);
                let id = table.new_column_id();
                table.column_ids.insert((at + k).min(table.column_ids.len()), id);
                pad(&mut table.totals_formulas, at + k);
                inserted.push((edit.first() + k as u32, name));
            }
        }
    }
    inserted
}

// Pivots under a row or column edit (dc-8wp.16, measured in tests/fixtures/pivot/m5-structure):
// - the output moves with a row or column inserted at or before its first row or column, or deleted wholly
//   before it; an edit after it leaves it; an insert from its second row or column to its last, or a delete
//   that overlaps part of it, is refused (Excel: "We can't make this change for the selected cells because it
//   will affect a PivotTable."); a delete that covers all of its rows or columns removes the pivot, its cache
//   staying, as Excel does;
// - a worksheet-range source follows the edit as a reference range does ([`moved_run`]); a range all of which
//   is deleted keeps its text (a refresh then fails, as in Excel); a table source follows its table.
// - a source that is a defined name follows its name, and one in another file or in the data model stays as it is.
// What could not be read keeps the refusal: a PivotTable on the edited sheet, or any of the records.

/// Why a pivot cannot follow a row or column edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotEditRefusal {
    /// A PivotTable of the sheet, or the records of one, could not be read.
    Unplaceable,
    /// The edit lands inside a pivot's output.
    InsideOutput { table: String },
}

impl PivotEditRefusal {
    /// The text a person is told; the second is Excel's own (16.0.20527).
    pub fn message(&self) -> &'static str {
        match self {
            PivotEditRefusal::Unplaceable => {
                "We can't make this change: DNA Calc could not read a PivotTable of this workbook, which may read or cover these cells (dc-8wp.16)"
            }
            PivotEditRefusal::InsideOutput { .. } => {
                "We can't make this change for the selected cells because it will affect a PivotTable. Use the field list to change the report. If you are trying to insert or delete cells, move the PivotTable and try again."
            }
        }
    }
}

/// Whole columns or rows, such as `A:D` or `$2:$14`: which of the two, the first and the last.
fn whole_run(text: &str) -> Option<(Axis, u32, u32)> {
    let text = text.replace('$', "");
    let (first, last) = text.split_once(':')?;
    let (axis, ends) = if let (Ok(first), Ok(last)) = (first.parse(), last.parse()) {
        (Axis::Rows, (first, last))
    } else {
        let column = |letters: &str| parse_source_range(&format!("{letters}1")).map(|(_, column, _, _)| column);
        let letters = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphabetic());
        if !letters(first) || !letters(last) {
            return None;
        }
        (Axis::Columns, (column(first)?, column(last)?))
    };
    (ends.0 >= 1 && ends.0 <= ends.1).then_some((axis, ends.0, ends.1))
}

/// `B2:E14` or `$B$2:$E$14` or one cell, as (top, left, bottom, right).
fn parse_source_range(text: &str) -> Option<(u32, u32, u32, u32)> {
    fn cell(text: &str) -> Option<(u32, u32)> {
        let text = text.replace('$', "");
        let split = text.find(|c: char| c.is_ascii_digit())?;
        let (letters, digits) = text.split_at(split);
        if letters.is_empty() || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let column = letters.bytes().try_fold(0u32, |n, b| {
            n.checked_mul(26)?
                .checked_add(u32::from(b.to_ascii_uppercase() - b'A') + 1)
        })?;
        let row: u32 = digits.parse().ok()?;
        (row >= 1 && column >= 1).then_some((row, column))
    }
    let (first, last) = text.split_once(':').unwrap_or((text, text));
    let (top, left) = cell(first)?;
    let (bottom, right) = cell(last)?;
    (top <= bottom && left <= right).then_some((top, left, bottom, right))
}

impl ModelRoot {
    /// The pivot state after `edit`, `None` when nothing changes.
    pub fn pivots_after_axis_edit(
        &self,
        edit: AxisEdit,
    ) -> Result<Option<Arc<crate::pivot::PivotState>>, PivotEditRefusal> {
        let pivots = self.definitions().pivots();
        if pivots.tables().next().is_none() {
            return Ok(None);
        }
        if !pivots.caches.issues.is_empty()
            || pivots.sheets.get(&edit.sheet()).is_some_and(|s| !s.issues.is_empty())
        {
            return Err(PivotEditRefusal::Unplaceable);
        }
        let Some(name) = self
            .sheet_by_id(edit.sheet())
            .map(|s| calc_value::fold_workbook_name(&s.name().text().to_string_lossy()))
        else {
            return Ok(None);
        };
        let mut next = (**pivots).clone();
        let mut changed = false;
        // Outputs.
        for sheet in next.sheets.values_mut() {
            let mut removed = Vec::new();
            for (position, table) in sheet.tables.iter_mut().enumerate() {
                if table.area.sheet() != edit.sheet() {
                    continue;
                }
                // The report filters keep their distance to the table, so the edit may not come between them either.
                let extent = table.extent();
                let (first, last) = (extent.first(), extent.last());
                let (lo, hi) = match edit.axis() {
                    Axis::Rows => (first.row(), last.row()),
                    Axis::Columns => (first.column(), last.column()),
                };
                let inside = match edit.change() {
                    AxisChange::Insert => lo < edit.first() && edit.first() <= hi,
                    AxisChange::Delete => {
                        let overlaps = edit.first() <= hi && edit.last() >= lo;
                        if overlaps && edit.first() <= lo && edit.last() >= hi {
                            // All of the output goes with its rows or columns: Excel removes the pivot.
                            removed.push(position);
                            continue;
                        }
                        overlaps
                    }
                };
                if inside {
                    return Err(PivotEditRefusal::InsideOutput {
                        table: table.name.clone(),
                    });
                }
                if let Some(area) = moved_area(edit, table.area)
                    && area != table.area
                {
                    table.area = area;
                    changed = true;
                }
            }
            for position in removed.into_iter().rev() {
                sheet.tables.remove(position);
                changed = true;
            }
        }
        // Sources.
        let mut caches = BTreeMap::new();
        for cache in pivots.caches.caches.values() {
            // A source by name follows its name or table; one in another file or in the data model isn't here.
            let (Some(sheet), Some(range), None) = (&cache.source_sheet, &cache.source_range, &cache.source_part) else {
                continue;
            };
            if cache.source_type != "worksheet" || cache.source_name.is_some() || calc_value::fold_workbook_name(sheet) != name {
                continue;
            }
            let (whole, (top, left, bottom, right)) = match whole_run(range) {
                // Whole columns stay where rows are inserted, and the other way round.
                Some((axis, _, _)) if axis != edit.axis() => continue,
                Some((Axis::Rows, first, last)) => (true, (first, 1, last, 1)),
                Some((Axis::Columns, first, last)) => (true, (1, first, 1, last)),
                None => (false, parse_source_range(range).ok_or(PivotEditRefusal::Unplaceable)?),
            };
            let (start, end) = match edit.axis() {
                Axis::Rows => (top, bottom),
                Axis::Columns => (left, right),
            };
            // All of the range deleted: the text stays and a refresh finds nothing, as in Excel.
            let Some((start, end)) = moved_run(edit, start, end) else {
                continue;
            };
            let (top, bottom, left, right) = match edit.axis() {
                Axis::Rows => (start, end, left, right),
                Axis::Columns => (top, bottom, start, end),
            };
            let text = if whole && edit.axis() == Axis::Rows {
                format!("{top}:{bottom}")
            } else if whole {
                format!("{}:{}", column_letters(left), column_letters(right))
            } else if (top, left) == (bottom, right) && !range.contains(':') {
                format!("{}{}", column_letters(left), top)
            } else {
                format!(
                    "{}{}:{}{}",
                    column_letters(left),
                    top,
                    column_letters(right),
                    bottom
                )
            };
            if &text != range {
                let mut moved = (**cache).clone();
                moved.source_range = Some(text);
                caches.insert(cache.id, Arc::new(moved));
            }
        }
        for (id, cache) in caches {
            next.caches.caches.insert(id, cache);
            changed = true;
        }
        Ok(changed.then(|| Arc::new(next)))
    }
}
