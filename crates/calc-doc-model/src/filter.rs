//! Worksheet AutoFilter criteria and the rows excluded by the last explicit application.
use crate::value::{CellKey, GridArea};
use std::collections::{BTreeMap, BTreeSet};

/// The `dynamicFilter` periods that read the clock or the calendar.
pub const CALENDAR_PERIODS: [&str; 32] = [
    "today", "yesterday", "tomorrow", "thisWeek", "lastWeek", "nextWeek", "thisMonth",
    "lastMonth", "nextMonth", "thisQuarter", "lastQuarter", "nextQuarter", "thisYear",
    "lastYear", "nextYear", "yearToDate", "Q1", "Q2", "Q3", "Q4", "M1", "M2", "M3", "M4", "M5",
    "M6", "M7", "M8", "M9", "M10", "M11", "M12",
];
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FilterCriteria {
    /// SpreadsheetML filter values: the texts the cells show, before display clipping; an empty value is distinct from
    /// blank.
    Values {
        values: Vec<String>,
        blank: bool,
    },
    /// Year through second, with contiguous calendar components in each group.
    Dates {
        groups: Vec<Vec<u16>>,
        values: Vec<String>,
        blank: bool,
    },
    /// The cutoff is calculated from current numeric values by CalcFml when reapplied.
    Top {
        top: bool,
        percent: bool,
        value: String,
    },
    Color {
        dxf_id: u32,
        cell_color: bool,
    },
    /// The icon a conditional format shows: its set's name in the file and its place in the set, from 0. Without a
    /// place, the cells with no icon.
    Icon {
        set: String,
        index: Option<u32>,
    },
    /// Above or below the average of the column's numbers. The saved average (`val`) is kept as
    /// read; reapplying recalculates the rows from the current values.
    Average {
        above: bool,
        val: Option<String>,
    },
    /// A date period relative to the clock (`today`, `thisMonth`, `Q2`, ...), one of
    /// [`CALENDAR_PERIODS`]. `val` and `max_val` are the serials Excel saved for the period.
    Calendar {
        period: String,
        val: Option<String>,
        max_val: Option<String>,
    },
    Custom {
        and: bool,
        predicates: Vec<FilterPredicate>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilterPredicate {
    pub operator: FilterOperator,
    pub value: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterOperator {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}
impl FilterOperator {
    pub fn xml(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::NotEqual => "notEqual",
            Self::Less => "lessThan",
            Self::LessEqual => "lessThanOrEqual",
            Self::Greater => "greaterThan",
            Self::GreaterEqual => "greaterThanOrEqual",
        }
    }
    pub fn from_xml(s: &str) -> Option<Self> {
        Some(match s {
            "equal" => Self::Equal,
            "notEqual" => Self::NotEqual,
            "lessThan" => Self::Less,
            "lessThanOrEqual" => Self::LessEqual,
            "greaterThan" => Self::Greater,
            "greaterThanOrEqual" => Self::GreaterEqual,
            _ => return None,
        })
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Equal => "=",
            Self::NotEqual => "<>",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
        }
    }
}
/// What a key of a remembered sort looks at instead of values, as [`FilterCriteria`] says it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SortedLook {
    Color { dxf_id: u32, cell_color: bool },
    /// Without a place in the set, the cells with no icon.
    Icon { set: String, index: Option<u32> },
}

/// A key of the last sort that a table or a filter remembers, for Reapply.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SortedKey {
    /// Counted from the table's first column, or from the first of the worksheet for its own filter.
    pub column: u32,
    /// From high to low.
    pub descending: bool,
    /// The texts of a custom list in their order; empty without one.
    pub list: Vec<String>,
    /// The color or icon that it looks at instead of values.
    pub look: Option<SortedLook>,
    /// Upper case counts. The same for all keys of a sort.
    pub case_sensitive: bool,
    /// Texts that read as numbers count as those.
    pub texts_as_numbers: bool,
}

impl SortedKey {
    /// A key that compares the values.
    pub fn values(column: u32, descending: bool) -> Self {
        Self { column, descending, ..Self::default() }
    }

    /// Whether the file's record of a sort is written for this key. Not for texts as numbers, nor for the icon sets of
    /// Excel 2010, which have a record of their own, nor for a list with an entry that would be read back as another or
    /// as two: the file separates the entries by commas and has no sign for one in an entry.
    pub fn in_files(&self) -> bool {
        let newer = |set: &str| ["3Stars", "3Triangles", "5Boxes"].contains(&set);
        let apart = |entry: &String| entry.contains(',') || entry.trim() != entry;
        !self.texts_as_numbers && !self.list.iter().any(apart) && !matches!(&self.look, Some(SortedLook::Icon { set, .. }) if newer(set))
    }

    /// The differential format with its color.
    pub fn format(&self) -> Option<u32> {
        match self.look {
            Some(SortedLook::Color { dxf_id, .. }) => Some(dxf_id),
            _ => None,
        }
    }

