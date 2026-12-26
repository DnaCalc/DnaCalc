use crate::{Target, ViewId};
use serde::{Deserialize, Serialize};

macro_rules! counter {
    ($name:ident) => {
        #[derive(
            Clone,
            Copy,
            Debug,
            Default,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Serialize,
            Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl From<u64> for $name {
            fn from(value: u64) -> Self {
                Self(value)
            }
        }
    };
}

counter!(WorkbookId);
counter!(Revision);
counter!(CalcGeneration);
counter!(WatchId);
counter!(EntryId);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub workbook: WorkbookId,
    pub model: Revision,
    pub view: Revision,
    pub calc: CalcGeneration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
    Model,
    Presentation,
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    User { view: ViewId },
    Agent { agent: String, proposal: String },
    Macro { run: String, procedure: String },
    Automation,
    Extension { id: String, view: ViewId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reversibility {
    Reversible,
    DocumentOnly { external_effects: Vec<String> },
    Irreversible { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: EntryId,
    pub at: Stamp,
    pub label: String,
    pub origin: Origin,
    pub kind: ChangeKind,
    pub targets: Vec<Target>,
    pub cells_touched: u64,
    pub reversibility: Reversibility,
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal_unit: Option<UnitId>,
    pub unreviewed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnitId(pub String);

/// The bottom line used by a horizontal border preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BorderStroke {
    Thin,
    Thick,
    Double,
}

/// A side of a rectangular worksheet selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BorderSide {
    Left,
    Top,
    Bottom,
    Right,
}

impl BorderSide {
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Bottom, Self::Right];
}

/// What Fill Across Worksheets copies: `XlFillWith` in VBA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillAcross {
    /// Contents and formats.
    #[default]
    All,
    /// Entries and formulas alone.
    Contents,
    Formats,
}

/// What Data > Subtotal works out for each group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtotalFunction {
    #[default]
    Sum,
    Count,
    Average,
    Max,
    Min,
    Product,
    CountNumbers,
    StdDev,
    StdDevP,
    Var,
    VarP,
}

impl SubtotalFunction {
    /// In the order of the dialog's list.
    pub const ALL: [Self; 11] = [
        Self::Sum, Self::Count, Self::Average, Self::Max, Self::Min, Self::Product, Self::CountNumbers, Self::StdDev,
        Self::StdDevP, Self::Var, Self::VarP,
    ];

    /// The dialog's name for it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sum => "Sum",
            Self::Count => "Count",
            Self::Average => "Average",
            Self::Max => "Max",
            Self::Min => "Min",
            Self::Product => "Product",
            Self::CountNumbers => "Count Numbers",
            Self::StdDev => "StdDev",
            Self::StdDevP => "StdDevp",
            Self::Var => "Var",
            Self::VarP => "Varp",
        }
    }

    /// The word after a group's value in its summary row: `East Total`, `East Average`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Sum => "Total",
            Self::CountNumbers => "Count",
            other => other.label(),
        }
    }

    /// The first argument of SUBTOTAL that asks for it.
    pub fn code(self) -> u8 {
        match self {
            Self::Average => 1,
            Self::CountNumbers => 2,
            Self::Count => 3,
            Self::Max => 4,
            Self::Min => 5,
            Self::Product => 6,
            Self::StdDev => 7,
            Self::StdDevP => 8,
            Self::Sum => 9,
            Self::Var => 10,
            Self::VarP => 11,
        }
    }
}

/// Pattern or content choice selected from the Fill Handle menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillHandleChoice {
    Copy,
    Series,
    FormatsOnly,
    WithoutFormatting,
    /// Continue dates day by day (Excel's xlFillDays). This and the next three are new in 1.93.
    Days,
    /// Continue dates over the weekdays (xlFillWeekdays).
    Weekdays,
    /// Continue dates month by month (xlFillMonths).
    Months,
    /// Continue dates year by year (xlFillYears).
    Years,
    /// Fit a straight line to the seeds and continue it (Excel's xlLinearTrend).
    LinearTrend,
    /// Fit an exponential curve to the seeds and continue it (Excel's xlGrowthTrend).
    GrowthTrend,
}
