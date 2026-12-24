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
    /// Value Field Settings of the value field at the place `value`: how it sums up, its name and what it shows the
    /// totals as. What is not given stays. New in 1.64.
    Value {
        value: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<PivotSummary>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shown: Option<PivotShown>,
        /// The format code of its totals.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number_format: Option<String>,
    },
    /// Change Data Source: the cells of the records, with their header row. New in 1.64.
    Source(Area),
}

/// A calculation of Show Values As. New in 1.64.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotCalculation {
    #[default]
    None,
    PercentOfTotal,
    PercentOfColumn,
    PercentOfRow,
    PercentOf,
    PercentOfParentRow,
    PercentOfParentColumn,
    PercentOfParent,
    Difference,
    PercentDifference,
    RunningTotal,
    PercentOfRunningTotal,
    RankAscending,
    RankDescending,
    Index,
}

impl PivotCalculation {
    /// Whether it needs a base field.
    pub fn has_base_field(self) -> bool {
        self.has_base_item()
            || matches!(self, Self::PercentOfParent | Self::RunningTotal | Self::PercentOfRunningTotal | Self::RankAscending | Self::RankDescending)
    }

    /// Whether it needs a base item too.
    pub fn has_base_item(self) -> bool {
        matches!(self, Self::PercentOf | Self::Difference | Self::PercentDifference)
    }
}

/// The base item of a calculation. New in 1.64.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotBase {
    Previous,
    Next,
    /// By its place in [`PivotBaseField::items`].
    Item(u32),
}

/// Show Values As of a value field. New in 1.64.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotShown {
    pub calculation: PivotCalculation,
    /// The base field, by its place in [`PivotFacts::fields`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<PivotBase>,
}

/// A field that a calculation can take as its base: one of the rows or columns. New in 1.64.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotBaseField {
    pub field: u32,
    pub name: String,
    /// The number and the label of each shown item.
    pub items: Vec<(u32, String)>,
}

/// What Value Field Settings shows of a value field beside [`PivotValue`]. New in 1.64.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotValueFacts {
    pub shown: PivotShown,
    pub bases: Vec<PivotBaseField>,
    /// The format code of its totals.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub number_format: String,
}

/// What a cell of a PivotTable says for its menu. New in 1.64.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotCell {
    /// The value field whose total it shows, by its place among them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<u32>,
    /// The field of a row or a column whose label it shows, by its place in [`PivotFacts::fields`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<u32>,
    /// What Sort orders from here, or nothing where it cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<PivotCellSort>,
}

/// What Sort orders from a cell of a PivotTable. New in 1.64.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotCellSort {
    /// The field whose items take another order, by its place in [`PivotFacts::fields`].
    pub field: u32,
    /// What decides the order: a value field's numbers, or the kind of the field's labels.
    pub content: crate::FilterContent,
    /// Whether it is sorted this way now, and then whether from the largest down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<bool>,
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
