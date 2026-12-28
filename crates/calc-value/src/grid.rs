//! Checked Excel grid coordinates: a [`CellKey`] names one cell of one sheet and a [`GridArea`]
//! a rectangle of one sheet. Both are `Copy` values with private fields, built only through
//! checked constructors, so the full Excel grid is addressable without allocating anything.
//! Reference text (A1 or R1C1) is not parsed here; that belongs to CalcFml.

use crate::id::SheetId;
use std::fmt;

/// The number of rows of an Excel worksheet; rows are numbered 1 to `MAX_ROWS`.
pub const MAX_ROWS: u32 = 1_048_576;

/// The number of columns of an Excel worksheet; columns are numbered 1 (A) to `MAX_COLUMNS` (XFD).
pub const MAX_COLUMNS: u32 = 16_384;

/// Why a coordinate or an area was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GridError {
    /// The row is 0 or greater than [`MAX_ROWS`].
    RowOutOfRange(u32),
    /// The column is 0 or greater than [`MAX_COLUMNS`].
    ColumnOutOfRange(u32),
    /// An area's two corners lie on different sheets.
    SheetMismatch {
        /// The sheet of the first corner argument.
        first: SheetId,
        /// The sheet of the second corner argument.
        last: SheetId,
    },
}

impl fmt::Display for GridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GridError::RowOutOfRange(row) => {
                write!(f, "row {row} is outside the grid's rows 1 to {MAX_ROWS}")
            }
            GridError::ColumnOutOfRange(column) => {
                write!(
                    f,
                    "column {column} is outside the grid's columns 1 to {MAX_COLUMNS}"
                )
            }
            GridError::SheetMismatch { first, last } => {
                write!(
                    f,
                    "an area's corners lie on two sheets ({first:?} and {last:?})"
                )
            }
        }
    }
}

impl std::error::Error for GridError {}

/// One cell: a sheet and a 1-based row and column inside Excel's bounds. Keys order by sheet,
/// then row, then column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellKey {
    sheet: SheetId,
    row: u32,
    column: u32,
}

impl CellKey {
    /// The cell at `row` and `column` (both 1-based) of `sheet`, or the typed error for a zero or
    /// out-of-bounds coordinate (the row is checked first).
    pub const fn new(sheet: SheetId, row: u32, column: u32) -> Result<Self, GridError> {
        if row == 0 || row > MAX_ROWS {
            return Err(GridError::RowOutOfRange(row));
        }
        if column == 0 || column > MAX_COLUMNS {
            return Err(GridError::ColumnOutOfRange(column));
        }
        Ok(CellKey { sheet, row, column })
    }

    /// The worksheet that contains these coordinates.
    pub const fn sheet(self) -> SheetId {
        self.sheet
    }

    /// The 1-based row.
    pub const fn row(self) -> u32 {
        self.row
    }

    /// The 1-based column (1 is A).
    pub const fn column(self) -> u32 {
        self.column
    }
}

/// A rectangle of cells on one sheet, from its top-left to its bottom-right corner, both
/// inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridArea {
    sheet: SheetId,
    top: u32,
    left: u32,
    bottom: u32,
    right: u32,
}

impl GridArea {
    /// The area spanned by two cells of one sheet, in either corner order; the typed error when
    /// they lie on different sheets.
    pub fn new(first: CellKey, last: CellKey) -> Result<Self, GridError> {
        if first.sheet != last.sheet {
            return Err(GridError::SheetMismatch {
                first: first.sheet,
                last: last.sheet,
            });
        }
        Ok(GridArea {
            sheet: first.sheet,
            top: first.row.min(last.row),
            left: first.column.min(last.column),
            bottom: first.row.max(last.row),
            right: first.column.max(last.column),
        })
    }

    /// The single-cell area of `key`.
    pub const fn cell(key: CellKey) -> Self {
        GridArea {
            sheet: key.sheet,
            top: key.row,
            left: key.column,
            bottom: key.row,
            right: key.column,
        }
    }

    /// Every cell of `sheet`: A1 to XFD1048576.
    pub const fn full_sheet(sheet: SheetId) -> Self {
        GridArea {
            sheet,
            top: 1,
            left: 1,
            bottom: MAX_ROWS,
            right: MAX_COLUMNS,
        }
    }

    /// The worksheet that contains these coordinates.
    pub const fn sheet(self) -> SheetId {
        self.sheet
    }

    /// The top-left cell.
    pub const fn first(self) -> CellKey {
        CellKey {
            sheet: self.sheet,
            row: self.top,
            column: self.left,
        }
    }

    /// The bottom-right cell.
    pub const fn last(self) -> CellKey {
        CellKey {
            sheet: self.sheet,
            row: self.bottom,
            column: self.right,
        }
    }

    /// The number of rows, including both endpoints.
    pub const fn row_count(self) -> u32 {
        self.bottom - self.top + 1
    }

    /// The number of columns, including both endpoints.
    pub const fn column_count(self) -> u32 {
        self.right - self.left + 1
    }

    /// The number of cells, which for a full sheet (2^34) exceeds `u32`.
    pub const fn cell_count(self) -> u64 {
        self.row_count() as u64 * self.column_count() as u64
    }

