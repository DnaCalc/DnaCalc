//! Go To Special: the kinds of cell Excel's dialog selects.

use crate::grid::{Area, Key};
use serde::{Deserialize, Serialize};

/// The Numbers, Text, Logicals and Errors boxes under Constants and Formulas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueKinds {
    pub numbers: bool,
    pub text: bool,
    pub logicals: bool,
    pub errors: bool,
}

impl ValueKinds {
    pub const ALL: Self = Self {
        numbers: true,
        text: true,
        logicals: true,
        errors: true,
    };
}

/// One option of the Go To Special dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialCells {
    Notes,
    Constants(ValueKinds),
    Formulas(ValueKinds),
    Blanks,
    CurrentRegion,
    /// Ctrl+A expands the worksheet selection through its region or table.
    CurrentRegionOrSheet,
    CurrentArray,
    Objects,
    RowDifferences,
    ColumnDifferences,
    Precedents { all_levels: bool },
    Dependents { all_levels: bool },
    LastCell,
    VisibleCellsOnly,
    /// Every cell with a conditional format, or those with the active cell's.
    ConditionalFormats { same: bool },
    /// Every cell with data validation, or those with the active cell's.
    DataValidation { same: bool },
}

/// What Go To Special selects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialCellsFound {
    pub areas: Vec<Area>,
    pub active: Key,
}
