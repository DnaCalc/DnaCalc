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
