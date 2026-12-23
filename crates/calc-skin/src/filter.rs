//! What the menu of a filter arrow shows, and the filters it sets.

use crate::{CellFilter, grid::Key};
use serde::{Deserialize, Serialize};

/// How a PivotTable orders the items of a field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PivotSort {
    /// As they stand.
    #[default]
    Manual,
    /// By their own labels, or by the total of the value field at the position `by`
    /// ([`PivotFilterChoices::measures`](crate::query::PivotFilterChoices::measures)).
    Sorted { descending: bool, by: Option<u32> },
}

/// A comparison of a [`PivotRule`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PivotTest {
    Equal,
    NotEqual,
    BeginsWith,
    NotBeginsWith,
    EndsWith,
    NotEndsWith,
    Contains,
    NotContains,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
    /// With both ends.
    Between,
    NotBetween,
}

/// What the amount of a Top 10 filter counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PivotTop {
    /// That many items.
    Items,
    /// Items until they reach that percentage of the total.
    Percent,
    /// Items until they reach that total.
    Sum,
}

/// A filter of a PivotTable's field by its labels or dates, or by the totals of the value field at the position `measure`
/// ([`PivotFilterChoices::measures`](crate::query::PivotFilterChoices::measures)). `upper` is the upper end of
/// `Between` and `NotBetween`; every other test has none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PivotRule {
    /// The labels, compared with a text as typed. `?` stands for any character and `*` for any text.
    Label { test: PivotTest, text: String, upper: Option<String> },
    /// The dates, compared with a date as typed in the workbook's region. The tests of parts of a text do not apply.
    /// New in 1.54, as `Period`.
    Date {
        test: PivotTest,
        date: String,
        upper: Option<String>,
        /// A time of day in the data does not count. New in 1.55.
        #[serde(default)]
        whole_days: bool,
    },
    /// The dates of a period. A period around today moves whenever the table is laid out anew.
    Period(FilterPeriod),
    /// The totals, compared with a number as typed. The tests of parts of a text do not apply.
    Value { measure: u32, test: PivotTest, number: String, upper: Option<String> },
    /// The items with the largest or `smallest` totals. `amount` is a number as typed.
    Top { measure: u32, by: PivotTop, smallest: bool, amount: String },
}

/// What most cells of a filtered column hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterContent {
    #[default]
    Text,
    Number,
    Date,
}

/// A color a filtered column shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterColor {
    /// As `#RRGGBB`. None is No Fill, or the automatic font color.
    pub color: Option<String>,
    /// The first cell that shows it.
    pub at: Key,
}

/// The color a filter lets through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenColor {
    /// Fill or Font.
    pub by: CellFilter,
    pub color: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterTest {
    Equal,
    NotEqual,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
    BeginsWith,
    NotBeginsWith,
    EndsWith,
    NotEndsWith,
    Contains,
    NotContains,
}

/// One line of Custom AutoFilter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterCondition {
    pub test: FilterTest,
    /// As typed. `?` stands for any character and `*` for any text.
    pub value: String,
}

/// A span of days seen from today: 0 is the current one, -1 the last and 1 the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterPeriod {
    Day(i8),
    Week(i8),
    Month(i8),
    Quarter(i8),
    Year(i8),
    YearToDate,
    /// A quarter of any year, 1 to 4.
    InQuarter(u8),
    /// A month of any year, 1 to 12.
    InMonth(u8),
}

/// A filter of one column that is not a choice of values or colors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnFilter {
    /// One or two conditions, both of them with `and`.
    Custom { and: bool, conditions: Vec<FilterCondition> },
    /// Top 10: the highest or lowest `count` numbers, or that percentage of them.
    Ranked { bottom: bool, percent: bool, count: u16 },
    Average { below: bool },
    Period(FilterPeriod),
}
