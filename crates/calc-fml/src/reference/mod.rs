//! Typed Excel reference binding and value access, without a calculation engine.
//!
//! [`bind_references`] walks a parsed formula and binds each grid reference it holds (A1 or R1C1
//! cells and rectangles, whole rows and columns, unqualified or qualified by one sheet) against a
//! [`ReferenceCatalog`] and the formula's [`FormulaAnchor`], giving a typed [`ReferenceOperand`]
//! per reference. An operand records each row and column as [`AxisRef::Absolute`] or as an
//! [`AxisRef::Relative`] offset from the anchor, so it is the same value for every cell a formula
//! is copied to: `=B3` entered in C5 and `=E8` entered in F10 bind to equal operands, and so does
//! `=R[-2]C[-1]` in R1C1 notation anywhere. The ends of a rectangle or of a run of rows or columns
//! are held in an order that does not depend on the anchor either, so `=R[-2]C[-1]:R7C4` is one
//! operand wherever it is bound. [`ReferenceOperand::instantiate`] places an operand at
//! an anchor and gives the [`GridArea`] it names there, or the typed [`PlacementError`] (a
//! worksheet `#REF!`) when the area would leave the grid or names a deleted sheet or deleted
//! cells.
//!
//! A [`ReferenceReader`] supplies the values of an area: [`read_cells`] asks it for one area by
//! its typed coordinates and receives row-major [`CellRun`]s that borrow stored values and keep
//! blank cells apart from cells the reader cannot supply.
//!
//! Reference text that a formula computes, as INDIRECT reads it, is bound for the evaluator with
//! the same spelling, ordering and catalogue, under INDIRECT's own grammar (the `text` module).
//!
//! The catalogue and the reader are the only ways in to workbook state, and neither receives
//! reference text: the catalogue is asked for a sheet by name, the reader for a [`GridArea`].
//! Anything that holds sheets and cells can implement them, a calculation engine or a small
//! fixture alike.

mod alike;
mod apply_names;
mod bind;
mod notation;
mod read;
mod structured;
mod template;
mod text;
mod transform;
mod written;

pub use alike::{Relocator, written_alike_key};
pub use apply_names::{apply_names, named_area};
pub use bind::{
    CellFormula,
    BindError, BoundName, ExternalBookRef, ExternalOperand, NameBindingProof, NameDefinition,
    NameEvaluationContext, NameProbe, NameScope, NameUse, ReferenceCatalog, ReferenceSite,
    bind_references, is_cell_callee, qualified_name,
};
pub(crate) use bind::{external_name_parts, external_operand, qualified_call, qualified_sheet_call};
pub(crate) use notation::{a1_cell, a1_column, r1c1_reference};
pub use calc_func::TextReference;
pub use read::{
    CellRead, CellRun, ReadContractError, AreaCells, AreaSum, LineSearch, ReferenceReader, SpillExtent, read_cell_by_area,
    read_cells, read_cells_with,
};
pub use structured::{column_index, table_column_of, 
    TableColumnContext, TableInfo, TableLookup, change_table_columns, display_table_references, lose_table, quote_table_column, rename_table,
    rename_table_column, stored_table_references, table_as_range,
};
pub(crate) use structured::structured_axes;
pub use template::{FormulaTemplate, formula_template, template_key, template_key_of_chars};
pub use text::{bind_text, bind_text_without_context};
pub(crate) use text::bind_text_with_spill;
pub use written::{shown_workbook_names, stored_workbook_names, whole_lines, written_references};
pub use transform::{
    EditAxis, Qualify, ReferenceType, StructuralEdit, WrittenQualifier, sheet_qualifier, column_letters, transform_for_workbook, transform_name_for_workbook, convert_defined_name_r1c1, convert_notation,
    convert_notation_with_type, format_sheet_qualifier, read_entry_in_r1c1, relocated, relocated_sorted, relocated_transposed,
    format_sheet_span_qualifier, format_workbook_sheet_qualifier,
    shift_formula_supported, transform_formula, transform_name, with_own_sheet,
};

