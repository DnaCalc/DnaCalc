//! The package for CalcFunc's lowest layer: the value types and service contracts that CalcFunc
//! and the CalcDoc model share (plan sections 1.3, 2.1 and 2.2).
//!
//! - Identities: [`WorkbookId`], [`SheetId`], [`NameId`], [`TableId`] and [`NodeId`] are
//!   generational (a slot and a generation) and only an [`IdAllocator`] issues them.
//! - Grid coordinates: a [`CellKey`] is a sheet and a 1-based `u32` row and column, checked
//!   against Excel's bounds ([`MAX_ROWS`] by [`MAX_COLUMNS`]); a [`GridArea`] is a rectangle on
//!   one sheet. Both are `Copy` values, so a full-sheet area allocates nothing.
//! - Values: [`CalcValue`] over [`CoreValue`] (number, text, logical, worksheet error, empty,
//!   missing, array, reference) plus an optional [`CallableValue`]. A [`ReferenceLike`] holds one
//!   or more areas of one sheet. Shared payloads (text, array cells, multi-area references,
//!   callable handles) are immutable behind `std::sync::Arc`.
//! - Numeric policy: [`NumericMode`] is `Fast` by default or `Exact` for one
//!   [`NumericTargetId`] (plan section 5). No process-global mode exists; a mode is a value the
//!   caller passes.
//!
//! - Names: [`defined_names_equal`], [`workbook_names_equal`] and [`parameter_names_equal`]
//!   compare defined names, table and column names, and LET / LAMBDA parameters respectively.
//!
//! The package declares no cargo features, so there is no thread-bound variant of any type:
//! every public value type is `Send + Sync`.
//!
//! ## Address a worksheet range
//!
//! Allocate a sheet identity and use one-based row and column numbers.
//!
//! ```
//! use calc_value::{CellKey, GridArea, IdAllocator, MAX_COLUMNS, SheetId};
//!
//! let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
//! let a1 = CellKey::new(sheet, 1, 1).unwrap();
//! let b3 = CellKey::new(sheet, 3, 2).unwrap();
//! let area = GridArea::new(a1, b3).unwrap();
//! assert_eq!((area.row_count(), area.column_count()), (3, 2));
//! assert!(CellKey::new(sheet, 1, MAX_COLUMNS + 1).is_err());
//! ```
//!
//! See the [crate contract](https://github.com/DnaCalc/DnaCalc/blob/master/crates/calc-value/CONTRACT.md).

#![warn(missing_docs)]

mod case_folding;
mod combining_marks;

/// The simple Unicode case fold of one character, shared by names and text matching.
pub fn unicode_simple_case_fold(ch: char) -> char {
    case_folding::simple_fold(ch)
}

/// Whether a character is a Unicode nonspacing or spacing combining mark (Mn or Mc).
pub fn is_combining_mark(ch: char) -> bool {
    combining_marks::is_combining_mark(ch)
}
/// Whether a character has Unicode general category Mn (nonspacing mark).
pub fn is_nonspacing_mark(ch: char) -> bool {
    combining_marks::is_nonspacing_mark(ch)
}

/// Whether a character has Unicode general category Pc (connector punctuation).
pub fn is_connector_punctuation(ch: char) -> bool {
    combining_marks::is_connector_punctuation(ch)
}

mod address;
mod grid;
mod id;
mod name_case;
mod numeric;
mod same_bits;
mod value;

pub use address::{column_letters, parse_address, quoted_sheet};

/// Whether `left` and `right` are the same table, column or other workbook identifier:
/// equal under the full Unicode case fold (`ß` =
/// `SS`, final `ς` = `σ`; accents, width and the Turkic `İ` / `ı` stay significant). See
/// `name_case` for the Excel measurement.
pub fn workbook_names_equal(left: &str, right: &str) -> bool {
    name_case::workbook_names_equal(left, right)
}

/// Whether `left` and `right` are the same LET or LAMBDA parameter name as Excel compares them:
/// equal under the simple Unicode case fold (`ẞ` = `ß` but `ß` ≠ `SS`).
pub fn parameter_names_equal(left: &str, right: &str) -> bool {
    name_case::parameter_names_equal(left, right)
}

