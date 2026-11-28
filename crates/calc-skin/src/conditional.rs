use crate::grid::Area;
use serde::{Deserialize, Serialize};

/// An authored conditional rule shown by the worksheet's Rules Manager.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionalRuleSummary {
    /// The rule's source position at the revision of this answer.
    pub source_index: u32,
    pub priority: i64,
    pub kind: String,
    pub areas: Vec<Area>,
    pub formulas: Vec<String>,
    pub stop_if_true: bool,
}

/// The Excel conditions the New Rule dialog can author with a solid fill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionalTest {
    Formula(String),
    CellValue {
        comparison: ConditionalComparison,
        first: String,
        second: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionalComparison {
    Between,
    NotBetween,
    Equal,
    NotEqual,
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

/// A new authored rule on the selected worksheet cells.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewConditionalRule {
    pub areas: Vec<Area>,
    pub test: ConditionalTest,
    pub fill_rgb: Option<String>,
    pub stop_if_true: bool,
}

/// Edits the condition, range and stop behavior of a rule, keeping its format.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionalRuleEdit {
    pub source_index: u32,
    pub applies_to: String,
    pub formulas: Vec<String>,
    pub stop_if_true: bool,
}
