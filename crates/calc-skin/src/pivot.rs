use serde::{Deserialize, Serialize};

use crate::grid::Area;

/// Which fields a PivotTable shows, and where. New in 1.60.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotArrangement {
    pub rows: Vec<PivotPlace>,
    pub columns: Vec<PivotPlace>,
    /// The report filters, from the top down, each by its place in [`PivotFacts::fields`].
    pub filters: Vec<u32>,
    pub values: Vec<PivotValue>,
}

/// An entry of the rows or the columns. New in 1.60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotPlace {
    /// A field by its place in [`PivotFacts::fields`].
    Field(u32),
    /// The names of the value fields, where there are two or more.
    Values,
}

/// One value field. New in 1.60.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotValue {
    /// The value field of the PivotTable that this is, by its place there. It keeps its number format and the way it is
    /// shown. A new value field has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<u32>,
    pub field: u32,
    pub summary: PivotSummary,
    /// Empty for Excel's own, such as "Sum of Amount".
    pub caption: String,
}

/// How a value field sums up its records. New in 1.60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotSummary {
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

/// PivotTable Style Options. New in 1.60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotOption {
    RowHeaders,
    ColumnHeaders,
    BandedRows,
    BandedColumns,
}

/// Report Layout: where the row fields stand. New in 1.60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotForm {
    Compact,
    Outline,
    Tabular,
}

/// Where the subtotals of the outer fields stand. New in 1.60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotSubtotals {
    Hidden,
    Bottom,
    Top,
}

/// What the PivotTable Analyze and Design tabs change of a PivotTable beside its fields. New in 1.60.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotEdit {
    Name(String),
    Form(PivotForm),
    /// Repeat All Item Labels, or not.
    RepeatLabels(bool),
    Subtotals(PivotSubtotals),
    /// For which of the two there are grand totals.
    GrandTotals { rows: bool, columns: bool },
    /// A blank line after each item, or none.
    BlankRows(bool),
    /// A style by its name, or none.
    Style(Option<String>),
    Option { option: PivotOption, on: bool },
}

/// One field of a PivotTable's source. New in 1.60.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotFieldFacts {
    pub name: String,
    /// All its records are numbers or blank, so that a tick puts it with the values.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub numeric: bool,
    /// Some of its items are filtered out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filtered: bool,
}

/// A PivotTable as its tabs and its field list show it. New in 1.60.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotFacts {
    pub name: String,
    /// Its cells without the report filters.
    pub area: Area,
    /// Where its records come from, as Change PivotTable Data Source shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub fields: Vec<PivotFieldFacts>,
    pub arrangement: PivotArrangement,
    /// Its style's name, or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// The PivotTable Style Options that are on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<PivotOption>,
    /// Why its fields cannot be moved here, where they cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
}
