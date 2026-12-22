use crate::{EdgeStroke, grid::Area};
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

/// The Excel conditions the New Rule dialog can author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionalTest {
    Formula(String),
    CellValue {
        comparison: ConditionalComparison,
        first: String,
        second: Option<String>,
    },
    /// The `count` highest or lowest values, or that percentage of them.
    Ranked {
        bottom: bool,
        count: u32,
        percent: bool,
    },
    /// Values beyond the average of the rule's cells, moved by 0 to 3 standard deviations.
    Average {
        below: bool,
        or_equal: bool,
        deviations: u8,
    },
    /// Values that occur more than once, or only once.
    Repeated { unique: bool },
    /// Cells whose text holds this text, in any case. New in 1.16.
    Contains(String),
    /// Dates in a period that moves with today. New in 1.16.
    Dates(DatePeriod),
}

/// The periods of Excel's "A Date Occurring".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DatePeriod {
    Yesterday,
    Today,
    Tomorrow,
    Last7Days,
    LastWeek,
    ThisWeek,
    NextWeek,
    LastMonth,
    ThisMonth,
    NextMonth,
}

impl DatePeriod {
    /// The period's name in a workbook file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Yesterday => "yesterday",
            Self::Today => "today",
            Self::Tomorrow => "tomorrow",
            Self::Last7Days => "last7Days",
            Self::LastWeek => "lastWeek",
            Self::ThisWeek => "thisWeek",
            Self::NextWeek => "nextWeek",
            Self::LastMonth => "lastMonth",
            Self::ThisMonth => "thisMonth",
            Self::NextMonth => "nextMonth",
        }
    }
}

/// What a rule changes besides the fill. A part left `None` stays as the cell has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConditionalLook {
    pub font_rgb: Option<[u8; 3]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: bool,
    pub strikethrough: bool,
    pub number_format: Option<String>,
    /// The line on all four sides of each cell. Excel offers thin lines only.
    pub outline: Option<EdgeStroke>,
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
    #[serde(default)]
    pub look: ConditionalLook,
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
