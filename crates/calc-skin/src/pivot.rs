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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotForm {
    #[default]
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
    /// PivotTable Options: the name and the settings of the whole PivotTable. New in 1.71.
    Settings { name: String, settings: PivotSettings },
    /// Field Settings of the row or column field at the place `field`. New in 1.68.
    Field { field: u32, settings: PivotFieldSettings },
    /// Change Data Source: the cells of the records, with their header row. New in 1.64.
    Source(Area),
    /// Change Data Source to a table, a defined name or a range as typed on the PivotTable's worksheet. New in 1.69.
    SourceText(String),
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
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotCell {
    /// The value field whose total it shows, by its place among them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<u32>,
    /// It shows that field's name and not a total. New in 1.68.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub heading: bool,
    /// What that field's totals are shown as. New in 1.68.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<PivotCalculation>,
    /// The field of a row or a column whose label it shows, by its place in [`PivotFacts::fields`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<u32>,
    /// What Sort orders from here, or nothing where it cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<PivotCellSort>,
    /// The item whose row or column label it shows. New in 1.83.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<PivotCellItem>,
    /// The directions of the window Sort By Value from a total, Top to Bottom first. New in 1.86.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value_sorts: Vec<PivotValueSort>,
}

/// One direction of the window Sort By Value. New in 1.86.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotValueSort {
    /// Left to Right: the items of the columns by the values of this row, and not those of the rows by this column.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub across: bool,
    /// The field whose items take another order, by its place in [`PivotFacts::fields`].
    pub field: u32,
    /// Whether it is sorted this way now, and then whether from the largest down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<bool>,
    /// The items of the column or row whose values decide, from the outermost; none for the totals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
}

/// An item of a row or column field, for the right-click menu of its label. New in 1.83.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotCellItem {
    pub name: String,
    /// Whether the items under it show; nothing for an item of the innermost field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    /// It can move before the item that stands before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// It can move after the item that stands after it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forward: bool,
    /// Its field has a filter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filtered: bool,
    /// How the field can be grouped in ranges, where all its values are numbers or dates. New in 1.85.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranges: Option<PivotGrouping>,
}

/// What the Grouping window shows for a field of numbers or dates. New in 1.85.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotGrouping {
    /// The values are dates, which are grouped by periods.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dates: bool,
    /// Where the values start and end, as text in the workbook's region.
    pub first: String,
    pub last: String,
    /// The ranges that the field has, or those to start from.
    pub now: PivotRanges,
}

/// How Group divides a field of numbers or dates. Numbers and dates are text as a person types them. New in 1.85.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotRanges {
    /// Where the ranges start; without it the values decide, again at each refresh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// How long a range of numbers is, or how many days are one range where only days are chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The periods of dates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub periods: Vec<PivotPeriod>,
}

/// A period that dates are grouped by. New in 1.85.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotPeriod {
    Seconds,
    Minutes,
    Hours,
    Days,
    Months,
    Quarters,
    Years,
}

/// What Group and Ungroup do with the items of a row or column field. New in 1.85.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotGroupEdit {
    /// The whole field in ranges.
    Ranges(PivotRanges),
    /// The chosen items under one new item.
    Items,
    Ungroup,
}

/// Where an item goes among those of its field that the PivotTable shows. New in 1.83.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotItemMove {
    Beginning,
    /// One place up, or to the left.
    Back,
    /// One place down, or to the right.
    Forward,
    End,
}

/// A change of the items of one row or column field, from the label of one of them. New in 1.83.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotItemEdit {
    Move(PivotItemMove),
    /// Keep Only Selected Items.
    Keep,
    /// Hide Selected Items.
    Hide,
    /// Show or hide what is under every item of the field.
    ExpandField(bool),
    /// Expand to or Collapse to: the item shows what is under it down to this field, by its place in
    /// [`PivotFacts::fields`], or closes there. New in 1.89.
    To(u32),
}

/// A calculated field, as the window Insert Calculated Field changes it. New in 1.89.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotCalculatedField {
    pub name: String,
    /// Its formula, for a new field or an old one, or nothing to delete the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}

