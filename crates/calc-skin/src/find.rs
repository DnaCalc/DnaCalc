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
    /// All matches seen, including those outside this page.
    pub total: usize,
    /// The search stopped at a limit: there may be more.
    pub partial: bool,
}

/// A single Find Next or Replace step, independent of the Find All list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindStep {
    /// Replace changes the active cell only when it matches.
    pub active_matches: bool,
    /// The next match, wrapping to the active cell if it is the only one.
    pub next: Option<Key>,
}

/// Where a search runs: the active sheet, and the selected areas when more than one cell is
/// selected, as Excel narrows Find to a multi-cell selection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindScope {
    pub sheet: Sheet,
    pub areas: Vec<Area>,
}
