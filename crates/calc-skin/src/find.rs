//! Find and Replace: what Excel's dialog searches for, where, and what it changes.

use crate::grid::{Area, Key, Sheet};
use serde::{Deserialize, Serialize};

/// The Within box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindWithin {
    Sheet,
    Workbook,
}

/// The Search box: the order matches are visited in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindOrder {
    ByRows,
    ByColumns,
}

/// The Look in box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindLookIn {
    Formulas,
    Values,
    Notes,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindOptions {
    /// Find what. `*`, `?` and `~` are Excel's wildcards.
    pub text: String,
    pub within: FindWithin,
    pub order: FindOrder,
    pub look_in: FindLookIn,
    pub match_case: bool,
    /// Match entire cell contents.
    pub entire_cell: bool,
}

/// One cell Find All lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindMatch {
    pub at: Key,
    /// The worksheet's name, for the Sheet column.
    pub sheet: String,
    /// The cell's address, for the Cell column: `$B$2`.
    pub cell: String,
    /// The Value column: the cell as the grid shows it.
    pub value: String,
    /// The Formula column: the entry, when it is a formula.
    pub formula: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindMatches {
    /// The matches in the order the Search box asks for.
    pub cells: Vec<FindMatch>,
    /// The search stopped at a limit: there may be more.
    pub partial: bool,
}

/// Where a search runs: the active sheet, and the selected areas when more than one cell is
/// selected, as Excel narrows Find to a multi-cell selection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindScope {
    pub sheet: Sheet,
    pub areas: Vec<Area>,
}