    /// The exact common rectangle; an empty intersection has no area.
    pub fn intersection(self, other: Self) -> Option<Self> {
        let (top, left, bottom, right) = (
            self.top.max(other.top),
            self.left.max(other.left),
            self.bottom.min(other.bottom),
            self.right.min(other.right),
        );
        (self.sheet == other.sheet && top <= bottom && left <= right).then_some(Self {
            sheet: self.sheet,
            top,
            left,
            bottom,
            right,
        })
    }

    /// The one rectangle this area and `next` make, when `next` is just below or just to the right of it.
    pub fn joined(self, next: Self) -> Option<Self> {
        let under = self.left == next.left && self.right == next.right && self.bottom + 1 == next.top;
        let beside = self.top == next.top && self.bottom == next.bottom && self.right + 1 == next.left;
        (self.sheet == next.sheet && (under || beside)).then_some(Self { bottom: next.bottom, right: next.right, ..self })
    }

    /// The cells of `areas` in fewer of them: those that follow each other and make one rectangle are one, so that
    /// a block given cell by cell is looked up once.
    pub fn join_all(areas: impl IntoIterator<Item = Self>) -> Vec<Self> {
        let mut joined: Vec<Self> = Vec::new();
        for mut area in areas {
            while let Some(both) = joined.last().and_then(|before| before.joined(area)) {
                joined.pop();
                area = both;
            }
            joined.push(area);
        }
        joined
    }

    /// Remove a rectangle using at most four disjoint rectangles. Shared by selection and
    /// address-scope transforms; it never fills the holes of a selection's bounding rectangle.
    pub fn subtract(self, removed: Self) -> Vec<Self> {
        let Some(common) = self.intersection(removed) else {
            return vec![self];
        };
        let mut result = Vec::new();
        if self.top < common.top {
            result.push(Self {
                bottom: common.top - 1,
                ..self
            });
        }
        if common.bottom < self.bottom {
            result.push(Self {
                top: common.bottom + 1,
                ..self
            });
        }
        if self.left < common.left {
            result.push(Self {
                top: common.top,
                bottom: common.bottom,
                right: common.left - 1,
                ..self
            });
        }
        if common.right < self.right {
            result.push(Self {
                top: common.top,
                bottom: common.bottom,
                left: common.right + 1,
                ..self
            });
        }
        result
    }

    /// Whether `key` lies inside this area (on the same sheet).
    pub fn contains(self, key: CellKey) -> bool {
        key.sheet == self.sheet
            && (self.top..=self.bottom).contains(&key.row)
            && (self.left..=self.right).contains(&key.column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::IdAllocator;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_area_normalizes_its_corners_and_counts_its_cells() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        let b3 = CellKey::new(sheet, 3, 2).unwrap();
        let d1 = CellKey::new(sheet, 1, 4).unwrap();
        let area = GridArea::new(b3, d1).unwrap();
        assert_eq!(area.first(), CellKey::new(sheet, 1, 2).unwrap());
        assert_eq!(area.last(), CellKey::new(sheet, 3, 4).unwrap());
        assert_eq!(
            (area.row_count(), area.column_count(), area.cell_count()),
            (3, 3, 9)
        );
        assert!(area.contains(CellKey::new(sheet, 2, 3).unwrap()));
        assert!(!area.contains(CellKey::new(sheet, 4, 3).unwrap()));
        assert_eq!(GridArea::cell(b3).cell_count(), 1);
        assert_eq!(GridArea::cell(b3).first(), b3);
    }
}

/// A cell or area selection: the active cell and the selected areas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The active cell, when the caller has one.
    pub active: Option<CellKey>,
    /// The selected rectangles, in selection order.
    pub areas: Vec<GridArea>,
}

impl Selection {
    /// One cell, active and selected.
    pub fn cell(at: CellKey) -> Selection {
        Selection {
            active: Some(at),
            areas: vec![GridArea::cell(at)],
        }
    }
}

#[cfg(test)]
mod area_subtraction_tests {
    use super::*;
    use crate::id::IdAllocator;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn subtraction_matches_cell_membership_without_overlap_for_every_small_rectangle() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let s = ids.issue().unwrap();
        let cell = |r, c| CellKey::new(s, r, c).unwrap();
        let area = GridArea::new(cell(2, 2), cell(5, 5)).unwrap();
        for top in 1..=6 {
            for left in 1..=6 {
                for bottom in top..=6 {
                    for right in left..=6 {
                        let removed = GridArea::new(cell(top, left), cell(bottom, right)).unwrap();
                        let pieces = area.subtract(removed);
                        assert!(pieces.len() <= 4);
                        let mut expected_count = 0;
                        for row in 1..=6 {
                            for column in 1..=6 {
                                let at = cell(row, column);
                                let expected = area.contains(at) && !removed.contains(at);
                                let count =
                                    pieces.iter().filter(|piece| piece.contains(at)).count();
                                assert_eq!(count, usize::from(expected));
                                expected_count += u64::from(expected);
                            }
                        }
                        assert_eq!(
                            pieces.iter().map(|piece| piece.cell_count()).sum::<u64>(),
                            expected_count
                        );
                    }
                }
            }
        }
        let other = GridArea::full_sheet(ids.issue().unwrap());
        assert_eq!(area.subtract(other), vec![area]);
    }
}