/// The key [`workbook_names_equal`] compares: the full Unicode case fold of `text`.
pub fn fold_workbook_name(text: &str) -> String {
    name_case::fold_workbook_name(text)
}

/// The comparison key of a defined name, including Excel's measured ligature expansions.
pub fn fold_defined_name(text: &str) -> String {
    name_case::fold_defined_name(text)
}

/// Whether two spellings resolve to the same defined name in one scope.
pub fn defined_names_equal(left: &str, right: &str) -> bool {
    name_case::defined_names_equal(left, right)
}

/// The key [`parameter_names_equal`] compares: the simple Unicode case fold of `text`.
pub fn fold_parameter_name(text: &str) -> String {
    name_case::fold_parameter_name(text)
}

pub use grid::{CellKey, GridArea, GridError, MAX_COLUMNS, MAX_ROWS, Selection};
pub use id::{
    IdAllocator, IdError, NameId, NameKey, NameScope, NodeId, SheetId, TableId, WorkbookId,
};
pub use numeric::{NumericMode, NumericTargetId, ProcessorModel};
pub use same_bits::SameBits;
pub use value::{
    ArrayShape, CalcArray, CalcValue, CallableArityShape, CallableValue, CoreRef, CoreValue,
    CubeValue, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, ImageFormat, ImageValue,
    OpaqueCallable, ReferenceError, ReferenceLike, WorksheetErrorCode,
};

/// Maximum cells in one clipboard table.
pub const COPY_LIMIT: u64 = MAX_ROWS as u64;
/// Returns the row and column counts of a nonempty rectangular clipboard table within [`COPY_LIMIT`].
pub fn matrix_shape(rows: &[Vec<String>]) -> Result<(u32, u32), String> {
    let width = rows.first().map_or(0, Vec::len);
    if width == 0 || rows.is_empty() || rows.iter().any(|row| row.len() != width) {
        return Err("Paste a rectangular table".to_owned());
    }
    if rows.len() as u64 * width as u64 > COPY_LIMIT {
        return Err("The clipboard table is too large".to_owned());
    }
    Ok((rows.len() as u32, width as u32))
}

/// Excel's points or characters input using the default seven-pixel digit width.
/// Zero hides the band. Sub-character widths require a measured digit width.
pub fn stored_axis_size(rows: bool, value: f64) -> Result<Option<f64>, &'static str> {
    if !rows && value > 0.0 && value < 1.0 {
        return Err("Column widths below one character are not available here; use 0 to hide");
    }
    stored_axis_size_with_digit_width(rows, value, 7)
}

/// Convert an axis size using the workbook's measured maximum digit width in pixels at 96 DPI.
/// Row heights and zero (Hide) do not depend on the font.
/// A positive column width that rounds to zero pixels also hides the column.
pub fn stored_axis_size_with_digit_width(
    rows: bool,
    value: f64,
    digit_width: u32,
) -> Result<Option<f64>, &'static str> {
    let limit = if rows { 409.5 } else { 255.0 };
    if !value.is_finite() || value < 0.0 || value > limit {
        return Err(if rows {
            "Use a row height from 0 to 409.5 points"
        } else {
            "Use a column width from 0 to 255 characters"
        });
    }
    if value == 0.0 {
        return Ok(None);
    }
    if rows {
        return Ok(Some(value));
    }
    if digit_width == 0 {
        return Err("The maximum digit width must be positive");
    }
    // The file's character width includes five pixels of padding (ECMA-376 18.3.1.13).
    let digit_width = f64::from(digit_width);
    let pixels = if value < 1.0 {
        // For fractional narrow columns, Excel scales the digit and padding together.
        (value * (digit_width + 5.0)).round()
    } else {
        value * digit_width + 5.0
    };
    let stored_width = (pixels / digit_width * 256.0).trunc() / 256.0;
    Ok((pixels != 0.0).then_some(stored_width))
}