    /// The place of [`Self::format`], for a workbook that numbers its formats otherwise.
    pub fn format_mut(&mut self) -> Option<&mut u32> {
        match &mut self.look {
            Some(SortedLook::Color { dxf_id, .. }) => Some(dxf_id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AutoFilter {
    pub area: GridArea,
    /// How many rows at the end of `area` came in because the list went on below the range the filter was given.
    pub taken_in: u32,
    /// Absolute worksheet column numbers, independent of the selected cell.
    pub columns: BTreeMap<u32, FilterCriteria>,
    pub filtered_rows: BTreeSet<u32>,
    /// The list's last sort, the first key first.
    pub sorted: Vec<SortedKey>,
    /// The columns whose arrow a macro took away (`VisibleDropDown`).
    pub hidden_buttons: BTreeSet<u32>,
    /// The columns without an arrow because their header is merged with the one before.
    pub merged_buttons: BTreeSet<u32>,
    /// Unknown criteria/source attributes stay in the package and prevent destructive editing.
    pub unsupported: bool,
}
/// A column has no more different values than rows.
const MOST_CHOICES: usize = 1_048_576;

impl AutoFilter {
    pub fn new(area: GridArea) -> Self {
        Self {
            area,
            taken_in: 0,
            columns: BTreeMap::new(),
            filtered_rows: BTreeSet::new(),
            sorted: Vec::new(),
            hidden_buttons: BTreeSet::new(),
            merged_buttons: BTreeSet::new(),
            unsupported: false,
        }
    }

    /// The range it was given, without the rows that came in from below.
    pub fn given_area(&self) -> GridArea {
        let (first, last) = (self.area.first(), self.area.last());
        let row = last.row().saturating_sub(self.taken_in).max(first.row());
        CellKey::new(last.sheet(), row, last.column()).and_then(|last| GridArea::new(first, last)).unwrap_or(self.area)
    }

    /// The differential formats with the colors it filters and sorts by.
    pub fn formats_mut(&mut self) -> impl Iterator<Item = &mut u32> {
        let criteria = self.columns.values_mut().filter_map(|criteria| match criteria {
            FilterCriteria::Color { dxf_id, .. } => Some(dxf_id),
            _ => None,
        });
        criteria.chain(self.sorted.iter_mut().filter_map(SortedKey::format_mut))
    }

    /// Whether it only shows its arrows: no column has a criterion and it hides no row.
    pub fn arrows_alone(&self) -> bool {
        self.columns.is_empty() && self.filtered_rows.is_empty() && !self.unsupported
    }
    /// Whether the header of `column` has an arrow.
    pub fn has_button(&self, column: u32) -> bool {
        (self.area.first().column()..=self.area.last().column()).contains(&column)
            && !self.hidden_buttons.contains(&column)
            && !self.merged_buttons.contains(&column)
    }
    /// Gives what is said of each column to the column that `place` names; nothing stays of one without a new place.
    pub fn move_columns(&mut self, place: impl Fn(u32) -> Option<u32>) {
        self.columns = std::mem::take(&mut self.columns)
            .into_iter()
            .filter_map(|(column, criteria)| Some((place(column)?, criteria)))
            .collect();
        self.sorted = std::mem::take(&mut self.sorted)
            .into_iter()
            .filter_map(|key| Some(SortedKey { column: place(key.column)?, ..key }))
            .collect();
        for buttons in [&mut self.hidden_buttons, &mut self.merged_buttons] {
            *buttons = buttons.iter().filter_map(|&column| place(column)).collect();
        }
    }
    pub fn valid(&self) -> bool {
        self.columns.iter().all(|(col, criteria)| {
            (self.area.first().column()..=self.area.last().column()).contains(col)
                && match criteria {
                    FilterCriteria::Values { values, .. } => {
                        values.len() <= MOST_CHOICES
                            && values.iter().all(|v| v.encode_utf16().count() <= 32767)
                    }
                    FilterCriteria::Dates { groups, values, .. } => {
                        !groups.is_empty()
                            && groups.len() + values.len() <= MOST_CHOICES
                            && groups.iter().all(|g| valid_date_group(g))
                            && values.iter().all(|v| v.encode_utf16().count() <= 32767)
                    }
                    FilterCriteria::Top { percent, value, .. } => {
                        if *percent {
                            value
                                .parse::<f64>()
                                .is_ok_and(|n| n.is_finite() && n > 0. && n <= 100.)
                        } else {
                            value.parse::<f64>().is_ok_and(|n| {
                                n.is_finite() && n.fract() == 0. && (1.0..=500.0).contains(&n)
                            })
                        }
                    }
                    FilterCriteria::Color { .. } => true,
                    FilterCriteria::Icon { set, index } => {
                        !set.is_empty() && set.len() <= 32 && index.is_none_or(|index| index < 5)
                    }
                    FilterCriteria::Calendar {
                        period,
                        val,
                        max_val,
                    } => {
                        CALENDAR_PERIODS.contains(&period.as_str())
                            && [val, max_val].into_iter().all(|v| {
                                v.as_ref()
                                    .is_none_or(|v| v.parse::<f64>().is_ok_and(f64::is_finite))
                            })
                    }
                    FilterCriteria::Average { val, .. } => val
                        .as_ref()
                        .is_none_or(|v| v.parse::<f64>().is_ok_and(f64::is_finite)),
                    FilterCriteria::Custom { predicates, .. } => {
                        !predicates.is_empty()
                            && predicates.len() <= 2
                            && predicates
                                .iter()
                                .all(|p| p.value.encode_utf16().count() <= 32767)
                    }
                }
        }) && self
            .filtered_rows
            .iter()
            .all(|r| *r > self.area.first().row() && *r <= self.area.last().row())
    }
}

/// Validate calendar components without interpreting a workbook's date serials.
pub fn valid_date_group(group: &[u16]) -> bool {
    if group.is_empty() || group.len() > 6 || !(1..=9999).contains(&group[0]) {
        return false;
    }
    let limits = [(1, 12), (1, 31), (0, 23), (0, 59), (0, 59)];
    group
        .iter()
        .skip(1)
        .zip(limits)
        .all(|(n, (a, b))| (a..=b).contains(n))
}
