//! Protecting a worksheet and the workbook's structure (UI_PLAN U0.11). The facts travel in the workbook's summary.
//! A password travels once, in the bytes of [`crate::WorkbookRequest::HoldSecret`], and the operation that uses it
//! names it by handle, so no operation, journal, export or notice ever holds one.

use crate::grid::Sheet;
use serde::{Deserialize, Serialize};

/// The longest password Excel's dialogs take, in characters.
pub const PASSWORD_LIMIT: usize = 255;

/// What people may do on a protected sheet: the list in Excel's Protect Sheet dialog, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetAllowance {
    pub select_locked: bool,
    pub select_unlocked: bool,
    pub format_cells: bool,
    pub format_columns: bool,
    pub format_rows: bool,
    pub insert_columns: bool,
    pub insert_rows: bool,
    pub insert_hyperlinks: bool,
    pub delete_columns: bool,
    pub delete_rows: bool,
    pub sort: bool,
    pub filter: bool,
    pub pivot: bool,
    pub objects: bool,
    pub scenarios: bool,
}

impl Default for SheetAllowance {
    /// What the dialog offers for a sheet that was never protected: selecting cells, and nothing else.
    fn default() -> Self {
        Self {
            select_locked: true,
            select_unlocked: true,
            format_cells: false,
            format_columns: false,
            format_rows: false,
            insert_columns: false,
            insert_rows: false,
            insert_hyperlinks: false,
            delete_columns: false,
            delete_rows: false,
            sort: false,
            filter: false,
            pivot: false,
            objects: false,
            scenarios: false,
        }
    }
}

/// How a worksheet's contents are protected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetProtection {
    /// Unprotecting needs the password.
    pub password: bool,
    pub allowed: SheetAllowance,
}

/// Cells of a sheet that may be changed while it is protected, although they are locked: a line of Excel's Allow Users
/// to Edit Ranges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditRange {
    /// Its title, unique on its sheet.
    pub name: String,
    pub areas: Vec<crate::grid::Area>,
    /// Changing its cells needs a password.
    pub password: bool,
    /// Its cells can be changed now: it has no password, or [`crate::Operation::UnlockRange`] gave it.
    pub open: bool,
}

/// What [`crate::Operation::ChangeEditRange`] makes of a range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditRangeChange {
    pub name: String,
    pub areas: Vec<crate::grid::Area>,
    /// Keep the password it has. Otherwise the operation's credential is its password, and without one it has none.
    #[serde(default)]
    pub keep_password: bool,
}

/// How the workbook's structure is protected: no sheet can be added, removed, moved, renamed, hidden or shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureProtection {
    /// Unprotecting needs the password.
    pub password: bool,
}

/// What [`crate::Operation::Protect`] and [`crate::Operation::Unprotect`] act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtectionTarget {
    Sheet(Sheet),
    Structure,
}

/// A password the host holds for one operation of the connection that sent it. The operation takes it, whether it
/// succeeds or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretHandle(pub u64);
