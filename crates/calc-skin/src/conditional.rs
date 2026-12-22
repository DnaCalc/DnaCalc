use crate::{EdgeStroke, UnderlineStyle, grid::Area};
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
    #[serde(default)]
    pub format: ConditionalRuleFormat,
}

/// The format a rule gives its cells.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConditionalRuleFormat {
    pub fill_rgb: Option<String>,
    pub look: ConditionalLook,
}

/// The Excel conditions the New Rule dialog can author.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// Colors between two or three points, lowest first.
    ColorScale { points: Vec<(ScaleValue, [u8; 3])> },
    /// A gradient bar from `low` to `high`.
    DataBar {
        low: ScaleValue,
        high: ScaleValue,
        rgb: [u8; 3],
        bar_only: bool,
    },
    /// One icon for each equal share of the range, by the set's name in the file (`3Arrows`).
    IconSet {
        set: String,
        reverse: bool,
        icon_only: bool,
    },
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

/// A place in the values of a rule's cells.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ScaleValue {
    Lowest,
    Highest,
    Number(f64),
    Percent(f64),
    Percentile(f64),
}

/// The icon sets a workbook file holds without an extension, in the order of Excel's list.
pub const ICON_SETS: [(&str, &str); 17] = [
    ("3Arrows", "3 Arrows (Colored)"),
    ("3ArrowsGray", "3 Arrows (Gray)"),
    ("3Flags", "3 Flags"),
    ("3TrafficLights1", "3 Traffic Lights (Unrimmed)"),
    ("3TrafficLights2", "3 Traffic Lights (Rimmed)"),
    ("3Signs", "3 Signs"),
    ("3Symbols", "3 Symbols (Circled)"),
    ("3Symbols2", "3 Symbols (Uncircled)"),
    ("4Arrows", "4 Arrows (Colored)"),
    ("4ArrowsGray", "4 Arrows (Gray)"),
    ("4RedToBlack", "Red To Black"),
    ("4Rating", "4 Ratings"),
    ("4TrafficLights", "4 Traffic Lights"),
    ("5Arrows", "5 Arrows (Colored)"),
    ("5ArrowsGray", "5 Arrows (Gray)"),
    ("5Rating", "5 Ratings"),
    ("5Quarters", "5 Quarters"),
];

/// What a rule changes besides the fill. A part left `None` stays as the cell has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConditionalLook {
    pub font_rgb: Option<[u8; 3]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// `None`, `Single` or `Double`: Excel offers no accounting underline here.
    pub underline: Option<UnderlineStyle>,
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewConditionalRule {
    pub areas: Vec<Area>,
    pub test: ConditionalTest,
    pub fill_rgb: Option<String>,
    #[serde(default)]
    pub look: ConditionalLook,
    pub stop_if_true: bool,
}

/// Edits the condition, range and stop behavior of a rule, and its format when one is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionalRuleEdit {
    pub source_index: u32,
    pub applies_to: String,
    pub formulas: Vec<String>,
    pub stop_if_true: bool,
    /// The rule's whole format. A part equal to the one the rule has keeps its stored colors and lines.
    #[serde(default)]
    pub format: Option<Box<ConditionalRuleFormat>>,
}