use calc_func::value::{CellKey, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId, WorksheetErrorCode};

/// The cell a formula belongs to. An unqualified reference names a cell of the anchor's sheet,
/// and a relative row or column is an offset from the anchor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormulaAnchor {
    cell: CellKey,
}

impl FormulaAnchor {
    /// Uses this worksheet cell as the origin for unqualified and relative references.
    pub const fn new(cell: CellKey) -> Self {
        FormulaAnchor { cell }
    }

    /// Returns the cell that supplies the row, column and sheet origin.
    pub const fn cell(self) -> CellKey {
        self.cell
    }

    /// Returns the worksheet used for an unqualified reference.
    pub const fn sheet(self) -> SheetId {
        self.cell.sheet()
    }
}

/// The notation a formula's references are written in. The same text can mean different things
/// in each: `R2C3` is a cell in R1C1 notation and a name in A1 notation, and `B3` the reverse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenceNotation {
    /// `B3`, `$B$3`, `B3:D7`, `2:4`, `B:D`, with `$` marking an absolute row or column.
    A1,
    /// `R3C2`, `R[-2]C[-1]`, `RC`, `R2:R4`, `C[1]`, with brackets marking a relative offset.
    R1C1,
}

/// One coordinate of a reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisRef {
    /// A fixed 1-based row or column: `$3` or `$B` in A1 notation, `R3` or `C2` in R1C1.
    Absolute(u32),
    /// An offset from the anchor's row or column: `3` or `B` in A1 notation (stored as the
    /// distance from the anchor the formula was bound at), `R[-2]`, `C[1]`, `R` or `C` in R1C1.
    Relative(i32),
}

impl AxisRef {
    /// The coordinate this axis names when the anchor's coordinate is `anchor`; it may lie off
    /// the grid.
    pub fn at(self, anchor: u32) -> i64 {
        match self {
            AxisRef::Absolute(index) => i64::from(index),
            AxisRef::Relative(offset) => i64::from(anchor) + i64::from(offset),
        }
    }
}

/// The row and column of one cell of a reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellRef {
    /// The absolute or relative row.
    pub row: AxisRef,
    /// The absolute or relative column.
    pub column: AxisRef,
}

/// What a reference covers on its sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenceShape {
    /// One cell: `B3`, `R[-2]C[-1]`.
    Cell(CellRef),
    /// The rectangle between two cells: `B3:$D$7`. The binder holds each axis's pair in an order
    /// that does not depend on the anchor: two absolute or two relative coordinates by position
    /// (`D7:B3` binds as `B3:D7`), an absolute and a relative one absolute first (`B3:$D$7` binds
    /// as `$D$7:B3`), since those cross as the anchor moves. `first` and `last` are therefore not
    /// always the top-left and bottom-right corners; placing the operand finds those.
    Area {
        /// First endpoint in the canonical binding order.
        first: CellRef,
        /// Second endpoint in the canonical binding order.
        last: CellRef,
    },
    /// Whole rows, every column: `2:$4`, `R[-1]:R[1]`, `R3`, `R`, the pair ordered as an
    /// [`ReferenceShape::Area`]'s rows are.
    Rows {
        /// First row endpoint in the canonical binding order.
        first: AxisRef,
        /// Second row endpoint in the canonical binding order.
        last: AxisRef,
    },
    /// Whole columns, every row: `B:$D`, `C1:C3`, `C[1]`, `C`, the pair ordered as an
    /// [`ReferenceShape::Area`]'s columns are.
    Columns {
        /// First column endpoint in the canonical binding order.
        first: AxisRef,
        /// Second column endpoint in the canonical binding order.
        last: AxisRef,
    },
    /// The `#REF!` Excel writes in place of a reference whose cells were deleted
    /// (`Sheet2!#REF!`): it covers no cell, and placing the operand gives
    /// [`PlacementError::DeletedCells`].
    Deleted,
}

