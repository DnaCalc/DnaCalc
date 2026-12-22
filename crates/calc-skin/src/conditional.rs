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
    /// A bar from `low` to `high`. Without a `fill` it is a gradient, and nothing is said of values below zero;
    /// an end can be automatic only with one.
    DataBar {
        low: ScaleValue,
        high: ScaleValue,
        rgb: [u8; 3],
        bar_only: bool,
        /// New in 1.22.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<BarFill>,
    },
    /// One icon for each equal share of the range, by the set's name in the file (`3Arrows`).
    IconSet {
        set: String,
        reverse: bool,
        icon_only: bool,
    },
}

/// How a data bar from Excel's gallery is filled. Its bars below zero are red and run from an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarFill {
    /// A gradient with a line around it in the bar's color.
    Gradient,
    /// One color, without a line.
    Solid,
}

/// The data bars of Excel's gallery, first as gradients and then solid.
pub const DATA_BARS: [(&str, [u8; 3]); 6] = [
    ("Blue", [0x63, 0x8E, 0xC6]),
    ("Green", [0x63, 0xC3, 0x84]),
    ("Red", [0xFF, 0x55, 0x5A]),
    ("Orange", [0xFF, 0xB6, 0x28]),
    ("Light Blue", [0x00, 0x8A, 0xEF]),
    ("Purple", [0xD6, 0x00, 0x7B]),
];

/// The color scales of Excel's gallery: the name lists the highest value's color first, the colors the lowest's.
pub const COLOR_SCALES: [(&str, &[[u8; 3]]); 12] = {
    const RED: [u8; 3] = [0xF8, 0x69, 0x6B];
    const GREEN: [u8; 3] = [0x63, 0xBE, 0x7B];
    const BLUE: [u8; 3] = [0x5A, 0x8A, 0xC6];
    const WHITE: [u8; 3] = [0xFC, 0xFC, 0xFF];
    /// The middle of three colors, which is not the end of two.
    const MIDDLE: [u8; 3] = [0xFF, 0xEB, 0x84];
    const YELLOW: [u8; 3] = [0xFF, 0xEF, 0x9C];
    [
        ("Green - Yellow - Red", &[RED, MIDDLE, GREEN]),
        ("Red - Yellow - Green", &[GREEN, MIDDLE, RED]),
        ("Green - White - Red", &[RED, WHITE, GREEN]),
        ("Red - White - Green", &[GREEN, WHITE, RED]),
        ("Blue - White - Red", &[RED, WHITE, BLUE]),
        ("Red - White - Blue", &[BLUE, WHITE, RED]),
        ("White - Red", &[RED, WHITE]),
        ("Red - White", &[WHITE, RED]),
        ("Green - White", &[WHITE, GREEN]),
        ("White - Green", &[GREEN, WHITE]),
        ("Green - Yellow", &[YELLOW, GREEN]),
        ("Yellow - Green", &[GREEN, YELLOW]),
    ]
};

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
    /// Excel's own end of a data bar that has a fill: zero, or the lowest or highest value where that is beyond
    /// zero. New in 1.26.
    Automatic,
}

/// Excel's icon sets, in the order of its `XlIconSet`.
pub const ICON_SETS: [(&str, &str); 20] = [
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
    ("3Stars", "3 Stars"),
    ("3Triangles", "3 Triangles"),
    ("5Boxes", "5 Boxes"),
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