/// What the windows Insert Calculated Item and Calculated Item Solve Order show of a PivotTable. New in 1.92.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotItemFormulas {
    /// The row or column field whose label the cell shows, by its place in [`PivotFacts::fields`]; nothing elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<u32>,
    /// The items of that field. A calculated one has its formula, written as `East+West`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<PivotCalculatedField>,
    /// The calculated items of all fields, in the order in which they are worked out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<PivotCalculatedField>,
}

/// A report filter as Show Report Filter Pages offers it. New in 1.92.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotPages {
    /// Its place in [`PivotFacts::fields`].
    pub field: u32,
    pub name: String,
    /// The items that get a page, in their order, each by its position in the field.
    pub items: Vec<u32>,
}

/// What Sort orders from a cell of a PivotTable. New in 1.64.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotCellSort {
    /// The field whose items take another order, by its place in [`PivotFacts::fields`]. From the name of one of several
    /// value fields it is the field summed up there, and the value fields themselves take the order of their names.
    pub field: u32,
    /// What decides the order: a value field's numbers, or the kind of the field's labels.
    pub content: crate::FilterContent,
    /// Whether it is sorted this way now, and then whether from the largest down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<bool>,
}

/// The subtotals of one row or column field. New in 1.68.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PivotFieldSubtotals {
    #[default]
    Automatic,
    None,
    /// One line for each of these functions.
    Custom(Vec<PivotSummary>),
}

/// What Field Settings shows of a row or column field, and changes. New in 1.68.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotFieldSettings {
    /// The name that the PivotTable shows. Empty, or that of the source, for none of its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(default)]
    pub subtotals: PivotFieldSubtotals,
    #[serde(default)]
    pub form: PivotForm,
    /// The automatic subtotal stands on the line of its item.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subtotals_on_top: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat_labels: bool,
    /// A blank line after each item.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blank_rows: bool,
    /// Show items with no data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_empty: bool,
}

/// What PivotTable Options shows of a whole PivotTable, and changes. New in 1.71.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PivotSettings {
    /// By how many characters a row label is indented in the compact form for each field outside its own.
    pub indent: u32,
    /// Merge and center cells with labels.
    pub merge_labels: bool,
    /// Report filters stand over and then down, and not down and then over.
    pub filters_across: bool,
    /// How many report filters stand in one column, or in one row where they go over first; 0 for all.
    pub filters_per_line: u32,
    /// What cells show that no record falls into. Without it they show the summary of no records.
    pub empty: Option<String>,
    /// What cells show in place of an error. Without it they show the error.
    pub error: Option<String>,
    /// Grand totals for rows, in a column at the right.
    pub row_totals: bool,
    /// Grand totals for columns, in a row at the bottom.
    pub column_totals: bool,
    /// One field can have several kinds of filters at once.
    pub several_filters: bool,
    /// Items follow the custom lists when they are sorted.
    pub custom_lists: bool,
    /// Field captions and filter buttons.
    pub field_headers: bool,
    /// Show Details lists the records behind a value.
    pub show_details: bool,
    /// The labels of items with others under them have a button that hides or shows these.
    pub buttons: bool,
    /// Every update gives the table's columns the width of their texts.
    pub autofit: bool,
}

impl Default for PivotSettings {
    fn default() -> Self {
        Self {
            indent: 1, merge_labels: false, filters_across: false, filters_per_line: 0, empty: Some(String::new()), error: None, row_totals: true,
            column_totals: true, several_filters: false, custom_lists: true, field_headers: true, show_details: true, buttons: true,
            autofit: true,
        }
    }
}

/// One field of a PivotTable's source. New in 1.60.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotFieldFacts {
    /// The name that the PivotTable shows.
    pub name: String,
    /// The name in the source, where the field has another one here. New in 1.68.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The formula of a calculated field, without its equal sign. New in 1.89.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// All its records are numbers or blank, so that a tick puts it with the values.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub numeric: bool,
    /// Some of its items are filtered out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filtered: bool,
    /// Its Field Settings.
    #[serde(default)]
    pub settings: PivotFieldSettings,
}

impl PivotFieldFacts {
    /// The name in the source.
    pub fn source_name(&self) -> &str {
        self.source.as_ref().unwrap_or(&self.name)
    }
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
    /// Its PivotTable Options. New in 1.71.
    #[serde(default)]
    pub settings: PivotSettings,
    /// Why its fields cannot be moved here, where they cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
}