/// The sheet a reference names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SheetTarget {
    /// No qualifier: the sheet of the anchor the operand is placed at, so a formula copied to
    /// another sheet reads that sheet.
    Anchor,
    /// The sheet the catalogue resolved a qualifier (`Sheet2!`, `'Q2 Data'!`) to; it stays put
    /// wherever the formula is copied.
    Sheet(SheetId),
    /// The `#REF!` qualifier Excel writes in place of a deleted sheet (`#REF!A1`). Placing the
    /// operand gives [`PlacementError::DeletedSheet`].
    Deleted,
    /// A run of sheets (`Sheet1:Sheet3!A1`, a 3-D reference): the sheets from `first` to `last`
    /// in the workbook's sheet order, both included, whichever of the two comes first. Compile
    /// expands it into one operand per sheet the catalogue lists
    /// ([`ReferenceCatalog::sheet_span`]); placing a span operand itself gives
    /// [`PlacementError::SheetSpan`].
    Span {
        /// First worksheet as written in the qualifier.
        first: SheetId,
        /// Last worksheet as written in the qualifier.
        last: SheetId,
    },
}

/// A bound grid reference: its sheet and shape, with every coordinate absolute or relative to the
/// anchor. It holds no anchor, so the operands of a formula and of its copies are equal values.
///
/// A reference with an absolute column and a relative row follows the formula's row:
///
/// ```
/// use calc_fml::reference::{AxisRef, CellRef, FormulaAnchor, ReferenceOperand, ReferenceShape, SheetTarget};
/// use calc_func::value::{CellKey, SheetId};
///
/// let sheet = SheetId::from_parts(1, 0);
/// let anchor = FormulaAnchor::new(CellKey::new(sheet, 5, 3).unwrap());
/// let operand = ReferenceOperand {
///     sheet: SheetTarget::Anchor,
///     shape: ReferenceShape::Cell(CellRef {
///         row: AxisRef::Relative(-1),
///         column: AxisRef::Absolute(2),
///     }),
/// };
/// let area = operand.instantiate(anchor).unwrap();
/// assert_eq!(area.first(), CellKey::new(sheet, 4, 2).unwrap());
/// assert_eq!(area.cell_count(), 1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ReferenceOperand {
    /// The worksheet qualifier resolved by the binder.
    pub sheet: SheetTarget,
    /// The reference coordinates before placement at an anchor.
    pub shape: ReferenceShape,
}

/// Why an operand names no area at an anchor. Each is the worksheet error `#REF!` (see
/// [`PlacementError::worksheet_error`]); the variant keeps the cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlacementError {
    /// The reference is qualified by `#REF!`: its sheet was deleted.
    DeletedSheet,
    /// The reference is `#REF!` on its sheet (`Sheet2!#REF!`): its cells were deleted.
    DeletedCells,
    /// A row lands at `resolved`, outside rows 1 to [`MAX_ROWS`].
    RowOffGrid {
        /// The computed, out-of-bounds row.
        resolved: i64,
    },
    /// A column lands at `resolved`, outside columns 1 to [`MAX_COLUMNS`].
    ColumnOffGrid {
        /// The computed, out-of-bounds column.
        resolved: i64,
    },
    /// The operand names a run of sheets ([`SheetTarget::Span`]), which names no one area; compile
    /// places each sheet of the span on its own.
    SheetSpan,
}

impl PlacementError {
    /// The worksheet value of a reference that cannot be placed: `#REF!`. Whether Excel gives
    /// `#REF!` or wraps on every route (copy, fill, R1C1 entry, names) is not measured; the
    /// migration record lists it.
    pub fn worksheet_error(self) -> WorksheetErrorCode {
        match self {
            PlacementError::DeletedSheet
            | PlacementError::DeletedCells
            | PlacementError::RowOffGrid { .. }
            | PlacementError::ColumnOffGrid { .. }
            | PlacementError::SheetSpan => WorksheetErrorCode::Ref,
        }
    }
}

