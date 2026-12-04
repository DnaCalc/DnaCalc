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

/// Pattern or content choice selected from the Fill Handle menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillHandleChoice {
    Copy,
    Series,
    FormatsOnly,
    WithoutFormatting,
    /// Fit a straight line to the seeds and continue it (Excel's xlLinearTrend).
    LinearTrend,
    /// Fit an exponential curve to the seeds and continue it (Excel's xlGrowthTrend).
    GrowthTrend,
}