impl ReferenceOperand {
    /// The area this operand names for a formula anchored at `anchor`: its relative coordinates
    /// are offsets from the anchor's, and an unqualified operand lies on the anchor's sheet. The
    /// sheet is checked before the cells, the row of a cell before its column, and the first
    /// corner before the last.
    pub fn instantiate(&self, anchor: FormulaAnchor) -> Result<GridArea, PlacementError> {
        let sheet = match self.sheet {
            SheetTarget::Anchor => anchor.sheet(),
            SheetTarget::Sheet(sheet) => sheet,
            SheetTarget::Deleted => return Err(PlacementError::DeletedSheet),
            SheetTarget::Span { .. } => return Err(PlacementError::SheetSpan),
        };
        let at = anchor.cell();
        let (top, left, bottom, right) = match self.shape {
            ReferenceShape::Cell(cell) => {
                let row = row_at(cell.row, at)?;
                let column = column_at(cell.column, at)?;
                (row, column, row, column)
            }
            ReferenceShape::Area { first, last } => {
                let first_row = row_at(first.row, at)?;
                let first_column = column_at(first.column, at)?;
                let last_row = row_at(last.row, at)?;
                let last_column = column_at(last.column, at)?;
                (first_row, first_column, last_row, last_column)
            }
            ReferenceShape::Rows { first, last } => {
                (row_at(first, at)?, 1, row_at(last, at)?, MAX_COLUMNS)
            }
            ReferenceShape::Columns { first, last } => {
                (1, column_at(first, at)?, MAX_ROWS, column_at(last, at)?)
            }
            ReferenceShape::Deleted => return Err(PlacementError::DeletedCells),
        };
        Ok(area(sheet, top, left, bottom, right))
    }
}

impl ReferenceOperand {
    /// The area this operand names for a formula anchored at `anchor` when it is a reference of
    /// a defined name's formula: as [`ReferenceOperand::instantiate`] places it, except that a
    /// relative row or column wraps around the grid's edge. A file stores a name's references
    /// relative to cell A1 (`Nm!XFD1` for `RC[-1]`), and Excel 16.0 (2026-10-23) reads such a
    /// name at each formula's cell with the offset wrapped: `=LeftCell` for `RC[-1]` in A1 reads
    /// XFD1.
    pub fn instantiate_wrapped(&self, anchor: FormulaAnchor) -> Result<GridArea, PlacementError> {
        let sheet = match self.sheet {
            SheetTarget::Anchor => anchor.sheet(),
            SheetTarget::Sheet(sheet) => sheet,
            SheetTarget::Deleted => return Err(PlacementError::DeletedSheet),
            SheetTarget::Span { .. } => return Err(PlacementError::SheetSpan),
        };
        let at = anchor.cell();
        let row = |axis: AxisRef| wrap(axis, at.row(), MAX_ROWS);
        let column = |axis: AxisRef| wrap(axis, at.column(), MAX_COLUMNS);
        let (top, left, bottom, right) = match self.shape {
            ReferenceShape::Cell(cell) => {
                let (r, c) = (row(cell.row), column(cell.column));
                (r, c, r, c)
            }
            ReferenceShape::Area { first, last } => (
                row(first.row),
                column(first.column),
                row(last.row),
                column(last.column),
            ),
            ReferenceShape::Rows { first, last } => (row(first), 1, row(last), MAX_COLUMNS),
            ReferenceShape::Columns { first, last } => (1, column(first), MAX_ROWS, column(last)),
            ReferenceShape::Deleted => return Err(PlacementError::DeletedCells),
        };
        let (top, bottom) = (top.min(bottom), top.max(bottom));
        let (left, right) = (left.min(right), left.max(right));
        Ok(area(sheet, top, left, bottom, right))
    }
}

impl ReferenceOperand {
    /// The area this operand of a D function's criterion, a formula in `anchor`, names for the
    /// record `record` (from 0) of `records`. Each relative row moves down with the record, and a
    /// reference with one keeps only the rows and columns of `records`: nothing left is #REF!
    /// ([`PlacementError::RowOffGrid`]). One without stays as written (Excel 16.0.20625,
    /// 2026-12-17, over a list in A1:C6: `=$A$2=1` and `=SUM(A:A)` read the sheet, `=D2=1` is
    /// #REF!, `=SUM(2:2)` sums the record, and `=SUM($A$2:A7)` stops at the list's end).
    /// One without a sheet's name moves over the list's sheet, wherever the criterion stands, and one to a sheet other
    /// than the list's stays at the first record (Excel 16.0.20729, engine cases ms-dbcriteria-*).
    pub(crate) fn instantiate_for_record(
        &self,
        wrapped: bool,
        anchor: FormulaAnchor,
        record: u32,
        records: GridArea,
    ) -> Result<GridArea, PlacementError> {
        let placed = if wrapped { self.instantiate_wrapped(anchor) } else { self.instantiate(anchor) };
        let (one, other) = match self.shape {
            ReferenceShape::Cell(cell) => (cell.row, cell.row),
            ReferenceShape::Area { first, last } => (first.row, last.row),
            ReferenceShape::Rows { first, last } => (first, last),
            ReferenceShape::Columns { .. } | ReferenceShape::Deleted => return placed,
        };
        let moves = |axis: AxisRef| matches!(axis, AxisRef::Relative(_));
        let placed = match placed {
            Ok(placed) if moves(one) || moves(other) => placed,
            _ => return placed,
        };
        if placed.sheet() != records.sheet() && self.sheet != SheetTarget::Anchor {
            return Ok(placed);
        }
        let row = |axis: AxisRef| {
            let at = if wrapped {
                i64::from(wrap(axis, anchor.cell().row(), MAX_ROWS))
            } else {
                axis.at(anchor.cell().row())
            };
            if moves(axis) { at + i64::from(record) } else { at }
        };
        let (one, other) = (row(one), row(other));
        let top = one.min(other).max(i64::from(records.first().row()));
        let bottom = one.max(other).min(i64::from(records.last().row()));
        let left = placed.first().column().max(records.first().column());
        let right = placed.last().column().min(records.last().column());
        if top > bottom || left > right {
            return Err(PlacementError::RowOffGrid { resolved: one });
        }
        let on_grid = |row: i64| u32::try_from(row).expect("a row of the list");
        Ok(area(records.sheet(), on_grid(top), left, on_grid(bottom), right))
    }
}

/// The 1-based index `axis` names when the anchor's is `anchor`, on an axis of `max` indexes, a
/// relative offset wrapping around the edge.
pub(crate) fn wrap(axis: AxisRef, anchor: u32, max: u32) -> u32 {
    match axis {
        AxisRef::Absolute(index) => index,
        AxisRef::Relative(offset) => {
            let zero_based = (i64::from(anchor) - 1 + i64::from(offset)).rem_euclid(i64::from(max));
            u32::try_from(zero_based + 1).expect("an index below the axis's size")
        }
    }
}

fn row_at(axis: AxisRef, anchor: CellKey) -> Result<u32, PlacementError> {
    on_grid(axis.at(anchor.row()), MAX_ROWS).ok_or(PlacementError::RowOffGrid {
        resolved: axis.at(anchor.row()),
    })
}

fn column_at(axis: AxisRef, anchor: CellKey) -> Result<u32, PlacementError> {
    on_grid(axis.at(anchor.column()), MAX_COLUMNS).ok_or(PlacementError::ColumnOffGrid {
        resolved: axis.at(anchor.column()),
    })
}

fn on_grid(resolved: i64, max: u32) -> Option<u32> {
    u32::try_from(resolved)
        .ok()
        .filter(|index| (1..=max).contains(index))
}

/// The area between two corners whose coordinates `row_at` and `column_at` have checked.
fn area(sheet: SheetId, top: u32, left: u32, bottom: u32, right: u32) -> GridArea {
    let first = CellKey::new(sheet, top, left).expect("row_at and column_at checked the corner");
    let last = CellKey::new(sheet, bottom, right).expect("row_at and column_at checked the corner");
    GridArea::new(first, last).expect("both corners lie on one sheet")
}

mod tracked;
pub use tracked::{ReferenceTracker, ReferenceView};
